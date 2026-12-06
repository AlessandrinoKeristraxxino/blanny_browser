mod font_loader;
mod ui;

use blanny_render::{paint_into_viewport, GlyphCache};
use blanny_runtime::{BrowserSession, ClickOutcome};
use font_loader::load_browser_fonts;
use softbuffer::{Context, Surface};
use std::env;
use std::error::Error;
use std::num::NonZeroU32;
use std::rc::Rc;
use tiny_skia::Pixmap;
use ui::{paint_chrome, ChromeAction, ChromeLayout, ChromeState};
use winit::application::ApplicationHandler;
use winit::dpi::LogicalSize;
use winit::event::{ElementState, Modifiers, MouseButton, MouseScrollDelta, WindowEvent};
use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoop};
use winit::keyboard::{Key, NamedKey};
use winit::window::{CursorIcon, Window, WindowId};

struct BrowserApp {
    window: Option<Rc<Window>>,
    surface: Option<Surface<Rc<Window>, Rc<Window>>>,
    pixmap: Option<Pixmap>,
    tabs: Vec<BrowserSession>,
    active_tab: usize,
    glyphs: GlyphCache,
    url_input: String,
    url_focused: bool,
    url_cursor: usize,
    mouse_pos: (f32, f32),
    hovered_action: Option<ChromeAction>,
    hovered_href: Option<String>,
    hovered_clickable: bool,
    modifiers: Modifiers,
    dragging_scrollbar: bool,
}

impl BrowserApp {
    fn new(initial_session: BrowserSession, glyphs: GlyphCache) -> Self {
        let url_input = initial_session.current_url.clone();
        let url_cursor = url_input.chars().count();
        Self {
            window: None,
            surface: None,
            pixmap: None,
            tabs: vec![initial_session],
            active_tab: 0,
            glyphs,
            url_input,
            url_focused: false,
            url_cursor,
            mouse_pos: (0.0, 0.0),
            hovered_action: None,
            hovered_href: None,
            hovered_clickable: false,
            modifiers: Modifiers::default(),
            dragging_scrollbar: false,
        }
    }

    fn current_tab(&self) -> &BrowserSession {
        &self.tabs[self.active_tab]
    }

    fn current_tab_mut(&mut self) -> &mut BrowserSession {
        &mut self.tabs[self.active_tab]
    }

    fn sync_window_and_url(&mut self) {
        let url = self.current_tab().current_url.clone();
        let title = self.current_tab().page_title.clone();
        self.url_input = url;
        self.url_cursor = self.url_input.chars().count();
        self.url_focused = false;
        if let Some(w) = &self.window {
            w.set_title(&format!("{title} — Blanny Browser"));
            w.request_redraw();
        }
    }

    fn open_new_tab(&mut self, url: Option<&str>, switch_to_it: bool) {
        let session = BrowserSession::new(url);
        self.tabs.push(session);
        if switch_to_it {
            self.active_tab = self.tabs.len() - 1;
        }
        self.sync_window_and_url();
    }

    fn close_tab(&mut self, idx: usize) {
        if idx >= self.tabs.len() {
            return;
        }
        if self.tabs.len() == 1 {
            self.tabs[0] = BrowserSession::new(Some("blanny://home"));
            self.active_tab = 0;
        } else {
            self.tabs.remove(idx);
            if self.active_tab >= self.tabs.len() {
                self.active_tab = self.tabs.len() - 1;
            } else if idx < self.active_tab {
                self.active_tab -= 1;
            }
        }
        self.sync_window_and_url();
    }

    fn current_chrome_layout(&self) -> Option<ChromeLayout> {
        let size = self.window.as_ref()?.inner_size();
        if size.width == 0 || size.height == 0 {
            return None;
        }
        let tab = self.current_tab();
        Some(ChromeLayout::compute(
            size.width as f32,
            size.height as f32,
            self.tabs.len(),
            tab.content_height,
            tab.scroll_y,
        ))
    }

    fn request_redraw(&self) {
        if let Some(w) = &self.window {
            w.request_redraw();
        }
    }

    fn update_hover(&mut self) {
        let Some(chrome) = self.current_chrome_layout() else {
            return;
        };
        let (mx, my) = self.mouse_pos;
        let action = chrome.hit_test(mx, my);
        let prev_href = self.hovered_href.clone();
        let prev_action = self.hovered_action;
        let prev_clickable = self.hovered_clickable;

        self.hovered_action = Some(action);
        if action == ChromeAction::Viewport {
            let (href, clickable) = {
                let tab = self.current_tab();
                let doc_x = mx - chrome.viewport.x;
                let doc_y = my - chrome.viewport.y + tab.scroll_y;
                (
                    tab.hit_test_href(doc_x, doc_y),
                    tab.has_clickable_at(doc_x, doc_y),
                )
            };
            self.hovered_href = href;
            self.hovered_clickable = clickable;
        } else {
            self.hovered_href = None;
            self.hovered_clickable = false;
        }

        if let Some(w) = &self.window {
            let cursor = match action {
                ChromeAction::FocusUrl => CursorIcon::Text,
                ChromeAction::SelectTab(_)
                | ChromeAction::CloseTab(_)
                | ChromeAction::NewTab
                | ChromeAction::Back
                | ChromeAction::Forward
                | ChromeAction::Reload
                | ChromeAction::Home
                | ChromeAction::ScrollbarTrack => CursorIcon::Pointer,
                ChromeAction::Viewport if self.hovered_clickable => CursorIcon::Pointer,
                ChromeAction::Viewport => CursorIcon::Default,
            };
            w.set_cursor(cursor);
        }

        if prev_href != self.hovered_href
            || prev_action != self.hovered_action
            || prev_clickable != self.hovered_clickable
        {
            self.request_redraw();
        }
    }

    fn scroll_to_scrollbar_y(&mut self, mouse_y: f32) {
        let Some(chrome) = self.current_chrome_layout() else {
            return;
        };
        let track_y = chrome.scrollbar_track.y;
        let track_h = chrome.scrollbar_track.height;
        let vp_h = chrome.viewport.height;
        let tab = self.current_tab_mut();
        let max_scroll = (tab.content_height - vp_h).max(0.0);
        if max_scroll <= 0.0 || track_h <= 0.0 {
            return;
        }
        let frac = ((mouse_y - track_y) / track_h).clamp(0.0, 1.0);
        tab.scroll_y = frac * max_scroll;
        self.request_redraw();
    }

    fn handle_left_click(&mut self) {
        let Some(chrome) = self.current_chrome_layout() else {
            return;
        };
        let (mx, my) = self.mouse_pos;
        let action = chrome.hit_test(mx, my);

        match action {
            ChromeAction::SelectTab(idx) => {
                if idx < self.tabs.len() {
                    self.active_tab = idx;
                    self.sync_window_and_url();
                }
            }
            ChromeAction::CloseTab(idx) => {
                self.close_tab(idx);
            }
            ChromeAction::NewTab => {
                self.open_new_tab(Some("blanny://home"), true);
            }
            ChromeAction::Back => {
                if self.current_tab_mut().go_back() {
                    self.sync_window_and_url();
                }
            }
            ChromeAction::Forward => {
                if self.current_tab_mut().go_forward() {
                    self.sync_window_and_url();
                }
            }
            ChromeAction::Reload => {
                self.current_tab_mut().reload();
                self.sync_window_and_url();
            }
            ChromeAction::Home => {
                self.current_tab_mut().navigate("blanny://home", true);
                self.sync_window_and_url();
            }
            ChromeAction::FocusUrl => {
                self.url_focused = true;
                self.url_cursor = self.url_input.chars().count();
                self.request_redraw();
            }
            ChromeAction::ScrollbarTrack => {
                self.url_focused = false;
                self.dragging_scrollbar = true;
                self.scroll_to_scrollbar_y(my);
            }
            ChromeAction::Viewport => {
                self.url_focused = false;
                let doc_x = mx - chrome.viewport.x;
                let doc_y = my - chrome.viewport.y + self.current_tab().scroll_y;
                match self.current_tab_mut().handle_click(doc_x, doc_y) {
                    ClickOutcome::Navigate(href) => {
                        self.current_tab_mut().navigate(&href, true);
                        self.sync_window_and_url();
                    }
                    ClickOutcome::ScriptHandled | ClickOutcome::None => {
                        self.request_redraw();
                    }
                }
            }
        }
    }

    fn handle_middle_click(&mut self) {
        let Some(chrome) = self.current_chrome_layout() else {
            return;
        };
        let (mx, my) = self.mouse_pos;
        match chrome.hit_test(mx, my) {
            ChromeAction::CloseTab(idx) | ChromeAction::SelectTab(idx) => {
                self.close_tab(idx);
            }
            ChromeAction::Viewport => {
                let doc_x = mx - chrome.viewport.x;
                let doc_y = my - chrome.viewport.y + self.current_tab().scroll_y;
                if let Some(href) = self.current_tab().hit_test_href(doc_x, doc_y) {
                    self.open_new_tab(Some(&href), true);
                }
            }
            _ => {}
        }
    }

    fn handle_keyboard(&mut self, event: &winit::event::KeyEvent) {
        if event.state != ElementState::Pressed {
            return;
        }

        if self.modifiers.state().control_key() {
            match &event.logical_key {
                Key::Character(c) if c.eq_ignore_ascii_case("l") => {
                    self.url_focused = true;
                    self.url_cursor = self.url_input.chars().count();
                    self.request_redraw();
                    return;
                }
                Key::Character(c) if c.eq_ignore_ascii_case("t") => {
                    self.open_new_tab(Some("blanny://home"), true);
                    return;
                }
                Key::Character(c) if c.eq_ignore_ascii_case("w") => {
                    let idx = self.active_tab;
                    self.close_tab(idx);
                    return;
                }
                Key::Named(NamedKey::Tab) => {
                    if !self.tabs.is_empty() {
                        self.active_tab = (self.active_tab + 1) % self.tabs.len();
                        self.sync_window_and_url();
                    }
                    return;
                }
                _ => {}
            }
        }

        if self.url_focused {
            match &event.logical_key {
                Key::Named(NamedKey::Enter) => {
                    let target = self.url_input.clone();
                    self.current_tab_mut().navigate(&target, true);
                    self.sync_window_and_url();
                }
                Key::Named(NamedKey::Escape) => {
                    self.url_input = self.current_tab().current_url.clone();
                    self.url_cursor = self.url_input.chars().count();
                    self.url_focused = false;
                    self.request_redraw();
                }
                Key::Named(NamedKey::Backspace) => {
                    if self.url_cursor > 0 {
                        let mut chars: Vec<char> = self.url_input.chars().collect();
                        chars.remove(self.url_cursor - 1);
                        self.url_input = chars.into_iter().collect();
                        self.url_cursor -= 1;
                        self.request_redraw();
                    }
                }
                Key::Named(NamedKey::Delete) => {
                    let len = self.url_input.chars().count();
                    if self.url_cursor < len {
                        let mut chars: Vec<char> = self.url_input.chars().collect();
                        chars.remove(self.url_cursor);
                        self.url_input = chars.into_iter().collect();
                        self.request_redraw();
                    }
                }
                Key::Named(NamedKey::ArrowLeft) => {
                    self.url_cursor = self.url_cursor.saturating_sub(1);
                    self.request_redraw();
                }
                Key::Named(NamedKey::ArrowRight) => {
                    let len = self.url_input.chars().count();
                    self.url_cursor = (self.url_cursor + 1).min(len);
                    self.request_redraw();
                }
                Key::Named(NamedKey::Home) => {
                    self.url_cursor = 0;
                    self.request_redraw();
                }
                Key::Named(NamedKey::End) => {
                    self.url_cursor = self.url_input.chars().count();
                    self.request_redraw();
                }
                _ => {
                    if let Some(txt) = &event.text {
                        let clean: String = txt.chars().filter(|c| !c.is_control()).collect();
                        if !clean.is_empty() {
                            let mut chars: Vec<char> = self.url_input.chars().collect();
                            for (offset, ch) in clean.chars().enumerate() {
                                chars.insert(self.url_cursor + offset, ch);
                            }
                            self.url_cursor += clean.chars().count();
                            self.url_input = chars.into_iter().collect();
                            self.request_redraw();
                        }
                    }
                }
            }
            return;
        }

        let Some(chrome) = self.current_chrome_layout() else {
            return;
        };
        let vp_h = chrome.viewport.height;
        match &event.logical_key {
            Key::Named(NamedKey::ArrowDown) => {
                self.current_tab_mut().scroll_by(48.0, vp_h);
                self.request_redraw();
            }
            Key::Named(NamedKey::ArrowUp) => {
                self.current_tab_mut().scroll_by(-48.0, vp_h);
                self.request_redraw();
            }
            Key::Named(NamedKey::PageDown) | Key::Named(NamedKey::Space) => {
                self.current_tab_mut().scroll_by(vp_h * 0.85, vp_h);
                self.request_redraw();
            }
            Key::Named(NamedKey::PageUp) => {
                self.current_tab_mut().scroll_by(-vp_h * 0.85, vp_h);
                self.request_redraw();
            }
            Key::Named(NamedKey::Home) => {
                self.current_tab_mut().scroll_y = 0.0;
                self.request_redraw();
            }
            Key::Named(NamedKey::End) => {
                let tab = self.current_tab_mut();
                tab.scroll_y = (tab.content_height - vp_h).max(0.0);
                self.request_redraw();
            }
            _ => {}
        }
    }
}

impl ApplicationHandler for BrowserApp {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        let attrs = Window::default_attributes()
            .with_title(format!(
                "{} — Blanny Browser",
                self.current_tab().page_title
            ))
            .with_inner_size(LogicalSize::new(1140.0, 780.0))
            .with_min_inner_size(LogicalSize::new(660.0, 480.0));

        let window = Rc::new(
            event_loop
                .create_window(attrs)
                .expect("failed to create browser window"),
        );
        let context = Context::new(window.clone()).expect("failed to create softbuffer context");
        let surface = Surface::new(&context, window.clone()).expect("failed to create surface");

        self.window = Some(window);
        self.surface = Some(surface);
    }

    fn about_to_wait(&mut self, event_loop: &ActiveEventLoop) {
        let mut any_changed = false;
        for (idx, tab) in self.tabs.iter_mut().enumerate() {
            let changed = tab.tick();
            if idx == self.active_tab && changed {
                any_changed = true;
            }
        }
        if any_changed {
            self.request_redraw();
        }

        if let Some(wake) = self.current_tab().next_wake_instant() {
            event_loop.set_control_flow(ControlFlow::WaitUntil(wake));
        } else {
            event_loop.set_control_flow(ControlFlow::Wait);
        }
    }

    fn window_event(&mut self, event_loop: &ActiveEventLoop, _id: WindowId, event: WindowEvent) {
        match event {
            WindowEvent::CloseRequested => event_loop.exit(),
            WindowEvent::Resized(_) => self.request_redraw(),
            WindowEvent::ModifiersChanged(mods) => {
                self.modifiers = mods;
            }
            WindowEvent::CursorMoved { position, .. } => {
                self.mouse_pos = (position.x as f32, position.y as f32);
                if self.dragging_scrollbar {
                    self.scroll_to_scrollbar_y(self.mouse_pos.1);
                } else {
                    self.update_hover();
                }
            }
            WindowEvent::MouseInput { state, button, .. } => match (button, state) {
                (MouseButton::Left, ElementState::Pressed) => self.handle_left_click(),
                (MouseButton::Left, ElementState::Released) => {
                    self.dragging_scrollbar = false;
                }
                (MouseButton::Middle, ElementState::Pressed) => self.handle_middle_click(),
                _ => {}
            },
            WindowEvent::MouseWheel { delta, .. } => {
                if let Some(chrome) = self.current_chrome_layout() {
                    let dy = match delta {
                        MouseScrollDelta::LineDelta(_, y) => -y * 44.0,
                        MouseScrollDelta::PixelDelta(pos) => -pos.y as f32,
                    };
                    self.current_tab_mut()
                        .scroll_by(dy, chrome.viewport.height);
                    self.update_hover();
                    self.request_redraw();
                }
            }
            WindowEvent::KeyboardInput { event, .. } => {
                self.handle_keyboard(&event);
            }
            WindowEvent::DroppedFile(path) => {
                let target = path.to_string_lossy().to_string();
                self.current_tab_mut().navigate(&target, true);
                self.sync_window_and_url();
            }
            WindowEvent::RedrawRequested => {
                let (Some(window), Some(surface)) = (&self.window, &mut self.surface) else {
                    return;
                };
                let size = window.inner_size();
                let (Some(w), Some(h)) =
                    (NonZeroU32::new(size.width), NonZeroU32::new(size.height))
                else {
                    return;
                };

                if surface.resize(w, h).is_err() {
                    return;
                }

                let tab_count = self.tabs.len();
                let active_idx = self.active_tab;

                let pre_chrome = ChromeLayout::compute(
                    size.width as f32,
                    size.height as f32,
                    tab_count,
                    self.tabs[active_idx].content_height,
                    self.tabs[active_idx].scroll_y,
                );
                self.tabs[active_idx]
                    .ensure_layout(pre_chrome.viewport.width, self.glyphs.font_set());

                let chrome = ChromeLayout::compute(
                    size.width as f32,
                    size.height as f32,
                    tab_count,
                    self.tabs[active_idx].content_height,
                    self.tabs[active_idx].scroll_y,
                );
                self.tabs[active_idx].clamp_scroll(chrome.viewport.height);

                let needs_new_pixmap = self
                    .pixmap
                    .as_ref()
                    .is_none_or(|p| p.width() != size.width || p.height() != size.height);
                if needs_new_pixmap {
                    self.pixmap = Pixmap::new(size.width, size.height);
                }
                let Some(pixmap) = self.pixmap.as_mut() else {
                    return;
                };
                pixmap.fill(tiny_skia::Color::WHITE);

                if let Some(layout_root) = &self.tabs[active_idx].layout_root {
                    paint_into_viewport(
                        pixmap,
                        layout_root,
                        chrome.viewport,
                        self.tabs[active_idx].scroll_y,
                        &mut self.glyphs,
                    );
                }

                let tab_titles: Vec<&str> =
                    self.tabs.iter().map(|t| t.page_title.as_str()).collect();
                let chrome_state = ChromeState {
                    tab_titles: &tab_titles,
                    active_tab: active_idx,
                    can_back: self.tabs[active_idx].can_go_back(),
                    can_forward: self.tabs[active_idx].can_go_forward(),
                    url_text: &self.url_input,
                    url_focused: self.url_focused,
                    cursor_pos: self.url_cursor,
                    hovered: self.hovered_action,
                    status_text: &self.tabs[active_idx].status_text,
                    hovered_href: self.hovered_href.as_deref(),
                };
                paint_chrome(pixmap, &chrome, &chrome_state, &mut self.glyphs);

                if let Ok(mut buffer) = surface.buffer_mut() {
                    let pixels = pixmap.pixels();
                    for (dst, src) in buffer.iter_mut().zip(pixels.iter()) {
                        let r = src.red() as u32;
                        let g = src.green() as u32;
                        let b = src.blue() as u32;
                        *dst = (r << 16) | (g << 8) | b;
                    }
                    let _ = buffer.present();
                }
            }
            _ => {}
        }
    }
}

fn main() -> Result<(), Box<dyn Error>> {
    let loaded = load_browser_fonts()?;
    let glyphs = GlyphCache::new(loaded.regular, loaded.bold, loaded.mono);

    let initial_url = env::args().nth(1);
    let session = BrowserSession::new(initial_url.as_deref());

    let event_loop = EventLoop::new()?;
    let mut app = BrowserApp::new(session, glyphs);
    event_loop.run_app(&mut app)?;
    Ok(())
}
