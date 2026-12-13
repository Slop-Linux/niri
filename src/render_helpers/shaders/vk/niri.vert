#version 460
#extension GL_GOOGLE_include_directive : require
#include "color.glsl"
#include "common.glsl"

layout(location = 0) out vec2 v_coords;
layout(location = 1) flat out uint v_instance;

void main() {
    Quad q = pc.instances.quads[gl_InstanceIndex];
    vec2 corner = vec2(gl_VertexIndex & 1, gl_VertexIndex >> 1);
    vec3 pos = vec3(q.rect.xy + corner * q.rect.zw, 1.0);
    v_coords = (pos.xy - q.area.xy) / q.area.zw;
    v_instance = gl_InstanceIndex;
    gl_Position = vec4(dot(pc.proj_x.xyz, pos), dot(pc.proj_y.xyz, pos), 0.0, 1.0);
}
