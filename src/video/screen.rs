//! Shows the video's frames with a shader of its own. Each frame is three planes of bytes
//! (yuv420p: 1.5 bytes a pixel, against 4 in RGBA); they go into three textures that stay the
//! same for the whole video, and the GPU turns them into colors (`yuv.wgsl`). A frame is sent
//! to the GPU once, however often the screen is drawn while it shows.

use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

use iced::advanced::mouse;
use iced::wgpu;
use iced::widget::shader::{self, Viewport};
use iced::{Element, Fill, Rectangle};

use super::decoder::{HEIGHT, WIDTH};
use crate::Message;

/// The video's shape: the decoder pads every picture to it.
const ASPECT: f32 = WIDTH as f32 / HEIGHT as f32;

/// One frame's planes, in the order ffmpeg writes them: luma, blue difference, red difference.
#[derive(Clone)]
pub struct Picture {
    /// Tells this frame from the one already on the GPU.
    serial: u64,
    planes: Arc<Vec<u8>>,
}

impl Picture {
    pub fn new(planes: Vec<u8>) -> Self {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        Self {
            serial: NEXT.fetch_add(1, Ordering::Relaxed),
            planes: Arc::new(planes),
        }
    }

    /// The bytes of each plane with its width and height.
    pub(super) fn planes(&self) -> [(&[u8], u32, u32); 3] {
        let luma = (WIDTH * HEIGHT) as usize;
        let chroma = luma / 4;
        let (y, rest) = self.planes.split_at(luma.min(self.planes.len()));
        let (u, v) = rest.split_at(chroma.min(rest.len()));
        [
            (y, WIDTH, HEIGHT),
            (u, WIDTH / 2, HEIGHT / 2),
            (v, WIDTH / 2, HEIGHT / 2),
        ]
    }
}

impl std::fmt::Debug for Picture {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Picture({})", self.serial)
    }
}

/// The picture as large as fits, keeping its shape.
pub fn view<'a>(picture: &Picture) -> Element<'a, Message> {
    iced::widget::shader(Screen {
        picture: picture.clone(),
    })
    .width(Fill)
    .height(Fill)
    .into()
}

struct Screen {
    picture: Picture,
}

impl shader::Program<Message> for Screen {
    type State = ();
    type Primitive = Primitive;

    fn draw(&self, _state: &(), _cursor: mouse::Cursor, _bounds: Rectangle) -> Primitive {
        Primitive {
            picture: self.picture.clone(),
        }
    }
}

#[derive(Debug)]
pub struct Primitive {
    picture: Picture,
}

impl shader::Primitive for Primitive {
    type Pipeline = Pipeline;

    fn prepare(
        &self,
        pipeline: &mut Pipeline,
        _device: &wgpu::Device,
        queue: &wgpu::Queue,
        bounds: &Rectangle,
        _viewport: &Viewport,
    ) {
        pipeline.upload(queue, &self.picture);
        pipeline.fit(queue, bounds.width / bounds.height);
    }

    fn draw(&self, pipeline: &Pipeline, render_pass: &mut wgpu::RenderPass<'_>) -> bool {
        render_pass.set_pipeline(&pipeline.render);
        render_pass.set_bind_group(0, &pipeline.bindings, &[]);
        render_pass.draw(0..4, 0..1);
        true
    }
}

/// What stays on the GPU between frames: the shader, the three textures and the fit.
pub struct Pipeline {
    render: wgpu::RenderPipeline,
    bindings: wgpu::BindGroup,
    planes: [wgpu::Texture; 3],
    fit: wgpu::Buffer,
    /// Whether the screen stores sRGB, so the shader writes linear colors.
    linear: bool,
    /// The frame in the textures.
    uploaded: Option<u64>,
}

impl Pipeline {
    /// Sends `picture` to the textures, unless it is there already.
    fn upload(&mut self, queue: &wgpu::Queue, picture: &Picture) {
        if self.uploaded == Some(picture.serial) {
            return;
        }
        for (texture, (bytes, width, height)) in self.planes.iter().zip(picture.planes()) {
            if bytes.len() < (width * height) as usize {
                return;
            }
            queue.write_texture(
                texture.as_image_copy(),
                bytes,
                wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(width),
                    rows_per_image: Some(height),
                },
                wgpu::Extent3d {
                    width,
                    height,
                    depth_or_array_layers: 1,
                },
            );
        }
        self.uploaded = Some(picture.serial);
    }

    /// Fits the picture in a widget `aspect` times as wide as it is high.
    fn fit(&self, queue: &wgpu::Queue, aspect: f32) {
        let (across, down) = fit_scale(aspect);
        let linear = if self.linear { 1.0 } else { 0.0 };
        let bytes: Vec<u8> = [across, down, linear, 0.0_f32]
            .iter()
            .flat_map(|value| value.to_le_bytes())
            .collect();
        queue.write_buffer(&self.fit, 0, &bytes);
    }
}

/// How much of a widget `aspect` times as wide as high a 16:9 picture covers, across and
/// down, shown whole.
fn fit_scale(aspect: f32) -> (f32, f32) {
    if !aspect.is_finite() || aspect <= 0.0 {
        (1.0, 1.0)
    } else if aspect > ASPECT {
        (ASPECT / aspect, 1.0)
    } else {
        (1.0, aspect / ASPECT)
    }
}

impl shader::Pipeline for Pipeline {
    fn new(device: &wgpu::Device, _queue: &wgpu::Queue, format: wgpu::TextureFormat) -> Self {
        let plane = |label, width, height| {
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
                format: wgpu::TextureFormat::R8Unorm,
                usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
                view_formats: &[],
            })
        };
        let planes = [
            plane("encore video luma", WIDTH, HEIGHT),
            plane("encore video blue", WIDTH / 2, HEIGHT / 2),
            plane("encore video red", WIDTH / 2, HEIGHT / 2),
        ];
        let fit = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("encore video fit"),
            size: 16,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("encore video sampler"),
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            ..Default::default()
        });

        let texture_entry = |binding| wgpu::BindGroupLayoutEntry {
            binding,
            visibility: wgpu::ShaderStages::FRAGMENT,
            ty: wgpu::BindingType::Texture {
                sample_type: wgpu::TextureSampleType::Float { filterable: true },
                view_dimension: wgpu::TextureViewDimension::D2,
                multisampled: false,
            },
            count: None,
        };
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("encore video bindings"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                    count: None,
                },
                texture_entry(2),
                texture_entry(3),
                texture_entry(4),
            ],
        });
        let views = planes
            .each_ref()
            .map(|plane| plane.create_view(&wgpu::TextureViewDescriptor::default()));
        let bindings = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("encore video bindings"),
            layout: &layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: fit.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::Sampler(&sampler),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: wgpu::BindingResource::TextureView(&views[0]),
                },
                wgpu::BindGroupEntry {
                    binding: 3,
                    resource: wgpu::BindingResource::TextureView(&views[1]),
                },
                wgpu::BindGroupEntry {
                    binding: 4,
                    resource: wgpu::BindingResource::TextureView(&views[2]),
                },
            ],
        });

        let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("encore video shader"),
            source: wgpu::ShaderSource::Wgsl(include_str!("yuv.wgsl").into()),
        });
        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("encore video layout"),
            bind_group_layouts: &[&layout],
            push_constant_ranges: &[],
        });
        let render = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("encore video pipeline"),
            layout: Some(&pipeline_layout),
            vertex: wgpu::VertexState {
                module: &module,
                entry_point: Some("vs_main"),
                compilation_options: wgpu::PipelineCompilationOptions::default(),
                buffers: &[],
            },
            primitive: wgpu::PrimitiveState {
                topology: wgpu::PrimitiveTopology::TriangleStrip,
                ..Default::default()
            },
            depth_stencil: None,
            multisample: wgpu::MultisampleState::default(),
            fragment: Some(wgpu::FragmentState {
                module: &module,
                entry_point: Some("fs_main"),
                compilation_options: wgpu::PipelineCompilationOptions::default(),
                targets: &[Some(wgpu::ColorTargetState {
                    format,
                    blend: None,
                    write_mask: wgpu::ColorWrites::ALL,
                })],
            }),
            multiview: None,
            cache: None,
        });

        Self {
            render,
            bindings,
            planes,
            fit,
            linear: format.is_srgb(),
            uploaded: None,
        }
    }
}

#[cfg(test)]
mod tests;
