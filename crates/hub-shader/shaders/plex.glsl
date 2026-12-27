// The whole picture, dimmed, lighter at the top right.
vec3 backdrop(vec2 p) {
    vec3 c = background;
    if (presence > 0.0) {
        float dim = ramp(along(p, 200.0), 0.0, 0.75, 1.0 - presence * 0.42, 1.0 - presence * 0.12);
        c = mix(pictures(p, size), background, dim);
    }
    return mix(c, background, covered * 0.7);
}
