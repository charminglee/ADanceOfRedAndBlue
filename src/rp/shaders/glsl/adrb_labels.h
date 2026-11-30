#include "adrb_font_layout.h"

float fontGlyphMask(highp vec2 glyph, highp float y) {
    highp vec2 local = vec2(glyph.y, y) + FONT_ORIGIN;
    if (glyph.x < 0.0 || local.y < 0.0 || local.y >= FONT_CELL_SIZE) {
        return 0.0;
    }
    highp vec2 origin = vec2(mod(glyph.x, FONT_COLUMNS), floor(glyph.x / FONT_COLUMNS)) * FONT_CELL_SIZE;
    highp vec2 pixel = origin + clamp(local, vec2(0.5), vec2(FONT_CELL_SIZE - 0.5));
    return texture2D(TEXTURE_0, pixel / FONT_ATLAS_SIZE).a;
}
