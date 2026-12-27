// The picture, or else green, fading out into the dark down to the middle.
const vec3 PANEL = vec3(18.0) / 255.0;
const vec3 GREEN = vec3(29.0, 90.0, 56.0) / 255.0;
const vec3 DARK_GREEN = vec3(18.0, 53.0, 35.0) / 255.0;

vec3 backdrop(vec2 p) {
    vec2 box = vec2(size.x, size.y * 0.56);
    if (p.y > box.y) return PANEL;
    float y = p.y / box.y;
    float shown = presence * (1.0 - covered);
    vec3 c = shown > 0.0 ? pictures(p, box) : PANEL;
    c = mix(mix(GREEN, DARK_GREEN, y), c, shown);
    return mix(c, PANEL, y < 0.45 ? ramp(y, 0.0, 0.45, 0.15, 0.55) : ramp(y, 0.45, 1.0, 0.55, 1.0));
}
