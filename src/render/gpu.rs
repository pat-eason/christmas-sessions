//! Thin helpers over wgpu: shader includes, layouts and pipelines.

use wgpu::{BindingType as T, ShaderStages as S, StorageTextureAccess as A, TextureFormat as F, TextureSampleType as St, TextureViewDimension as D};

pub const HDR: F = F::Rgba16Float;
pub const DEPTH: F = F::Depth32Float;

/// Kinds of shader binding, in the order they appear in a group.
#[derive(Clone, Copy)]
pub enum B {
    Uniform,
    Read,
    Write,
    Tex,
    TexArray,
    Tex3,
    Depth,
    Sampler,
    Out(F),
    Out3(F),
    Tlas,
}

impl B {
    fn ty(self) -> T {
        let buf = |ty| T::Buffer { ty, has_dynamic_offset: false, min_binding_size: None };
        let tex = |view_dimension, sample_type| T::Texture { sample_type, view_dimension, multisampled: false };
        let float = St::Float { filterable: true };
        match self {
            B::Uniform => buf(wgpu::BufferBindingType::Uniform),
            B::Read => buf(wgpu::BufferBindingType::Storage { read_only: true }),
            B::Write => buf(wgpu::BufferBindingType::Storage { read_only: false }),
            B::Tex => tex(D::D2, float),
            B::TexArray => tex(D::D2Array, float),
            B::Tex3 => tex(D::D3, float),
            B::Depth => tex(D::D2, St::Depth),
            B::Sampler => T::Sampler(wgpu::SamplerBindingType::Filtering),
            B::Out(format) => T::StorageTexture { access: A::WriteOnly, format, view_dimension: D::D2 },
            B::Out3(format) => T::StorageTexture { access: A::WriteOnly, format, view_dimension: D::D3 },
            B::Tlas => T::AccelerationStructure { vertex_return: false },
        }
    }
    fn stages(self) -> S {
        match self {
            B::Write | B::Out(_) | B::Out3(_) => S::COMPUTE,
            B::Tlas => S::FRAGMENT | S::COMPUTE,
            _ => S::VERTEX_FRAGMENT | S::COMPUTE,
        }
    }
}

pub fn layout(dev: &wgpu::Device, label: &str, kinds: &[B]) -> wgpu::BindGroupLayout {
    let entries: Vec<_> = kinds
        .iter()
        .enumerate()
        .map(|(i, k)| wgpu::BindGroupLayoutEntry { binding: i as u32, visibility: k.stages(), ty: k.ty(), count: None })
        .collect();
    dev.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor { label: Some(label), entries: &entries })
}

pub fn group(dev: &wgpu::Device, layout: &wgpu::BindGroupLayout, res: &[wgpu::BindingResource]) -> wgpu::BindGroup {
    let entries: Vec<_> = res
        .iter()
        .enumerate()
        .map(|(i, r)| wgpu::BindGroupEntry { binding: i as u32, resource: r.clone() })
        .collect();
    dev.create_bind_group(&wgpu::BindGroupDescriptor { label: None, layout, entries: &entries })
}

pub fn tv(v: &wgpu::TextureView) -> wgpu::BindingResource<'_> {
    wgpu::BindingResource::TextureView(v)
}
pub fn sv(s: &wgpu::Sampler) -> wgpu::BindingResource<'_> {
    wgpu::BindingResource::Sampler(s)
}

macro_rules! shaders {
    ($($name:literal),* $(,)?) => {
        fn source(name: &str) -> &'static str {
            match name {
                $($name => include_str!(concat!("../shaders/", $name, ".wgsl")),)*
                _ => panic!("unknown shader {name}"),
            }
        }
        #[cfg(test)]
        const NAMES: &[&str] = &[$($name),*];
    };
}
shaders!(
    "common", "scene", "sky", "bake", "bake_normal", "mip", "gbuffer", "probes", "lighting", "reflect", "temporal",
    "atrous", "skymap", "composite", "taa", "particles", "dof", "bokeh", "bloom", "exposure", "final", "eye",
);

/// Expands `//#include name` lines, each file once.
pub fn expand(name: &str) -> String {
    fn go(name: &str, seen: &mut Vec<String>, out: &mut String) {
        if seen.iter().any(|s| s == name) {
            return;
        }
        seen.push(name.to_owned());
        for line in source(name).lines() {
            if let Some(inc) = line.strip_prefix("//#include ") {
                go(inc.trim(), seen, out);
            } else {
                out.push_str(line);
                out.push('\n');
            }
        }
    }
    let (mut seen, mut body) = (vec![], String::new());
    go(name, &mut seen, &mut body);
    // Directives must precede every declaration.
    if seen.iter().any(|s| s == "scene") { format!("enable wgpu_ray_query;\n{body}") } else { body }
}

pub fn module(dev: &wgpu::Device, name: &str) -> wgpu::ShaderModule {
    dev.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some(name),
        source: wgpu::ShaderSource::Wgsl(expand(name).into()),
    })
}

pub fn pipe_layout(dev: &wgpu::Device, groups: &[&wgpu::BindGroupLayout]) -> wgpu::PipelineLayout {
    let groups: Vec<_> = groups.iter().map(|g| Some(*g)).collect();
    dev.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor { label: None, bind_group_layouts: &groups, immediate_size: 0 })
}

pub fn compute(dev: &wgpu::Device, name: &str, entry: &str, groups: &[&wgpu::BindGroupLayout]) -> wgpu::ComputePipeline {
    dev.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
        label: Some(name),
        layout: Some(&pipe_layout(dev, groups)),
        module: &module(dev, name),
        entry_point: Some(entry),
        compilation_options: Default::default(),
        cache: None,
    })
}

pub fn texture(dev: &wgpu::Device, label: &str, w: u32, h: u32, format: F, usage: wgpu::TextureUsages) -> wgpu::Texture {
    dev.create_texture(&wgpu::TextureDescriptor {
        label: Some(label),
        size: wgpu::Extent3d { width: w.max(1), height: h.max(1), depth_or_array_layers: 1 },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format,
        usage,
        view_formats: &[],
    })
}

/// Storage-and-sampled render-size texture, as a view.
pub fn target(dev: &wgpu::Device, label: &str, w: u32, h: u32) -> wgpu::TextureView {
    let u = wgpu::TextureUsages::STORAGE_BINDING | wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::RENDER_ATTACHMENT;
    texture(dev, label, w, h, HDR, u).create_view(&Default::default())
}

pub fn buffer(dev: &wgpu::Device, label: &str, size: u64, usage: wgpu::BufferUsages) -> wgpu::Buffer {
    dev.create_buffer(&wgpu::BufferDescriptor { label: Some(label), size: size.max(16), usage: usage | wgpu::BufferUsages::COPY_DST, mapped_at_creation: false })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_shader_validates() {
        let mut failures = vec![];
        for name in NAMES {
            // Fragments that only make sense when included.
            if matches!(*name, "common" | "sky" | "scene") {
                continue;
            }
            let src = expand(name);
            let checked = naga::front::wgsl::parse_str(&src).map_err(|e| e.emit_to_string(&src)).and_then(|m| {
                naga::valid::Validator::new(naga::valid::ValidationFlags::all(), naga::valid::Capabilities::all())
                    .validate(&m)
                    .map_err(|e| e.emit_to_string(&src))
            });
            if let Err(e) = checked {
                failures.push(format!("{name}: {e}"));
            }
        }
        assert!(failures.is_empty(), "{}", failures.join("\n"));
    }
}
