// A tunnel out of the round cover. What was heard comes along its walls, the lowest tones at
// the bottom.

// How many rows of what was heard are between the cover and the eye.
const float DEEP = 120.0;
const float TILES = 48.0;

void main() {
    vec2 at = vec2(uv.x, 1.0 - uv.y) * size;
    vec2 from = at - (cover.xy + cover.zw * 0.5);
    // Without a cover it goes on further.
    float inner = cover.z * mix(0.1, 0.5, shown);
    float distance = length(from) / inner;
    // As walls look that are straight.
    float age = DEEP * (1.0 - 1.0 / max(distance, 1.0));

    float turned = atan(from.x, from.y) + 0.5 * sin(phase * 0.13) * age / DEEP;
    float around = abs(mod(turned + TAU * 0.5, TAU) - TAU * 0.5) / (TAU * 0.5);
    float level = heard(around, age - fract(written));

    // Tiles that come closer with the sound. The lines are as wide as they look there.
    float rows = (age - written) / 8.0;
    float wide = fwidth(age) / 8.0;
    float ring = abs(fract(rows + 0.5) - 0.5);
    float spoke = abs(fract(turned / TAU * TILES + 0.5) - 0.5);
    float narrow = TILES / (TAU * inner * distance * scale);
    float line = max(
        smoothstep(1.6 * wide + 0.03, 0.4 * wide, ring) * smoothstep(0.6, 0.2, wide),
        smoothstep(1.6 * narrow + 0.02, 0.4 * narrow, spoke) * smoothstep(0.6, 0.2, narrow)
    );

    // Dark far away and next to the eye, but for the light of the cover.
    float lit = smoothstep(1.0, 1.5, distance);
    vec3 wall = mix(low, high, clamp(level * 1.25 - 0.1, 0.0, 1.0));
    vec3 light = wall * level * level * (1.1 - 0.8 * line) * (0.35 + 0.65 * lit);
    light += low * line * 0.10 * lit;
    light += mix(low, high, 0.4) * (0.08 + 0.55 * beat) * exp(-7.0 * max(distance - 1.0, 0.0));
    // Without a cover its end is dark.
    light *= mix(smoothstep(0.3, 1.6, distance), 1.0, shown);
    color = vec4(dithered(background + light), 1.0);
}
