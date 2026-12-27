// A drawing that does not change with the cards.
vec3 backdrop(vec2 p) {
    return mix(over(background, drawn(p), 1.0), background, covered * cover);
}
