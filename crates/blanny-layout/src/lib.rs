//! Block, inline-block, and inline flow layout engine with hit-testing for Blanny Browser.

use blanny_css::{Color, Display, FontFamily, StyledDocument, TextAlign, Transform2d, Value};
use blanny_dom::{Document, NodeId, NodeKind};
use fontdue::Font;

#[derive(Default, Debug, Clone, Copy, PartialEq)]
pub struct Rect {
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
}

impl Rect {
    pub fn contains(self, px: f32, py: f32) -> bool {
        px >= self.x && px <= self.x + self.width && py >= self.y && px <= self.y + self.height
    }
}

#[derive(Default, Debug, Clone, Copy, PartialEq)]
pub struct EdgeSizes {
    pub left: f32,
    pub right: f32,
    pub top: f32,
    pub bottom: f32,
}

#[derive(Default, Debug, Clone, Copy, PartialEq)]
pub struct Dimensions {
    pub content: Rect,
    pub padding: EdgeSizes,
    pub border: EdgeSizes,
    pub margin: EdgeSizes,
}

impl Dimensions {
    pub fn padding_box(&self) -> Rect {
        Rect {
            x: self.content.x - self.padding.left,
            y: self.content.y - self.padding.top,
            width: self.content.width + self.padding.left + self.padding.right,
            height: self.content.height + self.padding.top + self.padding.bottom,
        }
    }

    pub fn border_box(&self) -> Rect {
        let pb = self.padding_box();
        Rect {
            x: pb.x - self.border.left,
            y: pb.y - self.border.top,
            width: pb.width + self.border.left + self.border.right,
            height: pb.height + self.border.top + self.border.bottom,
        }
    }

    pub fn margin_box(&self) -> Rect {
        let bb = self.border_box();
        Rect {
            x: bb.x - self.margin.left,
            y: bb.y - self.margin.top,
            width: bb.width + self.margin.left + self.margin.right,
            height: bb.height + self.margin.top + self.margin.bottom,
        }
    }
}

/// Font bundle used by both layout measurement and rendering.
pub struct FontSet {
    pub regular: Font,
    pub bold: Option<Font>,
    pub mono: Option<Font>,
}

impl FontSet {
    pub fn select(&self, bold: bool, mono: bool) -> &Font {
        if mono && let Some(ref m) = self.mono {
            return m;
        }
        if bold && let Some(ref b) = self.bold {
            return b;
        }
        &self.regular
    }

    pub fn measure_text(&self, text: &str, font_size: f32, bold: bool, mono: bool) -> f32 {
        let font = self.select(bold, mono);
        text.chars()
            .map(|c| font.metrics(c, font_size).advance_width)
            .sum()
    }

    pub fn space_width(&self, font_size: f32, bold: bool, mono: bool) -> f32 {
        self.select(bold, mono)
            .metrics(' ', font_size)
            .advance_width
    }
}

#[derive(Debug, Clone)]
pub struct InlineFragment {
    pub node_id: NodeId,
    pub text: String,
    /// Text bounding box (without padding).
    pub rect: Rect,
    /// Full pill/inline-block background box (including padding), if any.
    pub box_rect: Rect,
    pub font_size: f32,
    pub bold: bool,
    pub mono: bool,
    pub color: Color,
    pub background: Option<Color>,
    pub border_color: Option<Color>,
    pub border_width: f32,
    pub border_radius: f32,
    pub is_underline: bool,
    pub opacity: f32,
    pub transform: Transform2d,
}

#[derive(Debug, Clone)]
pub struct InlineLine {
    pub fragments: Vec<InlineFragment>,
    pub width: f32,
    pub height: f32,
}

#[derive(Debug, Clone)]
pub enum BoxKind {
    Block {
        node_id: NodeId,
        background: Option<Color>,
        border_color: Option<Color>,
        border_width: f32,
        border_radius: f32,
        opacity: f32,
        transform: Transform2d,
    },
    InlineFlow {
        lines: Vec<InlineLine>,
    },
}

#[derive(Debug, Clone)]
pub struct LayoutBox {
    pub dimensions: Dimensions,
    pub kind: BoxKind,
    pub children: Vec<LayoutBox>,
}

#[derive(Debug, Clone)]
struct InlineItem {
    span_id: usize,
    node_id: NodeId,
    text: String,
    font_size: f32,
    bold: bool,
    mono: bool,
    color: Color,
    background: Option<Color>,
    border_color: Option<Color>,
    border_width: f32,
    border_radius: f32,
    padding: EdgeSizes,
    margin: EdgeSizes,
    is_underline: bool,
    is_inline_block: bool,
    is_line_break: bool,
    opacity: f32,
    transform: Transform2d,
}

pub fn build_layout_tree(
    doc: &Document,
    styles: &StyledDocument,
    viewport_width: f32,
    fonts: &FontSet,
) -> LayoutBox {
    let root_container = Dimensions {
        content: Rect {
            x: 0.0,
            y: 0.0,
            width: viewport_width.max(1.0),
            height: 0.0,
        },
        ..Default::default()
    };

    let mut span_seq = 1usize;
    let mut root_box = build_document_box(
        doc,
        styles,
        doc.root(),
        Color::rgb(15, 23, 42),
        16.0,
        &mut span_seq,
    );
    layout_recursive(&mut root_box, styles, root_container, fonts, TextAlign::Left);
    root_box
}

fn build_document_box(
    doc: &Document,
    styles: &StyledDocument,
    node_id: NodeId,
    default_color: Color,
    default_font_size: f32,
    span_seq: &mut usize,
) -> LayoutBox {
    let mut root = LayoutBox {
        dimensions: Dimensions::default(),
        kind: BoxKind::Block {
            node_id,
            background: None,
            border_color: None,
            border_width: 0.0,
            border_radius: 0.0,
            opacity: 1.0,
            transform: Transform2d::default(),
        },
        children: Vec::new(),
    };
    if let Some(node) = doc.get(node_id) {
        build_block_children(
            doc,
            styles,
            &node.children,
            default_color,
            default_font_size,
            false,
            false,
            1.0,
            span_seq,
            &mut root.children,
        );
    }
    root
}

#[allow(clippy::too_many_arguments)]
fn build_block_box(
    doc: &Document,
    styles: &StyledDocument,
    node_id: NodeId,
    inherited_color: Color,
    inherited_font_size: f32,
    inherited_bold: bool,
    inherited_mono: bool,
    inherited_opacity: f32,
    span_seq: &mut usize,
) -> LayoutBox {
    let style = styles.get(node_id);
    let color = style.lookup_color("color").unwrap_or(inherited_color);
    let font_size = style.lookup_length("font-size", inherited_font_size).max(1.0);
    let bold = if style.value("font-weight").is_some() {
        style.is_bold()
    } else {
        inherited_bold
    };
    let mono = if style.value("font-family").is_some() {
        style.font_family() == FontFamily::Mono
    } else {
        inherited_mono
    };
    let opacity = (inherited_opacity * style.opacity()).clamp(0.0, 1.0);
    let transform = style.transform();
    let background = style.lookup_color("background-color");
    let border_width = style.lookup_length("border-width", 0.0).max(0.0);
    let border_color = style.lookup_color("border-color");
    let border_radius = style.lookup_length("border-radius", 0.0).max(0.0);

    let mut children = Vec::new();
    if let Some(node) = doc.get(node_id) {
        build_block_children(
            doc,
            styles,
            &node.children,
            color,
            font_size,
            bold,
            mono,
            opacity,
            span_seq,
            &mut children,
        );
    }

    LayoutBox {
        dimensions: Dimensions::default(),
        kind: BoxKind::Block {
            node_id,
            background,
            border_color,
            border_width,
            border_radius,
            opacity,
            transform,
        },
        children,
    }
}

#[allow(clippy::too_many_arguments)]
fn build_block_children(
    doc: &Document,
    styles: &StyledDocument,
    child_ids: &[NodeId],
    color: Color,
    font_size: f32,
    bold: bool,
    mono: bool,
    opacity: f32,
    span_seq: &mut usize,
    out: &mut Vec<LayoutBox>,
) {
    let mut pending_inline: Vec<InlineItem> = Vec::new();

    let flush_inline = |pending: &mut Vec<InlineItem>, out: &mut Vec<LayoutBox>| {
        if pending.is_empty() {
            return;
        }
        let has_content = pending
            .iter()
            .any(|item| item.is_line_break || !item.text.trim().is_empty());
        if has_content {
            let items = std::mem::take(pending);
            out.push(LayoutBox {
                dimensions: Dimensions::default(),
                kind: BoxKind::InlineFlow {
                    lines: items_to_placeholder(items),
                },
                children: Vec::new(),
            });
        } else {
            pending.clear();
        }
    };

    for &child_id in child_ids {
        let Some(child) = doc.get(child_id) else {
            continue;
        };
        match &child.kind {
            NodeKind::Comment(_) | NodeKind::Document => {}
            NodeKind::Text(text) => {
                if !text.is_empty() {
                    let sid = *span_seq;
                    *span_seq += 1;
                    pending_inline.push(InlineItem {
                        span_id: sid,
                        node_id: child_id,
                        text: text.clone(),
                        font_size,
                        bold,
                        mono,
                        color,
                        background: None,
                        border_color: None,
                        border_width: 0.0,
                        border_radius: 0.0,
                        padding: EdgeSizes::default(),
                        margin: EdgeSizes::default(),
                        is_underline: false,
                        is_inline_block: false,
                        is_line_break: false,
                        opacity,
                        transform: Transform2d::default(),
                    });
                }
            }
            NodeKind::Element(elem) => {
                let child_style = styles.get(child_id);
                match child_style.display() {
                    Display::None => {}
                    Display::Block => {
                        flush_inline(&mut pending_inline, out);
                        out.push(build_block_box(
                            doc,
                            styles,
                            child_id,
                            color,
                            font_size,
                            bold,
                            mono,
                            opacity,
                            span_seq,
                        ));
                    }
                    Display::Inline | Display::InlineBlock => {
                        if elem.tag_name == "br" {
                            let sid = *span_seq;
                            *span_seq += 1;
                            pending_inline.push(InlineItem {
                                span_id: sid,
                                node_id: child_id,
                                text: String::new(),
                                font_size,
                                bold,
                                mono,
                                color,
                                background: None,
                                border_color: None,
                                border_width: 0.0,
                                border_radius: 0.0,
                                padding: EdgeSizes::default(),
                                margin: EdgeSizes::default(),
                                is_underline: false,
                                is_inline_block: false,
                                is_line_break: true,
                                opacity,
                                transform: Transform2d::default(),
                            });
                        } else {
                            collect_inline_items(
                                doc,
                                styles,
                                child_id,
                                color,
                                font_size,
                                bold,
                                mono,
                                opacity,
                                span_seq,
                                &mut pending_inline,
                            );
                        }
                    }
                }
            }
        }
    }

    flush_inline(&mut pending_inline, out);
}

#[allow(clippy::too_many_arguments)]
fn collect_inline_items(
    doc: &Document,
    styles: &StyledDocument,
    node_id: NodeId,
    inherited_color: Color,
    inherited_font_size: f32,
    inherited_bold: bool,
    inherited_mono: bool,
    inherited_opacity: f32,
    span_seq: &mut usize,
    out: &mut Vec<InlineItem>,
) {
    let Some(node) = doc.get(node_id) else {
        return;
    };
    let style = styles.get(node_id);
    let disp = style.display();
    if disp == Display::None {
        return;
    }

    let color = style.lookup_color("color").unwrap_or(inherited_color);
    let font_size = style.lookup_length("font-size", inherited_font_size).max(1.0);
    let bold = if style.value("font-weight").is_some() {
        style.is_bold()
    } else {
        inherited_bold
    };
    let mono = if style.value("font-family").is_some() {
        style.font_family() == FontFamily::Mono
    } else {
        inherited_mono
    };
    let opacity = (inherited_opacity * style.opacity()).clamp(0.0, 1.0);
    let transform = style.transform();
    let background = style.lookup_color("background-color");
    let border_width = style.lookup_length("border-width", 0.0).max(0.0);
    let border_color = style.lookup_color("border-color");
    let border_radius = style.lookup_length("border-radius", 0.0).max(0.0);
    let padding = EdgeSizes {
        top: style.lookup_length("padding-top", 0.0).max(0.0),
        right: style.lookup_length("padding-right", 0.0).max(0.0),
        bottom: style.lookup_length("padding-bottom", 0.0).max(0.0),
        left: style.lookup_length("padding-left", 0.0).max(0.0),
    };
    let margin = EdgeSizes {
        top: style.lookup_length("margin-top", 0.0),
        right: style.lookup_length("margin-right", 0.0),
        bottom: style.lookup_length("margin-bottom", 0.0),
        left: style.lookup_length("margin-left", 0.0),
    };
    let is_inline_block = disp == Display::InlineBlock;
    let is_underline = node
        .as_element()
        .is_some_and(|el| el.tag_name == "a" && el.attr("href").is_some() && !is_inline_block);

    let span_id = *span_seq;
    *span_seq += 1;

    if is_inline_block {
        let text = doc.text_content(node_id);
        let clean = text.split_whitespace().collect::<Vec<_>>().join(" ");
        out.push(InlineItem {
            span_id,
            node_id,
            text: if clean.is_empty() {
                " ".to_string()
            } else {
                clean
            },
            font_size,
            bold,
            mono,
            color,
            background,
            border_color,
            border_width,
            border_radius,
            padding,
            margin,
            is_underline: false,
            is_inline_block: true,
            is_line_break: false,
            opacity,
            transform,
        });
        return;
    }

    for &child_id in &node.children {
        let Some(child) = doc.get(child_id) else {
            continue;
        };
        match &child.kind {
            NodeKind::Text(text) => {
                if !text.is_empty() {
                    out.push(InlineItem {
                        span_id,
                        node_id,
                        text: text.clone(),
                        font_size,
                        bold,
                        mono,
                        color,
                        background,
                        border_color,
                        border_width,
                        border_radius,
                        padding,
                        margin,
                        is_underline,
                        is_inline_block: false,
                        is_line_break: false,
                        opacity,
                        transform,
                    });
                }
            }
            NodeKind::Element(el) => {
                if el.tag_name == "br" {
                    let br_sid = *span_seq;
                    *span_seq += 1;
                    out.push(InlineItem {
                        span_id: br_sid,
                        node_id: child_id,
                        text: String::new(),
                        font_size,
                        bold,
                        mono,
                        color,
                        background: None,
                        border_color: None,
                        border_width: 0.0,
                        border_radius: 0.0,
                        padding: EdgeSizes::default(),
                        margin: EdgeSizes::default(),
                        is_underline: false,
                        is_inline_block: false,
                        is_line_break: true,
                        opacity,
                        transform: Transform2d::default(),
                    });
                } else {
                    collect_inline_items(
                        doc,
                        styles,
                        child_id,
                        color,
                        font_size,
                        bold,
                        mono,
                        opacity,
                        span_seq,
                        out,
                    );
                }
            }
            _ => {}
        }
    }
}

fn items_to_placeholder(items: Vec<InlineItem>) -> Vec<InlineLine> {
    let fragments = items
        .into_iter()
        .map(|item| InlineFragment {
            node_id: item.node_id,
            text: if item.is_line_break {
                "\n".to_string()
            } else {
                item.text
            },
            // Temporarily carry span_id in rect.x, is_inline_block in rect.y, margin_left/right in rect.width/height,
            // and padding in box_rect! Overwritten immediately during layout_recursive.
            rect: Rect {
                x: item.span_id as f32,
                y: if item.is_inline_block { 1.0 } else { 0.0 },
                width: item.margin.left,
                height: item.margin.right,
            },
            box_rect: Rect {
                x: item.padding.left,
                y: item.padding.top,
                width: item.padding.right,
                height: item.padding.bottom,
            },
            font_size: item.font_size,
            bold: item.bold,
            mono: item.mono,
            color: item.color,
            background: item.background,
            border_color: item.border_color,
            border_width: item.border_width,
            border_radius: item.border_radius,
            is_underline: item.is_underline,
            opacity: item.opacity,
            transform: item.transform,
        })
        .collect();
    vec![InlineLine {
        fragments,
        width: 0.0,
        height: 0.0,
    }]
}

fn layout_recursive(
    b: &mut LayoutBox,
    styles: &StyledDocument,
    containing_block: Dimensions,
    fonts: &FontSet,
    inherited_align: TextAlign,
) {
    match &mut b.kind {
        BoxKind::Block {
            node_id,
            border_width,
            ..
        } => {
            let node_id = *node_id;
            let border_w = *border_width;
            let style = styles.get(node_id);
            let text_align = if style.value("text-align").is_some() {
                style.text_align()
            } else {
                inherited_align
            };

            let margin_top = style.lookup_length("margin-top", 0.0);
            let margin_bottom = style.lookup_length("margin-bottom", 0.0);
            let mut margin_left = style.lookup_length("margin-left", 0.0);
            let mut margin_right = style.lookup_length("margin-right", 0.0);

            let padding = EdgeSizes {
                top: style.lookup_length("padding-top", 0.0).max(0.0),
                right: style.lookup_length("padding-right", 0.0).max(0.0),
                bottom: style.lookup_length("padding-bottom", 0.0).max(0.0),
                left: style.lookup_length("padding-left", 0.0).max(0.0),
            };
            let border = EdgeSizes {
                top: border_w,
                right: border_w,
                bottom: border_w,
                left: border_w,
            };

            let available_w = containing_block.content.width.max(0.0);
            let explicit_w = match style.value("width") {
                Some(Value::Length(px)) => Some((*px).max(0.0)),
                Some(Value::Percent(pct)) => Some((available_w * (*pct / 100.0)).max(0.0)),
                _ => None,
            };
            let max_w = match style.value("max-width") {
                Some(Value::Length(px)) => Some((*px).max(0.0)),
                Some(Value::Percent(pct)) => Some((available_w * (*pct / 100.0)).max(0.0)),
                _ => None,
            };
            let min_w = match style.value("min-width") {
                Some(Value::Length(px)) => Some((*px).max(0.0)),
                _ => None,
            };

            let non_content_h =
                margin_left + margin_right + padding.left + padding.right + border.left + border.right;
            let mut content_w = match explicit_w {
                Some(w) => w,
                None => (available_w - non_content_h).max(0.0),
            };
            if let Some(mw) = max_w {
                content_w = content_w.min(mw);
            }
            if let Some(mw) = min_w {
                content_w = content_w.max(mw);
            }

            let left_auto = style.is_auto("margin-left");
            let right_auto = style.is_auto("margin-right");
            let total_box_w = content_w + padding.left + padding.right + border.left + border.right;
            let leftover = (available_w - total_box_w).max(0.0);
            if left_auto && right_auto {
                margin_left = leftover / 2.0;
                margin_right = leftover / 2.0;
            } else if left_auto {
                margin_left = leftover;
            } else if right_auto {
                margin_right = leftover;
            }

            b.dimensions.margin = EdgeSizes {
                top: margin_top,
                right: margin_right,
                bottom: margin_bottom,
                left: margin_left,
            };
            b.dimensions.border = border;
            b.dimensions.padding = padding;
            b.dimensions.content.width = content_w;
            b.dimensions.content.x =
                containing_block.content.x + margin_left + border.left + padding.left;
            b.dimensions.content.y = containing_block.content.y
                + containing_block.content.height
                + margin_top
                + border.top
                + padding.top;
            b.dimensions.content.height = 0.0;

            for child in &mut b.children {
                layout_recursive(child, styles, b.dimensions, fonts, text_align);
                b.dimensions.content.height += child.dimensions.margin_box().height;
            }

            let explicit_h = match style.value("height") {
                Some(Value::Length(px)) => Some((*px).max(0.0)),
                _ => None,
            };
            let min_h = match style.value("min-height") {
                Some(Value::Length(px)) => Some((*px).max(0.0)),
                _ => None,
            };
            if let Some(h) = explicit_h {
                b.dimensions.content.height = h;
            } else if let Some(mh) = min_h {
                b.dimensions.content.height = b.dimensions.content.height.max(mh);
            }
        }
        BoxKind::InlineFlow { lines } => {
            let max_width = containing_block.content.width.max(1.0);
            let start_x = containing_block.content.x;
            let start_y = containing_block.content.y + containing_block.content.height;

            let raw_fragments = lines
                .first()
                .map(|l| l.fragments.clone())
                .unwrap_or_default();

            let wrapped = wrap_inline_fragments(
                &raw_fragments,
                start_x,
                start_y,
                max_width,
                fonts,
                inherited_align,
            );

            let total_height: f32 = wrapped.iter().map(|l| l.height).sum();
            *lines = wrapped;

            b.dimensions.content = Rect {
                x: start_x,
                y: start_y,
                width: max_width,
                height: total_height,
            };
        }
    }
}

#[derive(Clone)]
struct SpanRun {
    span_id: usize,
    base: InlineFragment,
    padding: EdgeSizes,
    margin_right: f32,
    text: String,
    text_x: f32,
    text_w: f32,
    line_h: f32,
}

fn wrap_inline_fragments(
    raw_fragments: &[InlineFragment],
    start_x: f32,
    start_y: f32,
    max_width: f32,
    fonts: &FontSet,
    align: TextAlign,
) -> Vec<InlineLine> {
    let mut built_lines: Vec<(Vec<SpanRun>, f32, f32)> = Vec::new();
    let mut cur_runs: Vec<SpanRun> = Vec::new();
    let mut cursor_x = 0.0f32;
    let mut cur_line_h = 0.0f32;
    let mut last_ended_with_space = true;

    let flush_line = |built: &mut Vec<(Vec<SpanRun>, f32, f32)>,
                      runs: &mut Vec<SpanRun>,
                      w: f32,
                      h: f32| {
        if runs.is_empty() && h == 0.0 {
            return;
        }
        built.push((std::mem::take(runs), w, h.max(20.0)));
    };

    for raw in raw_fragments {
        let span_id = raw.rect.x as usize;
        let is_inline_block = raw.rect.y > 0.5;
        let margin_left = raw.rect.width;
        let margin_right = raw.rect.height;
        let padding = EdgeSizes {
            left: raw.box_rect.x,
            top: raw.box_rect.y,
            right: raw.box_rect.width,
            bottom: raw.box_rect.height,
        };

        if raw.text == "\n" {
            let h = cur_line_h.max(raw.font_size * 1.45);
            flush_line(&mut built_lines, &mut cur_runs, cursor_x, h);
            cursor_x = 0.0;
            cur_line_h = 0.0;
            last_ended_with_space = true;
            continue;
        }

        let text_h = raw.font_size * 1.35;
        let box_h = text_h + padding.top + padding.bottom + raw.border_width * 2.0;

        // Atomic inline-block (e.g. <button>): never splits mid-word; sits horizontally on the line.
        if is_inline_block {
            let text_w = fonts.measure_text(&raw.text, raw.font_size, raw.bold, raw.mono);
            let total_w =
                margin_left + padding.left + text_w + padding.right + raw.border_width * 2.0 + margin_right;
            if !cur_runs.is_empty() && cursor_x + total_w > max_width {
                flush_line(&mut built_lines, &mut cur_runs, cursor_x, cur_line_h);
                cursor_x = 0.0;
                cur_line_h = 0.0;
            }
            let text_x = cursor_x + margin_left + padding.left + raw.border_width;
            cur_runs.push(SpanRun {
                span_id,
                base: raw.clone(),
                padding,
                margin_right,
                text: raw.text.clone(),
                text_x,
                text_w,
                line_h: text_h,
            });
            cursor_x += total_w;
            cur_line_h = cur_line_h.max(box_h + 4.0);
            last_ended_with_space = true;
            continue;
        }

        let space_w = fonts.space_width(raw.font_size, raw.bold, raw.mono);
        let starts_ws = raw.text.chars().next().is_some_and(char::is_whitespace);
        let ends_ws = raw.text.chars().last().is_some_and(char::is_whitespace);
        let words: Vec<&str> = raw.text.split_whitespace().collect();

        if words.is_empty() {
            if !cur_runs.is_empty() && !last_ended_with_space {
                // If inside same span on same line, keep space inside the span!
                if let Some(last) = cur_runs.last_mut()
                    && last.span_id == span_id
                {
                    last.text.push(' ');
                    last.text_w += space_w;
                }
                cursor_x += space_w;
                last_ended_with_space = true;
            }
            continue;
        }

        for (idx, word) in words.iter().enumerate() {
            let need_space = if idx == 0 {
                !cur_runs.is_empty() && starts_ws && !last_ended_with_space
            } else {
                !cur_runs.is_empty()
            };
            let word_w = fonts.measure_text(word, raw.font_size, raw.bold, raw.mono);
            let continuing_span = cur_runs.last().is_some_and(|r| r.span_id == span_id);
            let lead_pad = if continuing_span { 0.0 } else { padding.left };
            let trail_pad = padding.right;
            let prefix_w = if need_space { space_w } else { 0.0 };

            if !cur_runs.is_empty() && cursor_x + prefix_w + lead_pad + word_w + trail_pad > max_width {
                // Close previous run's right padding before wrapping.
                if let Some(prev) = cur_runs.last() {
                    cursor_x += prev.padding.right;
                }
                flush_line(&mut built_lines, &mut cur_runs, cursor_x, cur_line_h);
                cursor_x = 0.0;
                cur_line_h = 0.0;
            }

            if let Some(last) = cur_runs.last_mut()
                && last.span_id == span_id
            {
                // Merge seamlessly into the existing run on the same line!
                if need_space {
                    last.text.push(' ');
                    last.text_w += space_w;
                    cursor_x += space_w;
                }
                last.text.push_str(word);
                last.text_w += word_w;
                cursor_x += word_w;
            } else {
                // Close previous different span's right padding if any.
                if let Some(prev) = cur_runs.last() {
                    cursor_x += prev.padding.right + prev.margin_right;
                }
                if need_space && !cur_runs.is_empty() {
                    cursor_x += space_w;
                }
                let text_x = cursor_x + margin_left + padding.left + raw.border_width;
                cur_runs.push(SpanRun {
                    span_id,
                    base: raw.clone(),
                    padding,
                    margin_right,
                    text: (*word).to_string(),
                    text_x,
                    text_w: word_w,
                    line_h: text_h,
                });
                cursor_x = text_x + word_w;
            }
            cur_line_h = cur_line_h.max(box_h + 4.0);
            last_ended_with_space = false;
        }

        if ends_ws {
            if let Some(last) = cur_runs.last()
                && last.span_id == span_id
            {
                cursor_x += space_w;
                last_ended_with_space = true;
            } else {
                cursor_x += space_w;
                last_ended_with_space = true;
            }
        }
    }

    if let Some(last) = cur_runs.last() {
        cursor_x += last.padding.right + last.margin_right;
    }
    if !cur_runs.is_empty() {
        flush_line(&mut built_lines, &mut cur_runs, cursor_x, cur_line_h);
    }

    // Convert SpanRuns into positioned InlineLines.
    let mut out_lines = Vec::with_capacity(built_lines.len());
    let mut y = start_y;
    for (runs, line_w, line_h) in built_lines {
        let align_offset = match align {
            TextAlign::Left => 0.0,
            TextAlign::Center => ((max_width - line_w) * 0.5).max(0.0),
            TextAlign::Right => (max_width - line_w).max(0.0),
        };

        let mut fragments = Vec::with_capacity(runs.len());
        for run in runs {
            let b = &run.base;
            let full_box_h = run.line_h + run.padding.top + run.padding.bottom + b.border_width * 2.0;
            let box_y = y + ((line_h - full_box_h) * 0.5).max(0.0);
            let text_y = box_y + run.padding.top + b.border_width;
            let abs_text_x = start_x + align_offset + run.text_x;
            let box_x = abs_text_x - run.padding.left - b.border_width;
            let box_w = run.text_w + run.padding.left + run.padding.right + b.border_width * 2.0;

            fragments.push(InlineFragment {
                node_id: b.node_id,
                text: run.text,
                rect: Rect {
                    x: abs_text_x,
                    y: text_y,
                    width: run.text_w,
                    height: run.line_h,
                },
                box_rect: Rect {
                    x: box_x,
                    y: box_y,
                    width: box_w,
                    height: full_box_h,
                },
                font_size: b.font_size,
                bold: b.bold,
                mono: b.mono,
                color: b.color,
                background: b.background,
                border_color: b.border_color,
                border_width: b.border_width,
                border_radius: b.border_radius,
                is_underline: b.is_underline,
                opacity: b.opacity,
                transform: b.transform,
            });
        }
        out_lines.push(InlineLine {
            fragments,
            width: line_w,
            height: line_h,
        });
        y += line_h;
    }

    out_lines
}

/// Returns the deepest DOM [`NodeId`] at document coordinates `(x, y)`.
pub fn hit_test(layout: &LayoutBox, x: f32, y: f32) -> Option<NodeId> {
    match &layout.kind {
        BoxKind::Block {
            node_id,
            transform,
            ..
        } => {
            let mut bb = layout.dimensions.border_box();
            bb.x += transform.translate_x;
            bb.y += transform.translate_y;
            if !bb.contains(x, y) {
                return None;
            }
            for child in layout.children.iter().rev() {
                if let Some(hit) = hit_test(child, x, y) {
                    return Some(hit);
                }
            }
            Some(*node_id)
        }
        BoxKind::InlineFlow { lines } => {
            for line in lines {
                for frag in &line.fragments {
                    let mut hit_rect = frag.box_rect;
                    hit_rect.x += frag.transform.translate_x;
                    hit_rect.y += frag.transform.translate_y;
                    if hit_rect.contains(x, y) {
                        return Some(frag.node_id);
                    }
                }
            }
            None
        }
    }
}
