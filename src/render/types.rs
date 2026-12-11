//! Data shared between the app and the renderer. Layouts mirror `common.wgsl`.

use bytemuck::{Pod, Zeroable};
use glam::{Affine3A, Mat4, Vec2, Vec3, Vec4};

pub const MAX_LIGHTS: usize = 40;
pub const MASK_SOLID: u8 = 1;
pub const MASK_FOLIAGE: u8 = 2;
/// Seen in reflections but casts no shadow.
pub const MASK_BULB: u8 = 4;

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
pub struct GpuLight {
    /// Position and radius.
    pub pos: [f32; 4],
    pub col: [f32; 4],
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
pub struct GpuSlot {
    /// Position and radius.
    pub pos: [f32; 4],
    /// Colour times level; W scales the light cast, relative to one bulb.
    pub col: [f32; 4],
}

/// One mesh placed in the world.
#[derive(Clone, Debug)]
pub struct Draw {
    pub mesh: usize,
    /// Drawn in the raster pass.
    pub visible: bool,
    /// Present for rays.
    pub traced: bool,
    pub xf: Affine3A,
    pub tint: [f32; 4],
    pub slot: Option<usize>,
    pub unlit: bool,
    pub mask: u8,
}

impl Draw {
    pub fn new(mesh: usize, xf: Affine3A) -> Self {
        Self { mesh, visible: true, traced: true, xf, tint: [1.0; 4], slot: None, unlit: false, mask: MASK_SOLID }
    }
    pub fn mask(mut self, m: u8) -> Self {
        self.mask = m;
        self
    }
    pub fn slot(mut self, s: usize) -> Self {
        self.slot = Some(s);
        self
    }
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
pub struct GpuInstance {
    pub rows: [[f32; 4]; 3],
    pub tint: [f32; 4],
    pub ids: [u32; 4],
}

#[derive(Clone, Copy, Debug)]
pub struct View {
    pub pos: Vec3,
    pub forward: Vec3,
    /// Vertical field of view in radians.
    pub fov: f32,
    /// Camera roll is never used, so `up` follows from `forward`.
    pub focus: f32,
    /// Blur strength; zero is a pinhole.
    pub aperture: f32,
}

pub const NEAR: f32 = 0.03;

impl View {
    pub fn axes(&self) -> (Vec3, Vec3) {
        let right = self.forward.cross(Vec3::Y).normalize_or(Vec3::X);
        (right, right.cross(self.forward))
    }
    /// Infinite reversed-Z: depth is `NEAR / distance`.
    pub fn matrix(&self, aspect: f32, jitter: Vec2) -> Mat4 {
        let (r, u) = self.axes();
        let (f, p) = (self.forward, self.pos);
        let ty = 1.0 / (self.fov * 0.5).tan();
        let tx = ty / aspect;
        let x = (r * tx + f * jitter.x).extend(-p.dot(r) * tx - p.dot(f) * jitter.x);
        let y = (u * ty + f * jitter.y).extend(-p.dot(u) * ty - p.dot(f) * jitter.y);
        let z = Vec4::new(0.0, 0.0, 0.0, NEAR);
        let w = f.extend(-p.dot(f));
        Mat4::from_cols(x, y, z, w).transpose()
    }
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
pub struct Globals {
    pub vp: [[f32; 4]; 4],
    pub vp_nj: [[f32; 4]; 4],
    pub prev_vp: [[f32; 4]; 4],
    pub cam: [f32; 4],
    pub right: [f32; 4],
    pub up: [f32; 4],
    pub fwd: [f32; 4],
    pub prev_cam: [f32; 4],
    pub res: [f32; 4],
    pub jitter: [f32; 4],
    pub sun: [f32; 4],
    pub sun_col: [f32; 4],
    pub zenith: [f32; 4],
    pub horizon: [f32; 4],
    pub glow: [f32; 4],
    pub ground: [f32; 4],
    pub fire: [f32; 4],
    pub fire_col: [f32; 4],
    pub tree: [f32; 4],
    pub post: [f32; 4],
    pub misc: [f32; 4],
    pub counts: [u32; 4],
    pub eye: [f32; 4],
    pub lens0: [f32; 4],
    pub lens1: [f32; 4],
    pub lens_n: [f32; 4],
    pub lens_r: [f32; 4],
    pub windows: [[f32; 4]; 9],
}

#[cfg(test)]
mod tests {
    use super::*;
    use glam::vec3;

    #[test]
    fn projection_puts_the_focus_in_the_middle_with_reversed_depth() {
        let v = View { pos: vec3(1.0, 1.5, 2.0), forward: vec3(-0.3, -0.1, -0.9).normalize(), fov: 0.9, focus: 1.0, aperture: 0.0 };
        let c = v.matrix(1.6, Vec2::ZERO) * (v.pos + v.forward * 2.0).extend(1.0);
        assert!(c.x.abs() < 1e-5 && c.y.abs() < 1e-5);
        assert!((c.w - 2.0).abs() < 1e-5);
        assert!((c.z / c.w - NEAR / 2.0).abs() < 1e-6);
        // Something up and to the right lands up and to the right.
        let (r, u) = v.axes();
        let c = v.matrix(1.6, Vec2::ZERO) * (v.pos + v.forward * 2.0 + r * 0.3 + u * 0.3).extend(1.0);
        assert!(c.x > 0.0 && c.y > 0.0);
    }
}
