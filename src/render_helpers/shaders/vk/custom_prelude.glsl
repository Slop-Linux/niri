layout(set = 0, binding = 0) uniform texture2D textures[];
layout(set = 0, binding = 1) uniform sampler samplers[4];

layout(location = 0) in vec2 v_coords;
layout(location = 1) flat in uint v_instance;
layout(location = 0) out vec4 out_color;

Quad niri_q;

vec4 niri_texture(uint t, vec2 uv) {
    uint slot = t & 0xffffffu;
    vec4 c = texture(nonuniformEXT(sampler2D(textures[slot], samplers[t >> 24])), uv);
    return color_convert(pc.colors, c, pc.colors.slot_colors[slot], pc.target);
}

mat3 niri_mat(vec4 r0, vec4 r1) {
    return mat3(vec3(r0.x, r1.x, 0.0), vec3(r0.y, r1.y, 0.0), vec3(r0.z, r1.z, 1.0));
}

#define texture2D niri_texture
#define niri_v_coords v_coords
#define niri_alpha niri_q.params0.w
#define niri_scale niri_q.params0.z
#define niri_progress niri_q.params1.x
#define niri_clamped_progress niri_q.params1.y

// Open and close.
#define niri_input_to_geo niri_mat(niri_q.a0, niri_q.a1)
#define niri_geo_size niri_q.params0.xy
#define niri_tex niri_q.tex0
#define niri_geo_to_tex niri_mat(niri_q.b0, niri_q.b1)
#define niri_random_seed niri_q.params1.z

// Resize.
#define niri_input_to_curr_geo niri_mat(niri_q.a0, niri_q.a1)
#define niri_curr_geo_to_prev_geo niri_mat(niri_q.color0, niri_q.color1)
#define niri_curr_geo_to_next_geo niri_mat(niri_q.radius1, niri_q.params2)
#define niri_curr_geo_size niri_q.params0.xy
#define niri_tex_prev niri_q.tex0
#define niri_geo_to_tex_prev niri_mat(niri_q.b0, niri_q.b1)
#define niri_tex_next niri_q.tex1
#define niri_geo_to_tex_next niri_mat(niri_q.c0, niri_q.c1)
#define niri_corner_radius niri_q.radius0
#define niri_clip_to_geometry niri_q.params1.z

float niri_rounding_alpha(vec2 coords, vec2 size, vec4 corner_radius) {
    vec2 center;
    float radius;

    if (coords.x < corner_radius.x && coords.y < corner_radius.x) {
        radius = corner_radius.x;
        center = vec2(radius, radius);
    } else if (size.x - corner_radius.y < coords.x && coords.y < corner_radius.y) {
        radius = corner_radius.y;
        center = vec2(size.x - radius, radius);
    } else if (size.x - corner_radius.z < coords.x && size.y - corner_radius.z < coords.y) {
        radius = corner_radius.z;
        center = vec2(size.x - radius, size.y - radius);
    } else if (coords.x < corner_radius.w && size.y - corner_radius.w < coords.y) {
        radius = corner_radius.w;
        center = vec2(radius, size.y - radius);
    } else {
        return 1.0;
    }

    float dist = distance(coords, center);
    float t = clamp((dist - radius) * niri_scale + 0.5, 0.0, 1.0);
    return 1.0 - t * t * (3.0 - 2.0 * t);
}

#line 1
