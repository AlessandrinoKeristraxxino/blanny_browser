//! Display list builder, multi-face glyph cache, and tiny-skia software rasterizer.

use blanny_css::{Color, Transform2d};
use blanny_layout::{BoxKind, FontSet, LayoutBox, Rect};
use fontdue::{Font, Metrics};
use std::collections::HashMap;
use tiny_skia::{FillRule, Paint, PathBuilder, Pixmap, PremultipliedColorU8, Stroke, Transform};

#[derive(Debug, Clone)]
pub enum DisplayCommand {
    FillRect {
        rect: Rect,
        radius: f32,
        color: Color,
    },
    StrokeRect {
        rect: Rect,
        radius: f32,
        width: f32,
        color: Color,
    },
    DrawText {
        text: String,
        x: f32,
        y: f32,
        font_size: f32,
        bold: bool,
        mono: bool,
        color: Color,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
enum FontFace {
    Regular,
    Bold,
    Mono,
}

/// Caches rasterized fontdue glyphs across Regular, Bold, and Monospace faces.
pub struct GlyphCache {
    fonts: FontSet,
    glyphs: HashMap<(FontFace, char, u32), (Metrics, Vec<u8>)>,
}

impl GlyphCache {
    pub fn new(regular: Font, bold: Option<Font>, mono: Option<Font>) -> Self {
        Self {
            fonts: FontSet {
                regular,
                bold,
                mono,
            },
            glyphs: HashMap::new(),
        }
    }

    pub fn font_set(&self) -> &FontSet {
        &self.fonts
    }

    pub fn rasterize(
        &mut self,
        ch: char,
        font_size: f32,
        bold: bool,
        mono: bool,
    ) -> &(Metrics, Vec<u8>) {
        let face = if mono && self.fonts.mono.is_some() {
            FontFace::Mono
        } else if bold && self.fonts.bold.is_some() {
            FontFace::Bold
        } else {
            FontFace::Regular
        };
        let key = (face, ch, (font_size * 10.0).round() as u32);
        self.glyphs.entry(key).or_insert_with(|| {
            let font = match face {
                FontFace::Regular => &self.fonts.regular,
                FontFace::Bold => self.fonts.bold.as_ref().unwrap_or(&self.fonts.regular),
                FontFace::Mono => self.fonts.mono.as_ref().unwrap_or(&self.fonts.regular),
            };
            font.rasterize(ch, font_size)
        })
    }

    pub fn measure_text(&self, text: &str, font_size: f32, bold: bool, mono: bool) -> f32 {
        self.fonts.measure_text(text, font_size, bold, mono)
    }
}

pub fn build_display_list(layout_root: &LayoutBox) -> Vec<DisplayCommand> {
    let mut list = Vec::new();
    collect_commands(layout_root, Transform2d::default(), &mut list);
    list
}

fn apply_transform_to_rect(mut rect: Rect, tr: Transform2d) -> Rect {
    let cx = rect.x + rect.width * 0.5;
    let cy = rect.y + rect.height * 0.5;
    rect.width *= tr.scale_x;
    rect.height *= tr.scale_y;
    rect.x = cx - rect.width * 0.5 + tr.translate_x;
    rect.y = cy - rect.height * 0.5 + tr.translate_y;
    rect
}

fn collect_commands(layout: &LayoutBox, parent_tr: Transform2d, list: &mut Vec<DisplayCommand>) {
    match &layout.kind {
        BoxKind::Block {
            background,
            border_color,
            border_width,
            border_radius,
            opacity,
            transform,
            ..
        } => {
            let combined_tr = Transform2d {
                translate_x: parent_tr.translate_x + transform.translate_x,
                translate_y: parent_tr.translate_y + transform.translate_y,
                scale_x: parent_tr.scale_x * transform.scale_x,
                scale_y: parent_tr.scale_y * transform.scale_y,
            };
            let border_box = apply_transform_to_rect(layout.dimensions.border_box(), combined_tr);

            if let Some(bg) = background {
                let c = bg.with_opacity(*opacity);
                if c.a > 0 && border_box.width > 0.0 && border_box.height > 0.0 {
                    list.push(DisplayCommand::FillRect {
                        rect: border_box,
                        radius: *border_radius,
                        color: c,
                    });
                }
            }
            if *border_width > 0.0
                && let Some(bc) = border_color
            {
                let c = bc.with_opacity(*opacity);
                if c.a > 0 && border_box.width > 0.0 && border_box.height > 0.0 {
                    list.push(DisplayCommand::StrokeRect {
                        rect: border_box,
                        radius: *border_radius,
                        width: *border_width,
                        color: c,
                    });
                }
            }
            for child in &layout.children {
                collect_commands(child, combined_tr, list);
            }
        }
        BoxKind::InlineFlow { lines } => {
            for line in lines {
                for frag in &line.fragments {
                    let tr = Transform2d {
                        translate_x: parent_tr.translate_x + frag.transform.translate_x,
                        translate_y: parent_tr.translate_y + frag.transform.translate_y,
                        scale_x: parent_tr.scale_x * frag.transform.scale_x,
                        scale_y: parent_tr.scale_y * frag.transform.scale_y,
                    };
                    let box_rect = apply_transform_to_rect(frag.box_rect, tr);

                    if let Some(bg) = frag.background {
                        let c = bg.with_opacity(frag.opacity);
                        if c.a > 0 {
                            list.push(DisplayCommand::FillRect {
                                rect: box_rect,
                                radius: frag.border_radius,
                                color: c,
                            });
                        }
                    }
                    if frag.border_width > 0.0
                        && let Some(bc) = frag.border_color
                    {
                        let c = bc.with_opacity(frag.opacity);
                        if c.a > 0 {
                            list.push(DisplayCommand::StrokeRect {
                                rect: box_rect,
                                radius: frag.border_radius,
                                width: frag.border_width,
                                color: c,
                            });
                        }
                    }

                    let txt_color = frag.color.with_opacity(frag.opacity);
                    if txt_color.a > 0 {
                        list.push(DisplayCommand::DrawText {
                            text: frag.text.clone(),
                            x: frag.rect.x + tr.translate_x,
                            y: frag.rect.y + tr.translate_y,
                            font_size: frag.font_size,
                            bold: frag.bold,
                            mono: frag.mono,
                            color: txt_color,
                        });
                    }
                    if frag.is_underline && txt_color.a > 0 {
                        list.push(DisplayCommand::FillRect {
                            rect: Rect {
                                x: frag.rect.x + tr.translate_x,
                                y: frag.rect.y + tr.translate_y + frag.font_size * 1.08,
                                width: frag.rect.width,
                                height: 1.0,
                            },
                            radius: 0.0,
                            color: txt_color,
                        });
                    }
                }
            }
        }
    }
}

pub fn paint_into_viewport(
    pixmap: &mut Pixmap,
    layout_root: &LayoutBox,
    clip: Rect,
    scroll_y: f32,
    glyphs: &mut GlyphCache,
) {
    let display_list = build_display_list(layout_root);
    let offset_x = clip.x;
    let offset_y = clip.y - scroll_y;

    for cmd in display_list {
        match cmd {
            DisplayCommand::FillRect {
                mut rect,
                radius,
                color,
            } => {
                rect.x += offset_x;
                rect.y += offset_y;
                if rect.y + rect.height < clip.y || rect.y > clip.y + clip.height {
                    continue;
                }
                let clipped = intersect_rect(rect, clip);
                if clipped.width <= 0.0 || clipped.height <= 0.0 {
                    continue;
                }
                let draw_rect = if rect.y >= clip.y && rect.y + rect.height <= clip.y + clip.height {
                    rect
                } else {
                    clipped
                };
                fill_rounded_rect(pixmap, draw_rect, radius, color);
            }
            DisplayCommand::StrokeRect {
                mut rect,
                radius,
                width,
                color,
            } => {
                rect.x += offset_x;
                rect.y += offset_y;
                if rect.y + rect.height < clip.y || rect.y > clip.y + clip.height {
                    continue;
                }
                if rect.y >= clip.y && rect.y + rect.height <= clip.y + clip.height {
                    stroke_rounded_rect(pixmap, rect, radius, width, color);
                }
            }
            DisplayCommand::DrawText {
                text,
                x,
                y,
                font_size,
                bold,
                mono,
                color,
            } => {
                let draw_x = x + offset_x;
                let draw_y = y + offset_y;
                if draw_y + font_size * 1.5 < clip.y || draw_y > clip.y + clip.height {
                    continue;
                }
                draw_text_styled(
                    pixmap,
                    glyphs,
                    &text,
                    draw_x,
                    draw_y,
                    font_size,
                    bold,
                    mono,
                    color,
                    clip,
                );
            }
        }
    }
}

pub fn fill_rounded_rect(pixmap: &mut Pixmap, rect: Rect, radius: f32, color: Color) {
    let Some(path) = build_rounded_rect_path(rect, radius) else {
        return;
    };
    let mut paint = Paint {
        anti_alias: true,
        ..Default::default()
    };
    paint.set_color_rgba8(color.r, color.g, color.b, color.a);
    pixmap.fill_path(
        &path,
        &paint,
        FillRule::Winding,
        Transform::identity(),
        None,
    );
}

pub fn stroke_rounded_rect(
    pixmap: &mut Pixmap,
    rect: Rect,
    radius: f32,
    width: f32,
    color: Color,
) {
    let inset = width * 0.5;
    let inner = Rect {
        x: rect.x + inset,
        y: rect.y + inset,
        width: (rect.width - width).max(0.0),
        height: (rect.height - width).max(0.0),
    };
    let Some(path) = build_rounded_rect_path(inner, (radius - inset).max(0.0)) else {
        return;
    };
    let mut paint = Paint {
        anti_alias: true,
        ..Default::default()
    };
    paint.set_color_rgba8(color.r, color.g, color.b, color.a);
    let stroke = Stroke {
        width,
        ..Default::default()
    };
    pixmap.stroke_path(&path, &paint, &stroke, Transform::identity(), None);
}

fn build_rounded_rect_path(rect: Rect, radius: f32) -> Option<tiny_skia::Path> {
    if rect.width <= 0.0 || rect.height <= 0.0 {
        return None;
    }
    let r = radius.min(rect.width * 0.5).min(rect.height * 0.5).max(0.0);
    if r <= 0.5 {
        let skia_rect = tiny_skia::Rect::from_xywh(rect.x, rect.y, rect.width, rect.height)?;
        return Some(PathBuilder::from_rect(skia_rect));
    }

    let k = 0.552_284_8 * r;
    let x0 = rect.x;
    let y0 = rect.y;
    let x1 = rect.x + rect.width;
    let y1 = rect.y + rect.height;

    let mut pb = PathBuilder::new();
    pb.move_to(x0 + r, y0);
    pb.line_to(x1 - r, y0);
    pb.cubic_to(x1 - r + k, y0, x1, y0 + r - k, x1, y0 + r);
    pb.line_to(x1, y1 - r);
    pb.cubic_to(x1, y1 - r + k, x1 - r + k, y1, x1 - r, y1);
    pb.line_to(x0 + r, y1);
    pb.cubic_to(x0 + r - k, y1, x0, y1 - r + k, x0, y1 - r);
    pb.line_to(x0, y0 + r);
    pb.cubic_to(x0, y0 + r - k, x0 + r - k, y0, x0 + r, y0);
    pb.close();
    pb.finish()
}

#[allow(clippy::too_many_arguments)]
pub fn draw_text_clipped(
    pixmap: &mut Pixmap,
    glyphs: &mut GlyphCache,
    text: &str,
    start_x: f32,
    start_y: f32,
    font_size: f32,
    color: Color,
    clip: Rect,
) {
    draw_text_styled(
        pixmap, glyphs, text, start_x, start_y, font_size, false, false, color, clip,
    );
}

#[allow(clippy::too_many_arguments)]
pub fn draw_text_styled(
    pixmap: &mut Pixmap,
    glyphs: &mut GlyphCache,
    text: &str,
    start_x: f32,
    start_y: f32,
    font_size: f32,
    bold: bool,
    mono: bool,
    color: Color,
    clip: Rect,
) {
    let baseline_offset = font_size * 0.92;
    let baseline_y = start_y + baseline_offset;
    let pix_w = pixmap.width() as i32;
    let pix_h = pixmap.height() as i32;

    let min_x = (clip.x.floor() as i32).max(0);
    let max_x = ((clip.x + clip.width).ceil() as i32).min(pix_w);
    let min_y = (clip.y.floor() as i32).max(0);
    let max_y = ((clip.y + clip.height).ceil() as i32).min(pix_h);

    let pixels = pixmap.pixels_mut();
    let mut cursor_x = start_x;

    for ch in text.chars() {
        let (metrics, bitmap) = glyphs.rasterize(ch, font_size, bold, mono);
        let glyph_x = cursor_x.round() as i32 + metrics.xmin;
        let glyph_y = baseline_y.round() as i32 - metrics.height as i32 - metrics.ymin;

        for row in 0..metrics.height {
            let py = glyph_y + row as i32;
            if py < min_y || py >= max_y {
                continue;
            }
            for col in 0..metrics.width {
                let alpha = bitmap[row * metrics.width + col];
                if alpha == 0 {
                    continue;
                }
                let px = glyph_x + col as i32;
                if px >= min_x && px < max_x {
                    let idx = (py * pix_w + px) as usize;
                    pixels[idx] = blend_pixel(pixels[idx], color, alpha);
                }
            }
        }
        cursor_x += metrics.advance_width;
    }
}

fn intersect_rect(a: Rect, b: Rect) -> Rect {
    let x0 = a.x.max(b.x);
    let y0 = a.y.max(b.y);
    let x1 = (a.x + a.width).min(b.x + b.width);
    let y1 = (a.y + a.height).min(b.y + b.height);
    Rect {
        x: x0,
        y: y0,
        width: (x1 - x0).max(0.0),
        height: (y1 - y0).max(0.0),
    }
}

fn blend_pixel(
    destination: PremultipliedColorU8,
    source: Color,
    glyph_alpha: u8,
) -> PremultipliedColorU8 {
    let alpha = (glyph_alpha as u32 * source.a as u32) / 255;
    let inv = 255 - alpha;

    let r = (source.r as u32 * alpha + destination.red() as u32 * inv) / 255;
    let g = (source.g as u32 * alpha + destination.green() as u32 * inv) / 255;
    let b = (source.b as u32 * alpha + destination.blue() as u32 * inv) / 255;

    PremultipliedColorU8::from_rgba(r as u8, g as u8, b as u8, 255)
        .unwrap_or(destination)
}
