//! Glass panels over the scene, in one of a few looks (typeface and colour).

use crate::settings::Look;
use egui::{Color32, Context, CornerRadius, FontData, FontDefinitions, FontFamily, FontId, Frame, Margin, Response, RichText, Sense, Shadow, Stroke, TextStyle, Ui, vec2};
use std::sync::{Arc, atomic::{AtomicU8, Ordering}};

/// Colours for one look.
#[derive(Clone, Copy)]
pub struct Palette {
    /// Panel fill.
    pub glass: Color32,
    pub text: Color32,
    pub dim: Color32,
    pub accent: Color32,
    /// Text drawn on top of `accent`.
    pub on_accent: Color32,
    pub line: Color32,
    /// Widget backgrounds: resting, hovered, pressed.
    pub widgets: [Color32; 3],
    pub selection: Color32,
}

/// A face inside a system font file; collections hold several.
struct Face {
    dir: &'static str,
    file: &'static str,
    index: u32,
}

struct Type {
    heading: Face,
    body: Face,
    heading_size: f32,
    body_size: f32,
}

const SYS: &str = "/System/Library/Fonts/";
const SUP: &str = "/System/Library/Fonts/Supplemental/";

static LOOK: AtomicU8 = AtomicU8::new(0);

fn rgba(r: u8, g: u8, b: u8, a: u8) -> Color32 {
    Color32::from_rgba_unmultiplied(r, g, b, a)
}

fn rgb(r: u8, g: u8, b: u8) -> Color32 {
    Color32::from_rgb(r, g, b)
}

pub fn look() -> Look {
    Look::ALL[LOOK.load(Ordering::Relaxed) as usize]
}

/// Colours of the look in use.
pub fn pal() -> Palette {
    palette(look())
}

pub fn palette(look: Look) -> Palette {
    match look {
        Look::Evergreen => Palette {
            glass: rgba(14, 27, 21, 228),
            text: rgb(241, 234, 216),
            dim: rgb(163, 177, 160),
            accent: rgb(215, 176, 104),
            on_accent: rgb(22, 26, 16),
            line: rgba(220, 235, 215, 26),
            widgets: [rgba(58, 88, 70, 110), rgba(76, 112, 90, 170), rgba(128, 118, 70, 210)],
            selection: rgb(128, 104, 52),
        },
        Look::Velvet => Palette {
            glass: rgba(38, 10, 18, 228),
            text: rgb(248, 238, 228),
            dim: rgb(196, 164, 164),
            accent: rgb(230, 201, 146),
            on_accent: rgb(44, 14, 20),
            line: rgba(255, 220, 220, 26),
            widgets: [rgba(104, 38, 52, 110), rgba(132, 52, 68, 170), rgba(160, 104, 86, 210)],
            selection: rgb(150, 96, 70),
        },
        Look::Frost => Palette {
            glass: rgba(13, 19, 30, 230),
            text: rgb(236, 242, 248),
            dim: rgb(146, 162, 182),
            accent: rgb(236, 94, 90),
            on_accent: rgb(255, 248, 246),
            line: rgba(200, 220, 255, 28),
            widgets: [rgba(52, 70, 96, 110), rgba(68, 90, 122, 170), rgba(148, 74, 86, 210)],
            selection: rgb(150, 64, 70),
        },
        Look::Hearth => Palette {
            glass: rgba(28, 19, 14, 230),
            text: rgb(245, 228, 200),
            dim: rgb(184, 160, 130),
            accent: rgb(242, 146, 64),
            on_accent: rgb(34, 16, 6),
            line: rgba(255, 220, 180, 28),
            widgets: [rgba(96, 62, 38, 110), rgba(120, 80, 50, 170), rgba(168, 98, 46, 210)],
            selection: rgb(160, 90, 36),
        },
        Look::Original => Palette {
            glass: Color32::from_rgba_premultiplied(20, 13, 10, 222),
            text: rgb(242, 230, 212),
            dim: rgb(178, 160, 139),
            accent: rgb(235, 181, 99),
            on_accent: rgb(34, 20, 10),
            line: Color32::from_rgba_premultiplied(32, 25, 17, 34),
            widgets: [
                Color32::from_rgba_premultiplied(44, 34, 26, 120),
                Color32::from_rgba_premultiplied(74, 56, 38, 170),
                Color32::from_rgba_premultiplied(112, 78, 42, 200),
            ],
            selection: rgb(150, 96, 40),
        },
    }
}

fn typeface(look: Look) -> Type {
    let f = |dir, file, index| Face { dir, file, index };
    match look {
        Look::Evergreen => Type { heading: f(SUP, "Iowan Old Style.ttc", 1), body: f(SUP, "Seravek.ttc", 0), heading_size: 22.0, body_size: 14.0 },
        Look::Velvet => Type { heading: f(SUP, "Didot.ttc", 2), body: f(SYS, "Palatino.ttc", 0), heading_size: 24.0, body_size: 14.0 },
        Look::Frost => Type { heading: f(SYS, "Avenir Next.ttc", 2), body: f(SYS, "Avenir Next.ttc", 5), heading_size: 21.0, body_size: 13.5 },
        Look::Hearth => Type { heading: f(SUP, "Charter.ttc", 5), body: f(SUP, "Charter.ttc", 0), heading_size: 22.0, body_size: 13.5 },
        Look::Original => Type { heading: f(SYS, "NewYork.ttf", 0), body: f(SYS, "SFNS.ttf", 0), heading_size: 21.0, body_size: 13.5 },
    }
}

pub fn heading() -> FontFamily {
    FontFamily::Name("heading".into())
}

/// Sets fonts and widget colours for `look`; safe to call again to switch.
pub fn install(ctx: &Context, look: Look) {
    LOOK.store(Look::ALL.iter().position(|l| *l == look).unwrap_or(0) as u8, Ordering::Relaxed);
    let t = typeface(look);
    let c = palette(look);
    let mut fonts = FontDefinitions::default();
    // Use the system faces when present; egui's own are the fallback.
    let mut add = |name: &str, face: &Face, family: FontFamily| {
        if let Ok(bytes) = std::fs::read(format!("{}{}", face.dir, face.file)) {
            let mut data = FontData::from_owned(bytes);
            data.index = face.index;
            fonts.font_data.insert(name.into(), Arc::new(data));
            fonts.families.entry(family).or_default().insert(0, name.into());
        }
    };
    add("body", &t.body, FontFamily::Proportional);
    add("heading", &t.heading, heading());
    let rest = fonts.families[&FontFamily::Proportional].clone();
    fonts.families.entry(heading()).or_default().extend(rest);
    ctx.set_fonts(fonts);
    ctx.set_theme(egui::Theme::Dark);
    ctx.global_style_mut(|s| {
        s.text_styles = [
            (TextStyle::Heading, FontId::new(t.heading_size, heading())),
            (TextStyle::Body, FontId::proportional(t.body_size)),
            (TextStyle::Button, FontId::proportional(t.body_size)),
            (TextStyle::Small, FontId::proportional(t.body_size - 2.0)),
            (TextStyle::Monospace, FontId::monospace(12.0)),
        ]
        .into();
        s.spacing.item_spacing = vec2(8.0, 7.0);
        s.spacing.button_padding = vec2(10.0, 5.0);
        s.spacing.slider_width = 190.0;
        s.interaction.selectable_labels = false;
        let v = &mut s.visuals;
        v.override_text_color = Some(c.text);
        v.panel_fill = Color32::TRANSPARENT;
        v.window_fill = c.glass;
        v.extreme_bg_color = Color32::from_black_alpha(150);
        v.selection.bg_fill = c.selection;
        v.selection.stroke = Stroke::new(1.0, c.text);
        v.slider_trailing_fill = true;
        let r = CornerRadius::same(8);
        let [rest, hover, press] = c.widgets;
        for (w, fill) in [(&mut v.widgets.inactive, rest), (&mut v.widgets.hovered, hover), (&mut v.widgets.active, press), (&mut v.widgets.open, hover)] {
            w.corner_radius = r;
            w.bg_fill = fill;
            w.weak_bg_fill = fill;
            w.bg_stroke = Stroke::NONE;
            w.expansion = 0.0;
            w.fg_stroke = Stroke::new(1.2, c.text);
        }
        v.widgets.noninteractive.bg_stroke = Stroke::new(1.0, c.line);
    });
}

pub fn glass() -> Frame {
    let c = pal();
    Frame::new()
        .fill(c.glass)
        .stroke(Stroke::new(1.0, c.line))
        .corner_radius(16)
        .inner_margin(Margin::same(16))
        .shadow(Shadow { offset: [0, 8], blur: 28, spread: 0, color: Color32::from_black_alpha(120) })
}

/// Text button that fills with the accent when selected.
pub fn pill(ui: &mut Ui, text: &str, on: bool) -> Response {
    let c = pal();
    let t = RichText::new(text).color(if on { c.on_accent } else { c.text });
    let mut b = egui::Button::new(t).corner_radius(15).min_size(vec2(0.0, 30.0));
    b = b.fill(if on { c.accent } else { Color32::TRANSPARENT });
    ui.add(b)
}

/// Button with an indicator lamp, for things that are either on or off.
pub fn switch(ui: &mut Ui, text: &str, on: bool) -> Response {
    let c = pal();
    let size = ui.style().text_styles[&TextStyle::Button].size;
    let galley = ui.painter().layout_no_wrap(text.to_owned(), FontId::proportional(size), if on { c.text } else { c.dim });
    let (rect, resp) = ui.allocate_exact_size(vec2(galley.size().x + 36.0, 30.0), Sense::click());
    let p = ui.painter();
    if resp.hovered() || resp.has_focus() {
        p.rect_filled(rect, 15, ui.visuals().widgets.hovered.bg_fill);
    }
    let dot = rect.left_center() + vec2(14.0, 0.0);
    if on {
        p.circle_filled(dot, 7.0, c.accent.gamma_multiply(0.25));
        p.circle_filled(dot, 4.0, c.accent);
    } else {
        p.circle_stroke(dot, 3.5, Stroke::new(1.2, c.dim));
    }
    p.galley(rect.left_center() + vec2(25.0, -galley.size().y * 0.5), galley, c.text);
    let label = text.to_owned();
    resp.widget_info(|| egui::WidgetInfo::selected(egui::Role::CheckBox, true, on, &label));
    resp
}

pub fn divider(ui: &mut Ui) {
    let (r, _) = ui.allocate_exact_size(vec2(13.0, 22.0), Sense::hover());
    ui.painter().vline(r.center().x, r.y_range(), Stroke::new(1.0, pal().line.gamma_multiply(1.6)));
}

pub fn title(ui: &mut Ui, text: &str) {
    ui.label(RichText::new(text).text_style(TextStyle::Heading));
}

pub fn caption(ui: &mut Ui, text: impl Into<String>) {
    ui.label(RichText::new(text).text_style(TextStyle::Small).color(pal().dim));
}

/// Converts a linear light colour to something readable on dark glass.
pub fn swatch(c: [f32; 3]) -> Color32 {
    let m = c.iter().fold(0.001f32, |a, b| a.max(*b));
    let f = |v: f32| ((v / m).powf(1.0 / 2.2) * 235.0 + 12.0) as u8;
    Color32::from_rgb(f(c[0]), f(c[1]), f(c[2]))
}

/// Same conversion for surface colours, keeping how dark they are.
pub fn surface(c: [f32; 3]) -> Color32 {
    let f = |v: f32| (v.clamp(0.0, 1.0).powf(1.0 / 2.2) * 255.0) as u8;
    Color32::from_rgb(f(c[0]), f(c[1]), f(c[2]))
}

pub fn color_button(ui: &mut Ui, color: Color32, on: bool, name: &str) -> Response {
    let c = pal();
    let (r, resp) = ui.allocate_exact_size(vec2(24.0, 24.0), Sense::click());
    let p = ui.painter();
    if on || resp.hovered() || resp.has_focus() {
        p.circle_stroke(r.center(), 11.0, Stroke::new(1.8, if on { c.accent } else { c.dim }));
    }
    p.circle_filled(r.center(), 8.0, color);
    let label = name.to_owned();
    resp.widget_info(|| egui::WidgetInfo::selected(egui::Role::RadioButton, true, on, &label));
    resp.on_hover_text(name)
}
