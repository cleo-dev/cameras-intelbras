//! Desenho dos quadros NV12 na GPU, dentro do passe de render do egui.

use std::collections::HashMap;
use std::sync::Arc;

use eframe::egui_wgpu::{self, CallbackTrait, wgpu};
use video::Nv12Frame;

use crate::config::ImageAdjust;
use crate::zoom::Zoom;

/// Identifica as texturas de um stream (canal + principal/extra).
pub type TileKey = (u32, u8);

#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
struct Params {
    uv_offset: [f32; 2],
    uv_scale: [f32; 2],
    tex_size: [f32; 2],
    brightness: f32,
    contrast: f32,
    saturation: f32,
    sharpness: f32,
    full_range: f32,
    bt709: f32,
    srgb_out: f32,
    _pad: [f32; 3],
}

struct TileGpu {
    size: (u32, u32),
    y: wgpu::Texture,
    uv: wgpu::Texture,
    params: wgpu::Buffer,
    bind_group: wgpu::BindGroup,
    seq: u64,
}

pub struct VideoRenderer {
    pipeline: wgpu::RenderPipeline,
    layout: wgpu::BindGroupLayout,
    sampler: wgpu::Sampler,
    srgb_out: bool,
    tiles: HashMap<TileKey, TileGpu>,
}

/// Registra o renderer nos recursos de callback do egui-wgpu. Chamar uma vez na criação do app.
pub fn install(rs: &egui_wgpu::RenderState) {
    let device = &rs.device;
    let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some("nv12"),
        source: wgpu::ShaderSource::Wgsl(include_str!("nv12.wgsl").into()),
    });
    let tex_entry = |binding| wgpu::BindGroupLayoutEntry {
        binding,
        visibility: wgpu::ShaderStages::FRAGMENT,
        ty: wgpu::BindingType::Texture {
            multisampled: false,
            sample_type: wgpu::TextureSampleType::Float { filterable: true },
            view_dimension: wgpu::TextureViewDimension::D2,
        },
        count: None,
    };
    let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: Some("nv12_layout"),
        entries: &[
            tex_entry(0),
            tex_entry(1),
            wgpu::BindGroupLayoutEntry {
                binding: 2,
                visibility: wgpu::ShaderStages::FRAGMENT,
                ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                count: None,
            },
            wgpu::BindGroupLayoutEntry {
                binding: 3,
                visibility: wgpu::ShaderStages::VERTEX | wgpu::ShaderStages::FRAGMENT,
                ty: wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Uniform,
                    has_dynamic_offset: false,
                    min_binding_size: None,
                },
                count: None,
            },
        ],
    });
    let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
        label: Some("nv12_pipeline_layout"),
        bind_group_layouts: &[Some(&layout)],
        immediate_size: 0,
    });
    let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some("nv12_pipeline"),
        layout: Some(&pipeline_layout),
        vertex: wgpu::VertexState {
            module: &module,
            entry_point: Some("vs_main"),
            buffers: &[],
            compilation_options: Default::default(),
        },
        primitive: wgpu::PrimitiveState::default(),
        depth_stencil: None,
        multisample: wgpu::MultisampleState::default(),
        fragment: Some(wgpu::FragmentState {
            module: &module,
            entry_point: Some("fs_main"),
            targets: &[Some(wgpu::ColorTargetState {
                format: rs.target_format,
                blend: None,
                write_mask: wgpu::ColorWrites::ALL,
            })],
            compilation_options: Default::default(),
        }),
        multiview_mask: None,
        cache: None,
    });
    let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
        label: Some("nv12_sampler"),
        address_mode_u: wgpu::AddressMode::ClampToEdge,
        address_mode_v: wgpu::AddressMode::ClampToEdge,
        mag_filter: wgpu::FilterMode::Linear,
        min_filter: wgpu::FilterMode::Linear,
        ..Default::default()
    });
    rs.renderer
        .write()
        .callback_resources
        .insert(VideoRenderer {
            pipeline,
            layout,
            sampler,
            srgb_out: rs.target_format.is_srgb(),
            tiles: HashMap::new(),
        });
}

impl VideoRenderer {
    fn tile(&mut self, device: &wgpu::Device, key: TileKey, w: u32, h: u32) -> &mut TileGpu {
        let fresh = self.tiles.get(&key).is_none_or(|t| t.size != (w, h));
        if fresh {
            let tex = |label, width, height, format| {
                device.create_texture(&wgpu::TextureDescriptor {
                    label: Some(label),
                    size: wgpu::Extent3d {
                        width,
                        height,
                        depth_or_array_layers: 1,
                    },
                    mip_level_count: 1,
                    sample_count: 1,
                    dimension: wgpu::TextureDimension::D2,
                    format,
                    usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
                    view_formats: &[],
                })
            };
            let y = tex("y", w, h, wgpu::TextureFormat::R8Unorm);
            let uv = tex(
                "uv",
                w.div_ceil(2),
                h.div_ceil(2),
                wgpu::TextureFormat::Rg8Unorm,
            );
            let params = device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("nv12_params"),
                size: std::mem::size_of::<Params>() as u64,
                usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            });
            let yv = y.create_view(&Default::default());
            let uvv = uv.create_view(&Default::default());
            let bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("nv12_bind_group"),
                layout: &self.layout,
                entries: &[
                    wgpu::BindGroupEntry {
                        binding: 0,
                        resource: wgpu::BindingResource::TextureView(&yv),
                    },
                    wgpu::BindGroupEntry {
                        binding: 1,
                        resource: wgpu::BindingResource::TextureView(&uvv),
                    },
                    wgpu::BindGroupEntry {
                        binding: 2,
                        resource: wgpu::BindingResource::Sampler(&self.sampler),
                    },
                    wgpu::BindGroupEntry {
                        binding: 3,
                        resource: params.as_entire_binding(),
                    },
                ],
            });
            self.tiles.insert(
                key,
                TileGpu {
                    size: (w, h),
                    y,
                    uv,
                    params,
                    bind_group,
                    seq: 0,
                },
            );
        }
        self.tiles.get_mut(&key).expect("tile criado acima")
    }
}

/// Callback de uma célula: envia o quadro (se for novo) e desenha.
pub struct VideoCallback {
    pub key: TileKey,
    pub frame: Arc<Nv12Frame>,
    pub zoom: Zoom,
    pub adjust: ImageAdjust,
}

impl CallbackTrait for VideoCallback {
    fn prepare(
        &self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        _screen: &egui_wgpu::ScreenDescriptor,
        _encoder: &mut wgpu::CommandEncoder,
        resources: &mut egui_wgpu::CallbackResources,
    ) -> Vec<wgpu::CommandBuffer> {
        let Some(r) = resources.get_mut::<VideoRenderer>() else {
            return Vec::new();
        };
        let srgb_out = r.srgb_out;
        let f = &self.frame;
        let tile = r.tile(device, self.key, f.width, f.height);
        if tile.seq != f.seq {
            let write = |texture: &wgpu::Texture, data: &[u8], bpr: u32, w: u32, h: u32| {
                queue.write_texture(
                    wgpu::TexelCopyTextureInfo {
                        texture,
                        mip_level: 0,
                        origin: wgpu::Origin3d::ZERO,
                        aspect: wgpu::TextureAspect::All,
                    },
                    data,
                    wgpu::TexelCopyBufferLayout {
                        offset: 0,
                        bytes_per_row: Some(bpr),
                        rows_per_image: Some(h),
                    },
                    wgpu::Extent3d {
                        width: w,
                        height: h,
                        depth_or_array_layers: 1,
                    },
                );
            };
            let (cw, ch) = (f.chroma_width(), f.chroma_height());
            write(&tile.y, &f.y, f.width, f.width, f.height);
            write(&tile.uv, &f.uv, cw * 2, cw, ch);
            tile.seq = f.seq;
        }
        let e = self.zoom.extent();
        let a = self.adjust;
        let params = Params {
            uv_offset: self.zoom.offset,
            uv_scale: [e, e],
            tex_size: [f.width as f32, f.height as f32],
            brightness: a.brightness,
            contrast: a.contrast,
            saturation: a.saturation,
            sharpness: a.sharpness,
            full_range: f.full_range as u8 as f32,
            bt709: f.bt709 as u8 as f32,
            srgb_out: srgb_out as u8 as f32,
            _pad: [0.0; 3],
        };
        queue.write_buffer(&tile.params, 0, bytemuck::bytes_of(&params));
        Vec::new()
    }

    fn paint(
        &self,
        _info: eframe::egui::PaintCallbackInfo,
        pass: &mut wgpu::RenderPass<'static>,
        resources: &egui_wgpu::CallbackResources,
    ) {
        let Some(r) = resources.get::<VideoRenderer>() else {
            return;
        };
        let Some(tile) = r.tiles.get(&self.key) else {
            return;
        };
        pass.set_pipeline(&r.pipeline);
        pass.set_bind_group(0, &tile.bind_group, &[]);
        pass.draw(0..3, 0..1);
    }
}
