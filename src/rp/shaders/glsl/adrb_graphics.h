#ifndef ADRB_GRAPHICS_H
#define ADRB_GRAPHICS_H

const highp vec2 GRAPHICS_ATLAS_SIZE = vec2(2048.0, 1024.0);
const vec2 SNAIL_SPRITES = vec2(0.0, 0.0);
const vec2 RABBIT_SPRITES = vec2(192.0, 0.0);
const vec2 TWIRL_SPRITE = vec2(256.0, 0.0);
const vec2 NO_FAIL_SPRITE = vec2(384.0, 128.0);
const vec2 TITLE_TILE_SPRITES = vec2(0.0, 256.0);

vec4 graphicsSample(highp vec2 origin, highp vec2 size, highp vec2 local) {
    highp vec2 pixel = origin + clamp(local * size, vec2(0.5), size - 0.5);
    return texture2D(TEXTURE_1, pixel / GRAPHICS_ATLAS_SIZE);
}

#endif
