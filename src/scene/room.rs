//! The cabin itself: everything the user cannot move.

use super::{material::Mat, mesh::{Mesh, spline}, rng::{Rng, fbm}};
use glam::{Affine3A, Quat, Vec2, Vec3, vec2, vec3};
use serde::{Deserialize, Serialize};
use std::f32::consts::{FRAC_PI_2, PI};

pub const HALF_X: f32 = 3.6;
pub const HALF_Z: f32 = 3.0;
pub const HEIGHT: f32 = 3.05;
pub const BEAM_BOTTOM: f32 = HEIGHT - 0.2;
/// How far the hewn faces reach into the room from the nominal wall plane.
pub const LOG_FACE: f32 = 0.06;

pub const FIRE_X: f32 = -1.5;
/// Light switch beside the door, on the front wall.
pub const SWITCH_POS: Vec3 = vec3(0.86, 1.22, HALF_Z - LOG_FACE - 0.012);
pub const CHIMNEY_HALF: f32 = 1.12;
pub const CHIMNEY_FRONT: f32 = -2.42;
pub const HEARTH_TOP: f32 = 0.3;
pub const HEARTH_FRONT: f32 = -1.92;
pub const HEARTH_HALF: f32 = 1.3;
pub const MANTEL_TOP: f32 = 1.64;
pub const MANTEL_HALF: f32 = 1.2;
pub const MANTEL_FRONT: f32 = -2.14;
const OPEN_HALF: f32 = 0.56;
const OPEN_SPRING: f32 = 0.86;
const OPEN_RISE: f32 = 0.2;

#[derive(Clone, Copy, Debug)]
pub struct Window {
    pub center: Vec3,
    /// Along the wall, pointing right when seen from inside.
    pub right: Vec3,
    /// Into the room.
    pub inward: Vec3,
    pub half: Vec2,
}

pub const WINDOWS: [Window; 3] = [
    Window {
        center: vec3(2.42, 1.5, -HALF_Z),
        right: Vec3::X,
        inward: Vec3::Z,
        half: vec2(0.82, 0.82),
    },
    Window {
        center: vec3(HALF_X, 1.5, -0.35),
        right: Vec3::Z,
        inward: Vec3::NEG_X,
        half: vec2(1.0, 0.82),
    },
    Window {
        center: vec3(-HALF_X, 1.52, -0.55),
        right: Vec3::NEG_Z,
        inward: Vec3::X,
        half: vec2(0.62, 0.72),
    },
];

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum Hearth {
    #[default]
    Stone,
    Brick,
}

struct Wall {
    origin: Vec3,
    right: Vec3,
    inward: Vec3,
    half: f32,
    holes: Vec<(Vec2, Vec2)>,
}

fn walls() -> [Wall; 4] {
    let w = |origin: Vec3, right: Vec3, inward: Vec3, half: f32, win: Option<&Window>| Wall {
        origin,
        right,
        inward,
        half,
        holes: win
            .map(|w| {
                let c = vec2((w.center - origin).dot(right), w.center.y);
                (c - w.half, c + w.half)
            })
            .into_iter()
            .collect(),
    };
    let mut front = w(vec3(0., 0., HALF_Z), Vec3::NEG_X, Vec3::NEG_Z, HALF_X, None);
    front.holes.push((vec2(-0.5, -0.1), vec2(0.5, 2.1)));
    [
        w(vec3(0., 0., -HALF_Z), Vec3::X, Vec3::Z, HALF_X, Some(&WINDOWS[0])),
        w(vec3(HALF_X, 0., 0.), Vec3::Z, Vec3::NEG_X, HALF_Z, Some(&WINDOWS[1])),
        w(vec3(-HALF_X, 0., 0.), Vec3::NEG_Z, Vec3::X, HALF_Z, Some(&WINDOWS[2])),
        front,
    ]
}

/// Walls, floor, ceiling, beams, windows and door.
pub fn shell() -> Mesh {
    let mut m = Mesh::new();
    let mut r = Rng::new(7);
    for wall in walls() {
        log_wall(&mut m, &wall, &mut r);
    }
    floor(&mut m, &mut r);
    ceiling(&mut m, &mut r);
    for (i, w) in WINDOWS.iter().enumerate() {
        window(&mut m, w, i, &mut r);
    }
    door(&mut m, &mut r);
    switch_plate(&mut m);
    m
}

fn switch_plate(m: &mut Mesh) {
    let p = SWITCH_POS;
    m.mat(Mat::Oak).color(0.8, 0.62, 0.45).at(p + vec3(0.0, 0.0, 0.004));
    m.rbox(vec3(0.11, 0.16, 0.02), 0.006);
    m.mat(Mat::Brass).at(p - vec3(0.0, 0.0, 0.009));
    m.rbox(vec3(0.075, 0.12, 0.006), 0.004);
    // Old-fashioned toggle, pointing up.
    m.at(p - vec3(0.0, -0.01, 0.025)).rod(Vec3::ZERO, vec3(0.0, 0.022, -0.012), 0.0042, 10);
    for y in [-0.045f32, 0.045] {
        m.mat(Mat::Iron).at(p + vec3(0.0, y, -0.0125)).sphere(0.004, 8);
    }
}

fn log_wall(m: &mut Mesh, w: &Wall, r: &mut Rng) {
    // Local frame: x along the wall, y up, z into the room.
    let basis = Affine3A::from_cols(w.right.into(), Vec3::Y.into(), w.inward.into(), w.origin.into());
    let courses = 10;
    let pitch = HEIGHT / courses as f32;
    for c in 0..courses {
        let wobble = r.pm(0.012);
        let h = pitch * r.range(0.80, 0.87);
        let cy = (c as f32 + 0.5) * pitch + wobble;
        let (y0, y1) = (cy - h / 2., cy + h / 2.);
        // Split the log wherever an opening cuts through this course.
        let mut spans = vec![(-w.half - 0.1, w.half + 0.1, y0, y1)];
        for (lo, hi) in &w.holes {
            if y1 <= lo.y || y0 >= hi.y {
                continue;
            }
            let (x0, x1) = (spans[0].0, spans[0].1);
            spans = vec![(x0, lo.x - 0.01, y0, y1), (hi.x + 0.01, x1, y0, y1)];
            // Slivers above and below the opening.
            if y1 > hi.y + 0.03 {
                spans.push((lo.x - 0.02, hi.x + 0.02, hi.y, y1));
            }
            if y0 < lo.y - 0.03 {
                spans.push((lo.x - 0.02, hi.x + 0.02, y0, lo.y));
            }
        }
        for (x0, x1, y0, y1) in spans {
            let len = x1 - x0;
            if len < 0.05 {
                continue;
            }
            let k = r.range(0.72, 1.12);
            m.mat(Mat::Log)
                .color(k, k * r.range(0.95, 1.0), k * r.range(0.88, 1.0))
                .uv_offset(r.f() * 9.0, r.f() * 9.0);
            let centre = vec3((x0 + x1) / 2., (y0 + y1) / 2., -0.09 + r.pm(0.008) + LOG_FACE / 2.);
            m.xform(basis * Affine3A::from_translation(centre));
            let seg = (len * 14.0) as usize + 3;
            m.rough(vec3(len, y1 - y0, 0.2), 0.028, [seg, 5, 2], 0.011, 2.6, r.f() * 40.0);
        }
    }
    // Chinking behind the logs, split around the openings.
    m.mat(Mat::Mortar).uv_offset(r.f(), r.f()).xform(basis);
    let mut rects = vec![(-w.half, 0.0, w.half, HEIGHT)];
    for (lo, hi) in &w.holes {
        rects = vec![
            (-w.half, 0.0, lo.x, HEIGHT),
            (hi.x, 0.0, w.half, HEIGHT),
            (lo.x, hi.y, hi.x, HEIGHT),
            (lo.x, 0.0, hi.x, lo.y.max(0.0)),
        ];
    }
    for (x0, y0, x1, y1) in rects {
        if y1 - y0 < 0.01 {
            continue;
        }
        m.soft_box(Vec3::ZERO.max(vec3(x1 - x0, y1 - y0, 0.1)), 0.001, [((x1 - x0) * 10.) as usize + 2, ((y1 - y0) * 12.) as usize + 2, 2], |p, n| {
            let p = p + vec3((x0 + x1) / 2., (y0 + y1) / 2., -0.047);
            if n.z > 0.5 { p + Vec3::Z * fbm(p * vec3(5., 9., 1.) + x0) * 0.014 } else { p }
        });
    }
}

fn floor(m: &mut Mesh, r: &mut Rng) {
    let w = 0.165;
    let rows = (HALF_Z * 2.0 / w).ceil() as i32;
    for i in 0..rows {
        let z = -HALF_Z + (i as f32 + 0.5) * w;
        let mut x = -HALF_X - r.range(0.0, 1.6);
        while x < HALF_X {
            let len = r.range(1.5, 2.9);
            let k = r.range(0.72, 1.1);
            m.mat(Mat::Floor)
                .color(k, k * r.range(0.95, 1.0), k * r.range(0.9, 1.0))
                .uv_offset(r.f() * 9.0, r.f() * 9.0);
            m.at(vec3(x + len / 2., -0.0205 + r.pm(0.0006), z));
            m.rbox(vec3(len - 0.0025, 0.04, w - 0.003), 0.0025);
            x += len;
        }
    }
    m.mat(Mat::Soot).at(Vec3::ZERO);
    m.rbox_at(vec3(0., -0.06, 0.), vec3(HALF_X * 2. + 0.4, 0.04, HALF_Z * 2. + 0.4), 0.001);
}

fn ceiling(m: &mut Mesh, r: &mut Rng) {
    let w = 0.2;
    let rows = (HALF_Z * 2.0 / w) as i32 + 1;
    for i in 0..rows {
        let z = -HALF_Z + (i as f32 + 0.5) * w;
        let k = r.range(0.8, 1.05);
        m.mat(Mat::Board).shade(k).uv_offset(r.f() * 9., r.f() * 9.);
        m.at(vec3(0., HEIGHT + 0.02, z));
        m.rbox(vec3(HALF_X * 2. + 0.2, 0.04, w - 0.004), 0.006);
    }
    for i in 0..7 {
        let x = -HALF_X + 0.42 + i as f32 * (HALF_X * 2.0 - 0.84) / 6.0;
        let k = r.range(0.85, 1.1);
        m.mat(Mat::Beam).shade(k).uv_offset(r.f() * 9., r.f() * 9.);
        m.at(vec3(x, HEIGHT - 0.09, 0.));
        m.rough(vec3(0.19, 0.21, HALF_Z * 2. + 0.1), 0.03, [4, 4, 60], 0.014, 2.8, r.f() * 40.);
    }
    m.mat(Mat::Soot).at(Vec3::ZERO);
    m.rbox_at(vec3(0., HEIGHT + 0.08, 0.), vec3(HALF_X * 2. + 0.5, 0.04, HALF_Z * 2. + 0.5), 0.001);
}

fn window(m: &mut Mesh, w: &Window, index: usize, r: &mut Rng) {
    let basis = Affine3A::from_cols(w.right.into(), Vec3::Y.into(), w.inward.into(), w.center.into());
    let (hx, hy) = (w.half.x, w.half.y);
    let mut bar = |m: &mut Mesh, c: Vec3, s: Vec3, r_: f32| {
        m.mat(Mat::Oak).color(1.05, 0.98, 0.9).uv_offset(r.f() * 9., r.f() * 9.);
        m.xform(basis * Affine3A::from_translation(c));
        m.rbox(s, r_);
    };
    // Jamb lining the thickness of the wall.
    let depth = 0.3;
    for s in [-1.0, 1.0] {
        bar(m, vec3(s * (hx - 0.015), 0., -0.09), vec3(0.03, hy * 2., depth), 0.004);
        bar(m, vec3(0., s * (hy - 0.015), -0.09), vec3(hx * 2., 0.03, depth), 0.004);
    }
    // Casing on the room side.
    let (z, cw) = (LOG_FACE + 0.035, 0.11);
    for s in [-1.0, 1.0] {
        bar(m, vec3(s * (hx + cw / 2. - 0.02), 0., z), vec3(cw, hy * 2. + 0.02, 0.05), 0.008);
    }
    bar(m, vec3(0., hy + cw / 2. - 0.01, z + 0.005), vec3(hx * 2. + cw * 2. + 0.06, cw + 0.02, 0.06), 0.008);
    bar(m, vec3(0., -hy - 0.005, z + 0.04), vec3(hx * 2. + cw * 2. + 0.04, 0.04, 0.16), 0.01);
    bar(m, vec3(0., -hy - 0.07, z), vec3(hx * 2. + cw * 1.6, 0.09, 0.04), 0.008);
    // Sash and muntins, set back at the glass plane.
    let gz = glass_offset();
    let sash = 0.055;
    for s in [-1.0, 1.0] {
        bar(m, vec3(s * (hx - 0.03 - sash / 2.), 0., gz), vec3(sash, hy * 2. - 0.06, 0.045), 0.006);
        bar(m, vec3(0., s * (hy - 0.03 - sash / 2.), gz), vec3(hx * 2. - 0.06, sash, 0.045), 0.006);
    }
    bar(m, vec3(0., 0.0, gz), vec3(hx * 2. - 0.06, 0.05, 0.05), 0.006);
    let cols = if index == 2 { 3 } else { 4 };
    for i in 1..cols {
        let x = -hx + 0.085 + (hx * 2. - 0.17) * i as f32 / cols as f32;
        bar(m, vec3(x, 0., gz), vec3(0.022, hy * 2. - 0.1, 0.03), 0.005);
    }
    for y in [-0.5, 0.5] {
        bar(m, vec3(0., y * (hy - 0.04), gz), vec3(hx * 2. - 0.1, 0.022, 0.03), 0.005);
    }
    // Latch.
    m.mat(Mat::Brass).xform(basis * Affine3A::from_translation(vec3(0., 0.03, gz + 0.035)));
    m.rbox(vec3(0.07, 0.012, 0.02), 0.004);
    // Snow piled on the outer sill.
    m.mat(Mat::Snow).xform(basis * Affine3A::from_translation(vec3(0., -hy + 0.045, -0.25)));
    let seed = index as f32 * 3.0;
    m.soft_box(vec3(hx * 2. - 0.06, 0.08, 0.16), 0.035, [24, 3, 3], |p, n| {
        p + n * 0.02 * fbm(p * 5.0 + seed) + Vec3::Y * 0.03 * fbm(vec3(p.x * 2.0, seed, 0.))
    });
}

/// Distance of the glass from the wall plane, along the inward normal.
pub fn glass_offset() -> f32 {
    -0.14
}

fn door(m: &mut Mesh, r: &mut Rng) {
    let basis = Affine3A::from_rotation_translation(Quat::from_rotation_y(PI), vec3(0., 0., HALF_Z));
    let mut part = |m: &mut Mesh, mat: Mat, k: f32, c: Vec3, s: Vec3, b: f32| {
        m.mat(mat).shade(k).uv_offset(r.f() * 9., r.f() * 9.);
        m.xform(basis * Affine3A::from_translation(c));
        m.rbox(s, b);
    };
    for i in 0..5 {
        part(m, Mat::Walnut, 1.5, vec3(-0.4 + i as f32 * 0.2, 1.06, -0.03), vec3(0.198, 2.12, 0.05), 0.008);
    }
    for s in [-1.0, 1.0] {
        part(m, Mat::Oak, 0.9, vec3(s * 0.55, 1.05, 0.08), vec3(0.12, 2.16, 0.07), 0.01);
    }
    part(m, Mat::Oak, 0.9, vec3(0., 2.16, 0.085), vec3(1.3, 0.14, 0.08), 0.01);
    for y in [0.45, 1.7] {
        part(m, Mat::Iron, 1.0, vec3(-0.12, y, 0.002), vec3(0.76, 0.05, 0.008), 0.002);
    }
    part(m, Mat::Iron, 1.0, vec3(0.42, 1.02, 0.0), vec3(0.05, 0.2, 0.01), 0.003);
    m.mat(Mat::Iron).xform(basis * Affine3A::from_translation(vec3(0.42, 1.04, 0.045)));
    m.sphere(0.026, 18);
}

fn arch_half_width(y: f32) -> f32 {
    if y < OPEN_SPRING {
        return OPEN_HALF;
    }
    let t = (y - OPEN_SPRING) / OPEN_RISE;
    if t >= 1.0 { 0.0 } else { OPEN_HALF * (1.0 - t * t).sqrt() }
}

/// Chimney breast, firebox, hearth, mantel and the logs on the grate.
pub fn fireplace(style: Hearth) -> Mesh {
    let mut m = Mesh::new();
    let mut r = Rng::new(21);
    let front = CHIMNEY_FRONT;
    let ring = 0.15;

    // Facing units laid in courses, skipping the opening.
    let mut y = HEARTH_TOP;
    let mut course = 0;
    while y < HEIGHT {
        let h = match style {
            Hearth::Stone => r.range(0.07, 0.165),
            Hearth::Brick => 0.068,
        };
        let cy = y + h / 2.;
        let blocked = [y, cy, y + h].map(|y| arch_half_width(y - 0.0)).iter().fold(0f32, |a, b| a.max(*b));
        // The voussoir ring replaces facing stones right around the arch.
        let keep_out = if y < OPEN_SPRING { blocked } else {
            let t = (cy - OPEN_SPRING) / (OPEN_RISE + ring);
            if t < 1.0 { (OPEN_HALF + ring) * (1. - t * t).sqrt() - 0.03 } else { 0.0 }
        };
        let spans = if keep_out > 0.0 {
            vec![(-CHIMNEY_HALF, -keep_out), (keep_out, CHIMNEY_HALF)]
        } else {
            vec![(-CHIMNEY_HALF, CHIMNEY_HALF)]
        };
        for (a, b) in spans {
            let mut x = a;
            let mut first = true;
            while x < b - 0.01 {
                let mut w = match style {
                    Hearth::Stone => r.range(0.12, 0.40),
                    Hearth::Brick if first && course % 2 == 1 => 0.105,
                    Hearth::Brick => 0.21,
                };
                if b - (x + w) < 0.09 {
                    w = b - x;
                }
                first = false;
                facing(&mut m, &mut r, style, vec3(FIRE_X + x + w / 2., cy, front), vec3(w, h, 0.12));
                x += w;
            }
        }
        // Returns on both sides of the breast.
        for s in [-1.0f32, 1.0] {
            let mut z = front - 0.06;
            while z > -HALF_Z {
                let w = if style == Hearth::Stone { r.range(0.14, 0.32) } else { 0.21 };
                let c = vec3(FIRE_X + s * (CHIMNEY_HALF - 0.05), cy, z - w / 2.);
                facing_side(&mut m, &mut r, style, c, vec3(0.12, h, w));
                z -= w;
            }
        }
        y += h;
        course += 1;
    }

    // Arch ring.
    let n = if style == Hearth::Stone { 13 } else { 25 };
    for i in 0..n {
        let a = PI * (i as f32 + 0.5) / n as f32;
        let dir = vec2(a.cos(), a.sin());
        let p = vec2(dir.x * (OPEN_HALF + ring / 2.), OPEN_SPRING + dir.y * (OPEN_RISE + ring / 2.));
        let tangent_len = PI / n as f32 * ((OPEN_HALF + ring / 2.) * a.sin().abs()).hypot((OPEN_RISE + ring / 2.) * a.cos());
        let ang = (dir.y * (OPEN_HALF + ring / 2.)).atan2(dir.x * (OPEN_RISE + ring / 2.));
        let k = r.range(0.75, 1.1);
        m.mat(if style == Hearth::Stone { Mat::Stone } else { Mat::Brick }).shade(k).uv_offset(r.f() * 9., r.f() * 9.);
        m.at_rot(vec3(FIRE_X + p.x, p.y, front + 0.012), Quat::from_rotation_z(ang));
        m.rough(vec3(ring + 0.02, tangent_len * 1.02 - 0.012, 0.15), 0.014, [5, 4, 4], 0.008, 9., r.f() * 50.);
    }

    // Mortar core behind the facing, with the opening cut out as strips.
    m.mat(if style == Hearth::Stone { Mat::Mortar } else { Mat::Mortar }).shade(0.62).at(Vec3::ZERO);
    let z = front - 0.028;
    let strips = 40;
    for i in 0..strips {
        let (y0, y1) = (i as f32 / strips as f32 * HEIGHT, (i + 1) as f32 / strips as f32 * HEIGHT);
        let hw = arch_half_width(y0);
        for (a, b) in if hw > 0.0 { vec![(-CHIMNEY_HALF, -hw), (hw, CHIMNEY_HALF)] } else { vec![(-CHIMNEY_HALF, CHIMNEY_HALF)] } {
            m.quad(vec3(FIRE_X + a, y0, z), vec3(FIRE_X + b, y0, z), vec3(FIRE_X + b, y1, z), vec3(FIRE_X + a, y1, z));
        }
    }
    for s in [-1.0f32, 1.0] {
        m.rbox_at(vec3(FIRE_X + s * (CHIMNEY_HALF - 0.05), HEIGHT / 2., (front - HALF_Z) / 2. - 0.03), vec3(0.06, HEIGHT, HALF_Z + front - 0.02), 0.002);
    }

    // Firebox: splayed sides, back wall and a sloped throat.
    m.mat(Mat::Soot).at(Vec3::ZERO);
    let (zf, zb) = (front - 0.03, -HALF_Z + 0.11);
    let (x0, x1, bx) = (FIRE_X - OPEN_HALF - 0.01, FIRE_X + OPEN_HALF + 0.01, 0.1);
    let top = OPEN_SPRING + OPEN_RISE + 0.12;
    m.quad(vec3(x0, HEARTH_TOP, zf), vec3(x0 + bx, HEARTH_TOP, zb), vec3(x0 + bx, top, zb), vec3(x0, top, zf));
    m.quad(vec3(x1 - bx, HEARTH_TOP, zb), vec3(x1, HEARTH_TOP, zf), vec3(x1, top, zf), vec3(x1 - bx, top, zb));
    m.quad(vec3(x0 + bx, HEARTH_TOP, zb), vec3(x1 - bx, HEARTH_TOP, zb), vec3(x1 - bx, top, zb), vec3(x0 + bx, top, zb));
    m.quad(vec3(x0, top, zb), vec3(x1, top, zb), vec3(x1, top, zf), vec3(x0, top, zf));
    m.quad(vec3(x0, HEARTH_TOP + 0.002, zf + 0.04), vec3(x1, HEARTH_TOP + 0.002, zf + 0.04), vec3(x1, HEARTH_TOP + 0.002, zb), vec3(x0, HEARTH_TOP + 0.002, zb));

    hearth(&mut m, &mut r, style);
    mantel(&mut m, &mut r);
    grate(&mut m, &mut r);
    m
}

fn stone_tint(m: &mut Mesh, r: &mut Rng) {
    let k = r.range(0.55, 1.2);
    let warm = r.range(-0.08, 0.16);
    m.color(k * (1. + warm), k * (1. + warm * 0.35), k * (1. - warm * 0.6));
}

fn facing(m: &mut Mesh, r: &mut Rng, style: Hearth, c: Vec3, s: Vec3) {
    match style {
        Hearth::Stone => {
            m.mat(Mat::Stone);
            stone_tint(m, r);
            m.uv_offset(r.f() * 9., r.f() * 9.).at(c + Vec3::Z * r.range(-0.022, 0.03));
            let seg = [(s.x * 26.) as usize + 3, (s.y * 30.) as usize + 3, 3];
            m.rough(s - vec3(0.011, 0.011, 0.), 0.016, seg, 0.014, 7.5, r.f() * 90.);
        }
        Hearth::Brick => {
            let k = r.range(0.7, 1.15);
            m.mat(Mat::Brick).color(k, k * r.range(0.9, 1.05), k).uv_offset(r.f() * 9., r.f() * 9.);
            m.at(c + Vec3::Z * r.range(-0.002, 0.003));
            m.rough(s - vec3(0.011, 0.011, 0.), 0.006, [5, 3, 2], 0.003, 14., r.f() * 90.);
        }
    }
}

fn facing_side(m: &mut Mesh, r: &mut Rng, style: Hearth, c: Vec3, s: Vec3) {
    let stone = style == Hearth::Stone;
    m.mat(if stone { Mat::Stone } else { Mat::Brick });
    stone_tint(m, r);
    m.uv_offset(r.f() * 9., r.f() * 9.).at(c);
    let (b, amp) = if stone { (0.016, 0.013) } else { (0.006, 0.003) };
    m.rough(s - vec3(0., 0.011, 0.011), b, [3, 4, 6], amp, 7.5, r.f() * 90.);
}

fn hearth(m: &mut Mesh, r: &mut Rng, style: Hearth) {
    // Riser stones, then thick slabs on top.
    let depth = HEARTH_FRONT - CHIMNEY_FRONT;
    let slab = 0.065;
    let rise = HEARTH_TOP - slab;
    for row in 0..2 {
        let h = rise / 2.;
        let y = h * (row as f32 + 0.5);
        let mut x = -HEARTH_HALF + 0.04;
        while x < HEARTH_HALF - 0.05 {
            let mut w = if style == Hearth::Stone { r.range(0.16, 0.42) } else { 0.21 };
            if HEARTH_HALF - 0.04 - (x + w) < 0.1 {
                w = HEARTH_HALF - 0.04 - x;
            }
            facing(m, r, style, vec3(FIRE_X + x + w / 2., y, HEARTH_FRONT - 0.09), vec3(w, h, 0.12));
            x += w;
        }
        for s in [-1.0f32, 1.0] {
            let mut z = HEARTH_FRONT - 0.15;
            while z > -HALF_Z {
                let w = 0.24;
                facing_side(m, r, style, vec3(FIRE_X + s * (HEARTH_HALF - 0.1), y, z - w / 2.), vec3(0.12, h, w));
                z -= w;
            }
        }
    }
    let mut x = -HEARTH_HALF;
    for w in [0.62, 0.7, 0.58, 0.7] {
        let k = r.range(0.8, 1.0);
        m.mat(Mat::Stone).shade(k).uv_offset(r.f() * 9., r.f() * 9.);
        m.at(vec3(FIRE_X + x + w / 2., HEARTH_TOP - slab / 2., HEARTH_FRONT - depth / 2. - 0.04));
        m.rough(vec3(w - 0.008, slab, depth + 0.1), 0.014, [16, 3, 14], 0.006, 5., r.f() * 50.);
        x += w;
    }
    for s in [-1.0f32, 1.0] {
        m.mat(Mat::Stone).shade(0.85).at(vec3(FIRE_X + s * (HEARTH_HALF - 0.09), HEARTH_TOP - slab / 2., (CHIMNEY_FRONT - HALF_Z) / 2.));
        m.rough(vec3(0.18, slab, HALF_Z + CHIMNEY_FRONT), 0.012, [4, 3, 10], 0.005, 5., 4.);
    }
}

fn mantel(m: &mut Mesh, r: &mut Rng) {
    let th = 0.15;
    let d = MANTEL_FRONT - CHIMNEY_FRONT;
    m.mat(Mat::Oak).color(0.78, 0.66, 0.55).uv_offset(0.3, 0.7);
    m.at(vec3(FIRE_X, MANTEL_TOP - th / 2., CHIMNEY_FRONT + d / 2. - 0.03));
    m.soft_box(vec3(MANTEL_HALF * 2., th, d + 0.06), 0.02, [50, 4, 5], |p, n| {
        // Keep the top level so things can stand on it.
        let k = if n.y > 0.5 { 0.1 } else { 1.0 };
        p + n * 0.016 * k * fbm(p * 4.0) + n * 0.006 * k * fbm(p * 17.0)
    });
    for s in [-1.0f32, 1.0] {
        m.mat(Mat::Oak).color(0.7, 0.6, 0.5).uv_offset(r.f() * 5., r.f() * 5.);
        let x = FIRE_X + s * (MANTEL_HALF - 0.26);
        m.at_rot(vec3(x, MANTEL_TOP - th - 0.075, CHIMNEY_FRONT + 0.1), Quat::from_rotation_x(0.0));
        m.soft_box(vec3(0.13, 0.15, 0.24), 0.018, [4, 8, 6], |p, n| {
            // Sweep the lower front edge back into the wall.
            let t = ((0.075 - p.y) / 0.15).clamp(0., 1.);
            vec3(p.x, p.y, (p.z + 0.12) * (1.0 - 0.62 * t * t) - 0.12) + n * 0.004 * fbm(p * 12.)
        });
    }
}

fn grate(m: &mut Mesh, r: &mut Rng) {
    let (y, z) = (HEARTH_TOP + 0.085, -2.71);
    m.mat(Mat::Iron).at(Vec3::ZERO);
    for i in 0..7 {
        let x = FIRE_X - 0.3 + i as f32 * 0.1;
        let path = spline(&[
            vec3(x, y + 0.1, z + 0.17),
            vec3(x, y, z + 0.14),
            vec3(x, y - 0.015, z),
            vec3(x, y, z - 0.13),
            vec3(x, y + 0.05, z - 0.15),
        ], 5);
        m.tube(&path, |_| 0.009, 8);
    }
    for dz in [0.1, -0.1] {
        m.rod(vec3(FIRE_X - 0.36, y - 0.012, z + dz), vec3(FIRE_X + 0.36, y - 0.012, z + dz), 0.011, 8);
        for s in [-1.0, 1.0] {
            m.rod(vec3(FIRE_X + s * 0.3, HEARTH_TOP, z + dz), vec3(FIRE_X + s * 0.3, y, z + dz), 0.01, 8);
        }
    }
    // Logs, charred where they burn.
    let logs = [
        (vec3(-0.02, 0.055, 0.07), 0.62, 0.052, 0.05, 0.02),
        (vec3(0.03, 0.06, -0.06), 0.58, 0.056, -0.12, 0.0),
        (vec3(-0.06, 0.15, 0.0), 0.50, 0.046, 0.32, 0.12),
        (vec3(0.1, 0.16, 0.02), 0.44, 0.04, -0.45, -0.16),
        (vec3(0.0, 0.235, -0.01), 0.38, 0.036, 0.1, 0.1),
    ];
    for (p, len, rad, yaw, pitch) in logs {
        m.mat(Mat::Ember).uv_offset(r.f() * 5., r.f() * 5.);
        let q = Quat::from_rotation_y(yaw) * Quat::from_rotation_z(pitch + FRAC_PI_2);
        m.at_rot(vec3(FIRE_X, y, z) + p - q * vec3(0., len / 2., 0.), q);
        let s = m.verts.len();
        let i = m.idx.len();
        let seed = len * 31.;
        let rings = 14;
        let mut profile = vec![(0.0, 0.0), (rad * 0.93, 0.0)];
        profile.extend((0..=rings).map(|k| {
            let t = k as f32 / rings as f32;
            (rad * (1.0 + 0.14 * fbm(vec3(t * 5.0, seed, 0.0))), t * len)
        }));
        profile.extend([(rad * 0.9, len), (0.0, len)]);
        m.lathe(&profile, 16);
        m.smooth(s, i);
    }
    // Bed of coals.
    m.mat(Mat::Ember);
    for _ in 0..90 {
        let p = vec3(FIRE_X + r.pm(0.34), HEARTH_TOP + r.range(0.005, 0.035), z + r.pm(0.13));
        m.uv_offset(r.f() * 5., r.f() * 5.).at_rot(p, Quat::from_rotation_y(r.f() * 6.) * Quat::from_rotation_x(r.f() * 6.));
        let s = r.range(0.018, 0.05);
        m.rbox(vec3(s, s * 0.7, s * 0.8), s * 0.2);
    }
}

/// Snowfield and forest seen through the windows.
pub fn exterior() -> Mesh {
    let mut m = Mesh::new();
    let mut r = Rng::new(99);
    let height = |x: f32, z: f32| {
        let d = (x.abs() - 6.0).max(z.abs() - 6.0).max(0.0);
        -0.55 + fbm(vec3(x * 0.12, 0.0, z * 0.12)) * 0.5 * (d * 0.2).min(1.0)
            + (d * 0.045).powf(1.6) * (1.0 + 0.5 * fbm(vec3(x * 0.03, 3.0, z * 0.03)))
            + fbm(vec3(x * 0.7, 9.0, z * 0.7)) * 0.05
    };
    m.mat(Mat::Snow);
    // Concentric rings give fine snow close by and coarse hills far away.
    let (rings, segs) = (72, 160);
    let base = m.verts.len() as u32;
    let first = m.idx.len();
    for i in 0..=rings {
        let rad = 3.2 + 110.0 * (i as f32 / rings as f32).powf(2.4);
        for s in 0..=segs {
            let (sn, cs) = (s as f32 / segs as f32 * PI * 2.).sin_cos();
            let (x, z) = (cs * rad, sn * rad);
            m.verts.push(super::mesh::Vertex {
                pos: [x, height(x, z), z],
                normal: super::mesh::pack_normal(Vec3::Y),
                uv: [x, z],
                material: Mat::Snow as u32,
                color: super::mesh::pack_color(Vec3::ONE, 1.0),
            });
        }
    }
    let w = segs as u32 + 1;
    for j in 0..rings as u32 {
        for i in 0..segs as u32 {
            let a = base + j * w + i;
            m.idx.extend([a, a + w, a + w + 1, a, a + w + 1, a + 1].map(|v| v));
        }
    }
    for t in m.idx[first..].chunks_exact_mut(3) {
        t.swap(1, 2);
    }
    m.smooth(base as usize, first);

    let mut placed: Vec<Vec2> = vec![];
    let mut tries = 0;
    while placed.len() < 420 && tries < 9000 {
        tries += 1;
        let a = r.f() * PI * 2.;
        let d = 13.0 + 70.0 * r.f().powf(1.5);
        let p = vec2(a.cos(), a.sin()) * d;
        let clump = fbm(vec3(p.x * 0.07, 1.0, p.y * 0.07));
        if clump < -0.05 + (17.0 - d).max(0.0) * 0.06 || placed.iter().any(|q| q.distance(p) < 1.5) {
            continue;
        }
        placed.push(p);
        let scale = r.range(0.7, 1.5);
        far_pine(&mut m, &mut r, vec3(p.x, height(p.x, p.y) - 0.1, p.y), scale, d < 34.0);
    }
    m
}

fn far_pine(m: &mut Mesh, r: &mut Rng, base: Vec3, scale: f32, near: bool) {
    let h = 5.2 * scale;
    let layers = if near { 30 } else { 9 };
    let arms = if near { 15 } else { 7 };
    m.mat(Mat::PineFar).at(base);
    m.rod(Vec3::ZERO, vec3(0., h * 0.9, 0.), 0.09 * scale, 5);
    for l in 0..layers {
        let t = l as f32 / layers as f32;
        let y = h * (0.12 + 0.86 * t);
        let rad = 1.35 * scale * (1. - t).powf(0.85) + 0.08;
        for a in 0..arms {
            let ang = (a as f32 + r.f()) / arms as f32 * PI * 2.;
            let dir = vec3(ang.cos(), 0., ang.sin());
            let side = vec3(-dir.z, 0., dir.x);
            let len = rad * r.range(0.75, 1.15);
            let wid = len * if near { 0.17 } else { 0.3 } + 0.04;
            let droop = -0.28 * len;
            let root = vec3(0., y + 0.12 * scale, 0.);
            let mid = dir * len * 0.6 + vec3(0., y + droop * 0.35, 0.);
            let tip = dir * len + vec3(0., y + droop, 0.);
            let k = r.range(0.7, 1.2);
            // Dark boughs carrying a smaller patch of snow.
            m.mat(Mat::PineFar).shade(k);
            m.tri(root, mid + side * wid, tip).tri(root, tip, mid - side * wid);
            if near {
                // Side sprays turn each bough into a ragged fan.
                for k in 1..4 {
                    let t = 0.25 + k as f32 * 0.18;
                    let p = root.lerp(tip, t) + Vec3::Y * len * 0.05;
                    for s in [-1.0f32, 1.0] {
                        let q = p + (side * s * 0.75 + dir * 0.6).normalize() * len * (0.50 - 0.36 * t) - Vec3::Y * len * 0.10;
                        m.tri(p, q, p + dir * len * 0.16);
                    }
                }
            }
            m.mat(Mat::Snow);
            let up = vec3(0., 0.035 * scale, 0.);
            let cover = r.range(0.45, 0.9);
            let (a1, b1, c1) = (root.lerp(mid, 0.45) + up, mid.lerp(mid + side * wid, cover * 0.8) + up, mid.lerp(tip, cover) + up);
            let b2 = mid.lerp(mid - side * wid, cover * 0.8) + up;
            m.tri(a1, b1, c1).tri(a1, c1, b2);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_arch_closes_at_its_crown() {
        assert_eq!(arch_half_width(HEARTH_TOP), OPEN_HALF);
        assert!(arch_half_width(OPEN_SPRING + OPEN_RISE * 0.9) < OPEN_HALF * 0.5);
        assert_eq!(arch_half_width(OPEN_SPRING + OPEN_RISE), 0.0);
    }

    #[test]
    fn window_bases_point_into_the_room() {
        for w in WINDOWS {
            assert!(w.right.cross(Vec3::Y).distance(w.inward) < 1e-6);
            assert!(w.inward.dot(-vec3(w.center.x, 0., w.center.z)) > 0.0);
        }
    }
}
