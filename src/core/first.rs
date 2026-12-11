//! First-person play: walking, looking, holding E, and the glasses.

use super::{Core, Tool};
use crate::{
    player::{self, Glasses},
    render::{Eye, types::Draw},
    scene::catalog::ITEMS,
    stations::{self, Station},
    world::Ray,
};
use egui::{Context, Key};
use glam::{Affine3A, Mat3, Quat, Vec2, Vec3, vec2};

/// Seconds E must be held to open a menu; a shorter press is a tap.
pub const HOLD: f32 = 0.45;
const TAP: f32 = 0.25;
pub const FOV: f32 = 70.0;

/// Skin tones for the hand.
pub const SKIN: [(&str, [f32; 3]); 5] = [
    ("Light", [0.80, 0.56, 0.44]),
    ("Fair", [0.70, 0.46, 0.33]),
    ("Medium", [0.55, 0.34, 0.22]),
    ("Tan", [0.40, 0.23, 0.14]),
    ("Deep", [0.20, 0.11, 0.065]),
];

impl Core {
    pub fn first_person(&self) -> bool {
        self.settings.mode == super::Mode::First && self.cinema.is_none()
    }

    /// True while mouse movement should turn the head.
    pub fn wants_capture(&self) -> bool {
        self.first_person() && self.captured && self.menu.is_none() && self.pinned.is_none() && !self.dock
    }

    pub fn look(&mut self, delta: Vec2) {
        if self.wants_capture() {
            self.player.look(delta);
        }
    }

    pub fn release_capture(&mut self) {
        self.captured = false;
    }

    /// Puts the player somewhere with the glasses part way off, for screenshots.
    pub fn pose(&mut self, feet: Vec3, look_at: Vec3, glasses: f32) {
        let mut p = player::Player::at(feet, look_at);
        p.glasses_t = glasses;
        p.glasses = if glasses <= 0.0 { Glasses::On } else if glasses >= 1.0 { Glasses::Off } else { Glasses::TakingOff };
        p.bob = false;
        self.player = p;
        self.captured = true;
    }

    pub fn hovered_session(&self) -> Option<usize> {
        self.hover
    }

    pub fn menu(&self) -> Option<Station> {
        self.menu
    }

    pub fn close_menu(&mut self) {
        self.menu = None;
        self.selected = None;
        self.captured = true;
    }

    /// What the crosshair is on, how far along a hold of E is (0 to 1), and
    /// how many seconds the crosshair has rested there.
    pub fn prompt(&self) -> Option<(Station, f32, f32)> {
        Some((self.station?, (self.hold / HOLD).min(1.0), self.dwell))
    }

    /// Ray through the middle of the screen.
    pub(super) fn center_ray(&self) -> Ray {
        Ray { origin: self.view.pos, dir: self.view.forward }
    }

    pub(super) fn first_person_input(&mut self, ctx: &Context, dt: f32) {
        let typing = ctx.egui_wants_keyboard_input();
        let down = |k| ctx.input(|i| i.key_down(k));
        let pressed = |k| ctx.input(|i| i.key_pressed(k) && !i.modifiers.command);
        let released = |k| ctx.input(|i| i.key_released(k));
        let playing = self.wants_capture();

        let axis = |pos: [Key; 2], neg: [Key; 2]| {
            ctx.input(|i| {
                let d = |k: [Key; 2]| k.iter().any(|k| i.key_down(*k)) as i32 as f32;
                if i.modifiers.command || typing { 0.0 } else { d(pos) - d(neg) }
            })
        };
        let walk = if playing || self.placing().is_some() {
            vec2(axis([Key::D, Key::ArrowRight], [Key::A, Key::ArrowLeft]), axis([Key::W, Key::ArrowUp], [Key::S, Key::ArrowDown]))
        } else {
            Vec2::ZERO
        };
        let run = ctx.input(|i| i.modifiers.shift);
        if self.blocks_dirty {
            self.blocks = player::obstacles(&self.lib, &self.settings.decor);
            self.blocks_dirty = false;
        }
        self.player.bob = self.settings.head_bob;
        self.player.step(walk, run, dt, &self.blocks);

        if typing {
            return;
        }
        if pressed(Key::Q) && (playing || self.menu.is_none()) {
            self.player.toggle_glasses();
        }

        // Look for something to use a few times a second; it is not free.
        self.station_clock -= dt;
        if self.station_clock <= 0.0 && self.menu.is_none() {
            self.station_clock = 0.12;
            let station = if playing { stations::look(&self.lib, &self.settings.decor, self.center_ray()) } else { None };
            if station != self.station {
                self.dwell = 0.0;
            }
            self.station = station;
            self.hover = if playing { crate::world::pick_session(&self.lib, &self.lighting, self.center_ray()) } else { None };
        }

        if self.station.is_some() {
            self.dwell += dt;
        }

        // E: tap for the quick action, hold for the menu.
        if playing && let Some(station) = self.station {
            if down(Key::E) {
                self.hold += dt;
                if self.hold >= HOLD && !self.held_open {
                    self.held_open = true;
                    self.open_menu(station);
                }
            }
            if released(Key::E) {
                if self.hold < TAP && !self.held_open {
                    self.tap(station);
                }
                self.hold = 0.0;
                self.held_open = false;
            }
        } else if released(Key::E) || !down(Key::E) {
            self.hold = 0.0;
            self.held_open = false;
        }
        if self.menu.is_some() && pressed(Key::E) && !self.held_open {
            self.close_menu();
        }

        let clicked = ctx.input(|i| i.pointer.primary_clicked());
        if clicked && !ctx.is_pointer_over_egui() {
            if !self.captured || self.dock {
                // A click in the scene means "back to looking around".
                if self.menu.is_none() && self.pinned.is_none() {
                    self.dock = false;
                    self.captured = true;
                }
            } else if self.placing().is_some() {
                self.place(false);
            } else if let Some(i) = self.hover {
                self.pinned = self.sessions.get(i).map(|s| s.id.clone());
            }
        }
        if let Tool::Place { item, yaw, .. } = self.tool {
            let next = crate::world::drop_spot(&self.lib, &self.settings.decor, item, yaw, self.center_ray(), None);
            if let Tool::Place { spot, .. } = &mut self.tool
                && *spot != next
            {
                *spot = next;
                self.dirty = true;
            }
        }
    }

    fn open_menu(&mut self, station: Station) {
        self.menu = Some(station);
        self.hover = None;
        if let Station::Item(i) = station {
            self.selected = Some(i);
        }
        if station == Station::Tree {
            self.ui.tab = crate::ui::DecorTab::Tree;
        }
    }

    fn tap(&mut self, station: Station) {
        match station {
            Station::Fire => {
                self.settings.env.fire = !self.settings.env.fire;
                self.touch();
            }
            Station::Switch => {
                let on = !stations::any_lit(&self.settings.decor);
                self.change(|d| {
                    for i in stations::lamps(d).collect::<Vec<_>>() {
                        d.placed[i].lit = on;
                    }
                });
            }
            Station::Tree => self.change(|d| d.tree_lit = !d.tree_lit),
            Station::Item(i) if self.settings.decor.placed.get(i).and_then(|p| p.index()).is_some_and(|k| !ITEMS[k].glow.is_empty()) => {
                self.change(|d| d.placed[i].lit = !d.placed[i].lit);
            }
            _ => self.say("Hold E to see what you can do here"),
        }
    }

    /// Picks an item up to carry it somewhere else.
    pub fn start_moving(&mut self, i: usize) {
        let Some(p) = self.settings.decor.placed.get(i).cloned() else { return };
        let Some(item) = p.index() else { return };
        self.change(|d| {
            d.placed.remove(i);
        });
        self.tool = Tool::Place { item, yaw: p.yaw, tint: p.tint, spot: Some((p.pos, p.yaw)) };
        self.carrying = Some(p);
        self.menu = None;
        self.selected = None;
        self.captured = true;
    }

    /// Hand and glasses for this frame, and what the eye sees through.
    pub(super) fn held(&self) -> (Vec<Draw>, Option<Eye>) {
        if !self.first_person() {
            return (vec![], None);
        }
        let t = self.player.glasses_t;
        let h = player::held(t);
        let (right, up) = self.view.axes();
        let fwd = self.view.forward;
        let basis = Mat3::from_cols(right, up, fwd);
        let to_world = |q: Quat, p: Vec3| Affine3A::from_mat3_translation(basis * Mat3::from_quat(q), self.view.pos + basis * p);
        let mut draws = vec![];
        if let Some((q, p)) = h.glasses {
            draws.push(Draw::new(self.lib.glasses, to_world(q, p)));
        }
        if let Some((q, p)) = h.hand {
            let mut d = Draw::new(self.lib.hand, to_world(q, p));
            let c = SKIN[self.settings.skin.min(SKIN.len() - 1)].1;
            d.tint = [c[0], c[1], c[2], 1.0];
            draws.push(d);
        }
        let eye = (self.player.glasses != Glasses::On).then(|| Eye {
            meridians: [0.45, 2.6],
            axis: 0.35,
            lenses: h.lenses.map(|(c, n)| {
                let glasses_right = h.glasses.map_or(Vec3::X, |(q, _)| q * Vec3::X);
                ([self.view.pos + basis * c[0], self.view.pos + basis * c[1]], basis * n, basis * glasses_right)
            }),
        });
        (draws, eye)
    }
}
