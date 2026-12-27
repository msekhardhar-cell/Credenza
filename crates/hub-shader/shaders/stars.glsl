// Stars that fly by, out of the cover, faster with the lowest tones.

const float LAYERS = 10.0;

vec2 scattered(vec2 at) {
    vec3 mixed = fract(vec3(at.xyx) * vec3(0.1031, 0.1030, 0.0973));
    mixed += dot(mixed, mixed.yzx + 33.33);
    return fract((mixed.xx + mixed.yz) * mixed.zy);
}

void main() {
    vec2 at = vec2(uv.x, 1.0 - uv.y) * size;
    vec2 from = (at - (cover.xy + cover.zw * 0.5)) / size.y;
    float distance = length(from);
    vec2 outward = from / max(distance, 1e-4);

    vec3 sky = vec3(0.0);
    for (float layer = 0.0; layer < LAYERS; layer += 1.0) {
        // From far away at 0 to past the eye at 1.
        float flown = layer / LAYERS + phase * 0.09;
        float near = fract(flown);
        float zoom = 0.9 / (0.04 + near) + 0.6;
        // Another sky each time it starts over.
        vec2 grid = from * zoom + (layer + floor(flown) * LAYERS) * 7.31;
        vec2 cell = floor(grid);
        vec2 chance = scattered(cell);
        vec2 off = fract(grid) - 0.5 - (chance - 0.5) * 0.5;
        // Most of the sky is empty, and that is all there is to do for it.
        float widest = 0.057 * (0.5 + near) * 5.0;
        float aside = dot(off, vec2(-outward.y, outward.x));
        if (abs(aside) > widest) continue;
        // Drawn out along its way.
        float along = dot(off, outward) / (1.0 + 2.5 * beat * near);
        float level = strength(chance.x);
        float radius = (0.012 + 0.045 * level) * (0.5 + near);
        float spot = length(vec2(along, aside)) / radius;
        if (spot > 5.0) continue;
        float shine = exp(-spot * spot * 1.6) + 0.22 * (exp(-spot * 0.9) - 0.011);
        shine *= smoothstep(0.0, 0.25, near) * smoothstep(1.0, 0.8, near) * (0.3 + level);
        // None reaches out of its cell.
        vec2 rim = abs(fract(grid) - 0.5);
        shine *= smoothstep(0.5, 0.4, max(rim.x, rim.y));
        sky += mix(mix(low, high, chance.y), vec3(1.0), 0.45 * level) * shine;
    }
    float glow = (0.05 + 0.4 * beat) * exp(-distance * 3.6);
    color = vec4(dithered(background + mix(low, high, 0.3) * glow + sky), 1.0);
}
