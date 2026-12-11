use super::{DecorTab, Panel, dot, popup::{span, state_color}, theme};
use crate::{
    core::{Core, Tool},
    env::{self, Weather},
    scene::{catalog::{Category, ITEMS, Surface}, room::Hearth, tree::{Garland, Ornament, Topper}},
    sessions::{State, now_ms},
    settings::Quality,
    world::{self, OrnamentSet, PALETTE},
};
use egui::{Align2, Context, Id, Order, RichText, Sense, Slider, Ui, vec2};

pub fn show(ctx: &Context, core: &mut Core) {
    let Some((panel, open)) = super::fading(ctx, "panel", core.ui.panel) else { return };
    let width = if panel == Panel::Sessions || theme::pal().chunky { 330.0 } else { 300.0 };
    let area = egui::Area::new(Id::unique("panel")).anchor(Align2::LEFT_TOP, vec2(18.0 - 36.0 * (1.0 - open), 18.0));
    area.order(Order::Middle).fade_in(false).interactable(core.ui.panel.is_some()).show(ctx, |ui| {
        ui.set_opacity(open);
        theme::panel(ui, |ui| {
            ui.set_width(width);
            let room = ctx.content_rect().height() - 150.0;
            match panel {
                Panel::Sessions => sessions(ui, core, room),
                Panel::Decorate => decorate(ui, core, room),
                Panel::Sky => sky(ui, core),
                Panel::Lights => lights(ui, core),
                Panel::Settings => {
                    egui::ScrollArea::vertical().id_salt("settings").max_height(room).min_scrolled_height(room).show(ui, |ui| settings(ui, core));
                }
            }
        });
    });
}

/// The menu a hold of E opens, beside whatever was faced.
pub fn station_menu(ctx: &Context, core: &mut Core) {
    use crate::stations::Station;
    let Some((station, open)) = super::fading(ctx, "station menu", core.menu()) else { return };
    let shown = core.menu().is_some();
    // An item that was just removed has nothing left to show while fading.
    if let Station::Item(i) = station
        && i >= core.settings.decor.placed.len()
    {
        return;
    }
    let room = ctx.content_rect().height() - 140.0;
    let area = egui::Area::new(Id::unique("station menu")).anchor(Align2::RIGHT_CENTER, vec2(-36.0 + 36.0 * (1.0 - open), 0.0));
    area.order(Order::Middle).fade_in(false).interactable(shown).show(ctx, |ui| {
        ui.set_opacity(open);
        theme::panel(ui, |ui| {
            ui.set_width(310.0);
            match station {
                Station::Tree => {
                    ui.horizontal(|ui| {
                        for (t, label) in [(DecorTab::Tree, "Tree"), (DecorTab::Room, "Sessions")] {
                            if theme::pill(ui, label, core.ui.tab == t).clicked() {
                                core.ui.tab = t;
                            }
                        }
                    });
                    if core.ui.tab == DecorTab::Room {
                        sessions(ui, core, room - 60.0);
                    } else {
                        theme::title(ui, "The tree");
                        egui::ScrollArea::vertical().max_height(room - 80.0).show(ui, |ui| tree_tab(ui, core));
                    }
                }
                Station::Fire => fire(ui, core),
                Station::Window(_) => sky(ui, core),
                Station::Switch => lights(ui, core),
                Station::Door => {
                    theme::title(ui, "Bring something in");
                    theme::caption(ui, "Pick something, then point where it should go and click.");
                    room_tab(ui, core, room - 120.0);
                    if shown && core.placing().is_some() {
                        core.close_menu();
                    }
                }
                Station::Item(i) => {
                    selected_item(ui, core, i);
                    if theme::button(ui, "Pick it up and move it").clicked() {
                        core.start_moving(i);
                    }
                }
            }
            ui.add_space(4.0);
            theme::caption(ui, "E or Esc to close");
        });
    });
}

fn fire(ui: &mut Ui, core: &mut Core) {
    theme::title(ui, "Fireplace");
    let lit = core.settings.env.fire;
    if theme::button(ui, if lit { "Put out the fire" } else { "Light the fire" }).clicked() {
        core.settings.env.fire = !lit;
        core.touch();
    }
    ui.horizontal(|ui| {
        ui.set_min_height(28.0);
        ui.label("Stone");
        for (h, label) in [(Hearth::Stone, "Fieldstone"), (Hearth::Brick, "Brick")] {
            if theme::choice(ui, core.settings.decor.hearth == h, label).clicked() {
                core.change(|d| d.hearth = h);
            }
        }
    });
    let mut v = core.settings.volume;
    ui.horizontal(|ui| {
        ui.label("Crackle");
        if ui.add(Slider::new(&mut v, 0.0..=1.0).show_value(false)).changed() {
            core.settings.volume = v;
            core.settings.sound = v > 0.0;
            core.touch();
        }
    });
}

/// Every light in the room, each with its own switch.
fn lights(ui: &mut Ui, core: &mut Core) {
    use crate::stations::lamps;
    theme::title(ui, "Lights");
    theme::caption(ui, "Turn lamps on and off one at a time.");
    ui.add_space(4.0);
    let row = |ui: &mut Ui, name: String, place: String, on: bool| -> (bool, bool) {
        let mut flip = false;
        let r = ui.horizontal(|ui| {
            ui.set_min_height(30.0);
            flip = theme::switch(ui, &name, on).clicked();
            ui.label(RichText::new(place).size(11.5).color(theme::pal().dim));
        });
        (flip, r.response.hovered())
    };
    let d = core.settings.decor.clone();
    if row(ui, "Tree lights".into(), String::new(), d.tree_lit).0 {
        core.change(|d| d.tree_lit = !d.tree_lit);
    }
    if row(ui, "Fire".into(), String::new(), core.settings.env.fire).0 {
        core.settings.env.fire = !core.settings.env.fire;
        core.touch();
    }
    ui.separator();
    let mut hovered = None;
    for i in lamps(&d).collect::<Vec<_>>() {
        let p = &d.placed[i];
        let Some(k) = p.index() else { continue };
        let (flip, hover) = row(ui, ITEMS[k].name.into(), where_is(&d, i), p.lit);
        if flip {
            core.change(|d| d.placed[i].lit = !d.placed[i].lit);
        }
        if hover {
            hovered = Some(i);
        }
    }
    // Outline the lamp under the pointer, so you can tell candles apart.
    core.highlight = hovered;
    ui.separator();
    ui.horizontal(|ui| {
        for (label, on) in [("All on", true), ("All off", false)] {
            if theme::button(ui, label).clicked() {
                core.change(|d| {
                    for i in lamps(d).collect::<Vec<_>>() {
                        d.placed[i].lit = on;
                    }
                });
            }
        }
    });
}

/// "on the mantel", "by the sofa" and so on.
fn where_is(d: &world::Decor, i: usize) -> String {
    use crate::scene::room;
    let p = d.placed[i].pos;
    if (p.y - room::MANTEL_TOP).abs() < 0.1 && (p.x - room::FIRE_X).abs() < room::MANTEL_HALF {
        let side = if p.x < room::FIRE_X - 0.2 { ", left" } else if p.x > room::FIRE_X + 0.2 { ", right" } else { "" };
        return format!("on the mantel{side}");
    }
    if (p.y - room::HEARTH_TOP).abs() < 0.05 && (p.x - room::FIRE_X).abs() < room::HEARTH_HALF + 0.1 {
        return "on the hearth".into();
    }
    // Otherwise name the nearest big piece of furniture.
    d.placed
        .iter()
        .enumerate()
        .filter(|(k, q)| *k != i && q.index().is_some_and(|x| ITEMS[x].category == Category::Furniture))
        .min_by(|a, b| a.1.pos.distance(p).total_cmp(&b.1.pos.distance(p)))
        .filter(|(_, q)| q.pos.distance(p) < 1.6)
        .map(|(_, q)| format!("by the {}", ITEMS[q.index().unwrap_or(0)].name.to_lowercase()))
        .unwrap_or_default()
}

fn sessions(ui: &mut Ui, core: &mut Core, room: f32) {
    let tally = world::tally(&core.sessions);
    let open = core.sessions.iter().filter(|s| s.state != State::Ended).count();
    theme::title(ui, "Sessions");
    theme::caption(ui, match open {
        0 => "Nothing is running. Start Claude Code and a light appears.".to_owned(),
        1 => "1 open session".to_owned(),
        n => format!("{n} open sessions, one set of lights each"),
    });
    let now = now_ms();
    let mut hovered = None;
    egui::ScrollArea::vertical().min_scrolled_height(room - 70.0).max_height(room - 70.0).auto_shrink([false, true]).show(ui, |ui| {
        for state in State::ALL {
            let Some(n) = tally.get(&state) else { continue };
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                ui.label(RichText::new(format!("{} {n}", state.label())).size(12.0).color(theme::readable(state_color(state))));
                ui.label(RichText::new(state.light_behaviour()).size(11.5).color(theme::pal().dim));
            });
            let rows: Vec<usize> = (0..core.sessions.len()).filter(|i| core.sessions[*i].state == state).collect();
            for i in rows {
                let s = &core.sessions[i];
                let color = theme::swatch(core.settings.colors.color(&s.project).into());
                let age = span(now.saturating_sub(s.state_since));
                let (title, project, label) = (s.title.clone(), s.project.clone(), s.title.clone());
                let (rect, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 40.0), Sense::click());
                if resp.hovered() || resp.has_focus() || core.pinned_index() == Some(i) {
                    ui.painter().rect_filled(rect, 8, ui.visuals().widgets.hovered.bg_fill);
                }
                resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, &label));
                let mut row = ui.new_child(egui::UiBuilder::new().max_rect(rect.shrink2(vec2(8.0, 4.0))).layout(egui::Layout::left_to_right(egui::Align::Center)));
                dot(&mut row, color, 5.0);
                row.vertical(|ui| {
                    ui.spacing_mut().item_spacing.y = 1.0;
                    ui.add(egui::Label::new(title).truncate());
                    ui.add(egui::Label::new(RichText::new(format!("{project}  ·  {age}")).size(11.5).color(theme::pal().dim)).truncate());
                });
                if resp.hovered() {
                    hovered = Some(i);
                }
                if resp.clicked() {
                    core.show_session(i);
                }
            }
        }
    });
    core.list_hover = hovered;
}

fn decorate(ui: &mut Ui, core: &mut Core, room: f32) {
    theme::title(ui, "Decorate");
    ui.horizontal(|ui| {
        for (t, label) in [(DecorTab::Room, "Room"), (DecorTab::Tree, "Tree")] {
            if theme::pill(ui, label, core.ui.tab == t).clicked() {
                core.ui.tab = t;
                core.cancel_tool();
            }
        }
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if ui.add_enabled(core.can_undo(), egui::Button::new("Undo")).clicked() {
                core.undo();
            }
        });
    });
    ui.add_space(4.0);
    match core.ui.tab {
        DecorTab::Room => {
            if let Some(i) = core.selected {
                selected_item(ui, core, i);
                ui.separator();
            }
            room_tab(ui, core, room - 110.0 - if core.selected.is_some() { 130.0 } else { 0.0 });
        }
        DecorTab::Tree => {
            egui::ScrollArea::vertical().min_scrolled_height(room - 100.0).max_height(room - 100.0).show(ui, |ui| tree_tab(ui, core));
        }
    }
}

fn selected_item(ui: &mut Ui, core: &mut Core, i: usize) {
    let Some(p) = core.settings.decor.placed.get(i).cloned() else { return };
    let Some(item) = p.index().map(|k| &ITEMS[k]) else { return };
    ui.label(RichText::new(item.name).strong());
    tint_row(ui, item.tints, p.tint, |t| core.edit_selected(|p| p.tint = t));
    ui.horizontal(|ui| {
        if item.surface != Surface::Wall {
            if theme::button(ui, "Turn left").clicked() {
                core.edit_selected(|p| p.yaw += 15f32.to_radians());
            }
            if theme::button(ui, "Turn right").clicked() {
                core.edit_selected(|p| p.yaw -= 15f32.to_radians());
            }
        }
        if !item.glow.is_empty() {
            let label = if p.lit { "Switch off" } else { "Switch on" };
            if theme::button(ui, label).clicked() {
                core.edit_selected(|p| p.lit = !p.lit);
            }
        }
        if theme::button(ui, "Remove").clicked() {
            core.remove_selected();
        }
    });
}

fn tint_row(ui: &mut Ui, tints: &[(&str, [f32; 3])], current: usize, mut pick: impl FnMut(usize)) {
    if tints.len() < 2 {
        return;
    }
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 3.0;
        for (k, (name, c)) in tints.iter().enumerate() {
            if theme::color_button(ui, theme::surface(*c), k == current, name).clicked() {
                pick(k);
            }
        }
    });
}

fn room_tab(ui: &mut Ui, core: &mut Core, height: f32) {
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = vec2(2.0, 2.0);
        for c in Category::ALL {
            if theme::pill(ui, c.label(), core.ui.category == c).clicked() {
                core.ui.category = c;
            }
        }
    });
    egui::ScrollArea::vertical().min_scrolled_height(height.max(120.0)).max_height(height.max(120.0)).auto_shrink([false, true]).show(ui, |ui| {
        let (chosen, category) = (core.placing(), core.ui.category);
        for (i, item) in ITEMS.iter().enumerate().filter(|(_, it)| it.category == category) {
            let on = chosen == Some(i);
            let b = egui::Button::new(item.name).min_size(vec2(ui.available_width(), 30.0)).selected(on);
            if ui.add(b).clicked() {
                if on { core.cancel_tool() } else { core.start_placing(i) }
            }
            if on && let Tool::Place { tint, .. } = core.tool {
                tint_row(ui, item.tints, tint, |t| core.set_place_tint(t));
            }
        }
    });
    ui.separator();
    ui.horizontal(|ui| {
        ui.set_min_height(28.0);
        ui.label("Fireplace");
        for (h, label) in [(Hearth::Stone, "Stone"), (Hearth::Brick, "Brick")] {
            if theme::choice(ui, core.settings.decor.hearth == h, label).clicked() {
                core.change(|d| d.hearth = h);
            }
        }
    });
}

fn choices<T: Copy + PartialEq>(ui: &mut Ui, title: &str, all: &[T], current: T, label: impl Fn(T) -> &'static str, mut pick: impl FnMut(T)) {
    ui.add_space(6.0);
    theme::caption(ui, title);
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = vec2(4.0, 4.0);
        for v in all {
            if theme::choice(ui, *v == current, label(*v)).clicked() {
                pick(*v);
            }
        }
    });
}

fn tree_tab(ui: &mut Ui, core: &mut Core) {
    let d = core.settings.decor.clone();
    choices(ui, "Sessions on the tree", &world::SessionFill::ALL, d.fill, world::SessionFill::label, |v| core.change(|d| d.fill = v));
    theme::caption(ui, d.fill.describe());
    // With one light each every bulb is a session's, so patterns have nothing to drive.
    ui.add_enabled_ui(d.fill == world::SessionFill::Fill, |ui| {
        choices(ui, "Lights", &world::LightMode::ALL, d.lights, world::LightMode::label, |v| core.change(|d| d.lights = v));
    });
    theme::caption(ui, if d.fill == world::SessionFill::Fill { d.lights.describe() } else { "Patterns apply when the tree is filled." });
    choices(ui, "Bulbs", &crate::scene::tree::BulbKind::ALL, d.bulbs, crate::scene::tree::BulbKind::label, |v| core.change(|d| d.bulbs = v));
    choices(ui, "Star", &Topper::ALL, d.topper, Topper::label, |v| core.change(|d| d.topper = v));
    choices(ui, "Garland", &Garland::ALL, d.garland, Garland::label, |v| core.change(|d| d.garland = v));
    choices(ui, "Ornaments around your sessions", &OrnamentSet::ALL, d.ornaments, OrnamentSet::label, |v| core.change(|d| d.ornaments = v));
    ui.add_space(6.0);
    theme::caption(ui, "Bulb size");
    let mut size = d.bulb_size;
    if ui.add(Slider::new(&mut size, 0.6..=1.5).show_value(false)).changed() {
        core.change(|d| d.bulb_size = size);
    }
    ui.add_space(8.0);
    ui.separator();
    ui.label("Hang one yourself");
    let hanging = matches!(core.tool, Tool::Hang);
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = vec2(4.0, 4.0);
        for k in Ornament::ALL {
            if theme::choice(ui, hanging && core.ui.ornament == k, k.label()).clicked() {
                core.ui.ornament = k;
                core.start_hanging();
            }
        }
    });
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 3.0;
        let glass: [(&str, [f32; 3]); 8] = [
            ("Red", [0.75, 0.015, 0.02]), ("Gold", [0.95, 0.62, 0.22]), ("Emerald", [0.012, 0.22, 0.09]), ("Blue", [0.03, 0.12, 0.50]),
            ("Silver", [0.88, 0.90, 0.94]), ("Plum", [0.22, 0.02, 0.20]), ("Copper", [0.80, 0.30, 0.14]), ("Mint", [0.40, 0.70, 0.52]),
        ];
        for (name, c) in glass {
            if theme::color_button(ui, theme::surface(c), core.ui.ornament_color == c, name).clicked() {
                core.ui.ornament_color = c;
            }
        }
    });
    if !d.hung.is_empty() && theme::button(ui, format!("Take down all {}", d.hung.len())).clicked() {
        core.change(|d| d.hung.clear());
    }
}

fn sky(ui: &mut Ui, core: &mut Core) {
    theme::title(ui, "Time & weather");
    let hour = core.settings.env.current_hour();
    let e = &mut core.settings.env;
    let before = format!("{e:?}");
    ui.horizontal(|ui| {
        ui.label(RichText::new(env::clock_label(hour)).font(egui::FontId::new(26.0, theme::heading())));
        theme::caption(ui, part_of_day(hour));
    });
    theme::toggle(ui, &mut e.sync_clock, "Follow my clock");
    ui.add_enabled_ui(!e.sync_clock, |ui| {
        let mut h = hour;
        if ui.add(Slider::new(&mut h, 0.0..=23.99).show_value(false)).changed() {
            e.hour = h;
        }
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 4.0;
            for (label, h) in [("Dawn", 7.5), ("Noon", 12.0), ("Sunset", 15.9), ("Evening", 19.5), ("Night", 23.0)] {
                if ui.small_button(label).clicked() {
                    e.hour = h;
                }
            }
        });
    });
    ui.add_space(4.0);
    theme::caption(ui, "Outside");
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = vec2(4.0, 4.0);
        for w in Weather::ALL {
            if theme::choice(ui, e.weather == w, w.label()).clicked() {
                e.weather = w;
            }
        }
    });
    ui.add_space(4.0);
    theme::toggle(ui, &mut e.aurora, "Northern lights at night");
    if e.aurora && env::is_night(hour) && matches!(e.weather, Weather::Overcast | Weather::HeavySnow) {
        theme::caption(ui, "Hidden behind the clouds for now.");
    } else if e.aurora && !env::is_night(hour) {
        theme::caption(ui, "They come out after dark.");
    }
    if format!("{e:?}") != before {
        core.touch();
    }
}

fn part_of_day(h: f32) -> &'static str {
    match h {
        h if env::is_night(h) => "night",
        h if h < 8.6 => "dawn",
        h if h < 15.2 => "daylight",
        _ => "dusk",
    }
}

fn settings(ui: &mut Ui, core: &mut Core) {
    theme::title(ui, "Settings");
    let mut changed = false;
    let s = &mut core.settings;
    ui.horizontal(|ui| {
        changed |= theme::toggle(ui, &mut s.sound, "Sound").changed();
        ui.spacing_mut().slider_width = 130.0;
        changed |= ui.add_enabled(s.sound, Slider::new(&mut s.volume, 0.0..=1.0).show_value(false)).changed();
    });
    changed |= theme::toggle(ui, &mut s.soft_focus, "Soft focus while exploring").changed();
    let mut resync = theme::toggle(ui, &mut s.show_closed, "Keep recently closed sessions, dimmed").changed();
    changed |= theme::toggle(ui, &mut s.head_bob, "Head bob while walking").changed();
    ui.horizontal(|ui| {
        ui.set_min_height(28.0);
        ui.label("Hands");
        ui.spacing_mut().item_spacing.x = 3.0;
        for (k, (name, c)) in crate::core::SKIN.iter().enumerate() {
            if theme::color_button(ui, theme::surface(*c), s.skin == k, name).clicked() {
                s.skin = k;
                changed = true;
            }
        }
    });
    resync |= theme::toggle(ui, &mut s.demo, "Show made-up sessions").on_hover_text("For screenshots and screen sharing").changed();
    ui.horizontal_wrapped(|ui| {
        ui.set_min_height(28.0);
        ui.label("Look");
        ui.spacing_mut().item_spacing = vec2(4.0, 8.0);
        for look in crate::settings::Look::ALL {
            if theme::pill(ui, look.label(), s.look == look).clicked() && s.look != look {
                s.look = look;
                theme::install(ui.ctx(), look);
                changed = true;
            }
        }
    });
    ui.horizontal(|ui| {
        ui.set_min_height(28.0);
        ui.label("Picture");
        for q in Quality::ALL {
            if theme::choice(ui, s.quality == q, q.label()).clicked() {
                s.quality = q;
                changed = true;
            }
        }
    });
    ui.separator();
    ui.label("Project lights");
    let mut projects: Vec<String> = core.sessions.iter().map(|s| s.project.clone()).collect();
    projects.sort();
    projects.dedup();
    egui::ScrollArea::vertical().max_height(230.0).show(ui, |ui| {
        for p in projects {
            let current = core.settings.colors.index(&p);
            ui.horizontal(|ui| {
                let button = theme::color_button(ui, theme::swatch(PALETTE[current].1), false, "Change colour");
                egui::Popup::menu(&button).show(|ui| {
                    ui.horizontal_wrapped(|ui| {
                        ui.set_max_width(200.0);
                        for (k, (name, c)) in PALETTE.iter().enumerate() {
                            if theme::color_button(ui, theme::swatch(*c), k == current, name).clicked() {
                                core.settings.colors.set(&p, k);
                                changed = true;
                                ui.close();
                            }
                        }
                    });
                });
                ui.add(egui::Label::new(&p).truncate());
            });
        }
    });
    ui.separator();
    egui::Grid::new("keys").spacing(vec2(18.0, 4.0)).show(ui, |ui| {
        let keys: &[(&str, &str)] = if core.first_person() {
        &[("W A S D", "walk, Shift to hurry"), ("Mouse", "look around"), ("E", "tap or hold to use things"), ("Q", "glasses off and on"), ("V", "free camera"), ("C", "cinematic"), ("Esc", "this menu")]
    } else {
        &[("Drag", "look around"), ("Right-drag", "slide"), ("Scroll", "zoom"), ("W A S D", "fly"), ("Double-click", "move closer"), ("V", "first person"), ("Esc", "this menu")]
    };
    for (key, what) in keys {
            ui.label(RichText::new(*key).size(12.0));
            theme::caption(ui, *what);
            ui.end_row();
        }
    });
    ui.add_space(2.0);
    if theme::button(ui, "Restore the original room").clicked() {
        core.change(|d| *d = world::Decor::default());
        core.say("Room restored. Undo brings yours back.");
    }
    if resync {
        core.resync_sessions();
    }
    if changed || resync {
        core.touch();
    }
}

