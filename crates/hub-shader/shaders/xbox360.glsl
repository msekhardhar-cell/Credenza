// Light, with a floor, and a hint of the picture over both.
vec3 backdrop(vec2 p) {
    float t = p.y / size.y;
    vec3 c = t < 0.6 ? mix(background * 1.08, background, t / 0.6)
        : mix(background, background / 1.12, (t - 0.6) / 0.4);
    c = over(c, drawn(p), 1.0 - covered * 0.65);
    float shown = 0.12 * presence * (1.0 - covered);
    if (shown > 0.0) c = mix(c, pictures(p, size), shown);
    return c;
}
