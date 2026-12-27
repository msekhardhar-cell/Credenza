// The spectrum around a round cover, the lowest tones at the bottom, the same on both sides.

void main() {
    vec2 at = vec2(uv.x, 1.0 - uv.y) * size;
    vec2 from = at - (cover.xy + cover.zw * 0.5);
    float inner = cover.z * 0.5 * (1.07 + 0.04 * beat);
    float reach = cover.z * 0.36;
    float distance = length(from);

    // From 0 at the bottom to 1 at the top.
    float angle = atan(abs(from.x), from.y) / (TAU * 0.5);
    float index = clamp(floor(angle * BANDS), 0.0, BANDS - 1.0);
    float level = band(index);
    // How far beside the middle of its bar, at this distance.
    float beside = abs(angle * BANDS - index - 0.5) * TAU * 0.5 / BANDS * distance;
    float radius = inner * TAU * 0.5 / BANDS * 0.3;
    float along = clamp(distance, inner, inner + level * reach);
    float edge = length(vec2(beside, distance - along)) - radius;
    float filled = clamp(0.5 - edge * scale, 0.0, 1.0);

    float out_there = clamp((distance - inner) / reach, 0.0, 1.0);
    vec3 bar = mix(low, high, out_there);
    float glow = (0.08 + 0.35 * beat) * exp(-2.2 * max(distance - inner, 0.0) / inner);
    // Without a cover the middle is dark.
    glow *= mix(exp(-7.0 * max(1.0 - distance / inner, 0.0)), 1.0, shown);
    color = vec4(dithered(mix(background + low * glow, bar, filled)), 1.0);
}
