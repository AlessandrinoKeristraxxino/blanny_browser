//! Panic-free HTML parser producing an arena-backed [`blanny_dom::Document`].

use blanny_dom::{AttrMap, Document, NodeId};
use std::collections::HashMap;

pub fn parse(source: &str) -> Document {
    let mut doc = Document::new();
    let root = doc.root();
    let mut parser = Parser {
        pos: 0,
        input: source,
    };
    let mut open_tags = Vec::new();
    parser.parse_children(&mut doc, root, &mut open_tags);
    doc
}

struct Parser<'a> {
    pos: usize,
    input: &'a str,
}

impl<'a> Parser<'a> {
    fn rest(&self) -> &'a str {
        &self.input[self.pos..]
    }

    fn eof(&self) -> bool {
        self.pos >= self.input.len()
    }

    fn peek_char(&self) -> Option<char> {
        self.rest().chars().next()
    }

    fn starts_with(&self, prefix: &str) -> bool {
        self.rest().starts_with(prefix)
    }

    fn starts_with_ignore_ascii_case(&self, prefix: &str) -> bool {
        self.rest()
            .get(..prefix.len())
            .is_some_and(|slice| slice.eq_ignore_ascii_case(prefix))
    }

    fn consume_char(&mut self) -> Option<char> {
        let ch = self.peek_char()?;
        self.pos += ch.len_utf8();
        Some(ch)
    }

    fn consume_while(&mut self, mut predicate: impl FnMut(char) -> bool) -> &'a str {
        let start = self.pos;
        while let Some(ch) = self.peek_char() {
            if !predicate(ch) {
                break;
            }
            self.pos += ch.len_utf8();
        }
        &self.input[start..self.pos]
    }

    fn consume_whitespace(&mut self) {
        self.consume_while(char::is_whitespace);
    }

    fn parse_name(&mut self) -> String {
        self.consume_while(|c| {
            c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | ':')
        })
        .to_ascii_lowercase()
    }

    fn parse_children(&mut self, doc: &mut Document, parent: NodeId, open_tags: &mut Vec<String>) {
        while !self.eof() {
            if self.starts_with("</") {
                let saved = self.pos;
                self.pos += 2;
                let tag = self.parse_name();
                self.consume_whitespace();
                if self.peek_char() == Some('>') {
                    self.consume_char();
                } else {
                    self.consume_while(|c| c != '>');
                    let _ = self.consume_char();
                }

                if let Some(current) = open_tags.last() {
                    if *current == tag {
                        return;
                    }
                    if open_tags.iter().any(|ancestor| ancestor == &tag) {
                        // Let an ancestor close this tag cleanly.
                        self.pos = saved;
                        return;
                    }
                }
                continue;
            }

            if self.starts_with("<!--") {
                let comment = self.consume_comment();
                let comment_id = doc.create_comment(comment);
                doc.append_child(parent, comment_id);
                continue;
            }

            if self.starts_with_ignore_ascii_case("<!doctype") {
                self.consume_until_gt();
                continue;
            }

            if self.peek_char() == Some('<') {
                if let Some(elem_id) = self.parse_element(doc, open_tags) {
                    doc.append_child(parent, elem_id);
                }
            } else {
                let text = self.parse_text();
                if !text.is_empty() {
                    let text_id = doc.create_text(text);
                    doc.append_child(parent, text_id);
                }
            }
        }
    }

    fn consume_comment(&mut self) -> String {
        self.pos += 4; // skip <!--
        let start = self.pos;
        if let Some(offset) = self.rest().find("-->") {
            let content = &self.input[start..start + offset];
            self.pos += offset + 3;
            content.to_string()
        } else {
            self.pos = self.input.len();
            self.input[start..].to_string()
        }
    }

    fn consume_until_gt(&mut self) {
        self.consume_while(|c| c != '>');
        let _ = self.consume_char();
    }

    fn parse_element(&mut self, doc: &mut Document, open_tags: &mut Vec<String>) -> Option<NodeId> {
        if self.consume_char() != Some('<') {
            return None;
        }
        let tag_name = self.parse_name();
        if tag_name.is_empty() {
            // Stray '<' character in text; treat literally as text.
            let text_id = doc.create_text("<");
            return Some(text_id);
        }

        let attrs = self.parse_attributes();
        self.consume_whitespace();

        let self_closing = if self.starts_with("/>") {
            self.pos += 2;
            true
        } else {
            if self.peek_char() == Some('>') {
                self.consume_char();
            }
            false
        };

        let elem_id = doc.create_element(&tag_name, attrs);

        if self_closing || is_void_element(&tag_name) {
            return Some(elem_id);
        }

        if is_raw_text_element(&tag_name) {
            let raw = self.consume_raw_text(&tag_name);
            let content = if tag_name == "title" {
                decode_entities(&raw)
            } else {
                raw
            };
            if !content.is_empty() {
                let text_id = doc.create_text(content);
                doc.append_child(elem_id, text_id);
            }
            return Some(elem_id);
        }

        open_tags.push(tag_name);
        self.parse_children(doc, elem_id, open_tags);
        open_tags.pop();
        Some(elem_id)
    }

    fn consume_raw_text(&mut self, tag_name: &str) -> String {
        let closing = format!("</{tag_name}");
        let start = self.pos;
        let rest_lower = self.rest().to_ascii_lowercase();
        if let Some(end_idx) = rest_lower.find(&closing) {
            let raw = self.input[start..start + end_idx].to_string();
            self.pos += end_idx + closing.len();
            self.consume_while(|c| c != '>');
            let _ = self.consume_char();
            raw
        } else {
            self.pos = self.input.len();
            self.input[start..].to_string()
        }
    }

    fn parse_attributes(&mut self) -> AttrMap {
        let mut attributes = HashMap::new();
        while !self.eof() {
            self.consume_whitespace();
            if self.eof() || self.peek_char() == Some('>') || self.starts_with("/>") {
                break;
            }
            let name = self.parse_name();
            if name.is_empty() {
                // Skip unexpected token inside tag to avoid infinite loop.
                let _ = self.consume_char();
                continue;
            }
            self.consume_whitespace();
            let value = if self.peek_char() == Some('=') {
                self.consume_char();
                self.consume_whitespace();
                decode_entities(&self.parse_attr_value())
            } else {
                String::new()
            };
            attributes.insert(name, value);
        }
        attributes
    }

    fn parse_attr_value(&mut self) -> String {
        match self.peek_char() {
            Some(quote @ ('"' | '\'')) => {
                self.consume_char();
                let value = self.consume_while(|c| c != quote).to_string();
                if self.peek_char() == Some(quote) {
                    self.consume_char();
                }
                value
            }
            _ => self
                .consume_while(|c| !c.is_whitespace() && c != '>' && c != '/')
                .to_string(),
        }
    }

    fn parse_text(&mut self) -> String {
        let raw = self.consume_while(|c| c != '<');
        decode_entities(raw)
    }
}

fn is_void_element(tag: &str) -> bool {
    matches!(
        tag,
        "area"
            | "base"
            | "br"
            | "col"
            | "embed"
            | "hr"
            | "img"
            | "input"
            | "link"
            | "meta"
            | "param"
            | "source"
            | "track"
            | "wbr"
    )
}

fn is_raw_text_element(tag: &str) -> bool {
    matches!(tag, "style" | "script" | "title")
}

pub fn decode_entities(input: &str) -> String {
    if !input.contains('&') {
        return input.to_string();
    }
    let mut out = String::with_capacity(input.len());
    let mut rest = input;
    while let Some(amp_idx) = rest.find('&') {
        out.push_str(&rest[..amp_idx]);
        rest = &rest[amp_idx..];
        if let Some(semi_idx) = rest[..rest.len().min(12)].find(';') {
            let entity = &rest[1..semi_idx];
            if let Some(decoded) = decode_single_entity(entity) {
                out.push(decoded);
                rest = &rest[semi_idx + 1..];
                continue;
            }
        }
        out.push('&');
        rest = &rest[1..];
    }
    out.push_str(rest);
    out
}

fn decode_single_entity(entity: &str) -> Option<char> {
    match entity {
        "amp" => Some('&'),
        "lt" => Some('<'),
        "gt" => Some('>'),
        "quot" => Some('"'),
        "apos" | "#39" => Some('\''),
        "nbsp" => Some('\u{00A0}'),
        "mdash" => Some('—'),
        "ndash" => Some('–'),
        "bull" => Some('•'),
        "rarr" => Some('→'),
        "larr" => Some('←'),
        _ if entity.starts_with("#x") || entity.starts_with("#X") => {
            u32::from_str_radix(&entity[2..], 16)
                .ok()
                .and_then(char::from_u32)
        }
        _ if entity.starts_with('#') => entity[1..].parse::<u32>().ok().and_then(char::from_u32),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_malformed_html_and_style_without_panicking() {
        let html = r#"<!DOCTYPE html>
        <html>
          <head>
            <title>Test &amp; Demo</title>
            <style>body { color: #fff; } /* <tag> inside css */</style>
            <script type="application/lampscript">BYTECODE_PLACEHOLDER</script>
          </head>
          <body>
            <!-- comment -->
            <div id=main class="box">Hello <b>World</b><br>Next</div>
          </body>
        </html>"#;

        let doc = parse(html);
        assert_eq!(doc.title().as_deref(), Some("Test & Demo"));
        assert_eq!(doc.collect_style_blocks().len(), 1);
        let scripts = doc.collect_script_blocks();
        assert_eq!(scripts.len(), 1);
        assert_eq!(
            scripts[0].script_type.as_deref(),
            Some("application/lampscript")
        );
        assert!(doc.get_element_by_id("main").is_some());
    }
}
