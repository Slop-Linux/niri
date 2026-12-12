
void main() {
    niri_q = pc.instances.quads[v_instance];
    vec4 color = NIRI_MAIN;
    color = color * niri_alpha;
    if ((niri_q.flags & FLAG_TINT) != 0u)
        color = vec4(0.0, 0.2, 0.0, 0.2) + color * 0.8;
    out_color = color;
}
