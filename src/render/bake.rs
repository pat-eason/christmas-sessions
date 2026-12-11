//! Runs the texture generators and builds their mip chains.

use super::gpu::{self, B, group, layout, tv};
use crate::scene::material::tex;
use wgpu::{TextureFormat as F, TextureUsages as U, util::DeviceExt};

const SIZE: u32 = 1024;

pub struct Surfaces {
    pub albedo: wgpu::TextureView,
    pub normal: wgpu::TextureView,
    pub sampler: wgpu::Sampler,
}

pub fn surfaces(dev: &wgpu::Device, queue: &wgpu::Queue) -> Surfaces {
    let mips = SIZE.ilog2() + 1;
    let array = |label| {
        dev.create_texture(&wgpu::TextureDescriptor {
            label: Some(label),
            size: wgpu::Extent3d { width: SIZE, height: SIZE, depth_or_array_layers: tex::COUNT },
            mip_level_count: mips,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: F::Rgba8Unorm,
            usage: U::STORAGE_BINDING | U::TEXTURE_BINDING,
            view_formats: &[],
        })
    };
    let (albedo, normal) = (array("albedo"), array("normal"));
    let slice = |t: &wgpu::Texture, layer: u32, mip: u32| {
        t.create_view(&wgpu::TextureViewDescriptor {
            dimension: Some(wgpu::TextureViewDimension::D2),
            base_array_layer: layer,
            array_layer_count: Some(1),
            base_mip_level: mip,
            mip_level_count: Some(1),
            ..Default::default()
        })
    };
    let height = gpu::target(dev, "height", SIZE, SIZE);

    let l_bake = layout(dev, "bake", &[B::Uniform, B::Out(F::Rgba8Unorm), B::Out(F::Rgba16Float)]);
    let l_next = layout(dev, "derive", &[B::Tex, B::Out(F::Rgba8Unorm)]);
    let bake = gpu::compute(dev, "bake", "main", &[&l_bake]);
    let derive = gpu::compute(dev, "bake_normal", "main", &[&l_next]);
    let mip = gpu::compute(dev, "mip", "main", &[&l_next]);

    for layer in 0..tex::COUNT {
        let u = dev.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: None,
            contents: bytemuck::cast_slice(&[layer, 0, 0, 0]),
            usage: wgpu::BufferUsages::UNIFORM,
        });
        let mut enc = dev.create_command_encoder(&Default::default());
        {
            let mut run = |p: &wgpu::ComputePipeline, g: wgpu::BindGroup, size: u32| {
                let mut c = enc.begin_compute_pass(&Default::default());
                c.set_pipeline(p);
                c.set_bind_group(0, &g, &[]);
                c.dispatch_workgroups(size.div_ceil(8), size.div_ceil(8), 1);
            };
            run(&bake, group(dev, &l_bake, &[u.as_entire_binding(), tv(&slice(&albedo, layer, 0)), tv(&height)]), SIZE);
            run(&derive, group(dev, &l_next, &[tv(&height), tv(&slice(&normal, layer, 0))]), SIZE);
            for t in [&albedo, &normal] {
                for m in 1..mips {
                    run(&mip, group(dev, &l_next, &[tv(&slice(t, layer, m - 1)), tv(&slice(t, layer, m))]), SIZE >> m);
                }
            }
        }
        queue.submit([enc.finish()]);
    }
    let whole = |t: &wgpu::Texture| t.create_view(&wgpu::TextureViewDescriptor { dimension: Some(wgpu::TextureViewDimension::D2Array), ..Default::default() });
    Surfaces {
        albedo: whole(&albedo),
        normal: whole(&normal),
        sampler: dev.create_sampler(&wgpu::SamplerDescriptor {
            address_mode_u: wgpu::AddressMode::Repeat,
            address_mode_v: wgpu::AddressMode::Repeat,
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            mipmap_filter: wgpu::MipmapFilterMode::Linear,
            anisotropy_clamp: 8,
            ..Default::default()
        }),
    }
}

