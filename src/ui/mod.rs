//! Everything drawn over the scene.

mod panels;
mod popup;
mod theme;

pub use theme::install;

use crate::{core::Core, scene::{catalog::Category, tree::Ornament}};
use egui::{Align2, Color32, Context, Id, Order, Rect, Sense, Stroke, Ui, pos2, vec2};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Panel {
    Sessions,
    Decorate,
    Sky,
    Lights,
    Settings,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DecorTab {
    Room,
    Tree,
}

pub struct UiState {
    pub panel: Option<Panel>,
    pub tab: DecorTab,
    pub category: Category,
    pub ornament: Ornament,
    pub ornament_color: [f32; 3],
    /// H hides all chrome.
    pub hidden: bool,
}

impl Default for UiState {
    fn default() -> Self {
        Self { panel: None, tab: DecorTab::Room, category: Category::Furniture, ornament: Ornament::Ball, ornament_color: [0.75, 0.015, 0.02], hidden: false }
    }
}

pub fn draw(ctx: &Context, core: &mut Core) {
    if core.in_cinema() {
        cinema_overlay(ctx, core);
        return;
    }
    if core.ui.hidden {
        return;
    }
    selection_box(ctx, core);
    if core.first_person() {
        hud(ctx, core);
        panels::station_menu(ctx, core);
    }
    panels::show(ctx, core);
    if let Some(((), open)) = fading(ctx, "dock", core.dock.then_some(())) {
        dock(ctx, core, open);
    }
    hint(ctx, core);
    popup::show(ctx, core);
}

/// Keeps something on screen while it animates out: the value to draw (the
/// last one shown, once it has gone) and how far open it is, eased, 0 to 1.
pub(crate) fn fading<T: Clone + Send + Sync + 'static>(ctx: &Context, name: &str, current: Option<T>) -> Option<(T, f32)> {
    let id = Id::unique(name).with("fading");
    let t = ctx.animate_bool_with_time(id, current.is_some(), 0.24);
    if let Some(v) = &current {
        ctx.data_mut(|d| d.insert_temp(id.with("last"), v.clone()));
    }
    if t <= 0.0 {
        return None;
    }
    let v = current.or_else(|| ctx.data(|d| d.get_temp::<T>(id.with("last"))))?;
    Some((v, egui::emath::easing::cubic_out(t)))
}

/// Crosshair and what holding E would do.
fn hud(ctx: &Context, core: &Core) {
    let s = ctx.content_rect();
    let p = ctx.layer_painter(egui::LayerId::new(Order::Background, Id::unique("hud")));
    let c = s.center();
    if !core.wants_capture() {
        if core.menu().is_none() && core.pinned.is_none() && !core.dock {
            let text = "Click to look around";
            let g = p.layout_no_wrap(text.into(), egui::FontId::proportional(15.0), theme::pal().text);
            let r = Rect::from_center_size(c, g.size() + vec2(32.0, 18.0));
            theme::bubble(&p, r);
            p.galley(r.center() - g.size() * 0.5, g, theme::pal().text);
        }
        return;
    }
    p.circle_filled(c, 3.2, Color32::from_black_alpha(90));
    p.circle_filled(c, 2.0, theme::pal().text.gamma_multiply(0.9));
    let Some((station, progress, dwell)) = core.prompt() else { return };
    let decor = &core.settings.decor;
    let mut lines: Vec<(Key, String)> = vec![(Key::Hold(progress), station.menu_label(decor))];
    if let Some(tap) = station.tap_label(decor, core.settings.env.fire) {
        lines.push((Key::Tap, tap.into()));
    }
    if core.hovered_session().is_some() {
        lines.push((Key::Click, "Open this session".into()));
    }
    // The words on how spring in as soon as something can be used.
    let t = (dwell / 0.35).clamp(0.0, 1.0);
    let help = if t > 0.0 { egui::emath::easing::back_out(t) } else { 0.0 };
    let pal = theme::pal();
    let body = ctx.global_style().text_styles[&egui::TextStyle::Body].size;
    let row_h = theme::keycap_size(0.0).y + 12.0;
    let mut y = c.y + 34.0;
    for (key, what) in lines {
        let wg = p.layout_no_wrap(what, egui::FontId::proportional(body + if pal.chunky { 2.0 } else { 0.0 }), pal.text);
        let lg = p.layout_no_wrap(key.label().into(), theme::key_font(), pal.text);
        let cap = theme::keycap_size(lg.size().x);
        let word = key.helper().map(|w| p.layout_no_wrap(w.into(), egui::FontId::new(body - 1.0, theme::strong()), if pal.chunky { pal.on_tag } else { pal.accent }));
        let word_w = word.as_ref().map_or(0.0, |g| (g.size().x + if pal.chunky { 24.0 } else { 8.0 }) * help.min(1.0));
        let w = 6.0 + cap.x + 12.0 + word_w + wg.size().x + 18.0;
        let r = Rect::from_min_size(pos2(c.x - w * 0.5, y), vec2(w, row_h));
        theme::bubble(&p, r);
        let cap_rect = Rect::from_min_size(pos2(r.left() + 6.0, r.center().y - cap.y * 0.5), cap);
        keycap(ctx, &p, cap_rect, key, lg);
        let mut x = cap_rect.right() + 12.0;
        if let Some(g) = word {
            if help > 0.0 {
                tag(&p, pos2(x, r.center().y), g, help);
            }
            x += word_w;
        }
        p.galley(pos2(x, r.center().y - wg.size().y * 0.5), wg, pal.text);
        y += r.height() + if pal.chunky { 10.0 } else { 6.0 };
    }
}

/// A helper word such as "Hold", scaled by `s` from its left edge (springing past 1).
fn tag(p: &egui::Painter, left_mid: egui::Pos2, g: std::sync::Arc<egui::Galley>, s: f32) {
    let pal = theme::pal();
    if !pal.chunky {
        p.galley_with_override_text_color(pos2(left_mid.x, left_mid.y - g.size().y * 0.5), g, pal.accent.gamma_multiply(s.min(1.0)));
        return;
    }
    let size = (g.size() + vec2(18.0, 8.0)) * s;
    let r = Rect::from_min_size(pos2(left_mid.x, left_mid.y - size.y * 0.5), size);
    p.rect_filled(r.translate(vec2(0.0, 2.0 * s)), size.y * 0.5, pal.tag.gamma_multiply(0.6));
    p.rect_filled(r, size.y * 0.5, pal.tag);
    if s > 0.6 {
        p.galley(r.center() - g.size() * 0.5, g, pal.on_tag);
    }
}

/// A key in the crosshair prompt.
#[derive(Clone, Copy)]
enum Key {
    /// E, with how far along the hold is.
    Hold(f32),
    Tap,
    Click,
}

impl Key {
    fn label(self) -> &'static str {
        match self {
            Key::Hold(_) | Key::Tap => "E",
            Key::Click => "Click",
        }
    }

    fn helper(self) -> Option<&'static str> {
        match self {
            Key::Hold(_) => Some("Hold"),
            Key::Tap => Some("Tap"),
            Key::Click => None,
        }
    }
}

/// A keyboard key whose border fills clockwise from the top as it is held.
fn keycap(ctx: &Context, p: &egui::Painter, r: Rect, key: Key, label: std::sync::Arc<egui::Galley>) {
    let pal = theme::pal();
    let progress = if let Key::Hold(t) = key { t } else { 0.0 };
    let done = progress >= 1.0;
    if pal.chunky {
        // The cap sinks a little while held and springs back up on release.
        let id = Id::unique(if matches!(key, Key::Hold(_)) { "keycap hold" } else { "keycap" });
        let down = ctx.animate_bool_with_time_and_easing(id, progress > 0.0, 0.25, egui::emath::easing::back_out);
        let radius = 11.0;
        p.rect_filled(r.expand(3.0), radius + 3.0, pal.track);
        if progress > 0.0 {
            let edge = border(r.expand(1.5), radius + 1.5);
            p.add(egui::Shape::line(along(&edge, progress), Stroke::new(3.5, pal.accent)));
        }
        let cap = r.shrink(1.0).translate(vec2(0.0, 2.0 * down));
        p.rect_filled(cap.translate(vec2(0.0, 3.0 - 2.0 * down)), radius, pal.button_lip);
        p.rect_filled(cap, radius, if done { pal.accent } else { Color32::WHITE });
        let gloss = Rect::from_min_max(cap.min + vec2(5.0, 3.0), pos2(cap.right() - 5.0, cap.top() + cap.height() * 0.38));
        p.rect_filled(gloss, 6, Color32::from_white_alpha(if done { 60 } else { 0 }));
        let color = if done { pal.on_accent } else { pal.accent };
        p.galley_with_override_text_color(cap.center() - label.size() * 0.5 + vec2(0.0, 1.0), label, color);
        return;
    }
    let radius = 6.0;
    // A darker lip under the cap gives it some depth.
    p.rect_filled(r.translate(vec2(0.0, 2.0)), radius, Color32::from_black_alpha(110));
    p.rect_filled(r, radius, if done { pal.accent } else { Color32::from_black_alpha(70) });
    p.rect_stroke(r, radius, Stroke::new(1.2, pal.dim.gamma_multiply(0.55)), egui::StrokeKind::Inside);
    if progress > 0.0 && !done {
        let edge = border(r.shrink(0.75), radius - 0.75);
        p.add(egui::Shape::line(along(&edge, progress), Stroke::new(2.2, pal.accent)));
    }
    let color = if done { pal.on_accent } else { pal.text };
    p.galley_with_override_text_color(r.center() - label.size() * 0.5, label, color);
}

/// The outline of a rounded rectangle, clockwise from the middle of its top edge.
fn border(r: Rect, radius: f32) -> Vec<egui::Pos2> {
    let mut pts = vec![pos2(r.center().x, r.top())];
    let corners = [
        (pos2(r.right() - radius, r.top() + radius), -90.0f32),
        (pos2(r.right() - radius, r.bottom() - radius), 0.0),
        (pos2(r.left() + radius, r.bottom() - radius), 90.0),
        (pos2(r.left() + radius, r.top() + radius), 180.0),
    ];
    for (c, start) in corners {
        for i in 0..=8 {
            let a = (start + 90.0 * i as f32 / 8.0).to_radians();
            pts.push(c + radius * vec2(a.cos(), a.sin()));
        }
    }
    pts.push(pos2(r.center().x, r.top()));
    pts
}

/// The first `t` (0 to 1) of a path, by length.
fn along(pts: &[egui::Pos2], t: f32) -> Vec<egui::Pos2> {
    let total: f32 = pts.windows(2).map(|w| w[0].distance(w[1])).sum();
    let mut left = total * t;
    let mut out = vec![pts[0]];
    for w in pts.windows(2) {
        let d = w[0].distance(w[1]);
        if d >= left {
            out.push(w[0] + (w[1] - w[0]) * (left / d.max(1e-6)));
            break;
        }
        left -= d;
        out.push(w[1]);
    }
    out
}

fn dock(ctx: &Context, core: &mut Core, open: f32) {
    let area = egui::Area::new(Id::unique("dock")).anchor(Align2::CENTER_BOTTOM, vec2(0.0, -18.0 + 40.0 * (1.0 - open)));
    area.order(Order::Middle).fade_in(false).interactable(core.dock).show(ctx, |ui| {
        ui.set_opacity(open);
        theme::glass().inner_margin(egui::Margin::symmetric(8, 7)).corner_radius(if theme::pal().chunky { 30 } else { 22 }).show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 2.0;
                let first = core.first_person();
                if theme::pill(ui, "First person", first).on_hover_text("Walk the cabin (V)").clicked() {
                    core.set_mode(crate::core::Mode::First);
                }
                if theme::pill(ui, "Free camera", !first).on_hover_text("Fly anywhere (V)").clicked() {
                    core.set_mode(crate::core::Mode::Free);
                }
                if theme::pill(ui, "Cinematic", false).on_hover_text("Play the camera reel (C)").clicked() {
                    core.start_cinema();
                }
                theme::divider(ui);
                // Walking, you use things where they are; flying, from here.
                let panels: &[(Panel, &str)] = if first {
                    &[(Panel::Sessions, "Sessions")]
                } else {
                    &[(Panel::Sessions, "Sessions"), (Panel::Decorate, "Decorate"), (Panel::Sky, "Time & weather"), (Panel::Lights, "Lights")]
                };
                for (p, label) in panels {
                    if theme::pill(ui, label, core.ui.panel == Some(*p)).clicked() {
                        core.toggle_panel(*p);
                    }
                }
                theme::divider(ui);
                if !first {
                    let fire = core.settings.env.fire;
                    if theme::switch(ui, "Fire", fire).on_hover_text(if fire { "Put the fire out (F)" } else { "Light the fire (F)" }).clicked() {
                        core.settings.env.fire = !fire;
                        core.touch();
                    }
                }
                let sound = core.settings.sound;
                if theme::switch(ui, "Sound", sound).on_hover_text(if sound { "Mute (M)" } else { "Unmute (M)" }).clicked() {
                    core.settings.sound = !sound;
                    core.touch();
                }
                if theme::pill(ui, "Settings", core.ui.panel == Some(Panel::Settings)).clicked() {
                    core.toggle_panel(Panel::Settings);
                }
                theme::divider(ui);
                if theme::pill(ui, "Quit", false).on_hover_text("Close Christmas Sessions (Cmd+Q)").clicked() {
                    core.quit = true;
                }
            });
        });
    });
}

/// One line of help for whatever the pointer is currently doing.
fn hint(ctx: &Context, core: &Core) {
    let Some(text) = core.hint() else { return };
    let screen = ctx.content_rect();
    let p = ctx.layer_painter(egui::LayerId::new(Order::Middle, Id::unique("hint")));
    let galley = p.layout_no_wrap(text, egui::FontId::proportional(14.0), theme::pal().text);
    let r = Rect::from_center_size(pos2(screen.center().x, screen.bottom() - 92.0), galley.size() + vec2(28.0, 14.0));
    theme::bubble(&p, r);
    p.galley(r.center() - galley.size() * 0.5, galley, theme::pal().text);
}

fn selection_box(ctx: &Context, core: &Core) {
    let Some(corners) = core.selection_corners() else { return };
    let p = ctx.layer_painter(egui::LayerId::background());
    let stroke = Stroke::new(1.5, theme::pal().accent.gamma_multiply(0.85));
    // Corner index bits are x, y, z.
    for a in 0..8usize {
        for bit in [1, 2, 4] {
            let b = a | bit;
            if b != a
                && let (Some(p0), Some(p1)) = (corners[a], corners[b])
            {
                p.line_segment([p0, p1], stroke);
            }
        }
    }
}

fn cinema_overlay(ctx: &Context, core: &Core) {
    let s = ctx.content_rect();
    let p = ctx.layer_painter(egui::LayerId::new(Order::Foreground, Id::unique("cinema")));
    let fade = core.cinema_fade();
    if fade < 1.0 {
        p.rect_filled(s, 0, Color32::from_black_alpha(((1.0 - fade) * 255.0) as u8));
    }
    let bar = ((s.height() - s.width() / 2.2) * 0.5).max(0.0);
    for r in [Rect::from_min_max(s.min, pos2(s.right(), s.top() + bar)), Rect::from_min_max(pos2(s.left(), s.bottom() - bar), s.max)] {
        p.rect_filled(r, 0, Color32::BLACK);
    }
    let a = core.cinema_hint_alpha();
    if a > 0.0 {
        p.text(pos2(s.center().x, s.bottom() - bar.max(44.0) * 0.5), Align2::CENTER_CENTER, "Esc to leave    → next shot", egui::FontId::proportional(13.0), theme::pal().text.gamma_multiply(a * 0.8));
    }
}

/// A filled circle the size of a line of text.
fn dot(ui: &mut Ui, color: Color32, radius: f32) {
    let (r, _) = ui.allocate_exact_size(vec2(radius * 2.0 + 2.0, ui.spacing().interact_size.y.min(18.0)), Sense::hover());
    ui.painter().circle_filled(r.center(), radius, color);
}
