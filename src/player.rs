//! First person: walking the cabin with a body, a stride and a pair of glasses.

use crate::{
    render::types::View,
    scene::{
        catalog::{ITEMS, Surface},
        room,
        tree::{self, TREE_POS},
    },
    world::{Decor, Library},
};
use glam::{Vec2, Vec3, vec2, vec3};
use std::f32::consts::{FRAC_PI_2, TAU};

pub const EYE_HEIGHT: f32 = 1.62;
const RADIUS: f32 = 0.23;
const WALK: f32 = 1.35;
const STRIDE: f32 = 1.42; // metres per full gait cycle, two steps
const GLASSES_SECONDS: f32 = 1.35;

/// Upright boxes the body cannot pass through, in the floor plane.
#[derive(Clone, Copy, Debug)]
pub struct Block {
    pub center: Vec2,
    /// Unit vector along the box's local x.
    pub axis: Vec2,
    pub half: Vec2,
}

impl Block {
    /// Pushes a circle out of the box, returning the corrected centre.
    fn push(&self, p: Vec2, r: f32) -> Vec2 {
        let d = p - self.center;
        let local = vec2(d.dot(self.axis), d.perp_dot(self.axis) * -1.0);
        let q = local.clamp(-self.half, self.half);
        let gap = local - q;
        let dist = gap.length();
        if dist >= r {
            return p;
        }
        let out = if dist > 1e-5 {
            q + gap / dist * r
        } else {
            // Centre inside the box: leave by the nearest side.
            let room = self.half - local.abs();
            if room.x < room.y { vec2((self.half.x + r) * local.x.signum(), local.y) } else { vec2(local.x, (self.half.y + r) * local.y.signum()) }
        };
        self.center + self.axis * out.x + self.axis.perp() * out.y
    }
}

/// Everything solid at body height for the current decoration.
pub fn obstacles(lib: &Library, decor: &Decor) -> Vec<Block> {
    let mut out = vec![
        // Chimney breast with the hearth in front of it.
        Block { center: vec2(room::FIRE_X, (room::HEARTH_FRONT - room::HALF_Z) * 0.5), axis: Vec2::X, half: vec2(room::HEARTH_HALF, (room::HALF_Z + room::HEARTH_FRONT) * 0.5) },
    ];
    for p in &decor.placed {
        let Some(i) = p.index() else { continue };
        let item = &ITEMS[i];
        let (lo, hi) = lib.item_bounds(i);
        // Rugs, things on tables and anything ankle-high are walked over or past.
        let standing = matches!(item.surface, Surface::Floor | Surface::Anywhere) && p.pos.y < 0.05;
        if !standing || hi.y < 0.14 {
            continue;
        }
        let local = vec2((lo.x + hi.x) * 0.5, (lo.z + hi.z) * 0.5);
        let axis = vec2(p.yaw.cos(), -p.yaw.sin());
        out.push(Block { center: vec2(p.pos.x, p.pos.z) + axis * local.x + axis.perp() * local.y, axis, half: vec2(hi.x - lo.x, hi.z - lo.z) * 0.5 });
    }
    out
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Glasses {
    On,
    Off,
    TakingOff,
    PuttingOn,
}

pub struct Player {
    /// Feet, on the floor.
    pub pos: Vec3,
    pub yaw: f32,
    pub pitch: f32,
    vel: Vec2,
    /// Distance walked, for the gait.
    walked: f32,
    stride_amp: f32,
    time: f32,
    pub glasses: Glasses,
    /// 0 is on the face, 1 is away; drives the animation and the optics.
    pub glasses_t: f32,
    pub bob: bool,
}

impl Default for Player {
    fn default() -> Self {
        Self::at(vec3(0.42, 0.0, 2.05), vec3(-0.35, 1.25, -1.9))
    }
}

impl Player {
    pub fn at(feet: Vec3, look_at: Vec3) -> Self {
        let d = look_at - (feet + Vec3::Y * EYE_HEIGHT);
        Self {
            pos: feet,
            yaw: d.x.atan2(-d.z),
            pitch: (d.y / d.length()).asin(),
            vel: Vec2::ZERO,
            walked: 0.0,
            stride_amp: 0.0,
            time: 0.0,
            glasses: Glasses::On,
            glasses_t: 0.0,
            bob: true,
        }
    }

    pub fn look(&mut self, delta: Vec2) {
        self.yaw += delta.x * 0.0023;
        self.pitch = (self.pitch - delta.y * 0.0023).clamp(-1.45, 1.4);
    }

    /// `input`: x strafes right, y goes forward, each -1 to 1.
    pub fn step(&mut self, input: Vec2, run: bool, dt: f32, blocks: &[Block]) {
        self.time += dt;
        let (sy, cy) = self.yaw.sin_cos();
        let (fwd, right) = (vec2(sy, -cy), vec2(cy, sy));
        let wish = (right * input.x + fwd * input.y).clamp_length_max(1.0) * WALK * if run { 1.7 } else { 1.0 };
        // People speed up quickly and stop a little more quickly still.
        let rate = if wish.length_squared() > 0.0 { 9.0 } else { 12.0 };
        self.vel += (wish - self.vel) * (1.0 - (-dt * rate).exp());
        let before = vec2(self.pos.x, self.pos.z);
        let after = resolve(before + self.vel * dt, blocks);
        let moved = after.distance(before);
        self.pos = vec3(after.x, 0.0, after.y);
        // Sliding along a wall counts as walking; pushing into it does not.
        self.vel = (after - before) / dt.max(1e-4);
        self.walked += moved;
        let speed = moved / dt.max(1e-4);
        self.stride_amp += ((speed / WALK).min(1.4) - self.stride_amp) * (1.0 - (-dt * 6.0).exp());

        let target = matches!(self.glasses, Glasses::Off | Glasses::TakingOff) as i32 as f32;
        let k = dt / GLASSES_SECONDS;
        self.glasses_t = if target > self.glasses_t { (self.glasses_t + k).min(1.0) } else if target < self.glasses_t { (self.glasses_t - k).max(0.0) } else { target };
        self.glasses = match (self.glasses, self.glasses_t) {
            (Glasses::TakingOff, t) if t >= 1.0 => Glasses::Off,
            (Glasses::PuttingOn, t) if t <= 0.0 => Glasses::On,
            (g, _) => g,
        };
    }

    pub fn toggle_glasses(&mut self) {
        self.glasses = match self.glasses {
            Glasses::On | Glasses::PuttingOn => Glasses::TakingOff,
            Glasses::Off | Glasses::TakingOff => Glasses::PuttingOn,
        };
    }

    pub fn eye(&self) -> Vec3 {
        self.pos + Vec3::Y * EYE_HEIGHT + self.bob_offset()
    }

    /// Head motion of an easy walk: two dips per stride, a gentle sway, and
    /// a slow breath when standing.
    fn bob_offset(&self) -> Vec3 {
        if !self.bob {
            return Vec3::ZERO;
        }
        let a = self.stride_amp;
        let phase = self.walked / STRIDE * TAU;
        let (sy, cy) = self.yaw.sin_cos();
        let right = vec3(cy, 0.0, sy);
        let vertical = -(phase * 2.0).cos() * 0.0115 * a - 0.006 * a;
        let sway = phase.sin() * 0.0085 * a;
        let breath = (self.time * 1.35).sin() * 0.0018 * (1.0 - a.min(1.0));
        Vec3::Y * (vertical + breath) + right * sway
    }

    /// Small counter-rotation of the head, so the eyes stay on target.
    fn bob_pitch(&self) -> f32 {
        if !self.bob { 0.0 } else { (self.walked / STRIDE * TAU * 2.0).sin() * 0.0035 * self.stride_amp }
    }

    pub fn view(&self, fov_degrees: f32) -> View {
        let pitch = (self.pitch + self.bob_pitch()).clamp(-FRAC_PI_2 + 0.05, FRAC_PI_2 - 0.05);
        let (sy, cy) = self.yaw.sin_cos();
        let (sp, cp) = pitch.sin_cos();
        View { pos: self.eye(), forward: vec3(sy * cp, sp, -cy * cp), fov: fov_degrees.to_radians(), focus: 2.0, aperture: 0.0 }
    }
}

fn resolve(mut p: Vec2, blocks: &[Block]) -> Vec2 {
    let wall = vec2(room::HALF_X - room::LOG_FACE - RADIUS, room::HALF_Z - room::LOG_FACE - RADIUS);
    for _ in 0..4 {
        for b in blocks {
            p = b.push(p, RADIUS);
        }
        // The lower boughs reach out wide; the trunk is what really stops you.
        let t = p - vec2(TREE_POS.x, TREE_POS.z);
        let keep = tree::MAX_RADIUS * 0.72 + RADIUS;
        if t.length() < keep {
            p = vec2(TREE_POS.x, TREE_POS.z) + t.normalize_or(Vec2::Y) * keep;
        }
        p = p.clamp(-wall, wall);
    }
    p
}

// ------------------------------------------------------------------ glasses

/// Where the glasses and the right hand are, in view space (x right, y up,
/// z forward, metres), as rotation and position. `None` when out of sight.
pub struct Held {
    pub glasses: Option<(glam::Quat, Vec3)>,
    pub hand: Option<(glam::Quat, Vec3)>,
    /// Lens centres and the normal, in view space, while the glasses are near the eyes.
    pub lenses: Option<([Vec3; 2], Vec3)>,
}

fn smooth(x: f32) -> f32 {
    let x = x.clamp(0.0, 1.0);
    x * x * (3.0 - 2.0 * x)
}

/// Keyframed pose of the glasses as they come off. `t` is 0 on the face.
fn glasses_pose(t: f32) -> (glam::Quat, Vec3) {
    use glam::Quat;
    let worn = vec3(0.0, -0.004, 0.017);
    // The hand reaches the temple first (until 0.32), then draws them away.
    let k = smooth((t - 0.30) / 0.70);
    let path = [worn, vec3(0.012, -0.006, 0.06), vec3(0.06, -0.05, 0.2), vec3(0.11, -0.22, 0.31), vec3(0.16, -0.5, 0.33)];
    let s = k * (path.len() - 1) as f32;
    let i = (s as usize).min(path.len() - 2);
    let f = s - i as f32;
    let at = |j: usize| path[j.min(path.len() - 1)];
    let prev = at(i.saturating_sub(1));
    let (a, b, c) = (at(i), at(i + 1), at(i + 2));
    let pos = 0.5 * (2.0 * a + (b - prev) * f + (2.0 * prev - 5.0 * a + 4.0 * b - c) * f * f + (3.0 * a - prev - 3.0 * b + c) * f * f * f);
    let rot = Quat::from_rotation_y(-0.55 * k) * Quat::from_rotation_x(0.35 * k) * Quat::from_rotation_z(-0.35 * k);
    (rot, pos)
}

pub fn held(t: f32) -> Held {
    use glam::Quat;
    if t <= 0.0 {
        return Held { glasses: None, hand: None, lenses: Some(([vec3(-0.032, -0.004, 0.017), vec3(0.032, -0.004, 0.017)], Vec3::Z)) };
    }
    let (rot, pos) = glasses_pose(t);
    // The right hinge, where fingers grip.
    let grip = pos + rot * vec3(0.066, 0.008, -0.004);
    let reach = smooth(t / 0.32);
    let rest = vec3(0.30, -0.42, 0.22);
    let hand_pos = rest.lerp(grip, reach);
    let hand_rot = Quat::from_rotation_z(-0.4 * reach) * rot.slerp(Quat::IDENTITY, 1.0 - reach);
    let gone = t >= 0.999;
    let lenses = (!gone).then(|| ([pos + rot * vec3(-0.032, 0.0, 0.0), pos + rot * vec3(0.032, 0.0, 0.0)], rot * Vec3::Z));
    Held { glasses: (!gone).then_some((rot, pos)), hand: (!gone && reach > 0.02).then_some((hand_rot, hand_pos)), lenses }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::scene::rng::Rng;

    fn rig() -> (Library, Vec<Block>) {
        let lib = Library::build();
        let blocks = obstacles(&lib, &Decor::default());
        (lib, blocks)
    }

    #[test]
    fn walking_into_anything_stops_at_it() {
        let (_, blocks) = rig();
        let mut r = Rng::new(3);
        let mut p = Player::default();
        for _ in 0..30_000 {
            if r.f() < 0.05 {
                p.yaw = r.f() * TAU;
            }
            p.step(vec2(r.pm(1.0), 1.0), r.f() < 0.3, 1.0 / 60.0, &blocks);
            let f = vec2(p.pos.x, p.pos.z);
            assert!(f.x.abs() < room::HALF_X - 0.2 && f.y.abs() < room::HALF_Z - 0.2, "through a wall at {f}");
            for b in &blocks {
                assert!(b.push(f, RADIUS - 0.01) == f, "inside furniture at {f}");
            }
        }
    }

    /// Every place with something to do must be reachable on foot from the
    /// starting spot, or the hold-E menus would be stranded.
    #[test]
    fn the_whole_room_is_reachable() {
        let (_, blocks) = rig();
        let step = 0.08;
        let (nx, nz) = ((room::HALF_X * 2.0 / step) as i32, (room::HALF_Z * 2.0 / step) as i32);
        let cell = |x: i32, z: i32| vec2(-room::HALF_X + (x as f32 + 0.5) * step, -room::HALF_Z + (z as f32 + 0.5) * step);
        let free = |c: Vec2| resolve(c, &blocks).distance(c) < 1e-4;
        let start = Player::default().pos;
        let mut seen = std::collections::HashSet::new();
        let mut todo = vec![(((start.x + room::HALF_X) / step) as i32, ((start.z + room::HALF_Z) / step) as i32)];
        while let Some((x, z)) = todo.pop() {
            if x < 0 || z < 0 || x >= nx || z >= nz || !seen.insert((x, z)) || !free(cell(x, z)) {
                continue;
            }
            todo.extend([(x + 1, z), (x - 1, z), (x, z + 1), (x, z - 1)]);
        }
        let reach = |target: Vec2, within: f32| seen.iter().any(|(x, z)| free(cell(*x, *z)) && cell(*x, *z).distance(target) < within);
        for (name, spot, within) in [
            ("fireplace", vec2(room::FIRE_X, -2.5), 1.4),
            ("tree", vec2(TREE_POS.x, TREE_POS.z), 1.3),
            ("back window", vec2(room::WINDOWS[0].center.x, room::WINDOWS[0].center.z), 1.4),
            ("right window", vec2(room::WINDOWS[1].center.x, room::WINDOWS[1].center.z), 1.4),
            ("door", vec2(0.0, room::HALF_Z), 1.2),
        ] {
            assert!(reach(spot, within), "cannot walk to the {name}");
        }
    }

    #[test]
    fn the_head_bobs_only_while_walking_and_only_a_little() {
        let mut p = Player::default();
        let still = p.eye();
        for _ in 0..240 {
            p.step(Vec2::ZERO, false, 1.0 / 60.0, &[]);
        }
        assert!((p.eye() - still).length() < 0.004, "breathing only");
        let mut lo = f32::MAX;
        let mut hi = f32::MIN;
        for _ in 0..240 {
            p.step(vec2(0.0, 1.0), false, 1.0 / 60.0, &[]);
            lo = lo.min(p.eye().y);
            hi = hi.max(p.eye().y);
        }
        assert!(hi - lo > 0.012 && hi - lo < 0.04, "bob of {} m", hi - lo);
        p.bob = false;
        assert_eq!(p.eye().y, EYE_HEIGHT);
    }

    #[test]
    fn glasses_come_off_and_go_back_on() {
        let mut p = Player::default();
        p.toggle_glasses();
        for _ in 0..100 {
            p.step(Vec2::ZERO, false, 1.0 / 60.0, &[]);
        }
        assert_eq!(p.glasses, Glasses::Off);
        assert!(held(p.glasses_t).glasses.is_none(), "put away once off");
        let mid = held(0.6);
        assert!(mid.glasses.is_some() && mid.hand.is_some());
        // Halfway, the glasses are in front of the eyes and moving away.
        assert!(mid.glasses.unwrap().1.z > 0.05);
        p.toggle_glasses();
        for _ in 0..100 {
            p.step(Vec2::ZERO, false, 1.0 / 60.0, &[]);
        }
        assert_eq!(p.glasses, Glasses::On);
    }
}
