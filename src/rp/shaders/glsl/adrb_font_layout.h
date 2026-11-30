// 由 tools/build_font.py 生成。
const highp vec2 FONT_ATLAS_SIZE = vec2(512.0, 1024.0);
const highp float FONT_COLUMNS = 16.0;
const highp float FONT_CELL_SIZE = 32.0;
const highp vec2 FONT_ORIGIN = vec2(2.0, 26.0);

highp vec3 titleFontGlyph(highp float x) {
    x += 65.000000;
    if (x < 0.0) return vec3(-1.0);
    if (x < 26.000000) return vec3(180.0, x - 0.000000, 0.0);
    if (x < 52.000000) return vec3(73.0, x - 26.000000, 1.0);
    if (x < 78.000000) return vec3(193.0, x - 52.000000, 2.0);
    if (x < 104.000000) return vec3(77.0, x - 78.000000, 3.0);
    if (x < 130.000000) return vec3(189.0, x - 104.000000, 4.0);
    return vec3(-1.0);
}

highp vec3 judgmentFontGlyph(highp float x, float grade) {
    if (grade == 1.0) {
        x += 34.000000;
        if (x < 0.0) return vec3(-1.0);
        if (x < 26.000000) return vec3(112.0, x - 0.000000, 0.0);
        if (x < 52.000000) return vec3(130.0, x - 26.000000, 1.0);
        if (x < 60.000000) return vec3(1.0, x - 52.000000, 2.0);
        if (x < 68.000000) return vec3(1.0, x - 60.000000, 3.0);
        return vec3(-1.0);
    }
    if (grade == 2.0) {
        x += 30.000000;
        if (x < 0.0) return vec3(-1.0);
        if (x < 26.000000) return vec3(112.0, x - 0.000000, 0.0);
        if (x < 52.000000) return vec3(130.0, x - 26.000000, 1.0);
        if (x < 60.000000) return vec3(1.0, x - 52.000000, 2.0);
        return vec3(-1.0);
    }
    if (grade == 3.0) {
        x += 30.000000;
        if (x < 0.0) return vec3(-1.0);
        if (x < 26.000000) return vec3(176.0, x - 0.000000, 0.0);
        if (x < 52.000000) return vec3(130.0, x - 26.000000, 1.0);
        if (x < 60.000000) return vec3(1.0, x - 52.000000, 2.0);
        return vec3(-1.0);
    }
    if (grade == 4.0 || grade == 5.0 || grade == 6.0) {
        x += 30.000000;
        if (x < 0.0) return vec3(-1.0);
        if (x < 26.000000) return vec3(117.0, x - 0.000000, 0.0);
        if (x < 52.000000) return vec3(187.0, x - 26.000000, 1.0);
        if (x < 60.000000) return vec3(1.0, x - 52.000000, 2.0);
        return vec3(-1.0);
    }
    if (grade == 7.0) {
        x += 30.000000;
        if (x < 0.0) return vec3(-1.0);
        if (x < 26.000000) return vec3(176.0, x - 0.000000, 0.0);
        if (x < 52.000000) return vec3(132.0, x - 26.000000, 1.0);
        if (x < 60.000000) return vec3(1.0, x - 52.000000, 2.0);
        return vec3(-1.0);
    }
    if (grade == 8.0) {
        x += 30.000000;
        if (x < 0.0) return vec3(-1.0);
        if (x < 26.000000) return vec3(112.0, x - 0.000000, 0.0);
        if (x < 52.000000) return vec3(132.0, x - 26.000000, 1.0);
        if (x < 60.000000) return vec3(1.0, x - 52.000000, 2.0);
        return vec3(-1.0);
    }
    if (grade == 9.0) {
        x += 34.000000;
        if (x < 0.0) return vec3(-1.0);
        if (x < 26.000000) return vec3(112.0, x - 0.000000, 0.0);
        if (x < 52.000000) return vec3(132.0, x - 26.000000, 1.0);
        if (x < 60.000000) return vec3(1.0, x - 52.000000, 2.0);
        if (x < 68.000000) return vec3(1.0, x - 60.000000, 3.0);
        return vec3(-1.0);
    }
    if (grade == 10.0) {
        x += 45.000000;
        if (x < 0.0) return vec3(-1.0);
        if (x < 26.000000) return vec3(113.0, x - 0.000000, 0.0);
        if (x < 52.000000) return vec3(197.0, x - 26.000000, 1.0);
        if (x < 71.000000) return vec3(64.0, x - 52.000000, 2.0);
        if (x < 90.000000) return vec3(64.0, x - 71.000000, 3.0);
        return vec3(-1.0);
    }
    if (grade == 11.0) {
        x += 58.000000;
        if (x < 0.0) return vec3(-1.0);
        if (x < 26.000000) return vec3(137.0, x - 0.000000, 0.0);
        if (x < 52.000000) return vec3(112.0, x - 26.000000, 1.0);
        if (x < 78.000000) return vec3(130.0, x - 52.000000, 2.0);
        if (x < 97.000000) return vec3(64.0, x - 78.000000, 3.0);
        if (x < 116.000000) return vec3(64.0, x - 97.000000, 4.0);
        return vec3(-1.0);
    }
    if (grade == 12.0) {
        x += 60.000000;
        if (x < 0.0) return vec3(-1.0);
        if (x < 26.000000) return vec3(111.0, x - 0.000000, 0.0);
        if (x < 52.000000) return vec3(158.0, x - 26.000000, 1.0);
        if (x < 78.000000) return vec3(137.0, x - 52.000000, 2.0);
        if (x < 104.000000) return vec3(218.0, x - 78.000000, 3.0);
        if (x < 112.000000) return vec3(1.0, x - 104.000000, 4.0);
        if (x < 120.000000) return vec3(1.0, x - 112.000000, 5.0);
        return vec3(-1.0);
    }
    return vec3(-1.0);
}
const highp vec4 MAP_WORLD_GLYPHS = vec4(74.0, 171.0, -1.0, -1.0);
const highp vec4 MAP_WORLD_ADVANCES = vec4(26.000000, 26.000000, 0.000000, 0.000000);
const highp float MAP_WORLD_WIDTH = 52.000000;
const highp vec4 MAP_RESUME_GLYPHS = vec4(183.0, 185.0, -1.0, -1.0);
const highp vec4 MAP_RESUME_ADVANCES = vec4(26.000000, 26.000000, 0.000000, 0.000000);
const highp float MAP_RESUME_WIDTH = 52.000000;
const highp vec4 MAP_NO_PROGRESS_GLYPHS = vec4(146.0, 143.0, 209.0, 125.0);
const highp vec4 MAP_NO_PROGRESS_ADVANCES = vec4(26.000000, 26.000000, 26.000000, 26.000000);
const highp float MAP_NO_PROGRESS_WIDTH = 104.000000;
const highp vec4 MAP_CALIBRATION_GLYPHS = vec4(154.0, 90.0, -1.0, -1.0);
const highp vec4 MAP_CALIBRATION_ADVANCES = vec4(26.000000, 26.000000, 0.000000, 0.000000);
const highp float MAP_CALIBRATION_WIDTH = 52.000000;
const highp vec4 MAP_UNAVAILABLE_GLYPHS = vec4(146.0, 150.0, 126.0, 141.0);
const highp vec4 MAP_UNAVAILABLE_ADVANCES = vec4(26.000000, 26.000000, 26.000000, 26.000000);
const highp float MAP_UNAVAILABLE_WIDTH = 104.000000;
const highp vec4 MAP_EXIT_GLYPHS = vec4(211.0, 91.0, -1.0, -1.0);
const highp vec4 MAP_EXIT_ADVANCES = vec4(26.000000, 26.000000, 0.000000, 0.000000);
const highp float MAP_EXIT_WIDTH = 52.000000;
