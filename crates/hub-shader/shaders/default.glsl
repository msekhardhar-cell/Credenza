// Dark at the left and the bottom, where the text is, and at the right for a list.
vec3 backdrop(vec2 p) {
    vec2 q = p / size;
    vec3 c = background;
    if (presence < 1.0) {
        // Without a picture, a faint glow.
        c = mix(surface, background, clamp(length(p - size * 0.5) / (length(size) * 0.5), 0.0, 1.0));
    }
    if (presence <= 0.0) return c;
    float side = q.x < 0.35 ? ramp(q.x, 0.0, 0.35, 0.96, 0.8)
        : q.x < 0.58 ? ramp(q.x, 0.35, 0.58, 0.8, scrim * 0.6)
        : q.x < 0.82 ? ramp(q.x, 0.58, 0.82, scrim * 0.6, scrim * 1.25)
        : ramp(q.x, 0.82, 1.0, scrim * 1.25, scrim * 1.4);
    float top = ramp(q.y, 0.0, 0.25, 0.7, 0.0);
    float bottom = ramp(q.y, 0.55, 1.0, 0.0, 0.85);
    float left = (1.0 - min(side, 1.0)) * (1.0 - top) * (1.0 - bottom) * (1.0 - covered * 0.75);
    return mix(c, mix(background, pictures(p, size), left), presence);
}
