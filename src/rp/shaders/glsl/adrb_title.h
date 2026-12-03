#ifndef ADRB_TITLE_H
#define ADRB_TITLE_H

const vec2 TITLE_SIZE = vec2(768.0, 512.0);
const vec2 START_MAP_ORIGIN = vec2(384.0, 265.0) / TITLE_SIZE;

vec3 titleSky(highp vec2 pixel) {
    vec2 center = (pixel - vec2(384.0, 265.0)) / vec2(284.0, 239.0);
    float light = exp2(-2.35 * dot(center, center));
    vec3 color = (vec3(9.0, 12.0, 18.0) + light * vec3(21.0, 22.0, 42.0)) / 255.0;

    highp vec2 block = floor(pixel / 16.0);
    highp float star = fract(sin(dot(block, vec2(31.17, 67.29))) * 43758.5453);
    if (star > 0.93) {
        vec2 spot = floor(fract(star * vec2(173.0, 571.0)) * 10.0) + 3.0;
        vec2 distance = abs(floor(mod(pixel, 16.0)) - spot);
        if (max(distance.x, distance.y) == 0.0) {
            color += vec3(0.075, 0.095, 0.15) * fract(star * 157.0);
        }
        if (star > 0.997 && min(distance.x, distance.y) == 0.0 && max(distance.x, distance.y) < 3.0) {
            color += vec3(0.045, 0.068, 0.10) * (3.0 - max(distance.x, distance.y));
        }
    }
    return color;
}

vec3 drawTitleFloor(vec2 pixel, vec2 tile, vec2 cell, bool showTile) {
    if (showTile && max(abs(tile.x), abs(tile.y)) <= 1.0 && max(abs(cell.x), abs(cell.y)) < 35.0 / 76.0) {
        vec2 slot = vec2(tile.x + 1.0, 1.0 - tile.y);
        vec2 local = cell * vec2(76.0, -76.0) / 70.0 + 0.5;
        return graphicsSample(TITLE_TILE_SPRITES + slot * 72.0, vec2(70.0), local).rgb;
    }
    return titleSky(pixel);
}

vec3 drawTitleWordmark(vec3 color, vec2 pixel, float opacity) {
    const vec2 center = vec2(384.0, 85.0);
    if (abs(pixel.x - center.x) >= 170.0 || abs(pixel.y - center.y) >= 36.0) {
        return color;
    }
    highp vec2 point = (pixel - center) / 2.5 * (FONT_CELL_SIZE / 32.0);
    highp vec3 glyph = titleFontGlyph(point.x);
    float mask = fontGlyphMask(glyph.xy, point.y - FONT_CELL_SIZE * (10.0 / 32.0));
    vec3 tint = glyph.z == 0.0 ? vec3(1.0, 0.46, 0.50) : (glyph.z == 2.0 ? vec3(0.43, 0.70, 1.0) : INK);
    return mix(color, tint, mask * opacity);
}

vec2 planetOrbit(float angleCode, float extent) {
    float heading = angleCode * (6.2831853 / 1023.0);
    return vec2(cos(heading), sin(heading)) * extent;
}

vec3 drawTitleScreen(vec2 p, highp vec4 session, highp vec3 screen, highp vec2 smoke) {
    vec2 pixel = p * TITLE_SIZE;
    vec2 grid = (p - START_MAP_ORIGIN) / BOARD_GRID_SCALE;
    vec2 tile = floor(grid + 0.5);
    vec3 color = drawTitleFloor(pixel, tile, grid - tile, true);
    vec2 orbit = planetOrbit(screen.y, session.z);
    color = drawPlanets(color, grid, orbit, screen, vec4(session.y, session.w, smoke), NO_PLANET_FLIGHT);
    return drawTitleWordmark(color, pixel, 1.0);
}

#endif
