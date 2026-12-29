//! Draws what opens and closes the window over the layer. The shards go into a picture of their own
//! first, with depth and smooth edges, which is then laid over their shadow.

use super::Intro;
use super::paper::OUTLINE;
use super::shards::{COUNT, Vertex};
use super::{chrome, liquify, silk};
use crate::interface::theme::Theme;
use rune::compose::{CacheTrim, Compositor, DeviceKey, Frame};
use rune::wgpu::{self, BufferUsages, TextureFormat, TextureUsages};
use rune::{Color, Pixels};

const SAMPLES: u32 = 4;
const DEPTH: TextureFormat = TextureFormat::Depth32Float;
const PICTURE: TextureFormat = TextureFormat::Rgba8Unorm;
/// The look of the shards: three colours' worth of numbers, and the outline, two points in each four.
const SHARDS: usize = 12 + OUTLINE.next_multiple_of(2) * 2;
/// Room for the longest look, the liquid's: a cloth's is the same without the drops.
const LOOK: usize = liquify::LOOK + 4 + liquify::ROOM;
const _: () = assert!(LOOK >= SHARDS && LOOK >= silk::LOOK + 4 && LOOK >= chrome::LOOK);
const STRIDE: u64 = size_of::<Vertex>() as u64;

#[derive(Default)]
pub struct Glass {
    gpu: Option<Gpu>,
    /// Whether metal flows or shards are in the air: they move even when nothing else on the layer does.
    flying: bool,
}

/// Everything made on one device.
struct Gpu {
    key: DeviceKey,
    format: TextureFormat,
    shard: wgpu::RenderPipeline,
    lay: wgpu::RenderPipeline,
    silk: wgpu::RenderPipeline,
    liquify: wgpu::RenderPipeline,
    chrome: wgpu::RenderPipeline,
    corners: wgpu::Buffer,
    look: wgpu::Buffer,
    sampler: wgpu::Sampler,
    canvas: Option<Canvas>,
    metal: Option<Metal>,
}

/// What the metal reads, and which pictures those are: the act, and whether the window's is there.
struct Metal {
    of: (u32, bool),
    reads: wgpu::BindGroup,
}

/// What depends on the layer's size and on the picture of the interface.
struct Canvas {
    size: (u32, u32),
    /// Which picture it holds.
    act: u32,
    smooth: wgpu::TextureView,
    depth: wgpu::TextureView,
    flat: wgpu::TextureView,
    shard: wgpu::BindGroup,
    lay: wgpu::BindGroup,
    silk: wgpu::BindGroup,
    liquify: wgpu::BindGroup,
}

fn bytes(values: impl IntoIterator<Item = f32>) -> Vec<u8> {
    values.into_iter().flat_map(f32::to_le_bytes).collect()
}

fn encoded(color: Color) -> [f32; 4] {
    let hex = u32::from_str_radix(&color.hex()[1..7], 16).unwrap_or(0);
    let part = |shift: u32| ((hex >> shift) & 255) as f32 / 255.0;
    [part(16), part(8), part(0), 1.0]
}

/// What a pipeline reads: the look, a picture, a sampler and the picture of the desktop, or only the
/// first `count` of them. Rune's DirectX 12 backend does not work layouts out of the shader.
fn reads(device: &wgpu::Device, count: usize) -> wgpu::BindGroupLayout {
    let entry = |binding, ty| wgpu::BindGroupLayoutEntry {
        binding,
        visibility: wgpu::ShaderStages::FRAGMENT,
        ty,
        count: None,
    };
    let look = wgpu::BindingType::Buffer {
        ty: wgpu::BufferBindingType::Uniform,
        has_dynamic_offset: false,
        min_binding_size: None,
    };
    let picture = wgpu::BindingType::Texture {
        sample_type: wgpu::TextureSampleType::Float { filterable: true },
        view_dimension: wgpu::TextureViewDimension::D2,
        multisampled: false,
    };
    let sampler = wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering);
    let entries = [
        entry(0, look),
        entry(1, picture),
        entry(2, sampler),
        entry(3, picture),
    ];
    device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: Some("shards"),
        entries: &entries[..count],
    })
}

fn view(texture: &wgpu::Texture) -> wgpu::TextureView {
    texture.create_view(&Default::default())
}

fn texture(
    device: &wgpu::Device,
    (width, height): (u32, u32),
    samples: u32,
    format: TextureFormat,
    usage: TextureUsages,
) -> wgpu::Texture {
    device.create_texture(&wgpu::TextureDescriptor {
        label: Some("shards"),
        size: wgpu::Extent3d {
            width,
            height,
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: samples,
        dimension: wgpu::TextureDimension::D2,
        format,
        usage,
        view_formats: &[],
    })
}

fn upload(device: &wgpu::Device, queue: &wgpu::Queue, of: &Pixels) -> Option<wgpu::TextureView> {
    of.with_rgba(|width, height, rgba: &[u8]| {
        let usage = TextureUsages::TEXTURE_BINDING | TextureUsages::COPY_DST;
        let picture = texture(device, (width, height), 1, PICTURE, usage);
        queue.write_texture(
            picture.as_image_copy(),
            rgba,
            wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(width * 4),
                rows_per_image: None,
            },
            picture.size(),
        );
        view(&picture)
    })
}

impl Gpu {
    fn new(device: &wgpu::Device, key: DeviceKey, format: TextureFormat) -> Self {
        wgpu::register_wgsl_compiler();
        let source = include_str!("shards.wgsl");
        let source = format!("const OUTLINE: u32 = {OUTLINE}u;\n{source}");
        let module = &device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("shards"),
            source: wgpu::ShaderSource::Wgsl(source.into()),
        });
        let attributes =
            wgpu::vertex_attr_array![0 => Float32x4, 1 => Float32x2, 2 => Float32x3, 3 => Float32];
        let corners = wgpu::VertexBufferLayout {
            array_stride: STRIDE,
            step_mode: wgpu::VertexStepMode::Vertex,
            attributes: &attributes,
        };
        let layout = |count| {
            device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
                label: Some("shards"),
                bind_group_layouts: &[Some(&reads(device, count))],
                immediate_size: 0,
            })
        };
        let shard = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("shards"),
            layout: Some(&layout(3)),
            vertex: wgpu::VertexState {
                module,
                entry_point: Some("shard_vs"),
                compilation_options: Default::default(),
                buffers: &[Some(corners)],
            },
            fragment: Some(wgpu::FragmentState {
                module,
                entry_point: Some("shard_fs"),
                compilation_options: Default::default(),
                targets: &[Some(PICTURE.into())],
            }),
            primitive: Default::default(),
            depth_stencil: Some(wgpu::DepthStencilState {
                format: DEPTH,
                depth_write_enabled: Some(true),
                depth_compare: Some(wgpu::CompareFunction::LessEqual),
                stencil: Default::default(),
                bias: Default::default(),
            }),
            multisample: wgpu::MultisampleState {
                count: SAMPLES,
                ..Default::default()
            },
            multiview_mask: None,
            cache: None,
        });
        let whole = |label, source: String| {
            device.create_shader_module(wgpu::ShaderModuleDescriptor {
                label: Some(label),
                source: wgpu::ShaderSource::Wgsl(source.into()),
            })
        };
        let cloth = &whole("silk", silk::shader());
        let liquid = &whole("liquify", liquify::shader());
        let metal = &whole("chrome", chrome::shader());
        // One triangle over the whole layer, coloured by `by`.
        let over = |label, module, count, by| {
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some(label),
                layout: Some(&layout(count)),
                vertex: wgpu::VertexState {
                    module,
                    entry_point: Some("lay_vs"),
                    compilation_options: Default::default(),
                    buffers: &[],
                },
                fragment: Some(wgpu::FragmentState {
                    module,
                    entry_point: Some(by),
                    compilation_options: Default::default(),
                    targets: &[Some(wgpu::ColorTargetState {
                        format,
                        blend: Some(wgpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING),
                        write_mask: wgpu::ColorWrites::ALL,
                    })],
                }),
                primitive: Default::default(),
                depth_stencil: None,
                multisample: Default::default(),
                multiview_mask: None,
                cache: None,
            })
        };
        let buffer = |size, usage| {
            device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("shards"),
                size,
                usage: usage | BufferUsages::COPY_DST,
                mapped_at_creation: false,
            })
        };
        Self {
            key,
            format,
            shard,
            lay: over("shards over the layer", module, 2, "lay_fs"),
            silk: over("silk", cloth, 3, "silk_fs"),
            liquify: over("liquify", liquid, 3, "liquify_fs"),
            chrome: over("chrome", metal, 4, "chrome_fs"),
            corners: buffer(STRIDE * 3 * COUNT as u64, BufferUsages::VERTEX),
            look: buffer(4 * LOOK as u64, BufferUsages::UNIFORM),
            sampler: device.create_sampler(&wgpu::SamplerDescriptor {
                mag_filter: wgpu::FilterMode::Linear,
                min_filter: wgpu::FilterMode::Linear,
                ..Default::default()
            }),
            canvas: None,
            metal: None,
        }
    }

    /// Binds the look and what else a pipeline reads, in the order of `reads`.
    fn group(
        &self,
        device: &wgpu::Device,
        pipeline: &wgpu::RenderPipeline,
        picture: &wgpu::TextureView,
        more: &[wgpu::BindingResource<'_>],
    ) -> wgpu::BindGroup {
        let first = [
            self.look.as_entire_binding(),
            wgpu::BindingResource::TextureView(picture),
        ];
        let all = first.into_iter().chain(more.iter().cloned());
        let entries: Vec<_> = (0..)
            .zip(all)
            .map(|(binding, resource)| wgpu::BindGroupEntry { binding, resource })
            .collect();
        device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("shards"),
            layout: &pipeline.get_bind_group_layout(0),
            entries: &entries,
        })
    }

    /// Nothing stands in for a picture that is not there: the shader does not look at it then.
    fn metal(
        &self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        act: u32,
        ui: Option<&Pixels>,
        desk: Option<&Pixels>,
    ) -> Metal {
        let none = || {
            let size = (1, 1);
            view(&texture(
                device,
                size,
                1,
                PICTURE,
                TextureUsages::TEXTURE_BINDING,
            ))
        };
        let seen = |of: Option<&Pixels>| of.and_then(|of| upload(device, queue, of));
        let (picture, desk) = (
            seen(ui).unwrap_or_else(none),
            seen(desk).unwrap_or_else(none),
        );
        let more = [
            wgpu::BindingResource::Sampler(&self.sampler),
            wgpu::BindingResource::TextureView(&desk),
        ];
        Metal {
            of: (act, ui.is_some()),
            reads: self.group(device, &self.chrome, &picture, &more),
        }
    }

    fn canvas(
        &self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        size: (u32, u32),
        act: u32,
        ui: &Pixels,
    ) -> Option<Canvas> {
        let picture = upload(device, queue, ui)?;
        let target = TextureUsages::RENDER_ATTACHMENT;
        let sheet = |samples, format, usage| view(&texture(device, size, samples, format, usage));
        let flat = sheet(1, PICTURE, target | TextureUsages::TEXTURE_BINDING);
        let sampler = [wgpu::BindingResource::Sampler(&self.sampler)];
        let group = |pipeline| self.group(device, pipeline, &picture, &sampler);
        Some(Canvas {
            size,
            act,
            smooth: sheet(SAMPLES, PICTURE, target),
            depth: sheet(SAMPLES, DEPTH, target),
            shard: group(&self.shard),
            silk: group(&self.silk),
            liquify: group(&self.liquify),
            lay: self.group(device, &self.lay, &flat, &[]),
            flat,
        })
    }
}

/// Draws a triangle over what is on the layer already.
fn lay_over(f: &mut Frame<'_, Intro>, by: &wgpu::RenderPipeline, reads: &wgpu::BindGroup) {
    let mut pass = f.encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
        label: Some("over the layer"),
        color_attachments: &[Some(wgpu::RenderPassColorAttachment {
            view: f.target,
            depth_slice: None,
            resolve_target: None,
            ops: wgpu::Operations {
                load: wgpu::LoadOp::Load,
                store: wgpu::StoreOp::Store,
            },
        })],
        ..Default::default()
    });
    pass.set_pipeline(by);
    pass.set_bind_group(0, reads, &[]);
    pass.draw(0..3, 0..1);
}

impl Compositor<Intro> for Glass {
    fn render(&mut self, f: &mut Frame<'_, Intro>) {
        f.draw_ui();
        self.flying = f.rt.state.flying();
        let (key, format) = (f.device_key(), f.format);
        if self
            .gpu
            .as_ref()
            .is_none_or(|gpu| gpu.key != key || gpu.format != format)
        {
            self.gpu = Some(Gpu::new(f.device, key, format));
        }
        let Some(gpu) = &mut self.gpu else { return };
        f.rt.state.drawable = true;
        let act = f.rt.state.act;
        let linear = f32::from(u8::from(format.is_srgb()));
        // Pixels in a point.
        let scale = f.size.0 as f32 / f.rt.state.layer.get().0;
        if let Some(mut look) = f.rt.state.metal(scale) {
            let (ui, desk) = (f.rt.state.ui.as_ref(), f.rt.state.desk.as_ref());
            let of = (act, ui.is_some());
            if gpu.metal.as_ref().is_none_or(|metal| metal.of != of) {
                gpu.metal = Some(gpu.metal(f.device, f.queue, act, ui, desk));
            }
            let Some(metal) = &gpu.metal else { return };
            look[15] = linear;
            f.queue.write_buffer(&gpu.look, 0, &bytes(look));
            lay_over(f, &gpu.chrome, &metal.reads);
            f.rt.state.drawn += 1;
            return;
        }
        gpu.metal = None;
        let Some(ui) =
            f.rt.state
                .ui
                .as_ref()
                .filter(|_| f.rt.state.closing.is_some())
        else {
            gpu.canvas = None;
            return;
        };
        if gpu
            .canvas
            .as_ref()
            .is_none_or(|c| (c.size, c.act) != (f.size, act))
        {
            gpu.canvas = gpu.canvas(f.device, f.queue, f.size, act, ui);
        }
        let Some(canvas) = &gpu.canvas else { return };
        let ends = [linear, 0.0, 0.0, 0.0];
        if let Some(cloth) = f.rt.state.cloth(scale) {
            let look = cloth.into_iter().chain(ends);
            f.queue.write_buffer(&gpu.look, 0, &bytes(look));
            lay_over(f, &gpu.silk, &canvas.silk);
            f.rt.state.drawn += 1;
            return;
        }
        if let Some((liquid, drops)) = f.rt.state.liquid(scale) {
            let look = liquid.into_iter().chain(ends).chain(drops);
            f.queue.write_buffer(&gpu.look, 0, &bytes(look));
            lay_over(f, &gpu.liquify, &canvas.liquify);
            f.rt.state.drawn += 1;
            return;
        }
        let Some(corners) = f.rt.state.corners() else {
            return;
        };
        let theme = Theme::default();
        // Only a window that folds has an outline, and needs to know how large a point is.
        let (outline, shadow) = f.rt.state.outline().unwrap_or(([[0.0; 2]; OUTLINE], 0.0));
        let scale = if f.rt.state.paper.is_some() {
            scale
        } else {
            0.0
        };
        let look = [
            encoded(theme.reflection_cool),
            encoded(theme.reflection_warm),
            [f.rt.state.alpha(), linear, scale, shadow],
        ];
        let mut look: Vec<f32> = look
            .into_iter()
            .flatten()
            .chain(outline.into_iter().flatten())
            .collect();
        look.resize(SHARDS, 0.0);
        f.queue.write_buffer(&gpu.look, 0, &bytes(look));
        let count = corners.len() as u32;
        f.queue
            .write_buffer(&gpu.corners, 0, &bytes(corners.into_iter().flatten()));

        let mut pass = f.encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("shards"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: &canvas.smooth,
                depth_slice: None,
                resolve_target: Some(&canvas.flat),
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT),
                    store: wgpu::StoreOp::Discard,
                },
            })],
            depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                view: &canvas.depth,
                depth_ops: Some(wgpu::Operations {
                    load: wgpu::LoadOp::Clear(1.0),
                    store: wgpu::StoreOp::Discard,
                }),
                stencil_ops: None,
            }),
            ..Default::default()
        });
        pass.set_pipeline(&gpu.shard);
        pass.set_bind_group(0, &canvas.shard, &[]);
        pass.set_vertex_buffer(0, gpu.corners.slice(..));
        pass.draw(0..count, 0..1);
        drop(pass);

        lay_over(f, &gpu.lay, &canvas.lay);
        f.rt.state.drawn += 1;
    }

    fn animating(&self) -> bool {
        self.flying
    }

    fn release_gpu(&mut self) {
        self.gpu = None;
    }

    /// The layer is shown once, so nothing is worth keeping when it is gone.
    fn trim_caches(&mut self, trim: CacheTrim) -> bool {
        matches!(
            trim,
            CacheTrim::Rest { all: true } | CacheTrim::MemoryWarning { all: true }
        ) && self.gpu.take().is_some()
    }
}
