// The next picture of `warp`: the one before, moved and a little darker, with the wave drawn
// into it. Only light, without the background.

void main() {
    vec2 shape = vec2(size.x / size.y, 1.0);
    vec2 at = (uv - 0.5) * shape;
    float distance = length(at);

    // Where this was a moment ago. All of it by time, so that it looks the same on any screen.
    float inward = passed * (0.32 + 0.9 * beat) * (0.55 + 0.45 * sin(phase * 0.19 + distance * 5.0));
    float turn = passed * (0.55 * sin(phase * 0.23) + 0.5 * sin(phase * 0.11 + distance * 6.0));
    vec2 was = at * (1.0 - inward);
    was = mat2(cos(turn), -sin(turn), sin(turn), cos(turn)) * was;
    was += passed * 0.10 * vec2(
        sin(at.y * 7.0 + phase * 0.7) + sin(at.y * 3.0 - phase * 0.4),
        cos(at.x * 6.0 - phase * 0.6) + cos(at.x * 2.5 + phase * 0.5)
    );
    vec3 light = texture(before, was / shape + 0.5).rgb * exp(-passed * 1.15) - 0.0012;

    // The wave, bent to a ring that breathes, or lying down.
    float angle = atan(at.x, at.y) + phase * 0.2;
    float part = abs(mod(angle, TAU) / TAU - 0.5) * 2.0;
    float bent = texture(wave, vec2(0.1 + 0.8 * part, 0.5)).r;
    float ring = abs(distance - 0.17 - 0.05 * beat - 0.24 * bent);
    vec2 tilted = mat2(cos(phase * 0.15), -sin(phase * 0.15), sin(phase * 0.15), cos(phase * 0.15)) * at;
    float flat_one = abs(tilted.y - 0.3 * texture(wave, vec2(tilted.x / 1.8 + 0.5, 0.5)).r);
    flat_one += smoothstep(0.35, 0.8, abs(tilted.x));
    float which = smoothstep(-0.25, 0.25, sin(phase * 0.12));
    float loud = clamp(0.25 + 1.2 * beat + abs(bent), 0.0, 1.0);
    float line = mix(exp(-ring * ring * 60000.0), exp(-flat_one * flat_one * 60000.0), which);
    vec3 ink = mix(low, high, 0.5 + 0.5 * sin(phase * 0.5 + distance * 4.0));
    // As much in a second at any rate of frames.
    light += ink * line * loud * min(passed * 26.0, 1.0);
    color = vec4(clamp(light, 0.0, 1.0), 1.0);
}
