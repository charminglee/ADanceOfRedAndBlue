const vec2 RESULT_ATLAS = vec2(384.0, 1088.0);
const vec2 RESULT_SHADOW = vec2(0.002, 0.004);
const vec3 RESULT_WHITE = vec3(1.0);
const vec3 RESULT_YELLOW = vec3(1.0, 0.96, 0.26);
const vec3 RESULT_GREEN = vec3(0.38, 1.0, 0.30);
const vec3 RESULT_ORANGE = vec3(1.0, 0.43, 0.30);

float resultStampAlpha(vec2 local, vec2 stamp, vec2 size) {
    if (!contains(local, vec4(0.0, 0.0, 1.0, 1.0))) return 0.0;
    vec2 texel = stamp + clamp(local * size, vec2(0.5), size - 0.5);
    return texture2D(TEXTURE_0, texel / vec2(512.0, 2048.0)).a;
}

vec3 resultStamp(vec3 color, vec2 p, vec2 origin, vec2 size, vec2 stamp, vec2 stampSize) {
    float shadow = resultStampAlpha((p - origin - RESULT_SHADOW) / size, stamp, stampSize);
    float face = resultStampAlpha((p - origin) / size, stamp, stampSize);
    return mix(mix(color, vec3(0.035), 0.85 * shadow), RESULT_WHITE, face);
}

float resultNumberAlpha(vec2 local, highp float value, bool percent) {
    if (local.x < 0.0 || local.x >= 9.0 || local.y < 0.0 || local.y > 1.0) return 0.0;
    highp float column = floor(local.x);
    highp float glyph = 12.0; // 旧存档缺少统计时显示一条短横线。
    if (value < 0.0) {
        if (column > 0.0) return 0.0;
    } else {
        highp float places = value < 10.0 ? 1.0 : (value < 100.0 ? 2.0 : (value < 1000.0 ? 3.0 :
            (value < 10000.0 ? 4.0 : (value < 100000.0 ? 5.0 : (value < 1000000.0 ? 6.0 : 7.0)))));
        if (percent) places = max(3.0, places);
        highp float decimalColumn = places - 2.0;
        if (column >= places + (percent ? 2.0 : 0.0)) return 0.0;
        if (percent && column == decimalColumn) {
            glyph = 10.0;
        } else if (percent && column == places + 1.0) {
            glyph = 11.0;
        } else {
            highp float index = column - (percent && column > decimalColumn ? 1.0 : 0.0);
            highp float divisor = floor(pow(10.0, places - 1.0 - index) + 0.5);
            glyph = mod(floor(value / divisor), 10.0);
        }
    }
    vec2 point = vec2(fract(local.x), local.y);
    if (glyph < 10.0) {
        vec2 atlas = vec2((glyph + clamp(point.x, 0.02, 0.98)) / 10.0,
            (27.0 + clamp(point.y, 0.02, 0.98)) / 32.0);
        return texture2D(TEXTURE_0, atlas).a;
    }
    vec2 stamp = RESULT_ATLAS + vec2(32.0 * (glyph - 10.0), 320.0);
    return resultStampAlpha(point, stamp, vec2(32.0));
}

vec3 resultEntry(vec3 color, vec2 p, vec2 origin, float row, highp float value, bool percent, vec3 tint) {
    const vec2 captionSize = vec2(0.158, 0.064);
    color = resultStamp(color, p, origin - vec2(captionSize.x, 0.0), captionSize,
        RESULT_ATLAS + vec2(0.0, 64.0 + row * 32.0), vec2(128.0, 32.0));
    vec2 glyphSize = vec2(!percent && value >= 1000.0 ? 0.017 : 0.022, 0.064);
    float shadow = resultNumberAlpha((p - origin - RESULT_SHADOW) / glyphSize, value, percent);
    float face = resultNumberAlpha((p - origin) / glyphSize, value, percent);
    return mix(mix(color, vec3(0.035), 0.85 * shadow), tint, face);
}

highp vec2 resultCountPair(highp float word, bool available) {
    if (!available) return vec2(-1.0);
    highp vec3 decoded = decodeRenderWord(word);
    return vec2(decoded.x + 1024.0 * mod(decoded.y, 32.0), floor(decoded.y / 32.0) + 32.0 * decoded.z);
}

vec3 drawResultTitle(vec3 color, vec2 p, highp float titleWord) {
    const vec2 songCenter = vec2(0.5, 0.084);
    highp float titleRowSize = 32.0 / TRACK_LABEL_ROWS;
    highp float titleRow = (floor(titleWord / 32.0) + 0.5) * titleRowSize;
    vec2 songPoint = songCenter + (p - songCenter) / 1.36;
    color = songLabel(color, songPoint - RESULT_SHADOW / 1.36, songCenter, titleRow, titleRowSize, vec3(0.035));
    return songLabel(color, songPoint, songCenter, titleRow, titleRowSize, RESULT_WHITE);
}

vec3 failResultBackground(vec2 p) {
    vec3 color = mix(vec3(0.052, 0.056, 0.086), vec3(0.19, 0.097, 0.104), p.y * p.y);
    highp vec2 grid = p * vec2(124.0, 82.0);
    highp vec2 cell = floor(grid);
    highp float seed = fract(dot(cell, vec2(0.347, 0.713)) * (1.0 + dot(cell, vec2(0.123, 0.087))));
    vec2 center = 0.22 + 0.56 * fract(seed * vec2(13.7, 23.1));
    float radius = mix(0.066, 0.18, seed);
    float star = (1.0 - smoothstep(radius * 0.15, radius, distance(fract(grid), center))) * seed * seed;
    return color + vec3(0.35, 0.32, 0.34) * star;
}

vec3 drawFailResult(vec3 color, vec2 p, highp vec4 feedback) {
    const vec2 completionAtlas = vec2(0.0, 1664.0);
    const vec2 glyphSize = vec2(0.061, 0.171);
    const vec2 captionSize = vec2(0.246, glyphSize.y);
    const float gap = 0.026;
    float completion = feedback.y;
    float digits = completion < 10.0 ? 1.0 : (completion < 100.0 ? 2.0 : 3.0);
    float numberWidth = (digits + 1.0) * glyphSize.x;
    vec2 origin = vec2(0.5 - 0.5 * (numberWidth + gap + captionSize.x), 0.645);
    float column = clamp(floor((p.x - origin.x) / glyphSize.x), 0.0, digits);
    float glyph = 10.0;
    if (column < digits) {
        float divisor = floor(pow(10.0, digits - 1.0 - column) + 0.5);
        glyph = mod(floor(completion / divisor), 10.0);
    }
    color = drawResultTitle(color, p, feedback.x);
    color = resultStamp(color, p, origin + vec2(column * glyphSize.x, 0.0), glyphSize,
        completionAtlas + vec2(32.0 * glyph, 0.0), vec2(32.0, 64.0));
    return resultStamp(color, p, origin + vec2(numberWidth + gap, 0.0), captionSize,
        completionAtlas + vec2(352.0, 0.0), vec2(160.0, 64.0));
}

vec3 drawClearResult(vec3 color, vec2 p, highp vec2 counts, highp vec4 feedback) {
    color = drawResultTitle(color, p, feedback.x);
    color = resultStamp(color, p, vec2(0.325, 0.26), vec2(0.35, 0.213), RESULT_ATLAS, vec2(128.0, 64.0));

    bool available = feedback.y >= 0.0;
    highp vec2 first = resultCountPair(counts.x, available);
    highp vec2 second = resultCountPair(counts.y, available);
    highp vec2 third = resultCountPair(feedback.z, available);
    color = resultEntry(color, p, vec2(0.365, 0.614), 0.0, first.x, false, RESULT_YELLOW);
    color = resultEntry(color, p, vec2(0.522, 0.614), 1.0, first.y, false, RESULT_GREEN);
    color = resultEntry(color, p, vec2(0.696, 0.614), 2.0, second.x, false, RESULT_YELLOW);
    color = resultEntry(color, p, vec2(0.365, 0.671), 3.0, second.y, false, vec3(1.0, 0.12, 0.1));
    color = resultEntry(color, p, vec2(0.522, 0.671), 4.0, third.x, false, RESULT_ORANGE);
    color = resultEntry(color, p, vec2(0.696, 0.671), 5.0, third.y, false, RESULT_ORANGE);
    color = resultEntry(color, p, vec2(0.386, 0.728), 6.0, feedback.y, true, RESULT_WHITE);
    return resultEntry(color, p, vec2(0.710, 0.728), 7.0, feedback.w, false, RESULT_WHITE);
}
