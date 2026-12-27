// The wave, from the left to the right behind the cover.

float height(float x) {
    return texture(wave, vec2(x, 0.5)).r;
}

void main() {
    vec2 at = vec2(uv.x, 1.0 - uv.y) * size;
    float middle = cover.y + cover.w * 0.5;
    float reach = middle * 0.8;
    // It gets calm towards the sides.
    float calm = sin(uv.x * TAU * 0.5);
    float step = 1.0 / 512.0;
    float here = height(uv.x) * calm * reach;
    float slope = (height(uv.x + step) - height(uv.x - step)) * calm * reach / (2.0 * step * size.x);
    // Nearly the distance to the line, also where it is steep.
    float distance = abs(middle - at.y - here) / sqrt(1.0 + slope * slope);

    float line = clamp(1.8 - distance * scale * 0.5, 0.0, 1.0);
    // Far away the distance is off, so what reaches there does not go by it.
    float away = abs(middle - at.y);
    float glow = 0.5 * exp(-distance / 9.0 - max(away - reach * 0.5, 0.0) / 30.0)
        * exp(-abs(away - abs(here)) / 40.0) + 0.16 * calm * exp(-away / 80.0) * (0.3 + 1.4 * beat);
    float loud = clamp(abs(here) / reach * 1.6, 0.0, 1.0);
    vec3 light = mix(low, high, loud);
    color = vec4(dithered(background + light * glow + mix(light, vec3(1.0), 0.35) * line), 1.0);
}
