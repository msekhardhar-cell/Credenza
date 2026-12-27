// What all backdrops share. The file of one backdrop follows, with `backdrop`.

in vec2 uv;
out vec4 color;

// The two pictures to fade between, and both blurred, for the glass.
uniform sampler2D first, second, frost_first, frost_second;
// The theme's own drawing, as large as the window.
uniform sampler2D drawing;

// The size of the window in logical pixels, and how many real ones each has.
uniform vec2 size;
uniform float scale;

uniform vec3 background, surface;
uniform float scrim;

// From the first picture at 0 to the second at 1.
uniform float blend;
uniform float zoom_first, zoom_second;
// How far there is a picture, and how far something is over it that must stay legible.
uniform float presence, covered;
// How strongly `covered` hides a drawing.
uniform float cover;
// Another theme comes out of its own background.
uniform float veil;

// Down to where the veil is drawn here.
uniform float top;
// The panes of glass over it: x, y, width, height. None where that is empty.
uniform vec4 glass[2];

// Whether what is drawn is seen through the glass.
bool frosted = false;

// The background at `p`, in logical pixels from the top left.
vec3 backdrop(vec2 p);

float ramp(float x, float from, float to, float a, float b) {
    return mix(a, b, clamp((x - from) / (to - from), 0.0, 1.0));
}

// How far `p` is along a linear gradient over the window, in degrees as in Slint.
float along(vec2 p, float angle) {
    vec2 to = vec2(sin(radians(angle)), -cos(radians(angle)));
    return dot(p - size * 0.5, to) / dot(size, abs(to)) + 0.5;
}

// `top`, with premultiplied alpha, over `below`.
vec3 over(vec3 below, vec4 top, float opacity) {
    return below * (1.0 - top.a * opacity) + top.rgb * opacity;
}

// The picture at `p` when it fills a box and is cut to its shape.
vec3 filling(sampler2D picture, vec2 p, vec2 box, float zoom) {
    vec2 of = vec2(textureSize(picture, 0));
    float wider = box.x * of.y / (box.y * of.x);
    vec2 part = wider > 1.0 ? vec2(1.0, 1.0 / wider) : vec2(wider, 1.0);
    return texture(picture, (p / box - 0.5) / zoom * part + 0.5).rgb;
}

// Both pictures, the new one settling into place while it fades in.
vec3 pictures(vec2 p, vec2 box) {
    if (frosted) {
        return mix(filling(frost_first, p, box, zoom_first), filling(frost_second, p, box, zoom_second), blend);
    }
    if (blend <= 0.0) return filling(first, p, box, zoom_first);
    if (blend >= 1.0) return filling(second, p, box, zoom_second);
    return mix(filling(first, p, box, zoom_first), filling(second, p, box, zoom_second), blend);
}

// The theme's drawing at `p`. Behind the glass it is as blurred as the pictures are: the mean of
// what is around, taken from smaller versions of it.
vec4 drawn(vec2 p) {
    if (!frosted) return textureLod(drawing, p / size, 0.0);
    float level = log2(12.0 * max(scale, 1.0));
    vec4 sum = vec4(0.0);
    float all = 0.0;
    for (int y = -2; y <= 2; y++) {
        for (int x = -2; x <= 2; x++) {
            vec2 off = vec2(float(x), float(y));
            float weight = exp(-dot(off, off) * 0.35);
            sum += textureLod(drawing, (p + off * 11.0) / size, level) * weight;
            all += weight;
        }
    }
    return sum / all;
}

// Whether `p` is inside one of the panes of glass.
bool in_glass(vec2 p) {
    for (int pane = 0; pane < 2; pane++) {
        vec2 at = p - glass[pane].xy;
        if (at.x >= 0.0 && at.y >= 0.0 && at.x < glass[pane].z && at.y < glass[pane].w) return true;
    }
    return false;
}

void main() {
    vec2 p = vec2(uv.x, 1.0 - uv.y) * size;
    frosted = in_glass(p);
    vec3 c = backdrop(p);
    // Below that Slint draws the veil, as it is over the cards there.
    if (p.y < top) c = mix(c, background, veil);
    color = vec4(c, 1.0);
}
