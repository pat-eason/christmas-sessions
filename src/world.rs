//! What is in the room right now: placed furniture, tree dressing and the
//! sessions hanging on the tree.

use crate::{
    render::types::{Draw, GpuLight, GpuSlot, MASK_BULB, MASK_FOLIAGE, MASK_SOLID},
    scene::{
        material::Mat,
        catalog::{self, ITEMS, Surface},
        mesh::Mesh,
        room::{self, Hearth, WINDOWS},
        tree::{self, BULB_COUNT, BulbKind, Garland, Ornament, Site, TREE_POS, Topper},
    },
    sessions::{Session, State},
};
use glam::{Affine3A, Quat, Vec2, Vec3, vec3};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap};

pub const ORNAMENT_SLOTS: usize = 110;
pub const SLOT_COUNT: usize = BULB_COUNT + ORNAMENT_SLOTS + 1;
const TOPPER_SLOT: usize = SLOT_COUNT - 1;
/// Extra slots past the light sources, drawn only as out-of-focus discs.
pub const MAX_SPARKS: usize = 900;

/// Every mesh the app can show, built once at startup.
pub struct Library {
    pub meshes: Vec<Mesh>,
    shell: usize,
    hearth: [usize; 2],
    exterior: usize,
    stand: usize,
    wood: usize,
    twigs: usize,
    proxy: usize,
    wire: usize,
    bulb: usize,
    ornaments: usize,
    garlands: usize,
    toppers: usize,
    items: usize,
    pub hand: usize,
    pub glasses: usize,
    pub tree: tree::Tree,
    pub bulbs: Vec<Site>,
    /// Bough tips in hanging order: spread out, best seen ones first.
    pub hang_order: Vec<usize>,
    bounds: Vec<(Vec3, Vec3)>,
    /// Fairy lights and candle flames modelled into each item.
    sparks: Vec<Vec<Spark>>,
}

#[derive(Clone, Copy)]
struct Spark {
    pos: Vec3,
    radius: f32,
    color: Vec3,
}

/// Finds the tiny emitters in a mesh. Each is built in one go, so its vertices
/// are consecutive and close together.
fn find_sparks(m: &Mesh) -> Vec<Spark> {
    let emits = |mat: u32| match mat {
        m if m == Mat::Fairy as u32 => Some(vec3(1.0, 0.62, 0.27) * 0.75),
        m if m == Mat::Flame as u32 => Some(vec3(1.0, 0.55, 0.18) * 1.15),
        _ => None,
    };
    let mut out = vec![];
    let mut run: Option<(Vec3, Vec3, Vec3)> = None;
    let mut close = |run: &mut Option<(Vec3, Vec3, Vec3)>| {
        if let Some((lo, hi, color)) = run.take() {
            let radius = (hi - lo).min_element() * 0.5;
            // Lamp bulbs hide inside their shades.
            if radius < 0.012 {
                out.push(Spark { pos: (lo + hi) * 0.5, radius, color });
            }
        }
    };
    let mut last = Vec3::ZERO;
    for v in &m.verts {
        let p = Vec3::from(v.pos);
        let step = p.distance(std::mem::replace(&mut last, p));
        let Some(color) = emits(v.material) else {
            close(&mut run);
            continue;
        };
        // Further than any two neighbours on one bulb.
        if step > 0.015 {
            close(&mut run);
        }
        run = Some(run.map_or((p, p, color), |(lo, hi, c)| (lo.min(p), hi.max(p), c)));
    }
    close(&mut run);
    out
}

type Job = Box<dyn FnOnce() -> Mesh + Send>;

impl Library {
    pub fn build() -> Self {
        let mut jobs: Vec<Job> = Vec::new();
        let mut add = |f: Job| {
            jobs.push(f);
            jobs.len() - 1
        };
        let shell = add(Box::new(room::shell));
        let hearth = [
            add(Box::new(|| room::fireplace(Hearth::Stone))),
            add(Box::new(|| room::fireplace(Hearth::Brick))),
        ];
        let exterior = add(Box::new(room::exterior));
        let stand = add(Box::new(tree::stand));
        let many = |add: &mut dyn FnMut(Job) -> usize, list: Vec<Job>| {
            list.into_iter().map(|j| add(j)).collect::<Vec<_>>()[0]
        };
        let twigs = many(&mut add, (0..tree::TWIG_KINDS).map(|k| Box::new(move || tree::twig(k, false)) as Job).collect());
        let bulb = many(&mut add, BulbKind::ALL.iter().map(|k| Box::new(move || tree::bulb(*k)) as Job).collect());
        let ornaments = many(&mut add, Ornament::ALL.iter().map(|k| Box::new(move || tree::ornament(*k)) as Job).collect());
        let garlands = many(&mut add, Garland::ALL.iter().map(|k| Box::new(move || tree::garland(*k).unwrap_or_default()) as Job).collect());
        let toppers = many(&mut add, Topper::ALL.iter().map(|k| Box::new(move || tree::topper(*k).unwrap_or_default()) as Job).collect());
        let hand = add(Box::new(crate::scene::hand::hand));
        let glasses = add(Box::new(crate::scene::hand::glasses));
        let items = many(&mut add, ITEMS.iter().map(|i| Box::new(move || {
            let mut m = Mesh::new();
            (i.build)(&mut m);
            m
        }) as Job).collect());

        // Heavy meshes first so that the threads finish together.
        let mut meshes: Vec<Mesh> = std::thread::scope(|s| {
            let handles: Vec<_> = jobs.into_iter().map(|j| s.spawn(j)).collect();
            handles.into_iter().map(|h| h.join().expect("mesh builder")).collect()
        });
        let mut tree = tree::grow();
        let wood = meshes.len();
        meshes.push(std::mem::take(&mut tree.wood));
        let proxy = meshes.len();
        meshes.push(tree::ray_proxy(&tree));
        let string = tree::light_string();
        let wire = meshes.len();
        meshes.push(string.wire);
        let bounds = meshes.iter().map(|m| if m.verts.is_empty() { (Vec3::ZERO, Vec3::ZERO) } else { m.bounds() }).collect();
        let hang_order = hang_order(&tree.tips);
        let sparks = meshes[items..items + ITEMS.len()].iter().map(find_sparks).collect();
        Self { meshes, shell, hearth, exterior, stand, wood, twigs, proxy, wire, bulb, ornaments, garlands, toppers, items, hand, glasses, tree, bulbs: string.bulbs, hang_order, bounds, sparks }
    }

    pub fn item_bounds(&self, item: usize) -> (Vec3, Vec3) {
        self.bounds[self.items + item]
    }
    /// The exterior is too large and too far away to be worth tracing.
    pub fn is_traced(&self, mesh: usize) -> bool {
        mesh != self.exterior
    }
}

/// Greedy farthest-point ordering that favours the side facing the room.
fn hang_order(tips: &[Site]) -> Vec<usize> {
    let room = vec3(-0.5, 0.0, 1.0).normalize();
    let mut best = vec![f32::MAX; tips.len()];
    let mut order = Vec::new();
    let mut next = tips
        .iter()
        .enumerate()
        .max_by(|a, b| (a.1.out.dot(room) - (a.1.pos.y - 1.2).abs()).total_cmp(&(b.1.out.dot(room) - (b.1.pos.y - 1.2).abs())))
        .map_or(0, |(i, _)| i);
    while order.len() < tips.len().min(170) {
        order.push(next);
        best[next] = -1.0;
        for (i, t) in tips.iter().enumerate() {
            if best[i] >= 0.0 {
                best[i] = best[i].min(t.pos.distance(tips[next].pos));
            }
        }
        // The first few dozen go where people look; later ones fill the back.
        let bias = if order.len() < 46 { 0.75 } else { 0.15 };
        let score = |i: usize| best[i] * (1.0 + bias * tips[i].out.dot(room)) * if tips[i].pos.y > 2.12 { 0.3 } else { 1.0 };
        next = (0..tips.len()).filter(|i| best[*i] > 0.0).max_by(|a, b| score(*a).total_cmp(&score(*b))).unwrap_or(0);
    }
    order
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Placed {
    pub item: String,
    pub pos: Vec3,
    pub yaw: f32,
    #[serde(default)]
    pub tint: usize,
    #[serde(default = "yes")]
    pub lit: bool,
}
fn yes() -> bool {
    true
}

impl Placed {
    pub fn new(item: &str, pos: Vec3, yaw_degrees: f32, tint: usize) -> Self {
        Self { item: item.into(), pos, yaw: yaw_degrees.to_radians(), tint, lit: true }
    }
    pub fn index(&self) -> Option<usize> {
        catalog::find(&self.item)
    }
    pub fn transform(&self) -> Affine3A {
        Affine3A::from_rotation_translation(Quat::from_rotation_y(self.yaw), self.pos)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum OrnamentSet {
    None,
    Classic,
    Vintage,
    Emerald,
    Frost,
}

impl OrnamentSet {
    pub const ALL: [OrnamentSet; 5] = [OrnamentSet::Classic, OrnamentSet::Vintage, OrnamentSet::Emerald, OrnamentSet::Frost, OrnamentSet::None];
    pub fn label(self) -> &'static str {
        match self {
            OrnamentSet::None => "Sessions only",
            OrnamentSet::Classic => "Classic red and gold",
            OrnamentSet::Vintage => "Vintage glass",
            OrnamentSet::Emerald => "Emerald and champagne",
            OrnamentSet::Frost => "Frost and silver",
        }
    }
    fn palette(self) -> (&'static [Ornament], &'static [[f32; 3]]) {
        use Ornament::*;
        match self {
            OrnamentSet::None => (&[], &[]),
            OrnamentSet::Classic => (
                &[Ball, Snowflake, Star, Matte, Pinecone, Ball, CandyCane, Bell, Swirl],
                &[[0.75, 0.015, 0.02], [0.95, 0.62, 0.22], [0.70, 0.02, 0.03], [0.92, 0.80, 0.62]],
            ),
            OrnamentSet::Vintage => (
                &[Finial, Banded, Teardrop, Swirl, Bell, Snowflake, Finial, Icicle],
                &[[0.78, 0.02, 0.03], [0.04, 0.36, 0.13], [0.92, 0.66, 0.26], [0.05, 0.14, 0.42], [0.88, 0.80, 0.68]],
            ),
            OrnamentSet::Emerald => (
                &[Matte, Finial, Ball, Teardrop, Snowflake, Banded, Swirl],
                &[[0.012, 0.17, 0.075], [0.88, 0.72, 0.46], [0.42, 0.66, 0.50], [0.02, 0.10, 0.055], [0.94, 0.86, 0.68]],
            ),
            OrnamentSet::Frost => (
                &[Icicle, Snowflake, Ball, Matte, Teardrop, Star, Icicle],
                &[[0.86, 0.90, 0.95], [0.45, 0.62, 0.82], [0.92, 0.92, 0.94], [0.14, 0.27, 0.50]],
            ),
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Hung {
    pub kind: Ornament,
    pub color: [f32; 3],
    pub tip: usize,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct Decor {
    pub placed: Vec<Placed>,
    pub hung: Vec<Hung>,
    pub ornaments: OrnamentSet,
    pub garland: Garland,
    pub topper: Topper,
    pub hearth: Hearth,
    /// Multiplier on every bulb.
    pub bulb_size: f32,
    #[serde(default)]
    pub lights: LightMode,
    #[serde(default)]
    pub bulbs: BulbKind,
    /// The tree's string can be switched off on its own.
    #[serde(default = "yes")]
    pub tree_lit: bool,
}

/// How the string behaves. In every mode but `Sessions` the bulbs keep to a
/// classic pattern and only the session ornaments report state.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum LightMode {
    #[default]
    Sessions,
    White,
    Multicolor,
    Fade,
    Blink,
    Twinkle,
}

impl LightMode {
    pub const ALL: [LightMode; 6] = [LightMode::Sessions, LightMode::White, LightMode::Multicolor, LightMode::Fade, LightMode::Blink, LightMode::Twinkle];
    pub fn label(self) -> &'static str {
        match self {
            LightMode::Sessions => "Sessions",
            LightMode::White => "White",
            LightMode::Multicolor => "Multicolor",
            LightMode::Fade => "Fade",
            LightMode::Blink => "Blink",
            LightMode::Twinkle => "Twinkle",
        }
    }
    pub fn describe(self) -> &'static str {
        match self {
            LightMode::Sessions => "Each bulb shows its session's project and state.",
            LightMode::White => "Warm white, steady. Ornaments still show sessions.",
            LightMode::Multicolor => "Classic coloured bulbs, steady.",
            LightMode::Fade => "Colours swell and fade in slow waves.",
            LightMode::Blink => "Alternate bulbs blink on and off.",
            LightMode::Twinkle => "Bulbs sparkle at random.",
        }
    }
}

/// Colours of a traditional C9 string, in the order they repeat.
const CLASSIC: [usize; 5] = [0, 1, 2, 3, 4];

/// Colour and level of bulb `i` in one of the classic modes.
pub fn classic_bulb(mode: LightMode, i: usize, t: f32) -> Vec3 {
    let color = |k: usize| Vec3::from(PALETTE[CLASSIC[k % CLASSIC.len()]].1);
    let phase = (i as f32 * 0.754_877_7).fract();
    let smooth = |x: f32| x.clamp(0.0, 1.0).powi(2) * (3.0 - 2.0 * x.clamp(0.0, 1.0));
    match mode {
        LightMode::Sessions | LightMode::White => Vec3::from(PALETTE[7].1) * 0.82,
        LightMode::Multicolor => color(i) * 0.85,
        LightMode::Fade => {
            // Three interleaved sets, each a third of a cycle apart.
            let w = 0.5 + 0.5 * (t * 0.85 - (i % 3) as f32 * std::f32::consts::TAU / 3.0).sin();
            color(i) * (0.06 + 1.05 * smooth(w))
        }
        LightMode::Blink => {
            let on = (t * 0.9 + if i % 2 == 0 { 0.0 } else { 0.5 }).fract();
            // Incandescent filaments take a moment to warm and cool.
            // Each set stays on a little past its half so the string never goes dark.
            let level = smooth(on / 0.08).min(smooth((0.60 - on) / 0.10));
            color(i) * (0.04 + 1.05 * level)
        }
        LightMode::Twinkle => {
            let a = (t * (1.7 + phase * 2.9) + phase * 61.0).sin();
            let b = (t * (2.9 + phase * 1.3) + phase * 17.0).sin();
            color(i) * (0.32 + 1.7 * (a * b).max(0.0).powi(3))
        }
    }
}

impl Default for Decor {
    fn default() -> Self {
        let p = Placed::new;
        let mantel = room::MANTEL_TOP;
        let mz = -2.28;
        let fx = room::FIRE_X;
        let table = vec3(-0.95, 0.421, 0.42);
        Self {
            placed: vec![
                p("jute", vec3(-0.75, 0., 0.45), 0., 0),
                p("sofa", vec3(-2.72, 0., 0.72), 90., 0),
                p("chest", vec3(-0.95, 0., 0.42), 90., 0),
                p("armchair", vec3(2.55, 0., 0.15), -118., 0),
                p("hide", vec3(1.35, 0.0, 0.75), 20., 0),
                p("rocker", vec3(-2.9, 0., -1.28), 62., 0),
                p("side-table", vec3(3.22, 0., 0.98), -90., 0),
                p("table-lamp", vec3(3.22, 0.58, 0.98), 0., 0),
                p("bookcase", vec3(3.36, 0., 2.15), -90., 0),
                p("floor-lamp", vec3(-3.22, 0., 1.95), 0., 0),
                p("firewood", vec3(-3.12, 0., -2.42), 20., 0),
                p("pine-garland", vec3(fx, mantel, mz), 0., 0),
                p("mantel-clock", vec3(fx, mantel, mz - 0.03), 0., 0),
                p("candles", vec3(fx - 0.42, mantel, mz - 0.01), 10., 0),
                p("candlestick", vec3(fx + 0.36, mantel, mz - 0.02), 0., 0),
                p("candlestick", vec3(fx + 0.50, mantel, mz + 0.01), 0., 1),
                p("nutcracker", vec3(fx + 0.80, mantel, mz), -8., 0),
                p("nutcracker", vec3(fx - 0.82, mantel, mz), 8., 1),
                p("stocking", vec3(fx - 0.62, mantel - 0.05, room::MANTEL_FRONT + 0.004), 0., 0),
                p("stocking", vec3(fx - 0.21, mantel - 0.05, room::MANTEL_FRONT + 0.004), 0., 1),
                p("stocking", vec3(fx + 0.20, mantel - 0.05, room::MANTEL_FRONT + 0.004), 0., 3),
                p("stocking", vec3(fx + 0.60, mantel - 0.05, room::MANTEL_FRONT + 0.004), 0., 0),
                p("tree-sign", vec3(fx, 2.26, room::CHIMNEY_FRONT + 0.075), 0., 0),
                p("wreath", WINDOWS[2].center + vec3(0.12, 0.12, 0.), 90., 0),
                p("painting", vec3(-room::HALF_X + room::LOG_FACE, 1.72, 1.25), 90., 0),
                p("snowshoes", vec3(room::HALF_X - room::LOG_FACE, 1.62, 1.28), -90., 0),
                p("wall-clock", vec3(0.95, 1.75, room::HALF_Z - room::LOG_FACE), 180., 0),
                p("cocoa", table + vec3(0.02, 0., 0.22), 25., 0),
                p("books", table + vec3(0.06, 0., -0.28), 70., 0),
                p("pinecones", table + vec3(-0.05, 0., -0.02), 0., 0),
                p("lantern", vec3(fx + 1.08, room::HEARTH_TOP, -2.12), 15., 0),
                p("poinsettia", vec3(fx - 1.06, room::HEARTH_TOP, -2.14), 0., 0),
                p("gift-stack", vec3(0.12, 0., -0.78), 20., 0),
                p("gift", vec3(1.42, 0., -0.86), -25., 1),
                p("gift-tall", vec3(1.70, 0., -1.22), 10., 3),
                p("gift-flat", vec3(0.62, 0., -0.58), 8., 2),
                p("gift", vec3(-0.12, 0., -1.28), 60., 4),
                p("gift-flat", vec3(1.04, 0., -0.60), -14., 0),
            ],
            hung: vec![],
            ornaments: OrnamentSet::Classic,
            garland: Garland::Ribbon,
            topper: Topper::Moravian,
            hearth: Hearth::Stone,
            bulb_size: 1.0,
            lights: LightMode::Sessions,
            bulbs: BulbKind::default(),
            tree_lit: true,
        }
    }
}

/// Bulb glass colours. Linear RGB, roughly equal perceived brightness.
pub const PALETTE: [(&str, [f32; 3]); 12] = [
    ("red", [1.0, 0.022, 0.012]),
    ("green", [0.035, 0.80, 0.075]),
    ("blue", [0.045, 0.13, 1.0]),
    ("amber", [1.0, 0.36, 0.025]),
    ("pink", [1.0, 0.085, 0.34]),
    ("teal", [0.015, 0.66, 0.56]),
    ("violet", [0.38, 0.055, 1.0]),
    ("warm white", [1.0, 0.60, 0.26]),
    ("lime", [0.36, 0.80, 0.03]),
    ("sky", [0.12, 0.46, 1.0]),
    ("orange", [1.0, 0.15, 0.010]),
    ("cool white", [0.72, 0.84, 1.0]),
];

/// Remembers which colour each project has, so it never changes under you.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(transparent)]
pub struct ProjectColors(BTreeMap<String, usize>);

impl ProjectColors {
    /// Gives new projects the least used colour among those on the tree.
    pub fn assign(&mut self, sessions: &[Session]) {
        for s in sessions {
            if self.0.contains_key(&s.project) {
                continue;
            }
            let mut used = [0usize; PALETTE.len()];
            let mut seen: Vec<&str> = vec![];
            for other in sessions {
                if let Some(c) = self.0.get(&other.project)
                    && !seen.contains(&other.project.as_str())
                {
                    seen.push(&other.project);
                    used[*c % PALETTE.len()] += 1;
                }
            }
            let pick = (0..PALETTE.len()).min_by_key(|i| (used[*i], *i)).unwrap_or(0);
            self.0.insert(s.project.clone(), pick);
        }
    }
    pub fn index(&self, project: &str) -> usize {
        self.0.get(project).copied().unwrap_or(7) % PALETTE.len()
    }
    pub fn set(&mut self, project: &str, color: usize) {
        self.0.insert(project.to_owned(), color % PALETTE.len());
    }
    pub fn color(&self, project: &str) -> Vec3 {
        PALETTE[self.index(project)].1.into()
    }
}

/// Which bulbs and ornaments belong to which session.
#[derive(Default)]
pub struct Lighting {
    /// Session index per bulb.
    bulb_owner: Vec<Option<usize>>,
    /// Session index, bough tip and world position per session ornament.
    ornaments: Vec<SessionOrnament>,
}

#[derive(Clone, Copy)]
struct SessionOrnament {
    session: usize,
    tip: usize,
}

impl Lighting {
    pub fn new(sessions: usize) -> Self {
        // Golden-ratio steps mix every session's colour over the whole tree.
        let bulb_owner = (0..BULB_COUNT)
            .map(|i| (sessions > 0).then(|| ((i as f64 * 0.618_033_988_75).fract() * sessions as f64) as usize))
            .collect();
        let copies = match sessions {
            0..=8 => 3,
            9..=24 => 2,
            _ => 1,
        };
        let ornaments = (0..sessions * copies)
            .take(ORNAMENT_SLOTS)
            .map(|k| SessionOrnament { session: k % sessions.max(1), tip: k })
            .collect();
        Self { bulb_owner, ornaments }
    }
}

/// Brightness of one bulb. `phase` is unique per bulb, `along` its position on
/// the string.
pub fn bulb_level(state: State, t: f32, phase: f32, along: f32) -> f32 {
    match state {
        State::Waiting => {
            let s = (t * std::f32::consts::TAU * 0.85).sin();
            0.14 + 2.1 * (s * 3.5 + 0.8).clamp(0.0, 1.0)
        }
        State::Running => {
            let a = (t * (2.1 + phase * 2.4) + phase * 40.0).sin();
            let b = (t * (3.7 + phase * 1.9) + phase * 91.0).sin();
            0.62 + 1.5 * (a * b).max(0.0).powi(2) + 0.16 * a
        }
        State::Monitoring => 0.28 + 0.95 * (0.5 + 0.5 * (t * 1.25).sin()).powf(1.6),
        State::Background => {
            let w = 0.5 + 0.5 * (along * 0.9 - t * 4.2).sin();
            0.26 + 1.45 * w.powi(4)
        }
        State::Error => {
            let n = (t * 23.0 + phase * 3.0).sin() * (t * 13.7).sin() * (t * 5.1 + 1.0).sin();
            if n > 0.12 { 0.12 } else { 1.0 }
        }
        State::Done => 0.82,
        State::Ended => 0.07,
    }
}

/// Session-ornament shape by state, so status reads even in a still frame.
fn ornament_for(state: State) -> Ornament {
    match state {
        State::Waiting => Ornament::Banded,
        State::Running => Ornament::Snowflake,
        State::Monitoring => Ornament::Swirl,
        State::Background => Ornament::Swirl,
        State::Error => Ornament::Ball,
        State::Done => Ornament::Ball,
        State::Ended => Ornament::Matte,
    }
}

pub const LAMP_POWER: f32 = 4.6;

/// Lists every mesh instance for the current decoration and sessions.
pub fn instances(lib: &Library, decor: &Decor, lighting: &Lighting, sessions: &[Session], colors: &ProjectColors) -> Vec<Draw> {
    let mut out = Vec::with_capacity(8000);
    let id = Affine3A::IDENTITY;
    let base = Affine3A::from_translation(TREE_POS);
    out.push(Draw::new(lib.shell, id));
    out.push(Draw::new(lib.hearth[decor.hearth as usize], id));
    out.push(Draw::new(lib.exterior, id));
    out.push(Draw::new(lib.stand, base));
    out.push(Draw::new(lib.wood, base).mask(MASK_FOLIAGE));
    out.push(Draw::new(lib.wire, base).mask(MASK_BULB));
    for t in &lib.tree.twigs {
        let mut d = Draw::new(lib.twigs + t.kind, base * t.xf);
        d.traced = false;
        d.tint[3] = t.shade;
        out.push(d);
    }
    let mut proxy = Draw::new(lib.proxy, base).mask(MASK_FOLIAGE);
    proxy.visible = false;
    out.push(proxy);
    for (i, b) in lib.bulbs.iter().enumerate() {
        let q = Quat::from_rotation_arc(Vec3::Y, b.out);
        let xf = base * Affine3A::from_scale_rotation_translation(Vec3::splat(decor.bulb_size), q, b.pos);
        out.push(Draw::new(lib.bulb + index_of(&BulbKind::ALL, decor.bulbs), xf).mask(MASK_BULB).slot(i));
    }

    let mut taken = vec![false; lib.hang_order.len()];
    let mut hang = |out: &mut Vec<Draw>, order: usize, kind: Ornament, color: Vec3, slot: Option<usize>, size: f32| {
        let Some(&tip) = lib.hang_order.get(order) else { return };
        taken[order] = true;
        let xf = base * ornament_transform(&lib.tree.tips[tip], order, size);
        let mut d = Draw::new(lib.ornaments + kind as usize, xf).mask(MASK_SOLID);
        d.tint = [color.x, color.y, color.z, 1.0];
        if let Some(s) = slot {
            d = d.slot(s);
        }
        out.push(d);
    };
    for (k, o) in lighting.ornaments.iter().enumerate() {
        let Some(s) = sessions.get(o.session) else { continue };
        let c = colors.color(&s.project);
        // Deep glass: the glow inside supplies the brightness.
        let glass = if s.state == State::Ended { c * 0.10 + 0.02 } else { c * 0.55 + 0.02 };
        hang(&mut out, o.tip, ornament_for(s.state), glass, Some(BULB_COUNT + k), 1.16);
    }
    for h in &decor.hung {
        if let Some(order) = lib.hang_order.iter().position(|t| *t == h.tip) {
            hang(&mut out, order, h.kind, h.color.into(), None, 1.0);
        }
    }
    let (kinds, tints) = decor.ornaments.palette();
    if !kinds.is_empty() {
        for order in 0..lib.hang_order.len().min(128) {
            if taken[order] {
                continue;
            }
            let kind = kinds[order * 7 % kinds.len()];
            let tint = tints[(order * 5 + order / 3) % tints.len()];
            let Some(&tip) = lib.hang_order.get(order) else { continue };
            let xf = base * ornament_transform(&lib.tree.tips[tip], order, 0.92);
            let mut d = Draw::new(lib.ornaments + kind as usize, xf).mask(MASK_SOLID);
            d.tint = [tint[0], tint[1], tint[2], 1.0];
            out.push(d);
        }
    }
    if decor.garland != Garland::None {
        let mut d = Draw::new(lib.garlands + index_of(&Garland::ALL, decor.garland), base).mask(MASK_BULB);
        d.tint = [0.50, 0.022, 0.026, 1.0];
        out.push(d);
    }
    if decor.topper != Topper::None {
        let xf = base * Affine3A::from_rotation_translation(Quat::from_rotation_y(-0.25), tree::topper_center(decor.topper));
        out.push(Draw::new(lib.toppers + index_of(&Topper::ALL, decor.topper), xf).mask(MASK_BULB).slot(TOPPER_SLOT));
    }
    for p in &decor.placed {
        let Some(i) = p.index() else { continue };
        let mut d = Draw::new(lib.items + i, p.transform());
        if let Some((_, c)) = ITEMS[i].tints.get(p.tint).or_else(|| ITEMS[i].tints.first()) {
            d.tint = [c[0], c[1], c[2], 1.0];
        }
        d.unlit = !p.lit;
        out.push(d);
    }
    out
}

fn index_of<T: PartialEq>(all: &[T], v: T) -> usize {
    all.iter().position(|x| *x == v).unwrap_or(0)
}

fn ornament_transform(tip: &Site, order: usize, size: f32) -> Affine3A {
    let yaw = tip.out.x.atan2(tip.out.z) + (order as f32 * 1.7).sin() * 0.4;
    Affine3A::from_scale_rotation_translation(Vec3::splat(size), Quat::from_rotation_y(yaw), tip.pos + tip.out * 0.012)
}

/// Per-frame colour of every bulb, session ornament and the topper.
pub fn slots(lib: &Library, decor: &Decor, lighting: &Lighting, sessions: &[Session], colors: &ProjectColors, t: f32, focus: Option<usize>, out: &mut Vec<GpuSlot>) {
    out.clear();
    let tint = |s: &Session| {
        let c = colors.color(&s.project);
        if s.state == State::Error { c.lerp(Vec3::from(PALETTE[0].1), 0.75) } else { c }
    };
    // The chosen session lights up hard; everything else steps back.
    let emphasis = |owner: usize, level: f32| match focus {
        Some(f) if f == owner => level.max(0.9) * 3.4,
        Some(_) => level * 0.24,
        None => level,
    };
    let chosen = |owner: usize| focus == Some(owner);
    for (i, b) in lib.bulbs.iter().enumerate() {
        let pos = TREE_POS + b.pos + b.out * decor.bulbs.reach() * decor.bulb_size;
        let phase = (i as f32 * 0.754_877_7).fract();
        let owner = lighting.bulb_owner.get(i).copied().flatten().and_then(|o| Some((o, sessions.get(o)?)));
        let c = match (decor.lights, owner) {
            (LightMode::Sessions, Some((o, s))) => tint(s) * emphasis(o, bulb_level(s.state, t, phase, i as f32)),
            // A chosen session shows its own colour whatever the mode.
            (_, Some((o, s))) if chosen(o) => tint(s) * emphasis(o, 1.0),
            (mode, Some((o, _))) => classic_bulb(mode, i, t) * emphasis(o, 1.0),
            // Nobody is working: leave the tree softly lit.
            (LightMode::Sessions, None) => Vec3::from(PALETTE[7].1) * 0.55,
            (mode, None) => classic_bulb(mode, i, t),
        };
        let power = if owner.is_some_and(|(o, _)| chosen(o)) { 2.0 } else { 1.0 };
        let c = if decor.tree_lit { decor.bulbs.shade(c) } else { Vec3::ZERO };
        out.push(GpuSlot { pos: pos.extend(decor.bulbs.radius() * decor.bulb_size).into(), col: c.extend(power).into() });
    }
    for k in 0..ORNAMENT_SLOTS {
        let slot = lighting.ornaments.get(k).and_then(|o| {
            let s = sessions.get(o.session)?;
            let pos = ornament_center(lib, o.tip)?;
            let calm = 0.35 + 0.65 * bulb_level(s.state, t, 0.5, k as f32 * 3.0);
            let level = if s.state == State::Ended { 0.05 } else { calm };
            let level = if chosen(o.session) { level.max(0.8) * 3.0 } else { emphasis(o.session, level) };
            Some(GpuSlot { pos: pos.extend(0.047).into(), col: (tint(s) * level).extend(0.25).into() })
        });
        out.push(slot.unwrap_or(GpuSlot { pos: [0.0, -50.0, 0.0, 0.01], col: [0.0; 4] }));
    }
    let lit = if decor.topper.glows() { 1.0 } else { 0.0 };
    let pos = TREE_POS + tree::topper_center(decor.topper);
    out.push(GpuSlot { pos: pos.extend(0.05).into(), col: (vec3(1.0, 0.58, 0.24) * 0.46 * lit).extend(9.0).into() });
    for p in decor.placed.iter().filter(|p| p.lit) {
        let Some(i) = p.index() else { continue };
        let xf = p.transform();
        out.extend(lib.sparks[i].iter().map(|s| GpuSlot { pos: xf.transform_point3(s.pos).extend(s.radius).into(), col: s.color.extend(1.0).into() }));
    }
    out.truncate(SLOT_COUNT + MAX_SPARKS);
}

fn ornament_center(lib: &Library, order: usize) -> Option<Vec3> {
    let tip = &lib.tree.tips[*lib.hang_order.get(order)?];
    Some(TREE_POS + tip.pos + tip.out * 0.012 - Vec3::Y * 0.076)
}

/// Where the camera should look to show a session.
pub fn session_anchor(lib: &Library, lighting: &Lighting, session: usize) -> Option<Vec3> {
    ornament_center(lib, lighting.ornaments.iter().find(|o| o.session == session)?.tip)
}

pub fn lights(decor: &Decor, t: f32, out: &mut Vec<GpuLight>) {
    out.clear();
    for (i, p) in decor.placed.iter().enumerate() {
        let Some(item) = p.index().map(|i| &ITEMS[i]) else { continue };
        for g in item.glow.iter().filter(|_| p.lit) {
            let w = if g.candle {
                let k = i as f32 * 2.7;
                1.0 + 0.07 * (t * 9.1 + k).sin() + 0.05 * (t * 14.3 + k * 2.0).sin() + 0.06 * (t * 3.3 + k).sin()
            } else {
                1.0
            };
            let c = Vec3::from(g.color) * g.power * LAMP_POWER * w;
            out.push(GpuLight { pos: p.transform().transform_point3(g.pos).extend(g.radius).into(), col: c.extend(0.0).into() });
        }
    }
    out.truncate(crate::render::types::MAX_LIGHTS);
}

// ------------------------------------------------------------------ picking

#[derive(Clone, Copy, Debug)]
pub struct Ray {
    pub origin: Vec3,
    pub dir: Vec3,
}

#[derive(Clone, Copy, Debug)]
pub struct SurfaceHit {
    pub pos: Vec3,
    pub normal: Vec3,
    pub distance: f32,
    /// Index into `decor.placed`, or none for the cabin itself.
    pub placed: Option<usize>,
}

/// Finds the session whose bulb or ornament is under the cursor.
pub fn pick_session(lib: &Library, lighting: &Lighting, ray: Ray) -> Option<usize> {
    let mut best: Option<(f32, usize)> = None;
    let mut test = |center: Vec3, radius: f32, out: Vec3, owner: usize| {
        let to = center - ray.origin;
        let along = to.dot(ray.dir);
        if along < 0.05 || out.dot(-ray.dir) < -0.15 {
            return;
        }
        let miss = (to - ray.dir * along).length();
        // Generous near misses, but anything closer to the cursor wins.
        let reach = radius + along * 0.006;
        if miss < reach {
            let score = along + miss / reach * 0.35;
            if best.is_none_or(|b| score < b.0) {
                best = Some((score, owner));
            }
        }
    };
    for o in &lighting.ornaments {
        if let Some(c) = ornament_center(lib, o.tip) {
            test(c, 0.046, lib.tree.tips[lib.hang_order[o.tip]].out, o.session);
        }
    }
    for (b, owner) in lib.bulbs.iter().zip(&lighting.bulb_owner) {
        if let Some(owner) = owner {
            let flat = vec3(b.pos.x, 0.0, b.pos.z).normalize_or(Vec3::Z);
            test(TREE_POS + b.pos + b.out * 0.026, 0.014, flat, *owner);
        }
    }
    best.map(|b| b.1)
}

/// Nearest bough tip to the ray, for hanging an ornament by hand.
pub fn pick_tip(lib: &Library, ray: Ray) -> Option<usize> {
    lib.hang_order
        .iter()
        .filter_map(|&tip| {
            let s = &lib.tree.tips[tip];
            let to = TREE_POS + s.pos - ray.origin;
            let along = to.dot(ray.dir);
            let miss = (to - ray.dir * along).length();
            (along > 0.0 && s.out.dot(-ray.dir) > -0.1 && miss < 0.11).then_some((miss + along * 0.05, tip))
        })
        .min_by(|a, b| a.0.total_cmp(&b.0))
        .map(|x| x.1)
}

fn ray_box(ray: Ray, lo: Vec3, hi: Vec3) -> Option<f32> {
    let inv = ray.dir.recip();
    let (a, b) = ((lo - ray.origin) * inv, (hi - ray.origin) * inv);
    let near = a.min(b).max_element().max(0.0);
    let far = a.max(b).min_element();
    (near <= far).then_some(near)
}

fn ray_mesh(mesh: &Mesh, xf: Affine3A, bounds: (Vec3, Vec3), ray: Ray, limit: f32) -> Option<(f32, Vec3)> {
    let inv = xf.inverse();
    let local = Ray { origin: inv.transform_point3(ray.origin), dir: inv.transform_vector3(ray.dir) };
    if ray_box(local, bounds.0, bounds.1)? > limit {
        return None;
    }
    let mut best: Option<(f32, Vec3)> = None;
    for t in mesh.idx.chunks_exact(3) {
        let p = [0, 1, 2].map(|k| Vec3::from(mesh.verts[t[k] as usize].pos));
        let (e1, e2) = (p[1] - p[0], p[2] - p[0]);
        let h = local.dir.cross(e2);
        let det = e1.dot(h);
        if det.abs() < 1e-12 {
            continue;
        }
        let s = (local.origin - p[0]) / det;
        let u = s.dot(h);
        let q = s.cross(e1);
        let v = local.dir.dot(q);
        let d = e2.dot(q);
        if u >= 0.0 && v >= 0.0 && u + v <= 1.0 && d > 1e-4 && d < best.map_or(limit, |b| b.0) {
            best = Some((d, e1.cross(e2)));
        }
    }
    best.map(|(d, n)| {
        let n = xf.transform_vector3(n).normalize_or(Vec3::Y);
        (d, if n.dot(ray.dir) > 0.0 { -n } else { n })
    })
}

pub fn pick_surface(lib: &Library, decor: &Decor, ray: Ray, ignore: Option<usize>) -> Option<SurfaceHit> {
    let mut best: Option<SurfaceHit> = None;
    let mut consider = |mesh: usize, xf: Affine3A, placed: Option<usize>| {
        let limit = best.map_or(50.0, |b| b.distance);
        if let Some((d, normal)) = ray_mesh(&lib.meshes[mesh], xf, lib.bounds[mesh], ray, limit) {
            best = Some(SurfaceHit { pos: ray.origin + ray.dir * d, normal, distance: d, placed });
        }
    };
    consider(lib.shell, Affine3A::IDENTITY, None);
    consider(lib.hearth[decor.hearth as usize], Affine3A::IDENTITY, None);
    for (i, p) in decor.placed.iter().enumerate() {
        if let Some(item) = p.index().filter(|_| ignore != Some(i)) {
            consider(lib.items + item, p.transform(), Some(i));
        }
    }
    best
}

/// Where an item would sit if dropped at the cursor.
pub fn drop_spot(lib: &Library, decor: &Decor, item: usize, yaw: f32, ray: Ray, ignore: Option<usize>) -> Option<(Vec3, f32)> {
    let (lo, hi) = lib.item_bounds(item);
    match ITEMS[item].surface {
        Surface::Wall => {
            let h = pick_surface(lib, decor, ray, ignore)?;
            if h.normal.y.abs() > 0.6 {
                return None;
            }
            // Snap to the wall's axis: hewn logs are too lumpy to trust.
            let n = if h.normal.x.abs() > h.normal.z.abs() { Vec3::X * h.normal.x.signum() } else { Vec3::Z * h.normal.z.signum() };
            let mut p = h.pos;
            if h.placed.is_none() && p.abs().cmpgt(vec3(room::HALF_X - 0.12, 9.0, room::HALF_Z - 0.12)).any() {
                let wall = vec3(room::HALF_X, 0.0, room::HALF_Z) - Vec3::splat(room::LOG_FACE);
                p = p * (Vec3::ONE - n.abs()) - n * wall.dot(n.abs());
            }
            p.y = p.y.clamp(0.1 - lo.y, room::HEIGHT - 0.05 - hi.y.min(room::HEIGHT * 0.6));
            Some((p, n.x.atan2(n.z)))
        }
        surface => {
            let floor = || (ray.dir.y < -1e-3).then(|| ray.origin + ray.dir * (ray.origin.y / -ray.dir.y));
            let p = match surface {
                Surface::Anywhere => {
                    let h = pick_surface(lib, decor, ray, ignore)?;
                    if h.normal.y > 0.75 {
                        Some(h.pos)
                    } else {
                        // Pointing at the side of something: settle just in
                        // front of it, on whatever is underneath.
                        let origin = h.pos + h.normal * (0.02 + hi.z.max(hi.x));
                        pick_surface(lib, decor, Ray { origin, dir: Vec3::NEG_Y }, ignore)
                            .filter(|b| b.normal.y > 0.75)
                            .map(|b| b.pos)
                            .or_else(floor)
                    }
                }
                _ => floor(),
            }?;
            Some((keep_inside(p, yaw, lo, hi), yaw))
        }
    }
}

/// Slides a footprint back inside the walls.
pub fn keep_inside(mut p: Vec3, yaw: f32, lo: Vec3, hi: Vec3) -> Vec3 {
    let q = Quat::from_rotation_y(yaw);
    let (mut a, mut b) = (Vec2::splat(f32::MAX), Vec2::splat(f32::MIN));
    for x in [lo.x, hi.x] {
        for z in [lo.z, hi.z] {
            let c = q * vec3(x, 0.0, z);
            a = a.min(Vec2::new(c.x, c.z));
            b = b.max(Vec2::new(c.x, c.z));
        }
    }
    let (wx, wz) = (room::HALF_X - room::LOG_FACE - 0.01, room::HALF_Z - room::LOG_FACE - 0.01);
    let fit = |v: f32, lo: f32, hi: f32| if lo <= hi { v.clamp(lo, hi) } else { (lo + hi) * 0.5 };
    p.x = fit(p.x, -wx - a.x, wx - b.x);
    p.z = fit(p.z, -wz - a.y, wz - b.y);
    p
}

/// Count of sessions in each state, for the legend.
pub fn tally(sessions: &[Session]) -> HashMap<State, usize> {
    sessions.iter().fold(HashMap::new(), |mut m, s| {
        *m.entry(s.state).or_default() += 1;
        m
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sessions::demo_sessions;

    #[test]
    fn every_session_gets_bulbs_and_an_ornament() {
        for n in [1, 5, 18, 30, 48] {
            let l = Lighting::new(n);
            for s in 0..n {
                let bulbs = l.bulb_owner.iter().filter(|o| **o == Some(s)).count();
                assert!(bulbs >= BULB_COUNT / n - 3, "session {s} of {n} has {bulbs} bulbs");
                assert!(l.ornaments.iter().any(|o| o.session == s));
            }
        }
    }

    #[test]
    fn no_sessions_still_lights_the_tree() {
        assert!(Lighting::new(0).bulb_owner.iter().all(Option::is_none));
    }

    #[test]
    fn projects_keep_their_colour_and_avoid_sharing() {
        let sessions = demo_sessions();
        let mut c = ProjectColors::default();
        c.assign(&sessions);
        let first = c.index("sleigh");
        let mut all: Vec<_> = c.0.values().copied().collect();
        all.sort_unstable();
        all.dedup();
        assert_eq!(all.len(), c.0.len(), "fewer projects than colours, so none should clash");
        c.assign(&sessions[..3]);
        assert_eq!(c.index("sleigh"), first);
    }

    #[test]
    fn footprints_stay_inside_the_walls() {
        let p = keep_inside(vec3(9.0, 0.0, -9.0), 0.8, vec3(-0.9, 0.0, -0.4), vec3(0.9, 0.8, 0.4));
        assert!(p.x + 0.9 < room::HALF_X && p.z - 0.4 > -room::HALF_Z);
    }

    #[test]
    fn the_default_room_only_uses_known_items() {
        let d = Decor::default();
        assert!(d.placed.iter().all(|p| p.index().is_some()));
        let json = serde_json::to_string(&d).unwrap();
        assert_eq!(serde_json::from_str::<Decor>(&json).unwrap(), d);
    }

    #[test]
    fn small_flames_are_found_and_lamps_are_not() {
        let sparks = |key: &str| {
            let mut m = Mesh::new();
            (ITEMS[catalog::find(key).unwrap()].build)(&mut m);
            find_sparks(&m).len()
        };
        assert_eq!((sparks("candles"), sparks("candlestick"), sparks("table-lamp"), sparks("sofa")), (3, 1, 0, 0));
        assert!((80..400).contains(&sparks("pine-garland")));
    }

    #[test]
    fn classic_modes_stay_within_their_pattern() {
        for mode in LightMode::ALL {
            let levels: Vec<f32> = (0..600).map(|k| classic_bulb(mode, 7, k as f32 * 0.02).max_element()).collect();
            let (lo, hi) = levels.iter().fold((f32::MAX, 0f32), |(a, b), v| (a.min(*v), b.max(*v)));
            match mode {
                LightMode::Sessions | LightMode::White | LightMode::Multicolor => assert!(hi - lo < 1e-6, "{mode:?} should be steady"),
                LightMode::Blink => assert!(lo < 0.1 && hi > 0.9, "{mode:?} goes {lo}..{hi}"),
                _ => assert!(hi > 2.0 * lo, "{mode:?} barely moves: {lo}..{hi}"),
            }
        }
        // Neighbours blink in turn, so the string never goes fully dark.
        let both = (0..200).map(|k| classic_bulb(LightMode::Blink, 0, k as f32 * 0.01).max_element() + classic_bulb(LightMode::Blink, 1, k as f32 * 0.01).max_element());
        assert!(both.fold(f32::MAX, f32::min) > 0.3);
    }

    #[test]
    fn a_chosen_session_outshines_everything() {
        let lib = Library::build();
        let sessions = demo_sessions();
        let mut colors = ProjectColors::default();
        colors.assign(&sessions);
        let lighting = Lighting::new(sessions.len());
        let ended = sessions.iter().position(|s| s.state == State::Ended).unwrap();
        for mode in [LightMode::Sessions, LightMode::Twinkle] {
            let decor = Decor { lights: mode, ..Decor::default() };
            let mut out = vec![];
            slots(&lib, &decor, &lighting, &sessions, &colors, 3.0, Some(ended), &mut out);
            let (mut mine, mut others) = (f32::MAX, 0f32);
            for (i, s) in out[..BULB_COUNT].iter().enumerate() {
                let level = Vec3::from_slice(&s.col[..3]).max_element();
                if lighting.bulb_owner[i] == Some(ended) { mine = mine.min(level) } else { others = others.max(level) }
            }
            // Even a closed session, normally the dimmest, beats every other bulb.
            assert!(mine > 1.5 * others, "{mode:?}: {mine} vs {others}");
        }
    }

    #[test]
    fn waiting_sessions_outshine_finished_ones() {
        let peak = |s| (0..200).map(|i| bulb_level(s, i as f32 * 0.02, 0.3, 4.0)).fold(0.0, f32::max);
        assert!(peak(State::Waiting) > 2.0 * peak(State::Done));
        assert!(peak(State::Ended) < 0.2);
    }
}
