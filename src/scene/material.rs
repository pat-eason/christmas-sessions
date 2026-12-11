//! Materials. The discriminant of [`Mat`] is the index into the GPU material
//! table; [`tex`] names the layers baked by `shaders/bake.wgsl`.

use bytemuck::{Pod, Zeroable};

pub mod tex {
    pub const PLAIN: u32 = 0;
    pub const LOG: u32 = 1;
    pub const FLOOR: u32 = 2;
    pub const BOARD: u32 = 3;
    pub const WALNUT: u32 = 4;
    pub const OAK: u32 = 5;
    pub const STONE: u32 = 6;
    pub const BRICK: u32 = 7;
    pub const MORTAR: u32 = 8;
    pub const TARTAN: u32 = 9;
    pub const LINEN: u32 = 10;
    pub const LEATHER: u32 = 11;
    pub const PERSIAN: u32 = 12;
    pub const STRIPES: u32 = 13;
    pub const JUTE: u32 = 14;
    pub const KNIT: u32 = 15;
    pub const BARK: u32 = 16;
    pub const PAPER_SNOW: u32 = 17;
    pub const PAPER_STRIPE: u32 = 18;
    pub const PAPER_TREES: u32 = 19;
    pub const BRUSHED: u32 = 20;
    pub const WICKER: u32 = 21;
    pub const SNOW: u32 = 22;
    pub const CLOCK: u32 = 23;
    pub const PAINTING: u32 = 24;
    pub const CHAR: u32 = 25;
    pub const ORN_SNOW: u32 = 26;
    pub const ORN_BANDS: u32 = 27;
    pub const FUR: u32 = 28;
    pub const SIGN: u32 = 29;
    pub const ORN_SWIRL: u32 = 30;
    pub const PAGES: u32 = 31;
    pub const PAINT: u32 = 32;
    pub const COUNT: u32 = 33;
}

/// How the lighting pass treats a surface. Mirrored in `common.wgsl`.
pub mod class {
    pub const SOLID: f32 = 0.0;
    /// Thin, translucent, lit from the probe volume instead of per-pixel rays.
    pub const FOLIAGE: f32 = 1.0;
    pub const EXTERIOR: f32 = 2.0;
    /// Colour and brightness come from the instance's bulb slot.
    pub const BULB: f32 = 3.0;
    /// Coloured mirror glass.
    pub const ORNAMENT: f32 = 4.0;
    pub const FABRIC: f32 = 5.0;
    pub const EMBER: f32 = 6.0;
    pub const FLAME: f32 = 7.0;
    /// Lamp shade: diffuse fabric glowing from inside.
    pub const SHADE: f32 = 8.0;
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
pub struct GpuMaterial {
    /// RGB tint (linear); A is how much the instance tint replaces it.
    pub tint: [f32; 4],
    /// Texture layer, repeats per metre, roughness multiplier, metalness.
    pub a: [f32; 4],
    /// Normal strength, class, emission, clear-coat.
    pub b: [f32; 4],
}

macro_rules! materials {
    ($($name:ident { $tint:expr, $layer:expr, scale $scale:expr, rough $r:expr, metal $m:expr, normal $n:expr, $class:expr, emit $e:expr, coat $c:expr }),* $(,)?) => {
        #[derive(Clone, Copy, Debug, PartialEq, Eq)]
        #[repr(u32)]
        pub enum Mat { $($name),* }
        pub fn table() -> Vec<GpuMaterial> {
            vec![$(GpuMaterial {
                tint: $tint,
                a: [$layer as f32, $scale, $r, $m],
                b: [$n, $class, $e, $c],
            }),*]
        }
    };
}

const W: [f32; 4] = [1.0, 1.0, 1.0, 0.0];
/// Fully recolourable by the instance.
const T: [f32; 4] = [1.0, 1.0, 1.0, 1.0];

materials! {
    Plain      { T, tex::PLAIN, scale 1.0, rough 1.0, metal 0.0, normal 0.5, class::SOLID, emit 0.0, coat 0.0 },
    Log        { W, tex::LOG, scale 0.5, rough 1.0, metal 0.0, normal 1.3, class::SOLID, emit 0.0, coat 0.0 },
    Beam       { [0.62, 0.55, 0.5, 0.0], tex::LOG, scale 0.6, rough 1.0, metal 0.0, normal 1.4, class::SOLID, emit 0.0, coat 0.0 },
    Floor      { W, tex::FLOOR, scale 0.7, rough 1.0, metal 0.0, normal 0.6, class::SOLID, emit 0.0, coat 0.35 },
    Board      { W, tex::BOARD, scale 0.7, rough 1.0, metal 0.0, normal 0.8, class::SOLID, emit 0.0, coat 0.0 },
    Walnut     { W, tex::WALNUT, scale 1.4, rough 1.0, metal 0.0, normal 0.4, class::SOLID, emit 0.0, coat 0.5 },
    Oak        { W, tex::OAK, scale 1.2, rough 1.0, metal 0.0, normal 0.7, class::SOLID, emit 0.0, coat 0.15 },
    Painted    { T, tex::PAINT, scale 1.2, rough 1.0, metal 0.0, normal 0.5, class::SOLID, emit 0.0, coat 0.1 },
    Stone      { W, tex::STONE, scale 1.7, rough 1.0, metal 0.0, normal 1.3, class::SOLID, emit 0.0, coat 0.0 },
    Brick      { W, tex::BRICK, scale 2.5, rough 1.0, metal 0.0, normal 1.0, class::SOLID, emit 0.0, coat 0.0 },
    Soot       { [0.085, 0.072, 0.066, 0.0], tex::BRICK, scale 2.5, rough 1.0, metal 0.0, normal 1.0, class::SOLID, emit 0.0, coat 0.0 },
    Mortar     { W, tex::MORTAR, scale 1.1, rough 1.0, metal 0.0, normal 1.0, class::SOLID, emit 0.0, coat 0.0 },
    Tartan     { T, tex::TARTAN, scale 3.0, rough 1.0, metal 0.0, normal 0.8, class::FABRIC, emit 0.0, coat 0.0 },
    Linen      { T, tex::LINEN, scale 4.0, rough 1.0, metal 0.0, normal 1.0, class::FABRIC, emit 0.0, coat 0.0 },
    Leather    { T, tex::LEATHER, scale 2.5, rough 1.0, metal 0.0, normal 0.9, class::SOLID, emit 0.0, coat 0.25 },
    Persian    { T, tex::PERSIAN, scale 1.0, rough 1.0, metal 0.0, normal 0.6, class::FABRIC, emit 0.0, coat 0.0 },
    Stripes    { T, tex::STRIPES, scale 1.0, rough 1.0, metal 0.0, normal 0.6, class::FABRIC, emit 0.0, coat 0.0 },
    Jute       { T, tex::JUTE, scale 1.0, rough 1.0, metal 0.0, normal 1.2, class::FABRIC, emit 0.0, coat 0.0 },
    Knit       { T, tex::KNIT, scale 5.0, rough 1.0, metal 0.0, normal 1.4, class::FABRIC, emit 0.0, coat 0.0 },
    Fur        { T, tex::FUR, scale 3.0, rough 1.0, metal 0.0, normal 1.2, class::FABRIC, emit 0.0, coat 0.0 },
    Bark       { W, tex::BARK, scale 2.5, rough 1.0, metal 0.0, normal 1.5, class::SOLID, emit 0.0, coat 0.0 },
    Needle     { [0.034, 0.105, 0.036, 0.0], tex::PLAIN, scale 1.0, rough 0.62, metal 0.0, normal 0.0, class::FOLIAGE, emit 0.0, coat 0.0 },
    Twig       { [0.075, 0.050, 0.030, 0.0], tex::PLAIN, scale 1.0, rough 0.9, metal 0.0, normal 0.0, class::FOLIAGE, emit 0.0, coat 0.0 },
    PaperSnow  { T, tex::PAPER_SNOW, scale 3.0, rough 1.0, metal 0.0, normal 0.1, class::SOLID, emit 0.0, coat 0.2 },
    PaperStripe{ T, tex::PAPER_STRIPE, scale 3.0, rough 1.0, metal 0.0, normal 0.1, class::SOLID, emit 0.0, coat 0.2 },
    PaperTrees { T, tex::PAPER_TREES, scale 3.0, rough 1.0, metal 0.0, normal 0.1, class::SOLID, emit 0.0, coat 0.1 },
    PaperTartan{ T, tex::TARTAN, scale 4.0, rough 0.55, metal 0.0, normal 0.1, class::SOLID, emit 0.0, coat 0.2 },
    Satin      { T, tex::PLAIN, scale 1.0, rough 0.5, metal 0.0, normal 0.1, class::FABRIC, emit 0.0, coat 0.3 },
    Gold       { [1.0, 0.70, 0.30, 0.0], tex::BRUSHED, scale 3.0, rough 0.55, metal 1.0, normal 0.15, class::SOLID, emit 0.0, coat 0.0 },
    Brass      { [0.80, 0.56, 0.26, 0.0], tex::BRUSHED, scale 3.0, rough 0.9, metal 1.0, normal 0.3, class::SOLID, emit 0.0, coat 0.0 },
    Iron       { [0.10, 0.095, 0.09, 0.0], tex::BRUSHED, scale 3.0, rough 1.3, metal 0.8, normal 0.6, class::SOLID, emit 0.0, coat 0.0 },
    Silver     { [0.9, 0.9, 0.92, 0.0], tex::BRUSHED, scale 3.0, rough 0.5, metal 1.0, normal 0.1, class::SOLID, emit 0.0, coat 0.0 },
    Wicker     { W, tex::WICKER, scale 5.0, rough 1.0, metal 0.0, normal 1.6, class::SOLID, emit 0.0, coat 0.0 },
    Snow       { W, tex::SNOW, scale 0.4, rough 1.0, metal 0.0, normal 1.0, class::EXTERIOR, emit 0.0, coat 0.0 },
    PineFar    { [0.035, 0.065, 0.045, 0.0], tex::PLAIN, scale 1.0, rough 1.0, metal 0.0, normal 0.0, class::EXTERIOR, emit 0.0, coat 0.0 },
    ClockFace  { W, tex::CLOCK, scale 1.0, rough 1.0, metal 0.0, normal 0.1, class::SOLID, emit 0.0, coat 0.3 },
    Painting   { W, tex::PAINTING, scale 1.0, rough 1.0, metal 0.0, normal 0.5, class::SOLID, emit 0.0, coat 0.2 },
    Sign       { W, tex::SIGN, scale 1.0, rough 1.0, metal 0.0, normal 0.6, class::SOLID, emit 0.0, coat 0.0 },
    Ember      { [0.10, 0.08, 0.07, 0.0], tex::CHAR, scale 4.0, rough 1.0, metal 0.0, normal 1.8, class::EMBER, emit 1.0, coat 0.0 },
    Wax        { T, tex::PLAIN, scale 1.0, rough 0.6, metal 0.0, normal 0.1, class::SOLID, emit 0.0, coat 0.2 },
    Flame      { [1.0, 0.55, 0.18, 0.0], tex::PLAIN, scale 1.0, rough 1.0, metal 0.0, normal 0.0, class::FLAME, emit 14.0, coat 0.0 },
    Fairy      { [1.0, 0.62, 0.27, 0.0], tex::PLAIN, scale 1.0, rough 1.0, metal 0.0, normal 0.0, class::FLAME, emit 9.0, coat 0.0 },
    Bulb       { T, tex::PLAIN, scale 1.0, rough 0.25, metal 0.0, normal 0.0, class::BULB, emit 1.0, coat 0.0 },
    BulbLed    { T, tex::PLAIN, scale 1.0, rough 0.15, metal 0.0, normal 0.0, class::BULB, emit 1.0, coat 1.0 },
    BulbPaint  { T, tex::PLAIN, scale 1.0, rough 0.45, metal 0.0, normal 0.0, class::BULB, emit 1.0, coat 2.0 },
    BulbMini   { T, tex::PLAIN, scale 1.0, rough 0.2, metal 0.0, normal 0.0, class::BULB, emit 1.0, coat 3.0 },
    BulbGlobe  { T, tex::PLAIN, scale 1.0, rough 0.05, metal 0.0, normal 0.0, class::BULB, emit 1.0, coat 4.0 },
    BulbFrost  { T, tex::PLAIN, scale 1.0, rough 0.7, metal 0.0, normal 0.0, class::BULB, emit 1.0, coat 5.0 },
    LampShade  { T, tex::LINEN, scale 6.0, rough 1.0, metal 0.0, normal 0.5, class::SHADE, emit 1.0, coat 0.0 },
    Glass      { T, tex::PLAIN, scale 1.0, rough 0.12, metal 1.0, normal 0.0, class::ORNAMENT, emit 0.0, coat 1.0 },
    GlassSnow  { T, tex::ORN_SNOW, scale 1.0, rough 1.0, metal 1.0, normal 0.5, class::ORNAMENT, emit 0.0, coat 1.0 },
    GlassBands { T, tex::ORN_BANDS, scale 1.0, rough 1.0, metal 1.0, normal 0.5, class::ORNAMENT, emit 0.0, coat 1.0 },
    GlassSwirl { T, tex::ORN_SWIRL, scale 1.0, rough 1.0, metal 1.0, normal 0.3, class::ORNAMENT, emit 0.0, coat 1.0 },
    GlassMatte { T, tex::PLAIN, scale 1.0, rough 0.55, metal 0.85, normal 0.0, class::ORNAMENT, emit 0.0, coat 0.0 },
    Pages      { W, tex::PAGES, scale 4.0, rough 1.0, metal 0.0, normal 0.6, class::SOLID, emit 0.0, coat 0.0 },
    Ceramic    { T, tex::PLAIN, scale 1.0, rough 0.3, metal 0.0, normal 0.0, class::SOLID, emit 0.0, coat 0.8 },
    PlainFix   { W, tex::PLAIN, scale 1.0, rough 1.0, metal 0.0, normal 0.5, class::SOLID, emit 0.0, coat 0.1 },
    PaintFix   { W, tex::PLAIN, scale 1.0, rough 0.7, metal 0.0, normal 0.1, class::SOLID, emit 0.0, coat 0.35 },
    SatinFix   { W, tex::PLAIN, scale 1.0, rough 0.5, metal 0.0, normal 0.1, class::FABRIC, emit 0.0, coat 0.3 },
    FurFix     { W, tex::FUR, scale 3.0, rough 1.0, metal 0.0, normal 1.2, class::FABRIC, emit 0.0, coat 0.0 },
    LinenFix   { W, tex::LINEN, scale 4.0, rough 1.0, metal 0.0, normal 1.0, class::FABRIC, emit 0.0, coat 0.0 },
    KnitFix    { W, tex::KNIT, scale 5.0, rough 1.0, metal 0.0, normal 1.4, class::FABRIC, emit 0.0, coat 0.0 },
    TartanFix  { [0.62, 0.05, 0.05, 1.0], tex::TARTAN, scale 1.0, rough 1.0, metal 0.0, normal 0.5, class::FABRIC, emit 0.0, coat 0.1 },
    Tinsel     { [0.95, 0.95, 0.97, 0.0], tex::PLAIN, scale 1.0, rough 0.5, metal 0.6, normal 0.0, class::SOLID, emit 0.0, coat 0.0 },
    Pewter     { [0.35, 0.36, 0.38, 0.0], tex::BRUSHED, scale 3.0, rough 1.0, metal 1.0, normal 0.3, class::SOLID, emit 0.0, coat 0.0 },
    Skin       { T, tex::PLAIN, scale 1.0, rough 0.62, metal 0.0, normal 0.15, class::FABRIC, emit 0.0, coat 0.0 },
    Acetate    { [0.045, 0.022, 0.012, 0.0], tex::PLAIN, scale 1.0, rough 0.4, metal 0.0, normal 0.1, class::SOLID, emit 0.0, coat 0.9 },
    Wire       { [0.02, 0.05, 0.025, 0.0], tex::PLAIN, scale 1.0, rough 0.6, metal 0.0, normal 0.0, class::SOLID, emit 0.0, coat 0.0 },
}
