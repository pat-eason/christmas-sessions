//! The fir, and everything that hangs on it. Coordinates are relative to the
//! foot of the trunk.

use super::{
    material::Mat,
    mesh::{Mesh, spline},
    rng::{Rng, fbm},
};
use glam::{Affine3A, Mat3A, Quat, Vec3, vec3};
use serde::{Deserialize, Serialize};
use std::f32::consts::{PI, TAU};

pub const TREE_POS: Vec3 = vec3(0.78, 0.0, -1.62);
pub const SKIRT_Y: f32 = 0.40;
pub const CROWN_Y: f32 = 2.30;
pub const MAX_RADIUS: f32 = 0.92;
pub const BULB_COUNT: usize = 440;
pub const TWIG_KINDS: usize = 3;
/// Sprigs packed inside the canopy, behind the outer boughs. They fill the
/// gaps a real tree never shows, so the inside reads as deep, shadowed green.
pub const FILL_COUNT: usize = 7200;

/// Radius of the foliage silhouette at height `y`.
pub fn radius_at(y: f32) -> f32 {
    let t = ((y - SKIRT_Y) / (CROWN_Y - SKIRT_Y)).clamp(0.0, 1.0);
    let flare = (t / 0.05).min(1.0) * 0.12 + 0.88;
    (MAX_RADIUS * (1.0 - t).powf(0.92) * flare).max(0.03)
}

pub struct Twig {
    pub kind: usize,
    pub xf: Affine3A,
    pub shade: f32,
}

#[derive(Clone, Copy)]
pub struct Site {
    pub pos: Vec3,
    /// Horizontal direction away from the trunk.
    pub out: Vec3,
}

pub struct Tree {
    pub wood: Mesh,
    pub twigs: Vec<Twig>,
    /// Lighter sprigs deep in the canopy; see [`FILL_COUNT`].
    pub fill: Vec<Twig>,
    /// Ends of the main boughs, where ornaments hang.
    pub tips: Vec<Site>,
}

pub fn grow() -> Tree {
    let mut r = Rng::new(4242);
    let mut wood = Mesh::new();
    let mut twigs = Vec::new();
    let mut tips = Vec::new();

    wood.mat(Mat::Bark).shade(0.8);
    let trunk: Vec<Vec3> = (0..=24)
        .map(|i| {
            let y = i as f32 / 24.0 * (CROWN_Y - 0.06);
            vec3(fbm(vec3(0., y * 0.8, 1.)) * 0.02, y, fbm(vec3(4., y * 0.8, 1.)) * 0.02)
        })
        .collect();
    wood.tube(&trunk, |t| 0.052 * (1.0 - t).powf(0.8) + 0.005, 14);

    let whorls = 31;
    let mut spin = 0.0;
    for i in 0..whorls {
        let t = i as f32 / (whorls - 1) as f32;
        let y = SKIRT_Y + 0.03 + (CROWN_Y - SKIRT_Y - 0.1) * t.powf(0.94);
        let n = (8.0 + 9.5 * (1.0 - t)) as usize;
        spin += 2.4;
        for k in 0..n {
            let a = spin + (k as f32 + r.pm(0.22)) / n as f32 * TAU;
            let out = vec3(a.cos(), 0.0, a.sin());
            let side = vec3(-out.z, 0.0, out.x);
            // Short filler boughs keep the silhouette from looking combed.
            let filler = k % 3 == 2;
            let len = radius_at(y) * if filler { r.range(0.6, 0.85) } else { r.range(0.9, 1.06) };
            let lift = 0.10 + 0.55 * t.powf(1.6);
            let sag = 0.30 * (1.0 - t) + 0.04;
            let root = vec3(0.0, y + r.pm(0.03), 0.0);
            let bough = |s: f32| {
                root + out * len * s
                    + Vec3::Y * len * (lift * s - sag * s * s + 0.10 * s.powi(4))
                    + side * len * 0.05 * (s * 3.0 + a).sin() * s
            };
            let path: Vec<Vec3> = (0..=8).map(|j| bough(j as f32 / 8.0)).collect();
            wood.mat(Mat::Bark).shade(0.75);
            wood.tube(&path, |s| (0.0095 * len.sqrt() + 0.003) * (1.0 - 0.8 * s), 6);

            let dir_at = |s: f32| (bough((s + 0.04).min(1.0)) - bough(s - 0.04)).normalize();
            // Needles straight along the bough.
            let mut s = (0.10 / len).max(0.16);
            while s < 1.0 {
                place(&mut twigs, &mut r, bough(s), dir_at(s), depth(s), 0.9);
                s += 0.075 / len;
            }
            place(&mut twigs, &mut r, bough(0.97), dir_at(0.95), 1.0, 0.8);
            // Side shoots, alternating and shortening towards the tip.
            let mut s = (0.12 / len).max(0.2);
            let mut flip = if r.f() < 0.5 { 1.0 } else { -1.0 };
            while s < 0.97 {
                flip = -flip;
                let reach = len * 0.50 * (1.0 - s) + 0.055;
                let d0 = dir_at(s);
                let d = (d0 * 0.72 + side * flip * 0.85 + Vec3::Y * r.range(-0.12, 0.12)).normalize();
                let p0 = bough(s);
                wood.mat(Mat::Twig);
                let tip = p0 + d * reach - Vec3::Y * reach * 0.12;
                wood.rod(p0, tip, 0.0022, 4);
                let mut q = 0.03;
                while q < reach {
                    let f = q / reach;
                    let p = p0.lerp(tip, f);
                    let size = r.range(0.75, 1.0);
                    place(&mut twigs, &mut r, p, (tip - p0).normalize(), depth(s + 0.2 * f), size);
                    q += 0.066;
                }
                s += 0.052 / len;
            }
            if !filler && len > 0.12 {
                tips.push(Site { pos: bough(0.93), out });
            }
        }
    }
    // Leader.
    for k in 0..7 {
        place(&mut twigs, &mut r, vec3(0., CROWN_Y - 0.28 + k as f32 * 0.036, 0.), Vec3::Y, 1.0, 0.75);
    }
    let fill = fill(&mut Rng::new(777));
    Tree { wood, twigs, fill, tips }
}

/// Scatters sprigs through the inner shell of the cone, evenly by volume.
fn fill(r: &mut Rng) -> Vec<Twig> {
    let mut out = Vec::with_capacity(FILL_COUNT);
    while out.len() < FILL_COUNT {
        let y = r.range(SKIRT_Y + 0.02, CROWN_Y - 0.16);
        let rad = radius_at(y);
        if r.f() > (rad / MAX_RADIUS).powi(2) {
            continue;
        }
        let a = r.f() * TAU;
        let out_dir = vec3(a.cos(), 0.0, a.sin());
        let side = vec3(-out_dir.z, 0.0, out_dir.x);
        // Mostly the band just under the outer needles, thinning towards the trunk.
        let k = r.range(0.0, 1.0).powf(0.6);
        let reach = rad * (0.30 + 0.58 * k);
        let p = out_dir * reach + Vec3::Y * (y + r.pm(0.02));
        let dir = (out_dir * 0.85 + Vec3::Y * r.range(-0.05, 0.45) + side * r.pm(0.6)).normalize();
        let size = r.range(0.9, 1.25);
        place(&mut out, r, p, dir, 0.32 + 0.38 * k, size);
    }
    out
}

/// Foliage near the trunk is older and darker.
fn depth(s: f32) -> f32 {
    0.45 + 0.6 * s.clamp(0.0, 1.0).powf(1.3)
}

fn place(out: &mut Vec<Twig>, r: &mut Rng, p: Vec3, dir: Vec3, shade: f32, size: f32) {
    let up = if dir.y.abs() > 0.95 { Vec3::X } else { Vec3::Y };
    let z = dir.cross(up).normalize();
    let y = z.cross(dir);
    let basis = Mat3A::from_cols(dir.into(), y.into(), z.into());
    let roll = Mat3A::from_rotation_x(r.pm(0.5));
    let mut xf = Affine3A::from_mat3(glam::Mat3::from(basis * roll * Mat3A::from_diagonal(Vec3::splat(size * r.range(0.85, 1.12)))));
    xf.translation = p.into();
    out.push(Twig { kind: r.u32() as usize % TWIG_KINDS, xf, shade: shade * r.range(0.8, 1.2) });
}

/// One sprig of needles along +X. `coarse` builds the stand-in used by rays:
/// fewer, wider needles with the same overall coverage.
pub fn twig(kind: usize, coarse: bool) -> Mesh {
    if coarse { needles(kind, 11, 0.0105, true) } else { needles(kind, 150, 0.00125, false) }
}

/// The same sprig with fewer, single-triangle needles, for the inner fill
/// that is only ever seen through gaps and in shadow.
pub fn twig_fill(kind: usize) -> Mesh {
    needles(kind, 56, 0.0034, true)
}

fn needles(kind: usize, n: usize, width: f32, coarse: bool) -> Mesh {
    let mut m = Mesh::new();
    let mut r = Rng::new(900 + kind as u64);
    let len = 0.115;
    m.mat(Mat::Twig).at(Vec3::ZERO);
    if !coarse {
        m.rod(Vec3::ZERO, vec3(len, 0.0, 0.0), 0.0016, 4);
    }
    m.mat(Mat::Needle);
    for i in 0..n {
        let t = (i as f32 + r.f()) / n as f32;
        // Needles sweep to the sides and up, few point straight down.
        let a = r.range(-0.30 * PI, 1.30 * PI);
        let radial = vec3(0.0, a.sin(), a.cos());
        let lean = 0.55 + 0.55 * t;
        let dir = (radial + Vec3::X * lean).normalize();
        let l = r.range(0.017, 0.025) * (1.0 - 0.25 * t) * if n <= 11 { 1.1 } else { 1.0 };
        let p = vec3(t * len, 0.0, 0.0);
        let w = dir.cross(radial).normalize_or(Vec3::Z) * width;
        let mid = p + dir * l * 0.45;
        let tip = p + dir * l + vec3(0.0, -0.0012, 0.0);
        let fresh = 0.72 + 0.65 * t * r.f() + r.pm(0.14);
        m.color(fresh * (0.92 + 0.3 * t), fresh, fresh * 0.95);
        if coarse {
            m.tri(p - w * 0.5, mid + w, tip);
        } else {
            m.tri(p, mid + w, mid - w).tri(mid - w, mid + w, tip);
        }
    }
    // Shade needles as a soft tuft rather than as flat blades.
    for v in &mut m.verts {
        let p = Vec3::from(v.pos);
        let tuft = (p - vec3(p.x - 0.006, -0.004, 0.0)).normalize_or(Vec3::Y);
        let blade = super::mesh::unpack_normal(v.normal);
        let blade = if blade.dot(tuft) < 0.0 { -blade } else { blade };
        v.normal = super::mesh::pack_normal((tuft * 0.72 + blade * 0.5).normalize_or(Vec3::Y));
    }
    m
}

/// All foliage as one coarse mesh for rays. A single acceleration structure
/// traces several times faster than thousands of overlapping sprig instances.
pub fn ray_proxy(tree: &Tree) -> Mesh {
    let kinds: Vec<Mesh> = (0..TWIG_KINDS).map(|k| twig(k, true)).collect();
    let mut m = Mesh::new();
    for t in tree.twigs.iter().chain(&tree.fill) {
        let from = m.verts.len();
        m.append(&kinds[t.kind], t.xf);
        for v in &mut m.verts[from..] {
            v.color = super::mesh::pack_color(Vec3::splat(t.shade), 1.0);
        }
    }
    m
}

pub struct LightString {
    /// Socket position and the direction each bulb points.
    pub bulbs: Vec<Site>,
    pub wire: Mesh,
}

/// A single string wound from the skirt to the crown.
pub fn light_string() -> LightString {
    let mut r = Rng::new(31);
    let turns = 12.5;
    // Walk the spiral at a constant arc length.
    let samples = 6000;
    let at = |t: f32| {
        let y = SKIRT_Y + 0.03 + (CROWN_Y - SKIRT_Y - 0.11) * t;
        let a = t.powf(1.12) * turns * TAU;
        let depth = 0.89 + 0.10 * fbm(vec3(a * 1.7, y * 6.0, 0.0));
        vec3(a.cos(), 0.0, a.sin()) * radius_at(y) * depth
            + Vec3::Y * (y - 0.09 * radius_at(y) + 0.02 * fbm(vec3(a * 2.3, 7.0, 0.0)))
    };
    let pts: Vec<Vec3> = (0..=samples).map(|i| at(i as f32 / samples as f32)).collect();
    let total: f32 = pts.windows(2).map(|w| w[0].distance(w[1])).sum();
    let step = total / BULB_COUNT as f32;
    let mut bulbs = Vec::with_capacity(BULB_COUNT);
    let mut run = step * 0.5;
    for w in pts.windows(2) {
        run += w[0].distance(w[1]);
        if run >= step && bulbs.len() < BULB_COUNT {
            run -= step;
            let out = vec3(w[0].x, 0.0, w[0].z).normalize();
            let side = vec3(-out.z, 0.0, out.x);
            let dir = (out + Vec3::Y * r.range(0.1, 1.1) + side * r.pm(0.7)).normalize();
            bulbs.push(Site { pos: w[0], out: dir });
        }
    }
    let mut wire = Mesh::new();
    wire.mat(Mat::Wire);
    wire.tube(&pts.iter().step_by(5).copied().collect::<Vec<_>>(), |_| 0.0016, 4);
    LightString { bulbs, wire }
}

/// The kinds of bulb a string can carry.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default, Hash)]
pub enum BulbKind {
    #[default]
    GlassIncandescent,
    GlassLed,
    Large,
    Small,
    Globe,
    Frosted,
}

impl BulbKind {
    pub const ALL: [BulbKind; 6] = [BulbKind::GlassIncandescent, BulbKind::GlassLed, BulbKind::Large, BulbKind::Small, BulbKind::Globe, BulbKind::Frosted];
    pub fn label(self) -> &'static str {
        match self {
            BulbKind::GlassIncandescent => "Glass incandescent",
            BulbKind::GlassLed => "Glass LED",
            BulbKind::Large => "Large bulbs",
            BulbKind::Small => "Small bulbs",
            BulbKind::Globe => "Glass bulbs",
            BulbKind::Frosted => "Frosted bulbs",
        }
    }
    /// Radius of the glowing part, for light sampling and lens effects.
    pub fn radius(self) -> f32 {
        match self {
            BulbKind::GlassIncandescent | BulbKind::GlassLed => 0.0125,
            BulbKind::Large => 0.018,
            BulbKind::Small => 0.0055,
            BulbKind::Globe | BulbKind::Frosted => 0.0165,
        }
    }
    /// Distance from the socket to the middle of the glass.
    pub fn reach(self) -> f32 {
        match self {
            BulbKind::GlassIncandescent | BulbKind::GlassLed => 0.026,
            BulbKind::Large => 0.036,
            BulbKind::Small => 0.016,
            BulbKind::Globe | BulbKind::Frosted => 0.028,
        }
    }
    /// How the glass colours its light: filaments run warm, LEDs pure.
    pub fn shade(self, c: Vec3) -> Vec3 {
        let l = c.max_element();
        if l <= 0.0 {
            // Off stays off.
            return Vec3::ZERO;
        }
        match self {
            BulbKind::GlassLed => (c / l).powf(1.6) * l,
            BulbKind::GlassIncandescent | BulbKind::Globe | BulbKind::Small => c.lerp(vec3(1.0, 0.6, 0.26) * l, 0.12),
            BulbKind::Large | BulbKind::Frosted => c.lerp(Vec3::splat(l), 0.05),
        }
    }
}

/// One bulb pointing along +Y, socket at the origin.
pub fn bulb(kind: BulbKind) -> Mesh {
    let mut m = Mesh::new();
    let socket = |m: &mut Mesh, r: f32, h: f32| {
        m.mat(Mat::Wire).at(Vec3::ZERO);
        m.lathe(&[(0.0, 0.0), (r * 0.8, 0.0), (r, h * 0.3), (r, h), (r * 0.9, h), (0.0, h)], 12);
    };
    match kind {
        BulbKind::GlassIncandescent | BulbKind::GlassLed | BulbKind::Large => {
            let (s, mat, facets) = match kind {
                BulbKind::Large => (1.42, Mat::BulbPaint, 24),
                BulbKind::GlassLed => (1.0, Mat::BulbLed, 10),
                _ => (1.0, Mat::Bulb, 14),
            };
            socket(&mut m, 0.0062 * s, 0.013 * s);
            m.mat(mat).at(vec3(0., 0.012 * s, 0.));
            let profile = [(0.0055, 0.0), (0.0088, 0.004), (0.0104, 0.009), (0.0100, 0.015), (0.0080, 0.0215), (0.0048, 0.027), (0.0018, 0.0302), (0.0, 0.0308)];
            m.lathe(&profile.map(|(r, y)| (r * s, y * s)), facets);
        }
        BulbKind::Small => {
            m.mat(Mat::Wire).at(Vec3::ZERO);
            m.lathe(&[(0.0, 0.0), (0.0035, 0.0), (0.0042, 0.004), (0.0038, 0.0085), (0.0, 0.0085)], 10);
            m.mat(Mat::BulbMini).at(vec3(0., 0.008, 0.));
            m.lathe(&[(0.0026, 0.0), (0.0034, 0.003), (0.0032, 0.010), (0.0022, 0.0145), (0.0, 0.0158)], 10);
        }
        BulbKind::Globe | BulbKind::Frosted => {
            socket(&mut m, 0.0058, 0.012);
            m.mat(if kind == BulbKind::Globe { Mat::BulbGlobe } else { Mat::BulbFrost }).at(vec3(0., 0.028, 0.));
            m.lathe(&(0..=14).map(|i| {
                let a = i as f32 / 14.0 * std::f32::consts::PI;
                // A globe on a short neck.
                let r = (a.sin() * 0.0165).max(if i == 0 { 0.0045 } else { 0.0 });
                (r, -a.cos() * 0.0165)
            }).collect::<Vec<_>>(), 24);
        }
    }
    m
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Hash)]
pub enum Ornament {
    Ball,
    Snowflake,
    Banded,
    Swirl,
    Matte,
    Finial,
    Teardrop,
    Bell,
    Icicle,
    Star,
    Pinecone,
    CandyCane,
}

impl Ornament {
    pub const ALL: [Ornament; 12] = [
        Ornament::Ball, Ornament::Snowflake, Ornament::Banded, Ornament::Swirl, Ornament::Matte, Ornament::Finial,
        Ornament::Teardrop, Ornament::Bell, Ornament::Icicle, Ornament::Star, Ornament::Pinecone, Ornament::CandyCane,
    ];
    pub fn label(self) -> &'static str {
        match self {
            Ornament::Ball => "Glass ball",
            Ornament::Snowflake => "Snowflake ball",
            Ornament::Banded => "Banded ball",
            Ornament::Swirl => "Swirl ball",
            Ornament::Matte => "Matte ball",
            Ornament::Finial => "Finial",
            Ornament::Teardrop => "Teardrop",
            Ornament::Bell => "Bell",
            Ornament::Icicle => "Icicle",
            Ornament::Star => "Tin star",
            Ornament::Pinecone => "Pinecone",
            Ornament::CandyCane => "Candy cane",
        }
    }
}

/// Origin is the hanging point; the body hangs below it.
pub fn ornament(kind: Ornament) -> Mesh {
    let mut m = Mesh::new();
    let cap = |m: &mut Mesh, y: f32, r: f32| {
        m.mat(Mat::Gold).at(vec3(0., y, 0.));
        m.lathe(&[(r * 1.15, -0.004), (r * 1.1, -0.001), (r, 0.0), (r, 0.009), (r * 0.8, 0.0115), (0.0, 0.0125)], 18);
        // Wire loop, then the hook up into the branch.
        let ring: Vec<Vec3> = (0..=12).map(|i| {
            let a = i as f32 / 12.0 * TAU;
            vec3(a.cos() * 0.0055, 0.0165 + a.sin() * 0.0055, 0.0)
        }).collect();
        m.tube(&ring, |_| 0.0009, 5);
        m.at(Vec3::ZERO);
        let hook = spline(&[vec3(0., y + 0.021, 0.), vec3(0.002, y * 0.5 + 0.01, 0.), vec3(0., 0.004, 0.001), vec3(-0.006, 0.0, 0.002)], 4);
        m.tube(&hook, |_| 0.0007, 4);
    };
    let ball = |m: &mut Mesh, mat: Mat, r: f32| {
        cap(m, -0.034, r * 0.26);
        m.mat(mat).at(vec3(0., -0.032 - r, 0.)).sphere(r, 40);
    };
    match kind {
        Ornament::Ball => ball(&mut m, Mat::Glass, 0.036),
        Ornament::Snowflake => ball(&mut m, Mat::GlassSnow, 0.040),
        Ornament::Banded => ball(&mut m, Mat::GlassBands, 0.038),
        Ornament::Swirl => ball(&mut m, Mat::GlassSwirl, 0.038),
        Ornament::Matte => ball(&mut m, Mat::GlassMatte, 0.034),
        Ornament::Finial => {
            cap(&mut m, -0.032, 0.008);
            m.mat(Mat::GlassBands).at(vec3(0., -0.03, 0.));
            lathe01(&mut m, &[(0.0, -0.15), (0.002, -0.13), (0.005, -0.10), (0.014, -0.088), (0.036, -0.062), (0.041, -0.05), (0.036, -0.038), (0.014, -0.018), (0.008, -0.008), (0.0075, 0.0)]);
        }
        Ornament::Teardrop => {
            cap(&mut m, -0.032, 0.0085);
            m.mat(Mat::GlassSwirl).at(vec3(0., -0.03, 0.));
            lathe01(&mut m, &[(0.0, -0.128), (0.004, -0.118), (0.013, -0.098), (0.025, -0.07), (0.0315, -0.045), (0.030, -0.026), (0.022, -0.011), (0.012, -0.002), (0.008, 0.0)]);
        }
        Ornament::Bell => {
            cap(&mut m, -0.03, 0.007);
            m.mat(Mat::Glass).at(vec3(0., -0.028, 0.));
            m.lathe(&[(0.024, -0.055), (0.034, -0.062), (0.036, -0.059), (0.030, -0.048), (0.024, -0.030), (0.021, -0.014), (0.013, -0.003), (0.0, 0.0)], 32);
            m.mat(Mat::Gold).at(vec3(0., -0.092, 0.)).sphere(0.0085, 14);
        }
        Ornament::Icicle => {
            cap(&mut m, -0.026, 0.0055);
            m.mat(Mat::Silver).at(Vec3::ZERO);
            for s in 0..2 {
                let path: Vec<Vec3> = (0..=48).map(|i| {
                    let t = i as f32 / 48.0;
                    let a = t * 26.0 + s as f32 * PI;
                    vec3(a.cos(), 0., a.sin()) * 0.0055 * (1.0 - t * 0.85) + vec3(0., -0.026 - t * 0.13, 0.)
                }).collect();
                m.tube(&path, |t| 0.0038 * (1.0 - t * 0.75), 7);
            }
        }
        Ornament::Star => {
            m.mat(Mat::Pewter).at(vec3(0., -0.068, 0.));
            star(&mut m, 5, 0.046, 0.019, 0.009);
            m.mat(Mat::Gold).at(Vec3::ZERO).rod(vec3(0., -0.024, 0.), Vec3::ZERO, 0.0008, 4);
        }
        Ornament::Pinecone => {
            cap(&mut m, -0.022, 0.006);
            pinecone(&mut m, vec3(0., -0.02, 0.), 0.075, true);
        }
        Ornament::CandyCane => {
            let mut path: Vec<Vec3> = (0..=10).map(|i| vec3(0.0, -0.115 + i as f32 * 0.0085, 0.0)).collect();
            path.extend((1..=12).map(|i| {
                let a = PI - i as f32 / 12.0 * PI * 1.05;
                vec3(0.017 + a.cos() * 0.017, -0.03 + a.sin() * 0.017, 0.0)
            }));
            let dense = spline(&path, 4);
            let start = m.verts.len();
            m.mat(Mat::Ceramic).at(Vec3::ZERO).tube(&dense, |_| 0.0058, 14);
            // Spiral stripes, painted per vertex.
            for v in &mut m.verts[start..] {
                let phase = v.uv[0] * 62.0 + v.uv[1] / 0.0058 / TAU;
                let red = phase.rem_euclid(1.0) < 0.5;
                v.material = Mat::PaintFix as u32;
                v.color = super::mesh::pack_color(if red { vec3(1.1, 0.04, 0.04) } else { vec3(1.8, 1.9, 2.0) }, 1.0);
            }
        }
    }
    m
}

/// Lathe with `v` normalised to 0..1, as the ornament patterns expect.
fn lathe01(m: &mut Mesh, profile: &[(f32, f32)]) {
    let pts: Vec<Vec3> = profile.iter().map(|p| vec3(p.0, p.1, 0.)).collect();
    let fine: Vec<(f32, f32)> = spline(&pts, 4).iter().map(|p| (p.x.max(0.0), p.y)).collect();
    let start = m.verts.len();
    m.lathe(&fine, 36);
    let len = m.verts[start..].iter().fold(0f32, |a, v| a.max(v.uv[1]));
    for v in &mut m.verts[start..] {
        v.uv[1] /= len;
    }
}

/// Faceted star in the XY plane.
pub fn star(m: &mut Mesh, points: usize, outer: f32, inner: f32, depth: f32) {
    for side in [1.0f32, -1.0] {
        let c = vec3(0., 0., depth * side);
        for i in 0..points * 2 {
            let p = |k: usize| {
                let a = PI / 2.0 + k as f32 * PI / points as f32;
                let r = if k % 2 == 0 { outer } else { inner };
                vec3(a.cos() * r, a.sin() * r, 0.0)
            };
            if side > 0.0 { m.tri(c, p(i), p(i + 1)); } else { m.tri(c, p(i + 1), p(i)); }
        }
    }
}

pub fn pinecone(m: &mut Mesh, top: Vec3, len: f32, hang: bool) {
    let mut r = Rng::new(5);
    let sgn = if hang { -1.0 } else { 1.0 };
    m.mat(Mat::Twig).at(top);
    let n = 90;
    for i in 0..n {
        let t = i as f32 / n as f32;
        let a = i as f32 * 2.399_963;
        let rad = len * 0.30 * (PI * (t * 0.86 + 0.14)).sin().powf(0.7);
        let out = vec3(a.cos(), 0., a.sin());
        let side = vec3(-out.z, 0., out.x);
        let y = sgn * len * (0.04 + 0.92 * t);
        let root = out * rad * 0.25 + Vec3::Y * y;
        let tip = out * rad + Vec3::Y * (y + sgn * len * 0.035);
        let w = side * len * 0.085 * (1.0 - t * 0.4);
        let k = r.range(1.1, 2.0);
        m.color(k * 1.1, k * 0.95, k * 0.85);
        m.tri(root, tip - w, tip + w);
        let lip = tip + Vec3::Y * sgn * len * 0.02 + out * 0.0015;
        m.color(1.9, 1.7, 1.5).tri(tip - w, lip, tip + w);
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Garland {
    None,
    GoldBeads,
    Cranberry,
    Ribbon,
    Tinsel,
}

impl Garland {
    pub const ALL: [Garland; 5] = [Garland::None, Garland::GoldBeads, Garland::Cranberry, Garland::Ribbon, Garland::Tinsel];
    pub fn label(self) -> &'static str {
        match self {
            Garland::None => "None",
            Garland::GoldBeads => "Gold beads",
            Garland::Cranberry => "Popcorn & cranberry",
            Garland::Ribbon => "Tartan ribbon",
            Garland::Tinsel => "Tinsel",
        }
    }
}

/// Swags drape between boughs, between the turns of the light string.
pub fn garland(kind: Garland) -> Option<Mesh> {
    let turns = 6.5;
    let swags = 46.0;
    let at = |t: f32| {
        let y = SKIRT_Y + 0.10 + (CROWN_Y - SKIRT_Y - 0.24) * t;
        let a = 1.1 + t.powf(1.08) * turns * TAU;
        let dip = (t * swags).fract();
        // Rounded at the pins, so the band drapes instead of zig-zagging.
        let sag = (0.5 - 0.5 * (dip * TAU).cos()) * 0.75 + dip * (1.0 - dip);
        let rad = radius_at(y) * (1.015 + 0.02 * sag) + 0.012;
        vec3(a.cos() * rad, y - 0.042 * sag * (0.4 + radius_at(y)), a.sin() * rad)
    };
    let n = 2600;
    let path: Vec<Vec3> = (0..=n).map(|i| at(i as f32 / n as f32)).collect();
    let mut m = Mesh::new();
    match kind {
        Garland::None => return None,
        Garland::GoldBeads | Garland::Cranberry => {
            let gap = if kind == Garland::GoldBeads { 0.0125 } else { 0.0165 };
            let mut r = Rng::new(8);
            let (mut run, mut i) = (0.0, 0);
            for w in path.windows(2) {
                run += w[0].distance(w[1]);
                if run < gap {
                    continue;
                }
                run = 0.0;
                i += 1;
                m.at(w[0]);
                if kind == Garland::GoldBeads {
                    m.mat(Mat::Gold).sphere(if i % 9 == 0 { 0.0078 } else { 0.0052 }, 10);
                } else if i % 4 == 0 {
                    m.mat(Mat::PlainFix).color(0.75, 0.02, 0.03).sphere(0.0078, 10);
                } else {
                    let seed = r.f() * 99.0;
                    m.mat(Mat::LinenFix).color(1.75, 1.6, 1.25);
                    m.soft_box(Vec3::splat(0.0165), 0.007, [3, 3, 3], |p, n| p + n * 0.0034 * fbm(p * 260.0 + seed));
                }
            }
        }
        Garland::Ribbon => {
            m.mat(Mat::TartanFix);
            let coarse: Vec<Vec3> = path.iter().step_by(3).copied().collect();
            m.ribbon(&coarse, 0.036, |k| {
                let out = vec3(coarse[k].x, 0., coarse[k].z).normalize_or(Vec3::X);
                // The band rolls gently so it catches light along its length.
                let a = 0.35 * (k as f32 * 0.09).sin();
                Vec3::Y * a.cos() + out * a.sin()
            });
        }
        Garland::Tinsel => {
            m.mat(Mat::Tinsel);
            let mut r = Rng::new(77);
            for w in path.windows(2) {
                for _ in 0..5 {
                    let a = r.f() * TAU;
                    let t = (w[1] - w[0]).normalize();
                    let side = t.any_orthonormal_vector();
                    let d = side * a.cos() + t.cross(side) * a.sin();
                    let l = r.range(0.012, 0.024);
                    let c = w[0].lerp(w[1], r.f());
                    let e = t * 0.0014;
                    m.tri(c - e, c + e, c + d * l + t * r.pm(0.006));
                }
            }
        }
    }
    Some(m)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Topper {
    None,
    Moravian,
    FivePoint,
    Snowflake,
    Bow,
}

impl Topper {
    pub const ALL: [Topper; 5] = [Topper::None, Topper::Moravian, Topper::FivePoint, Topper::Snowflake, Topper::Bow];
    pub fn label(self) -> &'static str {
        match self {
            Topper::None => "None",
            Topper::Moravian => "Moravian star",
            Topper::FivePoint => "Glowing star",
            Topper::Snowflake => "Crystal snowflake",
            Topper::Bow => "Velvet bow",
        }
    }
    pub fn glows(self) -> bool {
        matches!(self, Topper::Moravian | Topper::FivePoint | Topper::Snowflake)
    }
}

/// Built around its own centre; place it at [`topper_center`].
pub fn topper(kind: Topper) -> Option<Mesh> {
    let mut m = Mesh::new();
    match kind {
        Topper::None => return None,
        Topper::Moravian => {
            // Spikes over the faces of an icosahedron plus its vertices.
            let g = (1.0 + 5f32.sqrt()) / 2.0;
            let mut dirs = vec![];
            for a in [-1.0f32, 1.0] {
                for b in [-g, g] {
                    dirs.extend([vec3(0., a, b), vec3(a, b, 0.), vec3(b, 0., a)]);
                }
            }
            for d in dirs {
                let d = d.normalize();
                let s = d.any_orthonormal_vector();
                let t = d.cross(s);
                let len = if d.y < -0.7 { 0.07 } else { 0.155 };
                m.mat(Mat::Bulb);
                let ring = |k: usize| {
                    let a = k as f32 / 4.0 * TAU;
                    d * 0.026 + (s * a.cos() + t * a.sin()) * 0.026
                };
                for k in 0..4 {
                    m.mat(Mat::Bulb).tri(ring(k), ring(k + 1), d * len);
                    m.mat(Mat::Gold).rod(ring(k), d * len, 0.0011, 4);
                }
            }
            m.mat(Mat::Bulb).sphere(0.029, 20);
            m.mat(Mat::Gold).rod(vec3(0., -0.13, 0.), vec3(0., -0.02, 0.), 0.009, 10);
        }
        Topper::FivePoint => {
            m.mat(Mat::Bulb);
            star(&mut m, 5, 0.118, 0.05, 0.026);
            m.mat(Mat::Gold);
            for i in 0..10 {
                let p = |k: usize| {
                    let a = PI / 2.0 + k as f32 * PI / 5.0;
                    let r = if k % 2 == 0 { 0.121 } else { 0.0515 };
                    vec3(a.cos() * r, a.sin() * r, 0.0)
                };
                m.rod(p(i), p(i + 1), 0.0035, 6);
            }
            m.rod(vec3(0., -0.13, 0.), vec3(0., -0.04, 0.), 0.009, 10);
        }
        Topper::Snowflake => {
            for i in 0..6 {
                let a = i as f32 / 6.0 * TAU + PI / 2.0;
                let d = vec3(a.cos(), a.sin(), 0.);
                let s = vec3(-d.y, d.x, 0.);
                m.mat(Mat::Silver).rod(Vec3::ZERO, d * 0.125, 0.0042, 8);
                for (at, l) in [(0.045, 0.028), (0.075, 0.036), (0.1, 0.022)] {
                    for k in [-1.0, 1.0] {
                        m.rod(d * at, d * (at + l * 0.7) + s * k * l, 0.003, 6);
                    }
                }
                m.mat(Mat::Bulb).at(d * 0.128).sphere(0.0085, 12);
                m.at(Vec3::ZERO);
            }
            m.mat(Mat::Bulb).sphere(0.015, 16);
            m.mat(Mat::Silver).rod(vec3(0., -0.14, 0.), vec3(0., -0.02, 0.), 0.007, 10);
        }
        Topper::Bow => {
            m.mat(Mat::SatinFix).color(0.95, 0.03, 0.04);
            for s in [-1.0f32, 1.0] {
                for (tilt, size) in [(0.25, 0.12), (-0.15, 0.1)] {
                    let path: Vec<Vec3> = (0..=24).map(|i| {
                        let t = i as f32 / 24.0 * TAU;
                        let q = Quat::from_rotation_z(s * tilt);
                        q * vec3(s * size * 0.5 * (1.0 - t.cos()), size * 0.32 * t.sin(), 0.0)
                    }).collect();
                    m.ribbon(&path, 0.05, |_| Vec3::Z);
                }
                let tail = spline(&[Vec3::ZERO, vec3(s * 0.03, -0.07, 0.04), vec3(s * 0.05, -0.16, 0.07), vec3(s * 0.085, -0.25, 0.11)], 6);
                m.ribbon(&tail, 0.045, |_| vec3(1.0, 0.25 * s, 0.0).normalize());
            }
            m.rbox(vec3(0.036, 0.042, 0.06), 0.015);
        }
    }
    Some(m)
}

pub fn topper_center(kind: Topper) -> Vec3 {
    vec3(0., CROWN_Y + if kind == Topper::Bow { 0.02 } else { 0.115 }, 0.)
}

/// Galvanised collar with a fabric lining, hiding the stand.
pub fn stand() -> Mesh {
    let mut m = Mesh::new();
    m.mat(Mat::Wicker).color(1.0, 0.9, 0.8);
    m.lathe(&[(0.33, 0.0), (0.35, 0.02), (0.315, 0.2), (0.29, 0.235), (0.28, 0.232), (0.30, 0.2), (0.31, 0.05)], 48);
    m.mat(Mat::FurFix).color(1.5, 1.5, 1.5).at(vec3(0., 0.16, 0.));
    m.disc(0.3, 40);
    m
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_string_carries_every_bulb_inside_the_foliage() {
        let s = light_string();
        assert_eq!(s.bulbs.len(), BULB_COUNT);
        for b in &s.bulbs {
            assert!(vec3(b.pos.x, 0., b.pos.z).length() < MAX_RADIUS * 1.02);
        }
    }

    #[test]
    fn the_tree_clears_the_beams_and_the_wall() {
        let top = topper_center(Topper::Moravian).y + 0.155;
        assert!(top < super::super::room::BEAM_BOTTOM, "topper reaches {top}");
        assert!(TREE_POS.z - MAX_RADIUS > -super::super::room::HALF_Z);
    }

    #[test]
    fn there_are_enough_boughs_for_the_ornaments() {
        assert!(grow().tips.len() > 120);
    }
}
