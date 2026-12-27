// The picture at the top right, fading into the background.
vec3 backdrop(vec2 p) {
    vec2 box = size * vec2(0.74, 0.72);
    vec2 at = p - vec2(size.x - box.x, 0.0);
    float shown = presence * (1.0 - covered);
    if (shown <= 0.0 || at.x < 0.0 || at.y > box.y) return background;
    vec2 q = at / box;
    float side = q.x < 0.22 ? ramp(q.x, 0.0, 0.22, 1.0, 0.72) : ramp(q.x, 0.22, 0.6, 0.72, 0.0);
    float down = q.y < 0.25 ? ramp(q.y, 0.0, 0.25, 0.55, 0.0) : ramp(q.y, 0.55, 1.0, 0.0, 1.0);
    return mix(background, pictures(at, box), (1.0 - side) * (1.0 - down) * shown);
}
