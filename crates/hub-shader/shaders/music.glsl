// What every visual of the music player has.

in vec2 uv;
out vec4 color;

uniform sampler2D spectrum;
uniform sampler2D wave;
// The highest each part of the spectrum was lately.
uniform sampler2D peaks;
// The spectrum as it was: a row for each moment, the latest first.
uniform sampler2D history;
// The picture before this one, for what goes on from there.
uniform sampler2D before;
// The window and the cover (left, top, width, height), in logical pixels.
uniform vec2 size;
uniform vec4 cover;
// How far the cover can be seen, from 0 to 1.
uniform float shown;
uniform float scale;
uniform vec3 background;
uniform vec3 low;
uniform vec3 high;
uniform float phase;
uniform float beat;
// The seconds since the last frame.
uniform float passed;
// How many rows of the history there have been, with the part of the next that is over.
uniform float written;

const float BANDS = 64.0;
const float ROWS = 256.0;
const float TAU = 6.2831853;

// How strong a part of the spectrum is, from 0 for the lowest to 1 for the highest.
float strength(float at) {
    return texture(spectrum, vec2(at, 0.5)).r;
}

// How strong exactly this band is.
float band(float index) {
    return texelFetch(spectrum, ivec2(int(index), 0), 0).r;
}

// The highest it was lately.
float peak(float index) {
    return texelFetch(peaks, ivec2(int(index), 0), 0).r;
}

// How strong a part of the spectrum was so many rows ago.
float heard(float at, float age) {
    return texture(history, vec2(at, (age + 0.5) / ROWS)).r;
}

// Hides the steps between colors that are hardly different.
vec3 dithered(vec3 color) {
    float noise = fract(52.9829189 * fract(dot(gl_FragCoord.xy, vec2(0.06711056, 0.00583715))));
    return color + (noise - 0.5) / 255.0;
}
