use rune::{Color, El, Family, TextEdit, TextStyle, col, el, icon, row, text};
use rune_kit::{Kit, PaletteSeed, SegmentedMetrics, TextInput};

pub const DISPLAY: Family = Family::Named("Marcellus");
pub const TALL: f32 = 48.0;

#[derive(Clone, Copy)]
pub struct Pal {
    pub dark: bool,
    pub bg: Color,
    pub surface: Color,
    pub card: Color,
    pub raised: Color,
    pub border: Color,
    pub border_strong: Color,
    pub text: Color,
    pub secondary: Color,
    pub muted: Color,
    pub accent: Color,
    pub accent_fg: Color,
    pub accent_soft: Color,
    pub bubble: Color,
    pub success: Color,
    pub danger: Color,
}

fn hex(v: u32) -> Color {
    let channel = |shift: u32| {
        let c = ((v >> shift) & 0xff) as f32 / 255.0;
        if c <= 0.04045 {
            c / 12.92
        } else {
            ((c + 0.055) / 1.055).powf(2.4)
        }
    };
    Color {
        r: channel(16),
        g: channel(8),
        b: channel(0),
        a: 1.0,
    }
}

impl Pal {
    pub fn new(dark: bool) -> Self {
        if dark {
            Self {
                dark,
                bg: hex(0x0B0B0C),
                surface: hex(0x101011),
                card: hex(0x161617),
                raised: hex(0x202022),
                border: hex(0x28282A),
                border_strong: hex(0x3C3C3F),
                text: hex(0xF2F2F0),
                secondary: hex(0xB5B5B2),
                muted: hex(0x8F8F8C),
                accent: hex(0xE5A446),
                accent_fg: hex(0x181004),
                accent_soft: hex(0xE5A446).alpha(0.13),
                bubble: hex(0x1D1D1F),
                success: hex(0x6CC495),
                danger: hex(0xF0765F),
            }
        } else {
            Self {
                dark,
                bg: hex(0xFAFAFA),
                surface: hex(0xF1F1F1),
                card: hex(0xFFFFFF),
                raised: hex(0xEFEFEF),
                border: hex(0xE4E4E4),
                border_strong: hex(0xCCCCCC),
                text: hex(0x141415),
                secondary: hex(0x48484A),
                muted: hex(0x6C6C70),
                accent: hex(0x8F5A0A),
                accent_fg: hex(0xFFFFFF),
                accent_soft: hex(0x8F5A0A).alpha(0.10),
                bubble: hex(0xEDEDED),
                success: hex(0x1E7A4F),
                danger: hex(0xB23B2C),
            }
        }
    }

    pub fn kit(&self) -> Kit {
        let mut kit = Kit::from_palette(PaletteSeed {
            bg: self.card,
            fg: self.text,
            accent: self.accent,
        });
        kit.metrics.segmented =
            Some(SegmentedMetrics { height: 34.0, padding_x: 14.0, radius: 17.0, inset: 2.0, gap: 0.0 });
        kit.c.knob = Color::WHITE;
        kit.c.knob_on = Color::WHITE;
        kit
    }

    pub fn shade(&self) -> Color {
        hex(0x000000).alpha(if self.dark { 0.45 } else { 0.08 })
    }
}

pub fn style(size: f32, weight: f32) -> TextStyle {
    TextStyle::new(size, weight)
}

pub fn label(s: impl Into<String>, size: f32, color: Color) -> El {
    text(s).font(style(size, 400.0)).color(color)
}

pub fn strong(s: impl Into<String>, size: f32, color: Color) -> El {
    text(s).font(style(size, 600.0)).color(color)
}

pub fn display(s: impl Into<String>, size: f32, color: Color) -> El {
    text(s)
        .font(style(size, 400.0).family(DISPLAY))
        .color(color)
}

pub fn panel(p: &Pal) -> El {
    col()
        .w_full()
        .padding(16.0)
        .gap(12.0)
        .radius(20.0)
        .fill(p.card)
        .border(1.0, p.border)
}

pub fn chip(s: impl Into<String>, fg: Color, bg: Color) -> El {
    row()
        .h(24.0)
        .px(10.0)
        .radius(12.0)
        .fill(bg)
        .center_y()
        .shrink()
        .child(text(s).font(style(11.0, 600.0)).color(fg))
}

#[derive(Clone, Copy, PartialEq)]
pub enum Kind {
    Primary,
    Secondary,
    Ghost,
    Danger,
}

pub fn button(p: &Pal, key: impl Into<String>, title: impl Into<String>, kind: Kind) -> El {
    pressed(p, key, None, title, kind)
}

pub fn marked(p: &Pal, key: impl Into<String>, mark: &'static rune::Icon, title: impl Into<String>, kind: Kind) -> El {
    pressed(p, key, Some(mark), title, kind)
}

fn pressed(
    p: &Pal,
    key: impl Into<String>,
    mark: Option<&'static rune::Icon>,
    title: impl Into<String>,
    kind: Kind,
) -> El {
    let title = title.into();
    let (bg, fg) = match kind {
        Kind::Primary => (p.accent, p.accent_fg),
        Kind::Secondary => (p.raised, p.text),
        Kind::Ghost => (Color::TRANSPARENT, p.secondary),
        Kind::Danger => (p.danger.alpha(0.15), p.danger),
    };
    row()
        .key(key)
        .role("button")
        .label(title.clone())
        .focusable(true)
        .h(36.0)
        .px(16.0)
        .radius(18.0)
        .fill(bg)
        .center()
        .shrink()
        .gap(8.0)
        .hover_brightness(1.08)
        .press_scale(0.96)
        .children(mark.map(|mark| icon(mark, 17.0).color(fg)))
        .child(text(title).font(style(13.0, 600.0)).color(fg))
}

pub fn field(p: &Pal, edit: &TextEdit, input: El) -> El {
    let edge = if edit.focused { p.accent } else { p.border_strong };
    input.no_focus_ring().min_h(TALL).px(8.0).radius(16.0).fill(p.card).border(1.0, edge)
}

pub fn entry(edit: &TextEdit, hint: &str) -> TextInput {
    TextInput::new(edit).plain().placeholder(hint).label(hint).text_style(style(15.0, 400.0)).height(TALL).width(None)
}

pub fn finder(edit: &TextEdit, hint: &str) -> TextInput {
    let input = entry(edit, hint).leading_icon(&super::icons::SEARCH).leading_icon_size(18.0);
    if edit.text.is_empty() { input } else { input.clear_button() }
}

pub fn find(p: &Pal, edit: &TextEdit, input: El) -> El {
    field(p, edit, input).radius(TALL / 2.0)
}

pub fn icon_button(p: &Pal, key: impl Into<String>, glyph: &'static rune::Icon, name: &str) -> El {
    row()
        .key(key)
        .role("button")
        .label(name)
        .help(name)
        .focusable(true)
        .size(40.0, 40.0)
        .radius(20.0)
        .center()
        .shrink()
        .hover(p.raised)
        .press_scale(0.92)
        .child(
            icon(glyph, 18.0)
                .key(glyph.name)
                .transition(super::motion::swap())
                .color(p.secondary),
        )
}

pub fn pill(p: &Pal, key: impl Into<String>, title: impl Into<String>, on: bool) -> El {
    let title = title.into();
    row()
        .key(key)
        .role("button")
        .a11y_selected(on)
        .label(title.clone())
        .focusable(true)
        .h(36.0)
        .px(14.0)
        .radius(16.0)
        .fill(if on {
            p.accent_soft
        } else {
            p.raised.alpha(0.55)
        })
        .center()
        .shrink()
        .hover_brightness(1.08)
        .press_brightness(1.2)
        .press_scale(0.96)
        .child(
            text(title)
                .font(style(12.5, 500.0))
                .color(if on { p.accent } else { p.secondary }),
        )
}

pub fn bullet(p: &Pal, s: impl Into<String>) -> El {
    row()
        .w_full()
        .gap(8.0)
        .child(label("•", 12.5, p.accent).shrink())
        .child(label(s, 12.5, p.secondary).grow(1.0).min_w(0.0).wrap())
}

pub fn divider(p: &Pal) -> El {
    el().w_full().h(1.0).fill(p.border.alpha(0.7))
}

pub fn section_title(p: &Pal, title: &str) -> El {
    col()
        .w_full()
        .pt(12.0)
        .px(4.0)
        .child(display(title, 17.0, p.text))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn light(c: Color) -> f32 {
        0.2126 * c.r + 0.7152 * c.g + 0.0722 * c.b
    }

    fn contrast(a: Color, b: Color) -> f32 {
        let (high, low) = (light(a).max(light(b)), light(a).min(light(b)));
        (high + 0.05) / (low + 0.05)
    }

    #[test]
    fn words_and_marks_are_readable_on_every_surface_in_both_themes() {
        for dark in [true, false] {
            let pal = Pal::new(dark);
            for (name, ground) in [("card", pal.card), ("raised", pal.raised), ("bg", pal.bg)] {
                for (role, color) in [
                    ("text", pal.text),
                    ("secondary", pal.secondary),
                    ("muted", pal.muted),
                    ("accent", pal.accent),
                    ("success", pal.success),
                    ("danger", pal.danger),
                ] {
                    let ratio = contrast(color, ground);
                    assert!(ratio >= 4.5, "{role} on {name} (dark={dark}) is {ratio:.2}");
                }
            }
            assert!(contrast(pal.accent_fg, pal.accent) >= 4.5, "button text dark={dark}");
        }
    }

    #[test]
    fn switches_have_a_bright_knob_in_both_themes() {
        for dark in [true, false] {
            let kit = Pal::new(dark).kit();
            assert!(light(kit.c.knob) > 0.9 && light(kit.c.knob_on) > 0.9, "dark={dark}");
            assert!(contrast(kit.c.knob_on, kit.c.bg_accent) >= 1.8, "knob on its track, dark={dark}");
        }
    }
}
