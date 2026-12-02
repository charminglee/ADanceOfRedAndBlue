// 按位宽拆分十位字段，每个输出都在 highp float 的精确整数范围内。
highp vec2 splitBoardWord(highp float word, highp float base) {
    highp vec3 digits = decodeRenderWord(word) * (vec3(1.0, 1024.0, 1048576.0) / base);
    return vec2(dot(fract(digits), vec3(base)), dot(floor(digits), vec3(1.0)));
}

void decodeBoardFields(
    highp float camera, highp vec3 cameraDigits, inout highp vec4 feedback, inout highp vec4 track,
    inout highp vec4 orbit, out highp vec4 labels, out highp float lastLabel, out highp float backgroundTick
) {
    highp vec2 tempo = splitBoardWord(feedback.x, 1024.0);
    highp vec2 clock = splitBoardWord(track.z, 16777216.0);
    highp vec2 floorWord = splitBoardWord(track.w, TRACK_FLOOR_BASE);
    highp vec2 planetX = splitBoardWord(orbit.x, 65536.0);
    highp vec2 planetY = splitBoardWord(orbit.y, 65536.0);
    // 低 8 位来自三个字内的空位，高 6 位来自编码值的符号。
    highp float flags = dot(1.0 - step(vec4(0.0), vec4(camera, feedback.x, track.zw)), vec4(1.0, 2.0, 4.0, 8.0));
    flags += dot(1.0 - step(vec2(0.0), orbit.xy), vec2(16.0, 32.0));
    backgroundTick = floor(tempo.x / 32.0) + 32.0 * floor(cameraDigits.z / 256.0)
        + 128.0 * floor(planetX.y / 8192.0) + 256.0 * flags;
    feedback.x = mod(tempo.x, 32.0);
    track.zw = vec2(clock.x, floorWord.x);
    orbit.xy = (vec2(planetX.x, planetY.x) - 30000.0) / 10000.0;

    // 第四条分布在当前砖号和球位 Y，第五条分布在轨道时钟和节奏图标。
    labels = vec4(mod(planetX.y, 8192.0), mod(planetY.y, 8192.0), mod(tempo.y, 8192.0),
                  floorWord.y + 4096.0 * floor(planetY.y / 8192.0));
    lastLabel = floor(tempo.y / 8192.0) + 128.0 * clock.y;
}

vec3 gradeTint(float grade) {
    if (grade > 11.5) return vec3(0.0, 255.0, 237.0) / 255.0;
    if (grade > 9.5) return vec3(217.0, 88.0, 255.0) / 255.0;
    if (grade < 1.5 || grade > 8.5) return vec3(1.0, 0.0, 0.0);
    if (grade < 2.5 || grade > 7.5) return vec3(255.0, 111.0, 78.0) / 255.0;
    if (grade < 3.5 || grade > 6.5) return vec3(252.0, 255.0, 77.0) / 255.0;
    return vec3(96.0, 255.0, 78.0) / 255.0;
}

vec3 drawJudgment(
    vec3 color, highp vec2 p, BoardView view, highp vec2 focus, highp float poseAtRank,
    highp float variant, highp float tick, highp float word
) {
    highp float address = trackTexel(poseAtRank + floor(word / 1024.0) - 6.0);
    highp float channels = trackPoseChannels(address, variant);
    highp vec2 world = trackCenter(address + 1.0, channels, tick) * view.tileSize - focus;
    highp mat2 inverse = mat2(view.axis.x, -view.axis.y, view.axis.y, view.axis.x);
    highp vec2 tileOffset = (p - view.origin) * view.zoom - (inverse * world) * BOARD_WORLD_SCALE;
    vec2 local = (tileOffset + vec2(0.0, 0.095625)) / (vec2(0.304, 0.057) * 0.8) + 0.5;
    const float shadowShift = 0.0032 / 0.057;
    if (any(lessThan(local, vec2(0.0))) || any(greaterThan(local, vec2(1.0, 1.0 + shadowShift)))) {
        return color;
    }

    float grade = mod(word, 16.0);
    float opacity = mod(floor(word / 16.0), 64.0) / 63.0;
    highp vec2 point = ((local - 0.5) * vec2(8.0, 1.0) - vec2(0.0, 10.0 / 32.0)) * FONT_CELL_SIZE;
    highp vec2 glyph = judgmentFontGlyph(point.x, grade).xy;
    float ink = fontGlyphMask(glyph, point.y);
    float shadow = fontGlyphMask(glyph, point.y - shadowShift * FONT_CELL_SIZE) * (1.0 - ink);
    // 阴影提前消退，笔画保持等级色并直接与棋盘混合。
    float shadowOpacity = opacity * smoothstep(0.45, 1.0, opacity);
    color = mix(color, vec3(0.025), shadow * shadowOpacity);
    return mix(color, gradeTint(grade), ink * opacity);
}

vec3 drawJudgments(vec3 color, vec2 p, BoardView view, highp vec4 track, highp vec4 labels, highp float lastLabel) {
    highp float chart = mod(track.z, TRACK_CHART_BASE);
    if (chart < 0.5) return color;
    highp float header = (chart - 1.0) * TRACK_CHART_HEADER;
    highp float rank = trackTexel(trackTexel(header + 6.0) + track.w);
    highp float poseAtRank = trackTexel(header + 7.0) + rank;
    highp float variant = floor(mod(track.z, TRACK_WORD_BASE) / TRACK_CHART_BASE);
    highp float tick = floor(track.z / TRACK_WORD_BASE);
    highp vec2 focus = track.xy + view.focus;
    for (int i = 0; i < 4; ++i) {
        if (labels[i] == 0.0) return color;
        color = drawJudgment(color, p, view, focus, poseAtRank, variant, tick, labels[i]);
    }
    if (lastLabel != 0.0) {
        color = drawJudgment(color, p, view, focus, poseAtRank, variant, tick, lastLabel);
    }
    return color;
}
