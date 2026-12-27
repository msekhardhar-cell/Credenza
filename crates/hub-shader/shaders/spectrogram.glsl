// What was heard in the last seconds: now at the right, the lowest tones at the bottom.

void main() {
    float age = (1.0 - uv.x) * (ROWS - 2.0) - fract(written);
    float level = heard(uv.y, max(age, 0.0));
    vec3 light = mix(background, low, 0.75 * smoothstep(0.25, 0.68, level));
    light = mix(light, high, smoothstep(0.62, 0.86, level));
    light = mix(light, vec3(1.0), smoothstep(0.86, 1.05, level) * 0.8);
    // It fades away where it is about to be forgotten.
    light = mix(background, light, smoothstep(0.0, 0.12, uv.x));
    color = vec4(dithered(light), 1.0);
}
