// Flames from the bottom, as high as the part of the spectrum they stand on is strong.

float grain(vec2 at) {
    at = fract(at * vec2(0.1031, 0.1030));
    at += dot(at, at.yx + 33.33);
    return fract((at.x + at.y) * at.x * 43.7);
}

float smoke(vec2 at) {
    vec2 cell = floor(at), part = fract(at);
    part = part * part * (3.0 - 2.0 * part);
    return mix(
        mix(grain(cell), grain(cell + vec2(1.0, 0.0)), part.x),
        mix(grain(cell + vec2(0.0, 1.0)), grain(cell + vec2(1.0, 1.0)), part.x),
        part.y
    );
}

// How strong the spectrum is around `place`.
float around(float place) {
    float level = 0.0;
    for (float beside = -2.0; beside <= 2.0; beside += 1.0) {
        level += strength(place + beside * 0.022) * (3.0 - abs(beside)) / 9.0;
    }
    return level;
}

void main() {
    float level = around(uv.x);
    float light = 0.22 * (0.3 * level + 0.7 * beat) * exp(-2.4 * uv.y);
    vec3 room = background + low * light;
    // The highest a flame can be here, as it takes from a little to the side.
    float most = max(level, max(around(uv.x - 0.045), around(uv.x + 0.045))) * 0.72 + 0.05;
    if (uv.y > most * 1.2 + 0.18) {
        color = vec4(dithered(room), 1.0);
        return;
    }
    vec2 at = uv * vec2(size.x / size.y, 1.0);
    vec2 rising = at * vec2(5.0, 3.2) - vec2(0.0, phase * 1.5);
    float rough = 0.0;
    float share = 0.5;
    for (float turn = 0.0; turn < 3.0; turn += 1.0) {
        rough += smoke(rising + turn * 17.0) * share;
        rising = rising * 2.03 - vec2(0.0, phase * 0.45);
        share *= 0.5;
    }
    rough = rough / 0.875 - 0.5;
    // Flames lean to the side the higher they are.
    float height = around(uv.x + rough * 0.12 * uv.y) * 0.72 + 0.05 * beat;
    float heat = (height - uv.y + rough * (0.25 + 0.9 * uv.y) * min(height * 4.0, 1.0)) / (height + 0.12);
    heat = clamp(heat * 1.25, 0.0, 1.0);

    vec3 flame = mix(low * 0.7, high, smoothstep(0.2, 0.75, heat));
    flame = mix(flame, vec3(1.0, 0.97, 0.9), smoothstep(0.75, 1.15, heat) * 0.8);
    // None is cut off where they are left out.
    float edge = smoothstep(0.0, 0.42, heat) * smoothstep(most * 1.2 + 0.18, most * 1.2 + 0.08, uv.y);
    color = vec4(dithered(mix(room, flame, edge)), 1.0);
}
