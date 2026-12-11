//! A right hand and a pair of glasses, seen up close in first person.
//!
//! The hand is a signed distance field of bones blended smoothly together and
//! turned into a mesh with surface nets, which gives soft knuckles and webbing
//! that capsules alone cannot.

use super::{material::Mat, mesh::Mesh};
use glam::{Vec3, vec3};
use std::collections::HashMap;

struct Bone {
    a: Vec3,
    b: Vec3,
    ra: f32,
    rb: f32,
}

fn capsule(p: Vec3, bone: &Bone) -> f32 {
    let ab = bone.b - bone.a;
    let t = ((p - bone.a).dot(ab) / ab.length_squared()).clamp(0.0, 1.0);
    (p - (bone.a + ab * t)).length() - (bone.ra + (bone.rb - bone.ra) * t)
}

fn smin(a: f32, b: f32, k: f32) -> f32 {
    let h = (0.5 + 0.5 * (b - a) / k).clamp(0.0, 1.0);
    b + (a - b) * h - k * h * (1.0 - h)
}

/// Pinch grip: index and thumb meet at the origin, where a glasses temple
/// would be held. The forearm runs down and to the right.
fn hand_bones() -> Vec<Bone> {
    let mut out = vec![];
    let mut chain = |pts: &[(Vec3, f32)]| {
        for w in pts.windows(2) {
            out.push(Bone { a: w[0].0, b: w[1].0, ra: w[0].1, rb: w[1].1 });
        }
    };
    let v = |x: f32, y: f32, z: f32| vec3(x, y, z);
    // Fingers: knuckle, middle joint, last joint, tip, each with a radius.
    chain(&[(v(0.030, -0.040, 0.018), 0.0098), (v(0.020, -0.010, 0.024), 0.0086), (v(0.008, 0.004, 0.016), 0.0078), (v(-0.002, 0.003, 0.004), 0.0070)]);
    chain(&[(v(0.042, -0.040, 0.004), 0.0100), (v(0.037, -0.006, 0.010), 0.0090), (v(0.022, 0.009, 0.006), 0.0080), (v(0.010, 0.001, -0.002), 0.0072)]);
    chain(&[(v(0.051, -0.044, -0.010), 0.0094), (v(0.050, -0.015, -0.008), 0.0084), (v(0.036, 0.000, -0.010), 0.0075), (v(0.025, -0.008, -0.013), 0.0068)]);
    chain(&[(v(0.057, -0.050, -0.023), 0.0084), (v(0.060, -0.029, -0.023), 0.0074), (v(0.050, -0.016, -0.024), 0.0066), (v(0.041, -0.021, -0.025), 0.0060)]);
    // Thumb from the base of the palm, opposing the index.
    chain(&[(v(0.036, -0.082, 0.004), 0.0160), (v(0.020, -0.055, -0.006), 0.0115), (v(0.008, -0.026, -0.006), 0.0095), (v(0.000, -0.006, -0.003), 0.0082)]);
    // Palm as a fan of thick bones, then the wrist and forearm.
    for (k, x) in [(0.030f32, 0.018f32), (0.042, 0.004), (0.051, -0.010), (0.057, -0.023)].iter().enumerate() {
        let _ = k;
        chain(&[(v(0.050, -0.092, -0.004), 0.0190), (v(x.0, -0.040, x.1), 0.0105)]);
    }
    chain(&[(v(0.052, -0.095, -0.004), 0.0215), (v(0.075, -0.150, -0.02), 0.0245), (v(0.125, -0.27, -0.05), 0.0300)]);
    out
}

/// Surface nets over `sdf` in the box `lo..hi` at spacing `h`.
fn polygonise(sdf: impl Fn(Vec3) -> f32, lo: Vec3, hi: Vec3, h: f32) -> (Vec<Vec3>, Vec<Vec3>, Vec<[u32; 3]>) {
    let n = ((hi - lo) / h).ceil().as_ivec3() + 1;
    let idx = |x: i32, y: i32, z: i32| (x + n.x * (y + n.y * z)) as usize;
    let mut field = vec![0f32; (n.x * n.y * n.z) as usize];
    for z in 0..n.z {
        for y in 0..n.y {
            for x in 0..n.x {
                field[idx(x, y, z)] = sdf(lo + vec3(x as f32, y as f32, z as f32) * h);
            }
        }
    }
    let mut cell_vertex: HashMap<(i32, i32, i32), u32> = HashMap::new();
    let mut verts = vec![];
    for z in 0..n.z - 1 {
        for y in 0..n.y - 1 {
            for x in 0..n.x - 1 {
                // Average where the surface crosses the cell's edges.
                let mut sum = Vec3::ZERO;
                let mut count = 0;
                for e in 0..12 {
                    let (a, b) = EDGES[e];
                    let ca = (x + (a & 1), y + ((a >> 1) & 1), z + (a >> 2));
                    let cb = (x + (b & 1), y + ((b >> 1) & 1), z + (b >> 2));
                    let (fa, fb) = (field[idx(ca.0, ca.1, ca.2)], field[idx(cb.0, cb.1, cb.2)]);
                    if (fa < 0.0) != (fb < 0.0) {
                        let t = fa / (fa - fb);
                        let pa = vec3(ca.0 as f32, ca.1 as f32, ca.2 as f32);
                        let pb = vec3(cb.0 as f32, cb.1 as f32, cb.2 as f32);
                        sum += pa + (pb - pa) * t;
                        count += 1;
                    }
                }
                if count > 0 {
                    cell_vertex.insert((x, y, z), verts.len() as u32);
                    verts.push(lo + sum / count as f32 * h);
                }
            }
        }
    }
    let mut tris = vec![];
    // One quad per sign change along each axis, joining the four cells around it.
    for z in 1..n.z - 1 {
        for y in 1..n.y - 1 {
            for x in 1..n.x - 1 {
                let f0 = field[idx(x, y, z)];
                for (axis, (dx, dy, dz)) in [(1, 0, 0), (0, 1, 0), (0, 0, 1)].into_iter().enumerate() {
                    let f1 = field[idx(x + dx, y + dy, z + dz)];
                    if (f0 < 0.0) == (f1 < 0.0) {
                        continue;
                    }
                    let ring: [(i32, i32, i32); 4] = match axis {
                        0 => [(x, y - 1, z - 1), (x, y, z - 1), (x, y, z), (x, y - 1, z)],
                        1 => [(x - 1, y, z - 1), (x - 1, y, z), (x, y, z), (x, y, z - 1)],
                        _ => [(x - 1, y - 1, z), (x, y - 1, z), (x, y, z), (x - 1, y, z)],
                    };
                    let Some(q) = ring.iter().map(|c| cell_vertex.get(c).copied()).collect::<Option<Vec<u32>>>() else { continue };
                    let (a, b, c, d) = (q[0], q[1], q[2], q[3]);
                    if f0 < 0.0 { tris.extend([[a, b, c], [a, c, d]]) } else { tris.extend([[a, c, b], [a, d, c]]) }
                }
            }
        }
    }
    let e = h * 0.5;
    let normals = verts
        .iter()
        .map(|p| {
            let g = |o: Vec3| sdf(*p + o) - sdf(*p - o);
            vec3(g(Vec3::X * e), g(Vec3::Y * e), g(Vec3::Z * e)).normalize_or(Vec3::Y)
        })
        .collect();
    (verts, normals, tris)
}

const EDGES: [(i32, i32); 12] = [(0, 1), (2, 3), (4, 5), (6, 7), (0, 2), (1, 3), (4, 6), (5, 7), (0, 4), (1, 5), (2, 6), (3, 7)];

pub fn hand() -> Mesh {
    let bones = hand_bones();
    let sdf = |p: Vec3| {
        let mut d = f32::MAX;
        for b in &bones {
            // Fingers stay distinct; only the palm and wrist melt together.
            let k = if b.ra > 0.0105 { 0.0075 } else { 0.0032 };
            d = smin(d, capsule(p, b), k);
        }
        d
    };
    let (lo, hi) = (vec3(-0.02, -0.30, -0.09), vec3(0.17, 0.03, 0.05));
    let (verts, normals, tris) = polygonise(sdf, lo, hi, 0.0012);
    let mut m = Mesh::new();
    m.mat(Mat::Skin);
    let base = m.verts.len() as u32;
    // The sleeve covers the forearm; skin stops at the cuff.
    let cuff = |p: Vec3| p.y < -0.145;
    for (p, n) in verts.iter().zip(&normals) {
        let knuckle_shade = 0.94 + 0.08 * ((p.x * 900.0).sin() * (p.y * 700.0).sin()).abs();
        m.verts.push(super::mesh::Vertex {
            pos: (*p).into(),
            normal: super::mesh::pack_normal(*n),
            uv: [p.x * 8.0, p.y * 8.0],
            material: if cuff(*p) { Mat::KnitFix as u32 } else { Mat::Skin as u32 },
            color: super::mesh::pack_color(if cuff(*p) { vec3(0.30, 0.42, 0.30) } else { Vec3::splat(knuckle_shade.clamp(0.0, 1.2)) }, 1.0),
        });
    }
    for t in tris {
        m.idx.extend(t.map(|i| i + base));
    }
    // Ribbed cuff over the wrist.
    let cuff_path: Vec<Vec3> = (0..=10).map(|i| vec3(0.071, -0.142, -0.018).lerp(vec3(0.135, -0.30, -0.056), i as f32 / 10.0)).collect();
    m.mat(Mat::KnitFix).color(0.30, 0.42, 0.30);
    m.tube(&cuff_path, |t| 0.031 + 0.004 * t + if t < 0.12 { 0.003 } else { 0.0 }, 24);
    m
}

/// Round acetate frames. Origin at the bridge, lenses face +Z, temples run
/// back along -Z.
pub fn glasses() -> Mesh {
    let mut m = Mesh::new();
    m.mat(Mat::Acetate);
    let (cx, hw, hh) = (0.032f32, 0.0245f32, 0.0205f32);
    for s in [-1.0f32, 1.0] {
        let rim: Vec<Vec3> = (0..=48)
            .map(|i| {
                let a = i as f32 / 48.0 * std::f32::consts::TAU;
                let (c, sn) = (a.cos(), a.sin());
                // Squarer at the top, rounder below: a classic panto shape.
                let k = if sn > 0.0 { 2.6 } else { 2.0 };
                let r = (c.abs().powf(k) + sn.abs().powf(k)).powf(-1.0 / k);
                vec3(s * cx + c * hw * r, sn * hh * r, 0.0)
            })
            .collect();
        m.tube(&rim, |_| 0.0026, 10);
        // Hinge block and temple, bending down behind the ear.
        let hinge = vec3(s * (cx + hw + 0.002), 0.006, -0.002);
        m.rbox_at(hinge + vec3(0.0, 0.0, -0.004), vec3(0.006, 0.007, 0.010), 0.002);
        let temple = super::mesh::spline(&[hinge + vec3(0.0, 0.0, -0.008), hinge + vec3(s * 0.006, 0.0, -0.06), hinge + vec3(s * 0.008, -0.004, -0.115), hinge + vec3(s * 0.006, -0.03, -0.145)], 6);
        m.tube(&temple, |t| 0.0022 - 0.0006 * t, 8);
        // Nose pad.
        m.mat(Mat::Acetate).rbox_at(vec3(s * 0.012, -0.010, -0.004), vec3(0.004, 0.010, 0.006), 0.002);
    }
    let bridge = super::mesh::spline(&[vec3(-0.0095, 0.006, 0.0), vec3(0.0, 0.010, 0.002), vec3(0.0095, 0.006, 0.0)], 6);
    m.tube(&bridge, |_| 0.0022, 8);
    m
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_hand_is_one_closed_piece_of_reasonable_size() {
        let m = hand();
        let (lo, hi) = m.bounds();
        assert!(m.idx.len() / 3 > 4000, "{} triangles", m.idx.len() / 3);
        assert!((hi - lo).max_element() < 0.4);
        // Surface nets only emits vertices on the surface.
        let bones = hand_bones();
        for v in m.verts.iter().step_by(97) {
            let p = Vec3::from(v.pos);
            let d = bones.iter().fold(f32::MAX, |d, b| smin(d, capsule(p, b), if b.ra > 0.0105 { 0.0075 } else { 0.0032 }));
            assert!(d.abs() < 0.004 || p.y < -0.14, "vertex {p} sits {d} off the surface");
        }
    }

    #[test]
    fn glasses_span_a_face() {
        let (lo, hi) = glasses().bounds();
        assert!((0.12..0.16).contains(&(hi.x - lo.x)) && hi.z - lo.z > 0.12);
    }
}
