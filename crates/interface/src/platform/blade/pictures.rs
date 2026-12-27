//! Small scenes drawn on the GPU. Draw into a texture with its own
//! depth buffer, then show it as an ordinary image in painter order.
//! The shader sees pixels relative to the picture even if the window
//! clips it, moves it, or redraws only part of it.

use crate::{
    AtlasTextureId, AtlasTextureKind, AtlasTile, Bounds, ContentMask, DevicePixels, PaintSurface, PolychromeSprite, ScaledPixels, Scene, ShadeBlend, ShadeDraw, ShadePicture, ShadeShadows, ShadeSoon,
    SurfaceFrame, TileId, size,
};
use blade_graphics as gpu;
use blade_util::BufferBelt;
use std::sync::{
    Arc,
    mpsc::{Receiver, channel},
};

const COLOUR: gpu::TextureFormat = gpu::TextureFormat::Rgba8Unorm;
const DEPTH: gpu::TextureFormat = gpu::TextureFormat::Depth32Float;

#[derive(blade_macros::ShaderData)]
struct Inputs {
    b_scene: gpu::BufferPiece,
    b_kept: gpu::BufferPiece,
}

#[derive(blade_macros::ShaderData)]
struct ShadowInputs {
    t_shadow: gpu::TextureView,
    s_shadow: gpu::Sampler,
}

#[derive(blade_macros::ShaderData)]
struct FxaaInputs {
    t_src: gpu::TextureView,
    s_src: gpu::Sampler,
}

const FXAA_SHADER: &str = r#"
var t_src: texture_2d<f32>;
var s_src: sampler;

struct FxaaOut {
    @builtin(position) at: vec4f,
    @location(0) uv: vec2f,
}

@vertex fn vs_fxaa(@builtin(vertex_index) id: u32) -> FxaaOut {
    let p = vec2f(select(-1.0, 3.0, id == 1u), select(-1.0, 3.0, id == 2u));
    return FxaaOut(vec4f(p, 0.0, 1.0), vec2f(p.x * 0.5 + 0.5, 0.5 - p.y * 0.5));
}

fn luma(c: vec3f) -> f32 {
    return dot(c, vec3f(0.299, 0.587, 0.114));
}

@fragment fn fs_fxaa(v: FxaaOut) -> @location(0) vec4f {
    let inv = 1.0 / vec2f(textureDimensions(t_src, 0));
    let rgb_m = textureSampleLevel(t_src, s_src, v.uv, 0.0).rgb;
    let luma_m = luma(rgb_m);
    let h = inv * 0.5;
    let c_nw = textureSampleLevel(t_src, s_src, v.uv + vec2f(-h.x, -h.y), 0.0).rgb;
    let c_ne = textureSampleLevel(t_src, s_src, v.uv + vec2f(h.x, -h.y), 0.0).rgb;
    let c_sw = textureSampleLevel(t_src, s_src, v.uv + vec2f(-h.x, h.y), 0.0).rgb;
    let c_se = textureSampleLevel(t_src, s_src, v.uv + vec2f(h.x, h.y), 0.0).rgb;
    let luma_nw = luma(c_nw);
    let luma_ne = luma(c_ne) + 0.0026;
    let luma_sw = luma(c_sw);
    let luma_se = luma(c_se);
    let luma_min = min(luma_m, min(min(luma_nw, luma_ne), min(luma_sw, luma_se)));
    let luma_max = max(luma_m, max(max(luma_nw, luma_ne), max(luma_sw, luma_se)));
    let luma_range = luma_max - luma_min;
    if luma_range < max(0.0625, luma_max * 0.166) {
        return vec4f(rgb_m, 1.0);
    }
    let dir_sw_ne = luma_sw - luma_ne;
    let dir_se_nw = luma_se - luma_nw;
    let dir = vec2f(dir_sw_ne + dir_se_nw, dir_sw_ne - dir_se_nw);
    let dir_min = min(abs(dir.x), abs(dir.y)) * 8.0;
    let step1 = clamp(dir / max(dir_min, 1e-5), vec2f(-2.0), vec2f(2.0)) * inv;
    let tap = 0.5 * (
        textureSampleLevel(t_src, s_src, v.uv - step1 * 0.35, 0.0).rgb +
        textureSampleLevel(t_src, s_src, v.uv + step1 * 0.35, 0.0).rgb
    );
    let avg4 = 0.25 * (c_nw + c_ne + c_sw + c_se);
    let out = select(tap, 0.5 * (rgb_m + avg4), luma(tap) < luma_min || luma(tap) > luma_max);
    return vec4f(out, 1.0);
}
"#;

struct Fxaa {
    shader: gpu::Shader,
    sampler: gpu::Sampler,
    passes: Vec<(gpu::TextureFormat, gpu::RenderPipeline)>,
}

impl Fxaa {
    fn new(gpu: &gpu::Context) -> Self {
        let shader = gpu.create_shader(gpu::ShaderDesc { source: FXAA_SHADER });
        let sampler = gpu.create_sampler(gpu::SamplerDesc {
            name: "fxaa",
            address_modes: [gpu::AddressMode::ClampToEdge; 3],
            mag_filter: gpu::FilterMode::Linear,
            min_filter: gpu::FilterMode::Linear,
            ..Default::default()
        });
        Self { shader, sampler, passes: Vec::new() }
    }

    fn pipeline(&mut self, gpu: &gpu::Context, format: gpu::TextureFormat) -> &gpu::RenderPipeline {
        use gpu::ShaderData as _;
        if let Some(i) = self.passes.iter().position(|(f, _)| *f == format) {
            return &self.passes[i].1;
        }
        let pipeline = gpu.create_render_pipeline(gpu::RenderPipelineDesc {
            name: "fxaa",
            data_layouts: &[&FxaaInputs::layout()],
            vertex: self.shader.at("vs_fxaa"),
            vertex_fetches: &[],
            primitive: gpu::PrimitiveState { topology: gpu::PrimitiveTopology::TriangleList, ..Default::default() },
            depth_stencil: None,
            fragment: Some(self.shader.at("fs_fxaa")),
            color_targets: &[gpu::ColorTargetState { format, blend: None, write_mask: gpu::ColorWrites::COLOR }],
            multisample_state: Default::default(),
        });
        self.passes.push((format, pipeline));
        &self.passes.last().unwrap().1
    }

    fn destroy(mut self, gpu: &gpu::Context) {
        for (_, mut pipeline) in self.passes.drain(..) {
            gpu.destroy_render_pipeline(&mut pipeline);
        }
        gpu.destroy_sampler(self.sampler);
    }
}

/// The window's own image, for a picture that is all there is under it.
#[derive(Clone, Copy)]
pub(super) struct Direct {
    pub view: gpu::TextureView,
    pub format: gpu::TextureFormat,
    /// Optional sub-rectangle `[w, h]` inside the swapchain when `wp_viewport`
    /// scales the direct render up in the compositor.
    pub area: Option<[u32; 2]>,
}

/// A picture's unchanging data on the GPU.
struct Kept {
    of: Arc<[[f32; 4]]>,
    buffer: gpu::Buffer,
    used: bool,
}

/// What a pipeline is made for.
#[derive(Clone, Copy, Debug)]
struct Kind {
    draw: ShadeDraw,
    /// None for what casts shadows: depth is all it draws.
    format: Option<gpu::TextureFormat>,
    depth: bool,
    samples: u32,
    shadowed: bool,
}

impl PartialEq for Kind {
    /// (Counts change with the picture's size and the amount in view.)
    fn eq(&self, o: &Kind) -> bool {
        (self.draw.vertex, self.draw.fragment, self.draw.blend, self.format, self.depth, self.samples, self.shadowed)
            == (o.draw.vertex, o.draw.fragment, o.draw.blend, o.format, o.depth, o.samples, o.shadowed)
    }
}

impl Kind {
    fn pipeline(&self, gpu: &gpu::Context, shader: &gpu::Shader) -> gpu::RenderPipeline {
        use gpu::ShaderData as _;
        let Kind { draw, format, depth, samples, shadowed } = *self;
        let blend = match draw.blend {
            ShadeBlend::Opaque | ShadeBlend::AlphaToCoverage => None,
            ShadeBlend::Alpha => Some(gpu::BlendState::ALPHA_BLENDING),
            ShadeBlend::Additive => Some(gpu::BlendState::ADDITIVE),
        };
        let depth_write = matches!(draw.blend, ShadeBlend::Opaque | ShadeBlend::AlphaToCoverage);
        let targets = format.map(|format| gpu::ColorTargetState { format, blend, write_mask: gpu::ColorWrites::COLOR });
        let (inputs, shadows) = (Inputs::layout(), ShadowInputs::layout());
        let layouts: &[&gpu::ShaderDataLayout] = if shadowed { &[&inputs, &shadows] } else { &[&inputs] };
        gpu.create_render_pipeline(gpu::RenderPipelineDesc {
            name: draw.vertex,
            data_layouts: layouts,
            vertex: shader.at(draw.vertex),
            vertex_fetches: &[],
            primitive: gpu::PrimitiveState { topology: gpu::PrimitiveTopology::TriangleList, ..Default::default() },
            depth_stencil: depth.then_some(gpu::DepthStencilState {
                format: DEPTH,
                depth_write_enabled: depth_write,
                depth_compare: gpu::CompareFunction::LessEqual,
                stencil: Default::default(),
                bias: Default::default(),
            }),
            fragment: (!draw.fragment.is_empty()).then(|| shader.at(draw.fragment)),
            color_targets: targets.as_slice(),
            multisample_state: gpu::MultisampleState { sample_count: samples, alpha_to_coverage: samples > 1 && draw.blend == ShadeBlend::AlphaToCoverage, ..Default::default() },
        })
    }
}

/// Pipelines on their way from the thread that makes them.
struct Coming {
    of: Box<[ShadeSoon]>,
    direct: Option<gpu::TextureFormat>,
    left: Vec<Kind>,
    made: Receiver<(Kind, gpu::RenderPipeline)>,
}

struct Program {
    source: &'static str,
    shader: gpu::Shader,
    passes: Vec<(Kind, gpu::RenderPipeline)>,
    coming: Option<Coming>,
}

impl Program {
    fn prepare(&mut self, gpu: &gpu::Context, kind: Kind) -> usize {
        if let Some(i) = self.passes.iter().position(|(k, _)| *k == kind) {
            return i;
        }
        // One under way is sooner waited for than made twice.
        while let Some(coming) = &mut self.coming
            && coming.left.contains(&kind)
        {
            let Ok((made, pipeline)) = coming.made.recv() else {
                coming.left.clear();
                break;
            };
            coming.left.retain(|k| *k != made);
            self.passes.push((made, pipeline));
            if made == kind {
                return self.passes.len() - 1;
            }
        }
        self.passes.push((kind, kind.pipeline(gpu, &self.shader)));
        self.passes.len() - 1
    }

    /// Have what the picture will come to made by a thread, once.
    fn ahead(&mut self, gpu: &Arc<gpu::Context>, of: &[ShadeSoon], direct: Option<gpu::TextureFormat>) {
        if let Some(coming) = &mut self.coming {
            while let Ok((kind, pipeline)) = coming.made.try_recv() {
                coming.left.retain(|k| *k != kind);
                self.passes.push((kind, pipeline));
            }
            if (*coming.of == *of && coming.direct == direct) || !coming.left.is_empty() {
                return;
            }
        }
        let mut left: Vec<Kind> = Vec::new();
        for s in of.iter() {
            let samples = if s.casts { 1 } else { supported_samples(gpu, s.samples) };
            let format = if samples == 1 && s.fxaa { COLOUR } else { direct.unwrap_or(COLOUR) };
            let kind = Kind { draw: s.draw, format: (!s.casts).then_some(format), depth: s.depth, samples, shadowed: s.shadowed && !s.casts };
            if !left.contains(&kind) && !self.passes.iter().any(|(k, _)| *k == kind) {
                left.push(kind);
            }
        }
        let (send, made) = channel();
        let (context, source, kinds) = (gpu.clone(), self.source, left.clone());
        let thread = std::thread::Builder::new().name("shaders".into()).spawn(move || {
            let shader = context.create_shader(gpu::ShaderDesc { source });
            for kind in kinds {
                if let Err(unsent) = send.send((kind, kind.pipeline(&context, &shader))) {
                    // The window went first.
                    let (_, mut pipeline) = unsent.0;
                    context.destroy_render_pipeline(&mut pipeline);
                    return;
                }
            }
        });
        // (Without a thread each is made when its draw comes.)
        if thread.is_err() {
            left.clear();
        }
        self.coming = Some(Coming { of: of.into(), direct, left, made });
    }

    fn destroy(mut self, gpu: &gpu::Context) {
        if let Some(coming) = self.coming.take() {
            self.passes.extend(coming.made.try_iter());
        }
        for (_, mut pipeline) in self.passes.drain(..) {
            gpu.destroy_render_pipeline(&mut pipeline);
        }
    }
}

/// The maps shadows are cast into.
struct ShadowMaps {
    size: u32,
    maps: u32,
    texture: gpu::Texture,
    view: gpu::TextureView,
    sampler: gpu::Sampler,
}

impl ShadowMaps {
    fn new(gpu: &gpu::Context, encoder: &mut gpu::CommandEncoder, size: u32, maps: u32) -> Self {
        let texture = gpu.create_texture(gpu::TextureDesc {
            name: "shadows",
            format: DEPTH,
            size: gpu::Extent { width: size * maps, height: size, depth: 1 },
            array_layer_count: 1,
            mip_level_count: 1,
            sample_count: 1,
            dimension: gpu::TextureDimension::D2,
            usage: gpu::TextureUsage::TARGET | gpu::TextureUsage::RESOURCE,
            external: None,
        });
        encoder.init_texture(texture);
        let view = gpu.create_texture_view(texture, gpu::TextureViewDesc { name: "shadows", format: DEPTH, dimension: gpu::ViewDimension::D2, subresources: &Default::default() });
        let sampler = gpu.create_sampler(gpu::SamplerDesc {
            name: "shadows",
            mag_filter: gpu::FilterMode::Linear,
            min_filter: gpu::FilterMode::Linear,
            compare: Some(gpu::CompareFunction::LessEqual),
            ..Default::default()
        });
        ShadowMaps { size, maps, texture, view, sampler }
    }

    fn destroy(self, gpu: &gpu::Context) {
        gpu.destroy_sampler(self.sampler);
        gpu.destroy_texture_view(self.view);
        gpu.destroy_texture(self.texture);
    }
}

/// Highest supported sample count up to `wanted`.
fn supported_samples(gpu: &gpu::Context, wanted: u32) -> u32 {
    if wanted <= 1 {
        return 1;
    }
    let mask = gpu.capabilities().sample_count_mask;
    [4, 2, 1].into_iter().find(|&n| n <= wanted && (mask & n) != 0).unwrap_or(1)
}

pub(super) struct Target {
    extent: gpu::Extent,
    samples: u32,
    format: gpu::TextureFormat,
    /// None when the picture goes straight into the window.
    colour: Option<(gpu::Texture, gpu::TextureView)>,
    /// Multisampled color attachment resolved into `direct` or `colour`.
    msaa: Option<(gpu::Texture, gpu::TextureView)>,
    /// None when the picture is flat and needs no depth buffer.
    depth: Option<(gpu::Texture, gpu::TextureView)>,
}

impl Target {
    fn new(gpu: &gpu::Context, encoder: &mut gpu::CommandEncoder, extent: gpu::Extent, direct: Option<gpu::TextureFormat>, depth: bool, samples: u32) -> Self {
        let format = direct.unwrap_or(COLOUR);
        let mut make = |name, format, sample_count, usage| {
            let texture = gpu.create_texture(gpu::TextureDesc {
                name,
                format,
                size: extent,
                array_layer_count: 1,
                mip_level_count: 1,
                sample_count,
                dimension: gpu::TextureDimension::D2,
                usage: gpu::TextureUsage::TARGET | usage,
                external: None,
            });
            encoder.init_texture(texture);
            let view = gpu.create_texture_view(texture, gpu::TextureViewDesc { name, format, dimension: gpu::ViewDimension::D2, subresources: &Default::default() });
            (texture, view)
        };
        Self {
            extent,
            samples,
            format,
            colour: direct.is_none().then(|| make("picture", COLOUR, 1, gpu::TextureUsage::RESOURCE)),
            msaa: (samples > 1).then(|| make("picture msaa", format, samples, gpu::TextureUsage::empty())),
            depth: depth.then(|| make("picture depth", DEPTH, samples, gpu::TextureUsage::empty())),
        }
    }

    pub(super) fn destroy(self, gpu: &gpu::Context) {
        for (texture, view) in self.colour.into_iter().chain(self.msaa).chain(self.depth) {
            gpu.destroy_texture_view(view);
            gpu.destroy_texture(texture);
        }
    }

    /// Bind the whole texture directly. Only the tile bounds reach the
    /// sampler. The normal image pipeline handles clipping and gamut.
    /// Larger pixels fill the bounds from the middle: what is over at the
    /// edges is cut evenly.
    pub(super) fn sprite(&self, surface: &PaintSurface, pixel: u32, smooth: bool, opacity: f32) -> (gpu::TextureView, PolychromeSprite) {
        let tile = AtlasTile {
            texture_id: AtlasTextureId { index: 0, kind: AtlasTextureKind::Polychrome },
            tile_id: TileId(0),
            padding: 0,
            bounds: Bounds { origin: Default::default(), size: size(DevicePixels(self.extent.width as i32), DevicePixels(self.extent.height as i32)) },
        };
        let mut bounds = surface.bounds;
        if pixel > 1 {
            let whole = size(self.extent.width * pixel, self.extent.height * pixel).map(|v| ScaledPixels(v as f32));
            bounds.origin.x -= ((whole.width - bounds.size.width) / 2.0).floor();
            bounds.origin.y -= ((whole.height - bounds.size.height) / 2.0).floor();
            bounds.size = whole;
        }
        let sprite = PolychromeSprite {
            order: surface.order,
            nearest: u32::from(pixel > 1 && !smooth),
            grayscale: false,
            opacity,
            bounds,
            content_mask: ContentMask { bounds: surface.content_mask.bounds.intersect(&surface.bounds) },
            corner_radii: Default::default(),
            tile,
        };
        (self.colour.expect("a picture with a texture of its own").1, sprite)
    }
}

/// Allocated on the first shaded picture. The window keeps the programs
/// for later frames and only as many textures as it currently needs.
#[derive(Default)]
pub(super) struct Pictures {
    programs: Vec<Program>,
    pub(super) targets: Vec<Target>,
    pub(super) retired: Vec<Target>,
    order: Vec<usize>,
    kept: Vec<Kept>,
    /// Shared triangle-list index buffer for four-corner quads: [0,1,2, 0,2,3, ...].
    quad_indices: Option<(gpu::Buffer, u32)>,
    fxaa: Option<Fxaa>,
    shadows: Option<ShadowMaps>,
    shadows_let_go: Vec<ShadowMaps>,
    let_go: Vec<gpu::Buffer>,
}

impl Pictures {
    pub(super) fn prepare(&mut self, scene: &Scene, gpu: &Arc<gpu::Context>, encoder: &mut gpu::CommandEncoder, belt: &mut BufferBelt, mut direct: Option<Direct>) {
        let mut slot = 0;
        for surface in &scene.surfaces {
            if let SurfaceFrame::Paint(picture, _) = &surface.frame {
                let [width, height] = match picture.render_size {
                    Some([rw, rh]) => [rw.max(1), rh.max(1)],
                    None => [surface.bounds.size.width, surface.bounds.size.height].map(|v| (v.0 as u32).div_ceil(picture.pixel.max(1))),
                };
                let extent = gpu::Extent { width, height, depth: 1 };
                // (Only ever the first: what is under everything else.)
                let direct = direct.take();
                let need_depth = picture.depth;
                let samples = supported_samples(gpu, picture.samples);
                let use_fxaa = samples == 1 && picture.fxaa && direct.is_some();
                let direct_fmt = if use_fxaa { None } else { direct.map(|d| d.format) };
                let fmt = direct_fmt.unwrap_or(COLOUR);
                let own_colour = direct_fmt.is_none();
                if slot == self.targets.len() {
                    self.targets.push(Target::new(gpu, encoder, extent, direct_fmt, need_depth, samples));
                } else if self.targets[slot].extent != extent
                    || self.targets[slot].colour.is_some() != own_colour
                    || self.targets[slot].depth.is_some() != need_depth
                    || self.targets[slot].samples != samples
                    || self.targets[slot].format != fmt
                {
                    self.retired.push(std::mem::replace(&mut self.targets[slot], Target::new(gpu, encoder, extent, direct_fmt, need_depth, samples)));
                }
                self.draw(gpu, encoder, belt, picture, slot, direct, use_fxaa);
                slot += 1;
            }
        }
        self.retired.extend(self.targets.drain(slot..));
        let let_go = &mut self.let_go;
        self.kept.retain_mut(|k| {
            if !std::mem::take(&mut k.used) {
                let_go.push(k.buffer);
                return false;
            }
            true
        });
    }

    fn quad_index_buffer(&mut self, gpu: &gpu::Context, quads: u32) -> gpu::BufferPiece {
        if let Some((buf, cap)) = self.quad_indices
            && cap >= quads
        {
            return buf.into();
        }
        let cap = quads.next_power_of_two().max(4096);
        let size = cap as u64 * 6 * 4;
        let buffer = gpu.create_buffer(gpu::BufferDesc { name: "quad indices", size, memory: gpu::Memory::Shared });
        // SAFETY: `buffer` holds `cap * 6` u32 indices and is unused by the GPU.
        let dst = unsafe { std::slice::from_raw_parts_mut(buffer.data().cast::<u32>(), cap as usize * 6) };
        for q in 0..cap {
            let v = q * 4;
            let o = q as usize * 6;
            dst[o] = v;
            dst[o + 1] = v + 1;
            dst[o + 2] = v + 2;
            dst[o + 3] = v;
            dst[o + 4] = v + 2;
            dst[o + 5] = v + 3;
        }
        gpu.sync_buffer(buffer);
        if let Some((old, _)) = self.quad_indices.replace((buffer, cap)) {
            self.let_go.push(old);
        }
        buffer.into()
    }

    /// Where a picture's unchanging data is on the GPU, copied there the
    /// first time.
    fn keep(&mut self, gpu: &gpu::Context, of: &Arc<[[f32; 4]]>) -> gpu::BufferPiece {
        let i = self.kept.iter().position(|k| Arc::ptr_eq(&k.of, of)).unwrap_or_else(|| {
            let size = std::mem::size_of_val::<[[f32; 4]]>(of);
            let buffer = gpu.create_buffer(gpu::BufferDesc { name: "kept", size: size as u64, memory: gpu::Memory::Shared });
            // SAFETY: a new buffer of this many bytes, that the GPU hasn't seen.
            unsafe { std::ptr::copy_nonoverlapping(of.as_ptr().cast::<u8>(), buffer.data(), size) };
            gpu.sync_buffer(buffer);
            self.kept.push(Kept { of: of.clone(), buffer, used: true });
            self.kept.len() - 1
        });
        self.kept[i].used = true;
        self.kept[i].buffer.into()
    }

    #[allow(clippy::too_many_arguments)]
    fn draw(&mut self, gpu: &Arc<gpu::Context>, encoder: &mut gpu::CommandEncoder, belt: &mut BufferBelt, picture: &ShadePicture, slot: usize, direct: Option<Direct>, use_fxaa: bool) {
        let index = self.programs.iter().position(|p| std::ptr::eq(p.source, picture.shader)).unwrap_or_else(|| {
            let shader = gpu.create_shader(gpu::ShaderDesc { source: picture.shader });
            self.programs.push(Program { source: picture.shader, shader, passes: Vec::new(), coming: None });
            self.programs.len() - 1
        });
        // SAFETY: a nonempty slice of four-float rows with no padding.
        let data = unsafe { belt.alloc_typed(&picture.data, gpu) };
        let kept = picture.kept.as_ref().filter(|k| !k.is_empty()).map_or(data, |k| self.keep(gpu, k));
        let cast = picture.shadows.iter().flat_map(|s| s.maps.iter().flat_map(|m| m.iter()));
        let max_quads = picture.draws.iter().chain(cast).filter(|d| d.quads).map(|d| d.count / 4).max().unwrap_or(0);
        let quad_buf = (max_quads > 0).then(|| self.quad_index_buffer(gpu, max_quads));
        if !picture.soon.is_empty() {
            self.programs[index].ahead(gpu, &picture.soon, direct.map(|d| d.format));
        }
        let shadows = picture.shadows.as_ref().filter(|s| s.size > 0 && !s.maps.is_empty());
        if let Some(shadows) = shadows {
            self.cast(gpu, encoder, index, shadows, Inputs { b_scene: data, b_kept: kept }, quad_buf);
        }
        let shadowed = self.shadows.as_ref().filter(|_| shadows.is_some()).map(|s| ShadowInputs { t_shadow: s.view, s_shadow: s.sampler });
        let target = &self.targets[slot];
        let (view, format) = if use_fxaa {
            match &target.colour {
                Some(own) => (own.1, COLOUR),
                None => return,
            }
        } else {
            match (direct, &target.colour) {
                (Some(d), _) => (d.view, d.format),
                (None, Some(own)) => (own.1, COLOUR),
                (None, None) => return,
            }
        };
        let depth = target.depth.is_some();
        let samples = target.samples;
        let program = &mut self.programs[index];
        self.order.clear();
        let mut last: Option<(ShadeDraw, usize)> = None;
        for &d in &picture.draws {
            let idx = match last {
                Some((p, idx)) if std::ptr::eq(p.vertex, d.vertex) && std::ptr::eq(p.fragment, d.fragment) && p.blend == d.blend => idx,
                _ => program.prepare(gpu, Kind { draw: d, format: Some(format), depth, samples, shadowed: shadowed.is_some() }),
            };
            last = Some((d, idx));
            self.order.push(idx);
        }
        let [r, g, b] = picture.ground;
        let color_target = match target.msaa {
            Some((_, msaa_view)) => gpu::RenderTarget { view: msaa_view, init_op: gpu::InitOp::Clear(gpu::TextureColor::Custom([r, g, b, 1.0])), finish_op: gpu::FinishOp::ResolveTo(view) },
            None => gpu::RenderTarget { view, init_op: gpu::InitOp::Clear(gpu::TextureColor::Custom([r, g, b, 1.0])), finish_op: gpu::FinishOp::Store },
        };
        let depth_stencil = target.depth.map(|(_, view)| gpu::RenderTarget { view, init_op: gpu::InitOp::Clear(gpu::TextureColor::White), finish_op: gpu::FinishOp::Discard });
        let mut pass = encoder.render_area("shaded picture", gpu::RenderTargetSet { colors: &[color_target], depth_stencil }, if use_fxaa { None } else { direct.and_then(|d| d.area) });
        let mut at = 0;
        while at < self.order.len() {
            let index = self.order[at];
            let mut draw_pass = pass.with(&program.passes[index].1);
            draw_pass.bind(0, &Inputs { b_scene: data, b_kept: kept });
            if let Some(shadowed) = &shadowed {
                draw_pass.bind(1, shadowed);
            }
            while self.order.get(at) == Some(&index) {
                let draw = &picture.draws[at];
                if draw.quads {
                    draw_pass.draw_indexed(quad_buf.expect("quad index buffer"), gpu::IndexType::U32, draw.count / 4 * 6, draw.first as i32, 0, 1);
                } else {
                    draw_pass.draw(draw.first, draw.count, 0, 1);
                }
                at += 1;
            }
        }
        drop(pass);
        if use_fxaa && let Some(d) = direct {
            let fxaa = self.fxaa.get_or_insert_with(|| Fxaa::new(gpu));
            let sampler = fxaa.sampler;
            let pipeline = fxaa.pipeline(gpu, d.format);
            let mut fxaa_pass = encoder.render_area(
                "fxaa",
                gpu::RenderTargetSet { colors: &[gpu::RenderTarget { view: d.view, init_op: gpu::InitOp::DontCare, finish_op: gpu::FinishOp::Store }], depth_stencil: None },
                d.area,
            );
            let mut draw_pass = fxaa_pass.with(pipeline);
            draw_pass.bind(0, &FxaaInputs { t_src: view, s_src: sampler });
            draw_pass.draw(0, 3, 0, 1);
        }
    }

    /// Draws the maps of depth the picture's shadows are read from.
    fn cast(&mut self, gpu: &gpu::Context, encoder: &mut gpu::CommandEncoder, program: usize, shadows: &ShadeShadows, inputs: Inputs, quads: Option<gpu::BufferPiece>) {
        let (size, maps) = (shadows.size, shadows.maps.len() as u32);
        if self.shadows.as_ref().is_none_or(|s| (s.size, s.maps) != (size, maps)) {
            self.shadows_let_go.extend(self.shadows.replace(ShadowMaps::new(gpu, encoder, size, maps)));
        }
        let Some(into) = &self.shadows else { return };
        let program = &mut self.programs[program];
        let kind = |draw| Kind { draw, format: None, depth: true, samples: 1, shadowed: false };
        for d in shadows.maps.iter().flat_map(|m| m.iter()) {
            program.prepare(gpu, kind(*d));
        }
        let mut pass = encoder.render(
            "shadows",
            gpu::RenderTargetSet { colors: &[], depth_stencil: Some(gpu::RenderTarget { view: into.view, init_op: gpu::InitOp::Clear(gpu::TextureColor::White), finish_op: gpu::FinishOp::Store }) },
        );
        for (n, map) in shadows.maps.iter().enumerate() {
            let x = n as u32 * size;
            for d in map.iter() {
                let index = program.prepare(gpu, kind(*d));
                let mut draw_pass = pass.with(&program.passes[index].1);
                draw_pass.set_viewport(&gpu::Viewport { x: x as f32, y: 0.0, w: size as f32, h: size as f32, depth: 0.0..1.0 });
                draw_pass.set_scissor_rect(&gpu::ScissorRect { x: x as i32, y: 0, w: size, h: size });
                draw_pass.bind(0, &inputs);
                match quads {
                    Some(quads) if d.quads => draw_pass.draw_indexed(quads, gpu::IndexType::U32, d.count / 4 * 6, d.first as i32, 0, 1),
                    _ => draw_pass.draw(d.first, d.count, 0, 1),
                }
            }
        }
    }

    pub(super) fn release(&mut self, gpu: &gpu::Context) {
        for maps in self.shadows_let_go.drain(..) {
            maps.destroy(gpu);
        }
        for target in self.retired.drain(..) {
            target.destroy(gpu);
        }
        for buffer in self.let_go.drain(..) {
            gpu.destroy_buffer(buffer);
        }
    }

    pub(super) fn destroy(&mut self, gpu: &gpu::Context) {
        self.retired.append(&mut self.targets);
        self.let_go.extend(self.kept.drain(..).map(|k| k.buffer));
        if let Some((buf, _)) = self.quad_indices.take() {
            self.let_go.push(buf);
        }
        self.shadows_let_go.extend(self.shadows.take());
        self.release(gpu);
        if let Some(fxaa) = self.fxaa.take() {
            fxaa.destroy(gpu);
        }
        for program in self.programs.drain(..) {
            program.destroy(gpu);
        }
    }
}
