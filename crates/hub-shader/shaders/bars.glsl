// A bar for each part of the spectrum, from the bottom up.

void main() {
    vec2 at = vec2(uv.x, uv.y) * size;
    float margin = size.x * 0.03;
    float pitch = (size.x - 2.0 * margin) / BANDS;
    float across = (at.x - margin) / pitch;
    float index = clamp(floor(across), 0.0, BANDS - 1.0);

    float radius = pitch * 0.34;
    float height = band(index) * size.y * 0.62;
    // Distance to a bar with a round top.
    vec2 from = vec2(at.x - margin - (index + 0.5) * pitch, at.y - max(height - radius, 0.0));
    float distance = length(vec2(from.x, max(from.y, 0.0))) - radius;
    float filled = clamp(0.5 - distance * scale, 0.0, 1.0) * step(0.004, band(index));

    float up = clamp(at.y / (size.y * 0.62), 0.0, 1.0);
    vec3 bar = mix(low, high, up);
    // The room behind is lit by what is near.
    float place = (at.x - margin) / (size.x - 2.0 * margin);
    float light = 0.0;
    for (float beside = -3.0; beside <= 3.0; beside += 1.0) {
        light += strength(place + beside * 0.025) * (4.0 - abs(beside)) / 16.0;
    }
    float glow = light * exp(-3.2 * at.y / size.y) * 0.32;
    color = vec4(dithered(mix(background + mix(low, high, light) * glow, bar, filled)), 1.0);
}
