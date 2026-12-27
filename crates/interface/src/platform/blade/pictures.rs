//! Small scenes drawn on the GPU. Draw into a texture with its own
//! depth buffer, then show it as an ordinary image in painter order.
//! The shader sees pixels relative to the picture even if the window
//! clips it, moves it, or redraws only part of it.

use crate::{
    AtlasTextureId, AtlasTextureKind, AtlasTile, Bounds, ContentMask, DevicePixels, PaintSurface, PolychromeSprite, ScaledPixels, Scene, ShadeBlend, ShadeDraw, ShadePicture, SurfaceFrame, TileId,
    size,
};
use blade_graphics as gpu;
use blade_util::BufferBelt;
use std::sync::Arc;

const COLOUR: gpu::TextureFormat = gpu::TextureFormat::Rgba8Unorm;
const DEPTH: gpu::TextureFormat = gpu::TextureFormat::Depth32Float;

#[derive(blade_macros::ShaderData)]
struct Inputs {
    b_scene: gpu::BufferPiece,
    b_kept: gpu::BufferPiece,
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

struct Program {
    source: &'static str,
    shader: gpu::Shader,
    passes: Vec<(ShadeDraw, gpu::TextureFormat, bool, gpu::RenderPipeline)>,
}

impl Program {
    fn prepare(&mut self, gpu: &gpu::Context, draw: ShadeDraw, format: gpu::TextureFormat, depth: bool) -> usize {
        use gpu::ShaderData as _;
        // Counts change with the picture's size and the amount in view.
        if let Some(i) = self.passes.iter().position(|(d, f, dp, _)| (d.vertex, d.fragment, d.blend, *f, *dp) == (draw.vertex, draw.fragment, draw.blend, format, depth)) {
            return i;
        }
        let blend = match draw.blend {
            ShadeBlend::Opaque => None,
            ShadeBlend::Alpha => Some(gpu::BlendState::ALPHA_BLENDING),
            ShadeBlend::Additive => Some(gpu::BlendState::ADDITIVE),
        };
        let pipeline = gpu.create_render_pipeline(gpu::RenderPipelineDesc {
            name: draw.vertex,
            data_layouts: &[&Inputs::layout()],
            vertex: self.shader.at(draw.vertex),
            vertex_fetches: &[],
            primitive: gpu::PrimitiveState { topology: gpu::PrimitiveTopology::TriangleList, ..Default::default() },
            depth_stencil: depth.then_some(gpu::DepthStencilState {
                format: DEPTH,
                depth_write_enabled: draw.blend == ShadeBlend::Opaque,
                depth_compare: gpu::CompareFunction::LessEqual,
                stencil: Default::default(),
                bias: Default::default(),
            }),
            fragment: Some(self.shader.at(draw.fragment)),
            color_targets: &[gpu::ColorTargetState { format, blend, write_mask: gpu::ColorWrites::COLOR }],
            multisample_state: gpu::MultisampleState::default(),
        });
        self.passes.push((draw, format, depth, pipeline));
        self.passes.len() - 1
    }
}

pub(super) struct Target {
    extent: gpu::Extent,
    /// None when the picture goes straight into the window.
    colour: Option<(gpu::Texture, gpu::TextureView)>,
    /// None when the picture is flat and needs no depth buffer.
    depth: Option<(gpu::Texture, gpu::TextureView)>,
}

impl Target {
    fn new(gpu: &gpu::Context, encoder: &mut gpu::CommandEncoder, extent: gpu::Extent, direct: bool, depth: bool) -> Self {
        let mut make = |name, format, usage| {
            let texture = gpu.create_texture(gpu::TextureDesc {
                name,
                format,
                size: extent,
                array_layer_count: 1,
                mip_level_count: 1,
                sample_count: 1,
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
            colour: (!direct).then(|| make("picture", COLOUR, gpu::TextureUsage::RESOURCE)),
            depth: depth.then(|| make("picture depth", DEPTH, gpu::TextureUsage::empty())),
        }
    }

    pub(super) fn destroy(self, gpu: &gpu::Context) {
        for (texture, view) in self.colour.into_iter().chain(self.depth) {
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
    let_go: Vec<gpu::Buffer>,
}

impl Pictures {
    pub(super) fn prepare(&mut self, scene: &Scene, gpu: &gpu::Context, encoder: &mut gpu::CommandEncoder, belt: &mut BufferBelt, mut direct: Option<Direct>) {
        let mut slot = 0;
        for surface in &scene.surfaces {
            if let SurfaceFrame::Paint(picture, _) = &surface.frame {
                let [width, height] = [surface.bounds.size.width, surface.bounds.size.height].map(|v| (v.0 as u32).div_ceil(picture.pixel.max(1)));
                let extent = gpu::Extent { width, height, depth: 1 };
                // (Only ever the first: what is under everything else.)
                let direct = direct.take();
                let need_depth = picture.depth;
                if slot == self.targets.len() {
                    self.targets.push(Target::new(gpu, encoder, extent, direct.is_some(), need_depth));
                } else if self.targets[slot].extent != extent || self.targets[slot].colour.is_some() == direct.is_some() || self.targets[slot].depth.is_some() != need_depth {
                    self.retired.push(std::mem::replace(&mut self.targets[slot], Target::new(gpu, encoder, extent, direct.is_some(), need_depth)));
                }
                self.draw(gpu, encoder, belt, picture, slot, direct);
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

    fn draw(&mut self, gpu: &gpu::Context, encoder: &mut gpu::CommandEncoder, belt: &mut BufferBelt, picture: &ShadePicture, slot: usize, direct: Option<Direct>) {
        let index = self.programs.iter().position(|p| std::ptr::eq(p.source, picture.shader)).unwrap_or_else(|| {
            let shader = gpu.create_shader(gpu::ShaderDesc { source: picture.shader });
            self.programs.push(Program { source: picture.shader, shader, passes: Vec::new() });
            self.programs.len() - 1
        });
        // SAFETY: a nonempty slice of four-float rows with no padding.
        let data = unsafe { belt.alloc_typed(&picture.data, gpu) };
        let kept = picture.kept.as_ref().filter(|k| !k.is_empty()).map_or(data, |k| self.keep(gpu, k));
        let max_quads = picture.draws.iter().filter(|d| d.quads).map(|d| d.count / 4).max().unwrap_or(0);
        let quad_buf = (max_quads > 0).then(|| self.quad_index_buffer(gpu, max_quads));
        let target = &self.targets[slot];
        let (view, format) = match (direct, &target.colour) {
            (Some(d), _) => (d.view, d.format),
            (None, Some(own)) => (own.1, COLOUR),
            (None, None) => return,
        };
        let depth = target.depth.is_some();
        let program = &mut self.programs[index];
        self.order.clear();
        let mut last: Option<(ShadeDraw, usize)> = None;
        for &d in &picture.draws {
            let idx = match last {
                Some((p, idx)) if std::ptr::eq(p.vertex, d.vertex) && std::ptr::eq(p.fragment, d.fragment) && p.blend == d.blend => idx,
                _ => program.prepare(gpu, d, format, depth),
            };
            last = Some((d, idx));
            self.order.push(idx);
        }
        let [r, g, b] = picture.ground;
        let depth_stencil = target.depth.map(|(_, view)| gpu::RenderTarget { view, init_op: gpu::InitOp::Clear(gpu::TextureColor::White), finish_op: gpu::FinishOp::Discard });
        let mut pass = encoder.render_area(
            "shaded picture",
            gpu::RenderTargetSet {
                colors: &[gpu::RenderTarget { view, init_op: gpu::InitOp::Clear(gpu::TextureColor::Custom([r, g, b, 1.0])), finish_op: gpu::FinishOp::Store }],
                depth_stencil,
            },
            direct.and_then(|d| d.area),
        );
        let mut at = 0;
        while at < self.order.len() {
            let index = self.order[at];
            let mut draw_pass = pass.with(&program.passes[index].3);
            draw_pass.bind(0, &Inputs { b_scene: data, b_kept: kept });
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
    }

    pub(super) fn release(&mut self, gpu: &gpu::Context) {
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
        self.release(gpu);
        for mut program in self.programs.drain(..) {
            for (_, _, _, pipeline) in &mut program.passes {
                gpu.destroy_render_pipeline(pipeline);
            }
        }
    }
}
