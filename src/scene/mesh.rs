//! Procedural modelling toolkit. Units are metres, +Y is up.

use super::{material::Mat, rng::fbm};
use bytemuck::{Pod, Zeroable};
use glam::{Affine3A, Quat, Vec2, Vec3, vec2, vec3};
use std::{collections::HashMap, f32::consts::TAU};

#[repr(C)]
#[derive(Clone, Copy, Debug, Pod, Zeroable)]
pub struct Vertex {
    pub pos: [f32; 3],
    /// Octahedral, two snorm16.
    pub normal: u32,
    pub uv: [f32; 2],
    pub material: u32,
    /// RGB multiplies albedo, A is baked occlusion.
    pub color: u32,
}

pub fn pack_normal(n: Vec3) -> u32 {
    let n = n / (n.x.abs() + n.y.abs() + n.z.abs()).max(1e-8);
    let o = if n.z >= 0.0 {
        vec2(n.x, n.y)
    } else {
        (Vec2::ONE - vec2(n.y, n.x).abs())
            * vec2(1f32.copysign(n.x), 1f32.copysign(n.y))
    };
    let q = |v: f32| (v.clamp(-1.0, 1.0) * 32767.0).round() as i16 as u16 as u32;
    q(o.x) | (q(o.y) << 16)
}

pub fn pack_color(c: Vec3, a: f32) -> u32 {
    // Stored at half scale so that a multiplier can brighten as well as darken.
    let q = |v: f32| ((v * 0.5).clamp(0.0, 1.0) * 255.0).round() as u32;
    q(c.x) | (q(c.y) << 8) | (q(c.z) << 16) | (((a.clamp(0.0, 1.0) * 255.0) as u32) << 24)
}

struct V {
    p: Vec3,
    n: Vec3,
    uv: Vec2,
}

/// Accumulates geometry using a current material, colour and transform.
pub struct Mesh {
    pub verts: Vec<Vertex>,
    pub idx: Vec<u32>,
    mat: Mat,
    col: Vec3,
    ao: f32,
    xf: Affine3A,
    uv_off: Vec2,
}

impl Default for Mesh {
    fn default() -> Self {
        Self {
            verts: vec![],
            idx: vec![],
            mat: Mat::Plain,
            col: Vec3::ONE,
            ao: 1.0,
            xf: Affine3A::IDENTITY,
            uv_off: Vec2::ZERO,
        }
    }
}

impl Mesh {
    pub fn new() -> Self {
        Self::default()
    }
    pub fn mat(&mut self, m: Mat) -> &mut Self {
        self.mat = m;
        self.col = Vec3::ONE;
        self.ao = 1.0;
        self
    }
    pub fn color(&mut self, r: f32, g: f32, b: f32) -> &mut Self {
        self.col = vec3(r, g, b);
        self
    }
    pub fn shade(&mut self, k: f32) -> &mut Self {
        self.col = Vec3::splat(k);
        self
    }
    /// Shifts texture coordinates so repeated parts do not look cloned.
    pub fn uv_offset(&mut self, u: f32, v: f32) -> &mut Self {
        self.uv_off = vec2(u, v);
        self
    }
    pub fn at(&mut self, p: Vec3) -> &mut Self {
        self.xf = Affine3A::from_translation(p);
        self
    }
    pub fn at_rot(&mut self, p: Vec3, q: Quat) -> &mut Self {
        self.xf = Affine3A::from_rotation_translation(q, p);
        self
    }
    pub fn xform(&mut self, xf: Affine3A) -> &mut Self {
        self.xf = xf;
        self
    }
    #[cfg(test)]
    pub fn tris(&self) -> usize {
        self.idx.len() / 3
    }

    fn push(&mut self, v: &V) -> u32 {
        let p = self.xf.transform_point3(v.p);
        let n = self.xf.transform_vector3(v.n).normalize_or(Vec3::Y);
        self.verts.push(Vertex {
            pos: p.into(),
            normal: pack_normal(n),
            uv: (v.uv + self.uv_off).into(),
            material: self.mat as u32,
            color: pack_color(self.col, self.ao),
        });
        self.verts.len() as u32 - 1
    }

    /// A `w x h` grid of vertices; `f` receives both parameters in `[0, 1]`.
    fn grid(&mut self, w: usize, h: usize, f: impl Fn(f32, f32) -> V) {
        let base = self.verts.len() as u32;
        for j in 0..h {
            for i in 0..w {
                let v = f(i as f32 / (w - 1) as f32, j as f32 / (h - 1) as f32);
                self.push(&v);
            }
        }
        self.stitch(base, w as u32, h as u32);
    }

    fn stitch(&mut self, base: u32, w: u32, h: u32) {
        for j in 0..h - 1 {
            for i in 0..w - 1 {
                let a = base + j * w + i;
                self.idx.extend([a, a + 1, a + w + 1, a, a + w + 1, a + w]);
            }
        }
    }

    /// Flat quad from four corners in counter-clockwise order, UVs in metres.
    pub fn quad(&mut self, a: Vec3, b: Vec3, c: Vec3, d: Vec3) -> &mut Self {
        let (u, v) = ((b - a).length(), (d - a).length());
        self.quad_uv([a, b, c, d], [vec2(0., 0.), vec2(u, 0.), vec2(u, v), vec2(0., v)])
    }

    pub fn quad_uv(&mut self, p: [Vec3; 4], uv: [Vec2; 4]) -> &mut Self {
        let n = (p[1] - p[0]).cross(p[3] - p[0]).normalize_or(Vec3::Y);
        let i: Vec<u32> = (0..4).map(|k| self.push(&V { p: p[k], n, uv: uv[k] })).collect();
        self.idx.extend([i[0], i[1], i[2], i[0], i[2], i[3]]);
        self
    }

    pub fn tri(&mut self, a: Vec3, b: Vec3, c: Vec3) -> &mut Self {
        let n = (b - a).cross(c - a).normalize_or(Vec3::Y);
        let i = [a, b, c].map(|p| self.push(&V { p, n, uv: vec2(p.x + p.z, p.y) }));
        self.idx.extend(i);
        self
    }

    /// Box centred at the origin with edges rounded by `r`.
    pub fn rbox(&mut self, size: Vec3, r: f32) -> &mut Self {
        self.soft_box(size, r, [2, 2, 2], |p, _| p)
    }

    pub fn rbox_at(&mut self, center: Vec3, size: Vec3, r: f32) -> &mut Self {
        let keep = self.xf;
        self.xf = keep * Affine3A::from_translation(center);
        self.rbox(size, r);
        self.xf = keep;
        self
    }

    /// Rounded box whose surface is subdivided `seg` times per axis and then
    /// moved by `f(position, outward normal)`.
    pub fn soft_box(
        &mut self,
        size: Vec3,
        r: f32,
        seg: [usize; 3],
        f: impl Fn(Vec3, Vec3) -> Vec3,
    ) -> &mut Self {
        let h = size * 0.5;
        let r = r.min(h.min_element() * 0.999).max(1e-5);
        // Sample positions along one axis: the two rounded ends plus the middle.
        let axis = |half: f32, n: usize| -> Vec<f32> {
            let inner = half - r;
            let mut v = vec![-half, -inner - r * 0.414, -inner];
            v.extend((1..n).map(|i| -inner + 2.0 * inner * i as f32 / n as f32));
            v.extend([inner, inner + r * 0.414, half]);
            v
        };
        let ax = [axis(h.x, seg[0]), axis(h.y, seg[1]), axis(h.z, seg[2])];
        let start = self.verts.len();
        let first_index = self.idx.len();
        for (n, u, v) in [(0, 1, 2), (1, 2, 0), (2, 0, 1)] {
            for side in [-1.0f32, 1.0] {
                // Texture grain runs along the longer side of each face.
                let swap = size[v] > size[u];
                let base = self.verts.len() as u32;
                for &b in &ax[v] {
                    for &a in &ax[u] {
                        let mut q = Vec3::ZERO;
                        q[n] = side * h[n];
                        q[u] = a;
                        q[v] = b;
                        let core = q.clamp(-(h - r), h - r);
                        let nrm = (q - core).normalize();
                        let p = core + nrm * r;
                        let uv = if swap { vec2(b, a) } else { vec2(a, b) };
                        self.push(&V { p: f(p, nrm), n: nrm, uv });
                    }
                }
                let (w, hh) = (ax[u].len() as u32, ax[v].len() as u32);
                let from = self.idx.len();
                self.stitch(base, w, hh);
                if side < 0.0 {
                    for t in self.idx[from..].chunks_exact_mut(3) {
                        t.swap(1, 2);
                    }
                }
            }
        }
        if seg != [2, 2, 2] {
            self.smooth(start, first_index);
        }
        self
    }

    /// Rough-hewn block: stones, logs, beams.
    pub fn rough(&mut self, size: Vec3, r: f32, seg: [usize; 3], amp: f32, freq: f32, seed: f32) -> &mut Self {
        let s = vec3(seed * 17.3, seed * 7.7, seed * 3.1);
        self.soft_box(size, r, seg, |p, n| {
            p + n * amp * fbm(p * freq + s) + n * amp * 0.45 * fbm(p * freq * 3.7 + s)
        })
    }

    /// Recomputes normals for everything added since `start`, welding vertices
    /// that share a position so seams do not show.
    pub fn smooth(&mut self, start: usize, first_index: usize) {
        let key = |p: [f32; 3]| p.map(|c| (c * 20_000.0).round() as i32);
        let mut acc: HashMap<[i32; 3], Vec3> = HashMap::new();
        for t in self.idx[first_index..].chunks_exact(3) {
            let p = [0, 1, 2].map(|k| Vec3::from(self.verts[t[k] as usize].pos));
            let n = (p[1] - p[0]).cross(p[2] - p[0]);
            for q in p {
                *acc.entry(key(q.into())).or_default() += n;
            }
        }
        for v in &mut self.verts[start..] {
            if let Some(n) = acc.get(&key(v.pos)) {
                v.normal = pack_normal(n.normalize_or(Vec3::Y));
            }
        }
    }

    /// Surface of revolution around +Y. `profile` is `(radius, y)` from bottom
    /// to top; repeat a point to make a crease.
    pub fn lathe(&mut self, profile: &[(f32, f32)], segs: usize) -> &mut Self {
        let n = profile.len();
        let mut len = 0.0;
        let base = self.verts.len() as u32;
        for k in 0..n {
            let p = vec2(profile[k].0, profile[k].1);
            let at = |i: usize| vec2(profile[i].0, profile[i].1);
            let prev = if k > 0 { p - at(k - 1) } else { Vec2::ZERO };
            let next = if k + 1 < n { at(k + 1) - p } else { Vec2::ZERO };
            len += prev.length();
            let t = match (prev.length() > 1e-6, next.length() > 1e-6) {
                (true, true) => prev.normalize() + next.normalize(),
                (true, false) => prev,
                _ => next,
            };
            let t = t.normalize_or(Vec2::Y);
            for s in 0..=segs {
                let a = s as f32 / segs as f32 * TAU;
                let (sn, cs) = a.sin_cos();
                self.push(&V {
                    p: vec3(cs * p.x, p.y, sn * p.x),
                    n: vec3(cs * t.y, -t.x, sn * t.y),
                    uv: vec2(s as f32 / segs as f32, len),
                });
            }
        }
        let w = segs as u32 + 1;
        for j in 0..n as u32 - 1 {
            for i in 0..segs as u32 {
                let a = base + j * w + i;
                self.idx.extend([a, a + w, a + w + 1, a, a + w + 1, a + 1]);
            }
        }
        self
    }

    pub fn sphere(&mut self, r: f32, segs: usize) -> &mut Self {
        let rings = segs / 2;
        let base = self.verts.len();
        let profile: Vec<(f32, f32)> = (0..=rings)
            .map(|i| {
                let a = i as f32 / rings as f32 * TAU * 0.5;
                (a.sin() * r, -a.cos() * r)
            })
            .collect();
        self.lathe(&profile, segs);
        // `v` runs 0..1 pole to pole, which is what the ornament patterns expect.
        let scale = 1.0 / (r * std::f32::consts::PI);
        for v in &mut self.verts[base..] {
            v.uv[1] = (v.uv[1] - self.uv_off.y) * scale + self.uv_off.y;
        }
        self
    }

    pub fn cylinder(&mut self, r: f32, h: f32, segs: usize) -> &mut Self {
        let b = (r * 0.12).min(h * 0.2).min(0.004);
        self.lathe(
            &[(0.0, 0.0), (r - b, 0.0), (r, b), (r, h - b), (r - b, h), (0.0, h)],
            segs,
        )
    }

    /// Tube along a path with a radius per point. `u` runs along the length.
    pub fn tube(&mut self, path: &[Vec3], radius: impl Fn(f32) -> f32, sides: usize) -> &mut Self {
        let n = path.len();
        if n < 2 {
            return self;
        }
        let base = self.verts.len() as u32;
        let mut side = Vec3::ZERO;
        let mut len = 0.0;
        for k in 0..n {
            let t = (path[(k + 1).min(n - 1)] - path[k.saturating_sub(1)]).normalize_or(Vec3::Y);
            // Carry the frame forward to avoid twisting.
            side = (side - t * side.dot(t)).normalize_or(t.any_orthonormal_vector());
            let up = t.cross(side);
            if k > 0 {
                len += path[k].distance(path[k - 1]);
            }
            let r = radius(k as f32 / (n - 1) as f32);
            for s in 0..=sides {
                let f = s as f32 / sides as f32;
                let (sn, cs) = (f * TAU).sin_cos();
                let d = side * cs + up * sn;
                self.push(&V { p: path[k] + d * r, n: d, uv: vec2(len, f * TAU * r) });
            }
        }
        let w = sides as u32 + 1;
        for j in 0..n as u32 - 1 {
            for i in 0..sides as u32 {
                let a = base + j * w + i;
                self.idx.extend([a, a + 1, a + w + 1, a, a + w + 1, a + w]);
            }
        }
        self
    }

    pub fn rod(&mut self, a: Vec3, b: Vec3, r: f32, sides: usize) -> &mut Self {
        self.tube(&[a, b], |_| r, sides)
    }

    /// Flat strip following `path`, `width` wide along `across(t)`.
    pub fn ribbon(&mut self, path: &[Vec3], width: f32, across: impl Fn(usize) -> Vec3) -> &mut Self {
        let base = self.verts.len() as u32;
        let first = self.idx.len();
        let start = self.verts.len();
        let mut len = 0.0;
        for k in 0..path.len() {
            if k > 0 {
                len += path[k].distance(path[k - 1]);
            }
            let a = across(k) * width * 0.5;
            for (s, v) in [(-1.0, 0.0), (1.0, 1.0)] {
                self.push(&V { p: path[k] + a * s, n: Vec3::Y, uv: vec2(len / width, v) });
            }
        }
        self.stitch(base, 2, path.len() as u32);
        self.smooth(start, first);
        self
    }

    /// Plump cushion lying in the XZ plane.
    pub fn pillow(&mut self, w: f32, d: f32, thick: f32) -> &mut Self {
        let start = self.verts.len();
        let first = self.idx.len();
        for side in [1.0f32, -1.0] {
            let from = self.idx.len();
            self.grid(17, 17, |u, v| {
                let (x, z) = (u * 2.0 - 1.0, v * 2.0 - 1.0);
                let puff = ((1.0 - x.powi(4)) * (1.0 - z.powi(4))).max(0.0).powf(0.45);
                // Edges pull in between the corners.
                let (px, pz) = (
                    x * (1.0 - 0.07 * (1.0 - z * z) * x.abs()),
                    z * (1.0 - 0.07 * (1.0 - x * x) * z.abs()),
                );
                let wrinkle = fbm(vec3(x * 2.3, side, z * 2.3)) * 0.06 * puff;
                V {
                    p: vec3(px * w * 0.5, side * thick * 0.5 * (puff + wrinkle), pz * d * 0.5),
                    n: Vec3::Y * side,
                    uv: vec2(u * w, v * d),
                }
            });
            if side > 0.0 {
                for t in self.idx[from..].chunks_exact_mut(3) {
                    t.swap(1, 2);
                }
            }
        }
        self.smooth(start, first);
        self
    }

    /// Thin disc facing +Y with UVs spanning 0..1.
    pub fn disc(&mut self, r: f32, segs: usize) -> &mut Self {
        let c = self.push(&V { p: Vec3::ZERO, n: Vec3::Y, uv: vec2(0.5, 0.5) });
        for s in 0..=segs {
            let (sn, cs) = (s as f32 / segs as f32 * TAU).sin_cos();
            let i = self.push(&V {
                p: vec3(cs * r, 0.0, sn * r),
                n: Vec3::Y,
                uv: vec2(0.5 + cs * 0.5, 0.5 + sn * 0.5),
            });
            if s > 0 {
                self.idx.extend([c, i, i - 1]);
            }
        }
        self
    }

    /// Rectangular rug with a slight roll at the edges; UVs span 0..1.
    pub fn rug(&mut self, w: f32, d: f32, thick: f32) -> &mut Self {
        let start = self.verts.len();
        let first = self.idx.len();
        self.grid(40, 40, |u, v| {
            let edge = (u.min(1.0 - u) * w).min(v.min(1.0 - v) * d);
            let y = thick * (edge / 0.02).min(1.0).sqrt();
            let ripple = fbm(vec3(u * w * 1.3, 0.0, v * d * 1.3)) * 0.0025;
            V {
                p: vec3((u - 0.5) * w, y + ripple * (edge * 9.0).min(1.0) + 0.001, (v - 0.5) * d),
                n: Vec3::Y,
                uv: vec2(u, v),
            }
        });
        for t in self.idx[first..].chunks_exact_mut(3) {
            t.swap(1, 2);
        }
        self.smooth(start, first);
        self
    }

    pub fn append(&mut self, other: &Mesh, xf: Affine3A) -> &mut Self {
        let base = self.verts.len() as u32;
        for v in &other.verts {
            let n = unpack_normal(v.normal);
            self.verts.push(Vertex {
                pos: xf.transform_point3(v.pos.into()).into(),
                normal: pack_normal(xf.transform_vector3(n).normalize_or(Vec3::Y)),
                ..*v
            });
        }
        self.idx.extend(other.idx.iter().map(|i| i + base));
        self
    }

    pub fn bounds(&self) -> (Vec3, Vec3) {
        self.verts.iter().fold((Vec3::splat(f32::MAX), Vec3::splat(f32::MIN)), |(lo, hi), v| {
            let p = Vec3::from(v.pos);
            (lo.min(p), hi.max(p))
        })
    }
}

pub fn unpack_normal(n: u32) -> Vec3 {
    let f = |v: u32| v as u16 as i16 as f32 / 32767.0;
    let (x, y) = (f(n), f(n >> 16));
    let z = 1.0 - x.abs() - y.abs();
    let t = (-z).max(0.0);
    vec3(x - t.copysign(x), y - t.copysign(y), z).normalize()
}

/// Points of a Catmull-Rom curve through `p`, `n` samples per span.
pub fn spline(p: &[Vec3], n: usize) -> Vec<Vec3> {
    let mut out = Vec::with_capacity(p.len() * n);
    let at = |i: isize| p[i.clamp(0, p.len() as isize - 1) as usize];
    for i in 0..p.len() as isize - 1 {
        let (a, b, c, d) = (at(i - 1), at(i), at(i + 1), at(i + 2));
        for k in 0..n {
            let t = k as f32 / n as f32;
            out.push(
                0.5 * (2.0 * b
                    + (c - a) * t
                    + (2.0 * a - 5.0 * b + 4.0 * c - d) * t * t
                    + (3.0 * b - a - 3.0 * c + d) * t * t * t),
            );
        }
    }
    out.push(p[p.len() - 1]);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every triangle must wind the same way as its stored normals, or it will
    /// be culled in the raster pass and shaded inside-out by reflections.
    /// A pillow's four corner triangles lie flat in its seam and belong to
    /// neither side, so a sliver of disagreement is allowed.
    fn assert_winding(m: &Mesh) {
        let mut wrong = 0;
        for t in m.idx.chunks_exact(3) {
            let v = [0, 1, 2].map(|k| &m.verts[t[k] as usize]);
            let p = v.map(|v| Vec3::from(v.pos));
            let face = (p[1] - p[0]).cross(p[2] - p[0]);
            if face.length() < 1e-9 {
                continue;
            }
            let n: Vec3 = v.iter().map(|v| unpack_normal(v.normal)).sum();
            wrong += (face.dot(n) <= 0.0) as usize;
        }
        assert!(wrong * 100 <= m.tris(), "{wrong} of {} triangles face inwards", m.tris());
    }

    #[test]
    fn primitives_face_outwards() {
        let mut m = Mesh::new();
        m.rbox(vec3(1.0, 0.5, 0.3), 0.02);
        m.rough(vec3(1.0, 0.5, 0.3), 0.05, [8, 4, 4], 0.02, 3.0, 1.0);
        assert_winding(&m);
        for build in [
            |m: &mut Mesh| { m.sphere(0.2, 24); },
            |m: &mut Mesh| { m.cylinder(0.2, 0.5, 24); },
            |m: &mut Mesh| { m.rod(Vec3::ZERO, vec3(0.3, 1.0, 0.1), 0.05, 12); },
            |m: &mut Mesh| { m.pillow(0.5, 0.5, 0.15); },
            |m: &mut Mesh| { m.disc(0.5, 24); },
            |m: &mut Mesh| { m.rug(2.0, 1.0, 0.01); },
        ] {
            let mut m = Mesh::new();
            build(&mut m);
            assert_winding(&m);
        }
    }

    #[test]
    fn rounded_box_points_away_from_its_centre() {
        let mut m = Mesh::new();
        m.rbox(Vec3::ONE, 0.1);
        for v in &m.verts {
            assert!(Vec3::from(v.pos).dot(unpack_normal(v.normal)) > 0.0);
        }
    }

    #[test]
    fn normals_survive_packing() {
        for n in [Vec3::X, -Vec3::Y, -Vec3::Z, vec3(0.3, -0.5, -0.8).normalize()] {
            assert!(unpack_normal(pack_normal(n)).distance(n) < 1e-3);
        }
    }
}
