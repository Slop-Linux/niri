// Interface shared with smithay's Vulkan renderer: set 0 holds the bindless texture array and its
// samplers, the push constants hold the projection rows and the address of the draw's instances.
#extension GL_EXT_buffer_reference : require
#extension GL_EXT_scalar_block_layout : require
#extension GL_EXT_nonuniform_qualifier : require

#define KIND_BORDER 1u
#define KIND_SHADOW 2u
#define KIND_RESIZE 3u
#define KIND_TEXTURE 4u
#define KIND_BLUR_DOWN 5u
#define KIND_BLUR_UP 6u
#define KIND_CUSTOM 7u

#define FLAG_TINT 1u
#define FLAG_NO_ALPHA 2u
#define FLAG_CLIP 4u
#define FLAG_POSTPROCESS 8u
#define FLAG_FADE 16u

// Must match `NiriQuad` in render_helpers/vk.rs.
struct Quad {
    vec4 rect;      // drawn quad, drawing space
    vec4 area;      // element area; v = (pos - area.xy) / area.zw
    vec4 a0, a1;    // affine rows of matrix A
    vec4 b0, b1;    // affine rows of matrix B
    vec4 c0, c1;    // affine rows of matrix C
    vec4 color0;
    vec4 color1;
    vec4 radius0;
    vec4 radius1;
    vec4 params0;   // geo_size.xy, scale, alpha
    vec4 params1;
    vec4 params2;
    uint kind;
    uint tex0;      // slot (low 24 bits) | sampler (high 8 bits)
    uint tex1;
    uint flags;
};

layout(buffer_reference, scalar, buffer_reference_align = 16) readonly buffer Quads {
    Quad quads[];
};

layout(push_constant, scalar) uniform Push {
    vec4 proj_x;
    vec4 proj_y;
    Quads instances;
    Colors colors;
    // Colour id of the image drawn into.
    uint target;
} pc;
