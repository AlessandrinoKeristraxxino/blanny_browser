use blanny_css::Color;
use blanny_layout::Rect;
use blanny_render::{draw_text_styled, fill_rounded_rect, stroke_rounded_rect, GlyphCache};
use tiny_skia::Pixmap;

pub const TAB_BAR_HEIGHT: f32 = 38.0;
pub const TOOLBAR_HEIGHT: f32 = 48.0;
pub const CHROME_TOP_HEIGHT: f32 = TAB_BAR_HEIGHT + TOOLBAR_HEIGHT;
pub const STATUS_BAR_HEIGHT: f32 = 24.0;
pub const SCROLLBAR_WIDTH: f32 = 10.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ChromeAction {
    SelectTab(usize),
    CloseTab(usize),
    NewTab,
    Back,
    Forward,
    Reload,
    Home,
    FocusUrl,
    Viewport,
    ScrollbarTrack,
}

#[derive(Debug, Clone)]
pub struct TabLayoutRect {
    pub body: Rect,
    pub close_btn: Rect,
}

#[derive(Debug, Clone)]
pub struct ChromeLayout {
    pub tabs: Vec<TabLayoutRect>,
    pub new_tab_btn: Rect,
    pub back_btn: Rect,
    pub forward_btn: Rect,
    pub reload_btn: Rect,
    pub home_btn: Rect,
    pub url_bar: Rect,
    pub status_pill: Rect,
    pub viewport: Rect,
    pub status_bar: Rect,
    pub scrollbar_track: Rect,
    pub scrollbar_thumb: Option<Rect>,
}

impl ChromeLayout {
    pub fn compute(
        width: f32,
        height: f32,
        tab_count: usize,
        content_height: f32,
        scroll_y: f32,
    ) -> Self {
        // Tab bar geometry
        let count = tab_count.max(1);
        let new_btn_sz = 26.0;
        let avail_for_tabs = (width - 24.0 - new_btn_sz - 8.0).max(80.0);
        let tab_gap = 6.0;
        let max_tab_w = 210.0;
        let tab_w = ((avail_for_tabs - tab_gap * (count.saturating_sub(1) as f32)) / count as f32)
            .clamp(76.0, max_tab_w);

        let mut tabs = Vec::with_capacity(count);
        let mut cursor_x = 10.0;
        for _ in 0..count {
            let body = Rect {
                x: cursor_x,
                y: 6.0,
                width: tab_w,
                height: TAB_BAR_HEIGHT - 6.0,
            };
            let close_btn = Rect {
                x: body.x + body.width - 22.0,
                y: body.y + 7.0,
                width: 16.0,
                height: 16.0,
            };
            tabs.push(TabLayoutRect { body, close_btn });
            cursor_x += tab_w + tab_gap;
        }
        let new_tab_btn = Rect {
            x: cursor_x + 2.0,
            y: 8.0,
            width: new_btn_sz,
            height: 24.0,
        };

        // Toolbar geometry
        let btn_y = TAB_BAR_HEIGHT + 8.0;
        let btn_sz = 32.0;
        let gap = 6.0;

        let back_btn = Rect {
            x: 12.0,
            y: btn_y,
            width: btn_sz,
            height: btn_sz,
        };
        let forward_btn = Rect {
            x: back_btn.x + btn_sz + gap,
            y: btn_y,
            width: btn_sz,
            height: btn_sz,
        };
        let reload_btn = Rect {
            x: forward_btn.x + btn_sz + gap,
            y: btn_y,
            width: btn_sz,
            height: btn_sz,
        };
        let home_btn = Rect {
            x: reload_btn.x + btn_sz + gap,
            y: btn_y,
            width: btn_sz,
            height: btn_sz,
        };

        let pill_w = if width >= 780.0 { 154.0 } else { 0.0 };
        let status_pill = Rect {
            x: (width - pill_w - 12.0).max(0.0),
            y: TAB_BAR_HEIGHT + 9.0,
            width: pill_w,
            height: 30.0,
        };

        let url_x = home_btn.x + btn_sz + 12.0;
        let url_right = if pill_w > 0.0 {
            status_pill.x - 10.0
        } else {
            width - 12.0
        };
        let url_bar = Rect {
            x: url_x,
            y: TAB_BAR_HEIGHT + 7.0,
            width: (url_right - url_x).max(80.0),
            height: 34.0,
        };

        let vp_height = (height - CHROME_TOP_HEIGHT - STATUS_BAR_HEIGHT).max(1.0);
        let needs_scrollbar = content_height > vp_height + 1.0;
        let vp_width = if needs_scrollbar {
            (width - SCROLLBAR_WIDTH).max(1.0)
        } else {
            width.max(1.0)
        };

        let viewport = Rect {
            x: 0.0,
            y: CHROME_TOP_HEIGHT,
            width: vp_width,
            height: vp_height,
        };

        let scrollbar_track = Rect {
            x: vp_width,
            y: CHROME_TOP_HEIGHT,
            width: if needs_scrollbar { SCROLLBAR_WIDTH } else { 0.0 },
            height: vp_height,
        };

        let scrollbar_thumb = if needs_scrollbar && content_height > 0.0 {
            let ratio = (vp_height / content_height).clamp(0.06, 1.0);
            let thumb_h = (vp_height * ratio).max(28.0).min(vp_height);
            let max_scroll = (content_height - vp_height).max(1.0);
            let scroll_frac = (scroll_y / max_scroll).clamp(0.0, 1.0);
            let thumb_y = CHROME_TOP_HEIGHT + scroll_frac * (vp_height - thumb_h);
            Some(Rect {
                x: scrollbar_track.x + 2.0,
                y: thumb_y + 2.0,
                width: (SCROLLBAR_WIDTH - 4.0).max(2.0),
                height: (thumb_h - 4.0).max(16.0),
            })
        } else {
            None
        };

        let status_bar = Rect {
            x: 0.0,
            y: CHROME_TOP_HEIGHT + vp_height,
            width,
            height: STATUS_BAR_HEIGHT,
        };

        Self {
            tabs,
            new_tab_btn,
            back_btn,
            forward_btn,
            reload_btn,
            home_btn,
            url_bar,
            status_pill,
            viewport,
            status_bar,
            scrollbar_track,
            scrollbar_thumb,
        }
    }

    pub fn hit_test(&self, x: f32, y: f32) -> ChromeAction {
        for (idx, tab) in self.tabs.iter().enumerate() {
            if tab.close_btn.contains(x, y) {
                return ChromeAction::CloseTab(idx);
            }
            if tab.body.contains(x, y) {
                return ChromeAction::SelectTab(idx);
            }
        }
        if self.new_tab_btn.contains(x, y) {
            return ChromeAction::NewTab;
        }
        if self.back_btn.contains(x, y) {
            ChromeAction::Back
        } else if self.forward_btn.contains(x, y) {
            ChromeAction::Forward
        } else if self.reload_btn.contains(x, y) {
            ChromeAction::Reload
        } else if self.home_btn.contains(x, y) {
            ChromeAction::Home
        } else if self.url_bar.contains(x, y) {
            ChromeAction::FocusUrl
        } else if self.scrollbar_track.width > 0.0 && self.scrollbar_track.contains(x, y) {
            ChromeAction::ScrollbarTrack
        } else {
            ChromeAction::Viewport
        }
    }
}

pub struct ChromeState<'a> {
    pub tab_titles: &'a [&'a str],
    pub active_tab: usize,
    pub can_back: bool,
    pub can_forward: bool,
    pub url_text: &'a str,
    pub url_focused: bool,
    pub cursor_pos: usize,
    pub hovered: Option<ChromeAction>,
    pub status_text: &'a str,
    pub hovered_href: Option<&'a str>,
}

pub fn paint_chrome(
    pixmap: &mut Pixmap,
    layout: &ChromeLayout,
    state: &ChromeState<'_>,
    glyphs: &mut GlyphCache,
) {
    let win_w = pixmap.width() as f32;

    // Tab strip background (#090e1a).
    fill_rounded_rect(
        pixmap,
        Rect {
            x: 0.0,
            y: 0.0,
            width: win_w,
            height: TAB_BAR_HEIGHT,
        },
        0.0,
        Color::rgb(9, 14, 26),
    );

    for (idx, tab_rect) in layout.tabs.iter().enumerate() {
        let is_active = idx == state.active_tab;
        let is_hovered = state.hovered == Some(ChromeAction::SelectTab(idx))
            || state.hovered == Some(ChromeAction::CloseTab(idx));

        let bg = if is_active {
            Color::rgb(15, 23, 42)
        } else if is_hovered {
            Color::rgb(22, 32, 54)
        } else {
            Color::rgb(14, 21, 37)
        };
        fill_rounded_rect(pixmap, tab_rect.body, 8.0, bg);
        if is_active {
            // Flatten bottom edge so active tab merges cleanly with toolbar.
            fill_rounded_rect(
                pixmap,
                Rect {
                    x: tab_rect.body.x,
                    y: TAB_BAR_HEIGHT - 8.0,
                    width: tab_rect.body.width,
                    height: 8.0,
                },
                0.0,
                bg,
            );
        }

        let title = state.tab_titles.get(idx).copied().unwrap_or("New Tab");
        let title_clip = Rect {
            x: tab_rect.body.x + 10.0,
            y: tab_rect.body.y + 4.0,
            width: (tab_rect.body.width - 36.0).max(10.0),
            height: tab_rect.body.height - 6.0,
        };
        let title_color = if is_active {
            Color::rgb(241, 245, 249)
        } else {
            Color::rgb(148, 163, 184)
        };
        draw_text_styled(
            pixmap,
            glyphs,
            title,
            title_clip.x,
            tab_rect.body.y + 8.0,
            12.5,
            is_active,
            false,
            title_color,
            title_clip,
        );

        let close_hovered = state.hovered == Some(ChromeAction::CloseTab(idx));
        if close_hovered {
            fill_rounded_rect(pixmap, tab_rect.close_btn, 4.0, Color::rgb(51, 65, 85));
        }
        draw_text_styled(
            pixmap,
            glyphs,
            "x",
            tab_rect.close_btn.x + 4.5,
            tab_rect.close_btn.y + 1.0,
            12.0,
            false,
            false,
            if close_hovered {
                Color::rgb(248, 250, 252)
            } else {
                Color::rgb(100, 116, 139)
            },
            tab_rect.close_btn,
        );
    }

    // '+' New Tab button
    let plus_hovered = state.hovered == Some(ChromeAction::NewTab);
    fill_rounded_rect(
        pixmap,
        layout.new_tab_btn,
        6.0,
        if plus_hovered {
            Color::rgb(30, 41, 59)
        } else {
            Color::rgb(15, 23, 42)
        },
    );
    draw_text_styled(
        pixmap,
        glyphs,
        "+",
        layout.new_tab_btn.x + 8.0,
        layout.new_tab_btn.y + 3.0,
        15.0,
        true,
        false,
        Color::rgb(203, 213, 225),
        layout.new_tab_btn,
    );

    // Toolbar background + bottom divider (#0f172a).
    fill_rounded_rect(
        pixmap,
        Rect {
            x: 0.0,
            y: TAB_BAR_HEIGHT,
            width: win_w,
            height: TOOLBAR_HEIGHT,
        },
        0.0,
        Color::rgb(15, 23, 42),
    );
    fill_rounded_rect(
        pixmap,
        Rect {
            x: 0.0,
            y: CHROME_TOP_HEIGHT - 1.0,
            width: win_w,
            height: 1.0,
        },
        0.0,
        Color::rgb(30, 41, 59),
    );

    draw_nav_button(
        pixmap,
        layout.back_btn,
        "<",
        state.can_back,
        state.hovered == Some(ChromeAction::Back),
        glyphs,
    );
    draw_nav_button(
        pixmap,
        layout.forward_btn,
        ">",
        state.can_forward,
        state.hovered == Some(ChromeAction::Forward),
        glyphs,
    );
    draw_nav_button(
        pixmap,
        layout.reload_btn,
        "R",
        true,
        state.hovered == Some(ChromeAction::Reload),
        glyphs,
    );
    draw_nav_button(
        pixmap,
        layout.home_btn,
        "H",
        true,
        state.hovered == Some(ChromeAction::Home),
        glyphs,
    );

    // URL Bar.
    let url_bg = if state.url_focused {
        Color::rgb(10, 15, 28)
    } else {
        Color::rgb(30, 41, 59)
    };
    let url_border = if state.url_focused {
        Color::rgb(59, 130, 246)
    } else if state.hovered == Some(ChromeAction::FocusUrl) {
        Color::rgb(71, 85, 105)
    } else {
        Color::rgb(51, 65, 85)
    };
    fill_rounded_rect(pixmap, layout.url_bar, 8.0, url_bg);
    stroke_rounded_rect(pixmap, layout.url_bar, 8.0, 1.5, url_border);

    let url_text_clip = Rect {
        x: layout.url_bar.x + 12.0,
        y: layout.url_bar.y + 4.0,
        width: (layout.url_bar.width - 24.0).max(10.0),
        height: layout.url_bar.height - 8.0,
    };
    let font_size = 13.5;
    let text_y = layout.url_bar.y + 8.5;
    draw_text_styled(
        pixmap,
        glyphs,
        state.url_text,
        url_text_clip.x,
        text_y,
        font_size,
        false,
        false,
        Color::rgb(241, 245, 249),
        url_text_clip,
    );

    if state.url_focused {
        let prefix: String = state.url_text.chars().take(state.cursor_pos).collect();
        let caret_x = (url_text_clip.x + glyphs.measure_text(&prefix, font_size, false, false))
            .min(url_text_clip.x + url_text_clip.width - 2.0);
        fill_rounded_rect(
            pixmap,
            Rect {
                x: caret_x,
                y: layout.url_bar.y + 7.0,
                width: 1.5,
                height: 20.0,
            },
            0.0,
            Color::rgb(96, 165, 250),
        );
    }

    // Engine badge pill.
    if layout.status_pill.width > 0.0 {
        fill_rounded_rect(pixmap, layout.status_pill, 7.0, Color::rgb(23, 37, 84));
        stroke_rounded_rect(pixmap, layout.status_pill, 7.0, 1.0, Color::rgb(30, 64, 175));
        let label = "LampVM | LAS+JS";
        let lw = glyphs.measure_text(label, 12.0, true, false);
        let lx = layout.status_pill.x + ((layout.status_pill.width - lw) * 0.5).max(0.0);
        draw_text_styled(
            pixmap,
            glyphs,
            label,
            lx,
            layout.status_pill.y + 7.5,
            12.0,
            true,
            false,
            Color::rgb(147, 197, 253),
            layout.status_pill,
        );
    }

    // Scrollbar track & thumb.
    if layout.scrollbar_track.width > 0.0 {
        fill_rounded_rect(
            pixmap,
            layout.scrollbar_track,
            0.0,
            Color::rgb(241, 245, 249),
        );
        if let Some(thumb) = layout.scrollbar_thumb {
            fill_rounded_rect(pixmap, thumb, 3.0, Color::rgb(148, 163, 184));
        }
    }

    // Bottom status bar.
    fill_rounded_rect(pixmap, layout.status_bar, 0.0, Color::rgb(9, 14, 26));
    fill_rounded_rect(
        pixmap,
        Rect {
            x: 0.0,
            y: layout.status_bar.y,
            width: win_w,
            height: 1.0,
        },
        0.0,
        Color::rgb(30, 41, 59),
    );
    let footer_label = state.hovered_href.unwrap_or(state.status_text);
    let footer_color = if state.hovered_href.is_some() {
        Color::rgb(96, 165, 250)
    } else {
        Color::rgb(148, 163, 184)
    };
    draw_text_styled(
        pixmap,
        glyphs,
        footer_label,
        12.0,
        layout.status_bar.y + 4.5,
        12.0,
        false,
        false,
        footer_color,
        layout.status_bar,
    );
}

fn draw_nav_button(
    pixmap: &mut Pixmap,
    rect: Rect,
    label: &str,
    enabled: bool,
    hovered: bool,
    glyphs: &mut GlyphCache,
) {
    let bg = if !enabled {
        Color::rgb(22, 31, 48)
    } else if hovered {
        Color::rgb(51, 65, 85)
    } else {
        Color::rgb(30, 41, 59)
    };
    let fg = if enabled {
        Color::rgb(226, 232, 240)
    } else {
        Color::rgb(71, 85, 105)
    };
    fill_rounded_rect(pixmap, rect, 7.0, bg);
    let text_w = glyphs.measure_text(label, 14.0, true, false);
    let tx = rect.x + ((rect.width - text_w) * 0.5).max(0.0);
    let ty = rect.y + 7.5;
    draw_text_styled(pixmap, glyphs, label, tx, ty, 14.0, true, false, fg, rect);
}
