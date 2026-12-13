#version 460
#extension GL_GOOGLE_include_directive : require
#include "color.glsl"
#include "common.glsl"

layout(set = 0, binding = 0) uniform texture2D textures[];
layout(set = 0, binding = 1) uniform sampler samplers[4];

layout(location = 0) in vec2 v_coords;
layout(location = 1) flat in uint v_instance;
layout(location = 0) out vec4 out_color;

float niri_scale;

// Samples in the description of the image drawn into.
vec4 tex(uint t, vec2 uv) {
    uint slot = t & 0xffffffu;
    vec4 c = texture(nonuniformEXT(sampler2D(textures[slot], samplers[t >> 24])), uv);
    return color_convert(pc.colors, c, pc.colors.slot_colors[slot], pc.target);
}

vec2 apply(vec4 r0, vec4 r1, vec2 p) {
    vec3 h = vec3(p, 1.0);
    return vec2(dot(r0.xyz, h), dot(r1.xyz, h));
}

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

// ---- Border gradient ----

vec4 premul_rect(vec4 color) {
    color.rgb *= color.a;
    return color;
}

vec4 premul_lch(vec4 color) {
    color.xy *= color.a;
    return color;
}

vec4 unpremul_rect(vec4 color) {
    if (color.a == 0.0)
        return color;
    color.rgb /= color.a;
    return color;
}

vec4 unpremul_lch(vec4 color) {
    if (color.a == 0.0)
        return color;
    color.xy /= color.a;
    return color;
}

vec4 premul_mix_unpremul_rect(vec4 color1, vec4 color2, float ratio) {
    return unpremul_rect(mix(premul_rect(color1), premul_rect(color2), ratio));
}

vec4 premul_mix_unpremul_lch(vec4 color1, vec4 color2, float ratio) {
    return unpremul_lch(mix(premul_lch(color1), premul_lch(color2), ratio));
}

vec3 srgb_to_linear(vec3 color) {
    return pow(color, vec3(2.2));
}

vec3 linear_to_srgb(vec3 color) {
    return pow(color, vec3(1.0 / 2.2));
}

vec3 lab_to_lch(vec3 color) {
    float c = sqrt(pow(color.y, 2.0) + pow(color.z, 2.0));
    float h = degrees(atan(color.z, color.y));
    h += h <= 0.0 ? 360.0 : 0.0;
    return vec3(color.x, c, h);
}

vec3 lch_to_lab(vec3 color) {
    float a = color.y * clamp(cos(radians(color.z)), -1.0, 1.0);
    float b = color.y * clamp(sin(radians(color.z)), -1.0, 1.0);
    return vec3(color.x, a, b);
}

vec3 linear_to_oklab(vec3 color) {
    mat3 rgb_to_lms = mat3(
        vec3(0.4122214708, 0.5363325363, 0.0514459929),
        vec3(0.2119034982, 0.6806995451, 0.1073969566),
        vec3(0.0883024619, 0.2817188376, 0.6299787005)
    );
    mat3 lms_to_oklab = mat3(
        vec3(0.2104542553, 0.7936177850, -0.0040720468),
        vec3(1.9779984951, -2.4285922050, 0.4505937099),
        vec3(0.0259040371, 0.7827717662, -0.8086757660)
    );
    vec3 lms = color * rgb_to_lms;
    lms = pow(lms, vec3(1.0 / 3.0));
    return lms * lms_to_oklab;
}

vec3 oklab_to_linear(vec3 color) {
    mat3 oklab_to_lms = mat3(
        vec3(1.0, 0.3963377774, 0.2158037573),
        vec3(1.0, -0.1055613458, -0.0638541728),
        vec3(1.0, -0.0894841775, -1.2914855480)
    );
    mat3 lms_to_rgb = mat3(
        vec3(4.0767416621, -3.3077115913, 0.2309699292),
        vec3(-1.2684380046, 2.6097574011, -0.3413193965),
        vec3(-0.0041960863, -0.7034186147, 1.7076147010)
    );
    vec3 lms = color * oklab_to_lms;
    lms = pow(lms, vec3(3.0));
    return lms * lms_to_rgb;
}

vec4 color_mix(vec4 color1, vec4 color2, float color_ratio, float colorspace, float hue_interpolation) {
    vec4 color_out;

    if (colorspace == 0.0) {
        return mix(premul_rect(color1), premul_rect(color2), color_ratio);
    }

    color1.rgb = srgb_to_linear(color1.rgb);
    color2.rgb = srgb_to_linear(color2.rgb);

    if (colorspace == 1.0) {
        color_out = premul_mix_unpremul_rect(color1, color2, color_ratio);
    } else if (colorspace == 2.0) {
        color1.xyz = linear_to_oklab(color1.rgb);
        color2.xyz = linear_to_oklab(color2.rgb);
        color_out = premul_mix_unpremul_rect(color1, color2, color_ratio);
        color_out.rgb = oklab_to_linear(color_out.xyz);
    } else {
        color1.xyz = lab_to_lch(linear_to_oklab(color1.rgb));
        color2.xyz = lab_to_lch(linear_to_oklab(color2.rgb));
        color_out = premul_mix_unpremul_lch(color1, color2, color_ratio);

        float min_hue = min(color1.z, color2.z);
        float max_hue = max(color1.z, color2.z);
        float path_direct_distance = (max_hue - min_hue) * color_ratio;
        float path_mod_distance = (360.0 - max_hue + min_hue) * color_ratio;

        float path_mod = color1.z == min_hue ? mod(color1.z - path_mod_distance, 360.0)
                                             : mod(color1.z + path_mod_distance, 360.0);
        float path_direct = color1.z == min_hue ? color1.z + path_direct_distance
                                                : color1.z - path_direct_distance;

        if (hue_interpolation == 0.0) {
            color_out.z = max_hue - min_hue > 360.0 - max_hue + min_hue ? path_mod : path_direct;
        } else if (hue_interpolation == 1.0) {
            color_out.z = max_hue - min_hue <= 360.0 - max_hue + min_hue ? path_mod : path_direct;
        } else if (hue_interpolation == 2.0) {
            color_out.z = color1.z > color2.z ? path_mod : path_direct;
        } else {
            color_out.z = color1.z <= color2.z ? path_mod : path_direct;
        }
        color_out.rgb = clamp(oklab_to_linear(lch_to_lab(color_out.xyz)), 0.0, 1.0);
    }

    return premul_rect(vec4(linear_to_srgb(color_out.rgb), color_out.a));
}

vec4 border(Quad q) {
    vec2 geo_size = q.params0.xy;
    vec2 coords_geo = apply(q.a0, q.a1, v_coords);

    // Gradient.
    vec2 coords = coords_geo + q.params1.xy;
    vec2 grad_vec = q.params2.xy;
    if ((grad_vec.x < 0.0 && 0.0 <= grad_vec.y) || (0.0 <= grad_vec.x && grad_vec.y < 0.0))
        coords.x -= q.params1.z;
    float frac = dot(coords, grad_vec) / dot(grad_vec, grad_vec);
    if (grad_vec.y < 0.0)
        frac += 1.0;
    frac = clamp(frac, 0.0, 1.0);
    vec4 color = color_mix(q.color0, q.color1, frac, q.params2.z, q.params2.w);

    color *= niri_rounding_alpha(coords_geo, geo_size, q.radius0);

    float border_width = q.params1.w;
    if (border_width > 0.0) {
        coords_geo -= vec2(border_width);
        vec2 inner_geo_size = geo_size - vec2(border_width * 2.0);
        if (0.0 <= coords_geo.x && coords_geo.x <= inner_geo_size.x
                && 0.0 <= coords_geo.y && coords_geo.y <= inner_geo_size.y) {
            vec4 inner_radius = max(q.radius0 - vec4(border_width), 0.0);
            color *= 1.0 - niri_rounding_alpha(coords_geo, inner_geo_size, inner_radius);
        }
    }
    return color;
}

// ---- Shadow ----
// Based on: https://madebyevan.com/shaders/fast-rounded-rectangle-shadows/
// License: CC0 (http://creativecommons.org/publicdomain/zero/1.0/)

float gaussian(float x, float sigma) {
    const float pi = 3.141592653589793;
    return exp(-(x * x) / (2.0 * sigma * sigma)) / (sqrt(2.0 * pi) * sigma);
}

vec2 erf(vec2 x) {
    vec2 s = sign(x), a = abs(x);
    x = 1.0 + (0.278393 + (0.230389 + 0.078108 * (a * a)) * a) * a;
    x *= x;
    return s - s / (x * x);
}

float rounded_box_shadow_x(float x, float y, float sigma, float corner, vec2 half_size) {
    float delta = min(half_size.y - corner - abs(y), 0.0);
    float curved = half_size.x - corner + sqrt(max(0.0, corner * corner - delta * delta));
    vec2 integral = 0.5 + 0.5 * erf((x + vec2(-curved, curved)) * (sqrt(0.5) / sigma));
    return integral.y - integral.x;
}

float rounded_box_shadow(vec2 lower, vec2 upper, vec2 point, float sigma, float corner) {
    vec2 center = (lower + upper) * 0.5;
    vec2 half_size = (upper - lower) * 0.5;
    point -= center;

    float low = point.y - half_size.y;
    float high = point.y + half_size.y;
    float start = clamp(-3.0 * sigma, low, high);
    float end = clamp(3.0 * sigma, low, high);

    float step = (end - start) / 4.0;
    float y = start + step * 0.5;
    float value = 0.0;
    for (int i = 0; i < 4; i++) {
        value += rounded_box_shadow_x(point.x, point.y - y, sigma, corner, half_size) * gaussian(y, sigma) * step;
        y += step;
    }
    return value;
}

vec4 shadow(Quad q) {
    vec2 geo_size = q.params0.xy;
    vec2 coords_geo = apply(q.a0, q.a1, v_coords);
    vec2 coords_window_geo = apply(q.b0, q.b1, v_coords);
    float sigma = q.params1.z;

    float value;
    if (sigma < 0.1) {
        value = niri_rounding_alpha(coords_geo, geo_size, q.radius0);
    } else {
        value = rounded_box_shadow(vec2(0.0), geo_size, coords_geo, sigma, q.radius0.x);
    }
    vec4 color = q.color0 * value;

    vec2 window_geo_size = q.params1.xy;
    if (window_geo_size != vec2(0.0)) {
        if (0.0 <= coords_window_geo.x && coords_window_geo.x <= window_geo_size.x
                && 0.0 <= coords_window_geo.y && coords_window_geo.y <= window_geo_size.y) {
            color *= 1.0 - niri_rounding_alpha(coords_window_geo, window_geo_size, q.radius1);
        }
    }
    return color;
}

// ---- Resize crossfade ----

vec4 resize(Quad q) {
    vec2 size = q.params0.xy;
    vec2 coords_curr_geo = apply(q.a0, q.a1, v_coords);
    vec4 color_prev = tex(q.tex0, apply(q.b0, q.b1, coords_curr_geo));
    vec4 color_next = tex(q.tex1, apply(q.c0, q.c1, coords_curr_geo));
    vec4 color = mix(color_prev, color_next, q.params1.y);

    if (q.params1.z == 1.0) {
        if (coords_curr_geo.x < 0.0 || 1.0 < coords_curr_geo.x
                || coords_curr_geo.y < 0.0 || 1.0 < coords_curr_geo.y) {
            color = vec4(0.0);
        } else {
            color *= niri_rounding_alpha(coords_curr_geo * size, size, q.radius0);
        }
    }
    return color;
}

// ---- Textures with clip, fade and postprocess ----

float hash12(vec2 p) {
    vec3 p3 = fract(vec3(p.xyx) * 0.1031);
    p3 += dot(p3, p3.yzx + 33.33);
    return fract((p3.x + p3.y) * p3.z);
}

vec4 textured(Quad q) {
    vec2 uv = apply(q.a0, q.a1, v_coords);
    vec4 color = tex(q.tex0, uv);
    if ((q.flags & FLAG_NO_ALPHA) != 0u)
        color.a = 1.0;

    if ((q.flags & FLAG_POSTPROCESS) != 0u) {
        float saturation = q.params2.y;
        if (saturation != 1.0) {
            const vec3 w = vec3(0.2126, 0.7152, 0.0722);
            color.rgb = mix(vec3(dot(color.rgb, w)), color.rgb, saturation);
        }
        float noise = q.params2.x;
        if (noise > 0.0)
            color.rgb += (hash12(gl_FragCoord.xy) - 0.5) * noise;
        color = color + q.color1 * (1.0 - color.a);
    }

    if ((q.flags & FLAG_FADE) != 0u) {
        vec2 cutoff = q.params1.xy;
        if (cutoff.x < cutoff.y)
            color *= clamp((cutoff.y - uv.x) / (cutoff.y - cutoff.x), 0.0, 1.0);
    }

    if ((q.flags & FLAG_CLIP) != 0u) {
        vec2 geo_size = q.params0.xy;
        vec2 coords_geo = apply(q.b0, q.b1, uv);
        if (coords_geo.x < 0.0 || 1.0 < coords_geo.x || coords_geo.y < 0.0 || 1.0 < coords_geo.y)
            color = vec4(0.0);
        else
            color *= niri_rounding_alpha(coords_geo * geo_size, geo_size, q.radius0);
    }
    return color;
}

// ---- Dual Kawase blur ----

vec4 blur_down(Quad q) {
    vec2 o = q.params1.xy * q.params1.z;
    vec4 sum = tex(q.tex0, v_coords) * 4.0;
    sum += tex(q.tex0, v_coords + vec2(-o.x, -o.y));
    sum += tex(q.tex0, v_coords + vec2(o.x, -o.y));
    sum += tex(q.tex0, v_coords + vec2(-o.x, o.y));
    sum += tex(q.tex0, v_coords + vec2(o.x, o.y));
    return sum / 8.0;
}

vec4 blur_up(Quad q) {
    vec2 o = q.params1.xy * q.params1.z;
    vec4 sum = vec4(0.0);
    sum += tex(q.tex0, v_coords + vec2(-o.x * 2.0, 0.0));
    sum += tex(q.tex0, v_coords + vec2(o.x * 2.0, 0.0));
    sum += tex(q.tex0, v_coords + vec2(0.0, -o.y * 2.0));
    sum += tex(q.tex0, v_coords + vec2(0.0, o.y * 2.0));
    sum += tex(q.tex0, v_coords + vec2(-o.x, o.y)) * 2.0;
    sum += tex(q.tex0, v_coords + vec2(o.x, o.y)) * 2.0;
    sum += tex(q.tex0, v_coords + vec2(-o.x, -o.y)) * 2.0;
    sum += tex(q.tex0, v_coords + vec2(o.x, -o.y)) * 2.0;
    return sum / 12.0;
}

void main() {
    Quad q = pc.instances.quads[v_instance];
    niri_scale = q.params0.z;

    vec4 color;
    switch (q.kind) {
    // Border and shadow colours are sRGB.
    case KIND_BORDER: color = color_convert(pc.colors, border(q), 0u, pc.target); break;
    case KIND_SHADOW: color = color_convert(pc.colors, shadow(q), 0u, pc.target); break;
    case KIND_RESIZE: color = resize(q); break;
    case KIND_TEXTURE: color = textured(q); break;
    case KIND_BLUR_DOWN: out_color = blur_down(q); return;
    case KIND_BLUR_UP: out_color = blur_up(q); return;
    default: color = vec4(0.0); break;
    }

    color *= q.params0.w;
    if ((q.flags & FLAG_TINT) != 0u)
        color = vec4(0.0, 0.2, 0.0, 0.2) + color * 0.8;
    out_color = color;
}
