//! Small deterministic generator and noise, so the cabin is built the same way
//! every time.

use glam::{Vec3, vec3};

#[derive(Clone)]
pub struct Rng(u64);

impl Rng {
    pub fn new(seed: u64) -> Self {
        Self(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1)
    }
    pub fn u32(&mut self) -> u32 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0.wrapping_mul(0x2545_F491_4F6C_DD1D) >> 32) as u32
    }
    /// Uniform in `[0, 1)`.
    pub fn f(&mut self) -> f32 {
        (self.u32() >> 8) as f32 / (1 << 24) as f32
    }
    pub fn range(&mut self, lo: f32, hi: f32) -> f32 {
        lo + (hi - lo) * self.f()
    }
    /// Uniform in `[-a, a)`.
    pub fn pm(&mut self, a: f32) -> f32 {
        self.range(-a, a)
    }
    pub fn pick<'a, T>(&mut self, items: &'a [T]) -> &'a T {
        &items[self.u32() as usize % items.len()]
    }
}

fn hash(x: i32, y: i32, z: i32) -> f32 {
    let mut h = (x.wrapping_mul(374_761_393))
        .wrapping_add(y.wrapping_mul(668_265_263))
        .wrapping_add(z.wrapping_mul(1_274_126_177)) as u32;
    h = (h ^ (h >> 13)).wrapping_mul(1_274_126_177);
    ((h ^ (h >> 16)) & 0xFFFF) as f32 / 32767.5 - 1.0
}

/// Smooth value noise in `[-1, 1]`.
pub fn noise(p: Vec3) -> f32 {
    let i = p.floor();
    let f = p - i;
    let u = f * f * (Vec3::splat(3.0) - 2.0 * f);
    let (x, y, z) = (i.x as i32, i.y as i32, i.z as i32);
    let l = |a: f32, b: f32, t: f32| a + (b - a) * t;
    let row = |y, z| l(hash(x, y, z), hash(x + 1, y, z), u.x);
    l(
        l(row(y, z), row(y + 1, z), u.y),
        l(row(y, z + 1), row(y + 1, z + 1), u.y),
        u.z,
    )
}

pub fn fbm(p: Vec3) -> f32 {
    noise(p) * 0.55 + noise(p * 2.1 + vec3(5.2, 1.3, 8.1)) * 0.3 + noise(p * 4.3) * 0.15
}
