//! Panels over the scene, in one of a few looks (typeface, colour and shape).
//!
//! Frosted draws its own chunky, glossy widgets with springy motion; the
//! other looks are smoked glass over stock egui widgets.

use crate::settings::Look;
use egui::{
    Color32, Context, CornerRadius, FontData, FontDefinitions, FontFamily, FontId, Frame, InnerResponse, Margin, Painter, Rect, Response, RichText, Sense, Shadow, Stroke, TextStyle, Ui, Vec2, WidgetText,
    emath::easing, epaint::text::VariationCoords, pos2, vec2,
};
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
    /// Light panels with dark text.
    pub light: bool,
    /// Thick borders, hard drop lips and glossy buttons.
    pub chunky: bool,
    /// Panel edge, and the solid shadow under a panel.
    pub border: Color32,
    pub lip: Color32,
    /// Unselected button face and the lip beneath it.
    pub button: Color32,
    pub button_lip: Color32,
    /// Lip beneath an accent button.
    pub accent_lip: Color32,
    /// Helper tags such as "Hold".
    pub tag: Color32,
    pub on_tag: Color32,
    /// Off toggles and the empty part of a hold ring.
    pub track: Color32,
}

/// A face from a system font file (collections hold several), or one built in.
enum Face {
    System { dir: &'static str, file: &'static str, index: u32 },
    Bundled { bytes: &'static [u8], weight: Option<f32> },
}

struct Type {
    heading: Face,
    body: Face,
    heading_size: f32,
    body_size: f32,
}

const SYS: &str = "/System/Library/Fonts/";
const SUP: &str = "/System/Library/Fonts/Supplemental/";
const MOUNTAINS: &[u8] = include_bytes!("../../assets/fonts/MountainsofChristmas-Bold.ttf");
const FREDOKA: &[u8] = include_bytes!("../../assets/fonts/Fredoka.ttf");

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

/// The smoked-glass looks share everything but their colours.
fn smoked(glass: Color32, text: Color32, dim: Color32, accent: Color32, on_accent: Color32, line: Color32, widgets: [Color32; 3], selection: Color32) -> Palette {
    Palette {
        glass,
        text,
        dim,
        accent,
        on_accent,
        line,
        widgets,
        selection,
        light: false,
        chunky: false,
        border: line,
        lip: Color32::TRANSPARENT,
        button: widgets[0],
        button_lip: Color32::TRANSPARENT,
        accent_lip: Color32::TRANSPARENT,
        tag: accent,
        on_tag: on_accent,
        track: text.gamma_multiply(0.25),
    }
}

pub fn palette(look: Look) -> Palette {
    match look {
        Look::Frosted => Palette {
            glass: rgb(230, 242, 252),
            text: rgb(29, 53, 80),
            dim: rgb(79, 106, 136),
            accent: rgb(214, 69, 107),
            on_accent: Color32::WHITE,
            line: rgba(29, 53, 80, 40),
            widgets: [rgb(211, 230, 246), rgb(194, 220, 242), rgb(240, 183, 199)],
            selection: rgb(214, 69, 107),
            light: true,
            chunky: true,
            border: rgb(143, 195, 234),
            lip: rgb(93, 151, 198),
            button: rgb(220, 235, 248),
            button_lip: rgb(159, 194, 226),
            accent_lip: rgb(161, 44, 77),
            tag: rgb(29, 53, 80),
            on_tag: Color32::WHITE,
            track: rgb(185, 212, 234),
        },
        Look::Evergreen => smoked(
            rgba(14, 27, 21, 228),
            rgb(241, 234, 216),
            rgb(163, 177, 160),
            rgb(215, 176, 104),
            rgb(22, 26, 16),
            rgba(220, 235, 215, 26),
            [rgba(58, 88, 70, 110), rgba(76, 112, 90, 170), rgba(128, 118, 70, 210)],
            rgb(128, 104, 52),
        ),
        Look::Velvet => smoked(
            rgba(38, 10, 18, 228),
            rgb(248, 238, 228),
            rgb(196, 164, 164),
            rgb(230, 201, 146),
            rgb(44, 14, 20),
            rgba(255, 220, 220, 26),
            [rgba(104, 38, 52, 110), rgba(132, 52, 68, 170), rgba(160, 104, 86, 210)],
            rgb(150, 96, 70),
        ),
        Look::Frost => smoked(
            rgba(13, 19, 30, 230),
            rgb(236, 242, 248),
            rgb(146, 162, 182),
            rgb(236, 94, 90),
            rgb(255, 248, 246),
            rgba(200, 220, 255, 28),
            [rgba(52, 70, 96, 110), rgba(68, 90, 122, 170), rgba(148, 74, 86, 210)],
            rgb(150, 64, 70),
        ),
        Look::Hearth => smoked(
            rgba(28, 19, 14, 230),
            rgb(245, 228, 200),
            rgb(184, 160, 130),
            rgb(242, 146, 64),
            rgb(34, 16, 6),
            rgba(255, 220, 180, 28),
            [rgba(96, 62, 38, 110), rgba(120, 80, 50, 170), rgba(168, 98, 46, 210)],
            rgb(160, 90, 36),
        ),
        Look::Original => smoked(
            Color32::from_rgba_premultiplied(20, 13, 10, 222),
            rgb(242, 230, 212),
            rgb(178, 160, 139),
            rgb(235, 181, 99),
            rgb(34, 20, 10),
            Color32::from_rgba_premultiplied(32, 25, 17, 34),
            [
                Color32::from_rgba_premultiplied(44, 34, 26, 120),
                Color32::from_rgba_premultiplied(74, 56, 38, 170),
                Color32::from_rgba_premultiplied(112, 78, 42, 200),
            ],
            rgb(150, 96, 40),
        ),
    }
}

fn typeface(look: Look) -> Type {
    let sys = |dir, file, index| Face::System { dir, file, index };
    match look {
        Look::Frosted => Type {
            heading: Face::Bundled { bytes: MOUNTAINS, weight: None },
            body: Face::Bundled { bytes: FREDOKA, weight: Some(500.0) },
            heading_size: 30.0,
            body_size: 14.5,
        },
        Look::Evergreen => Type { heading: sys(SUP, "Iowan Old Style.ttc", 1), body: sys(SUP, "Seravek.ttc", 0), heading_size: 22.0, body_size: 14.0 },
        Look::Velvet => Type { heading: sys(SUP, "Didot.ttc", 2), body: sys(SYS, "Palatino.ttc", 0), heading_size: 24.0, body_size: 14.0 },
        Look::Frost => Type { heading: sys(SYS, "Avenir Next.ttc", 2), body: sys(SYS, "Avenir Next.ttc", 5), heading_size: 21.0, body_size: 13.5 },
        Look::Hearth => Type { heading: sys(SUP, "Charter.ttc", 5), body: sys(SUP, "Charter.ttc", 0), heading_size: 22.0, body_size: 13.5 },
        Look::Original => Type { heading: sys(SYS, "NewYork.ttf", 0), body: sys(SYS, "SFNS.ttf", 0), heading_size: 21.0, body_size: 13.5 },
    }
}

fn load(face: &Face) -> Option<FontData> {
    match face {
        Face::System { dir, file, index } => {
            let mut data = FontData::from_owned(std::fs::read(format!("{dir}{file}")).ok()?);
            data.index = *index;
            Some(data)
        }
        Face::Bundled { bytes, weight } => {
            let mut data = FontData::from_static(bytes);
            if let Some(w) = weight {
                data.tweak.coords = VariationCoords::new([(b"wght", *w)]);
            }
            Some(data)
        }
    }
}

pub fn heading() -> FontFamily {
    FontFamily::Name("heading".into())
}

/// Bold body text, for buttons and keys in looks that have it.
pub fn strong() -> FontFamily {
    FontFamily::Name("strong".into())
}

/// Sets fonts and widget colours for `look`; safe to call again to switch.
pub fn install(ctx: &Context, look: Look) {
    LOOK.store(Look::ALL.iter().position(|l| *l == look).unwrap_or(0) as u8, Ordering::Relaxed);
    let t = typeface(look);
    let c = palette(look);
    let mut fonts = FontDefinitions::default();
    // egui's own faces stay as the fallback for anything these lack.
    let mut add = |name: &str, data: Option<FontData>, family: FontFamily| {
        if let Some(data) = data {
            fonts.font_data.insert(name.into(), Arc::new(data));
            fonts.families.entry(family).or_default().insert(0, name.into());
        }
    };
    add("body", load(&t.body), FontFamily::Proportional);
    add("heading", load(&t.heading), heading());
    let bold = match t.body {
        Face::Bundled { bytes, weight: Some(_) } => Some(Face::Bundled { bytes, weight: Some(640.0) }),
        _ => None,
    };
    add("strong", bold.as_ref().and_then(load).or_else(|| load(&t.body)), strong());
    let rest = fonts.families[&FontFamily::Proportional].clone();
    fonts.families.entry(heading()).or_default().extend(rest.clone());
    fonts.families.entry(strong()).or_default().extend(rest);
    ctx.set_fonts(fonts);
    ctx.set_theme(egui::Theme::Dark);
    ctx.global_style_mut(|s| {
        s.text_styles = [
            (TextStyle::Heading, FontId::new(t.heading_size, heading())),
            (TextStyle::Body, FontId::proportional(t.body_size)),
            (TextStyle::Button, FontId::new(t.body_size, if c.chunky { strong() } else { FontFamily::Proportional })),
            (TextStyle::Small, FontId::proportional(t.body_size - 2.0)),
            (TextStyle::Monospace, FontId::monospace(12.0)),
        ]
        .into();
        s.spacing.item_spacing = vec2(8.0, if c.chunky { 9.0 } else { 7.0 });
        s.spacing.button_padding = vec2(10.0, 5.0);
        s.spacing.slider_width = 190.0;
        s.interaction.selectable_labels = false;
        let v = &mut s.visuals;
        v.dark_mode = !c.light;
        v.override_text_color = Some(c.text);
        v.hyperlink_color = c.accent;
        v.panel_fill = Color32::TRANSPARENT;
        v.window_fill = c.glass;
        v.extreme_bg_color = if c.light { c.track } else { Color32::from_black_alpha(150) };
        v.selection.bg_fill = c.selection;
        v.selection.stroke = Stroke::new(1.0, if c.light { c.on_accent } else { c.text });
        v.slider_trailing_fill = true;
        if c.chunky {
            v.window_stroke = Stroke::new(3.0, c.border);
            v.window_corner_radius = CornerRadius::same(18);
            v.menu_corner_radius = CornerRadius::same(18);
            v.window_shadow = Shadow { offset: [0, 5], blur: 0, spread: 0, color: c.lip };
            v.popup_shadow = v.window_shadow;
        }
        let r = CornerRadius::same(if c.chunky { 12 } else { 8 });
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
    if c.chunky {
        return Frame::new()
            .fill(c.glass)
            .stroke(Stroke::new(4.0, c.border))
            .corner_radius(26)
            .inner_margin(Margin::symmetric(20, 18))
            .shadow(Shadow { offset: [0, 7], blur: 0, spread: 0, color: c.lip });
    }
    Frame::new()
        .fill(c.glass)
        .stroke(Stroke::new(1.0, c.line))
        .corner_radius(16)
        .inner_margin(Margin::same(16))
        .shadow(Shadow { offset: [0, 8], blur: 28, spread: 0, color: Color32::from_black_alpha(120) })
}

/// A side panel: glass, plus a striped candy trim along the top in looks that have one.
pub fn panel<R>(ui: &mut Ui, add: impl FnOnce(&mut Ui) -> R) -> InnerResponse<R> {
    let r = glass().show(ui, add);
    if pal().chunky {
        trim(ui.painter(), r.response.rect);
    }
    r
}

/// Diagonal berry and white stripes hanging from the top edge of `rect`.
pub fn trim(p: &Painter, rect: Rect) {
    let c = pal();
    let band = Rect::from_min_max(pos2(rect.left() + 28.0, rect.top() - 3.0), pos2(rect.right() - 28.0, rect.top() + 9.0));
    p.rect_filled(band, CornerRadius { nw: 0, ne: 0, sw: 6, se: 6 }, Color32::WHITE);
    let clip = p.with_clip_rect(band.shrink2(vec2(5.0, 0.0)));
    let mut x = band.left() - band.height();
    while x < band.right() {
        let quad = vec![pos2(x, band.bottom()), pos2(x + 9.0, band.bottom()), pos2(x + 9.0 + band.height(), band.top()), pos2(x + band.height(), band.top())];
        clip.add(egui::Shape::convex_polygon(quad, c.accent, Stroke::NONE));
        x += 18.0;
    }
}

/// A rounded bubble for HUD text: glass with an edge and a lip in chunky looks.
pub fn bubble(p: &Painter, r: Rect) {
    let c = pal();
    let radius = r.height() * 0.5;
    if c.chunky {
        p.rect_filled(r.translate(vec2(0.0, 4.0)), radius, c.lip);
        p.rect_filled(r, radius, c.glass);
        p.rect_stroke(r, radius, Stroke::new(3.0, c.border), egui::StrokeKind::Inside);
    } else {
        p.rect_filled(r, radius, c.glass);
    }
}

/// How lifted (hovered, springing past 1) and pressed (0 to 1) a widget is.
fn spring(ui: &Ui, resp: &Response) -> (f32, f32) {
    let ctx = ui.ctx();
    let hover = ctx.animate_bool_with_time_and_easing(resp.id.with("lift"), resp.hovered() || resp.has_focus(), 0.32, easing::back_out);
    let press = ctx.animate_bool_with_time(resp.id.with("press"), resp.is_pointer_button_down_on(), 0.06);
    (hover, press)
}

/// A glossy candy button face: lip, body, and a shine across the top.
fn jelly(p: &Painter, r: Rect, face: Color32, lip: Color32, shine: f32) {
    let radius = r.height() * 0.5;
    p.rect_filled(r.translate(vec2(0.0, 3.0)), radius, lip);
    p.rect_filled(r, radius, face);
    let gloss = Rect::from_min_max(pos2(r.left() + radius * 0.55, r.top() + 2.5), pos2(r.right() - radius * 0.55, r.top() + r.height() * 0.42));
    p.rect_filled(gloss, gloss.height() * 0.5, Color32::from_white_alpha((255.0 * shine) as u8));
}

/// A chunky button that hops on hover and squashes when pressed.
fn candy(ui: &mut Ui, text: WidgetText, on: bool, min_h: f32) -> Response {
    let c = pal();
    let color = if on { c.on_accent } else { c.text };
    let galley = text.into_galley(ui, Some(egui::TextWrapMode::Extend), f32::INFINITY, TextStyle::Button);
    let size = vec2(galley.size().x + 28.0, min_h.max(galley.size().y + 12.0));
    let (rect, resp) = ui.allocate_exact_size(size + vec2(0.0, 3.0), Sense::click());
    let rect = Rect::from_min_size(rect.min, size);
    if ui.is_rect_visible(rect) {
        let (lift, press) = spring(ui, &resp);
        let scale = 1.0 + 0.05 * lift - 0.08 * press;
        let center = rect.center() + vec2(0.0, -3.0 * lift + 2.0 * press);
        let r = Rect::from_center_size(center, rect.size() * scale);
        let enabled = ui.is_enabled();
        let (face, lip) = if on { (c.accent, c.accent_lip) } else { (c.button, c.button_lip) };
        let fade = |k: Color32| if enabled { k } else { k.gamma_multiply(0.55) };
        jelly(ui.painter(), r, fade(face), fade(lip), if on { 0.28 } else { 0.75 });
        ui.painter().galley_with_override_text_color(center - galley.size() * 0.5, galley, fade(color));
    }
    resp
}

/// Text button that fills with the accent when selected.
pub fn pill(ui: &mut Ui, text: &str, on: bool) -> Response {
    let c = pal();
    if c.chunky {
        let resp = candy(ui, text.into(), on, 30.0);
        let label = text.to_owned();
        resp.widget_info(|| egui::WidgetInfo::selected(egui::Role::Button, true, on, &label));
        return resp;
    }
    let t = RichText::new(text).color(if on { c.on_accent } else { c.text });
    let mut b = egui::Button::new(t).corner_radius(15).min_size(vec2(0.0, 30.0));
    b = b.fill(if on { c.accent } else { Color32::TRANSPARENT });
    ui.add(b)
}

/// A plain button.
pub fn button(ui: &mut Ui, text: impl Into<WidgetText>) -> Response {
    if !pal().chunky {
        return ui.button(text);
    }
    let text = text.into();
    let label = text.text().to_owned();
    let resp = candy(ui, text, false, 28.0);
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, ui.is_enabled(), &label));
    resp
}

/// One of several options; `on` when it is the chosen one.
pub fn choice(ui: &mut Ui, on: bool, text: impl Into<WidgetText>) -> Response {
    if !pal().chunky {
        return ui.selectable_label(on, text);
    }
    let text = text.into();
    let label = text.text().to_owned();
    let resp = candy(ui, text, on, 28.0);
    resp.widget_info(|| egui::WidgetInfo::selected(egui::Role::Button, ui.is_enabled(), on, &label));
    resp
}

/// A yes or no setting. Chunky looks draw a switch whose knob springs across.
pub fn toggle(ui: &mut Ui, value: &mut bool, text: impl Into<WidgetText>) -> Response {
    let c = pal();
    if !c.chunky {
        return ui.checkbox(value, text);
    }
    let galley = text.into().into_galley(ui, Some(egui::TextWrapMode::Extend), f32::INFINITY, TextStyle::Body);
    let track = vec2(40.0, 24.0);
    let size = vec2(track.x + 10.0 + galley.size().x, track.y.max(galley.size().y));
    let (rect, mut resp) = ui.allocate_exact_size(size, Sense::click());
    if resp.clicked() {
        *value = !*value;
        resp.mark_changed();
    }
    let on = *value;
    let label = galley.text().to_owned();
    resp.widget_info(|| egui::WidgetInfo::selected(egui::Role::CheckBox, ui.is_enabled(), on, &label));
    if ui.is_rect_visible(rect) {
        let ctx = ui.ctx();
        let knob_t = ctx.animate_bool_with_time_and_easing(resp.id.with("knob"), on, 0.42, easing::back_out);
        let fill_t = ctx.animate_bool_with_time(resp.id.with("fill"), on, 0.2);
        let (lift, press) = spring(ui, &resp);
        let t = Rect::from_min_size(pos2(rect.left(), rect.center().y - track.y * 0.5), track);
        let p = ui.painter();
        p.rect_filled(t.translate(vec2(0.0, 2.0)), 12, c.track.lerp_to_gamma(c.accent_lip, fill_t));
        p.rect_filled(t, 12, c.track.lerp_to_gamma(c.accent, fill_t));
        let x = egui::lerp(t.left() + 12.0..=t.right() - 12.0, knob_t);
        let k = pos2(x, t.center().y - lift * 1.0);
        let radius = 9.0 * (1.0 + 0.08 * lift - 0.12 * press);
        p.circle_filled(k + vec2(0.0, 1.5), radius, Color32::from_black_alpha(40));
        p.circle_filled(k, radius, Color32::WHITE);
        p.galley(pos2(t.right() + 10.0, rect.center().y - galley.size().y * 0.5), galley, c.text);
    }
    resp
}

/// Button with an indicator lamp, for things that are either on or off.
pub fn switch(ui: &mut Ui, text: &str, on: bool) -> Response {
    let c = pal();
    let font = ui.style().text_styles[&TextStyle::Button].clone();
    let galley = ui.painter().layout_no_wrap(text.to_owned(), font, if on || c.light { c.text } else { c.dim });
    let (rect, resp) = ui.allocate_exact_size(vec2(galley.size().x + 36.0, 30.0), Sense::click());
    let (lift, press) = if c.chunky { spring(ui, &resp) } else { (0.0, 0.0) };
    let rect = rect.translate(vec2(0.0, -3.0 * lift + 2.0 * press));
    let p = ui.painter();
    if c.chunky {
        jelly(p, rect, c.button, c.button_lip, 0.75);
    } else if resp.hovered() || resp.has_focus() {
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
    let c = pal();
    let stroke = if c.chunky { Stroke::new(2.0, c.border) } else { Stroke::new(1.0, c.line.gamma_multiply(1.6)) };
    ui.painter().vline(r.center().x, r.y_range(), stroke);
}

pub fn title(ui: &mut Ui, text: &str) {
    ui.label(RichText::new(text).text_style(TextStyle::Heading));
}

pub fn caption(ui: &mut Ui, text: impl Into<String>) {
    ui.label(RichText::new(text).text_style(TextStyle::Small).color(pal().dim));
}

/// A status colour dark enough to read on the panels in use.
pub fn readable(c: Color32) -> Color32 {
    if pal().light { c.lerp_to_gamma(Color32::BLACK, 0.42) } else { c }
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
    let (lift, press) = if c.chunky { spring(ui, &resp) } else { (0.0, 0.0) };
    let center = r.center() + vec2(0.0, -2.0 * lift + press);
    let p = ui.painter();
    if on || resp.hovered() || resp.has_focus() {
        p.circle_stroke(center, 11.0, Stroke::new(if c.chunky { 2.5 } else { 1.8 }, if on { c.accent } else { c.dim }));
    }
    let radius = 8.0 * (1.0 + 0.1 * lift - 0.1 * press);
    if c.chunky {
        p.circle_filled(center + vec2(0.0, 1.5), radius, Color32::from_black_alpha(45));
    }
    p.circle_filled(center, radius, color);
    let label = name.to_owned();
    resp.widget_info(|| egui::WidgetInfo::selected(egui::Role::RadioButton, true, on, &label));
    resp.on_hover_text(name)
}

/// Size of a key cap and its label.
pub fn key_font() -> FontId {
    FontId::new(if pal().chunky { 22.0 } else { 12.5 }, if pal().chunky { heading() } else { FontFamily::Proportional })
}

pub fn keycap_size(label_w: f32) -> Vec2 {
    let h = if pal().chunky { 36.0 } else { 26.0 };
    vec2((label_w + 16.0).max(h), h)
}
