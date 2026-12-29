#version 100

//_DEFINES_

#if defined(EXTERNAL)
#extension GL_OES_EGL_image_external : require
#endif

#ifdef GL_FRAGMENT_PRECISION_HIGH
precision highp float;
#else
precision mediump float;
#endif
#if defined(EXTERNAL)
uniform samplerExternalOES tex;
#else
uniform sampler2D tex;
#endif

uniform float alpha;
varying vec2 v_coords;
#if defined(DEBUG_FLAGS)
uniform float tint;
#endif

// How many pixels the texture has.
uniform vec2 size;

// The middle of 4x4 pixels, each four of which the graphics card takes together.
void main() {
    vec2 one = 1.0 / size;
    vec4 sum = texture2D(tex, v_coords + one * vec2(-1.0, -1.0))
        + texture2D(tex, v_coords + one * vec2(1.0, -1.0))
        + texture2D(tex, v_coords + one * vec2(-1.0, 1.0))
        + texture2D(tex, v_coords + one * vec2(1.0, 1.0));
    gl_FragColor = sum / 4.0 * alpha;
}
