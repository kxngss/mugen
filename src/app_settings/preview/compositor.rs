//! Draws the board of the settings' preview: the second canvas into a picture of its own, and that
//! picture where the settings keeps a place for it. What opens or closes its window comes over it.

use super::Stage;
use crate::app::window_effects::Glass;
use crate::canvas::Canvas;
use rune::compose::{CacheTrim, Compositor, DeviceKey, Frame};
use rune::render::{CLIP_WGSL, EffectSite, Offscreen, Renderer};
use rune::wgpu::{self, BufferUsages, TextureFormat, TextureUsages};
use rune::{Pixels, Runtime};
use std::sync::mpsc::{self, Receiver, TryRecvError};

/// The places in the settings: the window, and what is over all of the board.
pub const WINDOW: u32 = 0x5e77_0001;
pub const OVER: u32 = 0x5e77_0002;

const SHADER: &str = include_str!("compositor.wgsl");
/// Five times four numbers: the place, its clip, how that fades, and the target with what it wants.
const LOOK: usize = 5 * 4;

/// A version as an effect's data can carry it. Any two that follow each other differ.
pub fn told(version: u64) -> f32 {
    (version % (1 << 24)) as f32
}

/// The format of the pictures. In the window's own, everything Rune has compiled for the window draws
/// them too; in another it would compile all of it once more, for most of a second.
fn format(window: TextureFormat) -> TextureFormat {
    match window {
        TextureFormat::Bgra8Unorm => window,
        _ => TextureFormat::Rgba8Unorm,
    }
}

/// Bytes read from a picture, as red, green, blue and alpha.
fn rgba(mut bytes: Vec<u8>, format: TextureFormat) -> Vec<u8> {
    if format == TextureFormat::Bgra8Unorm {
        for pixel in bytes.chunks_exact_mut(4) {
            pixel.swap(0, 2);
        }
    }
    bytes
}

#[derive(Default)]
pub struct Easel {
    gpu: Option<Gpu>,
    layer: Option<(DeviceKey, Laying)>,
    /// Whether something was still missing in the last frame.
    late: bool,
}

/// What lays the pictures in the settings. It is made once, beside the window's first frames, so that
/// opening the settings does not wait for it.
enum Laying {
    Coming(Receiver<Layer>),
    Here(Layer),
}

/// The pictures, while there is a place for them.
struct Gpu {
    key: DeviceKey,
    format: TextureFormat,
    window: Picture,
    over: Picture,
    glass: Glass,
}

struct Layer {
    layout: wgpu::BindGroupLayout,
    sampler: wgpu::Sampler,
    pipelines: Vec<(TextureFormat, wgpu::RenderPipeline)>,
}

/// What a runtime was last drawn into.
struct Picture {
    renderer: Renderer,
    target: Option<Offscreen>,
    /// Which of its pictures it holds, if that is finished.
    version: Option<u64>,
}

impl Picture {
    fn new(device: &wgpu::Device, format: TextureFormat) -> Self {
        Self {
            renderer: Renderer::new(device, format),
            target: None,
            version: None,
        }
    }

    /// Makes room for a picture of this many pixels.
    fn sized(&mut self, device: &wgpu::Device, [width, height]: [u32; 2]) {
        let fits = |target: &Offscreen| (target.width, target.height) == (width, height);
        if self.target.as_ref().is_some_and(fits) {
            return;
        }
        let texture = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("preview"),
            size: wgpu::Extent3d {
                width,
                height,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: self.renderer.format(),
            usage: TextureUsages::RENDER_ATTACHMENT
                | TextureUsages::TEXTURE_BINDING
                | TextureUsages::COPY_SRC,
            view_formats: &[],
        });
        self.target = Some(Offscreen::from_texture(texture));
        self.version = None;
    }
}

/// The pixels a runtime takes.
fn pixels<S>(runtime: &Runtime<S>) -> [u32; 2] {
    let scale = runtime.env().scale;
    let (w, h) = runtime.viewport();
    [w, h].map(|v| (v * scale).round().max(1.0) as u32)
}

impl Layer {
    fn new(device: &wgpu::Device, formats: [TextureFormat; 2]) -> Self {
        wgpu::register_wgsl_compiler();
        let entry = |binding, visibility, ty| wgpu::BindGroupLayoutEntry {
            binding,
            visibility,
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
        let seen = wgpu::ShaderStages::FRAGMENT;
        let mut layer = Self {
            layout: device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
                label: Some("preview"),
                entries: &[
                    entry(0, wgpu::ShaderStages::VERTEX_FRAGMENT, look),
                    entry(1, seen, picture),
                    entry(2, seen, sampler),
                ],
            }),
            sampler: device.create_sampler(&wgpu::SamplerDescriptor {
                mag_filter: wgpu::FilterMode::Linear,
                min_filter: wgpu::FilterMode::Linear,
                ..Default::default()
            }),
            pipelines: Vec::new(),
        };
        for format in formats {
            layer.pipeline(device, format);
        }
        layer
    }

    /// Gets ready to draw into a target of this format.
    fn pipeline(&mut self, device: &wgpu::Device, format: TextureFormat) {
        if self.pipelines.iter().any(|(had, _)| *had == format) {
            return;
        }
        let module = &device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("preview"),
            source: wgpu::ShaderSource::Wgsl(format!("{CLIP_WGSL}\n{SHADER}").into()),
        });
        let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("preview"),
            bind_group_layouts: &[Some(&self.layout)],
            immediate_size: 0,
        });
        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("preview"),
            layout: Some(&layout),
            vertex: wgpu::VertexState {
                module,
                entry_point: Some("easel_vs"),
                compilation_options: Default::default(),
                buffers: &[],
            },
            fragment: Some(wgpu::FragmentState {
                module,
                entry_point: Some("easel_fs"),
                compilation_options: Default::default(),
                targets: &[Some(wgpu::ColorTargetState {
                    format,
                    blend: Some(wgpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING),
                    write_mask: wgpu::ColorWrites::ALL,
                })],
            }),
            primitive: wgpu::PrimitiveState {
                topology: wgpu::PrimitiveTopology::TriangleStrip,
                ..Default::default()
            },
            depth_stencil: None,
            multisample: Default::default(),
            multiview_mask: None,
            cache: None,
        });
        self.pipelines.push((format, pipeline));
    }

    /// Lays a picture where the settings has room for it.
    fn lay(
        &mut self,
        gpu: &Gpu,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        pass: &mut wgpu::RenderPass<'_>,
        site: &EffectSite<'_>,
    ) {
        self.pipeline(device, site.format);
        let picture = match site.mark {
            WINDOW => &gpu.window,
            OVER => &gpu.over,
            _ => return,
        };
        let Some(target) = &picture.target else {
            return;
        };
        let one = site.instance;
        let encoded = if site.srgb_blend { 1.0 } else { 0.0 };
        let [w, h] = site.size.map(|v| v as f32);
        let look: [[f32; 4]; LOOK / 4] = [
            one.rect,
            one.clip,
            one.fade.map(f32::from_bits),
            [site.origin[0], site.origin[1], w, h],
            [encoded, 0.0, 0.0, 0.0],
        ];
        let bytes: Vec<u8> = look
            .iter()
            .flatten()
            .flat_map(|v| v.to_le_bytes())
            .collect();
        // One for each place: the target takes in all of them at once.
        let buffer = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("preview"),
            size: 4 * LOOK as u64,
            usage: BufferUsages::UNIFORM | BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        queue.write_buffer(&buffer, 0, &bytes);
        let entry = |binding, resource| wgpu::BindGroupEntry { binding, resource };
        let reads = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("preview"),
            layout: &self.layout,
            entries: &[
                entry(0, buffer.as_entire_binding()),
                entry(1, wgpu::BindingResource::TextureView(&target.view)),
                entry(2, wgpu::BindingResource::Sampler(&self.sampler)),
            ],
        });
        let Some((_, pipeline)) = self.pipelines.iter().find(|(had, _)| *had == site.format) else {
            return;
        };
        pass.set_pipeline(pipeline);
        pass.set_bind_group(0, &reads, &[]);
        pass.draw(0..4, 0..1);
    }
}

impl Gpu {
    fn new(device: &wgpu::Device, key: DeviceKey, format: TextureFormat) -> Self {
        Self {
            key,
            format,
            window: Picture::new(device, format),
            over: Picture::new(device, format),
            glass: Glass::default(),
        }
    }

    /// Brings the pictures up to date. `now` waits for shaders, which otherwise come when they are
    /// ready. Whether something is still missing.
    fn paint(
        &mut self,
        stage: &mut Stage,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        now: bool,
    ) -> bool {
        let (mut late, format) = (false, self.format);
        let [window, over] = stage.drawn;
        if std::mem::take(&mut stage.renewed) {
            // What the renderer keeps of a board, such as its letters, is not for another one.
            self.window = Picture::new(device, format);
        }
        if let Some(guest) = &mut stage.guest {
            let size = pixels(guest);
            let Picture {
                renderer, version, ..
            } = &mut self.window;
            renderer.set_sync_element_shaders(now || stage.wanted);
            if stage.wanted {
                // The opening and the closing play with a picture of it.
                let [w, h] = size;
                let target = Offscreen::with_format(device, w, h, format);
                renderer.render_runtime_to_offscreen(device, queue, &target, guest);
                stage.picture = Some(Pixels::from_rgba(w, h, rgba(target.read(device), format)));
                stage.wanted = false;
                *version = None;
                late = true;
            }
            self.window.sized(device, size);
            let Picture {
                renderer,
                target: Some(target),
                version,
            } = &mut self.window
            else {
                return late;
            };
            if *version != Some(window) {
                renderer.render_runtime_to_offscreen(device, queue, target, guest);
                let waits = renderer.element_shaders_pending();
                *version = (!waits).then_some(window);
                late |= waits;
            }
        }
        if let Some(layer) = stage.intro.as_mut().filter(|_| stage.effect.is_some()) {
            self.over.sized(device, pixels(layer));
            let Picture {
                renderer,
                target: Some(target),
                version,
            } = &mut self.over
            else {
                return late;
            };
            if *version != Some(over) {
                renderer.set_sync_element_shaders(true);
                renderer.upload_images(device, queue, &mut layer.core_mut().images);
                let mut encoder = device.create_command_encoder(&Default::default());
                self.glass.render(&mut Frame {
                    device,
                    queue,
                    encoder: &mut encoder,
                    target: &target.view,
                    format,
                    size: (target.width, target.height),
                    dt: 0.0,
                    update_ms: 0.0,
                    rt: layer,
                    ui: renderer,
                });
                renderer.submit(queue, encoder);
                *version = Some(over);
            }
        }
        late
    }
}

impl Easel {
    /// Sees to it that the pictures can be laid. Whether they can by now; `wait` waits for it.
    fn prepare(&mut self, f: &Frame<'_, Canvas>, wait: bool) -> bool {
        let key = f.ui.device_key();
        // It is drawn into the window, and into a layer of it while the settings comes or goes.
        let formats = [f.format, f.ui.layer_format()];
        if self.layer.as_ref().is_none_or(|(had, _)| *had != key) {
            let laying = match f.gpu_handle() {
                Some(gpu) => {
                    let (send, coming) = mpsc::channel();
                    std::thread::spawn(move || {
                        gpu.with(|device, _| {
                            // Nobody waits for it any more once the window has gone.
                            let _ = send.send(Layer::new(device, formats));
                        });
                    });
                    Laying::Coming(coming)
                }
                None => Laying::Here(Layer::new(f.device, formats)),
            };
            self.layer = Some((key, laying));
        }
        let Some((_, laying)) = &mut self.layer else {
            return false;
        };
        if let Laying::Coming(coming) = laying {
            let come = if wait {
                coming.recv().map_err(|_| TryRecvError::Disconnected)
            } else {
                coming.try_recv()
            };
            *laying = Laying::Here(match come {
                Ok(layer) => layer,
                Err(TryRecvError::Empty) => return false,
                // The worker did not manage.
                Err(TryRecvError::Disconnected) => Layer::new(f.device, formats),
            });
        }
        true
    }
}

impl Compositor<Canvas> for Easel {
    fn render(&mut self, f: &mut Frame<'_, Canvas>) {
        let now = f.ui.layers.sync_element_shaders;
        let open = f.rt.state.app_settings.is_some() || f.rt.state.app_shell.leaving.is_some();
        let ready = self.prepare(f, now && open);
        let c = &mut f.rt.state;
        let dialog = c.app_settings.as_mut().or(c.app_shell.leaving.as_mut());
        let Some(stage) = dialog.map(|dialog| &mut dialog.stage) else {
            // The pictures are not worth keeping while the settings are closed.
            self.gpu = None;
            f.draw_ui();
            return;
        };
        let (device, queue, key) = (f.device, f.queue, f.ui.device_key());
        let format = format(f.format);
        let fits = |gpu: &Gpu| (gpu.key, gpu.format) == (key, format);
        if !self.gpu.as_ref().is_some_and(fits) {
            self.gpu = Some(Gpu::new(device, key, format));
        }
        let Some(gpu) = &mut self.gpu else { return };
        let late = gpu.paint(stage, device, queue, now) || !ready;
        let was_late = std::mem::replace(&mut self.late, late);
        if late {
            f.request_redraw();
        } else if !was_late {
            // Another picture comes with another version, which its place carries.
            f.effects_unchanged();
        }
        let clear = f.rt.clear_color();
        f.prepare_ui();
        f.ui.draw_with(f.encoder, f.target, clear, &mut |pass, site| {
            if let Some((_, Laying::Here(layer))) = &mut self.layer {
                layer.lay(gpu, device, queue, pass, site);
            }
        });
    }

    /// Everything it draws is where the settings keeps a place for it.
    fn draws_own(&self) -> bool {
        false
    }

    fn partial_frames(&self) -> bool {
        true
    }

    fn release_gpu(&mut self) {
        (self.gpu, self.layer) = (None, None);
    }

    fn trim_caches(&mut self, trim: CacheTrim) -> bool {
        matches!(trim, CacheTrim::MemoryWarning { all: true }) && self.gpu.take().is_some()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_picture_keeps_its_colours_in_either_order() {
        let [bgra, plain] = [TextureFormat::Bgra8Unorm, TextureFormat::Rgba8Unorm];
        assert_eq!(
            rgba(vec![3, 2, 1, 4, 7, 6, 5, 8], bgra),
            [1, 2, 3, 4, 5, 6, 7, 8]
        );
        assert_eq!(rgba(vec![1, 2, 3, 4], plain), [1, 2, 3, 4]);
        // A window of another depth still gets pictures that can be read back as bytes.
        assert_eq!(format(TextureFormat::Rgba16Float), plain);
        assert_eq!(format(bgra), bgra);
    }
}
