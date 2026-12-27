// Colors that flow into each other, and swell with the lowest tones.

void main() {
    vec2 at = (uv - 0.5) * vec2(size.x / size.y, 1.0) * 2.4;
    // Each turn bends what the one before made.
    for (float turn = 1.0; turn < 5.0; turn += 1.0) {
        at += vec2(
            sin(at.y * 1.3 * turn + phase * 0.31 + turn * 1.7),
            cos(at.x * 1.1 * turn - phase * 0.23 + turn * 0.9)
        ) * 0.62 / turn;
    }
    float first = 0.5 + 0.5 * sin(at.x + at.y);
    float second = 0.5 + 0.5 * cos(at.x * 1.4 - at.y * 0.7 + phase * 0.17);
    float bright = 0.16 + 0.5 * beat + 0.3 * strength(0.15 + 0.7 * second);
    vec3 light = mix(low, high, second);
    vec3 there = background + light * bright * (0.25 + 0.75 * first * first);
    // Darker at the edges, so that what is in the middle stands out.
    vec2 off = uv - 0.5;
    color = vec4(dithered(there * (1.0 - 0.9 * dot(off, off))), 1.0);
}
