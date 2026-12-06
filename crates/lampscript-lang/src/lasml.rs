//! Compiler for `.lasml` markup & style components (following `SYNTAX.md`)
//! lowering into HTML + CSS + LampScript `.las` logic.

#[derive(Debug, Clone)]
pub struct LasmlBundle {
    pub html: String,
    pub las_script: String,
}

/// Lowers `.lasml` component/style source into renderable HTML + extracted `.las` event handlers.
pub fn compile_lasml_to_html(source: &str) -> LasmlBundle {
    let mut p = LasmlParser {
        input: source,
        pos: 0,
        body_html: String::new(),
        css_rules: String::new(),
        las_code: String::new(),
        auto_id_counter: 0,
    };
    p.parse_all();

    let html = format!(
        "<!DOCTYPE html>\n<html>\n<head>\n  <title>LampScript Component</title>\n  <style>\n{}\n  </style>\n</head>\n<body>\n{}\n</body>\n</html>",
        p.css_rules, p.body_html
    );

    LasmlBundle {
        html,
        las_script: p.las_code,
    }
}

struct LasmlParser<'a> {
    input: &'a str,
    pos: usize,
    body_html: String,
    css_rules: String,
    las_code: String,
    auto_id_counter: usize,
}

impl<'a> LasmlParser<'a> {
    fn rest(&self) -> &'a str {
        &self.input[self.pos..]
    }

    fn eof(&self) -> bool {
        self.pos >= self.input.len()
    }

    fn skip_ws_and_comments(&mut self) {
        while !self.eof() {
            let r = self.rest();
            if let Some(ch) = r.chars().next()
                && ch.is_whitespace()
            {
                self.pos += ch.len_utf8();
                continue;
            }
            if r.starts_with("//") {
                if let Some(nl) = r.find('\n') {
                    self.pos += nl + 1;
                } else {
                    self.pos = self.input.len();
                }
                continue;
            }
            break;
        }
    }

    fn parse_all(&mut self) {
        while !self.eof() {
            self.skip_ws_and_comments();
            if self.eof() {
                break;
            }
            if self.rest().starts_with("</") {
                if let Some(gt) = self.rest().find('>') {
                    let tag = self.rest()[2..gt].trim().to_ascii_lowercase();
                    self.pos += gt + 1;
                    if tag != "export" {
                        self.body_html.push_str(&format!("</{tag}>\n"));
                    }
                } else {
                    break;
                }
                continue;
            }
            if self.rest().starts_with('<') {
                self.parse_tag();
                continue;
            }
            // Top-level directives inside <export>, e.g. `load style::style;`
            if let Some(line_end) = self.rest().find(['\n', '<']) {
                let text = self.rest()[..line_end].trim();
                self.pos += line_end;
                if text.starts_with("load ") {
                    self.las_code.push_str(text);
                    self.las_code.push('\n');
                }
            } else {
                break;
            }
        }
    }

    fn parse_tag(&mut self) {
        self.pos += 1; // '<'
        let tag = self.consume_ident().to_ascii_lowercase();
        let mut id_attr: Option<String> = None;
        let mut text_content: Option<String> = None;
        let mut inline_css = String::new();
        let mut element_target: Option<String> = None;
        let mut on_click_body: Option<String> = None;
        let mut extra_attrs = Vec::new();
        let mut self_closing = false;

        while !self.eof() {
            self.skip_ws_and_comments();
            if self.rest().starts_with("/>") {
                self.pos += 2;
                self_closing = true;
                break;
            }
            if self.rest().starts_with('>') {
                self.pos += 1;
                break;
            }
            if self.rest().starts_with('@') {
                self.pos += 1;
                let dir = self.consume_ident_with_dots();
                self.skip_ws_and_comments();
                match dir.as_str() {
                    "id" => {
                        id_attr = self.parse_attr_str();
                    }
                    "text" => {
                        text_content = self.parse_attr_str();
                    }
                    "element" => {
                        element_target = self.parse_attr_str();
                    }
                    "style" => {
                        if let Some(tokens) = self.parse_bracket_list() {
                            inline_css = lasml_style_tokens_to_css(&tokens);
                        }
                    }
                    "on.click" => {
                        on_click_body = self.parse_brace_body();
                    }
                    _ => {
                        let _ = self.parse_attr_str();
                    }
                }
            } else {
                let name = self.consume_ident_with_dots();
                if name.is_empty() {
                    self.pos += 1;
                    continue;
                }
                self.skip_ws_and_comments();
                if self.rest().starts_with('=') {
                    self.pos += 1;
                    if let Some(v) = self.parse_attr_str() {
                        extra_attrs.push((name, v));
                    }
                }
            }
        }

        if tag == "export" {
            return;
        }

        if tag == "style" {
            let selector = match element_target.as_deref() {
                Some("__body__") => "body",
                Some(other) => other,
                None => "body",
            };
            if !inline_css.is_empty() {
                self.css_rules
                    .push_str(&format!("{selector} {{ {inline_css} }}\n"));
            }
            return;
        }

        if let Some(click_las) = on_click_body {
            let elem_id = id_attr.get_or_insert_with(|| {
                let id = format!("las_btn_{}", self.auto_id_counter);
                self.auto_id_counter += 1;
                id
            });
            self.las_code
                .push_str(&format!("{elem_id}.on(\"click\", () {{\n{click_las}\n}});\n"));
        }

        let mut open = format!("<{tag}");
        if let Some(id) = &id_attr {
            open.push_str(&format!(" id=\"{}\"", escape_attr(id)));
        }
        if !inline_css.is_empty() {
            open.push_str(&format!(" style=\"{}\"", escape_attr(&inline_css)));
        }
        for (k, v) in extra_attrs {
            open.push_str(&format!(" {k}=\"{}\"", escape_attr(&v)));
        }
        open.push('>');
        self.body_html.push_str(&open);
        if let Some(txt) = text_content {
            self.body_html.push_str(&escape_html(&txt));
        } else if tag == "button" && self_closing {
            self.body_html.push_str("Button");
        }
        if self_closing {
            self.body_html.push_str(&format!("</{tag}>\n"));
        }
    }

    fn consume_ident(&mut self) -> String {
        let start = self.pos;
        while let Some(ch) = self.rest().chars().next() {
            if ch.is_ascii_alphanumeric() || ch == '_' || ch == '-' {
                self.pos += ch.len_utf8();
            } else {
                break;
            }
        }
        self.input[start..self.pos].to_string()
    }

    fn consume_ident_with_dots(&mut self) -> String {
        let start = self.pos;
        while let Some(ch) = self.rest().chars().next() {
            if ch.is_ascii_alphanumeric() || matches!(ch, '_' | '-' | '.') {
                self.pos += ch.len_utf8();
            } else {
                break;
            }
        }
        self.input[start..self.pos].to_string()
    }

    fn parse_attr_str(&mut self) -> Option<String> {
        self.skip_ws_and_comments();
        let r = self.rest();
        if r.starts_with('=') {
            self.pos += 1;
            self.skip_ws_and_comments();
            return self.consume_quoted_string();
        }
        if r.starts_with('(') {
            self.pos += 1;
            self.skip_ws_and_comments();
            let val = self.consume_quoted_string();
            self.skip_ws_and_comments();
            if self.rest().starts_with(')') {
                self.pos += 1;
            }
            return val;
        }
        None
    }

    fn consume_quoted_string(&mut self) -> Option<String> {
        let quote = self.rest().chars().next()?;
        if quote != '"' && quote != '\'' {
            return None;
        }
        self.pos += 1;
        let start = self.pos;
        while let Some(ch) = self.rest().chars().next() {
            if ch == quote {
                let s = self.input[start..self.pos].to_string();
                self.pos += 1;
                return Some(s);
            }
            self.pos += ch.len_utf8();
        }
        Some(self.input[start..].to_string())
    }

    fn parse_bracket_list(&mut self) -> Option<Vec<String>> {
        self.skip_ws_and_comments();
        if !self.rest().starts_with('[') {
            return None;
        }
        self.pos += 1;
        let start = self.pos;
        while let Some(ch) = self.rest().chars().next() {
            if ch == ']' {
                let raw = &self.input[start..self.pos];
                self.pos += 1;
                return Some(
                    raw.split(',')
                        .map(|t| t.trim().to_string())
                        .filter(|t| !t.is_empty())
                        .collect(),
                );
            }
            self.pos += ch.len_utf8();
        }
        None
    }

    fn parse_brace_body(&mut self) -> Option<String> {
        self.skip_ws_and_comments();
        if !self.rest().starts_with('{') {
            return None;
        }
        self.pos += 1;
        let start = self.pos;
        let mut depth = 1usize;
        let mut in_str: Option<char> = None;
        while let Some(ch) = self.rest().chars().next() {
            self.pos += ch.len_utf8();
            if let Some(q) = in_str {
                if ch == q {
                    in_str = None;
                }
                continue;
            }
            if ch == '"' || ch == '\'' {
                in_str = Some(ch);
                continue;
            }
            if ch == '{' {
                depth += 1;
            } else if ch == '}' {
                depth -= 1;
                if depth == 0 {
                    return Some(self.input[start..self.pos - 1].to_string());
                }
            }
        }
        None
    }
}

pub fn lasml_style_tokens_to_css(tokens: &[String]) -> String {
    let mut decls = Vec::new();
    for tok in tokens {
        if let Some(c) = tok.strip_prefix("bg.color-") {
            decls.push(format!("background-color: {c};"));
        } else if let Some(c) = tok.strip_prefix("txt.color-") {
            decls.push(format!("color: {c};"));
        } else if let Some(rest) = tok.strip_prefix("padding-") {
            decls.push(format!("padding: {};", rest.replace('-', " ")));
        } else if let Some(rest) = tok.strip_prefix("margin-") {
            decls.push(format!("margin: {};", rest.replace('-', " ")));
        } else if let Some(r) = tok.strip_prefix("radius-") {
            decls.push(format!("border-radius: {r};"));
        } else if let Some(fs) = tok.strip_prefix("font.size-") {
            decls.push(format!("font-size: {fs};"));
        } else if let Some(w) = tok.strip_prefix("width-") {
            decls.push(format!("width: {w};"));
        } else if let Some(h) = tok.strip_prefix("height-") {
            decls.push(format!("height: {h};"));
        } else if let Some(mw) = tok.strip_prefix("max.width-") {
            decls.push(format!("max-width: {mw};"));
        } else if let Some(b) = tok.strip_prefix("border-") {
            decls.push(format!("border: {};", b.replace('-', " solid ")));
        }
    }
    decls.join(" ")
}

fn escape_attr(s: &str) -> String {
    s.replace('"', "&quot;")
}

fn escape_html(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::build_las_program;

    #[test]
    fn compiles_syntax_md_lasml_example() {
        let lasml = r#"
        <export @type("component") @for("main.las") @name("App")>
          load style::style;
          <p @text="Hello" @id="text_one" />
          <button @text="Click me" @on.click {
            let original = text_one.text;
            text_one.text = "Clicked";
            std::las::Time.wait.from_millis(2000, () {
              text_one.text = original;
            });
          } />
          <div @style [ bg.color-#f1f1f1, txt.color-#000, padding-10px-10px-10px-10px ]>
            <p @text("HelloWorld") />
          </div>
        </export>
        "#;

        let bundle = compile_lasml_to_html(lasml);
        assert!(bundle.html.contains("id=\"text_one\""));
        assert!(bundle.html.contains("background-color: #f1f1f1;"));
        let program = build_las_program(&bundle.las_script).expect("LAS from LASML must compile");
        assert!(program.functions.len() >= 2);
    }
}
