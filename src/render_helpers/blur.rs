use std::cmp::max;
use std::iter::{once, zip};

use anyhow::{ensure, Context as _};
use smithay::backend::allocator::Fourcc;
use smithay::backend::renderer::vulkan::{VulkanError, VulkanFrame, VulkanRenderer, VulkanTexture};
use smithay::backend::renderer::{Color32F, ContextId, Renderer as _, Texture as _};
use smithay::utils::{Buffer, Size};

use super::vk::{self, NiriQuad, KIND_BLUR_DOWN, KIND_BLUR_UP};

/// Dual Kawase blur.
#[derive(Debug)]
pub struct Blur {
    /// Context ID of the renderer that created the textures.
    renderer_context_id: ContextId<VulkanTexture>,
    /// Output texture followed by intermediate textures, large to small.
    ///
    /// Created lazily and stored here to avoid recreating blur textures frequently.
    textures: Vec<VulkanTexture>,
}

#[derive(Debug, Default, Clone, Copy, PartialEq)]
pub struct BlurOptions {
    pub passes: u8,
    pub offset: f64,
}

impl From<niri_config::Blur> for BlurOptions {
    fn from(config: niri_config::Blur) -> Self {
        Self {
            passes: config.passes,
            offset: config.offset,
        }
    }
}

impl Blur {
    pub fn new(renderer: &mut VulkanRenderer) -> Option<Self> {
        Some(Self {
            renderer_context_id: renderer.context_id(),
            textures: Vec::new(),
        })
    }

    pub fn context_id(&self) -> ContextId<VulkanTexture> {
        self.renderer_context_id.clone()
    }

    pub fn prepare_textures(
        &mut self,
        mut create_texture: impl FnMut(Fourcc, Size<i32, Buffer>) -> Result<VulkanTexture, VulkanError>,
        source: &VulkanTexture,
        options: BlurOptions,
    ) -> anyhow::Result<()> {
        let _span = tracy_client::span!("Blur::prepare_textures");

        let passes = options.passes.clamp(1, 31) as usize;
        let size = source.size();

        if let Some(output) = self.textures.first_mut() {
            let old_size = output.size();
            if old_size != size {
                trace!(
                    "recreating textures: output size changed from {} × {} to {} × {}",
                    old_size.w,
                    old_size.h,
                    size.w,
                    size.h
                );
                self.textures.clear();
            } else if !output.is_unique_reference() {
                debug!("recreating textures: not unique",);
                // We only need to recreate the output texture here, but this case shouldn't really
                // happen anyway, and this is simpler.
                self.textures.clear();
            }
        }

        // Create any missing textures.
        let mut w = size.w;
        let mut h = size.h;
        for i in 0..=passes {
            let size = Size::new(w, h);
            w = max(1, w / 2);
            h = max(1, h / 2);

            if self.textures.len() > i {
                // This texture already exists.
                continue;
            }

            // debug!("creating texture for step {i} sized {w} × {h}");

            let texture: VulkanTexture =
                // FP16: the downsample chain of a large radius bands in 8 bits on the 10-bit panel.
                create_texture(Fourcc::Abgr16161616f, size).context("error creating texture")?;
            self.textures.push(texture);
        }

        // Drop any no longer needed textures.
        self.textures.drain(passes + 1..);

        Ok(())
    }

    /// Records the blur passes of `source` into `frame` and returns the blurred texture. The
    /// frame draws into its own target again afterwards.
    pub fn render(
        &mut self,
        frame: &mut VulkanFrame<'_, '_>,
        source: &VulkanTexture,
        options: BlurOptions,
    ) -> anyhow::Result<VulkanTexture> {
        let _span = tracy_client::span!("Blur::render");
        trace!("rendering blur");

        ensure!(
            frame.renderer_mut().context_id() == self.renderer_context_id,
            "wrong renderer"
        );

        let passes = options.passes.clamp(1, 31) as usize;
        let size = source.size();

        ensure!(
            self.textures.len() == passes + 1,
            "wrong textures len: expected {}, got {}",
            passes + 1,
            self.textures.len()
        );
        ensure!(
            self.textures[0].size() == size,
            "wrong output texture size: expected {size:?}, got {:?}",
            self.textures[0].size()
        );

        // The passes stay in the source's colour description.
        let color = frame.renderer_mut().texture_color(source);
        for texture in &self.textures {
            frame.renderer_mut().set_texture_color(texture, color);
        }

        let pipeline = vk::pipelines(frame.renderer_mut()).quad;
        let offset = options.offset as f32;
        let pass = |frame: &mut VulkanFrame<'_, '_>,
                        kind: u32,
                        src: &VulkanTexture,
                        dst: &VulkanTexture,
                        half_pixel: [f32; 2]|
         -> Result<(), VulkanError> {
            let dst_size = dst.size();
            frame.begin_offscreen(dst, Some(Color32F::TRANSPARENT))?;
            let rect = [0., 0., dst_size.w as f32, dst_size.h as f32];
            let quad = NiriQuad {
                kind,
                rect,
                area: rect,
                tex0: vk::texture_ref(src),
                params1: [half_pixel[0], half_pixel[1], offset, 0.],
                ..Default::default()
            };
            frame.draw_instance(pipeline, &quad, &[src]);
            Ok(())
        };

        // During downsampling, half_pixel is half of the destination pixel.
        let src = once(source).chain(&self.textures[1..]);
        for (src, dst) in zip(src, &self.textures[1..]) {
            let s = dst.size();
            pass(frame, KIND_BLUR_DOWN, src, dst, [0.5 / s.w as f32, 0.5 / s.h as f32])?;
        }

        // During upsampling, half_pixel is half of the source pixel.
        let src = self.textures.iter().rev();
        let dst = self.textures.iter().rev().skip(1);
        for (src, dst) in zip(src, dst) {
            let s = src.size();
            pass(frame, KIND_BLUR_UP, src, dst, [0.5 / s.w as f32, 0.5 / s.h as f32])?;
        }

        frame.end_offscreen();

        Ok(self.textures[0].clone())
    }
}
