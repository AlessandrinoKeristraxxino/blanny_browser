//! CSS stylesheet parser, `@keyframes` animation engine, and style resolver for Blanny Browser.

use blanny_dom::{Document, ElementData, NodeId, NodeKind};
use std::collections::HashMap;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Color {
    pub r: u8,
    pub g: u8,
    pub b: u8,
    pub a: u8,
}

impl Color {
    pub const TRANSPARENT: Self = Self::rgba(0, 0, 0, 0);
    pub const BLACK: Self = Self::rgb(0, 0, 0);
    pub const WHITE: Self = Self::rgb(255, 255, 255);

    pub const fn rgb(r: u8, g: u8, b: u8) -> Self {
        Self { r, g, b, a: 255 }
    }

    pub const fn rgba(r: u8, g: u8, b: u8, a: u8) -> Self {
        Self { r, g, b, a }
    }

    pub fn lerp(self, other: Self, t: f32) -> Self {
        let t = t.clamp(0.0, 1.0);
        let mix = |a: u8, b: u8| -> u8 {
            ((a as f32) + ((b as f32) - (a as f32)) * t)
                .round()
                .clamp(0.0, 255.0) as u8
        };
        Self {
            r: mix(self.r, other.r),
            g: mix(self.g, other.g),
            b: mix(self.b, other.b),
            a: mix(self.a, other.a),
        }
    }

    pub fn with_opacity(self, opacity: f32) -> Self {
        let a = ((self.a as f32) * opacity.clamp(0.0, 1.0))
            .round()
            .clamp(0.0, 255.0) as u8;
        Self { a, ..self }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Transform2d {
    pub translate_x: f32,
    pub translate_y: f32,
    pub scale_x: f32,
    pub scale_y: f32,
}

impl Default for Transform2d {
    fn default() -> Self {
        Self {
            translate_x: 0.0,
            translate_y: 0.0,
            scale_x: 1.0,
            scale_y: 1.0,
        }
    }
}

impl Transform2d {
    pub fn lerp(self, other: Self, t: f32) -> Self {
        let mix = |a: f32, b: f32| a + (b - a) * t;
        Self {
            translate_x: mix(self.translate_x, other.translate_x),
            translate_y: mix(self.translate_y, other.translate_y),
            scale_x: mix(self.scale_x, other.scale_x),
            scale_y: mix(self.scale_y, other.scale_y),
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum Value {
    Keyword(String),
    Length(f32),
    Percent(f32),
    Number(f32),
    Color(Color),
    Transform(Transform2d),
    Auto,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Display {
    Block,
    Inline,
    InlineBlock,
    None,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TextAlign {
    Left,
    Center,
    Right,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FontFamily {
    Sans,
    Mono,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TimingFunction {
    Linear,
    Ease,
    EaseIn,
    EaseOut,
    EaseInOut,
}

impl TimingFunction {
    pub fn apply(self, t: f32) -> f32 {
        let t = t.clamp(0.0, 1.0);
        match self {
            Self::Linear => t,
            Self::EaseIn => t * t,
            Self::EaseOut => 1.0 - (1.0 - t) * (1.0 - t),
            Self::Ease | Self::EaseInOut => {
                if t < 0.5 {
                    2.0 * t * t
                } else {
                    1.0 - (-2.0 * t + 2.0).powi(2) / 2.0
                }
            }
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AnimationDirection {
    Normal,
    Reverse,
    Alternate,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FillMode {
    None,
    Forwards,
    Backwards,
    Both,
}

#[derive(Debug, Clone, PartialEq)]
pub struct KeyframeStop {
    pub offset: f32, // 0.0..=1.0
    pub declarations: Vec<Declaration>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct KeyframesRule {
    pub name: String,
    pub stops: Vec<KeyframeStop>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Stylesheet {
    pub rules: Vec<Rule>,
    pub keyframes: HashMap<String, KeyframesRule>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Rule {
    pub selectors: Vec<Selector>,
    pub declarations: Vec<Declaration>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Selector {
    pub parts: Vec<SimpleSelector>,
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct SimpleSelector {
    pub tag_name: Option<String>,
    pub id: Option<String>,
    pub classes: Vec<String>,
    pub universal: bool,
}

pub type Specificity = (usize, usize, usize);

impl Selector {
    pub fn specificity(&self) -> Specificity {
        let mut a = 0;
        let mut b = 0;
        let mut c = 0;
        for part in &self.parts {
            if part.id.is_some() {
                a += 1;
            }
            b += part.classes.len();
            if part.tag_name.is_some() {
                c += 1;
            }
        }
        (a, b, c)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Declaration {
    pub name: String,
    pub value: Value,
}

pub const USER_AGENT_CSS: &str = r#"
head, style, script, meta, link, title { display: none; }
html, body, div, section, article, header, footer, main, nav, aside,
p, h1, h2, h3, h4, h5, h6, ul, ol, li, pre, blockquote, hr { display: block; }
span, a, strong, b, em, i, code, small, label { display: inline; }

body {
    margin: 0;
    font-size: 16px;
    color: #0f172a;
    background-color: #ffffff;
}
h1 { font-size: 30px; font-weight: bold; margin: 0 0 12px 0; }
h2 { font-size: 22px; font-weight: bold; margin: 16px 0 8px 0; }
h3 { font-size: 18px; font-weight: bold; margin: 12px 0 6px 0; }
b, strong { font-weight: bold; }
p { margin: 0 0 12px 0; }
a { color: #2563eb; }
button {
    display: inline-block;
    background-color: #2563eb;
    color: #ffffff;
    padding: 8px 16px;
    border-radius: 8px;
    font-size: 14px;
    font-weight: bold;
    margin: 4px 4px 4px 0;
}
code {
    font-family: monospace;
    background-color: #f1f5f9;
    padding: 2px 6px;
    border-radius: 4px;
}
pre {
    font-family: monospace;
    background-color: #0f172a;
    color: #e2e8f0;
    padding: 14px 16px;
    border-radius: 8px;
    margin: 0 0 14px 0;
}
hr { height: 1px; background-color: #cbd5e1; margin: 16px 0; }
ul, ol { padding: 0 0 0 22px; margin: 0 0 12px 0; }
li { margin: 0 0 4px 0; }
"#;

pub fn parse_stylesheet(source: &str) -> Stylesheet {
    let cleaned = strip_css_comments(source);
    let mut rules = Vec::new();
    let mut keyframes = HashMap::new();
    let mut pos = 0usize;
    let bytes = cleaned.as_bytes();

    while pos < bytes.len() {
        let Some(open_rel) = cleaned[pos..].find('{') else {
            break;
        };
        let header = cleaned[pos..pos + open_rel].trim();
        let body_start = pos + open_rel + 1;
        let Some(body_end) = find_matching_brace(&cleaned, pos + open_rel) else {
            break;
        };
        let body = &cleaned[body_start..body_end];
        pos = body_end + 1;

        if let Some(kf_name) = header
            .strip_prefix("@keyframes")
            .or_else(|| header.strip_prefix("@-webkit-keyframes"))
        {
            let name = kf_name.trim().to_string();
            if !name.is_empty() {
                let stops = parse_keyframe_stops(body);
                keyframes.insert(name.clone(), KeyframesRule { name, stops });
            }
            continue;
        }

        if header.starts_with('@') {
            continue;
        }

        let selectors: Vec<Selector> = header
            .split(',')
            .filter_map(|s| parse_selector(s.trim()))
            .collect();
        if selectors.is_empty() {
            continue;
        }
        let declarations = parse_declarations(body);
        if !declarations.is_empty() {
            rules.push(Rule {
                selectors,
                declarations,
            });
        }
    }

    Stylesheet { rules, keyframes }
}

fn find_matching_brace(input: &str, open_idx: usize) -> Option<usize> {
    let mut depth = 0usize;
    for (rel, ch) in input[open_idx..].char_indices() {
        match ch {
            '{' => depth += 1,
            '}' => {
                depth -= 1;
                if depth == 0 {
                    return Some(open_idx + rel);
                }
            }
            _ => {}
        }
    }
    None
}

fn parse_keyframe_stops(body: &str) -> Vec<KeyframeStop> {
    let mut stops = Vec::new();
    let mut rest = body;
    while let Some(open) = rest.find('{') {
        let label = rest[..open].trim();
        let after = &rest[open + 1..];
        let Some(close) = after.find('}') else {
            break;
        };
        let decls = parse_declarations(&after[..close]);
        rest = &after[close + 1..];

        for part in label.split(',') {
            let p = part.trim().to_ascii_lowercase();
            let offset = if p == "from" {
                Some(0.0)
            } else if p == "to" {
                Some(1.0)
            } else if let Some(pct) = p.strip_suffix('%') {
                pct.trim().parse::<f32>().ok().map(|v| (v / 100.0).clamp(0.0, 1.0))
            } else {
                None
            };
            if let Some(off) = offset {
                stops.push(KeyframeStop {
                    offset: off,
                    declarations: decls.clone(),
                });
            }
        }
    }
    stops.sort_by(|a, b| a.offset.partial_cmp(&b.offset).unwrap_or(std::cmp::Ordering::Equal));
    stops
}

fn strip_css_comments(source: &str) -> String {
    let mut out = String::with_capacity(source.len());
    let mut rest = source;
    while let Some(start) = rest.find("/*") {
        out.push_str(&rest[..start]);
        if let Some(end) = rest[start + 2..].find("*/") {
            rest = &rest[start + 2 + end + 2..];
        } else {
            rest = "";
            break;
        }
    }
    out.push_str(rest);
    out
}

fn parse_selector(input: &str) -> Option<Selector> {
    if input.is_empty() {
        return None;
    }
    let parts: Vec<SimpleSelector> = input
        .split_whitespace()
        .filter_map(parse_simple_selector)
        .collect();
    if parts.is_empty() {
        None
    } else {
        Some(Selector { parts })
    }
}

fn parse_simple_selector(token: &str) -> Option<SimpleSelector> {
    if token.is_empty() {
        return None;
    }
    if token == "*" {
        return Some(SimpleSelector {
            universal: true,
            ..Default::default()
        });
    }

    let mut sel = SimpleSelector::default();
    let mut mode = 't';
    let mut buf = String::new();

    let flush = |sel: &mut SimpleSelector, mode: char, buf: &mut String| {
        if buf.is_empty() {
            return;
        }
        let text = std::mem::take(buf);
        match mode {
            '#' => sel.id = Some(text),
            '.' => sel.classes.push(text),
            _ => sel.tag_name = Some(text.to_ascii_lowercase()),
        }
    };

    for (_, ch) in token.char_indices() {
        match ch {
            '#' | '.' => {
                flush(&mut sel, mode, &mut buf);
                mode = ch;
            }
            ':' => {
                flush(&mut sel, mode, &mut buf);
                break;
            }
            _ => buf.push(ch),
        }
    }
    flush(&mut sel, mode, &mut buf);

    if sel.tag_name.is_none() && sel.id.is_none() && sel.classes.is_empty() && !sel.universal {
        None
    } else {
        Some(sel)
    }
}

pub fn parse_declarations(input: &str) -> Vec<Declaration> {
    let mut declarations = Vec::new();
    for raw_decl in input.split(';') {
        let Some((raw_name, raw_val)) = raw_decl.split_once(':') else {
            continue;
        };
        let name = raw_name.trim().to_ascii_lowercase();
        let val = raw_val.trim();
        if name.is_empty() || val.is_empty() {
            continue;
        }
        expand_declaration(&name, val, &mut declarations);
    }
    declarations
}

fn expand_declaration(name: &str, raw_val: &str, out: &mut Vec<Declaration>) {
    match name {
        "margin" | "padding" => {
            let parts: Vec<Value> = raw_val
                .split_whitespace()
                .filter_map(parse_value)
                .collect();
            let (top, right, bottom, left) = match parts.as_slice() {
                [a] => (a.clone(), a.clone(), a.clone(), a.clone()),
                [v, h] => (v.clone(), h.clone(), v.clone(), h.clone()),
                [t, h, b] => (t.clone(), h.clone(), b.clone(), h.clone()),
                [t, r, b, l, ..] => (t.clone(), r.clone(), b.clone(), l.clone()),
                _ => return,
            };
            out.push(Declaration {
                name: format!("{name}-top"),
                value: top,
            });
            out.push(Declaration {
                name: format!("{name}-right"),
                value: right,
            });
            out.push(Declaration {
                name: format!("{name}-bottom"),
                value: bottom,
            });
            out.push(Declaration {
                name: format!("{name}-left"),
                value: left,
            });
        }
        "background" => {
            if let Some(color) = parse_color(raw_val) {
                out.push(Declaration {
                    name: "background-color".to_string(),
                    value: Value::Color(color),
                });
            } else {
                for token in raw_val.split_whitespace() {
                    if let Some(color) = parse_color(token) {
                        out.push(Declaration {
                            name: "background-color".to_string(),
                            value: Value::Color(color),
                        });
                        break;
                    }
                }
            }
        }
        "border" => {
            if raw_val.eq_ignore_ascii_case("none") {
                out.push(Declaration {
                    name: "border-width".to_string(),
                    value: Value::Length(0.0),
                });
                return;
            }
            for token in raw_val.split_whitespace() {
                if let Some(color) = parse_color(token) {
                    out.push(Declaration {
                        name: "border-color".to_string(),
                        value: Value::Color(color),
                    });
                } else if let Some(len @ Value::Length(_)) = parse_length(token) {
                    out.push(Declaration {
                        name: "border-width".to_string(),
                        value: len,
                    });
                }
            }
        }
        "opacity" => {
            if let Ok(v) = raw_val.trim().parse::<f32>() {
                out.push(Declaration {
                    name: "opacity".to_string(),
                    value: Value::Number(v.clamp(0.0, 1.0)),
                });
            }
        }
        "transform" => {
            if let Some(tr) = parse_transform(raw_val) {
                out.push(Declaration {
                    name: "transform".to_string(),
                    value: Value::Transform(tr),
                });
            }
        }
        "animation" => {
            expand_animation_shorthand(raw_val, out);
        }
        "animation-duration" | "animation-delay" => {
            if let Some(secs) = parse_duration_secs(raw_val) {
                out.push(Declaration {
                    name: name.to_string(),
                    value: Value::Number(secs),
                });
            }
        }
        "animation-iteration-count" => {
            let lower = raw_val.trim().to_ascii_lowercase();
            if lower == "infinite" {
                out.push(Declaration {
                    name: name.to_string(),
                    value: Value::Keyword("infinite".to_string()),
                });
            } else if let Ok(n) = lower.parse::<f32>() {
                out.push(Declaration {
                    name: name.to_string(),
                    value: Value::Number(n.max(0.0)),
                });
            }
        }
        _ => {
            if let Some(value) = parse_value(raw_val) {
                out.push(Declaration {
                    name: name.to_string(),
                    value,
                });
            }
        }
    }
}

fn expand_animation_shorthand(raw_val: &str, out: &mut Vec<Declaration>) {
    let mut seen_duration = false;
    let mut name_set = false;
    for tok in raw_val.split_whitespace() {
        let lower = tok.to_ascii_lowercase();
        if matches!(
            lower.as_str(),
            "linear" | "ease" | "ease-in" | "ease-out" | "ease-in-out"
        ) {
            out.push(Declaration {
                name: "animation-timing-function".to_string(),
                value: Value::Keyword(lower),
            });
        } else if lower == "infinite" {
            out.push(Declaration {
                name: "animation-iteration-count".to_string(),
                value: Value::Keyword("infinite".to_string()),
            });
        } else if matches!(lower.as_str(), "normal" | "reverse" | "alternate") {
            out.push(Declaration {
                name: "animation-direction".to_string(),
                value: Value::Keyword(lower),
            });
        } else if matches!(lower.as_str(), "none" | "forwards" | "backwards" | "both") && name_set {
            out.push(Declaration {
                name: "animation-fill-mode".to_string(),
                value: Value::Keyword(lower),
            });
        } else if let Some(secs) = parse_duration_secs(&lower) {
            let prop = if !seen_duration {
                seen_duration = true;
                "animation-duration"
            } else {
                "animation-delay"
            };
            out.push(Declaration {
                name: prop.to_string(),
                value: Value::Number(secs),
            });
        } else if let Ok(n) = lower.parse::<f32>() {
            out.push(Declaration {
                name: "animation-iteration-count".to_string(),
                value: Value::Number(n.max(0.0)),
            });
        } else if !name_set {
            name_set = true;
            out.push(Declaration {
                name: "animation-name".to_string(),
                value: Value::Keyword(tok.to_string()),
            });
        }
    }
}

fn parse_duration_secs(raw: &str) -> Option<f32> {
    let lower = raw.trim().to_ascii_lowercase();
    if let Some(ms) = lower.strip_suffix("ms") {
        return ms.trim().parse::<f32>().ok().map(|v| (v / 1000.0).max(0.0));
    }
    if let Some(s) = lower.strip_suffix('s') {
        return s.trim().parse::<f32>().ok().map(|v| v.max(0.0));
    }
    None
}

fn parse_transform(raw: &str) -> Option<Transform2d> {
    let mut tr = Transform2d::default();
    let mut matched = false;
    for part in raw.split(')') {
        let p = part.trim();
        let Some((func, arg)) = p.split_once('(') else {
            continue;
        };
        let fname = func.trim().to_ascii_lowercase();
        let val_str = arg.trim();
        match fname.as_str() {
            "translatex" => {
                if let Some(Value::Length(px)) = parse_length(val_str) {
                    tr.translate_x = px;
                    matched = true;
                }
            }
            "translatey" => {
                if let Some(Value::Length(px)) = parse_length(val_str) {
                    tr.translate_y = px;
                    matched = true;
                }
            }
            "translate" => {
                let coords: Vec<&str> = val_str.split(',').collect();
                if let Some(Value::Length(x)) = coords.first().and_then(|s| parse_length(s)) {
                    tr.translate_x = x;
                    matched = true;
                }
                if let Some(Value::Length(y)) = coords.get(1).and_then(|s| parse_length(s)) {
                    tr.translate_y = y;
                    matched = true;
                }
            }
            "scale" => {
                if let Ok(s) = val_str.parse::<f32>() {
                    tr.scale_x = s;
                    tr.scale_y = s;
                    matched = true;
                }
            }
            _ => {}
        }
    }
    matched.then_some(tr)
}

pub fn parse_value(raw: &str) -> Option<Value> {
    let val = raw.trim();
    if val.is_empty() {
        return None;
    }
    if val.eq_ignore_ascii_case("auto") {
        return Some(Value::Auto);
    }
    if let Some(color) = parse_color(val) {
        return Some(Value::Color(color));
    }
    if let Some(pct) = val.strip_suffix('%')
        && let Ok(n) = pct.trim().parse::<f32>()
    {
        return Some(Value::Percent(n));
    }
    if let Some(len) = parse_length(val) {
        return Some(len);
    }
    Some(Value::Keyword(val.to_ascii_lowercase()))
}

fn parse_length(val: &str) -> Option<Value> {
    let lower = val.trim().to_ascii_lowercase();
    if let Some(num) = lower.strip_suffix("px") {
        return num.trim().parse::<f32>().ok().map(Value::Length);
    }
    if let Some(num) = lower.strip_suffix("rem") {
        return num
            .trim()
            .parse::<f32>()
            .ok()
            .map(|r| Value::Length(r * 16.0));
    }
    if let Some(num) = lower.strip_suffix("em") {
        return num
            .trim()
            .parse::<f32>()
            .ok()
            .map(|e| Value::Length(e * 16.0));
    }
    lower.parse::<f32>().ok().map(Value::Length)
}

pub fn parse_color(raw: &str) -> Option<Color> {
    let val = raw.trim();
    if let Some(hex) = val.strip_prefix('#') {
        return parse_hex_color(hex);
    }
    let lower = val.to_ascii_lowercase();
    if let Some(inner) = lower.strip_prefix("rgb(").and_then(|s| s.strip_suffix(')')) {
        let nums: Vec<u8> = inner
            .split(',')
            .filter_map(|p| p.trim().parse::<f32>().ok())
            .map(|n| n.clamp(0.0, 255.0) as u8)
            .collect();
        if nums.len() == 3 {
            return Some(Color::rgb(nums[0], nums[1], nums[2]));
        }
    }
    if let Some(inner) = lower.strip_prefix("rgba(").and_then(|s| s.strip_suffix(')')) {
        let parts: Vec<&str> = inner.split(',').collect();
        if parts.len() == 4 {
            let r = parts[0].trim().parse::<f32>().ok()?.clamp(0.0, 255.0) as u8;
            let g = parts[1].trim().parse::<f32>().ok()?.clamp(0.0, 255.0) as u8;
            let b = parts[2].trim().parse::<f32>().ok()?.clamp(0.0, 255.0) as u8;
            let a_raw = parts[3].trim().parse::<f32>().ok()?;
            let a = if a_raw <= 1.0 {
                (a_raw.clamp(0.0, 1.0) * 255.0).round() as u8
            } else {
                a_raw.clamp(0.0, 255.0) as u8
            };
            return Some(Color::rgba(r, g, b, a));
        }
    }
    match lower.as_str() {
        "transparent" => Some(Color::TRANSPARENT),
        "black" => Some(Color::BLACK),
        "white" => Some(Color::WHITE),
        "red" => Some(Color::rgb(239, 68, 68)),
        "green" => Some(Color::rgb(16, 185, 129)),
        "blue" => Some(Color::rgb(59, 130, 246)),
        "yellow" => Some(Color::rgb(245, 158, 11)),
        "gray" | "grey" => Some(Color::rgb(100, 116, 139)),
        "orange" => Some(Color::rgb(249, 115, 22)),
        "purple" => Some(Color::rgb(168, 85, 247)),
        "cyan" => Some(Color::rgb(6, 182, 212)),
        _ => None,
    }
}

fn parse_hex_color(hex: &str) -> Option<Color> {
    match hex.len() {
        3 => {
            let r = u8::from_str_radix(&hex[0..1], 16).ok()? * 17;
            let g = u8::from_str_radix(&hex[1..2], 16).ok()? * 17;
            let b = u8::from_str_radix(&hex[2..3], 16).ok()? * 17;
            Some(Color::rgb(r, g, b))
        }
        6 => {
            let r = u8::from_str_radix(&hex[0..2], 16).ok()?;
            let g = u8::from_str_radix(&hex[2..4], 16).ok()?;
            let b = u8::from_str_radix(&hex[4..6], 16).ok()?;
            Some(Color::rgb(r, g, b))
        }
        8 => {
            let r = u8::from_str_radix(&hex[0..2], 16).ok()?;
            let g = u8::from_str_radix(&hex[2..4], 16).ok()?;
            let b = u8::from_str_radix(&hex[4..6], 16).ok()?;
            let a = u8::from_str_radix(&hex[6..8], 16).ok()?;
            Some(Color::rgba(r, g, b, a))
        }
        _ => None,
    }
}

#[derive(Debug, Clone, Default)]
pub struct ComputedStyle {
    pub values: HashMap<String, Value>,
}

impl ComputedStyle {
    pub fn value(&self, name: &str) -> Option<&Value> {
        self.values.get(name)
    }

    pub fn display(&self) -> Display {
        match self.value("display") {
            Some(Value::Keyword(k)) => match k.as_str() {
                "none" => Display::None,
                "block" => Display::Block,
                "inline-block" => Display::InlineBlock,
                _ => Display::Inline,
            },
            _ => Display::Inline,
        }
    }

    pub fn lookup_length(&self, name: &str, default: f32) -> f32 {
        match self.value(name) {
            Some(Value::Length(px)) => *px,
            _ => default,
        }
    }

    pub fn lookup_color(&self, name: &str) -> Option<Color> {
        match self.value(name) {
            Some(Value::Color(c)) => Some(*c),
            _ => None,
        }
    }

    pub fn opacity(&self) -> f32 {
        match self.value("opacity") {
            Some(Value::Number(v)) => v.clamp(0.0, 1.0),
            Some(Value::Length(v)) => v.clamp(0.0, 1.0),
            _ => 1.0,
        }
    }

    pub fn transform(&self) -> Transform2d {
        match self.value("transform") {
            Some(Value::Transform(t)) => *t,
            _ => Transform2d::default(),
        }
    }

    pub fn is_bold(&self) -> bool {
        match self.value("font-weight") {
            Some(Value::Keyword(k)) => k == "bold" || k == "bolder",
            Some(Value::Length(w)) | Some(Value::Number(w)) => *w >= 600.0,
            _ => false,
        }
    }

    pub fn font_family(&self) -> FontFamily {
        match self.value("font-family") {
            Some(Value::Keyword(k)) if k.contains("mono") || k.contains("consol") => {
                FontFamily::Mono
            }
            _ => FontFamily::Sans,
        }
    }

    pub fn is_auto(&self, name: &str) -> bool {
        matches!(self.value(name), Some(Value::Auto))
    }

    pub fn text_align(&self) -> TextAlign {
        match self.value("text-align") {
            Some(Value::Keyword(k)) if k == "center" => TextAlign::Center,
            Some(Value::Keyword(k)) if k == "right" => TextAlign::Right,
            _ => TextAlign::Left,
        }
    }
}

#[derive(Debug, Clone)]
pub struct StyledDocument {
    styles: Vec<ComputedStyle>,
    keyframes: HashMap<String, KeyframesRule>,
}

impl StyledDocument {
    pub fn get(&self, id: NodeId) -> &ComputedStyle {
        &self.styles[id.index()]
    }

    /// Evaluates active CSS `@keyframes` animations at `elapsed_secs`, returning
    /// `(animated_styled_document, has_running_animations)`.
    pub fn evaluate_animations(&self, elapsed_secs: f32) -> (Self, bool) {
        let mut out_styles = self.styles.clone();
        let mut any_running = false;

        for style in &mut out_styles {
            let Some(Value::Keyword(anim_name)) = style.value("animation-name").cloned() else {
                continue;
            };
            if anim_name == "none" {
                continue;
            }
            let Some(kf) = self.keyframes.get(&anim_name) else {
                continue;
            };
            if kf.stops.is_empty() {
                continue;
            }

            let duration = match style.value("animation-duration") {
                Some(Value::Number(d)) if *d > 0.0 => *d,
                _ => continue,
            };
            let delay = match style.value("animation-delay") {
                Some(Value::Number(d)) => *d,
                _ => 0.0,
            };
            let infinite = matches!(
                style.value("animation-iteration-count"),
                Some(Value::Keyword(k)) if k == "infinite"
            );
            let iterations = match style.value("animation-iteration-count") {
                Some(Value::Number(n)) => *n,
                _ => 1.0,
            };
            let direction = match style.value("animation-direction") {
                Some(Value::Keyword(k)) if k == "reverse" => AnimationDirection::Reverse,
                Some(Value::Keyword(k)) if k == "alternate" => AnimationDirection::Alternate,
                _ => AnimationDirection::Normal,
            };
            let timing = match style.value("animation-timing-function") {
                Some(Value::Keyword(k)) => match k.as_str() {
                    "linear" => TimingFunction::Linear,
                    "ease-in" => TimingFunction::EaseIn,
                    "ease-out" => TimingFunction::EaseOut,
                    "ease-in-out" => TimingFunction::EaseInOut,
                    _ => TimingFunction::Ease,
                },
                _ => TimingFunction::Ease,
            };
            let fill = match style.value("animation-fill-mode") {
                Some(Value::Keyword(k)) => match k.as_str() {
                    "forwards" => FillMode::Forwards,
                    "backwards" => FillMode::Backwards,
                    "both" => FillMode::Both,
                    _ => FillMode::None,
                },
                _ => FillMode::None,
            };

            let active_time = elapsed_secs - delay;
            if active_time < 0.0 {
                any_running = true;
                if matches!(fill, FillMode::Backwards | FillMode::Both) {
                    apply_keyframe_progress(style, kf, 0.0);
                }
                continue;
            }

            let total_dur = if infinite {
                f32::INFINITY
            } else {
                duration * iterations
            };

            if active_time >= total_dur {
                if matches!(fill, FillMode::Forwards | FillMode::Both) {
                    let final_raw = match direction {
                        AnimationDirection::Reverse => 0.0,
                        AnimationDirection::Alternate if (iterations.ceil() as u32).is_multiple_of(2) => {
                            0.0
                        }
                        _ => 1.0,
                    };
                    apply_keyframe_progress(style, kf, timing.apply(final_raw));
                }
                continue;
            }

            any_running = true;
            let iter_idx = (active_time / duration).floor() as u32;
            let iter_frac = (active_time % duration) / duration;
            let directed = match direction {
                AnimationDirection::Normal => iter_frac,
                AnimationDirection::Reverse => 1.0 - iter_frac,
                AnimationDirection::Alternate => {
                    if iter_idx.is_multiple_of(2) {
                        iter_frac
                    } else {
                        1.0 - iter_frac
                    }
                }
            };
            apply_keyframe_progress(style, kf, timing.apply(directed));
        }

        (
            Self {
                styles: out_styles,
                keyframes: self.keyframes.clone(),
            },
            any_running,
        )
    }
}

fn apply_keyframe_progress(style: &mut ComputedStyle, kf: &KeyframesRule, progress: f32) {
    let p = progress.clamp(0.0, 1.0);
    // Collect every animated property mentioned across stops.
    let mut props: Vec<String> = Vec::new();
    for stop in &kf.stops {
        for decl in &stop.declarations {
            if !props.contains(&decl.name) {
                props.push(decl.name.clone());
            }
        }
    }

    for prop in props {
        let mut prev: Option<(f32, &Value)> = None;
        let mut next: Option<(f32, &Value)> = None;
        for stop in &kf.stops {
            if let Some(decl) = stop.declarations.iter().find(|d| d.name == prop) {
                if stop.offset <= p {
                    prev = Some((stop.offset, &decl.value));
                }
                if stop.offset >= p && next.is_none() {
                    next = Some((stop.offset, &decl.value));
                }
            }
        }

        let interpolated = match (prev, next) {
            (Some((t0, v0)), Some((t1, v1))) if (t1 - t0).abs() > 1e-5 => {
                let local_t = ((p - t0) / (t1 - t0)).clamp(0.0, 1.0);
                interpolate_value(v0, v1, local_t)
            }
            (Some((_, v)), _) | (_, Some((_, v))) => Some(v.clone()),
            (None, None) => None,
        };
        if let Some(val) = interpolated {
            style.values.insert(prop, val);
        }
    }
}

fn interpolate_value(a: &Value, b: &Value, t: f32) -> Option<Value> {
    match (a, b) {
        (Value::Color(c0), Value::Color(c1)) => Some(Value::Color(c0.lerp(*c1, t))),
        (Value::Length(l0), Value::Length(l1)) => Some(Value::Length(l0 + (l1 - l0) * t)),
        (Value::Number(n0), Value::Number(n1)) => Some(Value::Number(n0 + (n1 - n0) * t)),
        (Value::Percent(p0), Value::Percent(p1)) => Some(Value::Percent(p0 + (p1 - p0) * t)),
        (Value::Transform(t0), Value::Transform(t1)) => Some(Value::Transform(t0.lerp(*t1, t))),
        _ => Some(if t < 0.5 { a.clone() } else { b.clone() }),
    }
}

pub fn resolve_styles(doc: &Document, extra_stylesheets: &[Stylesheet]) -> StyledDocument {
    let ua_sheet = parse_stylesheet(USER_AGENT_CSS);
    let mut author_sheets: Vec<Stylesheet> = doc
        .collect_style_blocks()
        .into_iter()
        .map(|css| parse_stylesheet(&css))
        .collect();
    author_sheets.extend(extra_stylesheets.iter().cloned());

    let mut keyframes = ua_sheet.keyframes.clone();
    for sheet in &author_sheets {
        for (name, kf) in &sheet.keyframes {
            keyframes.insert(name.clone(), kf.clone());
        }
    }

    let mut styles = vec![ComputedStyle::default(); doc.len()];
    resolve_node(
        doc,
        doc.root(),
        &ua_sheet,
        &author_sheets,
        &ComputedStyle::default(),
        &mut styles,
    );

    StyledDocument { styles, keyframes }
}

const INHERITED_PROPS: &[&str] = &[
    "color",
    "font-size",
    "font-weight",
    "font-family",
    "line-height",
    "text-align",
];

fn resolve_node(
    doc: &Document,
    node_id: NodeId,
    ua_sheet: &Stylesheet,
    author_sheets: &[Stylesheet],
    parent_style: &ComputedStyle,
    out: &mut [ComputedStyle],
) {
    let Some(node) = doc.get(node_id) else {
        return;
    };

    let mut computed = ComputedStyle::default();
    for &prop in INHERITED_PROPS {
        if let Some(v) = parent_style.values.get(prop) {
            computed.values.insert(prop.to_string(), v.clone());
        }
    }

    if let NodeKind::Element(elem) = &node.kind {
        let mut matched: Vec<(u8, Specificity, usize, &[Declaration])> = Vec::new();
        let mut order = 0usize;

        for rule in &ua_sheet.rules {
            if let Some(spec) = best_matching_specificity(doc, node_id, elem, &rule.selectors) {
                matched.push((0, spec, order, &rule.declarations));
            }
            order += 1;
        }

        for sheet in author_sheets {
            for rule in &sheet.rules {
                if let Some(spec) = best_matching_specificity(doc, node_id, elem, &rule.selectors) {
                    matched.push((1, spec, order, &rule.declarations));
                }
                order += 1;
            }
        }

        matched.sort_by_key(|(origin, spec, ord, _)| (*origin, *spec, *ord));

        for (_, _, _, decls) in matched {
            for decl in decls {
                computed
                    .values
                    .insert(decl.name.clone(), decl.value.clone());
            }
        }

        if let Some(inline) = elem.attr("style") {
            for decl in parse_declarations(inline) {
                computed.values.insert(decl.name, decl.value);
            }
        }
    }

    out[node_id.index()] = computed.clone();

    for &child_id in &node.children {
        resolve_node(doc, child_id, ua_sheet, author_sheets, &computed, out);
    }
}

fn best_matching_specificity(
    doc: &Document,
    node_id: NodeId,
    elem: &ElementData,
    selectors: &[Selector],
) -> Option<Specificity> {
    selectors
        .iter()
        .filter(|sel| matches_selector(doc, node_id, elem, sel))
        .map(Selector::specificity)
        .max()
}

fn matches_selector(
    doc: &Document,
    node_id: NodeId,
    elem: &ElementData,
    selector: &Selector,
) -> bool {
    let Some((last, ancestors)) = selector.parts.split_last() else {
        return false;
    };
    if !matches_simple(elem, last) {
        return false;
    }
    if ancestors.is_empty() {
        return true;
    }

    let mut cursor = doc.get(node_id).and_then(|n| n.parent);
    for part in ancestors.iter().rev() {
        let mut found = false;
        while let Some(anc_id) = cursor {
            let Some(anc_node) = doc.get(anc_id) else {
                break;
            };
            cursor = anc_node.parent;
            if let Some(anc_elem) = anc_node.as_element()
                && matches_simple(anc_elem, part)
            {
                found = true;
                break;
            }
        }
        if !found {
            return false;
        }
    }
    true
}

fn matches_simple(elem: &ElementData, simple: &SimpleSelector) -> bool {
    if simple.universal {
        return true;
    }
    if let Some(ref tag) = simple.tag_name
        && elem.tag_name != *tag
    {
        return false;
    }
    if let Some(ref id) = simple.id
        && elem.id() != Some(id.as_str())
    {
        return false;
    }
    for cls in &simple.classes {
        if !elem.has_class(cls) {
            return false;
        }
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;
    use blanny_dom::AttrMap;

    #[test]
    fn resolves_cascade_specificity_and_keyframes_animation() {
        let mut doc = Document::new();
        let mut attrs = AttrMap::new();
        attrs.insert("id".into(), "box".into());
        attrs.insert("class".into(), "card".into());
        let div = doc.create_element("div", attrs);
        doc.append_child(doc.root(), div);

        let sheet = parse_stylesheet(
            r#"
            @keyframes pulse {
                0% { background-color: #000000; opacity: 0.2; }
                100% { background-color: #ffffff; opacity: 1.0; }
            }
            .card { animation: pulse 2s linear infinite; }
            "#,
        );
        let styled = resolve_styles(&doc, &[sheet]);
        let (mid, running) = styled.evaluate_animations(1.0);
        assert!(running);
        let st = mid.get(div);
        assert!((st.opacity() - 0.6).abs() < 0.05);
        let bg = st.lookup_color("background-color").unwrap();
        assert!((bg.r as i32 - 128).abs() <= 2);
    }
}
