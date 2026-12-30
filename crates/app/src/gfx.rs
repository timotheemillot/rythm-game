//! Affichage : un seul envoi à la carte graphique par image.

use fontdue::{Font, FontSettings};
use std::{collections::HashMap, sync::Arc};
use winit::window::Window;

#[derive(Clone, Copy, PartialEq)]
pub struct Color(pub [u8; 4]);

impl Color {
    pub const fn hex(rgb: u32) -> Color {
        Color([(rgb >> 16) as u8, (rgb >> 8) as u8, rgb as u8, 255])
    }
    pub fn alpha(self, a: f32) -> Color {
        let [r, g, b, old] = self.0;
        Color([r, g, b, (old as f32 * a.clamp(0.0, 1.0)) as u8])
    }
    pub fn mix(self, to: Color, k: f32) -> Color {
        Color(std::array::from_fn(|i| (self.0[i] as f32 + (to.0[i] as f32 - self.0[i] as f32) * k.clamp(0.0, 1.0)) as u8))
    }
}

#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
struct Instance {
    rect: [f32; 4],
    uv: [f32; 4],
    top: [u8; 4],
    bottom: [u8; 4],
    shape: [f32; 2],
}

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub enum Face {
    Medium,
    Bold,
    /// Signes de notation musicale, extraits de Bravura.
    Music,
}

#[derive(Clone, Copy, PartialEq)]
pub enum Align {
    Left,
    Center,
    Right,
}

#[derive(Clone, Copy)]
struct Glyph {
    uv: [f32; 4],
    size: [f32; 2],
    offset: [f32; 2],
    advance: f32,
}

const ATLAS: u32 = 2048;

/// Liste des formes de l'image en cours.
pub struct Canvas {
    pub width: f32,
    pub height: f32,
    batch: Vec<Instance>,
    fonts: [Font; 3],
    glyphs: HashMap<(Face, u32, char), Glyph>,
    pixels: Vec<u8>,
    cursor: [u32; 3],
    dirty: bool,
}

impl Canvas {
    fn new() -> Canvas {
        let font = |b: &[u8]| Font::from_bytes(b, FontSettings::default()).expect("police incluse dans le programme");
        Canvas {
            width: 1.0,
            height: 1.0,
            batch: Vec::with_capacity(8192),
            fonts: [
                font(include_bytes!("../assets/Barlow-Medium.ttf")),
                font(include_bytes!("../assets/Barlow-SemiBold.ttf")),
                font(include_bytes!("../assets/RythmGameMusic.otf")),
            ],
            glyphs: HashMap::new(),
            pixels: vec![0; (ATLAS * ATLAS) as usize],
            cursor: [1, 1, 0],
            dirty: true,
        }
    }

    pub fn rect(&mut self, x: f32, y: f32, w: f32, h: f32, radius: f32, color: Color) {
        self.shape(x, y, w, h, radius, 1.0, color, color);
    }

    /// Rectangle au bord flou (`soft` en pixels) et en dégradé vertical.
    #[allow(clippy::too_many_arguments)]
    pub fn shape(&mut self, x: f32, y: f32, w: f32, h: f32, radius: f32, soft: f32, top: Color, bottom: Color) {
        if w > 0.0 && h > 0.0 {
            self.batch.push(Instance { rect: [x, y, w, h], uv: [0.0; 4], top: top.0, bottom: bottom.0, shape: [radius, soft] });
        }
    }

    fn glyph(&mut self, face: Face, px: u32, c: char) -> Glyph {
        if let Some(g) = self.glyphs.get(&(face, px, c)) {
            return *g;
        }
        let (m, bitmap) = self.fonts[face as usize].rasterize(c, px as f32);
        let (w, h) = (m.width as u32, m.height as u32);
        if self.cursor[0] + w + 1 > ATLAS {
            self.cursor = [1, self.cursor[1] + self.cursor[2] + 1, 0];
        }
        if self.cursor[1] + h + 1 > ATLAS {
            // Atlas plein (après de nombreux redimensionnements) : on repart de zéro.
            self.glyphs.clear();
            self.pixels.fill(0);
            self.cursor = [1, 1, 0];
        }
        let [x, y, _] = self.cursor;
        for row in 0..h {
            let to = ((y + row) * ATLAS + x) as usize;
            let from = (row * w) as usize;
            self.pixels[to..to + w as usize].copy_from_slice(&bitmap[from..from + w as usize]);
        }
        self.cursor[0] += w + 1;
        self.cursor[2] = self.cursor[2].max(h);
        self.dirty = true;
        let a = ATLAS as f32;
        let g = Glyph {
            uv: [x as f32 / a, y as f32 / a, w as f32 / a, h as f32 / a],
            size: [w as f32, h as f32],
            offset: [m.xmin as f32, -(m.ymin as f32) - h as f32],
            advance: m.advance_width,
        };
        self.glyphs.insert((face, px, c), g);
        g
    }

    pub fn measure(&mut self, face: Face, size: f32, text: &str) -> f32 {
        let px = size.round().max(6.0) as u32;
        text.chars().map(|c| self.glyph(face, px, c).advance).sum()
    }

    /// Écrit `text` avec `y` comme ligne de base.
    #[allow(clippy::too_many_arguments)]
    pub fn text(&mut self, x: f32, y: f32, size: f32, face: Face, align: Align, color: Color, text: &str) {
        let px = size.round().max(6.0) as u32;
        let mut x = match align {
            Align::Left => x,
            Align::Center => x - self.measure(face, size, text) / 2.0,
            Align::Right => x - self.measure(face, size, text),
        };
        for c in text.chars() {
            let g = self.glyph(face, px, c);
            self.place(g, x, y, color);
            x += g.advance;
        }
    }

    /// Nombres qui changent à chaque image : chiffres de largeur fixe, pour qu'ils ne tremblent pas.
    #[allow(clippy::too_many_arguments)]
    pub fn number(&mut self, x: f32, y: f32, size: f32, face: Face, align: Align, color: Color, text: &str) {
        let px = size.round().max(6.0) as u32;
        let cell = self.glyph(face, px, '0').advance;
        let mut width = 0.0;
        for c in text.chars() {
            width += if c.is_ascii_digit() { cell } else { self.glyph(face, px, c).advance };
        }
        let mut x = match align {
            Align::Left => x,
            Align::Center => x - width / 2.0,
            Align::Right => x - width,
        };
        for c in text.chars() {
            let g = self.glyph(face, px, c);
            let w = if c.is_ascii_digit() { cell } else { g.advance };
            self.place(g, x + (w - g.advance) / 2.0, y, color);
            x += w;
        }
    }

    /// Signe musical, posé sans arrondi pour rester solidaire des hampes et des barres qui défilent.
    pub fn music(&mut self, x: f32, y: f32, size: f32, color: Color, sign: char) {
        let g = self.glyph(Face::Music, size.round().max(6.0) as u32, sign);
        let rect = [x + g.offset[0], (y + g.offset[1]).round(), g.size[0], g.size[1]];
        self.batch.push(Instance { rect, uv: g.uv, top: color.0, bottom: color.0, shape: [0.0, 1.0] });
    }

    pub fn music_width(&mut self, size: f32, sign: char) -> f32 {
        self.glyph(Face::Music, size.round().max(6.0) as u32, sign).advance
    }

    /// Prépare tous les signes à cette taille.
    pub fn warm_music(&mut self, size: f32) {
        let signs: Vec<char> = self.fonts[Face::Music as usize].chars().keys().copied().collect();
        for sign in signs {
            self.music_width(size, sign);
        }
    }

    fn place(&mut self, g: Glyph, x: f32, y: f32, color: Color) {
        if g.size[0] > 0.0 {
            let rect = [(x + g.offset[0]).round(), (y + g.offset[1]).round(), g.size[0], g.size[1]];
            self.batch.push(Instance { rect, uv: g.uv, top: color.0, bottom: color.0, shape: [0.0, 1.0] });
        }
    }
}

pub struct Gfx {
    surface: wgpu::Surface<'static>,
    device: wgpu::Device,
    queue: wgpu::Queue,
    config: wgpu::SurfaceConfiguration,
    modes: Vec<wgpu::PresentMode>,
    pipeline: wgpu::RenderPipeline,
    bind: wgpu::BindGroup,
    uniform: wgpu::Buffer,
    atlas: wgpu::Texture,
    instances: wgpu::Buffer,
    capacity: usize,
    pub canvas: Canvas,
    pub adapter: String,
}

impl Gfx {
    pub fn new(window: Arc<Window>, vsync: bool) -> Result<Gfx, String> {
        let size = window.inner_size();
        // DirectX 12 est la voie la plus directe vers l'écran sous Windows ; Vulkan prend le relais au besoin.
        let mut last_error = String::new();
        for backends in [wgpu::Backends::DX12, wgpu::Backends::VULKAN] {
            let mut desc = wgpu::InstanceDescriptor::new_without_display_handle();
            desc.backends = backends;
            if (backends & wgpu::Instance::enabled_backend_features()).is_empty() {
                continue;
            }
            let instance = wgpu::Instance::new(desc);
            let surface = match instance.create_surface(window.clone()) {
                Ok(s) => s,
                Err(e) => {
                    last_error = e.to_string();
                    continue;
                }
            };
            let adapter = match pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
                power_preference: wgpu::PowerPreference::HighPerformance,
                compatible_surface: Some(&surface),
                ..Default::default()
            })) {
                Ok(a) => a,
                Err(e) => {
                    last_error = e.to_string();
                    continue;
                }
            };
            return Self::build(surface, adapter, size.width.max(1), size.height.max(1), vsync);
        }
        Err(format!("aucune carte graphique compatible ({last_error})"))
    }

    fn build(surface: wgpu::Surface<'static>, adapter: wgpu::Adapter, width: u32, height: u32, vsync: bool) -> Result<Gfx, String> {
        let info = adapter.get_info();
        let (device, queue) = pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor {
            required_limits: wgpu::Limits::downlevel_defaults().using_resolution(adapter.limits()),
            ..Default::default()
        }))
        .map_err(|e| e.to_string())?;
        let caps = surface.get_capabilities(&adapter);
        let mut config = surface.get_default_config(&adapter, width, height).ok_or("surface incompatible")?;
        // Les couleurs sont déjà en sRVB : on écrit sans conversion.
        config.format = [wgpu::TextureFormat::Bgra8Unorm, wgpu::TextureFormat::Rgba8Unorm]
            .into_iter()
            .find(|f| caps.formats.contains(f))
            .unwrap_or(caps.formats[0]);
        config.desired_maximum_frame_latency = 1;

        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: None,
            source: wgpu::ShaderSource::Wgsl(include_str!("shader.wgsl").into()),
        });
        let uniform = device.create_buffer(&wgpu::BufferDescriptor {
            label: None,
            size: 16,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let atlas = device.create_texture(&wgpu::TextureDescriptor {
            label: None,
            size: wgpu::Extent3d { width: ATLAS, height: ATLAS, depth_or_array_layers: 1 },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::R8Unorm,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
            texture_binding_view_dimension: None,
        });
        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            ..Default::default()
        });
        let entry = |binding, visibility, ty| wgpu::BindGroupLayoutEntry { binding, visibility, ty, count: None };
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: None,
            entries: &[
                entry(
                    0,
                    wgpu::ShaderStages::VERTEX,
                    wgpu::BindingType::Buffer { ty: wgpu::BufferBindingType::Uniform, has_dynamic_offset: false, min_binding_size: None },
                ),
                entry(
                    1,
                    wgpu::ShaderStages::FRAGMENT,
                    wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                ),
                entry(2, wgpu::ShaderStages::FRAGMENT, wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering)),
            ],
        });
        let view = atlas.create_view(&Default::default());
        let bind = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: None,
            layout: &layout,
            entries: &[
                wgpu::BindGroupEntry { binding: 0, resource: uniform.as_entire_binding() },
                wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::TextureView(&view) },
                wgpu::BindGroupEntry { binding: 2, resource: wgpu::BindingResource::Sampler(&sampler) },
            ],
        });
        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: None,
            bind_group_layouts: &[Some(&layout)],
            ..Default::default()
        });
        let attributes = wgpu::vertex_attr_array![0 => Float32x4, 1 => Float32x4, 2 => Unorm8x4, 3 => Unorm8x4, 4 => Float32x2];
        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: None,
            layout: Some(&pipeline_layout),
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: Some("vs"),
                compilation_options: Default::default(),
                buffers: &[Some(wgpu::VertexBufferLayout {
                    array_stride: std::mem::size_of::<Instance>() as u64,
                    step_mode: wgpu::VertexStepMode::Instance,
                    attributes: &attributes,
                })],
            },
            primitive: wgpu::PrimitiveState { topology: wgpu::PrimitiveTopology::TriangleStrip, ..Default::default() },
            depth_stencil: None,
            multisample: Default::default(),
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: Some("fs"),
                compilation_options: Default::default(),
                targets: &[Some(wgpu::ColorTargetState {
                    format: config.format,
                    blend: Some(wgpu::BlendState::ALPHA_BLENDING),
                    write_mask: wgpu::ColorWrites::ALL,
                })],
            }),
            multiview_mask: None,
            cache: None,
        });
        let capacity = 8192;
        let instances = Self::instance_buffer(&device, capacity);
        let mut gfx = Gfx {
            surface,
            device,
            queue,
            config,
            modes: caps.present_modes,
            pipeline,
            bind,
            uniform,
            atlas,
            instances,
            capacity,
            canvas: Canvas::new(),
            adapter: format!("{} ({:?})", info.name, info.backend),
        };
        gfx.set_vsync(vsync);
        Ok(gfx)
    }

    fn instance_buffer(device: &wgpu::Device, capacity: usize) -> wgpu::Buffer {
        device.create_buffer(&wgpu::BufferDescriptor {
            label: None,
            size: (capacity * std::mem::size_of::<Instance>()) as u64,
            usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        })
    }

    pub fn set_vsync(&mut self, vsync: bool) {
        use wgpu::PresentMode::*;
        let wanted: &[_] = if vsync { &[Fifo] } else { &[Immediate, Mailbox, Fifo] };
        self.config.present_mode = wanted.iter().copied().find(|m| self.modes.contains(m)).unwrap_or(Fifo);
        self.configure();
    }

    pub fn resize(&mut self, width: u32, height: u32) {
        if width > 0 && height > 0 {
            (self.config.width, self.config.height) = (width, height);
            self.configure();
        }
    }

    fn configure(&mut self) {
        self.surface.configure(&self.device, &self.config);
        (self.canvas.width, self.canvas.height) = (self.config.width as f32, self.config.height as f32);
        let size = [self.canvas.width, self.canvas.height, 0.0, 0.0];
        self.queue.write_buffer(&self.uniform, 0, bytemuck::cast_slice(&size));
    }

    /// Attend que l'écran puisse recevoir une image. À appeler AVANT de lire les frappes et l'heure :
    /// l'attente éventuelle ne vieillit alors pas ce qui est affiché.
    pub fn acquire(&mut self) -> Option<wgpu::SurfaceTexture> {
        use wgpu::CurrentSurfaceTexture::*;
        self.canvas.batch.clear();
        match self.surface.get_current_texture() {
            Success(t) | Suboptimal(t) => Some(t),
            Outdated | Lost => {
                self.configure();
                None
            }
            Timeout | Occluded | Validation => None,
        }
    }

    pub fn submit(&mut self, target: wgpu::SurfaceTexture, background: Color) {
        let c = &mut self.canvas;
        if c.dirty {
            c.dirty = false;
            self.queue.write_texture(
                self.atlas.as_image_copy(),
                &c.pixels,
                wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(ATLAS), rows_per_image: None },
                wgpu::Extent3d { width: ATLAS, height: ATLAS, depth_or_array_layers: 1 },
            );
        }
        if c.batch.len() > self.capacity {
            self.capacity = c.batch.len().next_power_of_two();
            self.instances = Self::instance_buffer(&self.device, self.capacity);
        }
        self.queue.write_buffer(&self.instances, 0, bytemuck::cast_slice(&c.batch));
        let view = target.texture.create_view(&Default::default());
        let mut encoder = self.device.create_command_encoder(&Default::default());
        {
            let [r, g, b, _] = background.0.map(|v| v as f64 / 255.0);
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &view,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations { load: wgpu::LoadOp::Clear(wgpu::Color { r, g, b, a: 1.0 }), store: wgpu::StoreOp::Store },
                })],
                ..Default::default()
            });
            pass.set_pipeline(&self.pipeline);
            pass.set_bind_group(0, &self.bind, &[]);
            pass.set_vertex_buffer(0, self.instances.slice(..));
            pass.draw(0..4, 0..c.batch.len() as u32);
        }
        self.queue.submit([encoder.finish()]);
        self.queue.present(target);
    }
}
