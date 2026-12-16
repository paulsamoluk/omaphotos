use std::sync::Arc;
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::{Duration, Instant};

use bytemuck::{Pod, Zeroable};
use iced::advanced::mouse;
use iced::widget::shader;
use iced::wgpu;
use iced::{Color, Event, Point, Rectangle};

use crate::decoder::DecodedPhoto;
use crate::library::PhotoEdits;

/// Compose an EXIF orientation (1..=8) with `rotate_steps` (0..=3) 90° clockwise turns.
pub fn compose_orientation(exif_orientation: u32, rotate_steps: u8) -> u32 {
    let mut o = exif_orientation.clamp(1, 8);
    for _ in 0..(rotate_steps % 4) {
        o = match o {
            1 => 6,
            6 => 3,
            3 => 8,
            8 => 1,
            2 => 7,
            7 => 4,
            4 => 5,
            5 => 2,
            _ => 1,
        };
    }
    o
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum FilterMode {
    Bilinear = 0,
    CatmullRom = 1,
    Lanczos3 = 2,
    Mitchell = 3,
}

impl FilterMode {
    pub const ALL: [FilterMode; 4] = [
        FilterMode::Lanczos3,
        FilterMode::CatmullRom,
        FilterMode::Mitchell,
        FilterMode::Bilinear,
    ];

    pub fn label(self) -> &'static str {
        match self {
            FilterMode::Lanczos3 => "Lanczos-3",
            FilterMode::CatmullRom => "Catmull-Rom",
            FilterMode::Mitchell => "Mitchell",
            FilterMode::Bilinear => "Bilinear (Baseline)",
        }
    }

    pub fn description(self) -> &'static str {
        match self {
            FilterMode::Lanczos3 => "2-pass separable sinc-windowed — maximum fine detail",
            FilterMode::CatmullRom => "2-pass sharp bicubic — clean photographic micro-contrast",
            FilterMode::Mitchell => "2-pass smooth bicubic — minimal ringing on high-contrast edges",
            FilterMode::Bilinear => "Standard GPU bilinear — what most soft viewers do",
        }
    }
}

#[derive(Debug, Clone, Copy)]
pub struct RenderSettings {
    pub filter_mode: FilterMode,
    pub linear_light: bool,
    pub sharpen: f32,
    pub apply_icc: bool,
    pub compare_baseline: bool,
    pub split_wipe: bool,
    pub split_x: f32,
    pub loupe_enabled: bool,
    pub focus_peaking: bool,
    pub clipping_overlay: bool,
}

impl Default for RenderSettings {
    fn default() -> Self {
        Self {
            filter_mode: FilterMode::Lanczos3,
            linear_light: true,
            sharpen: 0.12,
            apply_icc: true,
            compare_baseline: false,
            split_wipe: false,
            split_x: 0.5,
            loupe_enabled: false,
            focus_peaking: false,
            clipping_overlay: false,
        }
    }
}

#[derive(Debug, Clone, Copy)]
pub struct ViewTransform {
    pub fit_mode: bool,
    /// Physical pixels per source texel (1.0 = exact 1:1 physical pixels)
    pub zoom: f32,
    /// Pan offset in logical pixels from viewport center
    pub pan: [f32; 2],
}

impl Default for ViewTransform {
    fn default() -> Self {
        Self {
            fit_mode: true,
            zoom: 1.0,
            pan: [0.0, 0.0],
        }
    }
}

#[derive(Debug, Clone)]
pub enum CanvasEvent {
    ZoomAt {
        factor: f32,
        cursor_from_center: [f32; 2],
        bounds_size: [f32; 2],
    },
    PanBy {
        delta_logical: [f32; 2],
    },
    SetSplitX(f32),
    ToggleFitOrActual,
    ViewportMeasured {
        logical_size: [f32; 2],
    },
}

#[derive(Debug, Default)]
pub struct CanvasInteractionState {
    dragging_pan: bool,
    dragging_split: bool,
    last_cursor: Option<Point>,
    hover_local: Option<Point>,
    last_click: Option<Instant>,
    last_bounds: Option<[f32; 2]>,
}

pub struct PhotoCanvasProgram {
    pub slot: usize,
    pub photo: Option<Arc<DecodedPhoto>>,
    pub settings: RenderSettings,
    pub edits: PhotoEdits,
    pub show_crop_guides: bool,
    pub transform: ViewTransform,
    pub bg_color: Color,
    pub accent_color: Color,
    pub scale_factor_bits: Arc<AtomicU32>,
}

impl shader::Program<CanvasEvent> for PhotoCanvasProgram {
    type State = CanvasInteractionState;
    type Primitive = PhotoPrimitive;

    fn update(
        &self,
        state: &mut Self::State,
        event: &Event,
        bounds: Rectangle,
        cursor: mouse::Cursor,
    ) -> Option<shader::Action<CanvasEvent>> {
        let current_size = [bounds.width, bounds.height];
        if state.last_bounds != Some(current_size) && bounds.width > 1.0 && bounds.height > 1.0 {
            state.last_bounds = Some(current_size);
            return Some(shader::Action::publish(CanvasEvent::ViewportMeasured {
                logical_size: current_size,
            }));
        }

        match event {
            Event::Mouse(mouse::Event::WheelScrolled { delta }) => {
                let pos = cursor.position_in(bounds)?;
                let lines = match delta {
                    mouse::ScrollDelta::Lines { y, .. } => *y,
                    mouse::ScrollDelta::Pixels { y, .. } => *y / 48.0,
                };
                if lines.abs() < 1e-4 {
                    return None;
                }
                let factor = (1.14_f32).powf(lines);
                let cx = pos.x - bounds.width * 0.5;
                let cy = pos.y - bounds.height * 0.5;
                Some(
                    shader::Action::publish(CanvasEvent::ZoomAt {
                        factor,
                        cursor_from_center: [cx, cy],
                        bounds_size: [bounds.width, bounds.height],
                    })
                    .and_capture(),
                )
            }
            Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)) => {
                let pos = cursor.position_in(bounds)?;
                state.hover_local = Some(pos);

                // If split wipe is active and user clicks near the divider line, drag the divider
                if self.settings.split_wipe {
                    let split_px = self.settings.split_x * bounds.width;
                    if (pos.x - split_px).abs() <= 14.0 {
                        state.dragging_split = true;
                        return Some(shader::Action::capture());
                    }
                }

                let now = Instant::now();
                if let Some(prev) = state.last_click {
                    if now.duration_since(prev) < Duration::from_millis(320) {
                        state.last_click = None;
                        state.dragging_pan = false;
                        return Some(
                            shader::Action::publish(CanvasEvent::ToggleFitOrActual).and_capture(),
                        );
                    }
                }
                state.last_click = Some(now);
                state.dragging_pan = true;
                state.last_cursor = Some(pos);
                Some(shader::Action::capture())
            }
            Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left)) => {
                if state.dragging_pan || state.dragging_split {
                    state.dragging_pan = false;
                    state.dragging_split = false;
                    state.last_cursor = None;
                    Some(shader::Action::capture())
                } else {
                    None
                }
            }
            Event::Mouse(mouse::Event::CursorMoved { .. }) => {
                if let Some(pos) = cursor.position() {
                    let local = Point::new(pos.x - bounds.x, pos.y - bounds.y);
                    if cursor.is_over(bounds) {
                        state.hover_local = Some(local);
                    } else if !state.dragging_pan && !state.dragging_split {
                        state.hover_local = None;
                    }

                    if state.dragging_split {
                        let norm = (local.x / bounds.width.max(1.0)).clamp(0.02, 0.98);
                        return Some(
                            shader::Action::publish(CanvasEvent::SetSplitX(norm)).and_capture(),
                        );
                    }

                    if state.dragging_pan {
                        if let Some(prev) = state.last_cursor {
                            let dx = local.x - prev.x;
                            let dy = local.y - prev.y;
                            state.last_cursor = Some(local);
                            if dx.abs() > 0.01 || dy.abs() > 0.01 {
                                return Some(
                                    shader::Action::publish(CanvasEvent::PanBy {
                                        delta_logical: [dx, dy],
                                    })
                                    .and_capture(),
                                );
                            }
                        } else {
                            state.last_cursor = Some(local);
                        }
                    } else if self.settings.loupe_enabled && cursor.is_over(bounds) {
                        // Request immediate redraw so the GPU loupe tracks the cursor at 120fps
                        return Some(shader::Action::request_redraw());
                    }
                }
                None
            }
            Event::Mouse(mouse::Event::CursorLeft) => {
                state.hover_local = None;
                if self.settings.loupe_enabled {
                    Some(shader::Action::request_redraw())
                } else {
                    None
                }
            }
            _ => None,
        }
    }

    fn mouse_interaction(
        &self,
        state: &Self::State,
        bounds: Rectangle,
        cursor: mouse::Cursor,
    ) -> mouse::Interaction {
        if state.dragging_split {
            return mouse::Interaction::ResizingHorizontally;
        }
        if let Some(pos) = cursor.position_in(bounds) {
            if self.settings.split_wipe {
                let split_px = self.settings.split_x * bounds.width;
                if (pos.x - split_px).abs() <= 14.0 {
                    return mouse::Interaction::ResizingHorizontally;
                }
            }
        }
        if state.dragging_pan {
            mouse::Interaction::Grabbing
        } else if self.settings.loupe_enabled && cursor.is_over(bounds) {
            mouse::Interaction::Crosshair
        } else if cursor.is_over(bounds) && !self.transform.fit_mode {
            mouse::Interaction::Grab
        } else {
            mouse::Interaction::default()
        }
    }

    fn draw(
        &self,
        state: &Self::State,
        _cursor: mouse::Cursor,
        _bounds: Rectangle,
    ) -> Self::Primitive {
        PhotoPrimitive {
            slot: self.slot.min(1),
            photo: self.photo.clone(),
            settings: self.settings,
            edits: self.edits,
            show_crop_guides: self.show_crop_guides,
            transform: self.transform,
            bg_color: self.bg_color,
            accent_color: self.accent_color,
            hover_local: state.hover_local,
            scale_factor_bits: Arc::clone(&self.scale_factor_bits),
        }
    }
}

#[repr(C)]
#[derive(Debug, Clone, Copy, Pod, Zeroable)]
struct HorizUniforms {
    display_size: [f32; 2],
    dst_size: [f32; 2],
    raw_size: [f32; 2],
    filter_mode: u32,
    linear_light: u32,
    orientation: u32,
    _pad0: u32,
    _pad1: u32,
    _pad2: u32,
}

#[repr(C)]
#[derive(Debug, Clone, Copy, Pod, Zeroable)]
struct Uniforms {
    viewport_size: [f32; 2],
    image_size: [f32; 2],
    raw_size: [f32; 2],
    horiz_size: [f32; 2],
    pan: [f32; 2],
    cursor_phys: [f32; 2],
    zoom: f32,
    filter_mode: u32,
    linear_light: u32,
    sharpen: f32,
    compare_baseline: u32,
    target_is_srgb: u32,
    use_two_pass: u32,
    split_enabled: u32,
    split_x: f32,
    loupe_enabled: u32,
    loupe_radius: f32,
    orientation: u32,
    bg_color: [f32; 4],
    accent_color: [f32; 4],
    focus_peaking: u32,
    clipping_overlay: u32,
    show_crop_guides: u32,
    _pad1: u32,
    edit_tone: [f32; 4],
    edit_color: [f32; 4],
    edit_curve: [f32; 4],
    edit_crop: [f32; 4],
}

const _: () = assert!(std::mem::size_of::<Uniforms>() == 208);
const _: () = assert!(std::mem::size_of::<HorizUniforms>() == 48);

/// Detect the active wgpu hardware adapter & backend for display in Render Lab.
pub fn detect_gpu_info() -> String {
    let instance = wgpu::Instance::default();
    let adapter = iced::futures::executor::block_on(instance.request_adapter(
        &wgpu::RequestAdapterOptions {
            power_preference: wgpu::PowerPreference::HighPerformance,
            compatible_surface: None,
            force_fallback_adapter: false,
        },
    ));
    match adapter {
        Ok(a) => {
            let info = a.get_info();
            format!("{} ({:?})", info.name, info.backend)
        }
        Err(_) => "Unknown GPU".to_string(),
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct HorizCacheKey {
    photo_id: u64,
    target_w: u32,
    filter_mode: FilterMode,
    linear_light: bool,
    orientation: u32,
}

#[derive(Debug)]
pub struct PhotoPrimitive {
    slot: usize,
    photo: Option<Arc<DecodedPhoto>>,
    settings: RenderSettings,
    edits: PhotoEdits,
    show_crop_guides: bool,
    transform: ViewTransform,
    bg_color: Color,
    accent_color: Color,
    hover_local: Option<Point>,
    scale_factor_bits: Arc<AtomicU32>,
}

struct PhotoSlot {
    horiz_uniform_buf: wgpu::Buffer,
    horiz_tex: wgpu::Texture,
    horiz_view: wgpu::TextureView,
    horiz_size: (u32, u32),
    horiz_cache_key: Option<HorizCacheKey>,
    uniform_buffer: wgpu::Buffer,
    bind_group: wgpu::BindGroup,
    src_view: wgpu::TextureView,
    uploaded_photo_id: Option<u64>,
}

impl PhotoSlot {
    fn new(
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        display_bgl: &wgpu::BindGroupLayout,
        sampler_linear: &wgpu::Sampler,
    ) -> Self {
        let horiz_uniform_buf = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("omaphotos_horiz_uniforms"),
            size: std::mem::size_of::<HorizUniforms>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });

        let horiz_tex = create_horiz_texture(device, 1, 1);
        let horiz_view = horiz_tex.create_view(&wgpu::TextureViewDescriptor::default());

        let uniform_buffer = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("omaphotos_uniform_buffer"),
            size: std::mem::size_of::<Uniforms>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });

        let dummy_tex = upload_rgba_texture(device, queue, 1, 1, &[13, 13, 15, 255]);
        let src_view = dummy_tex.create_view(&wgpu::TextureViewDescriptor::default());

        let bind_group = create_display_bind_group(
            device,
            display_bgl,
            &uniform_buffer,
            &src_view,
            &horiz_view,
            sampler_linear,
        );

        Self {
            horiz_uniform_buf,
            horiz_tex,
            horiz_view,
            horiz_size: (1, 1),
            horiz_cache_key: None,
            uniform_buffer,
            bind_group,
            src_view,
            uploaded_photo_id: None,
        }
    }
}

pub struct PhotoPipeline {
    horiz_pipeline: wgpu::RenderPipeline,
    horiz_bgl: wgpu::BindGroupLayout,
    render_pipeline: wgpu::RenderPipeline,
    bind_group_layout: wgpu::BindGroupLayout,
    sampler_linear: wgpu::Sampler,
    /// Two independent GPU slots (0 = main/left, 1 = right in 2-Up compare)
    slots: [PhotoSlot; 2],
    target_is_srgb: bool,
}

impl shader::Pipeline for PhotoPipeline {
    fn new(device: &wgpu::Device, queue: &wgpu::Queue, format: wgpu::TextureFormat) -> Self {
        // --- Pass 1 (Horizontal -> Rgba16Float) ---
        let horiz_shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("omaphotos_photo_horiz_shader"),
            source: wgpu::ShaderSource::Wgsl(include_str!("shaders/photo_horiz.wgsl").into()),
        });

        let horiz_bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("omaphotos_horiz_bgl"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::FRAGMENT,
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
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: false },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
            ],
        });

        let horiz_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("omaphotos_horiz_layout"),
            bind_group_layouts: &[&horiz_bgl],
            push_constant_ranges: &[],
        });

        let horiz_pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("omaphotos_horiz_pipeline"),
            layout: Some(&horiz_layout),
            vertex: wgpu::VertexState {
                module: &horiz_shader,
                entry_point: Some("vs_main"),
                buffers: &[],
                compilation_options: wgpu::PipelineCompilationOptions::default(),
            },
            fragment: Some(wgpu::FragmentState {
                module: &horiz_shader,
                entry_point: Some("fs_main"),
                targets: &[Some(wgpu::ColorTargetState {
                    format: wgpu::TextureFormat::Rgba16Float,
                    blend: None,
                    write_mask: wgpu::ColorWrites::ALL,
                })],
                compilation_options: wgpu::PipelineCompilationOptions::default(),
            }),
            primitive: wgpu::PrimitiveState {
                topology: wgpu::PrimitiveTopology::TriangleList,
                ..Default::default()
            },
            depth_stencil: None,
            multisample: wgpu::MultisampleState::default(),
            multiview: None,
            cache: None,
        });

        // --- Pass 2 (Vertical + Display) ---
        let shader_module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("omaphotos_photo_shader"),
            source: wgpu::ShaderSource::Wgsl(include_str!("shaders/photo.wgsl").into()),
        });

        let bind_group_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("omaphotos_photo_bgl"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::FRAGMENT,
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
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 2,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: false },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 3,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                    count: None,
                },
            ],
        });

        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("omaphotos_photo_pipeline_layout"),
            bind_group_layouts: &[&bind_group_layout],
            push_constant_ranges: &[],
        });

        let render_pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("omaphotos_photo_pipeline"),
            layout: Some(&pipeline_layout),
            vertex: wgpu::VertexState {
                module: &shader_module,
                entry_point: Some("vs_main"),
                buffers: &[],
                compilation_options: wgpu::PipelineCompilationOptions::default(),
            },
            fragment: Some(wgpu::FragmentState {
                module: &shader_module,
                entry_point: Some("fs_main"),
                targets: &[Some(wgpu::ColorTargetState {
                    format,
                    blend: None,
                    write_mask: wgpu::ColorWrites::ALL,
                })],
                compilation_options: wgpu::PipelineCompilationOptions::default(),
            }),
            primitive: wgpu::PrimitiveState {
                topology: wgpu::PrimitiveTopology::TriangleList,
                ..Default::default()
            },
            depth_stencil: None,
            multisample: wgpu::MultisampleState::default(),
            multiview: None,
            cache: None,
        });

        let target_is_srgb = format.is_srgb();

        let sampler_linear = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("omaphotos_sampler_linear"),
            address_mode_u: wgpu::AddressMode::ClampToEdge,
            address_mode_v: wgpu::AddressMode::ClampToEdge,
            address_mode_w: wgpu::AddressMode::ClampToEdge,
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            mipmap_filter: wgpu::FilterMode::Nearest,
            ..Default::default()
        });

        let slots = [
            PhotoSlot::new(device, queue, &bind_group_layout, &sampler_linear),
            PhotoSlot::new(device, queue, &bind_group_layout, &sampler_linear),
        ];

        Self {
            horiz_pipeline,
            horiz_bgl,
            render_pipeline,
            bind_group_layout,
            sampler_linear,
            slots,
            target_is_srgb,
        }
    }
}

impl shader::Primitive for PhotoPrimitive {
    type Pipeline = PhotoPipeline;

    fn prepare(
        &self,
        pipeline: &mut Self::Pipeline,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        bounds: &Rectangle,
        viewport: &shader::Viewport,
    ) {
        let scale = viewport.scale_factor();
        self.scale_factor_bits
            .store(scale.to_bits(), Ordering::Relaxed);
        let vp_w = (bounds.width * scale).max(1.0);
        let vp_h = (bounds.height * scale).max(1.0);

        let slot = &mut pipeline.slots[self.slot.min(1)];
        let mut rebuild_display_bg = false;

        let (img_w, img_h, raw_w, raw_h, orientation, photo_id) = if let Some(photo) = &self.photo {
            if slot.uploaded_photo_id != Some(photo.id) {
                let tex = upload_rgba_texture(
                    device,
                    queue,
                    photo.raw_width,
                    photo.raw_height,
                    &photo.pixels,
                );
                slot.src_view = tex.create_view(&wgpu::TextureViewDescriptor::default());
                slot.uploaded_photo_id = Some(photo.id);
                slot.horiz_cache_key = None;
                rebuild_display_bg = true;
            }
            let composed_orientation =
                compose_orientation(photo.orientation, self.edits.rotate_steps);
            let (disp_w, disp_h) = if self.edits.rotate_steps % 2 == 1 {
                (photo.height as f32, photo.width as f32)
            } else {
                (photo.width as f32, photo.height as f32)
            };
            (
                disp_w,
                disp_h,
                photo.raw_width as f32,
                photo.raw_height as f32,
                composed_orientation,
                Some(photo.id),
            )
        } else {
            (0.0, 0.0, 1.0, 1.0, 1, None)
        };

        let effective_zoom = if self.transform.fit_mode && img_w > 0.0 && img_h > 0.0 {
            let margin = 20.0 * scale;
            let avail_w = (vp_w - margin * 2.0).max(1.0);
            let avail_h = (vp_h - margin * 2.0).max(1.0);
            (avail_w / img_w).min(avail_h / img_h).min(1.0)
        } else {
            self.transform.zoom
        };

        // Run Pass-1 horizontal separable filter whenever downscaling with a non-bilinear kernel
        // (skip Pass-1 when fine horizon straightening is active so 2D resampling handles diagonal rotation cleanly)
        let straighten_rad = self.edits.straighten_deg.to_radians();
        let want_two_pass = photo_id.is_some()
            && self.settings.filter_mode != FilterMode::Bilinear
            && effective_zoom < 0.995
            && straighten_rad.abs() < 0.0005;

        if let (true, Some(pid)) = (want_two_pass, photo_id) {
            let target_w = ((img_w * effective_zoom).round() as u32).clamp(1, img_w as u32);
            let disp_h = (img_h as u32).max(1);
            let key = HorizCacheKey {
                photo_id: pid,
                target_w,
                filter_mode: self.settings.filter_mode,
                linear_light: self.settings.linear_light,
                orientation,
            };

            if slot.horiz_cache_key != Some(key) {
                if slot.horiz_size != (target_w, disp_h) {
                    slot.horiz_tex = create_horiz_texture(device, target_w, disp_h);
                    slot.horiz_view = slot
                        .horiz_tex
                        .create_view(&wgpu::TextureViewDescriptor::default());
                    slot.horiz_size = (target_w, disp_h);
                    rebuild_display_bg = true;
                }

                let h_uniforms = HorizUniforms {
                    display_size: [img_w, img_h],
                    dst_size: [target_w as f32, disp_h as f32],
                    raw_size: [raw_w, raw_h],
                    filter_mode: self.settings.filter_mode as u32,
                    linear_light: u32::from(self.settings.linear_light),
                    orientation,
                    _pad0: 0,
                    _pad1: 0,
                    _pad2: 0,
                };
                queue.write_buffer(&slot.horiz_uniform_buf, 0, bytemuck::bytes_of(&h_uniforms));

                let horiz_bg = device.create_bind_group(&wgpu::BindGroupDescriptor {
                    label: Some("omaphotos_horiz_bg"),
                    layout: &pipeline.horiz_bgl,
                    entries: &[
                        wgpu::BindGroupEntry {
                            binding: 0,
                            resource: slot.horiz_uniform_buf.as_entire_binding(),
                        },
                        wgpu::BindGroupEntry {
                            binding: 1,
                            resource: wgpu::BindingResource::TextureView(&slot.src_view),
                        },
                    ],
                });

                let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
                    label: Some("omaphotos_horiz_pass_encoder"),
                });
                {
                    let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                        label: Some("omaphotos_horiz_pass"),
                        color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                            view: &slot.horiz_view,
                            resolve_target: None,
                            ops: wgpu::Operations {
                                load: wgpu::LoadOp::Clear(wgpu::Color::BLACK),
                                store: wgpu::StoreOp::Store,
                            },
                            depth_slice: None,
                        })],
                        depth_stencil_attachment: None,
                        timestamp_writes: None,
                        occlusion_query_set: None,
                    });
                    pass.set_pipeline(&pipeline.horiz_pipeline);
                    pass.set_bind_group(0, &horiz_bg, &[]);
                    pass.draw(0..3, 0..1);
                }
                queue.submit(Some(encoder.finish()));
                slot.horiz_cache_key = Some(key);
            }
        }

        if rebuild_display_bg {
            slot.bind_group = create_display_bind_group(
                device,
                &pipeline.bind_group_layout,
                &slot.uniform_buffer,
                &slot.src_view,
                &slot.horiz_view,
                &pipeline.sampler_linear,
            );
        }

        let pan = if self.transform.fit_mode {
            [0.0, 0.0]
        } else if (effective_zoom - 1.0).abs() < 1e-4 {
            [
                (self.transform.pan[0] * scale).round(),
                (self.transform.pan[1] * scale).round(),
            ]
        } else {
            [self.transform.pan[0] * scale, self.transform.pan[1] * scale]
        };

        let cursor_phys = match self.hover_local {
            Some(pt) => [pt.x * scale, pt.y * scale],
            None => [-1.0, -1.0],
        };

        let uniforms = Uniforms {
            viewport_size: [vp_w, vp_h],
            image_size: [img_w, img_h],
            raw_size: [raw_w, raw_h],
            horiz_size: [slot.horiz_size.0 as f32, slot.horiz_size.1 as f32],
            pan,
            cursor_phys,
            zoom: effective_zoom,
            filter_mode: self.settings.filter_mode as u32,
            linear_light: u32::from(self.settings.linear_light),
            sharpen: self.settings.sharpen,
            compare_baseline: u32::from(self.settings.compare_baseline),
            target_is_srgb: u32::from(pipeline.target_is_srgb),
            use_two_pass: u32::from(want_two_pass),
            split_enabled: u32::from(self.settings.split_wipe),
            split_x: self.settings.split_x,
            loupe_enabled: u32::from(self.settings.loupe_enabled),
            loupe_radius: 112.0 * scale,
            orientation,
            bg_color: [
                self.bg_color.r,
                self.bg_color.g,
                self.bg_color.b,
                self.bg_color.a,
            ],
            accent_color: [
                self.accent_color.r,
                self.accent_color.g,
                self.accent_color.b,
                1.0,
            ],
            focus_peaking: u32::from(self.settings.focus_peaking),
            clipping_overlay: u32::from(self.settings.clipping_overlay),
            show_crop_guides: u32::from(self.show_crop_guides),
            _pad1: 0,
            edit_tone: [
                self.edits.exposure,
                self.edits.contrast,
                self.edits.highlights,
                self.edits.shadows,
            ],
            edit_color: [
                self.edits.temperature,
                self.edits.tint,
                self.edits.saturation,
                self.edits.vignette,
            ],
            edit_curve: [
                self.edits.curve_shadows,
                self.edits.curve_midtones,
                self.edits.curve_highlights,
                straighten_rad,
            ],
            edit_crop: self.edits.normalized_crop_rect(img_w.max(1.0), img_h.max(1.0)),
        };

        queue.write_buffer(&slot.uniform_buffer, 0, bytemuck::bytes_of(&uniforms));
    }

    fn draw(&self, pipeline: &Self::Pipeline, render_pass: &mut wgpu::RenderPass<'_>) -> bool {
        let slot = &pipeline.slots[self.slot.min(1)];
        render_pass.set_pipeline(&pipeline.render_pipeline);
        render_pass.set_bind_group(0, &slot.bind_group, &[]);
        render_pass.draw(0..3, 0..1);
        true
    }
}

fn create_horiz_texture(device: &wgpu::Device, width: u32, height: u32) -> wgpu::Texture {
    device.create_texture(&wgpu::TextureDescriptor {
        label: Some("omaphotos_horiz_rgba16f"),
        size: wgpu::Extent3d {
            width: width.max(1),
            height: height.max(1),
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: wgpu::TextureFormat::Rgba16Float,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
        view_formats: &[],
    })
}

fn upload_rgba_texture(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    width: u32,
    height: u32,
    rgba: &[u8],
) -> wgpu::Texture {
    let size = wgpu::Extent3d {
        width: width.max(1),
        height: height.max(1),
        depth_or_array_layers: 1,
    };
    let texture = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("omaphotos_photo_texture"),
        size,
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: wgpu::TextureFormat::Rgba8Unorm,
        usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
        view_formats: &[],
    });

    queue.write_texture(
        wgpu::TexelCopyTextureInfo {
            texture: &texture,
            mip_level: 0,
            origin: wgpu::Origin3d::ZERO,
            aspect: wgpu::TextureAspect::All,
        },
        rgba,
        wgpu::TexelCopyBufferLayout {
            offset: 0,
            bytes_per_row: Some(4 * width.max(1)),
            rows_per_image: Some(height.max(1)),
        },
        size,
    );

    texture
}

fn create_display_bind_group(
    device: &wgpu::Device,
    layout: &wgpu::BindGroupLayout,
    uniform_buffer: &wgpu::Buffer,
    src_view: &wgpu::TextureView,
    horiz_view: &wgpu::TextureView,
    sampler_linear: &wgpu::Sampler,
) -> wgpu::BindGroup {
    device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("omaphotos_photo_bg"),
        layout,
        entries: &[
            wgpu::BindGroupEntry {
                binding: 0,
                resource: uniform_buffer.as_entire_binding(),
            },
            wgpu::BindGroupEntry {
                binding: 1,
                resource: wgpu::BindingResource::TextureView(src_view),
            },
            wgpu::BindGroupEntry {
                binding: 2,
                resource: wgpu::BindingResource::TextureView(horiz_view),
            },
            wgpu::BindGroupEntry {
                binding: 3,
                resource: wgpu::BindingResource::Sampler(sampler_linear),
            },
        ],
    })
}
