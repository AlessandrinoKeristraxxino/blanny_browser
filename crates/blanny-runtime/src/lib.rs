//! Browser page session, navigation, CSS animation ticker, and LampScript/JS runtime.

pub mod builtin_pages;

use blanny_css::{resolve_styles, StyledDocument};
use blanny_dom::{AttrMap, Document, NodeId};
use blanny_html::parse as parse_html;
use blanny_layout::{build_layout_tree, hit_test, FontSet, LayoutBox};
use lampscript_lang::{build_js_via_las, build_las_program, compile_lasml_to_html};
use lampscript_vm::{decode, BytecodeError, DomHost, LampProgram, LampVm, Value, VmError};
use std::collections::HashMap;
use std::fmt;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

#[derive(Debug)]
pub enum RuntimeError {
    Io(std::io::Error),
    Bytecode(BytecodeError),
    Vm(VmError),
    Compile(String),
}

impl fmt::Display for RuntimeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Io(e) => write!(f, "I/O error: {e}"),
            Self::Bytecode(e) => write!(f, "Bytecode error: {e}"),
            Self::Vm(e) => write!(f, "LampScript VM error: {e}"),
            Self::Compile(m) => write!(f, "LampScript compile error: {m}"),
        }
    }
}

impl std::error::Error for RuntimeError {}

#[derive(Debug, Clone)]
pub struct PendingTimer {
    pub fire_at: Instant,
    pub program_idx: usize,
    pub func_id: u16,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ClickOutcome {
    None,
    Navigate(String),
    ScriptHandled,
}

/// Direct Rust bridge exposing `blanny_dom::Document` and async timers to `lampscript_vm::LampVm`.
pub struct BlannyDomHost<'a> {
    pub doc: &'a mut Document,
    pub program_idx: usize,
    pub dom_dirty: bool,
    pub logs: Vec<String>,
    pub event_handlers: &'a mut HashMap<(NodeId, String), (usize, u16)>,
    pub pending_timers: &'a mut Vec<PendingTimer>,
    pub next_timer_id: &'a mut u32,
}

impl<'a> DomHost for BlannyDomHost<'a> {
    fn get_by_id(&mut self, id: &str) -> Option<u32> {
        self.doc.get_element_by_id(id).map(|n| n.0)
    }

    fn create_element(&mut self, tag: &str) -> u32 {
        let id = self.doc.create_element(tag, AttrMap::new());
        self.dom_dirty = true;
        id.0
    }

    fn append_child(&mut self, parent: u32, child: u32) -> bool {
        let ok = self.doc.append_child(NodeId(parent), NodeId(child));
        if ok {
            self.dom_dirty = true;
        }
        ok
    }

    fn set_text(&mut self, node: u32, text: &str) -> bool {
        let ok = self.doc.set_text(NodeId(node), text);
        if ok {
            self.dom_dirty = true;
        }
        ok
    }

    fn get_text(&mut self, node: u32) -> Option<String> {
        let nid = NodeId(node);
        self.doc.get(nid).map(|_| self.doc.text_content(nid))
    }

    fn set_attr(&mut self, node: u32, name: &str, value: &str) -> bool {
        let ok = self.doc.set_attribute(NodeId(node), name, value);
        if ok {
            self.dom_dirty = true;
        }
        ok
    }

    fn set_style(&mut self, node: u32, prop: &str, value: &str) -> bool {
        let nid = NodeId(node);
        let existing = self
            .doc
            .get_attribute(nid, "style")
            .unwrap_or("")
            .trim()
            .to_string();
        let updated = if existing.is_empty() {
            format!("{prop}: {value};")
        } else if existing.ends_with(';') {
            format!("{existing} {prop}: {value};")
        } else {
            format!("{existing}; {prop}: {value};")
        };
        let ok = self.doc.set_attribute(nid, "style", updated);
        if ok {
            self.dom_dirty = true;
        }
        ok
    }

    fn register_event(&mut self, node: u32, event: &str, func_id: u16) -> bool {
        let nid = NodeId(node);
        if self.doc.get(nid).is_none() {
            return false;
        }
        self.event_handlers.insert(
            (nid, event.to_ascii_lowercase()),
            (self.program_idx, func_id),
        );
        true
    }

    fn set_timeout(&mut self, delay_ms: u64, func_id: u16) -> u32 {
        let id = *self.next_timer_id;
        *self.next_timer_id += 1;
        self.pending_timers.push(PendingTimer {
            fire_at: Instant::now() + Duration::from_millis(delay_ms),
            program_idx: self.program_idx,
            func_id,
        });
        id
    }

    fn log(&mut self, message: &str) {
        self.logs.push(message.to_string());
    }
}

pub struct BrowserSession {
    pub current_url: String,
    pub page_title: String,
    pub document: Document,
    base_styled: StyledDocument,
    pub styled: StyledDocument,
    pub layout_root: Option<LayoutBox>,
    pub layout_width: f32,
    pub content_height: f32,
    pub scroll_y: f32,
    pub history_back: Vec<String>,
    pub history_forward: Vec<String>,
    pub status_text: String,
    pub lampscript_scripts_count: usize,
    pub js_transpiled_count: usize,
    pub vms: Vec<(LampProgram, LampVm)>,
    pub event_handlers: HashMap<(NodeId, String), (usize, u16)>,
    pub pending_timers: Vec<PendingTimer>,
    pub console_logs: Vec<String>,
    next_timer_id: u32,
    page_started: Instant,
    has_active_animations: bool,
    style_dirty: bool,
    layout_dirty: bool,
}

impl BrowserSession {
    pub fn new(initial_url: Option<&str>) -> Self {
        let doc = Document::new();
        let base_styled = resolve_styles(&doc, &[]);
        let styled = base_styled.clone();
        let mut session = Self {
            current_url: String::new(),
            page_title: "Blanny Browser".to_string(),
            document: doc,
            base_styled,
            styled,
            layout_root: None,
            layout_width: 0.0,
            content_height: 0.0,
            scroll_y: 0.0,
            history_back: Vec::new(),
            history_forward: Vec::new(),
            status_text: "HTML5 | LampVM Ready".to_string(),
            lampscript_scripts_count: 0,
            js_transpiled_count: 0,
            vms: Vec::new(),
            event_handlers: HashMap::new(),
            pending_timers: Vec::new(),
            console_logs: Vec::new(),
            next_timer_id: 1,
            page_started: Instant::now(),
            has_active_animations: false,
            style_dirty: true,
            layout_dirty: true,
        };
        let start = initial_url.unwrap_or("blanny://home");
        session.navigate(start, true);
        session
    }

    pub fn navigate(&mut self, raw_target: &str, push_history: bool) {
        let target = self.resolve_target(raw_target);
        if push_history && !self.current_url.is_empty() && self.current_url != target {
            self.history_back.push(self.current_url.clone());
            self.history_forward.clear();
        }

        if let Some((title, html)) = builtin_pages::page_for_url(&target) {
            self.load_html_document(target, Some(title.to_string()), html, &[]);
            return;
        }

        match self.load_from_path_or_file_url(&target) {
            Ok((canonical_url, content, is_lasml)) => {
                if is_lasml {
                    let bundle = compile_lasml_to_html(&content);
                    let extra = if bundle.las_script.trim().is_empty() {
                        Vec::new()
                    } else {
                        vec![bundle.las_script]
                    };
                    self.load_html_document(
                        canonical_url,
                        Some("LampScript App".to_string()),
                        &bundle.html,
                        &extra,
                    );
                } else {
                    self.load_html_document(canonical_url, None, &content, &[]);
                }
            }
            Err(err_msg) => {
                let escaped = escape_html(&err_msg);
                let escaped_target = escape_html(&target);
                let err_html = format!(
                    r#"<!DOCTYPE html>
                    <html>
                    <head><title>Errore di caricamento</title>
                    <style>
                      body {{ background-color: #f8fafc; padding: 32px; color: #0f172a; }}
                      .box {{ max-width: 720px; margin: 0 auto; background-color: #ffffff; border: 1px solid #fecaca; border-radius: 12px; padding: 24px; }}
                      h1 {{ color: #dc2626; font-size: 24px; }}
                    </style></head>
                    <body><div class="box">
                      <h1>Impossibile aprire la pagina</h1>
                      <p>Percorso richiesto: <code>{escaped_target}</code></p>
                      <p>{escaped}</p>
                      <p><a href="blanny://home">Torna a blanny://home</a></p>
                    </div></body></html>"#
                );
                self.load_html_document(
                    target,
                    Some("Errore di caricamento".to_string()),
                    &err_html,
                    &[],
                );
                self.status_text = format!("Errore: {err_msg}");
            }
        }
    }

    pub fn can_go_back(&self) -> bool {
        !self.history_back.is_empty()
    }

    pub fn can_go_forward(&self) -> bool {
        !self.history_forward.is_empty()
    }

    pub fn go_back(&mut self) -> bool {
        let Some(prev) = self.history_back.pop() else {
            return false;
        };
        self.history_forward.push(self.current_url.clone());
        self.navigate(&prev, false);
        true
    }

    pub fn go_forward(&mut self) -> bool {
        let Some(next) = self.history_forward.pop() else {
            return false;
        };
        self.history_back.push(self.current_url.clone());
        self.navigate(&next, false);
        true
    }

    pub fn reload(&mut self) {
        let current = self.current_url.clone();
        self.navigate(&current, false);
    }

    fn load_html_document(
        &mut self,
        url: String,
        fallback_title: Option<String>,
        html: &str,
        extra_las_scripts: &[String],
    ) {
        let doc = parse_html(html);
        let scripts = doc.collect_script_blocks();

        self.page_title = doc
            .title()
            .or(fallback_title)
            .unwrap_or_else(|| url.clone());
        self.current_url = url;
        self.document = doc;
        self.lampscript_scripts_count = 0;
        self.js_transpiled_count = 0;
        self.vms.clear();
        self.event_handlers.clear();
        self.pending_timers.clear();
        self.console_logs.clear();
        self.scroll_y = 0.0;
        self.page_started = Instant::now();
        self.style_dirty = true;
        self.layout_dirty = true;

        let mut script_errors = Vec::new();
        for block in scripts {
            let body = block.body.trim();
            if body.is_empty() {
                continue;
            }
            let stype = block
                .script_type
                .as_deref()
                .unwrap_or("")
                .to_ascii_lowercase();
            if stype.contains("lampscript-bytecode") {
                continue;
            }
            if stype.contains("lampscript") || stype == "las" {
                self.lampscript_scripts_count += 1;
                if let Err(e) = self.run_las_source(body) {
                    script_errors.push(e.to_string());
                }
            } else if stype.is_empty()
                || stype.contains("javascript")
                || stype.contains("ecmascript")
            {
                self.js_transpiled_count += 1;
                if let Err(e) = self.run_js_source(body) {
                    script_errors.push(e.to_string());
                }
            }
        }

        for las in extra_las_scripts {
            self.lampscript_scripts_count += 1;
            if let Err(e) = self.run_las_source(las) {
                script_errors.push(e.to_string());
            }
        }

        self.update_status_summary(&script_errors);
    }

    fn update_status_summary(&mut self, errors: &[String]) {
        if let Some(first_err) = errors.first() {
            self.status_text = format!("Script error: {first_err}");
            return;
        }
        if let Some(last_log) = self.console_logs.last() {
            self.status_text = format!("LampVM log: {last_log}");
            return;
        }
        match (self.lampscript_scripts_count, self.js_transpiled_count) {
            (0, 0) => self.status_text = "HTML5 + CSS3 | LampVM Ready".to_string(),
            (l, 0) => self.status_text = format!("HTML5 + {l} LampScript (.las) attivo"),
            (0, j) => self.status_text = format!("HTML5 + {j} JS -> LAS transpilato"),
            (l, j) => self.status_text = format!("LampVM: {l} .las + {j} JS->LAS attivi"),
        }
    }

    pub fn run_las_source(&mut self, source: &str) -> Result<Value, RuntimeError> {
        let program = build_las_program(source).map_err(RuntimeError::Compile)?;
        self.execute_program(program)
    }

    pub fn run_js_source(&mut self, js_source: &str) -> Result<Value, RuntimeError> {
        let (_las, program) = build_js_via_las(js_source).map_err(RuntimeError::Compile)?;
        self.execute_program(program)
    }

    pub fn execute_bytecode(&mut self, bytes: &[u8]) -> Result<Value, RuntimeError> {
        let program = decode(bytes).map_err(RuntimeError::Bytecode)?;
        self.execute_program(program)
    }

    fn execute_program(&mut self, program: LampProgram) -> Result<Value, RuntimeError> {
        let prog_idx = self.vms.len();
        let mut vm = LampVm::default();
        let mut host = BlannyDomHost {
            doc: &mut self.document,
            program_idx: prog_idx,
            dom_dirty: false,
            logs: Vec::new(),
            event_handlers: &mut self.event_handlers,
            pending_timers: &mut self.pending_timers,
            next_timer_id: &mut self.next_timer_id,
        };
        let result = vm
            .execute(&program, &mut host)
            .map_err(RuntimeError::Vm)?;
        if host.dom_dirty {
            self.style_dirty = true;
            self.layout_dirty = true;
        }
        self.console_logs.extend(host.logs);
        self.vms.push((program, vm));
        Ok(result)
    }

    fn invoke_callback(&mut self, program_idx: usize, func_id: u16) -> Result<(), RuntimeError> {
        let Some((program, vm)) = self.vms.get_mut(program_idx) else {
            return Ok(());
        };
        let mut host = BlannyDomHost {
            doc: &mut self.document,
            program_idx,
            dom_dirty: false,
            logs: Vec::new(),
            event_handlers: &mut self.event_handlers,
            pending_timers: &mut self.pending_timers,
            next_timer_id: &mut self.next_timer_id,
        };
        let res = vm
            .call_function(program, func_id, &[], &mut host)
            .map_err(RuntimeError::Vm);
        if host.dom_dirty {
            self.style_dirty = true;
            self.layout_dirty = true;
        }
        if !host.logs.is_empty() {
            if let Some(last) = host.logs.last() {
                self.status_text = format!("LampVM log: {last}");
            }
            self.console_logs.extend(host.logs);
        }
        res.map(|_| ())
    }

    /// Advances active timers and CSS `@keyframes` animations.
    /// Returns `true` if the viewport needs a redraw.
    pub fn tick(&mut self) -> bool {
        let mut changed = false;
        let now = Instant::now();

        let mut i = 0;
        let mut due = Vec::new();
        while i < self.pending_timers.len() {
            if self.pending_timers[i].fire_at <= now {
                due.push(self.pending_timers.remove(i));
            } else {
                i += 1;
            }
        }
        for timer in due {
            if let Err(e) = self.invoke_callback(timer.program_idx, timer.func_id) {
                self.status_text = format!("Timer error: {e}");
            }
            changed = true;
        }

        if self.has_active_animations {
            self.layout_dirty = true;
            changed = true;
        }

        changed
    }

    pub fn needs_continuous_tick(&self) -> bool {
        self.has_active_animations || !self.pending_timers.is_empty()
    }

    pub fn next_wake_instant(&self) -> Option<Instant> {
        let anim_wake = if self.has_active_animations {
            Some(Instant::now() + Duration::from_millis(16))
        } else {
            None
        };
        let timer_wake = self.pending_timers.iter().map(|t| t.fire_at).min();
        match (anim_wake, timer_wake) {
            (Some(a), Some(b)) => Some(a.min(b)),
            (Some(a), None) => Some(a),
            (None, Some(b)) => Some(b),
            (None, None) => None,
        }
    }

    pub fn ensure_layout(&mut self, viewport_width: f32, fonts: &FontSet) {
        let width_changed = (self.layout_width - viewport_width).abs() > 0.5;
        if self.style_dirty {
            self.base_styled = resolve_styles(&self.document, &[]);
            self.style_dirty = false;
            self.layout_dirty = true;
        }

        let elapsed = self.page_started.elapsed().as_secs_f32();
        let (evaluated, running) = self.base_styled.evaluate_animations(elapsed);
        self.styled = evaluated;
        self.has_active_animations = running;

        if self.layout_dirty || width_changed || self.layout_root.is_none() || running {
            let layout = build_layout_tree(&self.document, &self.styled, viewport_width, fonts);
            self.content_height = layout.dimensions.margin_box().height;
            self.layout_root = Some(layout);
            self.layout_width = viewport_width;
            self.layout_dirty = false;
        }
    }

    pub fn scroll_by(&mut self, delta_y: f32, viewport_height: f32) {
        let max_scroll = (self.content_height - viewport_height).max(0.0);
        self.scroll_y = (self.scroll_y + delta_y).clamp(0.0, max_scroll);
    }

    pub fn clamp_scroll(&mut self, viewport_height: f32) {
        let max_scroll = (self.content_height - viewport_height).max(0.0);
        self.scroll_y = self.scroll_y.clamp(0.0, max_scroll);
    }

    pub fn hit_test_href(&self, doc_x: f32, doc_y: f32) -> Option<String> {
        let layout = self.layout_root.as_ref()?;
        let mut cursor = hit_test(layout, doc_x, doc_y);
        while let Some(nid) = cursor {
            if let Some(el) = self.document.get(nid).and_then(|n| n.as_element())
                && el.tag_name == "a"
                && let Some(href) = el.attr("href")
            {
                return Some(href.to_string());
            }
            cursor = self.document.get(nid).and_then(|n| n.parent);
        }
        None
    }

    pub fn has_clickable_at(&self, doc_x: f32, doc_y: f32) -> bool {
        let Some(layout) = self.layout_root.as_ref() else {
            return false;
        };
        let mut cursor = hit_test(layout, doc_x, doc_y);
        while let Some(nid) = cursor {
            if self.event_handlers.contains_key(&(nid, "click".to_string())) {
                return true;
            }
            if let Some(el) = self.document.get(nid).and_then(|n| n.as_element())
                && el.tag_name == "a"
                && el.attr("href").is_some()
            {
                return true;
            }
            cursor = self.document.get(nid).and_then(|n| n.parent);
        }
        false
    }

    pub fn handle_click(&mut self, doc_x: f32, doc_y: f32) -> ClickOutcome {
        let Some(layout) = self.layout_root.as_ref() else {
            return ClickOutcome::None;
        };
        let mut cursor = hit_test(layout, doc_x, doc_y);
        while let Some(nid) = cursor {
            if let Some(&(prog_idx, fn_id)) =
                self.event_handlers.get(&(nid, "click".to_string()))
            {
                if let Err(e) = self.invoke_callback(prog_idx, fn_id) {
                    self.status_text = format!("Click handler error: {e}");
                }
                return ClickOutcome::ScriptHandled;
            }
            if let Some(el) = self.document.get(nid).and_then(|n| n.as_element())
                && el.tag_name == "a"
                && let Some(href) = el.attr("href")
            {
                return ClickOutcome::Navigate(href.to_string());
            }
            cursor = self.document.get(nid).and_then(|n| n.parent);
        }
        ClickOutcome::None
    }

    fn resolve_target(&self, raw: &str) -> String {
        let trimmed = raw.trim();
        if trimmed.is_empty() {
            return "blanny://home".to_string();
        }
        if trimmed.starts_with("blanny://")
            || trimmed.starts_with("about:")
            || trimmed.starts_with("http://")
            || trimmed.starts_with("https://")
        {
            return trimmed.to_string();
        }
        if let Some(current_path) = file_url_to_path(&self.current_url) {
            let candidate = Path::new(trimmed);
            if candidate.is_relative()
                && let Some(parent) = current_path.parent()
            {
                let joined = parent.join(candidate);
                return path_to_file_url(&joined);
            }
        }
        trimmed.to_string()
    }

    fn load_from_path_or_file_url(&self, target: &str) -> Result<(String, String, bool), String> {
        if target.starts_with("http://") || target.starts_with("https://") {
            return Err(
                "Supporto di rete HTTP/HTTPS non ancora attivo: apri un file .html/.lasml locale o una pagina blanny://."
                    .to_string(),
            );
        }

        let path = file_url_to_path(target).unwrap_or_else(|| PathBuf::from(target));
        let canonical = fs::canonicalize(&path).unwrap_or(path);
        let is_lasml = canonical
            .extension()
            .and_then(|e| e.to_str())
            .is_some_and(|ext| ext.eq_ignore_ascii_case("lasml"));
        let content = fs::read_to_string(&canonical)
            .map_err(|e| format!("Impossibile leggere '{}': {e}", canonical.display()))?;
        Ok((path_to_file_url(&canonical), content, is_lasml))
    }
}

pub fn path_to_file_url(path: &Path) -> String {
    let s = path.to_string_lossy().replace('\\', "/");
    let clean = s.strip_prefix("//?/").unwrap_or(&s);
    if clean.starts_with('/') {
        format!("file://{clean}")
    } else {
        format!("file:///{clean}")
    }
}

pub fn file_url_to_path(url: &str) -> Option<PathBuf> {
    let rest = url.strip_prefix("file://")?;
    #[cfg(windows)]
    {
        let trimmed = rest.strip_prefix('/').unwrap_or(rest);
        Some(PathBuf::from(trimmed.replace('/', "\\")))
    }
    #[cfg(not(windows))]
    {
        Some(PathBuf::from(rest))
    }
}

fn escape_html(input: &str) -> String {
    input
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

#[cfg(test)]
mod tests {
    use super::*;
    use lampscript_vm::{encode, ConstValue, FunctionChunk, Opcode};

    #[test]
    fn lampscript_vm_mutates_live_browser_dom() {
        let mut session = BrowserSession::new(Some("blanny://home"));
        let target = session
            .document
            .create_element("p", AttrMap::from([("id".into(), "vm-target".into())]));
        session.document.append_child(session.document.root(), target);

        let prog = LampProgram {
            constants: vec![
                ConstValue::Str("vm-target".into()),
                ConstValue::Str("Aggiornato da LampScript!".into()),
            ],
            functions: vec![FunctionChunk {
                name: "main".into(),
                param_count: 0,
                local_count: 1,
                code: vec![
                    Opcode::LoadConst(0),
                    Opcode::DomGetById,
                    Opcode::StoreLocal(0),
                    Opcode::LoadLocal(0),
                    Opcode::LoadConst(1),
                    Opcode::DomSetText,
                    Opcode::Halt,
                ],
            }],
            entry: 0,
            global_count: 0,
        };

        let bytes = encode(&prog);
        let res = session.execute_bytecode(&bytes).expect("bytecode runs");
        assert_eq!(res, Value::Bool(true));
        assert_eq!(
            session.document.text_content(target),
            "Aggiornato da LampScript!"
        );
    }

    #[test]
    fn lampscript_click_and_timer_demo_works() {
        let mut session = BrowserSession::new(Some("blanny://lampscript"));
        let text_id = session.document.get_element_by_id("text_one").unwrap();
        let btn_id = session.document.get_element_by_id("las_trigger").unwrap();
        assert_eq!(
            session.document.text_content(text_id),
            "Hello (LampScript target)"
        );

        let (prog_idx, fn_id) = *session
            .event_handlers
            .get(&(btn_id, "click".to_string()))
            .expect("click handler registered");
        session.invoke_callback(prog_idx, fn_id).unwrap();
        assert_eq!(
            session.document.text_content(text_id),
            "Clicked! Ripristino tra 2 secondi..."
        );
        assert_eq!(session.pending_timers.len(), 1);
    }
}
