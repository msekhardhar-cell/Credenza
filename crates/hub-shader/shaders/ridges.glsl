// The spectrum of each moment as a line that hides those behind it, the lowest tones in the
// middle. They move away as time goes by.

const float LINES = 34.0;
// How many rows of what was heard are between two lines.
const float APART = 4.0;

// The line at `across` the window, of a row that is so old.
float ridge(float across, float age) {
    float aside = abs(across - 0.5) * 2.0;
    float calm = smoothstep(0.92, 0.35, aside);
    return heard(aside * 0.95 + 0.02, age) * (0.12 + 0.88 * calm) * smoothstep(1.0, 0.9, aside);
}

void main() {
    float bottom = 0.07, gap = 0.70 / LINES, reach = 0.20;
    // The rows since the nearest line, and how far all have moved because of them.
    float since = mod(floor(written), APART);
    float moved = (since + fract(written)) / APART;
    float step = 1.5 / size.x;

    vec3 light = vec3(0.0);
    // Only these can reach up to here, or are right above.
    float first = max(ceil((uv.y - bottom - reach) / gap - moved), 0.0);
    for (float line = first; line < first + ceil(reach / gap) + 2.0 && line < LINES; line += 1.0) {
        float back = (line + moved) / LINES;
        // Those far away are narrower.
        float across = (uv.x - 0.5) / mix(1.0, 0.72, back) + 0.5;
        if (abs(across - 0.5) > 0.47) continue;
        float age = line * APART + since;
        float here = ridge(across, age);
        float over = (uv.y - bottom - (line + moved) * gap - here * reach) * size.y;
        // Hidden behind this one, or too far above it to be lit.
        if (over < -30.0) break;
        if (over > 60.0) continue;
        float slope = (ridge(across + step, age) - ridge(across - step, age)) * reach * size.y / (2.0 * step * size.x);
        float distance = abs(over) / sqrt(1.0 + slope * slope);
        float seen = smoothstep(1.0, 0.75, back) * smoothstep(0.0, 0.03, back);
        seen *= smoothstep(0.47, 0.40, abs(across - 0.5));
        vec3 drawn = mix(low, high, clamp(here * 1.3, 0.0, 1.0)) * (0.28 + 0.95 * here);
        light += drawn * seen * (clamp(1.4 - distance * scale * 0.7, 0.0, 1.0) + 0.12 * exp(-distance * 0.16));
        // Everything behind it is hidden.
        if (over < 0.0) break;
    }
    color = vec4(dithered(background + light), 1.0);
}
