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
    if core.dock {
        dock(ctx, core);
    }
    hint(ctx, core);
    popup::show(ctx, core);
}

/// Crosshair and what holding E would do.
fn hud(ctx: &Context, core: &Core) {
    let s = ctx.content_rect();
    let p = ctx.layer_painter(egui::LayerId::new(Order::Background, Id::unique("hud")));
    let c = s.center();
    if !core.wants_capture() {
        if core.menu().is_none() && core.pinned.is_none() && !core.dock {
            let text = "Click to look around";
            let g = p.layout_no_wrap(text.into(), egui::FontId::proportional(14.0), theme::CREAM);
            let r = Rect::from_center_size(c, g.size() + vec2(28.0, 16.0));
            p.rect_filled(r, 16, theme::GLASS);
            p.galley(r.center() - g.size() * 0.5, g, theme::CREAM);
        }
        return;
    }
    p.circle_filled(c, 3.2, Color32::from_black_alpha(90));
    p.circle_filled(c, 2.0, theme::CREAM.gamma_multiply(0.9));
    let Some((station, progress)) = core.prompt() else { return };
    let decor = &core.settings.decor;
    let mut lines: Vec<(&str, String)> = vec![("Hold E", station.menu_label(decor))];
    if let Some(tap) = station.tap_label(decor, core.settings.env.fire) {
        lines.push(("Tap E", tap.into()));
    }
    if core.hovered_session().is_some() {
        lines.push(("Click", "Open this session".into()));
    }
    let mut y = c.y + 34.0;
    for (k, (key, what)) in lines.iter().enumerate() {
        let kg = p.layout_no_wrap((*key).into(), egui::FontId::proportional(11.5), Color32::from_rgb(34, 20, 10));
        let wg = p.layout_no_wrap(what.clone(), egui::FontId::proportional(13.5), theme::CREAM);
        let w = kg.size().x + wg.size().x + 34.0;
        let r = Rect::from_min_size(pos2(c.x - w * 0.5, y), vec2(w, 26.0));
        p.rect_filled(r, 13, theme::GLASS);
        let key_rect = Rect::from_min_size(r.min + vec2(5.0, 4.0), vec2(kg.size().x + 12.0, 18.0));
        p.rect_filled(key_rect, 9, theme::GOLD);
        // The first line fills its key as E is held.
        if k == 0 && progress > 0.0 {
            let mut done = key_rect;
            done.set_width(key_rect.width() * progress);
            p.rect_filled(done, 9, theme::CREAM);
        }
        p.galley(key_rect.center() - kg.size() * 0.5, kg, Color32::from_rgb(34, 20, 10));
        p.galley(pos2(key_rect.right() + 9.0, r.center().y - wg.size().y * 0.5), wg, theme::CREAM);
        y += 31.0;
    }
}

fn dock(ctx: &Context, core: &mut Core) {
    egui::Area::new(Id::unique("dock")).anchor(Align2::CENTER_BOTTOM, vec2(0.0, -18.0)).order(Order::Middle).show(ctx, |ui| {
        theme::glass().inner_margin(egui::Margin::symmetric(8, 7)).corner_radius(22).show(ui, |ui| {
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
    let galley = p.layout_no_wrap(text, egui::FontId::proportional(13.0), theme::CREAM);
    let r = Rect::from_center_size(pos2(screen.center().x, screen.bottom() - 84.0), galley.size() + vec2(24.0, 12.0));
    p.rect_filled(r, 14, theme::GLASS);
    p.galley(r.center() - galley.size() * 0.5, galley, theme::CREAM);
}

fn selection_box(ctx: &Context, core: &Core) {
    let Some(corners) = core.selection_corners() else { return };
    let p = ctx.layer_painter(egui::LayerId::background());
    let stroke = Stroke::new(1.5, theme::GOLD.gamma_multiply(0.85));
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
        p.text(pos2(s.center().x, s.bottom() - bar.max(44.0) * 0.5), Align2::CENTER_CENTER, "Esc to leave    → next shot", egui::FontId::proportional(13.0), theme::CREAM.gamma_multiply(a * 0.8));
    }
}

/// A filled circle the size of a line of text.
fn dot(ui: &mut Ui, color: Color32, radius: f32) {
    let (r, _) = ui.allocate_exact_size(vec2(radius * 2.0 + 2.0, ui.spacing().interact_size.y.min(18.0)), Sense::hover());
    ui.painter().circle_filled(r.center(), radius, color);
}
