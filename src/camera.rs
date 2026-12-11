//! Orbiting camera that stays inside the cabin.

use crate::{render::types::View, scene::{room, tree::{self, TREE_POS}}};
use glam::{Vec2, Vec3, vec3};
use std::f32::consts::{FRAC_PI_2, PI};

/// Closest the lens may come to a wall. Logs bulge inwards by a few
/// centimetres and the near plane sits 3 cm ahead of the lens.
const MARGIN: f32 = 0.24;

#[derive(Clone, Debug)]
pub struct Camera {
    target: Pose,
    now: Pose,
    pub aperture: f32,
}

#[derive(Clone, Copy, Debug)]
struct Pose {
    pivot: Vec3,
    yaw: f32,
    pitch: f32,
    distance: f32,
    fov: f32,
}

impl Pose {
    fn forward(&self) -> Vec3 {
        let (sy, cy) = self.yaw.sin_cos();
        let (sp, cp) = self.pitch.sin_cos();
        vec3(sy * cp, sp, -cy * cp)
    }
    fn eye(&self) -> Vec3 {
        self.pivot - self.forward() * self.distance
    }
}

impl Default for Camera {
    fn default() -> Self {
        Self::looking(vec3(-0.35, 1.45, 2.6), vec3(-0.22, 1.15, -1.8), 60.0)
    }
}

impl Camera {
    pub fn looking(eye: Vec3, at: Vec3, fov_degrees: f32) -> Self {
        let d = at - eye;
        let p = Pose {
            pivot: at,
            yaw: d.x.atan2(-d.z),
            pitch: (d.y / d.length()).asin(),
            distance: d.length(),
            fov: fov_degrees.to_radians(),
        };
        Self { target: p, now: p, aperture: 0.0 }
    }

    pub fn orbit(&mut self, delta: Vec2) {
        self.target.yaw -= delta.x * 0.0042;
        self.target.pitch = (self.target.pitch - delta.y * 0.0036).clamp(-1.35, 1.25);
    }

    /// Slides the view sideways, keeping what is under the cursor roughly there.
    pub fn pan(&mut self, delta: Vec2) {
        let f = self.target.forward();
        let right = f.cross(Vec3::Y).normalize_or(Vec3::X);
        let up = right.cross(f);
        let k = self.target.distance.max(0.6) * 0.0013;
        self.shift((-right * delta.x + up * delta.y) * k);
    }

    pub fn zoom(&mut self, amount: f32) {
        let d = self.target.distance * (-amount * 0.12).exp();
        // Zooming past the pivot carries it along, so you never get stuck.
        if d < 0.35 {
            let f = self.target.forward();
            self.shift(f * (0.35 - d));
        }
        self.target.distance = d.clamp(0.35, 6.5);
    }

    /// Walks with the keyboard; `x` strafes, `y` rises, `z` goes forward.
    pub fn walk(&mut self, dir: Vec3, dt: f32) {
        if dir == Vec3::ZERO {
            return;
        }
        let f = self.target.forward();
        let flat = vec3(f.x, 0.0, f.z).normalize_or(Vec3::NEG_Z);
        let right = flat.cross(Vec3::Y);
        self.shift((right * dir.x + Vec3::Y * dir.y + flat * dir.z).normalize() * dt * 1.7);
    }

    fn shift(&mut self, by: Vec3) {
        // Move the eye as far as the room allows, and the pivot with it.
        let eye = self.target.eye();
        let moved = confine(eye + by) - eye;
        self.target.pivot = confine_pivot(self.target.pivot + moved);
    }

    pub fn focus_on(&mut self, point: Vec3, distance: f32) {
        // Approach from the side the point faces, not through the tree.
        let out = point - vec3(TREE_POS.x, point.y, TREE_POS.z);
        let near_tree = out.length() < tree::MAX_RADIUS + 0.1;
        let dir = if near_tree { -(out.normalize_or(Vec3::Z) + vec3(0.0, 0.12, 0.0)).normalize() } else { self.target.forward() };
        let yaw = dir.x.atan2(-dir.z);
        // Turn the short way round.
        self.target.yaw += (yaw - self.target.yaw + PI).rem_euclid(2.0 * PI) - PI;
        self.target.pitch = dir.y.asin().clamp(-1.0, 1.0);
        self.target.pivot = point;
        self.target.distance = distance;
    }

    pub fn update(&mut self, dt: f32) {
        let k = 1.0 - (-dt * 9.0).exp();
        let (a, b) = (&mut self.now, &self.target);
        a.pivot = a.pivot.lerp(b.pivot, k);
        a.yaw += (b.yaw - a.yaw) * k;
        a.pitch += (b.pitch - a.pitch) * k;
        a.distance += (b.distance - a.distance) * k;
        a.fov += (b.fov - a.fov) * k;
    }

    pub fn view(&self) -> View {
        let forward = self.now.forward();
        // Walls shorten the boom instead of stopping the orbit.
        let pivot = confine(self.now.pivot);
        let reach = room_reach(pivot, -forward).min(self.now.distance);
        let pos = confine(pivot - forward * reach);
        View { pos, forward, fov: self.now.fov, focus: (self.now.pivot - pos).dot(forward).max(0.3), aperture: self.aperture }
    }
}

fn bounds() -> (Vec3, Vec3) {
    (
        vec3(-room::HALF_X + MARGIN, 0.12, -room::HALF_Z + MARGIN),
        vec3(room::HALF_X - MARGIN, room::BEAM_BOTTOM - 0.10, room::HALF_Z - MARGIN),
    )
}

/// Distance from `p` along `d` to the edge of the space the camera may use.
fn room_reach(p: Vec3, d: Vec3) -> f32 {
    let (lo, hi) = bounds();
    let t = |p: f32, d: f32, lo: f32, hi: f32| {
        if d > 1e-5 { (hi - p) / d } else if d < -1e-5 { (lo - p) / d } else { f32::MAX }
    };
    t(p.x, d.x, lo.x, hi.x).min(t(p.y, d.y, lo.y, hi.y)).min(t(p.z, d.z, lo.z, hi.z)).max(0.0)
}

/// Nearest point the camera may occupy: inside the walls, out of the chimney
/// and clear of the trunk.
pub fn confine(p: Vec3) -> Vec3 {
    let (lo, hi) = bounds();
    let mut p = if p.is_finite() { p.clamp(lo, hi) } else { vec3(0.0, 1.4, 1.5) };
    // The hearth can be stepped over; the chimney breast runs to the ceiling.
    let blocks = [
        (room::HEARTH_HALF + 0.08, room::HEARTH_FRONT + 0.08, room::HEARTH_TOP + 0.10),
        (room::MANTEL_HALF + 0.12, room::MANTEL_FRONT + 0.12, f32::INFINITY),
    ];
    for (half, front, top) in blocks {
        let dx = p.x - room::FIRE_X;
        if dx.abs() < half && p.z < front && p.y < top {
            // Leave by the nearest face.
            let (out_z, out_x, out_y) = (front - p.z, half - dx.abs(), top - p.y);
            if out_y < out_z && out_y < out_x {
                p.y = top;
            } else if out_z <= out_x {
                p.z = front;
            } else {
                p.x = room::FIRE_X + half * if dx < 0.0 { -1.0 } else { 1.0 };
            }
        }
    }
    let flat = vec3(p.x - TREE_POS.x, 0.0, p.z - TREE_POS.z);
    let keep = tree::radius_at(p.y) * 0.75 + 0.10;
    if p.y < tree::CROWN_Y + 0.25 && flat.length() < keep {
        let out = flat.normalize_or(Vec3::Z) * keep;
        p.x = TREE_POS.x + out.x;
        p.z = TREE_POS.z + out.z;
    }
    p.clamp(lo, hi)
}

fn confine_pivot(p: Vec3) -> Vec3 {
    p.clamp(vec3(-room::HALF_X, 0.05, -room::HALF_Z), vec3(room::HALF_X, room::HEIGHT, room::HALF_Z))
}

// ---------------------------------------------------------------- cinema

struct Shot {
    seconds: f32,
    eye: [Vec3; 2],
    look: [Vec3; 2],
    fov: [f32; 2],
    /// Focus distance is measured to these points, so a rack focus is just two
    /// different ones.
    focus: [Vec3; 2],
    aperture: f32,
    /// Share of the shot spent before the focus starts to move.
    hold: f32,
}

const T: Vec3 = TREE_POS;
const fn v(x: f32, y: f32, z: f32) -> Vec3 {
    vec3(x, y, z)
}
const fn at_tree(x: f32, y: f32, z: f32) -> Vec3 {
    vec3(T.x + x, y, T.z + z)
}

/// The reel. Apertures are artistic: higher is blurrier.
const REEL: &[Shot] = &[
    // Cocoa in the foreground, then the tree comes into focus.
    Shot { seconds: 11.0, eye: [v(-1.35, 0.62, 1.42), v(-1.22, 0.66, 1.30)], look: [v(-0.35, 0.72, -0.4), v(-0.1, 0.85, -0.6)], fov: [34.0, 32.0], focus: [v(-0.86, 0.46, 0.45), at_tree(-0.2, 1.0, 0.7)], aperture: 0.034, hold: 0.45 },
    // Slide past the ornaments at arm's length.
    Shot { seconds: 12.0, eye: [at_tree(-1.05, 1.05, 1.30), at_tree(-0.35, 1.18, 1.46)], look: [at_tree(-0.42, 1.05, 0.40), at_tree(0.15, 1.16, 0.40)], fov: [26.0, 26.0], focus: [at_tree(-0.40, 1.05, 0.55), at_tree(0.10, 1.16, 0.60)], aperture: 0.042, hold: 0.0 },
    // Crane from the presents to the star.
    Shot { seconds: 15.0, eye: [at_tree(-0.75, 0.42, 1.95), at_tree(-0.95, 2.05, 1.75)], look: [at_tree(0.0, 0.40, 0.1), at_tree(0.0, 2.28, 0.0)], fov: [40.0, 34.0], focus: [at_tree(-0.1, 0.4, 0.8), at_tree(0.0, 2.4, 0.0)], aperture: 0.016, hold: 0.1 },
    // The fire, with the tree as a field of bokeh, then the other way round.
    Shot { seconds: 12.0, eye: [v(-2.55, 0.92, -0.55), v(-2.38, 0.95, -0.42)], look: [v(-0.6, 0.86, -1.75), v(-0.45, 0.92, -1.75)], fov: [40.0, 37.0], focus: [v(-0.42, 0.45, -2.12), at_tree(-0.6, 1.1, 0.2)], aperture: 0.040, hold: 0.5 },
    // Slow arc around the tree.
    Shot { seconds: 16.0, eye: [at_tree(-1.75, 1.25, 1.75), at_tree(1.35, 1.40, 2.30)], look: [at_tree(0.0, 1.22, 0.0), at_tree(0.0, 1.28, 0.0)], fov: [46.0, 46.0], focus: [at_tree(-0.4, 1.2, 0.5), at_tree(0.3, 1.2, 0.6)], aperture: 0.012, hold: 0.0 },
    // Snowfall beyond soft lights.
    Shot { seconds: 12.0, eye: [at_tree(-0.30, 1.42, 1.60), at_tree(-0.05, 1.46, 1.55)], look: [v(2.2, 1.50, -3.0), v(2.45, 1.52, -3.0)], fov: [36.0, 34.0], focus: [v(2.42, 1.5, -3.0), v(2.42, 1.5, -3.0)], aperture: 0.030, hold: 0.0 },
    // Zoom on the star from across the room.
    Shot { seconds: 11.0, eye: [v(-1.6, 1.15, 2.2), v(-1.5, 1.22, 2.1)], look: [at_tree(0.0, 1.35, 0.0), at_tree(0.0, 2.15, 0.0)], fov: [44.0, 15.0], focus: [at_tree(-0.2, 1.4, 0.5), at_tree(0.0, 2.3, 0.0)], aperture: 0.014, hold: 0.0 },
    // Stockings and candlelight along the mantel.
    Shot { seconds: 11.0, eye: [v(-2.75, 1.78, -1.15), v(-1.75, 1.74, -1.05)], look: [v(-1.5, 1.60, -2.28), v(-0.9, 1.62, -2.26)], fov: [34.0, 34.0], focus: [v(-1.92, 1.72, -2.28), v(-1.1, 1.72, -2.28)], aperture: 0.034, hold: 0.0 },
    // Everything is a blur, then it isn't.
    Shot { seconds: 11.0, eye: [at_tree(-1.3, 1.3, 2.6), at_tree(-1.2, 1.3, 2.35)], look: [at_tree(0.0, 1.25, 0.0), at_tree(0.0, 1.25, 0.0)], fov: [38.0, 36.0], focus: [at_tree(-1.25, 1.3, 2.10), at_tree(-0.3, 1.25, 0.55)], aperture: 0.034, hold: 0.28 },
    // Pull back to the whole room.
    Shot { seconds: 14.0, eye: [at_tree(-0.8, 1.30, 1.7), v(-0.5, 1.55, 2.65)], look: [at_tree(-0.1, 1.2, 0.0), v(-0.3, 1.12, -1.8)], fov: [42.0, 62.0], focus: [at_tree(-0.2, 1.2, 0.6), at_tree(-0.2, 1.2, 0.5)], aperture: 0.010, hold: 0.0 },
];

/// Stretches every shot, so the camera moves slower and each one lingers.
const LINGER: f32 = 1.6;
/// Seconds spent fading in and out of black at each cut.
const DIP: f32 = 1.0;

/// Plays the reel in a loop, dipping to black between shots.
#[derive(Default, Clone, Debug)]
pub struct Reel {
    shot: usize,
    t: f32,
}

pub struct ReelFrame {
    pub view: View,
    /// 0 is black.
    pub fade: f32,
    /// True on the first frame of a shot.
    pub cut: bool,
}

impl Reel {
    pub fn skip(&mut self) {
        self.shot = (self.shot + 1) % REEL.len();
        self.t = 0.0;
    }

    pub fn step(&mut self, dt: f32) -> ReelFrame {
        let cut = self.t == 0.0;
        self.t += dt.max(1e-4);
        let s = &REEL[self.shot];
        let len = s.len();
        let frame = ReelFrame { view: s.at(self.t / len), fade: (self.t / DIP).min((len - self.t) / DIP).clamp(0.0, 1.0), cut };
        if self.t >= len {
            self.skip();
        }
        frame
    }
}

impl Shot {
    fn len(&self) -> f32 {
        self.seconds * LINGER
    }

    fn at(&self, t: f32) -> View {
        let t = t.clamp(0.0, 1.0);
        // Nearly constant speed with soft ends, like a motorised slider.
        let e = t + (0.5 - 0.5 * (t * PI).cos() - t) * 0.6;
        let eye = confine(self.eye[0].lerp(self.eye[1], e));
        let look = self.look[0].lerp(self.look[1], e);
        let f = ((t - self.hold) / (1.0 - self.hold) / if self.hold > 0.0 { 0.55 } else { 1.0 }).clamp(0.0, 1.0);
        let f = if self.hold > 0.0 { f * f * (3.0 - 2.0 * f) } else { e };
        let focus = self.focus[0].lerp(self.focus[1], f);
        let forward = (look - eye).normalize();
        let fov = (self.fov[0] + (self.fov[1] - self.fov[0]) * (0.5 - 0.5 * (t * PI).cos())).to_radians();
        View { pos: eye, forward, fov, focus: (focus - eye).dot(forward).max(0.15), aperture: self.aperture * (36f32.to_radians() / fov).min(2.0) }
    }
}

/// A frame from the middle of the reel, for `--shot --reel`.
pub fn reel_still(shot: usize, t: f32) -> View {
    REEL[shot % REEL.len()].at(t)
}

const _: () = assert!(FRAC_PI_2 > 1.35, "pitch limits stay short of the poles");

#[cfg(test)]
mod tests {
    use super::*;
    use crate::scene::rng::Rng;

    fn inside(p: Vec3) -> bool {
        p.x.abs() <= room::HALF_X - 0.2 && p.z.abs() <= room::HALF_Z - 0.2 && p.y > 0.1 && p.y < room::BEAM_BOTTOM
    }

    #[test]
    fn no_amount_of_input_escapes_the_room() {
        let mut r = Rng::new(1);
        let mut c = Camera::default();
        for i in 0..20_000 {
            match i % 4 {
                0 => c.orbit(glam::vec2(r.pm(400.0), r.pm(400.0))),
                1 => c.pan(glam::vec2(r.pm(900.0), r.pm(900.0))),
                2 => c.zoom(r.pm(12.0)),
                _ => c.walk(vec3(r.pm(1.0), r.pm(1.0), r.pm(1.0)), 0.5),
            }
            c.update(r.f() * 0.1);
            let p = c.view().pos;
            assert!(inside(p), "escaped to {p} after {i} steps");
            let dx = (p.x - room::FIRE_X).abs();
            assert!(dx >= room::CHIMNEY_HALF || p.z >= room::CHIMNEY_FRONT, "inside the chimney at {p}");
        }
    }

    #[test]
    fn the_whole_reel_stays_in_the_room_and_in_focus() {
        for (i, s) in REEL.iter().enumerate() {
            for k in 0..=50 {
                let v = s.at(k as f32 / 50.0);
                assert!(inside(v.pos), "shot {i} leaves the room at {}", v.pos);
                assert!(v.focus > 0.14 && v.focus < 8.0 && v.forward.is_finite());
            }
        }
    }

    #[test]
    fn the_reel_loops_and_marks_cuts() {
        let mut r = Reel::default();
        let total: f32 = REEL.iter().map(Shot::len).sum();
        let cuts = (0..(total * 60.0) as usize + 60).filter(|_| r.step(1.0 / 60.0).cut).count();
        assert_eq!(cuts, REEL.len() + 1);
    }

    #[test]
    fn looking_at_something_puts_it_ahead() {
        let c = Camera::looking(vec3(0., 1.4, 2.), vec3(1., 1., -1.), 50.0);
        let v = c.view();
        assert!(v.forward.dot((vec3(1., 1., -1.) - v.pos).normalize()) > 0.999);
    }
}
