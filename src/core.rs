//! The app itself, independent of any window, so that the same code runs on
//! screen and in headless screenshots.

use crate::{
    audio::{Ambience, Audio},
    camera::{Camera, Reel},
    env::{Environment, Sky},
    render::{self, Frame, Renderer, types::{Draw, GpuLight, GpuSlot, NEAR, View}},
    scene::catalog::{ITEMS, Surface},
    sessions::{Session, State, Watcher, demo_sessions},
    settings::{Quality, Settings},
    ui::{self, DecorTab, Panel, UiState},
    world::{self, Decor, Hung, Library, Lighting, Placed, Ray},
};
use egui::{Context, Key, Pos2, RawInput};
use glam::{Vec2, Vec3, vec2, vec3};

mod first;

pub use first::SKIN;

const ROTATE_STEP: f32 = std::f32::consts::PI / 12.0;

/// How the camera is driven. Cinematic plays on top of either.
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize, Default)]
pub enum Mode {
    /// Walk the cabin; things are used by walking up to them.
    #[default]
    First,
    /// Fly anywhere; everything is in the menu.
    Free,
}

#[derive(Clone, Debug)]
pub enum Tool {
    None,
    Place { item: usize, yaw: f32, tint: usize, spot: Option<(Vec3, f32)> },
    Hang,
}

struct Cinema {
    reel: Reel,
    fade: f32,
    since: f32,
}

pub struct Core {
    pub lib: Library,
    pub renderer: Renderer,
    pub settings: Settings,
    pub ui: UiState,
    pub sessions: Vec<Session>,
    pub camera: Camera,
    pub tool: Tool,
    pub selected: Option<usize>,
    /// Session whose popup stays open, by id so that it survives refreshes.
    pub pinned: Option<String>,
    /// Session under the pointer in the list.
    pub list_hover: Option<usize>,
    /// Placed item to outline because its row in a list is hovered.
    pub highlight: Option<usize>,
    ctx: Context,
    painter: egui_wgpu::Renderer,
    all_sessions: Vec<Session>,
    watcher: Option<Watcher>,
    lighting: Lighting,
    seats: crate::world::Seats,
    env: Environment,
    audio: Option<Audio>,
    cinema: Option<Cinema>,
    hover: Option<usize>,
    /// Item being dragged and where on the floor it was grabbed.
    drag: Option<(usize, Vec3)>,
    dragged: bool,
    history: Vec<Decor>,
    scene_key: String,
    dirty: bool,
    save_in: Option<f32>,
    toast: Option<(String, f32)>,
    time: f32,
    view: View,
    points: Vec2,
    slots: Vec<GpuSlot>,
    lights: Vec<GpuLight>,
    pixels: PixelBudget,
    persist: bool,
    /// False while frames are deliberately spaced out, when their timing says
    /// nothing about how fast the GPU is.
    pub full_speed: bool,
    /// Results of launches running off the UI thread.
    launches: (std::sync::mpsc::Sender<String>, std::sync::mpsc::Receiver<String>),
    player: crate::player::Player,
    blocks: Vec<crate::player::Block>,
    blocks_dirty: bool,
    /// The player asked to look around with the mouse.
    captured: bool,
    menu: Option<crate::stations::Station>,
    station: Option<crate::stations::Station>,
    station_clock: f32,
    hold: f32,
    /// Seconds the crosshair has rested on the current station.
    dwell: f32,
    held_open: bool,
    /// The bottom menu, shown and hidden with Esc.
    pub dock: bool,
    /// How far the scene behind the dock is blurred and darkened.
    veil: f32,
    /// Set by Quit; the window closes.
    pub quit: bool,
    /// An item picked up to move, so Esc can put it back.
    carrying: Option<Placed>,
}

pub struct Options {
    pub settings: Settings,
    pub watcher: Option<Watcher>,
    pub audio: bool,
    /// Write settings back to disk.
    pub persist: bool,
    pub size: [u32; 2],
}

impl Core {
    pub fn new(dev: wgpu::Device, queue: wgpu::Queue, o: Options) -> Self {
        let lib = Library::build();
        let pixels = PixelBudget::new();
        let [w, h] = pixels.fit(o.size, o.settings.quality);
        let renderer = Renderer::new(dev.clone(), queue, &lib, w, h);
        let ctx = Context::default();
        ui::install(&ctx, o.settings.look);
        let painter = egui_wgpu::Renderer::new(&dev, render::OUTPUT, Default::default());
        let audio = o.audio.then(|| Audio::new().inspect_err(|e| log::warn!("no sound: {e:#}")).ok()).flatten();
        let camera = Camera::default();
        let mut core = Self {
            view: camera.view(),
            lib,
            renderer,
            settings: o.settings,
            ui: UiState::default(),
            sessions: vec![],
            camera,
            tool: Tool::None,
            selected: None,
            pinned: None,
            list_hover: None,
            highlight: None,
            ctx,
            painter,
            all_sessions: vec![],
            watcher: o.watcher,
            lighting: Lighting::default(),
            seats: Default::default(),
            env: Environment::new(),
            audio,
            cinema: None,
            hover: None,
            drag: None,
            dragged: false,
            history: vec![],
            scene_key: String::new(),
            dirty: true,
            save_in: None,
            toast: None,
            time: 0.0,
            points: vec2(1.0, 1.0),
            slots: vec![],
            lights: vec![],
            pixels,
            persist: o.persist,
            full_speed: true,
            launches: std::sync::mpsc::channel(),
            player: crate::player::Player::default(),
            blocks: vec![],
            blocks_dirty: true,
            captured: false,
            menu: None,
            station: None,
            station_clock: 0.0,
            hold: 0.0,
            dwell: 0.0,
            held_open: false,
            dock: false,
            veil: 0.0,
            quit: false,
            carrying: None,
        };
        if core.settings.mode == Mode::First {
            core.say("Click to look around. WASD to walk, Esc for the menu.");
        }
        core.resync_sessions();
        core
    }

    /// Size of the picture before it is scaled to the window.
    pub fn render_size(&self, window: [u32; 2]) -> [u32; 2] {
        self.pixels.fit(window, self.settings.quality)
    }

    pub fn egui(&self) -> &Context {
        &self.ctx
    }

    /// Advances by `dt` seconds and draws into `out`.
    pub fn frame(&mut self, input: RawInput, dt: f32, size: [u32; 2], enc: &mut wgpu::CommandEncoder, out: &wgpu::TextureView) -> Drawn {
        let dt = dt.clamp(0.0, 0.1);
        self.time += dt;
        let ppp = input.viewport().native_pixels_per_point.unwrap_or(1.0);
        self.points = vec2(size[0] as f32, size[1] as f32) / ppp;
        if let Some(list) = self.watcher.as_ref().and_then(Watcher::latest) {
            self.all_sessions = list;
            self.resync_sessions();
        }

        let ctx = self.ctx.clone();
        self.list_hover = None;
        self.highlight = None;
        let mut output = ctx.run_ui(input, |ui| ui::draw(&ui.ctx().clone(), self));
        self.interact(&ctx, dt);
        let cut = self.update_view(dt);

        let (sky, unrest) = self.env.step(&self.settings.env, self.time, dt);
        if let Some(a) = &mut self.audio {
            let volume = if self.settings.sound { self.settings.volume } else { 0.0 };
            a.set(volume, sky.fire_level, Ambience::of(sky.cover, sky.snow));
        }
        self.refresh_scene();
        let focus = self.hover.or(self.list_hover).or_else(|| self.pinned_index());
        world::slots(&self.lib, &self.settings.decor, &self.lighting, &self.sessions, &self.settings.colors, self.time, focus, &mut self.slots);
        world::lights(&self.settings.decor, self.time, &mut self.lights);

        if self.full_speed {
            self.pixels.measure(dt, self.settings.quality);
        }
        let [w, h] = self.pixels.fit(size, self.settings.quality);
        self.renderer.resize(w, h);
        if cut {
            self.renderer.cut();
        }
        self.render(enc, out, sky, unrest, dt);
        let prepared = self.paint(enc, out, &mut output, size, ppp);

        if let Some(msg) = self.launches.1.try_iter().last() {
            self.say(&msg);
        }
        if let Some(t) = &mut self.toast {
            t.1 -= dt;
            if t.1 <= 0.0 {
                self.toast = None;
            }
        }
        if let Some(t) = &mut self.save_in {
            *t -= dt;
            if *t <= 0.0 {
                self.save_now();
            }
        }
        Drawn { platform: output.platform_output, commands: prepared }
    }

    fn render(&mut self, enc: &mut wgpu::CommandEncoder, out: &wgpu::TextureView, sky: Sky, unrest: f32, dt: f32) {
        let cinematic = self.cinema.is_some();
        let veiled = self.dock && !cinematic && !self.ui.hidden;
        self.veil += (veiled as u8 as f32 - self.veil) * (1.0 - (-dt * 9.0).exp());
        let (held, eye) = self.held();
        let f = Frame {
            view: self.view,
            sky,
            time: self.time,
            dt,
            slots: &self.slots,
            lights: &self.lights,
            unrest,
            exposure: 0.0,
            vignette: if cinematic { 0.75 } else { 0.45 },
            veil: self.veil,
            grain: if cinematic { 0.014 } else { 0.007 },
            eye,
            held: &held,
        };
        self.renderer.render(enc, out, &f);
    }

    fn paint(&mut self, enc: &mut wgpu::CommandEncoder, out: &wgpu::TextureView, o: &mut egui::FullOutput, size: [u32; 2], ppp: f32) -> Vec<wgpu::CommandBuffer> {
        let (dev, queue) = (&self.renderer.dev, &self.renderer.queue);
        for (id, deltas) in &o.textures_delta.set {
            for delta in deltas {
                self.painter.update_texture(dev, queue, *id, delta);
            }
        }
        let jobs = self.ctx.tessellate(o.shapes.clone(), ppp);
        let screen = egui_wgpu::ScreenDescriptor { size_in_pixels: size, pixels_per_point: ppp };
        let extra = self.painter.update_buffers(dev, queue, enc, &jobs, &screen);
        let mut pass = enc
            .begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("ui"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: out,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations { load: wgpu::LoadOp::Load, store: wgpu::StoreOp::Store },
                })],
                ..Default::default()
            })
            .forget_lifetime();
        self.painter.render(&mut pass, &jobs, &screen);
        drop(pass);
        for id in &o.textures_delta.free {
            self.painter.free_texture(id);
        }
        // egui insists on hearing that its updates were applied.
        o.textures_delta.clear();
        extra
    }

    // ------------------------------------------------------------ sessions

    pub fn resync_sessions(&mut self) {
        let source = if self.settings.demo { demo_sessions() } else { self.all_sessions.clone() };
        self.sessions = source.into_iter().filter(|s| self.settings.show_closed || s.state != State::Ended).collect();
        let known = serde_json::to_string(&self.settings.colors).ok();
        self.settings.colors.assign(&self.sessions);
        // Demo projects are not worth remembering.
        if !self.settings.demo && serde_json::to_string(&self.settings.colors).ok() != known {
            self.touch();
        }
        // Ornaments only need rebuilding when someone arrives, leaves or
        // changes state; bulbs animate on their own.
        let key = self.sessions.iter().fold(String::new(), |k, s| k + &s.id + s.state.label());
        if key != self.scene_key {
            self.scene_key = key;
            self.relight();
            self.dirty = true;
        }
    }

    /// Opens a session elsewhere without stalling the frame: Orca can take a
    /// second to answer.
    pub fn open_session(&mut self, s: Session, place: Where) {
        use crate::sessions::launch;
        if self.settings.demo || s.id.starts_with("demo-") {
            self.say("Made-up sessions have nowhere to open.");
            return;
        }
        self.say("Opening…");
        let tx = self.launches.0.clone();
        std::thread::spawn(move || {
            let done = match place {
                Where::Orca => launch::open_in_orca(&s),
                Where::Terminal => launch::open_in_terminal(&s),
                Where::Claude => launch::open_in_claude(&s),
            };
            let _ = tx.send(done.map(str::to_owned).unwrap_or_else(|e| format!("Could not open it: {e:#}.")));
        });
    }

    /// Hands out bulbs and ornaments for the current sessions.
    fn relight(&mut self) {
        let picks = self.seats.assign(&self.sessions);
        self.lighting = Lighting::new(self.sessions.len(), self.settings.decor.fill, &self.lib.bulb_order, &picks);
        self.hover = None;
    }

    pub fn pinned_index(&self) -> Option<usize> {
        let id = self.pinned.as_ref()?;
        self.sessions.iter().position(|s| s.id == *id)
    }

    pub fn show_session(&mut self, i: usize) {
        self.pinned = self.sessions.get(i).map(|s| s.id.clone());
        if let Some(p) = world::session_anchor(&self.lib, &self.lighting, i) {
            self.camera.focus_on(p, 1.25);
        }
    }

    /// Which session to describe, where, and whether it was clicked open.
    pub fn popup_anchor(&self, ctx: &Context) -> Option<(usize, Pos2, bool)> {
        if let Some(i) = self.pinned_index() {
            let p = world::session_anchor(&self.lib, &self.lighting, i)?;
            return Some((i, self.project(p)?, true));
        }
        if self.first_person() {
            return Some((self.hover?, ctx.content_rect().center(), false));
        }
        Some((self.hover?, ctx.pointer_hover_pos()?, false))
    }

    // ---------------------------------------------------------- decorating

    /// Applies an edit that can be undone.
    pub fn change(&mut self, f: impl FnOnce(&mut Decor)) {
        self.checkpoint();
        f(&mut self.settings.decor);
        self.selected = self.selected.filter(|i| *i < self.settings.decor.placed.len());
        self.dirty = true;
        self.touch();
    }

    fn checkpoint(&mut self) {
        if self.history.last() != Some(&self.settings.decor) {
            self.history.push(self.settings.decor.clone());
            if self.history.len() > 60 {
                self.history.remove(0);
            }
        }
    }

    pub fn can_undo(&self) -> bool {
        !self.history.is_empty()
    }

    pub fn undo(&mut self) {
        while let Some(d) = self.history.pop() {
            if d != self.settings.decor {
                self.settings.decor = d;
                self.selected = None;
                self.dirty = true;
                self.touch();
                break;
            }
        }
    }

    pub fn edit_selected(&mut self, f: impl FnOnce(&mut Placed)) {
        if let Some(i) = self.selected {
            self.change(|d| {
                if let Some(p) = d.placed.get_mut(i) {
                    f(p);
                }
            });
        }
    }

    pub fn remove_selected(&mut self) {
        if let Some(i) = self.selected.take() {
            self.change(|d| {
                if i < d.placed.len() {
                    d.placed.remove(i);
                }
            });
        }
    }

    /// Esc backs out of whatever is open, one layer at a time, and otherwise
    /// shows or hides the menu.
    pub fn escape(&mut self) {
        if !matches!(self.tool, Tool::None) || self.selected.is_some() {
            self.cancel_tool();
        } else if self.pinned.take().is_some() {
        } else if self.menu.take().is_some() {
            self.captured = true;
        } else if self.ui.panel.take().is_some() {
        } else {
            self.dock = !self.dock;
            self.ui.hidden = false;
            if !self.dock {
                self.captured = true;
            }
        }
    }

    pub fn set_mode(&mut self, mode: Mode) {
        if self.cinema.is_some() {
            self.stop_cinema();
        }
        if mode == self.settings.mode {
            return;
        }
        // Hand over the viewpoint so the switch does not jump.
        match mode {
            Mode::Free => self.camera = Camera::looking(self.view.pos, self.view.pos + self.view.forward * 2.0, 60.0),
            Mode::First => {
                let f = vec3(self.view.pos.x, 0.0, self.view.pos.z);
                let feet = crate::player::Player::at(f, self.view.pos + self.view.forward);
                self.player.pos = crate::camera::confine(feet.pos + Vec3::Y * 1.0) * vec3(1.0, 0.0, 1.0);
                (self.player.yaw, self.player.pitch) = (feet.yaw, feet.pitch);
            }
        }
        self.settings.mode = mode;
        self.cancel_tool();
        self.menu = None;
        self.ui.panel = None;
        self.renderer.cut();
        self.touch();
    }

    pub fn placing(&self) -> Option<usize> {
        match self.tool {
            Tool::Place { item, .. } => Some(item),
            _ => None,
        }
    }

    pub fn start_placing(&mut self, item: usize) {
        self.selected = None;
        // Face the camera, snapped to the room's grid.
        let f = self.view.forward;
        let yaw = ((-f.x).atan2(-f.z) / ROTATE_STEP).round() * ROTATE_STEP;
        self.tool = Tool::Place { item, yaw, tint: 0, spot: None };
        self.dirty = true;
    }

    pub fn set_place_tint(&mut self, t: usize) {
        if let Tool::Place { tint, .. } = &mut self.tool {
            *tint = t;
            self.dirty = true;
        }
    }

    pub fn start_hanging(&mut self) {
        self.cancel_tool();
        self.tool = Tool::Hang;
    }

    pub fn cancel_tool(&mut self) {
        // An item being carried goes back where it was.
        if let Some(p) = self.carrying.take() {
            self.settings.decor.placed.push(p);
            self.history.pop();
            self.touch();
        }
        self.tool = Tool::None;
        self.selected = None;
        self.dirty = true;
    }

    pub fn toggle_panel(&mut self, p: Panel) {
        self.ui.panel = if self.ui.panel == Some(p) { None } else { Some(p) };
        self.cancel_tool();
    }

    fn decorating(&self) -> bool {
        if self.first_person() {
            return matches!(self.menu, Some(crate::stations::Station::Item(_)));
        }
        self.ui.panel == Some(Panel::Decorate) && !self.ui.hidden
    }

    pub fn hint(&self) -> Option<String> {
        if let Some((t, _)) = &self.toast {
            return Some(t.clone());
        }
        match &self.tool {
            Tool::Place { item, spot, .. } => {
                let wall = ITEMS[*item].surface == Surface::Wall;
                Some(match (spot, wall) {
                    (None, true) => "Point at a wall".into(),
                    (None, false) => "Point at the floor or a tabletop".into(),
                    (Some(_), true) => "Click to hang it. Esc to stop".into(),
                    (Some(_), false) => "Click to place it, R to turn. Esc to stop".into(),
                })
            }
            Tool::Hang => Some("Click a branch to hang it, or a hung one to take it down. Esc to stop".into()),
            Tool::None if self.decorating() && self.ui.tab == DecorTab::Room && self.selected.is_none() => Some("Click anything to move or change it".into()),
            Tool::None => None,
        }
    }

    /// Screen positions of the selected item's box, for the outline.
    pub fn selection_corners(&self) -> Option<[Option<Pos2>; 8]> {
        let p = self.settings.decor.placed.get(self.highlight.or(self.selected)?)?;
        let (lo, hi) = self.lib.item_bounds(p.index()?);
        let xf = p.transform();
        Some(std::array::from_fn(|i| {
            let c = vec3(if i & 1 == 0 { lo.x } else { hi.x }, if i & 2 == 0 { lo.y } else { hi.y }, if i & 4 == 0 { lo.z } else { hi.z });
            self.project(xf.transform_point3(c))
        }))
    }

    /// Drops any message on screen.
    pub fn hush(&mut self) {
        self.toast = None;
    }

    pub fn say(&mut self, text: &str) {
        self.toast = Some((text.into(), 3.5));
    }

    /// Schedules a save shortly after the last change.
    pub fn touch(&mut self) {
        self.save_in = Some(0.8);
    }

    pub fn save_now(&mut self) {
        self.save_in = None;
        if self.persist {
            self.settings.save();
        }
    }

    pub fn has_unsaved(&self) -> bool {
        self.save_in.is_some()
    }

    fn refresh_scene(&mut self) {
        if !std::mem::take(&mut self.dirty) {
            return;
        }
        if self.lighting.fill != self.settings.decor.fill {
            self.relight();
        }
        self.blocks_dirty = true;
        let mut draws = world::instances(&self.lib, &self.settings.decor, &self.lighting, &self.sessions, &self.settings.colors);
        if let Tool::Place { item, tint, spot: Some((pos, yaw)), .. } = self.tool {
            let ghost = Decor { placed: vec![Placed { item: ITEMS[item].key.into(), pos, yaw, tint, lit: true }], ..self.settings.decor.clone() };
            // The placed items come last, so the ghost is the final entry.
            let only: Option<Draw> = world::instances(&self.lib, &ghost, &Lighting::default(), &[], &self.settings.colors).pop();
            draws.extend(only);
        }
        self.renderer.set_scene(&draws);
    }

    // -------------------------------------------------------------- cinema

    pub fn in_cinema(&self) -> bool {
        self.cinema.is_some()
    }
    pub fn start_cinema(&mut self) {
        self.cancel_tool();
        self.pinned = None;
        self.hover = None;
        self.cinema = Some(Cinema { reel: Reel::default(), fade: 0.0, since: 0.0 });
    }
    fn stop_cinema(&mut self) {
        self.cinema = None;
        self.renderer.cut();
    }
    pub fn cinema_fade(&self) -> f32 {
        self.cinema.as_ref().map_or(1.0, |c| c.fade)
    }
    pub fn cinema_hint_alpha(&self) -> f32 {
        self.cinema.as_ref().map_or(0.0, |c| (5.0 - c.since).clamp(0.0, 1.0))
    }

    /// Returns true when the picture jumps to an unrelated viewpoint.
    fn update_view(&mut self, dt: f32) -> bool {
        self.camera.aperture = if self.settings.soft_focus { 0.010 } else { 0.0 };
        self.camera.update(dt);
        if let Some(c) = &mut self.cinema {
            let f = c.reel.step(dt);
            c.fade = f.fade;
            c.since += dt;
            self.view = f.view;
            return f.cut;
        }
        self.view = if self.settings.mode == Mode::First { self.player.view(first::FOV) } else { self.camera.view() };
        false
    }

    // --------------------------------------------------------------- input

    fn ray(&self, p: Pos2) -> Ray {
        let (right, up) = self.view.axes();
        let ty = (self.view.fov * 0.5).tan();
        let tx = ty * self.points.x / self.points.y;
        let x = p.x / self.points.x * 2.0 - 1.0;
        let y = 1.0 - p.y / self.points.y * 2.0;
        Ray { origin: self.view.pos, dir: (self.view.forward + right * x * tx + up * y * ty).normalize() }
    }

    fn project(&self, p: Vec3) -> Option<Pos2> {
        let c = self.view.matrix(self.points.x / self.points.y, Vec2::ZERO) * p.extend(1.0);
        (c.w > NEAR).then(|| Pos2::new((c.x / c.w * 0.5 + 0.5) * self.points.x, (0.5 - c.y / c.w * 0.5) * self.points.y))
    }

    fn interact(&mut self, ctx: &Context, dt: f32) {
        self.keys(ctx, dt);
        if self.cinema.is_some() {
            return;
        }
        if self.first_person() {
            self.first_person_input(ctx, dt);
            return;
        }
        let busy = ctx.is_pointer_over_egui() || ctx.egui_is_using_pointer();
        let (pos, delta, pressed, released, clicked, double, moved, primary, secondary, shift) = ctx.input(|i| {
            let p = &i.pointer;
            (
                p.hover_pos(),
                p.delta(),
                p.primary_pressed(),
                p.primary_released(),
                p.primary_clicked(),
                p.button_double_clicked(egui::PointerButton::Primary),
                p.delta() != egui::Vec2::ZERO,
                p.primary_down(),
                p.secondary_down() || p.middle_down(),
                i.modifiers.shift,
            )
        });
        let delta = vec2(delta.x, delta.y);
        if released {
            if let Some((i, _)) = self.drag.take()
                && self.dragged
            {
                self.selected = Some(i);
                self.touch();
            }
            self.dragged = false;
        }
        if busy {
            self.hover = None;
            return;
        }
        let (scroll, pinch) = ctx.input(|i| (i.smooth_scroll_delta().y, i.zoom_delta()));
        if scroll != 0.0 || pinch != 1.0 {
            self.camera.zoom(scroll * 0.02 + pinch.ln() * 8.0);
        }
        let Some(pos) = pos else {
            self.hover = None;
            return;
        };
        let ray = self.ray(pos);

        if self.drag.is_some() {
            if moved {
                self.drag_item(ray);
            }
            return;
        }
        if (primary || secondary) && moved && !pressed {
            self.hover = None;
            if secondary || shift { self.camera.pan(delta) } else { self.camera.orbit(delta) }
            return;
        }

        match self.tool {
            Tool::Place { item, yaw, .. } => {
                let next = world::drop_spot(&self.lib, &self.settings.decor, item, yaw, ray, None);
                if let Tool::Place { spot, .. } = &mut self.tool
                    && *spot != next
                {
                    *spot = next;
                    self.dirty = true;
                }
                if clicked {
                    self.place(shift);
                }
            }
            Tool::Hang if clicked => self.hang(ray),
            Tool::Hang => {}
            Tool::None if self.decorating() => {
                if pressed {
                    let hit = world::pick_surface(&self.lib, &self.settings.decor, ray, None);
                    self.selected = hit.and_then(|h| h.placed);
                    if let (Some(i), Some(h)) = (self.selected, hit) {
                        let offset = self.settings.decor.placed[i].pos - h.pos;
                        self.drag = Some((i, offset));
                    }
                }
            }
            Tool::None => {
                if !primary && !secondary {
                    self.hover = world::pick_session(&self.lib, &self.lighting, ray);
                }
                if double && self.hover.is_none() {
                    if let Some(h) = world::pick_surface(&self.lib, &self.settings.decor, ray, None) {
                        self.camera.focus_on(h.pos, (h.distance * 0.55).clamp(0.8, 2.6));
                    }
                } else if clicked {
                    // Clicking a light keeps its card open; clicking away closes it.
                    let hit = world::pick_session(&self.lib, &self.lighting, ray);
                    self.pinned = hit.and_then(|i| Some(self.sessions.get(i)?.id.clone()));
                }
            }
        }
        if let Some(i) = self.hover {
            if i >= self.sessions.len() {
                self.hover = None;
            } else {
                ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
            }
        }
    }

    fn drag_item(&mut self, ray: Ray) {
        let Some((i, offset)) = self.drag else { return };
        let Some(p) = self.settings.decor.placed.get(i).cloned() else { return };
        let Some(item) = p.index() else { return };
        // Keep hold of the spot that was grabbed, not the item's origin.
        let held = match ITEMS[item].surface {
            Surface::Wall => Ray { origin: ray.origin, dir: ray.dir },
            _ => Ray { origin: ray.origin + vec3(offset.x, 0.0, offset.z), dir: ray.dir },
        };
        if let Some((pos, yaw)) = world::drop_spot(&self.lib, &self.settings.decor, item, p.yaw, held, Some(i))
            && (pos, yaw) != (p.pos, p.yaw)
        {
            if !self.dragged {
                self.checkpoint();
                self.dragged = true;
            }
            let p = &mut self.settings.decor.placed[i];
            (p.pos, p.yaw) = (pos, yaw);
            self.dirty = true;
        }
    }

    fn place(&mut self, again: bool) {
        let Tool::Place { item, tint, spot: Some((pos, yaw)), .. } = self.tool else { return };
        self.change(|d| d.placed.push(Placed { item: ITEMS[item].key.into(), pos, yaw, tint, lit: true }));
        self.carrying = None;
        if !again {
            self.tool = Tool::None;
            self.selected = Some(self.settings.decor.placed.len() - 1);
        }
    }

    fn hang(&mut self, ray: Ray) {
        let Some(tip) = world::pick_tip(&self.lib, ray) else { return };
        let (kind, color) = (self.ui.ornament, self.ui.ornament_color);
        self.change(|d| {
            let before = d.hung.len();
            d.hung.retain(|h| h.tip != tip);
            if d.hung.len() == before {
                d.hung.push(Hung { kind, color, tip });
            }
        });
    }

    fn keys(&mut self, ctx: &Context, dt: f32) {
        if ctx.egui_wants_keyboard_input() {
            return;
        }
        let hit = |k: Key| ctx.input(|i| i.key_pressed(k) && !i.modifiers.command);
        if ctx.input(|i| i.modifiers.command && i.key_pressed(Key::Q)) {
            self.quit = true;
        }
        if self.cinema.is_some() {
            if hit(Key::Escape) || hit(Key::C) {
                self.stop_cinema();
            } else if hit(Key::ArrowRight) || hit(Key::Space) {
                if let Some(c) = &mut self.cinema {
                    c.reel.skip();
                }
            }
            return;
        }
        if ctx.input(|i| i.modifiers.command && i.key_pressed(Key::Z)) {
            self.undo();
        }
        if hit(Key::Escape) {
            self.escape();
        }
        if hit(Key::V) {
            self.set_mode(if self.settings.mode == Mode::First { Mode::Free } else { Mode::First });
        }
        if hit(Key::C) {
            self.start_cinema();
        }
        if hit(Key::H) {
            self.ui.hidden = !self.ui.hidden;
            self.cancel_tool();
        }
        if hit(Key::F) && !self.first_person() {
            self.settings.env.fire = !self.settings.env.fire;
            self.touch();
        }
        if hit(Key::M) {
            self.settings.sound = !self.settings.sound;
            self.touch();
        }
        if hit(Key::Delete) || hit(Key::Backspace) {
            self.remove_selected();
        }
        if hit(Key::R) {
            let by = if ctx.input(|i| i.modifiers.shift) { -ROTATE_STEP } else { ROTATE_STEP };
            if let Tool::Place { yaw, .. } = &mut self.tool {
                *yaw += by;
            } else if self.selected.and_then(|i| self.settings.decor.placed.get(i)?.index()).is_some_and(|i| ITEMS[i].surface != Surface::Wall) {
                self.edit_selected(|p| p.yaw += by);
            }
        }
        if self.first_person() {
            return;
        }
        let axis = |pos: [Key; 2], neg: [Key; 2]| {
            ctx.input(|i| {
                let down = |k: [Key; 2]| k.iter().any(|k| i.key_down(*k)) as i32 as f32;
                if i.modifiers.command { 0.0 } else { down(pos) - down(neg) }
            })
        };
        let dir = vec3(
            axis([Key::D, Key::ArrowRight], [Key::A, Key::ArrowLeft]),
            axis([Key::E, Key::PageUp], [Key::Q, Key::PageDown]),
            axis([Key::W, Key::ArrowUp], [Key::S, Key::ArrowDown]),
        );
        self.camera.walk(dir, dt);
    }
}

/// Where to open a session.
#[derive(Clone, Copy, Debug)]
pub enum Where {
    Orca,
    Terminal,
    Claude,
}

pub struct Drawn {
    pub platform: egui::PlatformOutput,
    /// Uploads that must be submitted before the frame's own commands.
    pub commands: Vec<wgpu::CommandBuffer>,
}

/// Picks a render resolution that the GPU can sustain.
struct PixelBudget {
    /// Millions of pixels.
    budget: f32,
    ceiling: f32,
    slow: f32,
    calm: f32,
}

impl PixelBudget {
    fn new() -> Self {
        Self { budget: 2.1, ceiling: 4.2, slow: 1.0 / 60.0, calm: 0.0 }
    }

    fn fit(&self, size: [u32; 2], q: Quality) -> [u32; 2] {
        let want = match q {
            Quality::Auto => self.budget,
            Quality::Low => 1.0,
            Quality::High => 4.2,
        };
        let have = (size[0] as f32 * size[1] as f32) * 1e-6;
        let k = (want / have.max(0.01)).sqrt().min(1.0);
        // Even sizes keep the half-resolution passes aligned.
        size.map(|v| (((v as f32 * k) as u32) & !1).max(64))
    }

    fn measure(&mut self, dt: f32, q: Quality) {
        // Hitches from launching or resizing say nothing about the steady state.
        if q != Quality::Auto || dt <= 0.0 || dt > 0.08 {
            return;
        }
        self.slow += (dt - self.slow) * 0.04;
        self.calm += dt;
        if self.slow > 0.0195 && self.calm > 1.5 {
            self.ceiling = self.budget * 0.97;
            self.budget = (self.budget * 0.85).max(0.8);
            self.calm = 0.0;
        } else if self.slow < 0.0175 && self.calm > 5.0 && self.budget * 1.12 < self.ceiling {
            self.budget *= 1.12;
            self.calm = 0.0;
        }
    }
}

/// Where the pointer must go to touch a session's ornament. For screenshots.
pub fn pointer_for_session(core: &Core, session: usize) -> Option<Pos2> {
    core.project(world::session_anchor(&core.lib, &core.lighting, session)?)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Drives the real app, off screen, with made-up pointer and key events.
    struct Rig {
        core: Core,
        out: wgpu::TextureView,
        clock: f64,
    }

    const SIZE: [u32; 2] = [1280, 800];

    impl Rig {
        /// None when this machine has no GPU that can trace rays.
        fn new() -> Option<Self> {
            Self::with(Mode::Free)
        }

        fn with(mode: Mode) -> Option<Self> {
            let instance = wgpu::Instance::default();
            let adapter = pollster::block_on(instance.request_adapter(&Default::default())).ok()?;
            let (dev, queue) = pollster::block_on(render::device(&adapter)).ok()?;
            let out = render::output_texture(&dev, SIZE[0], SIZE[1]).create_view(&Default::default());
            let settings = Settings { demo: true, mode, ..Default::default() };
            let core = Core::new(dev, queue, Options { settings, watcher: None, audio: false, persist: false, size: SIZE });
            let mut rig = Self { core, out, clock: 0.0 };
            rig.step(vec![]);
            rig.step(vec![]);
            Some(rig)
        }
        fn step(&mut self, events: Vec<egui::Event>) {
            self.clock += 1.0 / 60.0;
            let rect = egui::Rect::from_min_size(Pos2::ZERO, egui::vec2(SIZE[0] as f32, SIZE[1] as f32));
            let mut raw = RawInput { screen_rect: Some(rect), time: Some(self.clock), focused: true, events, ..Default::default() };
            raw.viewports.entry(egui::ViewportId::ROOT).or_default().native_pixels_per_point = Some(1.0);
            let mut enc = self.core.renderer.dev.create_command_encoder(&Default::default());
            let d = self.core.frame(raw, 1.0 / 60.0, SIZE, &mut enc, &self.out);
            self.core.renderer.queue.submit(d.commands.into_iter().chain([enc.finish()]));
        }
        fn button(&mut self, pos: Pos2, pressed: bool) {
            self.step(vec![egui::Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed, modifiers: Default::default() }]);
        }
        fn point(&mut self, p: Pos2) {
            self.step(vec![egui::Event::PointerMoved(p)]);
            self.step(vec![]);
        }
        fn click(&mut self, p: Pos2) {
            self.point(p);
            self.button(p, true);
            self.button(p, false);
            // Leave the double-click window.
            self.clock += 1.0;
            self.step(vec![]);
        }
        /// Holds a key for `seconds`, one frame at a time.
        fn hold(&mut self, key: Key, seconds: f32) {
            let press = |pressed| egui::Event::Key { key, physical_key: None, pressed, repeat: false, modifiers: Default::default() };
            self.step(vec![press(true)]);
            for _ in 0..(seconds * 60.0) as usize {
                self.step(vec![press(true)]);
            }
            self.step(vec![press(false)]);
            self.step(vec![]);
        }
        /// Stands in first person at `feet`, looking at `at`, ready to play.
        fn stand(&mut self, feet: Vec3, at: Vec3) {
            self.core.player = crate::player::Player::at(feet, at);
            self.core.captured = true;
            for _ in 0..12 {
                self.step(vec![]);
            }
        }
        fn key(&mut self, key: Key, command: bool) {
            let modifiers = if command { egui::Modifiers::COMMAND } else { Default::default() };
            let press = |pressed| egui::Event::Key { key, physical_key: None, pressed, repeat: false, modifiers };
            self.step(vec![egui::Event::ModifiersChanged(modifiers), press(true)]);
            self.step(vec![press(false), egui::Event::ModifiersChanged(Default::default())]);
        }
        fn at(&self, world: Vec3) -> Pos2 {
            self.core.project(world).expect("in front of the camera")
        }
        fn placed(&self) -> &[Placed] {
            &self.core.settings.decor.placed
        }
    }

    #[test]
    fn decorating_by_hand() {
        let Some(mut t) = Rig::new() else { return };
        let before = t.placed().to_vec();
        t.core.ui.panel = Some(Panel::Decorate);

        // Place a stool on bare floor.
        let stool = crate::scene::catalog::find("stool").unwrap();
        t.core.start_placing(stool);
        let spot = vec3(1.7, 0.0, -0.1);
        let at = t.at(spot);
        t.click(at);
        assert_eq!(t.placed().len(), before.len() + 1);
        let p = t.placed().last().unwrap().clone();
        assert!(p.pos.distance(spot) < 0.1 && p.pos.y == 0.0, "landed at {}", p.pos);
        assert_eq!(t.core.selected, Some(before.len()), "a new item starts selected");

        // Turn it, drag it, undo both, then delete.
        t.key(Key::R, false);
        assert!((t.placed().last().unwrap().yaw - p.yaw - ROTATE_STEP).abs() < 1e-4);
        let (from, to) = (t.at(vec3(1.7, 0.40, -0.1)), t.at(vec3(1.2, 0.40, 0.2)));
        t.point(from);
        t.button(from, true);
        t.point(to);
        t.button(to, false);
        let moved = t.placed().last().unwrap().pos;
        assert!(moved.distance(p.pos) > 0.2 && moved.y == 0.0, "dragged to {moved}");
        t.key(Key::Z, true);
        assert!(t.placed().last().unwrap().pos.distance(p.pos) < 1e-4);
        t.key(Key::Z, true);
        t.key(Key::Z, true);
        assert_eq!(t.placed(), before);

        // Small things land on top of furniture.
        let mug = crate::scene::catalog::find("cocoa").unwrap();
        t.core.start_placing(mug);
        let table = t.at(vec3(-1.0, 0.421, 0.32));
        t.click(table);
        let y = t.placed().last().unwrap().pos.y;
        assert!(y > 0.35 && y < 0.8, "rests at {y}");
        t.key(Key::Delete, false);
        assert_eq!(t.placed(), before);
    }

    #[test]
    fn hovering_and_opening_a_session() {
        let Some(mut t) = Rig::new() else { return };
        let waiting = t.core.sessions.iter().position(|s| s.state == State::Waiting).unwrap();
        let p = pointer_for_session(&t.core, waiting).unwrap();
        t.point(p);
        assert!(t.core.hover.is_some(), "something on the tree is under the pointer");
        let ctx = t.core.egui().clone();
        assert!(matches!(t.core.popup_anchor(&ctx), Some((_, _, false))));
        let hovered = t.core.hover.unwrap();
        t.click(p);
        assert_eq!(t.core.pinned_index(), Some(hovered));
        t.key(Key::Escape, false);
        assert_eq!(t.core.pinned, None);
    }

    #[test]
    fn hanging_an_ornament_and_taking_it_down() {
        let Some(mut t) = Rig::new() else { return };
        t.core.ui.panel = Some(Panel::Decorate);
        t.core.ui.tab = DecorTab::Tree;
        t.core.start_hanging();
        let tip = t.core.lib.hang_order[30];
        let p = t.at(crate::scene::tree::TREE_POS + t.core.lib.tree.tips[tip].pos);
        t.click(p);
        assert_eq!(t.core.settings.decor.hung.len(), 1);
        t.click(p);
        assert!(t.core.settings.decor.hung.is_empty());
    }

    #[test]
    fn keys_for_cinema_fire_and_sound() {
        let Some(mut t) = Rig::new() else { return };
        t.key(Key::C, false);
        assert!(t.core.in_cinema());
        t.key(Key::ArrowRight, false);
        t.key(Key::Escape, false);
        assert!(!t.core.in_cinema());
        let (fire, sound) = (t.core.settings.env.fire, t.core.settings.sound);
        t.key(Key::F, false);
        t.key(Key::M, false);
        assert!(t.core.settings.env.fire != fire && t.core.settings.sound != sound);
    }

    #[test]
    fn first_person_walks_up_and_uses_things() {
        use crate::stations::Station;
        let Some(mut t) = Rig::with(Mode::First) else { return };
        assert!(!t.core.wants_capture(), "the pointer is only taken after a click");
        let centre = Pos2::new(SIZE[0] as f32 / 2.0, SIZE[1] as f32 / 2.0);
        t.click(centre);
        assert!(t.core.wants_capture());

        // Walking forward moves the player and stops short of the wall.
        let start = t.core.player.pos;
        t.hold(Key::W, 1.0);
        assert!(t.core.player.pos.distance(start) > 0.8);

        // At the hearth: tap E for the fire, hold E for its menu.
        t.stand(vec3(-1.5, 0.0, -1.2), vec3(-1.5, 0.75, -2.8));
        assert_eq!(t.core.prompt().map(|p| p.0), Some(Station::Fire));
        let lit = t.core.settings.env.fire;
        t.hold(Key::E, 0.05);
        assert_ne!(t.core.settings.env.fire, lit, "a tap lights or puts out the fire");
        t.hold(Key::E, 0.6);
        assert_eq!(t.core.menu(), Some(Station::Fire));
        assert!(!t.core.wants_capture(), "menus give the pointer back");
        t.key(Key::Escape, false);
        assert_eq!(t.core.menu(), None);
        assert!(t.core.wants_capture());

        // Esc shows the menu with Quit, and hides it again.
        t.key(Key::Escape, false);
        assert!(t.core.dock && !t.core.wants_capture());
        t.key(Key::Escape, false);
        assert!(!t.core.dock && t.core.wants_capture());

        // A lamp switches with a tap.
        let lamp = t.core.settings.decor.placed.iter().position(|p| p.item == "floor-lamp").unwrap();
        t.stand(vec3(-2.3, 0.0, 2.35), vec3(-3.22, 1.45, 1.95));
        assert_eq!(t.core.prompt().map(|p| p.0), Some(Station::Item(lamp)));
        t.hold(Key::E, 0.05);
        assert!(!t.core.settings.decor.placed[lamp].lit);
    }

    #[test]
    fn glasses_come_off_with_q() {
        let Some(mut t) = Rig::with(Mode::First) else { return };
        t.core.captured = true;
        t.key(Key::Q, false);
        for _ in 0..40 {
            t.step(vec![]);
        }
        let (held, eye) = t.core.held();
        assert!(eye.is_some(), "the world blurs");
        assert_eq!(held.len(), 2, "hand and glasses are in view while they come off");
        for _ in 0..60 {
            t.step(vec![]);
        }
        assert!(t.core.held().0.is_empty(), "then they are put away: {:?} {}", t.core.player.glasses, t.core.player.glasses_t);
        t.key(Key::Q, false);
        for _ in 0..100 {
            t.step(vec![]);
        }
        assert!(t.core.held().1.is_none(), "back on, the world is sharp");
    }

    #[test]
    fn carrying_an_item_and_changing_your_mind_puts_it_back() {
        let Some(mut t) = Rig::with(Mode::First) else { return };
        let before = t.core.settings.decor.placed.clone();
        let stool_like = before.iter().position(|p| p.item == "rocker").unwrap();
        t.core.captured = true;
        t.core.start_moving(stool_like);
        assert_eq!(t.core.settings.decor.placed.len(), before.len() - 1);
        t.key(Key::Escape, false);
        let mut after = t.core.settings.decor.placed.clone();
        after.sort_by(|a, b| a.item.cmp(&b.item).then(a.pos.x.total_cmp(&b.pos.x)));
        let mut expect = before.clone();
        expect.sort_by(|a, b| a.item.cmp(&b.item).then(a.pos.x.total_cmp(&b.pos.x)));
        assert_eq!(after, expect);
    }

    #[test]
    fn auto_quality_backs_off_and_settles() {
        let mut b = PixelBudget::new();
        // A GPU that needs 9 ms per megapixel can manage about 1.8.
        for _ in 0..6000 {
            let need = b.budget * 0.009;
            b.measure(if need > 1.0 / 60.0 { need.max(1.0 / 50.0) } else { 1.0 / 60.0 }, Quality::Auto);
        }
        assert!(b.budget > 1.2 && b.budget < 1.95, "settled at {}", b.budget);
        let settled = b.budget;
        for _ in 0..3000 {
            b.measure(1.0 / 60.0, Quality::Auto);
        }
        assert!((b.budget / settled) < 1.2, "should not oscillate");
    }

    #[test]
    fn render_size_never_exceeds_the_window() {
        let b = PixelBudget::new();
        assert_eq!(b.fit([800, 600], Quality::Auto), [800, 600]);
        let [w, h] = b.fit([3456, 2160], Quality::Auto);
        assert!(w * h <= 2_110_000 && (w as f32 / h as f32 - 1.6).abs() < 0.01);
    }
}
