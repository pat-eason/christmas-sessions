//! Warm smoked glass: the overlay should feel lit by the same fire.

use egui::{Color32, Context, CornerRadius, FontData, FontDefinitions, FontFamily, FontId, Frame, Margin, Response, RichText, Sense, Shadow, Stroke, TextStyle, Ui, vec2};
use std::sync::Arc;

pub const GLASS: Color32 = Color32::from_rgba_premultiplied(20, 13, 10, 222);
pub const CREAM: Color32 = Color32::from_rgb(242, 230, 212);
pub const DIM: Color32 = Color32::from_rgb(178, 160, 139);
pub const GOLD: Color32 = Color32::from_rgb(235, 181, 99);
pub const LINE: Color32 = Color32::from_rgba_premultiplied(32, 25, 17, 34);

pub fn heading() -> FontFamily {
    FontFamily::Name("heading".into())
}

pub fn install(ctx: &Context) {
    let mut fonts = FontDefinitions::default();
    // Use the system faces when present; egui's own are the fallback.
    let mut add = |name: &str, path: &str, family: FontFamily| {
        if let Ok(bytes) = std::fs::read(path) {
            fonts.font_data.insert(name.into(), Arc::new(FontData::from_owned(bytes)));
            fonts.families.entry(family).or_default().insert(0, name.into());
        }
    };
    add("ui", "/System/Library/Fonts/SFNS.ttf", FontFamily::Proportional);
    add("serif", "/System/Library/Fonts/NewYork.ttf", heading());
    let rest = fonts.families[&FontFamily::Proportional].clone();
    fonts.families.entry(heading()).or_default().extend(rest);
    ctx.set_fonts(fonts);
    ctx.set_theme(egui::Theme::Dark);
    ctx.global_style_mut(|s| {
        s.text_styles = [
            (TextStyle::Heading, FontId::new(21.0, heading())),
            (TextStyle::Body, FontId::proportional(13.5)),
            (TextStyle::Button, FontId::proportional(13.5)),
            (TextStyle::Small, FontId::proportional(11.5)),
            (TextStyle::Monospace, FontId::monospace(12.0)),
        ]
        .into();
        s.spacing.item_spacing = vec2(8.0, 7.0);
        s.spacing.button_padding = vec2(10.0, 5.0);
        s.spacing.slider_width = 190.0;
        s.interaction.selectable_labels = false;
        let v = &mut s.visuals;
        v.override_text_color = Some(CREAM);
        v.panel_fill = Color32::TRANSPARENT;
        v.window_fill = GLASS;
        v.extreme_bg_color = Color32::from_rgba_premultiplied(8, 5, 4, 170);
        v.selection.bg_fill = Color32::from_rgb(150, 96, 40);
        v.selection.stroke = Stroke::new(1.0, CREAM);
        v.slider_trailing_fill = true;
        let r = CornerRadius::same(8);
        for (w, fill) in [
            (&mut v.widgets.inactive, Color32::from_rgba_premultiplied(44, 34, 26, 120)),
            (&mut v.widgets.hovered, Color32::from_rgba_premultiplied(74, 56, 38, 170)),
            (&mut v.widgets.active, Color32::from_rgba_premultiplied(112, 78, 42, 200)),
            (&mut v.widgets.open, Color32::from_rgba_premultiplied(74, 56, 38, 170)),
        ] {
            w.corner_radius = r;
            w.bg_fill = fill;
            w.weak_bg_fill = fill;
            w.bg_stroke = Stroke::NONE;
            w.expansion = 0.0;
            w.fg_stroke = Stroke::new(1.2, CREAM);
        }
        v.widgets.noninteractive.bg_stroke = Stroke::new(1.0, LINE);
    });
}

pub fn glass() -> Frame {
    Frame::new()
        .fill(GLASS)
        .stroke(Stroke::new(1.0, LINE))
        .corner_radius(16)
        .inner_margin(Margin::same(16))
        .shadow(Shadow { offset: [0, 8], blur: 28, spread: 0, color: Color32::from_black_alpha(120) })
}

/// Text button that fills with gold when selected.
pub fn pill(ui: &mut Ui, text: &str, on: bool) -> Response {
    let t = RichText::new(text).color(if on { Color32::from_rgb(34, 20, 10) } else { CREAM });
    let mut b = egui::Button::new(t).corner_radius(15).min_size(vec2(0.0, 30.0));
    b = b.fill(if on { GOLD } else { Color32::TRANSPARENT });
    ui.add(b)
}

/// Button with an indicator lamp, for things that are either on or off.
pub fn switch(ui: &mut Ui, text: &str, on: bool) -> Response {
    let galley = ui.painter().layout_no_wrap(text.to_owned(), FontId::proportional(13.5), if on { CREAM } else { DIM });
    let (rect, resp) = ui.allocate_exact_size(vec2(galley.size().x + 36.0, 30.0), Sense::click());
    let p = ui.painter();
    if resp.hovered() || resp.has_focus() {
        p.rect_filled(rect, 15, ui.visuals().widgets.hovered.bg_fill);
    }
    let c = rect.left_center() + vec2(14.0, 0.0);
    if on {
        p.circle_filled(c, 7.0, GOLD.gamma_multiply(0.25));
        p.circle_filled(c, 4.0, GOLD);
    } else {
        p.circle_stroke(c, 3.5, Stroke::new(1.2, DIM));
    }
    p.galley(rect.left_center() + vec2(25.0, -galley.size().y * 0.5), galley, CREAM);
    let label = text.to_owned();
    resp.widget_info(|| egui::WidgetInfo::selected(egui::Role::CheckBox, true, on, &label));
    resp
}

pub fn divider(ui: &mut Ui) {
    let (r, _) = ui.allocate_exact_size(vec2(13.0, 22.0), Sense::hover());
    ui.painter().vline(r.center().x, r.y_range(), Stroke::new(1.0, LINE.gamma_multiply(1.6)));
}

pub fn title(ui: &mut Ui, text: &str) {
    ui.label(RichText::new(text).font(FontId::new(21.0, heading())));
}

pub fn caption(ui: &mut Ui, text: impl Into<String>) {
    ui.label(RichText::new(text).size(11.5).color(DIM));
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
    let (r, resp) = ui.allocate_exact_size(vec2(24.0, 24.0), Sense::click());
    let p = ui.painter();
    if on || resp.hovered() || resp.has_focus() {
        p.circle_stroke(r.center(), 11.0, Stroke::new(1.8, if on { GOLD } else { DIM }));
    }
    p.circle_filled(r.center(), 8.0, color);
    let label = name.to_owned();
    resp.widget_info(|| egui::WidgetInfo::selected(egui::Role::RadioButton, true, on, &label));
    resp.on_hover_text(name)
}
