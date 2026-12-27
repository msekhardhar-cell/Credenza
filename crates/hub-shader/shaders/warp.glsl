// Shows what `spread` has drawn, with a fainter copy the other way round.

void main() {
    vec3 light = texture(before, uv).rgb;
    vec2 other = (0.5 - uv) * 0.72 + 0.5;
    light += texture(before, other).rgb * 0.4;
    vec2 off = uv - 0.5;
    light *= 1.0 - 0.8 * dot(off, off);
    // Where much comes together it is nearly white.
    float most = max(light.r, max(light.g, light.b));
    light = mix(light, vec3(most), smoothstep(0.8, 1.7, most) * 0.6);
    color = vec4(dithered(background + light), 1.0);
}
