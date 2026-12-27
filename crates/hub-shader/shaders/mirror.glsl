// The spectrum on both sides of the cover, up and down alike, the lowest tones next to it. They
// meet in the middle where there is no cover.

const float BARS = 32.0;

void main() {
    vec2 at = vec2(uv.x, 1.0 - uv.y) * size;
    vec2 from = abs(at - (cover.xy + cover.zw * 0.5));
    float start = cover.z * 0.55 * shown;
    float pitch = (size.x * 0.5 - start) * 0.95 / BARS;
    float across = (from.x - start) / pitch;
    float index = clamp(floor(across), 0.0, BARS - 1.0);
    float level = max(band(index * 2.0), band(index * 2.0 + 1.0));

    float radius = pitch * 0.3;
    float reach = level * cover.w * 0.6;
    float beside = from.x - start - (index + 0.5) * pitch;
    float edge = length(vec2(beside, max(from.y - reach, 0.0))) - radius;
    float filled = clamp(0.5 - edge * scale, 0.0, 1.0);

    vec3 bar = mix(low, high, clamp(from.y / (cover.w * 0.5), 0.0, 1.0));
    float near = strength(clamp(across / BARS, 0.0, 1.0));
    float glow = (0.06 + 0.3 * near) * exp(-2.6 * from.y / cover.w);
    color = vec4(dithered(mix(background + low * glow, bar, filled)), 1.0);
}
