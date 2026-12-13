//! Hybrid renderer: rasterised visibility, ray-traced light.
//!
//! Frame graph: G-buffer → probes → lighting + reflections → temporal and
//! wavelet filters → composite (fire, glass, air) → temporal AA → snowfall →
//! depth of field and bokeh → bulb glow → bloom → grade.

mod bake;
mod gpu;
mod profile;
mod scene;
pub mod types;

use crate::{
    env::Sky,
    scene::{room, tree::TREE_POS},
    world::{Library, MAX_SPARKS, SLOT_COUNT},
};
use glam::{Vec2, Vec3, vec2, vec3};
use gpu::{B, DEPTH, HDR, group, layout, sv, target, tv};
use scene::SceneGpu;
use types::*;
use wgpu::{BufferUsages as Bu, TextureUsages as Tu};

pub const OUTPUT: wgpu::TextureFormat = wgpu::TextureFormat::Bgra8Unorm;
const ROOM_PROBES: [u32; 3] = [24, 11, 20];
const TREE_PROBES: [u32; 3] = [20, 24, 20];
const BLOOM_MIPS: u32 = 7;
const WAVELETS: usize = 4;

/// Requests a device that can trace rays.
pub async fn device(adapter: &wgpu::Adapter) -> anyhow::Result<(wgpu::Device, wgpu::Queue)> {
    let need = wgpu::Features::EXPERIMENTAL_RAY_QUERY;
    let timing = adapter.features() & wgpu::Features::TIMESTAMP_QUERY;
    anyhow::ensure!(
        adapter.features().contains(need),
        "{} has no hardware ray tracing that wgpu can use. This app needs an Apple silicon Mac or a GPU with Vulkan ray queries.",
        adapter.get_info().name
    );
    // SAFETY: ray queries are the only experimental feature requested, and the
    // shaders follow the documented initialise/proceed/read protocol.
    let experimental = unsafe { wgpu::ExperimentalFeatures::enabled() };
    Ok(adapter
        .request_device(&wgpu::DeviceDescriptor {
            label: Some("cabin"),
            required_features: need | timing,
            required_limits: adapter.limits(),
            experimental_features: experimental,
            ..Default::default()
        })
        .await?)
}

/// Everything that changes from frame to frame.
pub struct Frame<'a> {
    pub view: View,
    pub sky: Sky,
    pub time: f32,
    pub dt: f32,
    pub slots: &'a [GpuSlot],
    pub lights: &'a [GpuLight],
    /// How much the lighting just changed, 0 to 1. Shortens temporal history.
    pub unrest: f32,
    /// Exposure bias in stops.
    pub exposure: f32,
    pub vignette: f32,
    /// Blurs and darkens the lower screen behind a menu, 0 to 1.
    pub veil: f32,
    pub grain: f32,
    /// Seeing without glasses; `None` with them on.
    pub eye: Option<Eye>,
    /// Things held up close: drawn, but never traced.
    pub held: &'a [Draw],
}

/// An uncorrected eye and where the lenses are, in world space.
#[derive(Clone, Copy, Debug)]
pub struct Eye {
    /// Far points of the two meridians, in diopters.
    pub meridians: [f32; 2],
    /// Angle of the first meridian on screen, radians.
    pub axis: f32,
    /// Lens centres, normal and right axis; `None` once the glasses are away.
    pub lenses: Option<([Vec3; 2], Vec3, Vec3)>,
}

struct Pipes {
    gbuffer: wgpu::RenderPipeline,
    probes: wgpu::ComputePipeline,
    lighting: wgpu::ComputePipeline,
    reflect: wgpu::ComputePipeline,
    temporal: wgpu::ComputePipeline,
    atrous: wgpu::ComputePipeline,
    skymap: wgpu::ComputePipeline,
    composite: wgpu::ComputePipeline,
    taa: wgpu::ComputePipeline,
    copy: wgpu::RenderPipeline,
    particles: wgpu::RenderPipeline,
    dof: [wgpu::ComputePipeline; 3],
    bokeh: wgpu::RenderPipeline,
    glow: wgpu::RenderPipeline,
    bloom_down: wgpu::ComputePipeline,
    bloom_up: wgpu::ComputePipeline,
    exposure: wgpu::ComputePipeline,
    finish: wgpu::RenderPipeline,
    eye: wgpu::ComputePipeline,
    streaks: wgpu::RenderPipeline,
}

struct Layouts {
    scene: wgpu::BindGroupLayout,
    probes: wgpu::BindGroupLayout,
    trace: wgpu::BindGroupLayout,
    temporal: wgpu::BindGroupLayout,
    atrous: wgpu::BindGroupLayout,
    skymap: wgpu::BindGroupLayout,
    composite: wgpu::BindGroupLayout,
    taa: wgpu::BindGroupLayout,
    particles: wgpu::BindGroupLayout,
    dof: wgpu::BindGroupLayout,
    bokeh: wgpu::BindGroupLayout,
    bloom: wgpu::BindGroupLayout,
    exposure: wgpu::BindGroupLayout,
    finish: wgpu::BindGroupLayout,
    eye: wgpu::BindGroupLayout,
}

/// Render-size textures and the bind groups that refer to them. Index 0/1
/// alternates between this frame and the last.
struct Targets {
    size: [u32; 2],
    depth: [wgpu::TextureView; 2],
    normal: [wgpu::TextureView; 2],
    albedo: wgpu::TextureView,
    emit: wgpu::TextureView,
    scene: wgpu::TextureView,
    dof_out: wgpu::TextureView,
    g_light: [wgpu::BindGroup; 2],
    g_reflect: [wgpu::BindGroup; 2],
    g_temporal: [wgpu::BindGroup; 2],
    g_atrous: [Vec<wgpu::BindGroup>; 2],
    g_composite: [wgpu::BindGroup; 2],
    g_taa: [wgpu::BindGroup; 2],
    g_particles: [wgpu::BindGroup; 2],
    g_dof: [[wgpu::BindGroup; 3]; 2],
    g_bokeh: [wgpu::BindGroup; 2],
    /// Bloom and grade read either the sharp frame or the depth-of-field one.
    g_bloom_first: [wgpu::BindGroup; 2],
    g_bloom_down: Vec<(wgpu::BindGroup, [u32; 2])>,
    g_bloom_up: Vec<(wgpu::BindGroup, [u32; 2])>,
    g_exposure: [wgpu::BindGroup; 2],
    g_finish: [wgpu::BindGroup; 2],
    g_eye: [wgpu::BindGroup; 2],
    /// Same bindings for drawing streaks, minus the image they draw into.
    g_streaks: [wgpu::BindGroup; 2],
}

pub struct Renderer {
    pub dev: wgpu::Device,
    pub queue: wgpu::Queue,
    scene: SceneGpu,
    pipes: Pipes,
    lays: Layouts,
    targets: Targets,
    globals: wgpu::Buffer,
    lights: wgpu::Buffer,
    slots: wgpu::Buffer,
    exposure: wgpu::Buffer,
    clamp: wgpu::Sampler,
    g_scene: [wgpu::BindGroup; 2],
    g_probes: [[wgpu::BindGroup; 2]; 2],
    g_skymap: wgpu::BindGroup,
    wavelet_steps: Vec<wgpu::Buffer>,
    frame: u32,
    prev: Option<(View, [f32; 2])>,
    /// Frames for which history should be treated as stale after an edit.
    disturbed: f32,
    profiler: Option<profile::Profiler>,
}

impl Renderer {
    pub fn new(dev: wgpu::Device, queue: wgpu::Queue, lib: &Library, width: u32, height: u32) -> Self {
        let surfaces = bake::surfaces(&dev, &queue);
        let scene = SceneGpu::new(&dev, &queue, lib);
        let clamp = dev.create_sampler(&wgpu::SamplerDescriptor {
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            ..Default::default()
        });
        let globals = gpu::buffer(&dev, "globals", size_of::<Globals>() as u64, Bu::UNIFORM);
        let lights = gpu::buffer(&dev, "lights", (MAX_LIGHTS * size_of::<GpuLight>()) as u64, Bu::STORAGE);
        let slots = gpu::buffer(&dev, "slots", ((SLOT_COUNT + MAX_SPARKS) * size_of::<GpuSlot>()) as u64, Bu::STORAGE);
        let grid_data = bulb_grid(lib);
        let grid = gpu::buffer(&dev, "bulb grid", (grid_data.len() * 4) as u64, Bu::STORAGE);
        queue.write_buffer(&grid, 0, bytemuck::cast_slice(&grid_data));
        let exposure = gpu::buffer(&dev, "exposure", 16, Bu::STORAGE);
        let sky = target(&dev, "sky panorama", 512, 256);

        let vol = |n: [u32; 3]| {
            [0, 1].map(|_| {
                dev.create_texture(&wgpu::TextureDescriptor {
                    label: Some("probes"),
                    size: wgpu::Extent3d { width: n[0] * 4, height: n[1], depth_or_array_layers: n[2] },
                    mip_level_count: 1,
                    sample_count: 1,
                    dimension: wgpu::TextureDimension::D3,
                    format: HDR,
                    usage: Tu::STORAGE_BINDING | Tu::TEXTURE_BINDING,
                    view_formats: &[],
                })
                .create_view(&Default::default())
            })
        };
        let probes = [vol(ROOM_PROBES), vol(TREE_PROBES)];
        let probe_state = [ROOM_PROBES, TREE_PROBES]
            .map(|n| gpu::buffer(&dev, "probe state", (n[0] * n[1] * n[2] * 16) as u64, Bu::STORAGE));

        use B::*;
        let hdr = Out(HDR);
        let lays = Layouts {
            scene: layout(&dev, "scene", &[Uniform, Tlas, Read, Read, Read, Read, TexArray, TexArray, Sampler, Sampler, Read, Read, Read, Tex3, Tex3, Tex]),
            probes: layout(&dev, "probes", &[Uniform, Write, Tex3, Out3(HDR)]),
            trace: layout(&dev, "trace", &[Depth, Tex, Tex, hdr]),
            temporal: layout(&dev, "temporal", &[Uniform, Depth, Tex, Depth, Tex, Tex, Tex, Tex, Tex, Tex, hdr, hdr, hdr]),
            atrous: layout(&dev, "atrous", &[Uniform, Depth, Tex, Tex, Tex, Tex, hdr, hdr, Uniform]),
            skymap: layout(&dev, "skymap", &[Uniform, hdr]),
            composite: layout(&dev, "composite", &[Depth, Tex, Tex, Tex, Tex, Tex, hdr]),
            taa: layout(&dev, "taa", &[Uniform, Tex, Tex, Depth, Sampler, hdr]),
            particles: layout(&dev, "particles", &[Uniform, Tex, Depth]),
            dof: layout(&dev, "dof", &[Uniform, Tex, Depth, Tex, Sampler, hdr, Tex]),
            bokeh: layout(&dev, "bokeh", &[Uniform, Read, Depth]),
            bloom: layout(&dev, "bloom", &[Tex, Sampler, hdr, Tex]),
            exposure: layout(&dev, "exposure", &[Uniform, Tex, Write, Depth]),
            finish: layout(&dev, "finish", &[Uniform, Tex, Tex, Sampler, Read]),
            eye: layout(&dev, "eye", &[Uniform, Tex, Depth, Tex, Read, Sampler, hdr, Read]),
        };
        let pipes = pipelines(&dev, &lays);

        let g_scene = [0, 1].map(|i| {
            group(&dev, &lays.scene, &[
                globals.as_entire_binding(),
                scene.tlas.as_binding(),
                scene.instances.as_entire_binding(),
                scene.vertices.as_entire_binding(),
                scene.indices.as_entire_binding(),
                scene.materials.as_entire_binding(),
                tv(&surfaces.albedo),
                tv(&surfaces.normal),
                sv(&surfaces.sampler),
                sv(&clamp),
                lights.as_entire_binding(),
                slots.as_entire_binding(),
                grid.as_entire_binding(),
                tv(&probes[0][i]),
                tv(&probes[1][i]),
                tv(&sky),
            ])
        });
        let vols = [
            (vec3(-3.45, 0.07, -2.85), vec3(3.45, 2.95, 2.85), ROOM_PROBES),
            (TREE_POS + vec3(-1.12, 0.03, -1.12), TREE_POS + vec3(1.12, 2.62, 1.12), TREE_PROBES),
        ];
        let g_probes = [0, 1].map(|v: usize| {
            let (lo, hi, n) = vols[v];
            let mut data = [0f32; 12];
            data[..3].copy_from_slice(&lo.to_array());
            data[4..7].copy_from_slice(&hi.to_array());
            let u = gpu::buffer(&dev, "volume", 48, Bu::UNIFORM);
            queue.write_buffer(&u, 0, bytemuck::cast_slice(&data));
            queue.write_buffer(&u, 32, bytemuck::cast_slice(&[n[0], n[1], n[2], v as u32]));
            // `g_probes[v][i]` reads history `i` and writes the other one.
            [0, 1].map(|i: usize| group(&dev, &lays.probes, &[u.as_entire_binding(), probe_state[v].as_entire_binding(), tv(&probes[v][i]), tv(&probes[v][1 - i])]))
        });
        let g_skymap = group(&dev, &lays.skymap, &[globals.as_entire_binding(), tv(&sky)]);
        let wavelet_steps: Vec<_> = (0..WAVELETS as u32)
            .map(|i| {
                let b = gpu::buffer(&dev, "wavelet", 16, Bu::UNIFORM);
                queue.write_buffer(&b, 0, bytemuck::cast_slice(&[i, 0, 0, 0]));
                b
            })
            .collect();
        let shared = Shared { globals: &globals, slots: &slots, exposure: &exposure, clamp: &clamp, steps: &wavelet_steps };
        let targets = Targets::new(&dev, &lays, &shared, width, height);
        Self { targets, dev, queue, scene, pipes, lays, globals, lights, slots, exposure, clamp, g_scene, g_probes, g_skymap, wavelet_steps, frame: 0, prev: None, disturbed: 1.0, profiler: None }
    }

    pub fn resize(&mut self, width: u32, height: u32) {
        if self.targets.size != [width, height] {
            let shared = Shared { globals: &self.globals, slots: &self.slots, exposure: &self.exposure, clamp: &self.clamp, steps: &self.wavelet_steps };
            self.targets = Targets::new(&self.dev, &self.lays, &shared, width, height);
            // The new history is empty.
            self.prev = None;
        }
    }

    /// Replaces the scene contents. Cheap enough to call while dragging.
    pub fn set_scene(&mut self, draws: &[Draw]) {
        self.scene.update(&self.dev, &self.queue, draws);
        self.disturbed = self.disturbed.max(0.6);
    }

    /// Cuts to a new viewpoint: history from the old one is useless.
    pub fn cut(&mut self) {
        self.prev = None;
    }

    fn write_globals(&mut self, f: &Frame) {
        self.scene.set_held(&self.queue, f.held);
        let [w, h] = self.targets.size.map(|v| v as f32);
        let aspect = w / h;
        let i = self.frame % 16 + 1;
        let jitter = (vec2(halton(i, 2), halton(i, 3)) - 0.5) * 2.0 / vec2(w, h);
        let (prev_view, prev_jitter) = self.prev.unwrap_or((f.view, jitter.into()));
        let (r, u) = f.view.axes();
        let ty = (f.view.fov * 0.5).tan();
        let s = &f.sky;
        let fire_pos = vec3(room::FIRE_X, room::HEARTH_TOP + 0.32, -2.71);
        let mut windows = [[0.0; 4]; 9];
        for (k, win) in room::WINDOWS.iter().enumerate() {
            windows[k * 3] = win.center.extend(win.half.x).into();
            windows[k * 3 + 1] = win.right.extend(win.half.y).into();
            windows[k * 3 + 2] = win.inward.extend(room::glass_offset()).into();
        }
        // A cabin full of light spills onto the snow only once it is dark.
        let lamps: f32 = f.lights.iter().map(|l| l.col[0]).sum();
        let spill = (s.fire_level * 1.6 + lamps * 0.10 + 0.8).min(3.6) * s.night;
        let g = Globals {
            vp: f.view.matrix(aspect, jitter).to_cols_array_2d(),
            vp_nj: f.view.matrix(aspect, Vec2::ZERO).to_cols_array_2d(),
            prev_vp: prev_view.matrix(aspect, Vec2::ZERO).to_cols_array_2d(),
            cam: f.view.pos.extend(f.time).into(),
            right: r.extend(ty * aspect).into(),
            up: u.extend(ty).into(),
            fwd: f.view.forward.extend(NEAR).into(),
            prev_cam: prev_view.pos.extend(f.unrest.max(self.disturbed).min(1.0)).into(),
            res: [w, h, 1.0 / w, 1.0 / h],
            jitter: [jitter.x, jitter.y, prev_jitter[0], prev_jitter[1]],
            sun: s.light_dir.extend(s.angular).into(),
            sun_col: s.light.extend(s.is_moon as u32 as f32).into(),
            zenith: s.zenith.extend(s.stars).into(),
            horizon: s.horizon.extend(s.cover).into(),
            glow: s.glow.extend(s.aurora).into(),
            ground: s.ground.extend(s.snow).into(),
            fire: fire_pos.extend(s.fire * FIRE_POWER).into(),
            fire_col: Vec3::from(FIRE_COLOR).extend(s.fire_level).into(),
            tree: TREE_POS.extend(spill).into(),
            post: [f.exposure, f.view.focus, f.view.aperture, f.grain],
            misc: [s.hour, f.veil, f.vignette, f.dt],
            counts: [f.lights.len() as u32, f.slots.len().min(SLOT_COUNT) as u32, self.frame, 0],
            eye: f.eye.map_or([0.0; 4], |e| [e.meridians[0], e.meridians[1], e.axis, 1.0]),
            lens0: f.eye.and_then(|e| e.lenses).map_or([0.0; 4], |l| l.0[0].extend(LENS_HALF[0]).into()),
            lens1: f.eye.and_then(|e| e.lenses).map_or([0.0; 4], |l| l.0[1].extend(LENS_HALF[0]).into()),
            lens_n: f.eye.and_then(|e| e.lenses).map_or([0.0; 4], |l| l.1.extend(LENS_HALF[1]).into()),
            lens_r: f.eye.and_then(|e| e.lenses).map_or([0.0; 4], |l| l.2.extend(0.0).into()),
            windows,
        };
        self.queue.write_buffer(&self.globals, 0, bytemuck::bytes_of(&g));
        self.queue.write_buffer(&self.lights, 0, bytemuck::cast_slice(f.lights));
        self.queue.write_buffer(&self.slots, 0, bytemuck::cast_slice(f.slots));
        self.prev = Some((f.view, jitter.into()));
        self.disturbed = (self.disturbed - f.dt * 2.2).max(0.0);
    }

    /// Records one frame into `out`, which must have the [`OUTPUT`] format.
    pub fn render(&mut self, enc: &mut wgpu::CommandEncoder, out: &wgpu::TextureView, f: &Frame) {
        let fresh = self.prev.is_none();
        self.write_globals(f);
        let i = (self.frame % 2) as usize;
        let t = &self.targets;
        let [w, h] = t.size;
        let p = &self.pipes;
        // Probe history alternates too: read `i`, write `1 - i`, then light with it.
        let (before, after) = (&self.g_scene[i], &self.g_scene[1 - i]);

        let prof = &self.profiler;
        let run = |enc: &mut wgpu::CommandEncoder, name: &'static str, pipe: &wgpu::ComputePipeline, groups: &[&wgpu::BindGroup], n: [u32; 3]| {
            let timestamp_writes = prof.as_ref().map(|p| p.compute(name));
            let mut c = enc.begin_compute_pass(&wgpu::ComputePassDescriptor { label: Some(name), timestamp_writes });
            c.set_pipeline(pipe);
            for (k, g) in groups.iter().enumerate() {
                c.set_bind_group(k as u32, *g, &[]);
            }
            c.dispatch_workgroups(n[0], n[1], n[2]);
        };
        let full = [w.div_ceil(8), h.div_ceil(8), 1];
        let half = [w.div_ceil(16), h.div_ceil(16), 1];

        run(enc, "skymap", &p.skymap, &[&self.g_skymap], [64, 32, 1]);
        for (v, n) in [ROOM_PROBES, TREE_PROBES].iter().enumerate() {
            run(enc, "probes", &p.probes, &[before, &self.g_probes[v][i]], [n[0].div_ceil(8), n[1].div_ceil(4), n[2].div_ceil(4)]);
        }
        if fresh {
            // Nothing to reproject: clear what the filters would read.
            for v in [&t.depth[1 - i]] {
                enc.begin_render_pass(&wgpu::RenderPassDescriptor {
                    depth_stencil_attachment: Some(depth_attachment(v)),
                    ..Default::default()
                });
            }
        }
        {
            let clear = |view| {
                Some(wgpu::RenderPassColorAttachment {
                    view,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations { load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT), store: wgpu::StoreOp::Store },
                })
            };
            let mut r = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("g-buffer"),
                timestamp_writes: prof.as_ref().map(|p| p.render("g-buffer")),
                color_attachments: &[clear(&t.albedo), clear(&t.normal[i]), clear(&t.emit)],
                depth_stencil_attachment: Some(depth_attachment(&t.depth[i])),
                ..Default::default()
            });
            r.set_pipeline(&p.gbuffer);
            r.set_bind_group(0, after, &[]);
            self.scene.draw(&mut r);
            self.scene.draw_held(&mut r);
        }
        run(enc, "lighting", &p.lighting, &[after, &t.g_light[i]], [w.div_ceil(16), h.div_ceil(8), 1]);
        run(enc, "reflect", &p.reflect, &[after, &t.g_reflect[i]], full);
        run(enc, "temporal", &p.temporal, &[&t.g_temporal[i]], full);
        for g in &t.g_atrous[i] {
            run(enc, "atrous", &p.atrous, &[g], full);
        }
        run(enc, "composite", &p.composite, &[after, &t.g_composite[i]], full);
        run(enc, "taa", &p.taa, &[&t.g_taa[i]], full);

        let load = |view| {
            Some(wgpu::RenderPassColorAttachment {
                view,
                depth_slice: None,
                resolve_target: None,
                ops: wgpu::Operations { load: wgpu::LoadOp::Load, store: wgpu::StoreOp::Store },
            })
        };
        {
            let mut r = enc.begin_render_pass(&wgpu::RenderPassDescriptor { label: Some("particles"), color_attachments: &[load(&t.scene)], ..Default::default() });
            r.set_bind_group(0, &t.g_particles[i], &[]);
            r.set_pipeline(&p.copy);
            r.draw(0..3, 0..1);
            r.set_pipeline(&p.particles);
            let flakes = (26_000.0 * f.sky.snow) as u32;
            r.draw(0..4, 0..64 + flakes);
        }
        let blurred = f.view.aperture > 1e-4 || f.eye.is_some();
        if f.eye.is_some() {
            run(enc, "eye", &p.eye, &[&t.g_eye[i]], full);
            let mut r = enc.begin_render_pass(&wgpu::RenderPassDescriptor { label: Some("streaks"), color_attachments: &[load(&t.dof_out)], ..Default::default() });
            r.set_pipeline(&p.streaks);
            r.set_bind_group(0, &t.g_streaks[i], &[]);
            r.draw(0..4, 0..f.slots.len() as u32);
        } else if blurred {
            for (k, pipe) in p.dof.iter().enumerate() {
                run(enc, "dof", pipe, &[&t.g_dof[i][k]], if k < 2 { half } else { full });
            }
            let mut r = enc.begin_render_pass(&wgpu::RenderPassDescriptor { label: Some("bokeh"), color_attachments: &[load(&t.dof_out)], ..Default::default() });
            r.set_pipeline(&p.bokeh);
            r.set_bind_group(0, &t.g_bokeh[i], &[]);
            r.draw(0..4, 0..f.slots.len() as u32);
        }
        if f.eye.is_none() {
            // Every bulb scatters a soft halo of its own colour into the lens.
            let mut r = enc.begin_render_pass(&wgpu::RenderPassDescriptor { label: Some("glow"), color_attachments: &[load(if blurred { &t.dof_out } else { &t.scene })], ..Default::default() });
            r.set_pipeline(&p.glow);
            r.set_bind_group(0, &t.g_bokeh[i], &[]);
            r.draw(0..4, 0..f.slots.len() as u32);
        }
        let src = blurred as usize;
        for (k, (g, s)) in t.g_bloom_down.iter().enumerate() {
            let g = if k == 0 { &t.g_bloom_first[src] } else { g };
            run(enc, "bloom_down", &p.bloom_down, &[g], [s[0].div_ceil(8), s[1].div_ceil(8), 1]);
        }
        run(enc, "exposure", &p.exposure, &[&t.g_exposure[i]], [1, 1, 1]);
        for (g, s) in &t.g_bloom_up {
            run(enc, "bloom_up", &p.bloom_up, &[g], [s[0].div_ceil(8), s[1].div_ceil(8), 1]);
        }
        {
            let mut r = enc.begin_render_pass(&wgpu::RenderPassDescriptor { label: Some("grade"), color_attachments: &[load(out)], ..Default::default() });
            r.set_pipeline(&p.finish);
            r.set_bind_group(0, &t.g_finish[src], &[]);
            r.draw(0..3, 0..1);
        }
        if let Some(p) = &self.profiler {
            p.resolve(enc);
        }
        self.frame += 1;
    }

    /// Starts recording GPU time per pass. Call [`Self::timings`] afterwards.
    pub fn profile(&mut self) {
        if self.dev.features().contains(wgpu::Features::TIMESTAMP_QUERY) {
            self.profiler = Some(profile::Profiler::new(&self.dev, &self.queue));
        }
    }

    pub fn timings(&self) -> Vec<(&'static str, f64)> {
        self.profiler.as_ref().map(|p| p.read(&self.dev)).unwrap_or_default()
    }
}

/// Half width and height of the lenses in the glasses model.
const LENS_HALF: [f32; 2] = [0.0245, 0.0205];

/// Irradiance one metre from a steady fire.
const FIRE_POWER: f32 = 8.5;
const FIRE_COLOR: [f32; 3] = [1.0, 0.455, 0.155];

fn depth_attachment(view: &wgpu::TextureView) -> wgpu::RenderPassDepthStencilAttachment<'_> {
    wgpu::RenderPassDepthStencilAttachment {
        view,
        depth_ops: Some(wgpu::Operations { load: wgpu::LoadOp::Clear(0.0), store: wgpu::StoreOp::Store }),
        stencil_ops: None,
    }
}

fn halton(mut i: u32, base: u32) -> f32 {
    let (mut f, mut r) = (1.0, 0.0);
    while i > 0 {
        f /= base as f32;
        r += f * (i % base) as f32;
        i /= base;
    }
    r
}

/// For each cell around the tree, the bulbs close enough to matter. Cell
/// counts mirror `GRID_N` and `GRID_K` in `scene.wgsl`.
fn bulb_grid(lib: &Library) -> Vec<u32> {
    const N: [usize; 3] = [18, 20, 18];
    const K: usize = 12;
    let (lo, hi) = (vec3(-1.12, 0.03, -1.12), vec3(1.12, 2.62, 1.12));
    let cell = (hi - lo) / vec3(N[0] as f32, N[1] as f32, N[2] as f32);
    let mut out = vec![0u32; N[0] * N[1] * N[2] * K];
    for z in 0..N[2] {
        for y in 0..N[1] {
            for x in 0..N[0] {
                let c = lo + cell * (vec3(x as f32, y as f32, z as f32) + 0.5);
                let mut near: Vec<(f32, u32)> = lib
                    .bulbs
                    .iter()
                    .enumerate()
                    .map(|(i, b)| ((b.pos + b.out * 0.026).distance(c), i as u32 + 1))
                    .filter(|(d, _)| *d < 0.24 + cell.length() * 0.5)
                    .collect();
                near.sort_by(|a, b| a.0.total_cmp(&b.0));
                let at = (x + y * N[0] + z * N[0] * N[1]) * K;
                for (k, (_, i)) in near.iter().take(K).enumerate() {
                    out[at + k] = *i;
                }
            }
        }
    }
    out
}

struct Shared<'a> {
    globals: &'a wgpu::Buffer,
    slots: &'a wgpu::Buffer,
    exposure: &'a wgpu::Buffer,
    clamp: &'a wgpu::Sampler,
    steps: &'a [wgpu::Buffer],
}

impl Targets {
    fn new(dev: &wgpu::Device, l: &Layouts, s: &Shared, w: u32, h: u32) -> Self {
        let hdr = |name| target(dev, name, w, h);
        let pair = |name: &'static str| [hdr(name), hdr(name)];
        let depth = [0, 1].map(|_| gpu::texture(dev, "depth", w, h, DEPTH, Tu::RENDER_ATTACHMENT | Tu::TEXTURE_BINDING).create_view(&Default::default()));
        let normal = pair("normal");
        let albedo = gpu::texture(dev, "albedo", w, h, wgpu::TextureFormat::Rgba8Unorm, Tu::RENDER_ATTACHMENT | Tu::TEXTURE_BINDING).create_view(&Default::default());
        let emit = hdr("emit");
        let (irr_raw, spec_raw) = (hdr("irr raw"), hdr("spec raw"));
        let (irr, spec, moments) = (pair("irr"), pair("spec"), pair("moments"));
        let (irr_f, spec_f) = (pair("irr filtered"), pair("spec filtered"));
        let composite = hdr("composite");
        let taa = pair("taa");
        let scene = hdr("scene");
        let (hw, hh) = (w.div_ceil(2), h.div_ceil(2));
        let (half_a, half_b) = (target(dev, "half a", hw, hh), target(dev, "half b", hw, hh));
        let dof_out = hdr("dof");
        let gb = s.globals.as_entire_binding();
        let smp = sv(s.clamp);

        let two = |f: &dyn Fn(usize) -> wgpu::BindGroup| [f(0), f(1)];
        let g_light = two(&|i| group(dev, &l.trace, &[tv(&depth[i]), tv(&normal[i]), tv(&emit), tv(&irr_raw)]));
        let g_reflect = two(&|i| group(dev, &l.trace, &[tv(&depth[i]), tv(&normal[i]), tv(&emit), tv(&spec_raw)]));
        let g_temporal = two(&|i| {
            let o = 1 - i;
            group(dev, &l.temporal, &[gb.clone(), tv(&depth[i]), tv(&normal[i]), tv(&depth[o]), tv(&normal[o]), tv(&irr_raw), tv(&spec_raw), tv(&irr[o]), tv(&spec[o]), tv(&moments[o]), tv(&irr[i]), tv(&spec[i]), tv(&moments[i])])
        });
        let g_atrous = [0, 1].map(|i: usize| {
            (0..WAVELETS)
                .map(|k| {
                    let (si, ss) = if k == 0 { (&irr[i], &spec[i]) } else { (&irr_f[(k + 1) % 2], &spec_f[(k + 1) % 2]) };
                    group(dev, &l.atrous, &[gb.clone(), tv(&depth[i]), tv(&normal[i]), tv(&moments[i]), tv(si), tv(ss), tv(&irr_f[k % 2]), tv(&spec_f[k % 2]), s.steps[k].as_entire_binding()])
                })
                .collect()
        });
        let last = (WAVELETS - 1) % 2;
        let g_composite = two(&|i| group(dev, &l.composite, &[tv(&depth[i]), tv(&albedo), tv(&normal[i]), tv(&emit), tv(&irr_f[last]), tv(&spec_f[last]), tv(&composite)]));
        let g_taa = two(&|i| group(dev, &l.taa, &[gb.clone(), tv(&composite), tv(&taa[1 - i]), tv(&depth[i]), smp.clone(), tv(&taa[i])]));
        let g_particles = two(&|i| group(dev, &l.particles, &[gb.clone(), tv(&taa[i]), tv(&depth[i])]));
        let g_dof = [0, 1].map(|i: usize| {
            [(&scene, &half_b, &half_a), (&scene, &half_a, &half_b), (&scene, &half_b, &dof_out)]
                .map(|(c, h, o)| group(dev, &l.dof, &[gb.clone(), tv(c), tv(&depth[i]), tv(h), smp.clone(), tv(o), tv(&emit)]))
        });
        let g_bokeh = two(&|i| group(dev, &l.bokeh, &[gb.clone(), s.slots.as_entire_binding(), tv(&depth[i])]));

        // Bloom pyramid: shrink, then blur back up into a second set.
        let dims: Vec<[u32; 2]> = (1..=BLOOM_MIPS).map(|m| [(w >> m).max(1), (h >> m).max(1)]).collect();
        let downs: Vec<_> = dims.iter().map(|d| target(dev, "bloom down", d[0], d[1])).collect();
        let ups: Vec<_> = dims.iter().map(|d| target(dev, "bloom up", d[0], d[1])).collect();
        let bloom = |src, dst, below| group(dev, &l.bloom, &[tv(src), smp.clone(), tv(dst), tv(below)]);
        let g_bloom_first = [bloom(&scene, &downs[0], &ups[0]), bloom(&dof_out, &downs[0], &ups[0])];
        let g_bloom_down = dims
            .iter()
            .enumerate()
            .map(|(k, d)| (bloom(if k == 0 { &scene } else { &downs[k - 1] }, &downs[k], &ups[k]), *d))
            .collect();
        let n = dims.len();
        let g_bloom_up = (0..n - 1)
            .rev()
            .map(|k| (bloom(&downs[k], &ups[k], if k == n - 2 { &downs[n - 1] } else { &ups[k + 1] }), dims[k]))
            .collect();
        let g_exposure = two(&|i| group(dev, &l.exposure, &[gb.clone(), tv(&downs[4]), s.exposure.as_entire_binding(), tv(&depth[i])]));
        let g_eye = two(&|i| group(dev, &l.eye, &[gb.clone(), tv(&scene), tv(&depth[i]), tv(&emit), s.exposure.as_entire_binding(), smp.clone(), tv(&dof_out), s.slots.as_entire_binding()]));
        let g_streaks = two(&|i| group(dev, &l.eye, &[gb.clone(), tv(&scene), tv(&depth[i]), tv(&emit), s.exposure.as_entire_binding(), smp.clone(), tv(&composite), s.slots.as_entire_binding()]));
        let g_finish = [&scene, &dof_out].map(|c| group(dev, &l.finish, &[gb.clone(), tv(c), tv(&ups[0]), smp.clone(), s.exposure.as_entire_binding()]));
        Self { size: [w, h], depth, normal, albedo, emit, scene, dof_out, g_light, g_reflect, g_temporal, g_atrous, g_composite, g_taa, g_particles, g_dof, g_bokeh, g_bloom_first, g_bloom_down, g_bloom_up, g_exposure, g_finish, g_eye, g_streaks }
    }
}

struct RasterDesc<'a> {
    name: &'a str,
    vs: &'a str,
    fs: &'a str,
    formats: &'a [wgpu::TextureFormat],
    blend: Option<wgpu::BlendState>,
    strip: bool,
}

fn raster(dev: &wgpu::Device, lay: &wgpu::BindGroupLayout, d: RasterDesc, mesh: bool) -> wgpu::RenderPipeline {
    let module = gpu::module(dev, d.name);
    let attrs = wgpu::vertex_attr_array![0 => Float32x3, 1 => Uint32, 2 => Float32x2, 3 => Uint32, 4 => Uint32];
    let buffers = [Some(wgpu::VertexBufferLayout { array_stride: 32, step_mode: wgpu::VertexStepMode::Vertex, attributes: &attrs })];
    let targets: Vec<_> = d.formats.iter().map(|f| Some(wgpu::ColorTargetState { format: *f, blend: d.blend, write_mask: wgpu::ColorWrites::ALL })).collect();
    dev.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some(d.name),
        layout: Some(&gpu::pipe_layout(dev, &[lay])),
        vertex: wgpu::VertexState { module: &module, entry_point: Some(d.vs), compilation_options: Default::default(), buffers: if mesh { &buffers } else { &[] } },
        primitive: wgpu::PrimitiveState {
            topology: if d.strip { wgpu::PrimitiveTopology::TriangleStrip } else { wgpu::PrimitiveTopology::TriangleList },
            ..Default::default()
        },
        depth_stencil: mesh.then(|| wgpu::DepthStencilState {
            format: DEPTH,
            depth_write_enabled: Some(true),
            depth_compare: Some(wgpu::CompareFunction::Greater),
            stencil: Default::default(),
            bias: Default::default(),
        }),
        multisample: Default::default(),
        fragment: Some(wgpu::FragmentState { module: &module, entry_point: Some(d.fs), compilation_options: Default::default(), targets: &targets }),
        multiview_mask: None,
        cache: None,
    })
}

fn pipelines(dev: &wgpu::Device, l: &Layouts) -> Pipes {
    let c = |name, entry, groups: &[&wgpu::BindGroupLayout]| gpu::compute(dev, name, entry, groups);
    let add = wgpu::BlendComponent { src_factor: wgpu::BlendFactor::One, dst_factor: wgpu::BlendFactor::One, operation: wgpu::BlendOperation::Add };
    let tri = |name, vs, fs, formats| RasterDesc { name, vs, fs, formats, blend: None, strip: false };
    Pipes {
        gbuffer: raster(dev, &l.scene, tri("gbuffer", "vs", "fs", &[wgpu::TextureFormat::Rgba8Unorm, HDR, HDR]), true),
        probes: c("probes", "main", &[&l.scene, &l.probes]),
        lighting: c("lighting", "main", &[&l.scene, &l.trace]),
        reflect: c("reflect", "main", &[&l.scene, &l.trace]),
        temporal: c("temporal", "main", &[&l.temporal]),
        atrous: c("atrous", "main", &[&l.atrous]),
        skymap: c("skymap", "main", &[&l.skymap]),
        composite: c("composite", "main", &[&l.scene, &l.composite]),
        taa: c("taa", "main", &[&l.taa]),
        copy: raster(dev, &l.particles, tri("particles", "vs_copy", "fs_copy", &[HDR]), false),
        particles: raster(dev, &l.particles, RasterDesc { name: "particles", vs: "vs", fs: "fs", formats: &[HDR], blend: Some(wgpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING), strip: true }, false),
        dof: ["prefilter", "gather", "merge"].map(|e| c("dof", e, &[&l.dof])),
        bokeh: raster(dev, &l.bokeh, RasterDesc { name: "bokeh", vs: "vs", fs: "fs", formats: &[HDR], blend: Some(wgpu::BlendState { color: add, alpha: add }), strip: true }, false),
        glow: raster(dev, &l.bokeh, RasterDesc { name: "bokeh", vs: "glow_vs", fs: "glow_fs", formats: &[HDR], blend: Some(wgpu::BlendState { color: add, alpha: add }), strip: true }, false),
        bloom_down: c("bloom", "down", &[&l.bloom]),
        bloom_up: c("bloom", "up", &[&l.bloom]),
        exposure: c("exposure", "main", &[&l.exposure]),
        finish: raster(dev, &l.finish, tri("final", "vs", "fs", &[OUTPUT]), false),
        eye: c("eye", "main", &[&l.eye]),
        streaks: raster(dev, &l.eye, RasterDesc { name: "eye", vs: "vs", fs: "fs", formats: &[HDR], blend: Some(wgpu::BlendState { color: add, alpha: add }), strip: true }, false),
    }
}

/// Off-screen frame that can be read back.
pub fn output_texture(dev: &wgpu::Device, w: u32, h: u32) -> wgpu::Texture {
    gpu::texture(dev, "output", w, h, OUTPUT, Tu::RENDER_ATTACHMENT | Tu::COPY_SRC)
}

pub fn save_png(dev: &wgpu::Device, queue: &wgpu::Queue, tex: &wgpu::Texture, path: &std::path::Path) -> anyhow::Result<()> {
    let (w, h) = (tex.width(), tex.height());
    let stride = (w * 4).next_multiple_of(wgpu::COPY_BYTES_PER_ROW_ALIGNMENT);
    let buf = dev.create_buffer(&wgpu::BufferDescriptor { label: None, size: (stride * h) as u64, usage: Bu::COPY_DST | Bu::MAP_READ, mapped_at_creation: false });
    let mut enc = dev.create_command_encoder(&Default::default());
    enc.copy_texture_to_buffer(
        tex.as_image_copy(),
        wgpu::TexelCopyBufferInfo { buffer: &buf, layout: wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(stride), rows_per_image: None } },
        tex.size(),
    );
    queue.submit([enc.finish()]);
    let slice = buf.slice(..);
    slice.map_async(wgpu::MapMode::Read, |_| {});
    dev.poll(wgpu::PollType::wait_indefinitely())?;
    let data = slice.get_mapped_range()?;
    let mut rgba = Vec::with_capacity((w * h * 4) as usize);
    for row in data.chunks(stride as usize) {
        for px in row[..(w * 4) as usize].chunks_exact(4) {
            rgba.extend([px[2], px[1], px[0], 255]);
        }
    }
    image::save_buffer(path, &rgba, w, h, image::ColorType::Rgba8)?;
    Ok(())
}
