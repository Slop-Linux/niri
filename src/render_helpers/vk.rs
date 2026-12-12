//! niri's pipeline on the Vulkan renderer: one uber shader (`shaders/vk/niri.frag`) drawing
//! [`NiriQuad`] instances.

use glam::Mat3;
use smithay::backend::renderer::vulkan::{
    build_texture_mat, VulkanFrame, VulkanPipeline, VulkanRenderer, VulkanTexture,
};
use smithay::backend::renderer::Texture as _;
use smithay::backend::renderer::DebugFlags;
use smithay::utils::{Buffer, Physical, Rectangle, Transform};

pub const KIND_BORDER: u32 = 1;
pub const KIND_SHADOW: u32 = 2;
pub const KIND_RESIZE: u32 = 3;
pub const KIND_TEXTURE: u32 = 4;
pub const KIND_BLUR_DOWN: u32 = 5;
pub const KIND_BLUR_UP: u32 = 6;
pub const KIND_CUSTOM: u32 = 7;

pub const FLAG_TINT: u32 = 1;
pub const FLAG_NO_ALPHA: u32 = 2;
pub const FLAG_CLIP: u32 = 4;
pub const FLAG_POSTPROCESS: u32 = 8;
pub const FLAG_FADE: u32 = 16;

/// Sampler index (linear min and mag) in the high byte of a texture reference.
pub const LINEAR: u32 = 3 << 24;

/// One quad of the niri pipeline. Must match `struct Quad` in `shaders/vk/common.glsl`.
#[repr(C)]
#[derive(Debug, Clone, Copy, Default)]
pub struct NiriQuad {
    pub rect: [f32; 4],
    pub area: [f32; 4],
    pub a: [[f32; 4]; 2],
    pub b: [[f32; 4]; 2],
    pub c: [[f32; 4]; 2],
    pub color0: [f32; 4],
    pub color1: [f32; 4],
    pub radius0: [f32; 4],
    pub radius1: [f32; 4],
    /// geo_size.xy, scale, alpha
    pub params0: [f32; 4],
    pub params1: [f32; 4],
    pub params2: [f32; 4],
    pub kind: u32,
    pub tex0: u32,
    pub tex1: u32,
    pub flags: u32,
}

/// The two affine rows of a 2D homogeneous matrix.
pub fn rows(m: Mat3) -> [[f32; 4]; 2] {
    let r0 = m.row(0);
    let r1 = m.row(1);
    [[r0.x, r0.y, r0.z, 0.], [r1.x, r1.y, r1.z, 0.]]
}

pub fn texture_ref(texture: &VulkanTexture) -> u32 {
    texture.slot() | LINEAR
}

#[derive(Debug)]
pub struct NiriPipelines {
    pub quad: VulkanPipeline,
}

fn spirv(bytes: &[u8]) -> Vec<u32> {
    bytes
        .chunks_exact(4)
        .map(|word| u32::from_le_bytes(word.try_into().unwrap()))
        .collect()
}

pub fn init(renderer: &mut VulkanRenderer) {
    let quad = renderer
        .create_pipeline(
            &spirv(include_bytes!(concat!(env!("OUT_DIR"), "/niri.vert.spv"))),
            &spirv(include_bytes!(concat!(env!("OUT_DIR"), "/niri.frag.spv"))),
            true,
        )
        .expect("creating the niri pipeline");
    renderer.user_data().insert_if_missing(|| NiriPipelines { quad });
}

pub fn pipelines(renderer: &VulkanRenderer) -> &NiriPipelines {
    renderer
        .user_data()
        .get()
        .expect("vk::init() must be called when creating the renderer")
}

/// Element area in drawing space such that `src` (in the element's unit space) maps onto `dest`.
pub fn area(src: Rectangle<f64, Buffer>, dest: Rectangle<i32, Physical>) -> [f32; 4] {
    let w = dest.size.w as f64 / src.size.w;
    let h = dest.size.h as f64 / src.size.h;
    [
        (dest.loc.x as f64 - src.loc.x * w) as f32,
        (dest.loc.y as f64 - src.loc.y * h) as f32,
        w as f32,
        h as f32,
    ]
}

/// Appends `quad` over every damage rectangle (relative to `dest`), clamped to `dest`.
pub fn draw(
    frame: &mut VulkanFrame<'_, '_>,
    pipeline: VulkanPipeline,
    mut quad: NiriQuad,
    dest: Rectangle<i32, Physical>,
    damage: &[Rectangle<i32, Physical>],
    textures: &[&VulkanTexture],
) {
    if frame.debug_flags().contains(DebugFlags::TINT) {
        quad.flags |= FLAG_TINT;
    }
    for rect in damage {
        let loc = rect
            .loc
            .constrain(Rectangle::from_extremities((0, 0), dest.size.to_point()));
        let size = rect
            .size
            .clamp((0, 0), (dest.size.to_point() - loc).to_size());
        if size.w <= 0 || size.h <= 0 {
            continue;
        }
        quad.rect = [
            (dest.loc.x + loc.x) as f32,
            (dest.loc.y + loc.y) as f32,
            size.w as f32,
            size.h as f32,
        ];
        frame.draw_instance(pipeline, &quad, textures);
    }
}

/// A [`KIND_TEXTURE`] quad sampling `src` of `texture` (in buffer space, with `src_transform`)
/// over `dest`, like `Frame::render_texture_from_to`.
pub fn texture_quad(
    texture: &VulkanTexture,
    src: Rectangle<f64, Buffer>,
    dest: Rectangle<i32, Physical>,
    src_transform: Transform,
    alpha: f32,
) -> NiriQuad {
    let tex_mat = build_texture_mat(src, dest, texture.size(), src_transform);
    let mut tex_mat = Mat3::from_cols_array(AsRef::<[f32; 9]>::as_ref(&tex_mat));
    if texture.is_y_inverted() {
        tex_mat = Mat3::from_cols_array(&[1., 0., 0., 0., -1., 0., 0., 1., 1.]) * tex_mat;
    }
    // v is normalized over dest; the texture matrix takes pixels relative to dest.
    let a = tex_mat * Mat3::from_scale(glam::Vec2::new(dest.size.w as f32, dest.size.h as f32));
    NiriQuad {
        kind: KIND_TEXTURE,
        area: [
            dest.loc.x as f32,
            dest.loc.y as f32,
            dest.size.w as f32,
            dest.size.h as f32,
        ],
        a: rows(a),
        tex0: texture_ref(texture),
        params0: [0., 0., 1., alpha],
        ..Default::default()
    }
}
