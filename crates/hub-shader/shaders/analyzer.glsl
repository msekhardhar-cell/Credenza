// The spectrum as columns of small lights, with the highest ones staying behind for a moment.

const float COLUMNS = 32.0;

void main() {
    vec2 at = uv * size;
    float margin = size.x * 0.05;
    float pitch = (size.x - 2.0 * margin) / COLUMNS;
    float tall = pitch * 0.36;
    float rows = floor(size.y * 0.64 / tall);
    vec2 place = vec2((at.x - margin) / pitch, (at.y - size.y * 0.03) / tall);
    vec2 cell = floor(place);
    bool there = cell.x >= 0.0 && cell.x < COLUMNS && cell.y >= 0.0 && cell.y < rows;

    float column = clamp(cell.x, 0.0, COLUMNS - 1.0) * 2.0;
    float level = max(band(column), band(column + 1.0));
    float top = max(peak(column), peak(column + 1.0));
    vec2 beside = abs(fract(place) - 0.5);
    vec2 inside = clamp((vec2(0.42, 0.34) - beside) * vec2(pitch, tall) * scale + 0.5, 0.0, 1.0);
    float light = there ? inside.x * inside.y : 0.0;

    vec3 lit = mix(low, high, cell.y / rows);
    float bright = 0.07;
    if (cell.y + 0.5 < level * rows) bright = 1.0;
    if (top > 0.02 && cell.y == min(floor(top * rows), rows - 1.0)) {
        bright = 1.0;
        lit = mix(lit, vec3(1.0), 0.55);
    }
    float glow = strength((at.x - margin) / (size.x - 2.0 * margin)) * exp(-3.2 * uv.y) * 0.14;
    vec3 room = background + mix(low, high, uv.y) * glow;
    color = vec4(dithered(mix(room, lit, light * bright)), 1.0);
}
