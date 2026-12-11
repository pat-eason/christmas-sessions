//! Geometry on the GPU: one shared vertex/index pool, a bottom-level
//! acceleration structure per mesh, and the instance list.

use super::{gpu, types::{Draw, GpuInstance}};
use crate::{scene::material, world::Library};
use std::ops::Range;
use wgpu::BufferUsages as Bu;

const MAX_INSTANCES: usize = 40_000;
/// Slots at the end of the instance buffer for things held up to the eye.
const HELD: usize = 4;
const FLAG_UNLIT: u32 = 1;

struct MeshRange {
    first_index: u32,
    index_count: u32,
    base_vertex: u32,
}

pub struct SceneGpu {
    pub vertices: wgpu::Buffer,
    pub indices: wgpu::Buffer,
    pub materials: wgpu::Buffer,
    pub instances: wgpu::Buffer,
    pub tlas: wgpu::Tlas,
    ranges: Vec<MeshRange>,
    blases: Vec<Option<wgpu::Blas>>,
    draws: Vec<(usize, Range<u32>)>,
    traced: usize,
    held: Vec<usize>,
}

impl SceneGpu {
    pub fn new(dev: &wgpu::Device, queue: &wgpu::Queue, lib: &Library) -> Self {
        let nv: usize = lib.meshes.iter().map(|m| m.verts.len()).sum();
        let ni: usize = lib.meshes.iter().map(|m| m.idx.len()).sum();
        let shared = Bu::STORAGE | Bu::BLAS_INPUT;
        let vertices = gpu::buffer(dev, "vertices", nv as u64 * 32, shared | Bu::VERTEX);
        let indices = gpu::buffer(dev, "indices", ni as u64 * 4, shared | Bu::INDEX);
        let (mut v, mut i) = (0u32, 0u32);
        let mut ranges = Vec::new();
        for m in &lib.meshes {
            queue.write_buffer(&vertices, v as u64 * 32, bytemuck::cast_slice(&m.verts));
            queue.write_buffer(&indices, i as u64 * 4, bytemuck::cast_slice(&m.idx));
            ranges.push(MeshRange { first_index: i, index_count: m.idx.len() as u32, base_vertex: v });
            v += m.verts.len() as u32;
            i += m.idx.len() as u32;
        }
        log::info!("{} meshes, {} vertices, {} triangles", lib.meshes.len(), nv, ni / 3);

        let table = material::table();
        let materials = gpu::buffer(dev, "materials", (table.len() * size_of::<material::GpuMaterial>()) as u64, Bu::STORAGE);
        queue.write_buffer(&materials, 0, bytemuck::cast_slice(&table));

        let sizes: Vec<_> = lib
            .meshes
            .iter()
            .map(|m| wgpu::BlasTriangleGeometrySizeDescriptor {
                vertex_format: wgpu::VertexFormat::Float32x3,
                vertex_count: m.verts.len() as u32,
                index_format: Some(wgpu::IndexFormat::Uint32),
                index_count: Some(m.idx.len() as u32),
                flags: wgpu::AccelerationStructureGeometryFlags::OPAQUE,
            })
            .collect();
        let blases: Vec<_> = lib
            .meshes
            .iter()
            .enumerate()
            .map(|(k, m)| {
                (!m.idx.is_empty() && lib.is_traced(k)).then(|| {
                    dev.create_blas(
                        &wgpu::CreateBlasDescriptor {
                            label: None,
                            flags: wgpu::AccelerationStructureFlags::PREFER_FAST_TRACE,
                            update_mode: wgpu::AccelerationStructureUpdateMode::Build,
                        },
                        wgpu::BlasGeometrySizeDescriptors::Triangles { descriptors: vec![sizes[k].clone()] },
                    )
                })
            })
            .collect();
        let builds: Vec<_> = blases
            .iter()
            .enumerate()
            .filter_map(|(k, b)| {
                let r = &ranges[k];
                Some(wgpu::BlasBuildEntry {
                    blas: b.as_ref()?,
                    geometry: wgpu::BlasGeometries::TriangleGeometries(vec![wgpu::BlasTriangleGeometry {
                        size: &sizes[k],
                        vertex_buffer: &vertices,
                        first_vertex: r.base_vertex,
                        vertex_stride: 32,
                        index_buffer: Some(&indices),
                        first_index: Some(r.first_index),
                        transform_buffer: None,
                        transform_buffer_offset: None,
                    }]),
                })
            })
            .collect();
        let mut enc = dev.create_command_encoder(&Default::default());
        enc.build_acceleration_structures(builds.iter(), std::iter::empty());
        queue.submit([enc.finish()]);
        // wgpu's Metal backend does not order a top-level build after bottom-level
        // builds from an earlier submission; without this every ray can miss.
        let _ = dev.poll(wgpu::PollType::wait_indefinitely());

        let tlas = dev.create_tlas(&wgpu::CreateTlasDescriptor {
            label: Some("world"),
            max_instances: MAX_INSTANCES as u32,
            flags: wgpu::AccelerationStructureFlags::PREFER_FAST_TRACE,
            update_mode: wgpu::AccelerationStructureUpdateMode::Build,
        });
        let instances = gpu::buffer(dev, "instances", (MAX_INSTANCES * size_of::<GpuInstance>()) as u64, Bu::STORAGE);
        Self { vertices, indices, materials, instances, tlas, ranges, blases, draws: vec![], traced: 0, held: vec![] }
    }

    pub fn update(&mut self, dev: &wgpu::Device, queue: &wgpu::Queue, list: &[Draw]) {
        let mut order: Vec<&Draw> = list.iter().filter(|d| self.ranges[d.mesh].index_count > 0).collect();
        order.sort_by_key(|d| d.mesh);
        order.truncate(MAX_INSTANCES - HELD);
        let data: Vec<GpuInstance> = order.iter().map(|d| self.pack(d)).collect();
        self.draws.clear();
        let mut n = 0;
        for (i, d) in order.iter().enumerate() {
            let i = i as u32;
            if d.visible {
                match self.draws.last_mut() {
                    Some((m, r)) if *m == d.mesh && r.end == i => r.end = i + 1,
                    _ => self.draws.push((d.mesh, i..i + 1)),
                }
            }
            if d.traced
                && let Some(blas) = &self.blases[d.mesh]
            {
                let t: [f32; 12] = bytemuck::cast(rows(&d.xf));
                self.tlas[n] = Some(wgpu::TlasInstance::new(blas, t, i, d.mask));
                n += 1;
            }
        }
        for k in n..self.traced {
            self.tlas[k] = None;
        }
        self.traced = n;
        queue.write_buffer(&self.instances, 0, bytemuck::cast_slice(&data));
        let mut enc = dev.create_command_encoder(&Default::default());
        enc.build_acceleration_structures(std::iter::empty(), std::iter::once(&self.tlas));
        queue.submit([enc.finish()]);
        // Same ordering gap between this build and the frames that trace it.
        let _ = dev.poll(wgpu::PollType::wait_indefinitely());
    }

    fn pack(&self, d: &Draw) -> GpuInstance {
        let r = &self.ranges[d.mesh];
        GpuInstance {
            rows: rows(&d.xf),
            tint: d.tint,
            ids: [r.first_index, r.base_vertex, d.slot.map_or(0, |s| s as u32 + 1), if d.unlit { FLAG_UNLIT } else { 0 }],
        }
    }

    /// Replaces the held items; cheap enough for every frame.
    pub fn set_held(&mut self, queue: &wgpu::Queue, draws: &[Draw]) {
        let data: Vec<GpuInstance> = draws.iter().take(HELD).map(|d| self.pack(d)).collect();
        self.held = draws.iter().take(HELD).map(|d| d.mesh).collect();
        let at = ((MAX_INSTANCES - HELD) * size_of::<GpuInstance>()) as u64;
        queue.write_buffer(&self.instances, at, bytemuck::cast_slice(&data));
    }

    pub fn draw_held(&self, pass: &mut wgpu::RenderPass) {
        for (k, mesh) in self.held.iter().enumerate() {
            let r = &self.ranges[*mesh];
            let i = (MAX_INSTANCES - HELD + k) as u32;
            pass.draw_indexed(r.first_index..r.first_index + r.index_count, r.base_vertex as i32, i..i + 1);
        }
    }

    pub fn draw(&self, pass: &mut wgpu::RenderPass) {
        pass.set_vertex_buffer(0, self.vertices.slice(..));
        pass.set_index_buffer(self.indices.slice(..), wgpu::IndexFormat::Uint32);
        for (mesh, range) in &self.draws {
            let r = &self.ranges[*mesh];
            pass.draw_indexed(r.first_index..r.first_index + r.index_count, r.base_vertex as i32, range.clone());
        }
    }
}

fn rows(xf: &glam::Affine3A) -> [[f32; 4]; 3] {
    let m = glam::Mat4::from(*xf).transpose().to_cols_array_2d();
    [m[0], m[1], m[2]]
}
