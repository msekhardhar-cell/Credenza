// Blue, with a hint of the picture and waves over it.
vec3 backdrop(vec2 p) {
    float t = along(p, 160.0);
    vec3 c = t < 0.45 ? mix(background * 1.2, background, max(t / 0.45, 0.0))
        : mix(background, background / 1.55, min((t - 0.45) / 0.55, 1.0));
    float shown = 0.22 * presence * (1.0 - covered);
    if (shown > 0.0) c = mix(c, pictures(p, size), shown);
    return over(c, drawn(p), 1.0);
}
