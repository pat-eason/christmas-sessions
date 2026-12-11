//! Everything the user can place. Models face +Z with their origin where they
//! touch the surface they stand on (or hang from).

use super::{
    material::Mat,
    mesh::{Mesh, spline},
    rng::{Rng, fbm},
    tree,
};
use glam::{Affine3A, Quat, Vec3, vec3};
use std::f32::consts::{FRAC_PI_2, PI, TAU};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Category {
    Furniture,
    Rugs,
    Lights,
    Christmas,
    Cozy,
}

impl Category {
    pub const ALL: [Category; 5] = [Category::Furniture, Category::Rugs, Category::Lights, Category::Christmas, Category::Cozy];
    pub fn label(self) -> &'static str {
        match self {
            Category::Furniture => "Furniture",
            Category::Rugs => "Rugs",
            Category::Lights => "Lamps",
            Category::Christmas => "Christmas",
            Category::Cozy => "Cozy",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Surface {
    /// Stands on the floor only.
    Floor,
    /// Lies flat on the floor, under furniture.
    Rug,
    /// Stands on the floor or on top of other things.
    Anywhere,
    Wall,
}

/// A light an item carries, relative to its origin.
#[derive(Clone, Copy, Debug)]
pub struct Glow {
    pub pos: Vec3,
    /// Light leaves from a sphere of this radius, which must enclose the
    /// emitting geometry so that it does not shadow itself.
    pub radius: f32,
    pub color: [f32; 3],
    pub power: f32,
    pub candle: bool,
}

pub struct Item {
    pub key: &'static str,
    pub name: &'static str,
    pub category: Category,
    pub surface: Surface,
    pub tints: &'static [(&'static str, [f32; 3])],
    pub build: fn(&mut Mesh),
    pub glow: &'static [Glow],
}

const LAMP: [f32; 3] = [1.0, 0.60, 0.28];
const CANDLE: [f32; 3] = [1.0, 0.48, 0.16];

const fn lamp(y: f32, radius: f32, power: f32) -> Glow {
    Glow { pos: vec3(0., y, 0.), radius, color: LAMP, power, candle: false }
}
const fn candle(pos: Vec3, radius: f32, power: f32) -> Glow {
    Glow { pos, radius, color: CANDLE, power, candle: true }
}

type Tints = &'static [(&'static str, [f32; 3])];
const TARTANS: Tints = &[
    ("Red", [0.46, 0.030, 0.035]),
    ("Forest", [0.035, 0.16, 0.075]),
    ("Navy", [0.035, 0.065, 0.20]),
    ("Oat", [0.55, 0.43, 0.29]),
];
const LEATHERS: Tints = &[
    ("Chestnut", [0.20, 0.075, 0.032]),
    ("Espresso", [0.055, 0.030, 0.021]),
    ("Cognac", [0.36, 0.14, 0.045]),
    ("Forest", [0.030, 0.085, 0.050]),
];
const FABRICS: Tints = &[
    ("Cream", [0.72, 0.62, 0.48]),
    ("Holly", [0.40, 0.028, 0.030]),
    ("Pine", [0.045, 0.16, 0.085]),
    ("Slate", [0.14, 0.17, 0.20]),
];
const RUGS: Tints = &[
    ("Crimson", [0.36, 0.030, 0.030]),
    ("Midnight", [0.028, 0.045, 0.11]),
    ("Moss", [0.075, 0.13, 0.055]),
    ("Sand", [0.50, 0.36, 0.21]),
];
const FURS: Tints = &[("Ivory", [0.80, 0.74, 0.64]), ("Fawn", [0.40, 0.27, 0.16]), ("Charcoal", [0.09, 0.085, 0.08])];
const PAPERS: Tints = &[
    ("Red", [0.50, 0.022, 0.026]),
    ("Green", [0.030, 0.20, 0.085]),
    ("Gold", [0.62, 0.38, 0.11]),
    ("White", [0.80, 0.77, 0.70]),
    ("Blue", [0.045, 0.11, 0.30]),
];
const SHADES: Tints = &[("Linen", [0.86, 0.76, 0.60]), ("Amber", [0.80, 0.45, 0.17]), ("Red", [0.55, 0.06, 0.05])];
const PAINTS: Tints = &[
    ("Sage", [0.20, 0.31, 0.22]),
    ("Barn red", [0.33, 0.045, 0.035]),
    ("Cream", [0.70, 0.62, 0.48]),
    ("Blue", [0.07, 0.14, 0.22]),
];
const WAX: Tints = &[("Ivory", [0.86, 0.78, 0.62]), ("Red", [0.50, 0.022, 0.026]), ("Green", [0.035, 0.17, 0.075])];
const NONE: Tints = &[];

macro_rules! item {
    ($key:literal, $name:literal, $cat:ident, $surf:ident, $tints:expr, $build:expr $(, $glow:expr)*) => {
        Item { key: $key, name: $name, category: Category::$cat, surface: Surface::$surf, tints: $tints, build: $build, glow: &[$($glow),*] }
    };
}

pub static ITEMS: &[Item] = &[
    item!("sofa", "Plaid sofa", Furniture, Floor, TARTANS, sofa),
    item!("armchair", "Leather armchair", Furniture, Floor, LEATHERS, armchair),
    item!("rocker", "Rocking chair", Furniture, Floor, FABRICS, rocker),
    item!("ottoman", "Footstool", Furniture, Floor, LEATHERS, ottoman),
    item!("chest", "Painted chest table", Furniture, Floor, PAINTS, chest),
    item!("side-table", "Side table", Furniture, Floor, NONE, side_table),
    item!("bookcase", "Bookcase", Furniture, Floor, NONE, bookcase),
    item!("stool", "Log stool", Furniture, Floor, NONE, log_stool),
    item!("persian", "Persian rug", Rugs, Rug, RUGS, |m| { m.mat(Mat::Persian).rug(3.0, 2.0, 0.012); fringe(m, 3.0, 2.0); }),
    item!("stripes", "Woven runner", Rugs, Rug, RUGS, |m| { m.mat(Mat::Stripes).rug(2.4, 1.2, 0.009); fringe(m, 2.4, 1.2); }),
    item!("jute", "Jute rug", Rugs, Rug, &[("Natural", [0.50, 0.36, 0.20]), ("Dark", [0.26, 0.17, 0.09])], |m| { m.mat(Mat::Jute).rug(3.2, 2.2, 0.014); }),
    item!("round-rug", "Round braided rug", Rugs, Rug, RUGS, round_rug),
    item!("hide", "Sheepskin", Rugs, Rug, FURS, sheepskin),
    item!("floor-lamp", "Floor lamp", Lights, Floor, SHADES, floor_lamp, lamp(1.46, 0.215, 1.0)),
    item!("table-lamp", "Table lamp", Lights, Anywhere, SHADES, table_lamp, lamp(0.385, 0.165, 0.6)),
    item!("candles", "Pillar candles", Lights, Anywhere, WAX, candles, candle(vec3(0., 0.17, 0.), 0.06, 0.20)),
    item!("lantern", "Lantern", Lights, Anywhere, NONE, lantern, candle(vec3(0., 0.16, 0.), 0.012, 0.16)),
    item!("candlestick", "Candlestick", Lights, Anywhere, WAX, candlestick, candle(vec3(0., 0.375, 0.), 0.016, 0.10)),
    item!("gift", "Gift box", Christmas, Anywhere, PAPERS, |m| gift(m, vec3(0.30, 0.17, 0.24), 0, 0.0)),
    item!("gift-tall", "Tall gift", Christmas, Anywhere, PAPERS, |m| gift(m, vec3(0.19, 0.30, 0.19), 1, 0.0)),
    item!("gift-flat", "Flat gift", Christmas, Anywhere, PAPERS, |m| gift(m, vec3(0.36, 0.075, 0.27), 2, 0.0)),
    item!("gift-stack", "Stack of gifts", Christmas, Anywhere, PAPERS, gift_stack),
    item!("stocking", "Stocking", Christmas, Wall, PAPERS, stocking),
    item!("wreath", "Wreath", Christmas, Wall, PAPERS, wreath),
    item!("pine-garland", "Pine garland with lights", Christmas, Anywhere, NONE, pine_garland, Glow { pos: vec3(0., 0.16, 0.16), radius: 0.02, color: LAMP, power: 0.10, candle: false }),
    item!("nutcracker", "Nutcracker", Christmas, Anywhere, PAPERS, nutcracker),
    item!("poinsettia", "Poinsettia", Christmas, Anywhere, NONE, poinsettia),
    item!("train", "Toy train", Christmas, Floor, PAPERS, train),
    item!("snow-globe", "Snow globe", Christmas, Anywhere, NONE, snow_globe),
    item!("sled", "Wooden sled", Christmas, Wall, PAPERS, sled),
    item!("tree-sign", "Tree farm sign", Christmas, Wall, NONE, tree_sign),
    item!("firewood", "Firewood basket", Cozy, Floor, NONE, firewood),
    item!("pinecones", "Basket of pinecones", Cozy, Anywhere, NONE, pinecones),
    item!("mantel-clock", "Mantel clock", Cozy, Anywhere, NONE, mantel_clock),
    item!("wall-clock", "Pendulum clock", Cozy, Wall, NONE, wall_clock),
    item!("painting", "Winter painting", Cozy, Wall, NONE, painting),
    item!("snowshoes", "Snowshoes", Cozy, Wall, NONE, snowshoes),
    item!("books", "Stack of books", Cozy, Anywhere, NONE, |m| book_stack(m, 4, 11)),
    item!("cocoa", "Cocoa and cookies", Cozy, Anywhere, PAPERS, cocoa),
    item!("throw-pillow", "Throw pillow", Cozy, Anywhere, TARTANS, |m| { m.mat(Mat::Tartan).at_rot(vec3(0., 0.20, 0.), Quat::from_rotation_x(1.25)).pillow(0.42, 0.42, 0.17); }),
    item!("curtains", "Curtains", Cozy, Wall, TARTANS, curtains),
];

pub fn find(key: &str) -> Option<usize> {
    ITEMS.iter().position(|i| i.key == key)
}

const WALNUT: f32 = 1.0;

/// Upholstered block: rounded, slightly crowned.
fn cushion(m: &mut Mesh, c: Vec3, s: Vec3, r: f32, puff: f32) {
    m.at(c);
    let h = s * 0.5;
    m.soft_box(s, r, [10, 4, 10], |p, n| {
        let k = (1.0 - (p.x / h.x).powi(2)).max(0.) * (1.0 - (p.z / h.z).powi(2)).max(0.);
        p + n * n.y.abs() * puff * k + n * 0.0035 * fbm((p + c) * 9.0)
    });
}

fn turned_leg(m: &mut Mesh, p: Vec3, h: f32, r: f32) {
    m.at(p);
    m.lathe(&[(0., 0.), (r * 0.55, 0.), (r * 0.7, h * 0.08), (r * 0.5, h * 0.2), (r, h * 0.45), (r * 1.05, h * 0.6), (r * 0.6, h * 0.8), (r * 0.9, h * 0.88), (r * 0.9, h)], 18);
}

fn piping(m: &mut Mesh, pts: &[Vec3]) {
    m.mat(Mat::LinenFix).color(1.3, 1.15, 0.9).at(Vec3::ZERO);
    m.tube(&spline(pts, 8), |_| 0.0055, 6);
}

fn sofa(m: &mut Mesh) {
    let (w, d) = (1.86, 0.90);
    let hw = w / 2.0;
    m.mat(Mat::Tartan);
    cushion(m, vec3(0., 0.25, 0.), vec3(w - 0.10, 0.26, d - 0.08), 0.03, 0.0);
    // Seat cushions.
    for s in [-1.0f32, 1.0] {
        cushion(m, vec3(s * 0.38, 0.44, 0.06), vec3(0.75, 0.16, 0.70), 0.05, 0.028);
    }
    // Back, raked slightly, with its own loose cushions.
    m.at_rot(vec3(0., 0.62, -0.34), Quat::from_rotation_x(-0.12));
    m.soft_box(vec3(w - 0.12, 0.60, 0.20), 0.09, [16, 8, 4], |p, n| {
        p + Vec3::Y * 0.05 * (p.x / 0.9 * FRAC_PI_2).cos() * (p.y > 0.0) as i32 as f32 + n * 0.004 * fbm(p * 8.)
    });
    for s in [-1.0f32, 1.0] {
        m.at_rot(vec3(s * 0.375, 0.69, -0.20), Quat::from_rotation_x(-0.22));
        m.soft_box(vec3(0.72, 0.42, 0.17), 0.07, [10, 8, 4], |p, n| {
            let k = (1. - (p.x / 0.36).powi(2)).max(0.) * (1. - (p.y / 0.21).powi(2)).max(0.);
            p + n * n.z.abs() * 0.035 * k
        });
    }
    // Rolled arms.
    for s in [-1.0f32, 1.0] {
        let x = s * (hw - 0.09);
        cushion(m, vec3(x, 0.34, 0.0), vec3(0.16, 0.44, d - 0.06), 0.03, 0.);
        let path: Vec<Vec3> = (0..=14).map(|i| {
            let t = i as f32 / 14.0;
            vec3(0., 0.02 * (t * PI).sin(), -0.40 + 0.83 * t)
        }).collect();
        m.at(vec3(x + s * 0.025, 0.575, 0.));
        m.tube(&path, |t| 0.098 + 0.006 * (t * PI).sin(), 22);
        m.at_rot(vec3(x + s * 0.025, 0.575, 0.43), Quat::from_rotation_x(FRAC_PI_2));
        m.lathe(&[(0.098, -0.002), (0.094, 0.010), (0.05, 0.018), (0., 0.02)], 22);
        let c = vec3(x + s * 0.025, 0.575, 0.432);
        let ring: Vec<Vec3> = (0..=20).map(|i| {
            let a = -0.85 * PI + i as f32 / 20. * 1.7 * PI + FRAC_PI_2;
            c + vec3(a.cos() * 0.1, a.sin() * 0.1, 0.004)
        }).collect();
        piping(m, &ring);
        m.mat(Mat::Tartan);
    }
    piping(m, &[vec3(-hw + 0.14, 0.375, 0.415), vec3(0., 0.372, 0.422), vec3(hw - 0.14, 0.375, 0.415)]);
    m.mat(Mat::Walnut).shade(WALNUT);
    for (x, z) in [(-1., 1.), (1., 1.), (-1., -1.), (1., -1.)] {
        turned_leg(m, vec3(x * (hw - 0.14), 0., z * 0.36), 0.125, 0.042);
    }
    // Throw pillows and a blanket over the arm.
    m.mat(Mat::LinenFix).color(1.45, 1.3, 1.05);
    m.at_rot(vec3(-0.56, 0.70, 0.02), Quat::from_rotation_y(0.35) * Quat::from_rotation_x(1.15)).pillow(0.42, 0.42, 0.17);
    m.mat(Mat::LinenFix).color(0.75, 0.05, 0.05);
    m.at_rot(vec3(0.58, 0.69, 0.02), Quat::from_rotation_y(-0.4) * Quat::from_rotation_x(1.12)).pillow(0.40, 0.40, 0.16);
    m.mat(Mat::KnitFix).color(1.35, 1.25, 1.05);
    throw(m, vec3(hw - 0.065, 0.0, 0.08), 0.46);
}

/// Knitted throw draped over a rolled arm, running along Z for `width`.
fn throw(m: &mut Mesh, at: Vec3, width: f32) {
    let start = m.verts.len();
    let first = m.idx.len();
    let path = spline(&[vec3(-0.12, 0.50, 0.), vec3(-0.112, 0.60, 0.), vec3(-0.07, 0.675, 0.), vec3(0., 0.695, 0.), vec3(0.075, 0.67, 0.), vec3(0.118, 0.59, 0.), vec3(0.12, 0.45, 0.), vec3(0.125, 0.28, 0.)], 6);
    let cols = 18;
    for k in 0..cols {
        let (z0, z1) = (k as f32 / cols as f32 - 0.5, (k + 1) as f32 / cols as f32 - 0.5);
        for w in path.windows(2) {
            let f = |p: Vec3, z: f32| p + vec3(0., 0., z * width) + vec3(p.x.signum(), 0.3, 0.) * 0.009 * fbm(vec3(z * 9., p.y * 4., p.x * 5.));
            m.at(at).quad(f(w[0], z0), f(w[0], z1), f(w[1], z1), f(w[1], z0));
        }
    }
    m.smooth(start, first);
}

fn armchair(m: &mut Mesh) {
    m.mat(Mat::Leather);
    cushion(m, vec3(0., 0.25, 0.0), vec3(0.74, 0.22, 0.74), 0.04, 0.);
    cushion(m, vec3(0., 0.42, 0.05), vec3(0.54, 0.17, 0.66), 0.06, 0.03);
    // Tufted back.
    m.at_rot(vec3(0., 0.70, -0.30), Quat::from_rotation_x(-0.16));
    m.soft_box(vec3(0.74, 0.66, 0.17), 0.075, [26, 22, 4], |p, n| {
        let mut q = p + Vec3::Y * 0.05 * (p.x * 3.4).cos() * (p.y > 0.) as i32 as f32;
        if n.z > 0.5 {
            let (u, v) = (p.x * 7.0, p.y * 7.0);
            let row = v.round();
            let du = (u - 0.5 * (row as i32 & 1) as f32).rem_euclid(1.0) - 0.5;
            let d = (du.abs() - 0.5).hypot(v - row);
            q.z -= 0.022 * (-d * d * 26.0).exp();
            q.z += 0.012 * (1. - (p.x / 0.37).powi(2));
        }
        q
    });
    for s in [-1.0f32, 1.0] {
        cushion(m, vec3(s * 0.345, 0.36, 0.0), vec3(0.14, 0.40, 0.74), 0.04, 0.);
        let path = spline(&[vec3(s * 0.365, 0.66, -0.34), vec3(s * 0.375, 0.60, -0.1), vec3(s * 0.375, 0.575, 0.2), vec3(s * 0.37, 0.57, 0.375)], 6);
        m.at(Vec3::ZERO).tube(&path, |_| 0.088, 20);
        m.at_rot(vec3(s * 0.37, 0.57, 0.375), Quat::from_rotation_x(FRAC_PI_2));
        m.lathe(&[(0.088, -0.002), (0.082, 0.010), (0.04, 0.016), (0., 0.017)], 20);
        // Brass nail heads around the arm front.
        m.mat(Mat::Brass);
        for i in 0..22 {
            let a = -0.35 * PI + i as f32 / 21. * 1.7 * PI;
            m.at(vec3(s * 0.37 + a.cos() * 0.074, 0.57 + a.sin() * 0.074, 0.389)).sphere(0.0058, 8);
        }
        m.mat(Mat::Leather);
    }
    m.mat(Mat::Walnut).shade(0.8);
    for (x, z) in [(-1., 1.), (1., 1.), (-1., -1.), (1., -1.)] {
        turned_leg(m, vec3(x * 0.30, 0., z * 0.30), 0.145, 0.034);
    }
}

fn rocker(m: &mut Mesh) {
    let wood = |m: &mut Mesh| { m.mat(Mat::Walnut).color(1.25, 1.0, 0.85).at(Vec3::ZERO); };
    wood(m);
    for s in [-1.0f32, 1.0] {
        let x = s * 0.27;
        let runner: Vec<Vec3> = (0..=20).map(|i| {
            let a = (i as f32 / 20. - 0.5) * 0.92;
            vec3(x * 1.06, 1.02 - 1.0 * a.cos(), a.sin() * 1.02 - 0.06)
        }).collect();
        m.tube(&runner, |_| 0.018, 10);
        m.tube(&spline(&[vec3(x, 0.045, 0.25), vec3(x, 0.25, 0.26), vec3(x, 0.40, 0.27), vec3(x * 1.1, 0.61, 0.25)], 5), |_| 0.018, 10);
        m.tube(&spline(&[vec3(x, 0.05, -0.28), vec3(x, 0.40, -0.24), vec3(x * 0.98, 0.75, -0.32), vec3(x * 0.9, 1.12, -0.46)], 6), |t| 0.02 - 0.004 * t, 10);
        // Scrolled arm.
        m.tube(&spline(&[vec3(x * 1.0, 0.66, -0.29), vec3(x * 1.16, 0.675, -0.05), vec3(x * 1.2, 0.64, 0.2), vec3(x * 1.18, 0.615, 0.31), vec3(x * 1.15, 0.57, 0.335)], 6), |_| 0.021, 10);
        m.rod(vec3(x, 0.19, 0.25), vec3(x, 0.19, -0.26), 0.012, 8);
    }
    m.rod(vec3(-0.27, 0.15, 0.25), vec3(0.27, 0.15, 0.25), 0.012, 8);
    m.rod(vec3(-0.27, 0.22, -0.26), vec3(0.27, 0.22, -0.26), 0.012, 8);
    m.tube(&spline(&[vec3(-0.26, 1.10, -0.45), vec3(-0.12, 1.175, -0.475), vec3(0., 1.195, -0.48), vec3(0.12, 1.175, -0.475), vec3(0.26, 1.10, -0.45)], 6), |t| 0.022 + 0.02 * (t * PI).sin(), 12);
    m.mat(Mat::Linen);
    cushion(m, vec3(0., 0.43, 0.0), vec3(0.54, 0.10, 0.54), 0.045, 0.03);
    m.at_rot(vec3(0., 0.80, -0.325), Quat::from_rotation_x(-0.28));
    m.soft_box(vec3(0.46, 0.62, 0.075), 0.035, [10, 12, 3], |p, n| {
        p + n * n.z.abs() * 0.03 * (1. - (p.x / 0.23).powi(2)).max(0.) * (1. - (p.y / 0.31).powi(2)).max(0.)
            + Vec3::Z * 0.05 * (p.y / 0.31).powi(2) * -0.5
    });
}

fn ottoman(m: &mut Mesh) {
    m.mat(Mat::Leather);
    cushion(m, vec3(0., 0.29, 0.), vec3(0.56, 0.2, 0.44), 0.055, 0.03);
    m.mat(Mat::Brass);
    for i in 0..19 {
        for z in [-0.222, 0.222f32] {
            m.at(vec3(-0.25 + i as f32 * 0.0278, 0.215, z)).sphere(0.0055, 8);
        }
    }
    m.mat(Mat::Walnut).shade(0.8);
    for (x, z) in [(-1., 1.), (1., 1.), (-1., -1.), (1., -1.)] {
        turned_leg(m, vec3(x * 0.22, 0., z * 0.16), 0.2, 0.032);
    }
}

fn chest(m: &mut Mesh) {
    let (w, d) = (1.05, 0.60);
    m.mat(Mat::Painted);
    for i in 0..2 {
        let y = 0.175 + i as f32 * 0.142;
        m.uv_offset(i as f32 * 1.7, 0.4);
        m.rbox_at(vec3(0., y, d / 2. - 0.03), vec3(w - 0.06, 0.14, 0.028), 0.004);
        m.rbox_at(vec3(0., y, -d / 2. + 0.03), vec3(w - 0.06, 0.14, 0.028), 0.004);
        for s in [-1.0f32, 1.0] {
            m.rbox_at(vec3(s * (w / 2. - 0.03), y, 0.), vec3(0.028, 0.14, d - 0.034), 0.004);
        }
    }
    m.mat(Mat::Walnut).color(1.3, 1.05, 0.85);
    for i in 0..3 {
        m.uv_offset(i as f32 * 2.3, 0.7);
        m.rbox_at(vec3(0., 0.405, -d / 3. + i as f32 * d / 3.), vec3(w + 0.04, 0.032, d / 3. + 0.012), 0.005);
    }
    m.rbox_at(vec3(0., 0.095, 0.), vec3(w - 0.02, 0.03, d - 0.02), 0.006);
    for (x, z) in [(-1., 1.), (1., 1.), (-1., -1.), (1., -1.)] {
        turned_leg(m, vec3(x * (w / 2. - 0.07), 0., z * (d / 2. - 0.07)), 0.09, 0.052);
    }
    m.mat(Mat::Iron).at(Vec3::ZERO);
    m.rbox_at(vec3(0., 0.315, d / 2. - 0.013), vec3(0.07, 0.085, 0.006), 0.002);
    for s in [-1.0f32, 1.0] {
        let x = s * (w / 2. - 0.012);
        m.tube(&spline(&[vec3(x, 0.28, -0.07), vec3(x + s * 0.03, 0.25, -0.06), vec3(x + s * 0.035, 0.245, 0.), vec3(x + s * 0.03, 0.25, 0.06), vec3(x, 0.28, 0.07)], 5), |_| 0.0065, 8);
    }
}

fn side_table(m: &mut Mesh) {
    m.mat(Mat::Walnut).color(1.2, 1.0, 0.85);
    m.rbox_at(vec3(0., 0.565, 0.), vec3(0.50, 0.03, 0.40), 0.008);
    m.rbox_at(vec3(0., 0.49, 0.), vec3(0.43, 0.12, 0.33), 0.004);
    m.uv_offset(1.3, 2.1);
    m.rbox_at(vec3(0., 0.49, 0.168), vec3(0.36, 0.085, 0.012), 0.004);
    m.rbox_at(vec3(0., 0.15, 0.), vec3(0.42, 0.02, 0.32), 0.004);
    for (x, z) in [(-1., 1.), (1., 1.), (-1., -1.), (1., -1.)] {
        m.at(vec3(x * 0.2, 0., z * 0.15));
        m.lathe(&[(0., 0.), (0.012, 0.), (0.016, 0.04), (0.013, 0.10), (0.021, 0.13), (0.021, 0.17), (0.013, 0.2), (0.02, 0.34), (0.022, 0.43), (0.022, 0.55)], 14);
    }
    m.mat(Mat::Brass).at(vec3(0., 0.49, 0.185)).sphere(0.012, 14);
}

fn book(m: &mut Mesh, r: &mut Rng, c: Vec3, s: Vec3) {
    // `s`: thickness, height, depth. Spine faces +Z.
    let palette = [[0.42, 0.03, 0.03], [0.03, 0.13, 0.07], [0.03, 0.05, 0.16], [0.26, 0.13, 0.05], [0.45, 0.32, 0.14], [0.09, 0.08, 0.08], [0.50, 0.44, 0.34], [0.16, 0.05, 0.09]];
    let k = r.pick(&palette);
    m.mat(Mat::LinenFix).color(k[0] * 1.6, k[1] * 1.6, k[2] * 1.6);
    let t = s.x;
    for x in [-1.0f32, 1.0] {
        m.rbox_at(c + vec3(x * (t / 2. - 0.0015), 0., 0.), vec3(0.003, s.y, s.z), 0.001);
    }
    m.rbox_at(c + vec3(0., 0., s.z / 2. - 0.002), vec3(t, s.y, 0.005), 0.0022);
    m.mat(Mat::Pages).rbox_at(c - vec3(0., 0., 0.003), vec3(t - 0.005, s.y - 0.008, s.z - 0.01), 0.001);
    if r.f() < 0.7 {
        m.mat(Mat::Gold);
        for y in [-0.36, 0.30, 0.38] {
            m.rbox_at(c + vec3(0., s.y * y, s.z / 2. + 0.0006), vec3(t * 0.94, 0.0022, 0.001), 0.0004);
        }
    }
}

fn bookcase(m: &mut Mesh) {
    let mut r = Rng::new(61);
    let (w, h, d) = (0.96, 1.90, 0.30);
    m.mat(Mat::Walnut).color(1.05, 0.9, 0.8);
    for s in [-1.0f32, 1.0] {
        m.uv_offset(s, 0.3).rbox_at(vec3(s * (w / 2. - 0.014), h / 2., 0.), vec3(0.028, h, d), 0.004);
    }
    m.rbox_at(vec3(0., h / 2., -d / 2. + 0.006), vec3(w - 0.03, h - 0.02, 0.012), 0.002);
    m.rbox_at(vec3(0., h, 0.01), vec3(w + 0.05, 0.035, d + 0.05), 0.01);
    m.rbox_at(vec3(0., 0.045, 0.01), vec3(w, 0.09, d + 0.01), 0.005);
    let shelves = 5;
    for k in 0..shelves {
        let y = 0.1 + k as f32 * 0.355;
        m.mat(Mat::Walnut).color(1.05, 0.9, 0.8).uv_offset(k as f32, 0.9);
        m.rbox_at(vec3(0., y, 0.), vec3(w - 0.04, 0.024, d - 0.01), 0.003);
        let top = y + 0.012;
        let mut x = -w / 2. + 0.035;
        let end = w / 2. - 0.035 - if k % 2 == 1 { 0.24 } else { r.range(0.0, 0.12) };
        while x < end {
            let t = r.range(0.018, 0.048);
            let bh = r.range(0.20, 0.30);
            if x + t > end { break; }
            let z = 0.03 - r.f() * 0.02;
            book(m, &mut r, vec3(x + t / 2., top + bh / 2., z), vec3(t, bh, 0.19));
            m.at(Vec3::ZERO);
            x += t + 0.0012;
        }
        if k == 1 {
            tree::pinecone(m, vec3(w / 2. - 0.15, top + 0.0, 0.03), 0.12, false);
            m.at(Vec3::ZERO);
        } else if k == 3 {
            let mut s = Mesh::new();
            snow_globe(&mut s);
            m.append(&s, Affine3A::from_translation(vec3(w / 2. - 0.15, top, 0.03)));
        }
    }
    let mut s = Mesh::new();
    book_stack(&mut s, 3, 77);
    m.append(&s, Affine3A::from_translation(vec3(-0.2, h + 0.018, 0.)));
}

fn log_stool(m: &mut Mesh) {
    let s = m.verts.len();
    let i = m.idx.len();
    m.mat(Mat::Bark).shade(1.1);
    let side: Vec<(f32, f32)> = (0..=10).map(|k| (0.165 + 0.008 * fbm(vec3(k as f32 * 0.7, 2., 0.)), k as f32 * 0.041)).collect();
    m.lathe(&side, 28);
    m.smooth(s, i);
    m.mat(Mat::Oak).color(1.15, 1.0, 0.85).at(vec3(0., 0.41, 0.));
    m.lathe(&[(0.167, 0.), (0.160, 0.008), (0., 0.010)], 28);
}

fn fringe(m: &mut Mesh, w: f32, d: f32) {
    m.mat(Mat::LinenFix).color(1.4, 1.25, 1.0).at(Vec3::ZERO);
    let mut r = Rng::new(3);
    let n = (d / 0.012) as i32;
    for s in [-1.0f32, 1.0] {
        for i in 0..n {
            let z = -d / 2. + (i as f32 + 0.5) * d / n as f32;
            let a = vec3(s * (w / 2. - 0.004), 0.006, z);
            m.rod(a, a + vec3(s * r.range(0.035, 0.05), -0.003, r.pm(0.008)), 0.0022, 4);
        }
    }
}

fn round_rug(m: &mut Mesh) {
    m.mat(Mat::Knit).at(Vec3::ZERO);
    let rings = 21;
    for k in 0..rings {
        let rad = 0.025 + k as f32 * 0.042;
        let shade = match k % 7 { 0 | 4 => 1.0, 2 => 0.55, 5 => 0.75, _ => 0.0 };
        if shade == 0.0 { m.mat(Mat::KnitFix).color(1.35, 1.2, 0.95); } else { m.mat(Mat::Knit).shade(shade); }
        let n = 24 + k * 6;
        let path: Vec<Vec3> = (0..=n).map(|i| {
            let a = i as f32 / n as f32 * TAU;
            vec3(a.cos() * rad, 0.004, a.sin() * rad)
        }).collect();
        m.tube(&path, |_| 0.0215, 8);
    }
    for v in &mut m.verts {
        v.pos[1] = (v.pos[1] * 0.45).max(0.001);
    }
}

fn sheepskin(m: &mut Mesh) {
    m.mat(Mat::Fur);
    let mut r = Rng::new(15);
    let outline = |a: f32| {
        let (c, s) = (a.cos(), a.sin());
        let legs = 0.10 * ((a * 4.0 + PI).cos() * 0.5 + 0.5).powi(3);
        vec3(c * (0.62 + legs), 0., s * (0.40 + legs * 0.9)) * (1.0 + 0.05 * fbm(vec3(c * 3., s * 3., 0.)))
    };
    let start = m.verts.len();
    let first = m.idx.len();
    for i in 0..48 {
        let (a0, a1) = (i as f32 / 48. * TAU, (i + 1) as f32 / 48. * TAU);
        for k in 0..6 {
            let f = |a: f32, t: f32| outline(a) * t + Vec3::Y * (0.028 * (1. - t.powi(4)) + 0.006);
            let (t0, t1) = (k as f32 / 6., (k + 1) as f32 / 6.);
            m.quad(f(a0, t0), f(a1, t0), f(a1, t1), f(a0, t1));
        }
    }
    m.smooth(start, first);
    // Tufts break up the silhouette and the surface.
    for _ in 0..5200 {
        let a = r.f() * TAU;
        let t = r.f().sqrt() * 1.02;
        let p = outline(a) * t + Vec3::Y * 0.028 * (1. - t.powi(4)).max(0.);
        let lean = vec3(a.cos(), 0., a.sin()) * 0.5 + vec3(r.pm(0.6), 0.75, r.pm(0.6));
        let side = vec3(r.pm(1.), 0., r.pm(1.)).normalize_or(Vec3::X) * 0.0045;
        let k = r.range(0.85, 1.15);
        m.shade(k).tri(p - side, p + side, p + lean.normalize() * r.range(0.018, 0.036));
    }
}

fn shade(m: &mut Mesh, y: f32, r0: f32, r1: f32, h: f32) {
    m.mat(Mat::LampShade).at(vec3(0., y, 0.));
    m.lathe(&[(r0, 0.), (r1, h)], 40);
    m.lathe(&[(r1 - 0.003, h), (r0 - 0.003, 0.)], 40);
    m.mat(Mat::Brass);
    for (r, yy) in [(r0, 0.0), (r1, h)] {
        let ring: Vec<Vec3> = (0..=40).map(|i| { let a = i as f32 / 40. * TAU; vec3(a.cos() * r, yy, a.sin() * r) }).collect();
        m.tube(&ring, |_| 0.003, 6);
    }
    m.mat(Mat::Fairy).at(vec3(0., y + h * 0.45, 0.)).sphere(0.028, 14);
}

fn floor_lamp(m: &mut Mesh) {
    m.mat(Mat::Iron).at(Vec3::ZERO);
    m.lathe(&[(0., 0.), (0.15, 0.), (0.15, 0.012), (0.12, 0.024), (0.03, 0.034), (0.014, 0.06), (0.011, 0.10), (0.011, 0.7), (0.018, 0.71), (0.018, 0.73), (0.011, 0.74), (0.011, 1.40), (0., 1.40)], 28);
    shade(m, 1.34, 0.205, 0.145, 0.25);
}

fn table_lamp(m: &mut Mesh) {
    m.mat(Mat::Ceramic);
    m.mat(Mat::PaintFix).color(0.12, 0.22, 0.17).at(Vec3::ZERO);
    m.lathe(&[(0., 0.), (0.055, 0.), (0.06, 0.012), (0.05, 0.022), (0.075, 0.08), (0.08, 0.12), (0.065, 0.17), (0.028, 0.21), (0.022, 0.235)], 30);
    m.mat(Mat::Brass);
    m.lathe(&[(0.03, 0.232), (0.03, 0.242), (0.009, 0.248), (0.009, 0.33), (0., 0.33)], 18);
    shade(m, 0.295, 0.158, 0.10, 0.18);
}

fn flame(m: &mut Mesh, p: Vec3, s: f32) {
    m.mat(Mat::Iron).at(p).rod(Vec3::ZERO, vec3(0., 0.008, 0.), 0.0009, 5);
    m.mat(Mat::Flame).at(p + vec3(0., 0.004, 0.));
    m.lathe(&[(0., 0.), (0.0034 * s, 0.004 * s), (0.0050 * s, 0.010 * s), (0.0040 * s, 0.018 * s), (0.0016 * s, 0.027 * s), (0., 0.032 * s)], 12);
}

fn pillar(m: &mut Mesh, p: Vec3, r: f32, h: f32) {
    m.mat(Mat::Wax).at(p);
    m.lathe(&[(0., 0.), (r, 0.), (r, h - 0.004), (r * 0.94, h), (r * 0.82, h - 0.003), (r * 0.5, h - 0.009), (0., h - 0.010)], 28);
    flame(m, p + vec3(0., h - 0.010, 0.), 1.0);
}

fn candles(m: &mut Mesh) {
    m.mat(Mat::Pewter).at(Vec3::ZERO);
    m.lathe(&[(0., 0.), (0.12, 0.), (0.135, 0.008), (0.13, 0.010), (0.115, 0.005), (0., 0.005)], 36);
    pillar(m, vec3(-0.045, 0.005, -0.02), 0.032, 0.16);
    pillar(m, vec3(0.045, 0.005, -0.03), 0.030, 0.11);
    pillar(m, vec3(0.005, 0.005, 0.048), 0.032, 0.075);
}

fn candlestick(m: &mut Mesh) {
    m.mat(Mat::Brass).at(Vec3::ZERO);
    m.lathe(&[(0., 0.), (0.05, 0.), (0.05, 0.006), (0.02, 0.018), (0.009, 0.04), (0.015, 0.07), (0.008, 0.09), (0.008, 0.14), (0.02, 0.165), (0.014, 0.18), (0.014, 0.195), (0., 0.195)], 26);
    m.mat(Mat::Wax).at(vec3(0., 0.19, 0.));
    m.lathe(&[(0.0105, 0.), (0.0095, 0.155), (0.006, 0.163), (0., 0.162)], 16);
    flame(m, vec3(0., 0.350, 0.), 1.0);
}

fn lantern(m: &mut Mesh) {
    m.mat(Mat::Iron).at(Vec3::ZERO);
    m.rbox_at(vec3(0., 0.012, 0.), vec3(0.19, 0.024, 0.19), 0.004);
    m.rbox_at(vec3(0., 0.302, 0.), vec3(0.19, 0.018, 0.19), 0.004);
    for (x, z) in [(-1., 1.), (1., 1.), (-1., -1.), (1., -1.)] {
        m.rbox_at(vec3(x * 0.082, 0.155, z * 0.082), vec3(0.014, 0.29, 0.014), 0.002);
    }
    m.lathe(&[(0.125, 0.308), (0.05, 0.37), (0.03, 0.375), (0.03, 0.40), (0.04, 0.403), (0., 0.415)], 4);
    let ring: Vec<Vec3> = (0..=20).map(|i| { let a = i as f32 / 20. * TAU; vec3(a.cos() * 0.04, 0.448 + a.sin() * 0.04, 0.) }).collect();
    m.tube(&ring, |_| 0.0035, 8);
    m.mat(Mat::LinenFix).color(1.6, 1.45, 1.15).at(vec3(0., 0.024, 0.));
    m.lathe(&[(0.033, 0.), (0.033, 0.115), (0.028, 0.118), (0., 0.110)], 24);
    flame(m, vec3(0., 0.134, 0.), 1.1);
}

fn bow(m: &mut Mesh, p: Vec3, s: f32) {
    m.at(p);
    for k in 0..6 {
        let a = k as f32 / 6. * TAU + 0.3;
        let d = vec3(a.cos(), 0., a.sin());
        let side = vec3(-d.z, 0., d.x);
        let path: Vec<Vec3> = (0..=14).map(|i| {
            let t = i as f32 / 14. * TAU;
            d * s * 0.5 * (1. - t.cos()) + Vec3::Y * s * (0.30 * t.sin().max(-0.15) + 0.16 * (1. - t.cos()))
        }).collect();
        m.ribbon(&path, s * 0.36, |_| side);
    }
    m.sphere(s * 0.18, 12);
}

/// Wrapped box with crossed ribbon and bow. `paper` picks the pattern.
fn gift(m: &mut Mesh, s: Vec3, paper: usize, y: f32) {
    let mats = [Mat::PaperSnow, Mat::PaperStripe, Mat::PaperTrees, Mat::PaperTartan];
    m.mat(mats[paper % 4]).at(vec3(0., y + s.y / 2. + 0.001, 0.));
    m.soft_box(s, 0.004, [6, 4, 6], |p, n| p + n * 0.0018 * fbm(p * 14.0));
    let gold = paper % 2 == 0;
    let rib = |m: &mut Mesh| if gold { m.mat(Mat::Gold); } else { m.mat(Mat::SatinFix).color(0.95, 0.03, 0.04); };
    rib(m);
    let w = 0.022;
    let e = 0.0032;
    m.at(vec3(0., y + s.y / 2. + 0.001, 0.));
    m.rbox(vec3(w, s.y + e, s.z + e), 0.001);
    m.rbox(vec3(s.x + e, s.y + e, w), 0.001);
    bow(m, vec3(0., y + s.y + 0.003, 0.), 0.055);
}

fn gift_stack(m: &mut Mesh) {
    gift(m, vec3(0.36, 0.17, 0.30), 3, 0.0);
    let keep = std::mem::take(m);
    let mut mid = Mesh::new();
    gift(&mut mid, vec3(0.27, 0.12, 0.22), 2, 0.0);
    let mut top = Mesh::new();
    gift(&mut top, vec3(0.17, 0.10, 0.15), 1, 0.0);
    // Only the last bow shows; the lower ones would poke through.
    let strip = |g: &Mesh, upto: f32| {
        let mut out = Mesh::new();
        out.verts = g.verts.clone();
        out.idx = g.idx.chunks_exact(3).filter(|t| t.iter().all(|i| g.verts[*i as usize].pos[1] < upto)).flatten().copied().collect();
        out
    };
    m.append(&strip(&keep, 0.1765), Affine3A::IDENTITY);
    m.append(&strip(&mid, 0.1265), Affine3A::from_rotation_translation(Quat::from_rotation_y(0.4), vec3(0.01, 0.1745, 0.)));
    m.append(&top, Affine3A::from_rotation_translation(Quat::from_rotation_y(-0.25), vec3(-0.01, 0.2995, 0.01)));
}

fn stocking(m: &mut Mesh) {
    // Hangs from the origin, toe pointing right.
    let path = spline(&[vec3(0., -0.03, 0.03), vec3(0., -0.12, 0.033), vec3(0.0, -0.22, 0.036), vec3(0.018, -0.305, 0.038), vec3(0.075, -0.355, 0.038), vec3(0.145, -0.372, 0.036)], 7);
    let n = path.len();
    m.mat(Mat::Knit);
    let rad = |t: f32| if t < 0.5 { 0.062 } else { 0.062 + 0.012 * ((t - 0.5) * 5.0).sin().max(0.) - 0.026 * ((t - 0.75) * 4.).max(0.).powi(2) };
    m.tube(&path, rad, 24);
    let start = m.verts.len();
    m.at(path[n - 1]).sphere(0.048, 22);
    // Toe and heel patches.
    for v in &mut m.verts[start..] {
        v.material = Mat::KnitFix as u32;
        v.color = super::mesh::pack_color(vec3(1.5, 1.4, 1.2), 1.0);
    }
    for v in &mut m.verts {
        v.pos[2] = v.pos[2] * 0.62 + 0.006;
    }
    m.mat(Mat::FurFix).color(1.75, 1.7, 1.6).at(vec3(0., -0.075, 0.024));
    m.lathe(&[(0.060, 0.0), (0.073, 0.006), (0.076, 0.035), (0.073, 0.066), (0.060, 0.073), (0.03, 0.068), (0., 0.06)], 26);
    let from = m.verts.len() - 27 * 7;
    for v in &mut m.verts[from..] {
        v.pos[2] = (v.pos[2] - 0.024) * 0.66 + 0.024;
    }
    m.mat(Mat::SatinFix).color(0.9, 0.04, 0.04).at(Vec3::ZERO);
    let ring: Vec<Vec3> = (0..=12).map(|i| { let a = i as f32 / 12. * TAU; vec3(-0.045 + a.cos() * 0.012, 0.008 + a.sin() * 0.018, 0.02) }).collect();
    m.tube(&ring, |_| 0.003, 6);
}

fn sprigs(m: &mut Mesh, path: &[Vec3], per: usize, spread: f32, seed: u64, up: Vec3) {
    let mut r = Rng::new(seed);
    let kinds = [tree::twig(0, false), tree::twig(1, false)];
    for w in path.windows(2) {
        let t = (w[1] - w[0]).normalize();
        let s = t.cross(up).normalize_or(Vec3::Z);
        let u = s.cross(t);
        for _ in 0..per {
            let a = r.range(-0.35 * PI, 1.35 * PI);
            let out = s * a.cos() + u * a.sin();
            let d = (t * r.range(0.35, 0.9) + out * r.range(0.5, 1.0)).normalize();
            let y = d.cross(t).normalize_or(u);
            let z = d.cross(y);
            let sc = r.range(0.8, 1.25) * spread;
            let xf = Affine3A::from_cols((d * sc).into(), (y * sc).into(), (z * sc).into(), w[0].lerp(w[1], r.f()).into());
            let base = m.verts.len();
            m.append(r.pick(&kinds), xf);
            // Inner sprigs are darker.
            let k = r.range(0.75, 1.15);
            for v in &mut m.verts[base..] {
                let c = v.color;
                let f = |i: u32| (((c >> i) & 255) as f32 * k).min(255.) as u32;
                v.color = f(0) | (f(8) << 8) | (f(16) << 16) | (c & 0xFF00_0000);
            }
        }
    }
}

fn wreath(m: &mut Mesh) {
    let r0 = 0.20;
    let ring: Vec<Vec3> = (0..=44).map(|i| { let a = i as f32 / 44. * TAU; vec3(a.cos() * r0, a.sin() * r0, 0.05) }).collect();
    m.mat(Mat::Twig).at(Vec3::ZERO).tube(&ring, |_| 0.022, 8);
    sprigs(m, &ring, 10, 0.92, 70, Vec3::Z);
    let mut r = Rng::new(71);
    for i in 0..16 {
        let a = i as f32 / 16. * TAU + r.pm(0.1);
        let p = vec3(a.cos() * (r0 + r.pm(0.03)), a.sin() * (r0 + r.pm(0.03)), 0.105 + r.f() * 0.015);
        m.mat(Mat::PaintFix).color(0.9, 0.02, 0.03);
        for _ in 0..3 {
            m.at(p + vec3(r.pm(0.012), r.pm(0.012), r.pm(0.004))).sphere(0.0078, 12);
        }
    }
    // Hanging ribbon and bow take the tint.
    m.mat(Mat::Satin).at(Vec3::ZERO);
    for s in [-1.0f32, 1.0] {
        let loop_: Vec<Vec3> = (0..=20).map(|i| {
            let t = i as f32 / 20. * TAU;
            Quat::from_rotation_z(s * 0.2) * vec3(s * 0.058 * (1. - t.cos()), 0.042 * t.sin(), 0.018 * (1. - t.cos()))+ vec3(0., -r0, 0.125)
        }).collect();
        m.ribbon(&loop_, 0.042, |_| vec3(0., 0.25, 1.).normalize());
        let tail = spline(&[vec3(0., -r0, 0.13), vec3(s * 0.035, -r0 - 0.06, 0.14), vec3(s * 0.05, -r0 - 0.13, 0.12), vec3(s * 0.085, -r0 - 0.2, 0.125)], 6);
        m.ribbon(&tail, 0.045, |_| vec3(1., 0.3 * s, 0.1 * s).normalize());
    }
    m.at(vec3(0., -r0, 0.135)).rbox(vec3(0.032, 0.036, 0.03), 0.012);
}

fn pine_garland(m: &mut Mesh) {
    // Runs along X for the full mantel and spills over both ends.
    let mut pts = vec![vec3(-1.17, -0.62, 0.13), vec3(-1.18, -0.34, 0.15), vec3(-1.15, -0.06, 0.13), vec3(-1.02, 0.05, 0.06)];
    pts.extend((-4..=4).map(|i| vec3(i as f32 * 0.22, 0.045 + 0.012 * (i as f32 * 1.7).sin(), 0.05 + 0.02 * (i as f32 * 2.3).cos())));
    pts.extend([vec3(1.02, 0.05, 0.06), vec3(1.15, -0.06, 0.13), vec3(1.18, -0.34, 0.15), vec3(1.17, -0.62, 0.13)]);
    let path = spline(&pts, 5);
    m.mat(Mat::Twig).at(Vec3::ZERO).tube(&path, |_| 0.012, 6);
    sprigs(m, &path, 7, 1.0, 33, Vec3::Y);
    let mut r = Rng::new(34);
    for w in path.windows(2) {
        for _ in 0..2 {
            let p = w[0] + vec3(r.pm(0.05), r.range(0.0, 0.075), r.range(0.01, 0.085));
            m.mat(Mat::Fairy).at(p).sphere(0.0042, 8);
        }
        if r.f() < 0.28 {
            let p = w[0] + vec3(0., 0.035, 0.085);
            if r.f() < 0.5 {
                let mut c = Mesh::new();
                tree::pinecone(&mut c, Vec3::ZERO, 0.07, false);
                m.append(&c, Affine3A::from_rotation_translation(Quat::from_rotation_x(1.1) * Quat::from_rotation_z(r.pm(0.8)), p));
            } else {
                for _ in 0..4 {
                    m.mat(Mat::PaintFix).color(0.9, 0.02, 0.03).at(p + vec3(r.pm(0.02), r.pm(0.02), r.f() * 0.015)).sphere(0.009, 12);
                }
            }
        }
    }
}

fn nutcracker(m: &mut Mesh) {
    let s = 1.35;
    let mut k = Mesh::new();
    let b = &mut k;
    let black = |b: &mut Mesh| { b.mat(Mat::PaintFix).color(0.025, 0.025, 0.03); };
    let white = |b: &mut Mesh| { b.mat(Mat::PaintFix).color(1.7, 1.65, 1.5); };
    let skin = |b: &mut Mesh| { b.mat(Mat::PaintFix).color(1.35, 0.85, 0.58); };
    let gold = |b: &mut Mesh| { b.mat(Mat::Gold); };
    black(b);
    b.rbox_at(vec3(0., 0.014, 0.), vec3(0.13, 0.028, 0.10), 0.005);
    for x in [-0.024f32, 0.024] {
        black(b);
        b.at(vec3(x, 0.028, 0.)).cylinder(0.018, 0.06, 18);
        b.at(Vec3::ZERO).rbox_at(vec3(x, 0.036, 0.014), vec3(0.032, 0.018, 0.045), 0.008);
        white(b);
        b.at(vec3(x, 0.088, 0.)).cylinder(0.0165, 0.065, 18);
    }
    b.mat(Mat::Painted).at(vec3(0., 0.15, 0.));
    b.lathe(&[(0., 0.), (0.046, 0.), (0.044, 0.02), (0.039, 0.045), (0.045, 0.085), (0.045, 0.105), (0.03, 0.115), (0., 0.118)], 26);
    gold(b);
    b.at(vec3(0., 0.186, 0.)).lathe(&[(0.0405, 0.), (0.0425, 0.002), (0.0425, 0.010), (0.0405, 0.012)], 26);
    for i in 0..3 {
        for x in [-0.014, 0.014] {
            b.at(vec3(x, 0.206 + i as f32 * 0.016, 0.041)).sphere(0.0042, 10);
        }
    }
    for x in [-1.0f32, 1.0] {
        b.mat(Mat::Painted).at(Vec3::ZERO);
        b.tube(&spline(&[vec3(x * 0.048, 0.252, 0.), vec3(x * 0.062, 0.215, 0.004), vec3(x * 0.062, 0.17, 0.008)], 5), |_| 0.0135, 12);
        gold(b);
        b.at_rot(vec3(x * 0.048, 0.258, 0.), Quat::from_rotation_z(-x * 0.5)).lathe(&[(0.02, 0.), (0.021, 0.004), (0.012, 0.009), (0., 0.010)], 16);
        skin(b);
        b.at(vec3(x * 0.062, 0.158, 0.010)).sphere(0.0125, 12);
    }
    skin(b);
    b.at(vec3(0., 0.268, 0.)).lathe(&[(0.02, 0.), (0.030, 0.008), (0.031, 0.055), (0.028, 0.062), (0., 0.064)], 24);
    b.at(vec3(0., 0.302, 0.033)).sphere(0.0065, 10);
    white(b);
    b.at(Vec3::ZERO).rbox_at(vec3(0., 0.287, 0.029), vec3(0.026, 0.008, 0.008), 0.002);
    for x in [-0.011, 0.011] {
        white(b);
        b.at(vec3(x, 0.312, 0.0275)).sphere(0.0055, 10);
        black(b);
        b.at(vec3(x, 0.312, 0.0318)).sphere(0.0028, 8);
    }
    b.mat(Mat::FurFix).color(1.8, 1.8, 1.75).at(Vec3::ZERO);
    b.rbox_at(vec3(0., 0.272, 0.028), vec3(0.036, 0.024, 0.018), 0.007);
    b.rbox_at(vec3(0., 0.30, -0.016), vec3(0.066, 0.052, 0.034), 0.014);
    black(b);
    b.at(vec3(0., 0.325, 0.)).lathe(&[(0.034, 0.), (0.034, 0.008), (0.031, 0.01), (0.036, 0.062), (0.034, 0.068), (0., 0.07)], 24);
    gold(b);
    b.at(vec3(0., 0.332, 0.)).lathe(&[(0.0325, 0.), (0.0345, 0.002), (0.0345, 0.008), (0.033, 0.010)], 24);
    b.at(vec3(0., 0.362, 0.033)).sphere(0.008, 12);
    m.append(&k, Affine3A::from_scale(Vec3::splat(s)));
}

fn poinsettia(m: &mut Mesh) {
    let mut r = Rng::new(88);
    m.mat(Mat::Gold).at(Vec3::ZERO);
    m.lathe(&[(0., 0.), (0.055, 0.), (0.075, 0.11), (0.082, 0.115), (0.078, 0.12), (0.07, 0.112), (0., 0.105)], 28);
    for h in 0..9 {
        let a = h as f32 * 2.4;
        let rad = 0.085 * (h as f32 / 9.).sqrt();
        let c = vec3(a.cos() * rad, 0.24 + 0.05 * (1. - rad / 0.085) + r.pm(0.012), a.sin() * rad);
        m.mat(Mat::Twig).at(Vec3::ZERO).rod(vec3(0., 0.1, 0.), c, 0.003, 5);
        let leaf = |m: &mut Mesh, r: &mut Rng, n: usize, len: f32, y: f32, tilt: f32, col: Vec3| {
            for i in 0..n {
                let b = (i as f32 + r.f() * 0.4) / n as f32 * TAU;
                let d = vec3(b.cos(), tilt, b.sin()).normalize();
                let s = vec3(-b.sin(), 0., b.cos());
                let l = len * r.range(0.85, 1.15);
                let o = c + Vec3::Y * y;
                let k = r.range(0.75, 1.15);
                m.mat(Mat::SatinFix).color(col.x * k, col.y * k, col.z * k);
                let mid = o + d * l * 0.5;
                let keel = mid - Vec3::Y * 0.004;
                let tip = o + d * l - Vec3::Y * l * 0.18;
                m.tri(o, mid + s * l * 0.22, keel).tri(o, keel, mid - s * l * 0.22);
                m.tri(keel, mid + s * l * 0.22, tip).tri(keel, tip, mid - s * l * 0.22);
            }
        };
        leaf(m, &mut r, 6, 0.085, -0.02, -0.15, vec3(0.05, 0.22, 0.06));
        leaf(m, &mut r, 7, 0.078, 0.0, 0.12, vec3(0.85, 0.015, 0.025));
        leaf(m, &mut r, 6, 0.052, 0.006, 0.45, vec3(1.0, 0.03, 0.035));
        for i in 0..5 {
            let b = i as f32 * 1.3;
            m.mat(Mat::PaintFix).color(1.2, 0.8, 0.1).at(c + vec3(b.cos() * 0.005, 0.012, b.sin() * 0.005)).sphere(0.0034, 8);
        }
    }
}

fn train(m: &mut Mesh) {
    // Oval of track sized to circle the tree collar.
    let rad = 0.74;
    for rr in [rad - 0.022, rad + 0.022] {
        let ring: Vec<Vec3> = (0..=120).map(|i| { let a = i as f32 / 120. * TAU; vec3(a.cos() * rr, 0.011, a.sin() * rr) }).collect();
        m.mat(Mat::Pewter).at(Vec3::ZERO).tube(&ring, |_| 0.0028, 6);
    }
    m.mat(Mat::Walnut).shade(0.7);
    for i in 0..96 {
        let a = i as f32 / 96. * TAU;
        m.at_rot(vec3(a.cos() * rad, 0.004, a.sin() * rad), Quat::from_rotation_y(-a)).rbox(vec3(0.07, 0.007, 0.016), 0.002);
    }
    for car in 0..4 {
        let a = FRAC_PI_2 + 0.35 - car as f32 * 0.215;
        let q = Quat::from_rotation_y(-a + PI);
        let base = Affine3A::from_rotation_translation(q, vec3(a.cos() * rad, 0.012, a.sin() * rad));
        let mut b = Mesh::new();
        for z in [-0.04f32, 0.0, 0.04] {
            for x in [-0.024f32, 0.024] {
                b.mat(Mat::Iron).at_rot(vec3(x, 0.013, z), Quat::from_rotation_z(FRAC_PI_2)).cylinder(0.013, 0.004, 16);
            }
        }
        b.mat(Mat::PaintFix).color(0.03, 0.03, 0.035).at(Vec3::ZERO).rbox_at(vec3(0., 0.027, 0.), vec3(0.05, 0.010, 0.13), 0.002);
        if car == 0 {
            b.mat(Mat::Painted).at_rot(vec3(0., 0.052, -0.02), Quat::from_rotation_x(FRAC_PI_2)).cylinder(0.021, 0.085, 20);
            b.rbox_at(Vec3::ZERO, Vec3::splat(0.001), 0.0004);
            b.mat(Mat::Painted).at(Vec3::ZERO).rbox_at(vec3(0., 0.062, -0.04), vec3(0.05, 0.062, 0.042), 0.003);
            b.mat(Mat::PaintFix).color(0.03, 0.03, 0.035).rbox_at(vec3(0., 0.096, -0.04), vec3(0.06, 0.007, 0.054), 0.003);
            b.mat(Mat::Brass).at(vec3(0., 0.07, 0.045)).lathe(&[(0.006, 0.), (0.006, 0.018), (0.011, 0.03), (0.008, 0.031), (0., 0.026)], 14);
            b.at(vec3(0., 0.071, 0.012)).sphere(0.008, 12);
            b.mat(Mat::Fairy).at(vec3(0., 0.056, 0.067)).sphere(0.006, 10);
        } else {
            let c = [[0.04, 0.20, 0.09], [0.75, 0.50, 0.14], [0.5, 0.03, 0.03]][car - 1];
            b.mat(Mat::PaintFix).color(c[0] * 1.6, c[1] * 1.6, c[2] * 1.6).at(Vec3::ZERO);
            for s in [-1.0f32, 1.0] {
                b.rbox_at(vec3(s * 0.025, 0.048, 0.), vec3(0.004, 0.034, 0.115), 0.0015);
                b.rbox_at(vec3(0., 0.048, s * 0.056), vec3(0.054, 0.034, 0.004), 0.0015);
            }
            let mut g = Mesh::new();
            gift(&mut g, vec3(0.13, 0.11, 0.15), car, 0.0);
            b.append(&g, Affine3A::from_scale_rotation_translation(Vec3::splat(0.3), Quat::from_rotation_y(0.3), vec3(0., 0.035, 0.02)));
            b.append(&g, Affine3A::from_scale_rotation_translation(Vec3::splat(0.26), Quat::from_rotation_y(1.0), vec3(0., 0.035, -0.028)));
        }
        m.append(&b, base);
    }
}

fn snow_globe(m: &mut Mesh) {
    m.mat(Mat::Walnut).shade(0.9).at(Vec3::ZERO);
    m.lathe(&[(0., 0.), (0.058, 0.), (0.06, 0.008), (0.052, 0.018), (0.05, 0.032), (0.042, 0.038), (0., 0.038)], 32);
    m.mat(Mat::FurFix).color(1.9, 1.9, 1.95).at(vec3(0., 0.037, 0.)).lathe(&[(0.040, 0.), (0.030, 0.009), (0.012, 0.013), (0., 0.014)], 24);
    m.mat(Mat::PaintFix).color(0.05, 0.30, 0.11).at(vec3(0., 0.048, 0.));
    for k in 0..4 {
        let y = k as f32 * 0.012;
        let r = 0.017 - k as f32 * 0.0036;
        m.at(vec3(0., 0.048 + y, 0.)).lathe(&[(r, 0.), (r * 0.5, 0.013), (0., 0.018)], 12);
    }
    m.mat(Mat::Fairy).at(vec3(0., 0.106, 0.)).sphere(0.0028, 8);
    // A rim of highlights suggests the glass without hiding what is inside.
    m.mat(Mat::Silver).at(vec3(0., 0.038, 0.));
    let ring: Vec<Vec3> = (0..=32).map(|i| { let a = i as f32 / 32. * TAU; vec3(a.cos() * 0.042, 0., a.sin() * 0.042) }).collect();
    m.tube(&ring, |_| 0.0022, 6);
}

fn sled(m: &mut Mesh) {
    for (i, x) in [-0.11f32, 0.0, 0.11].iter().enumerate() {
        m.mat(Mat::Oak).color(1.0, 0.85, 0.7).uv_offset(i as f32, 0.2).at(Vec3::ZERO);
        m.rbox_at(vec3(*x, 0.0, 0.055), vec3(0.095, 0.88, 0.014), 0.004);
    }
    m.mat(Mat::Painted);
    for y in [-0.28, 0.05, 0.34] {
        m.rbox_at(vec3(0., y, 0.040), vec3(0.40, 0.045, 0.02), 0.004);
    }
    for s in [-1.0f32, 1.0] {
        m.mat(Mat::Iron).at(Vec3::ZERO);
        m.tube(&spline(&[vec3(s * 0.185, -0.48, 0.012), vec3(s * 0.185, 0.2, 0.010), vec3(s * 0.18, 0.44, 0.02), vec3(s * 0.14, 0.56, 0.06), vec3(0., 0.60, 0.075)], 8), |_| 0.0075, 8);
    }
    let mut w = Mesh::new();
    wreath(&mut w);
    m.append(&w, Affine3A::from_scale_rotation_translation(Vec3::splat(0.62), Quat::IDENTITY, vec3(0., 0.12, 0.04)));
}

fn tree_sign(m: &mut Mesh) {
    use glam::vec2;
    m.mat(Mat::Sign).at(Vec3::ZERO);
    let (w, h) = (0.36, 0.30);
    m.quad_uv([vec3(-w, -h, 0.024), vec3(w, -h, 0.024), vec3(w, h, 0.024), vec3(-w, h, 0.024)], [vec2(0., 1.), vec2(1., 1.), vec2(1., 0.), vec2(0., 0.)]);
    m.mat(Mat::Oak).color(0.8, 0.65, 0.5);
    for s in [-1.0f32, 1.0] {
        m.rbox_at(vec3(0., s * (h + 0.012), 0.016), vec3(w * 2. + 0.07, 0.035, 0.034), 0.004);
        m.rbox_at(vec3(s * (w + 0.015), 0., 0.016), vec3(0.035, h * 2., 0.032), 0.004);
    }
}

fn firewood(m: &mut Mesh) {
    let mut r = Rng::new(41);
    m.mat(Mat::Wicker).color(0.9, 0.8, 0.7).at(Vec3::ZERO);
    m.lathe(&[(0., 0.005), (0.20, 0.005), (0.215, 0.02), (0.25, 0.22), (0.262, 0.235), (0.25, 0.245), (0.238, 0.22), (0.205, 0.03), (0., 0.02)], 40);
    let handle: Vec<Vec3> = (0..=18).map(|i| { let a = i as f32 / 18. * PI; vec3(a.cos() * 0.25, 0.235 + a.sin() * 0.25, 0.) }).collect();
    m.tube(&handle, |_| 0.011, 8);
    for i in 0..9 {
        let (row, col) = if i < 4 { (0, i as f32 - 1.5) } else if i < 7 { (1, (i - 4) as f32 - 1.0) } else { (2, (i - 7) as f32 - 0.5) };
        let q = Quat::from_rotation_y(r.pm(0.12)) * Quat::from_rotation_x(FRAC_PI_2);
        let rad = r.range(0.044, 0.056);
        let p = vec3(col * 0.105, 0.15 + row as f32 * 0.088, -0.21 + r.pm(0.02));
        m.mat(Mat::Bark).shade(r.range(0.9, 1.5)).uv_offset(r.f() * 5., r.f() * 5.).at_rot(p, q);
        m.lathe(&[(rad, 0.), (rad * 1.04, 0.14), (rad * 0.97, 0.28), (rad, 0.42)], 14);
        m.mat(Mat::Oak).color(1.4, 1.2, 0.95).uv_offset(r.f() * 5., r.f() * 5.);
        m.at(p + vec3(0., 0., 0.42)).at_rot(p + q * vec3(0., 0.42, 0.), q).disc(rad, 14);
        m.at_rot(p, q * Quat::from_rotation_x(PI)).disc(rad, 14);
    }
}

fn pinecones(m: &mut Mesh) {
    m.mat(Mat::Wicker).color(0.85, 0.7, 0.55).at(Vec3::ZERO);
    m.lathe(&[(0., 0.004), (0.10, 0.004), (0.145, 0.05), (0.155, 0.10), (0.15, 0.125), (0.14, 0.12), (0.135, 0.06), (0.09, 0.018), (0., 0.015)], 34);
    let handle: Vec<Vec3> = (0..=16).map(|i| { let a = i as f32 / 16. * PI; vec3(0., 0.12 + a.sin() * 0.14, a.cos() * 0.148) }).collect();
    m.tube(&handle, |_| 0.006, 8);
    let mut r = Rng::new(42);
    for i in 0..15 {
        let a = i as f32 * 2.4;
        let rad = 0.10 * (i as f32 / 15.).sqrt();
        let mut c = Mesh::new();
        tree::pinecone(&mut c, Vec3::ZERO, 0.082, false);
        let q = Quat::from_rotation_y(r.f() * 6.) * Quat::from_rotation_z(r.range(0.4, 1.8));
        m.append(&c, Affine3A::from_rotation_translation(q, vec3(a.cos() * rad, 0.115 + 0.05 * (1. - rad * 9.), a.sin() * rad)));
    }
}

fn clock_face(m: &mut Mesh, c: Vec3, r: f32) {
    m.mat(Mat::ClockFace).at_rot(c, Quat::from_rotation_x(FRAC_PI_2)).disc(r, 48);
    m.mat(Mat::Brass).at(c);
    let ring: Vec<Vec3> = (0..=48).map(|i| { let a = i as f32 / 48. * TAU; vec3(a.cos() * r, a.sin() * r, 0.) }).collect();
    m.tube(&ring, |_| r * 0.045, 8);
}

fn mantel_clock(m: &mut Mesh) {
    m.mat(Mat::Walnut).color(1.5, 1.0, 0.75).at(Vec3::ZERO);
    m.rbox_at(vec3(0., 0.012, 0.), vec3(0.25, 0.024, 0.14), 0.005);
    m.rbox_at(vec3(0., 0.15, 0.), vec3(0.21, 0.26, 0.115), 0.006);
    m.rbox_at(vec3(0., 0.287, 0.), vec3(0.25, 0.022, 0.14), 0.006);
    m.rbox_at(vec3(0., 0.303, 0.), vec3(0.18, 0.014, 0.10), 0.005);
    clock_face(m, vec3(0., 0.155, 0.0592), 0.078);
}

fn wall_clock(m: &mut Mesh) {
    m.mat(Mat::Walnut).color(1.3, 0.9, 0.7).at(Vec3::ZERO);
    m.rbox_at(vec3(0., 0.0, 0.045), vec3(0.24, 0.62, 0.09), 0.006);
    m.rbox_at(vec3(0., 0.325, 0.05), vec3(0.30, 0.03, 0.12), 0.008);
    m.rbox_at(vec3(0., 0.352, 0.045), vec3(0.22, 0.028, 0.09), 0.01);
    m.rbox_at(vec3(0., -0.32, 0.05), vec3(0.28, 0.03, 0.11), 0.008);
    m.mat(Mat::PaintFix).color(0.06, 0.035, 0.025).rbox_at(vec3(0., -0.13, 0.0895), vec3(0.17, 0.28, 0.004), 0.001);
    clock_face(m, vec3(0., 0.155, 0.0925), 0.092);
    m.mat(Mat::Brass).at(Vec3::ZERO).rod(vec3(0., 0.05, 0.095), vec3(0.018, -0.19, 0.095), 0.0025, 6);
    m.at_rot(vec3(0.018, -0.2, 0.094), Quat::from_rotation_x(FRAC_PI_2)).cylinder(0.03, 0.006, 24);
}

fn painting(m: &mut Mesh) {
    use glam::vec2;
    let (w, h) = (0.38, 0.27);
    m.mat(Mat::Painting).at(Vec3::ZERO);
    m.quad_uv([vec3(-w, -h, 0.02), vec3(w, -h, 0.02), vec3(w, h, 0.02), vec3(-w, h, 0.02)], [vec2(0., 1.), vec2(1., 1.), vec2(1., 0.), vec2(0., 0.)]);
    for (t, z, mat) in [(0.05, 0.022, Mat::Gold), (0.018, 0.034, Mat::Brass)] {
        m.mat(mat);
        let o = if t > 0.03 { 0.02 } else { 0.0 };
        for s in [-1.0f32, 1.0] {
            m.rbox_at(vec3(0., s * (h + o), z), vec3(w * 2. + t + o * 2., t, 0.03), 0.008);
            m.rbox_at(vec3(s * (w + o), 0., z), vec3(t, h * 2. + o * 2., 0.03), 0.008);
        }
    }
}

fn snowshoes(m: &mut Mesh) {
    for s in [-1.0f32, 1.0] {
        let q = Quat::from_rotation_z(-s * 0.36);
        m.at_rot(vec3(s * 0.02, 0., 0.02 + (s + 1.) * 0.016), q);
        let outline = |t: f32| {
            let a = t * TAU;
            let y = 0.34 * a.cos() + 0.06;
            vec3(0.115 * a.sin() * (1. + 0.35 * a.cos()).max(0.35), y, 0.)
        };
        let mut path: Vec<Vec3> = vec![vec3(0.006, -0.52, 0.)];
        path.extend((0..=40).map(|i| outline(0.5 - i as f32 / 40.)));
        path.push(vec3(-0.006, -0.52, 0.));
        m.mat(Mat::Oak).color(1.1, 0.85, 0.6).tube(&path, |_| 0.0095, 8);
        for y in [0.2f32, -0.06] {
            m.rbox_at(vec3(0., y, 0.), vec3(0.2, 0.024, 0.012), 0.003);
        }
        m.mat(Mat::LinenFix).color(0.95, 0.72, 0.42);
        for i in -14..=14 {
            for d in [-1.0f32, 1.0] {
                // Clip the rawhide lacing to the frame.
                let line = |t: f32| vec3(t, d * t * 1.5 + i as f32 * 0.045, 0.);
                let inside = |p: Vec3| {
                    let c = ((p.y - 0.06) / 0.34).clamp(-1., 1.);
                    p.x.abs() < 0.115 * (1. - c * c).sqrt() * (1. + 0.35 * c).max(0.35)
                };
                let pts: Vec<f32> = (-30..=30).map(|k| k as f32 * 0.005).filter(|t| inside(line(*t))).collect();
                if let (Some(a), Some(b)) = (pts.first(), pts.last()) {
                    if b - a > 0.01 { m.rod(line(*a), line(*b), 0.0016, 4); }
                }
            }
        }
    }
}

fn book_stack(m: &mut Mesh, n: usize, seed: u64) {
    let mut r = Rng::new(seed);
    let mut y = 0.0;
    for i in 0..n {
        let t = r.range(0.022, 0.04);
        let (w, d) = (r.range(0.20, 0.26) - i as f32 * 0.008, r.range(0.14, 0.17));
        let mut b = Mesh::new();
        book(&mut b, &mut r, Vec3::ZERO, vec3(t, w, d));
        let q = Quat::from_rotation_y(r.pm(0.22)) * Quat::from_rotation_z(FRAC_PI_2);
        m.append(&b, Affine3A::from_rotation_translation(q, vec3(0., y + t / 2. + 0.0005, 0.)));
        y += t;
    }
}

fn cocoa(m: &mut Mesh) {
    let mut r = Rng::new(52);
    m.mat(Mat::Ceramic).at(vec3(-0.075, 0., 0.02));
    m.lathe(&[(0., 0.), (0.034, 0.), (0.040, 0.006), (0.041, 0.085), (0.0425, 0.09), (0.039, 0.0905), (0.037, 0.08), (0.037, 0.07), (0., 0.07)], 30);
    m.tube(&spline(&[vec3(-0.039, 0.072, 0.), vec3(-0.062, 0.072, 0.), vec3(-0.07, 0.048, 0.), vec3(-0.06, 0.024, 0.), vec3(-0.039, 0.022, 0.)], 5), |_| 0.0055, 8);
    m.mat(Mat::PaintFix).color(0.16, 0.065, 0.03).at(vec3(-0.075, 0.074, 0.02)).disc(0.037, 24);
    m.mat(Mat::FurFix).color(1.9, 1.85, 1.8);
    for i in 0..7 {
        let a = i as f32 * 2.4;
        let d = 0.023 * (i as f32 / 7.).sqrt();
        m.at_rot(vec3(-0.075 + a.cos() * d, 0.079, 0.02 + a.sin() * d), Quat::from_rotation_y(r.f() * 3.)).rbox(vec3(0.014, 0.012, 0.014), 0.004);
    }
    m.mat(Mat::PlainFix).color(1.7, 1.65, 1.55).at(vec3(0.08, 0., 0.));
    m.lathe(&[(0., 0.), (0.05, 0.), (0.085, 0.010), (0.088, 0.013), (0.083, 0.013), (0.05, 0.005), (0., 0.005)], 40);
    for i in 0..5 {
        let a = i as f32 * 1.3;
        let p = vec3(0.08 + a.cos() * 0.034, 0.008 + i as f32 * 0.0055, a.sin() * 0.034);
        m.mat(Mat::PlainFix).color(0.95, 0.52, 0.22).at_rot(p, Quat::from_rotation_x(r.pm(0.14)) * Quat::from_rotation_z(r.pm(0.14)));
        m.lathe(&[(0., 0.), (0.027, 0.), (0.030, 0.004), (0.026, 0.009), (0., 0.011)], 18);
        for _ in 0..6 {
            let (b, d) = (r.f() * TAU, r.f() * 0.021);
            m.mat(Mat::PlainFix).color(0.11, 0.045, 0.02).at(p + vec3(b.cos() * d, 0.0095, b.sin() * d)).sphere(0.0034, 8);
        }
    }
}

fn curtains(m: &mut Mesh) {
    // Pair of panels sized for the larger windows; centre is the window centre.
    let (hw, top, drop) = (1.12, 1.05, 1.95);
    m.mat(Mat::Iron).at(Vec3::ZERO).rod(vec3(-hw - 0.1, top, 0.13), vec3(hw + 0.1, top, 0.13), 0.011, 12);
    for s in [-1.0f32, 1.0] {
        m.at(vec3(s * (hw + 0.1), top, 0.13)).sphere(0.024, 16);
        m.at(Vec3::ZERO).rod(vec3(s * hw, top, 0.0), vec3(s * hw, top, 0.13), 0.008, 8);
        m.mat(Mat::Tartan).at(Vec3::ZERO);
        let start = m.verts.len();
        let first = m.idx.len();
        let f = |u: f32, v: f32| {
            // Gathered at a tie-back two thirds of the way down.
            let pinch = 1.0 - 0.45 * (-((v - 0.62) / 0.2).powi(2)).exp();
            let width = 0.40 * pinch;
            let x = s * (hw + 0.04 - u * width);
            let fold = (u * 30.0 + 0.6 * fbm(vec3(u * 3., v * 1.5, s))).sin() * 0.028 * (0.6 + 0.4 * pinch);
            vec3(x, top - 0.02 - v * drop, 0.13 + fold)
        };
        let (cu, cv) = (64, 26);
        for i in 0..cu {
            for j in 0..cv {
                let (u0, u1) = (i as f32 / cu as f32, (i + 1) as f32 / cu as f32);
                let (v0, v1) = (j as f32 / cv as f32, (j + 1) as f32 / cv as f32);
                use glam::vec2;
                let uv = |u: f32, v: f32| vec2(u * 0.85, v * drop);
                let q = [f(u0, v1), f(u1, v1), f(u1, v0), f(u0, v0)];
                let t = [uv(u0, v1), uv(u1, v1), uv(u1, v0), uv(u0, v0)];
                if s > 0.0 { m.quad_uv([q[1], q[0], q[3], q[2]], [t[1], t[0], t[3], t[2]]); } else { m.quad_uv(q, t); }
            }
        }
        m.smooth(start, first);
        m.mat(Mat::Brass);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_item_builds_and_rests_on_its_surface() {
        for item in ITEMS {
            let mut m = Mesh::new();
            (item.build)(&mut m);
            assert!(m.tris() > 0, "{} is empty", item.key);
            assert!(m.verts.iter().all(|v| v.pos.iter().all(|c| c.is_finite())), "{} has NaNs", item.key);
            let (lo, hi) = m.bounds();
            assert!((hi - lo).max_element() < 3.6, "{} is {}", item.key, hi - lo);
            match item.surface {
                Surface::Floor | Surface::Rug => assert!(lo.y > -0.03 && lo.y < 0.03, "{} floats at {}", item.key, lo.y),
                Surface::Wall => assert!(lo.z > -0.06, "{} sinks {} into the wall", item.key, lo.z),
                Surface::Anywhere => {}
            }
        }
    }

    #[test]
    fn keys_are_unique() {
        let mut keys: Vec<_> = ITEMS.iter().map(|i| i.key).collect();
        keys.sort_unstable();
        keys.dedup();
        assert_eq!(keys.len(), ITEMS.len());
    }
}
