// 由 tools/build_font.py 生成。
const highp vec2 FONT_ATLAS_SIZE = vec2(1024.0, 2048.0);
const highp float FONT_COLUMNS = 16.0;
const highp float FONT_CELL_SIZE = 64.0;
const highp vec2 FONT_ORIGIN = vec2(4.0, 52.0);

highp vec3 titleFontGlyph(highp float x) {
    x += 127.500000;
    if (x < 0.0) return vec3(-1.0);
    if (x < 51.000000) return vec3(178.0, x - 0.000000, 0.0);
    if (x < 102.000000) return vec3(73.0, x - 51.000000, 1.0);
    if (x < 153.000000) return vec3(191.0, x - 102.000000, 2.0);
    if (x < 204.000000) return vec3(77.0, x - 153.000000, 3.0);
    if (x < 255.000000) return vec3(187.0, x - 204.000000, 4.0);
    return vec3(-1.0);
}

highp vec3 judgmentFontGlyph(highp float x, float grade) {
    if (grade == 1.0) {
        x += 67.000000;
        if (x < 0.0) return vec3(-1.0);
        if (x < 51.000000) return vec3(112.0, x - 0.000000, 0.0);
        if (x < 102.000000) return vec3(129.0, x - 51.000000, 1.0);
        if (x < 118.000000) return vec3(1.0, x - 102.000000, 2.0);
        if (x < 134.000000) return vec3(1.0, x - 118.000000, 3.0);
        return vec3(-1.0);
    }
    if (grade == 2.0) {
        x += 59.000000;
        if (x < 0.0) return vec3(-1.0);
        if (x < 51.000000) return vec3(112.0, x - 0.000000, 0.0);
        if (x < 102.000000) return vec3(129.0, x - 51.000000, 1.0);
        if (x < 118.000000) return vec3(1.0, x - 102.000000, 2.0);
        return vec3(-1.0);
    }
    if (grade == 3.0) {
        x += 59.000000;
        if (x < 0.0) return vec3(-1.0);
        if (x < 51.000000) return vec3(174.0, x - 0.000000, 0.0);
        if (x < 102.000000) return vec3(129.0, x - 51.000000, 1.0);
        if (x < 118.000000) return vec3(1.0, x - 102.000000, 2.0);
        return vec3(-1.0);
    }
    if (grade == 4.0 || grade == 5.0 || grade == 6.0) {
        x += 59.000000;
        if (x < 0.0) return vec3(-1.0);
        if (x < 51.000000) return vec3(117.0, x - 0.000000, 0.0);
        if (x < 102.000000) return vec3(185.0, x - 51.000000, 1.0);
        if (x < 118.000000) return vec3(1.0, x - 102.000000, 2.0);
        return vec3(-1.0);
    }
    if (grade == 7.0) {
        x += 59.000000;
        if (x < 0.0) return vec3(-1.0);
        if (x < 51.000000) return vec3(174.0, x - 0.000000, 0.0);
        if (x < 102.000000) return vec3(131.0, x - 51.000000, 1.0);
        if (x < 118.000000) return vec3(1.0, x - 102.000000, 2.0);
        return vec3(-1.0);
    }
    if (grade == 8.0) {
        x += 59.000000;
        if (x < 0.0) return vec3(-1.0);
        if (x < 51.000000) return vec3(112.0, x - 0.000000, 0.0);
        if (x < 102.000000) return vec3(131.0, x - 51.000000, 1.0);
        if (x < 118.000000) return vec3(1.0, x - 102.000000, 2.0);
        return vec3(-1.0);
    }
    if (grade == 9.0) {
        x += 67.000000;
        if (x < 0.0) return vec3(-1.0);
        if (x < 51.000000) return vec3(112.0, x - 0.000000, 0.0);
        if (x < 102.000000) return vec3(131.0, x - 51.000000, 1.0);
        if (x < 118.000000) return vec3(1.0, x - 102.000000, 2.0);
        if (x < 134.000000) return vec3(1.0, x - 118.000000, 3.0);
        return vec3(-1.0);
    }
    if (grade == 10.0) {
        x += 89.000000;
        if (x < 0.0) return vec3(-1.0);
        if (x < 51.000000) return vec3(113.0, x - 0.000000, 0.0);
        if (x < 102.000000) return vec3(195.0, x - 51.000000, 1.0);
        if (x < 140.000000) return vec3(64.0, x - 102.000000, 2.0);
        if (x < 178.000000) return vec3(64.0, x - 140.000000, 3.0);
        return vec3(-1.0);
    }
    if (grade == 11.0) {
        x += 114.500000;
        if (x < 0.0) return vec3(-1.0);
        if (x < 51.000000) return vec3(135.0, x - 0.000000, 0.0);
        if (x < 102.000000) return vec3(112.0, x - 51.000000, 1.0);
        if (x < 153.000000) return vec3(129.0, x - 102.000000, 2.0);
        if (x < 191.000000) return vec3(64.0, x - 153.000000, 3.0);
        if (x < 229.000000) return vec3(64.0, x - 191.000000, 4.0);
        return vec3(-1.0);
    }
    if (grade == 12.0) {
        x += 118.000000;
        if (x < 0.0) return vec3(-1.0);
        if (x < 51.000000) return vec3(111.0, x - 0.000000, 0.0);
        if (x < 102.000000) return vec3(156.0, x - 51.000000, 1.0);
        if (x < 153.000000) return vec3(135.0, x - 102.000000, 2.0);
        if (x < 204.000000) return vec3(216.0, x - 153.000000, 3.0);
        if (x < 220.000000) return vec3(1.0, x - 204.000000, 4.0);
        if (x < 236.000000) return vec3(1.0, x - 220.000000, 5.0);
        return vec3(-1.0);
    }
    return vec3(-1.0);
}
const highp vec4 MAP_WORLD_GLYPHS = vec4(74.0, 169.0, -1.0, -1.0);
const highp vec4 MAP_WORLD_ADVANCES = vec4(51.000000, 51.000000, 0.000000, 0.000000);
const highp float MAP_WORLD_WIDTH = 102.000000;
const highp vec4 MAP_RESUME_GLYPHS = vec4(181.0, 183.0, -1.0, -1.0);
const highp vec4 MAP_RESUME_ADVANCES = vec4(51.000000, 51.000000, 0.000000, 0.000000);
const highp float MAP_RESUME_WIDTH = 102.000000;
const highp vec4 MAP_NO_PROGRESS_GLYPHS = vec4(144.0, 141.0, 207.0, 124.0);
const highp vec4 MAP_NO_PROGRESS_ADVANCES = vec4(51.000000, 51.000000, 51.000000, 51.000000);
const highp float MAP_NO_PROGRESS_WIDTH = 204.000000;
const highp vec4 MAP_CALIBRATION_GLYPHS = vec4(152.0, 90.0, -1.0, -1.0);
const highp vec4 MAP_CALIBRATION_ADVANCES = vec4(51.000000, 51.000000, 0.000000, 0.000000);
const highp float MAP_CALIBRATION_WIDTH = 102.000000;
const highp vec4 MAP_UNAVAILABLE_GLYPHS = vec4(144.0, 148.0, 125.0, 139.0);
const highp vec4 MAP_UNAVAILABLE_ADVANCES = vec4(51.000000, 51.000000, 51.000000, 51.000000);
const highp float MAP_UNAVAILABLE_WIDTH = 204.000000;
const highp vec4 MAP_EXIT_GLYPHS = vec4(209.0, 91.0, -1.0, -1.0);
const highp vec4 MAP_EXIT_ADVANCES = vec4(51.000000, 51.000000, 0.000000, 0.000000);
const highp float MAP_EXIT_WIDTH = 102.000000;
