#ifndef ADRB_TRACK_H
#define ADRB_TRACK_H

#include "adrb_track_layout.h"
#include "adrb_track_ease.h"

vec2 directionVector(float code) {
    if (code < 0.5) {
        return vec2(0.0);
    }
    highp float radians = (code - 1.0) * (6.283185307179586 / 1020.0);
    return vec2(cos(radians), sin(radians));
}

highp float trackTexel(highp float address) {
    highp vec2 pixel = vec2(mod(address, TRACK_ATLAS_SIZE.x), TRACK_LABEL_ROWS + floor(address / TRACK_ATLAS_SIZE.x));
    highp vec3 bytes = floor(texture2D(TEXTURE_2, (pixel + 0.5) / TRACK_ATLAS_SIZE).rgb * 255.0 + 0.5);
    return dot(bytes, vec3(1.0, 256.0, 65536.0));
}

highp float trackCell(highp vec2 cell, highp float header) {
    highp float size = trackTexel(header);
    highp float base = trackTexel(header + 1.0);
    highp vec2 factors = vec2(trackTexel(header + 2.0), trackTexel(header + 3.0));
    highp vec2 keyed = mod(mod(cell, size) * factors, size);
    highp float bucket = mod(keyed.x + keyed.y, size);
    for (int probe = 0; probe < TRACK_BUCKET_PROBES; ++probe) {
        highp float address = base + bucket * 3.0;
        highp float start = trackTexel(address);
        if (start == 0.0) break;
        highp vec2 key = vec2(trackTexel(address + 1.0), trackTexel(address + 2.0)) - 8388608.0;
        if (all(equal(cell, key))) return start;
        bucket = mod(bucket + 1.0, size);
    }
    return 0.0;
}

highp float trackPose(highp float address) {
    return (trackTexel(address) - 8388608.0) / TRACK_POSE_STEPS;
}

highp float trackChannel(highp float base, highp float timeline, highp float tick) {
    if (timeline == 0.0) return base;
    highp float count = trackTexel(timeline);
    for (int i = 0; i < TRACK_CHANNEL_TWEENS; ++i) {
        if (float(i) >= count) break;
        highp float from = timeline + 1.0 + (count - 1.0 - float(i)) * 5.0;
        highp float start = trackTexel(from);
        if (tick < start) continue;
        highp float end = trackTexel(from + 1.0);
        highp float target = trackPose(from + 3.0);
        if (tick >= end) return target;
        float elapsed = (tick - start) / (end - start);
        return mix(trackPose(from + 2.0), target, trackEase(trackTexel(from + 4.0), elapsed));
    }
    return base;
}

highp float trackAnimatedPose(highp float pose, highp float channels, highp float axis, highp float tick) {
    highp float original = trackPose(pose + axis);
    if (channels == 0.0) return original;
    return trackChannel(original, trackTexel(channels + axis), tick);
}

vec3 drawTrack(vec3 background, highp vec2 point, highp float word, highp float step, float tempoFrame) {
    highp float chart = mod(word, TRACK_CHART_BASE);
    if (chart < 0.5) return background;
    highp float header = (chart - 1.0) * TRACK_CHART_HEADER;
    highp float variant = floor(mod(word, TRACK_WORD_BASE) / TRACK_CHART_BASE);
    highp float tick = floor(word / TRACK_WORD_BASE);
    highp float start = trackCell(floor(point), header);
    if (start == 0.0) return background;
    highp float count = trackTexel(start);
    float halfWidth = trackPose(header + 4.0);
    vec3 color = vec3(0.0);
    float transmission = 1.0;

    // 候选格覆盖砖的整个动作范围；先计算所在帧的轮廓，再按砖号合成。
    for (int tile = 0; tile < TRACK_CELL_TILES; ++tile) {
        if (float(tile) >= count || transmission <= 0.0) break;
        highp float cellEntry = start + 1.0 + 2.0 * float(tile);
        highp float address = trackTexel(cellEntry + 1.0);
        highp float pose = address + 1.0;
        highp float channels = trackTexel(address + 7.0);
        if (channels != 0.0) channels += 6.0 * variant;
        highp vec2 center = vec2(
            trackAnimatedPose(pose, channels, 0.0, tick), trackAnimatedPose(pose, channels, 1.0, tick)
        );
        vec2 delta = point - center;
        vec2 scale = vec2(
            trackAnimatedPose(pose, channels, 3.0, tick), trackAnimatedPose(pose, channels, 4.0, tick)
        );
        if (any(equal(scale, vec2(0.0))) || length(delta) > 0.75 * max(abs(scale.x), abs(scale.y))) continue;
        float opacity = clamp(trackAnimatedPose(pose, channels, 5.0, tick), 0.0, 1.0);
        if (opacity == 0.0) continue;
        float angle = radians(trackAnimatedPose(pose, channels, 2.0, tick));
        float c = cos(angle);
        float s = sin(angle);
        vec2 local = mat2(c, -s, s, c) * delta / scale;
        highp float geometry = trackTexel(address);
        vec2 entry = -directionVector(mod(geometry, 1024.0));
        vec2 exit = directionVector(mod(floor(geometry / 1024.0), 1024.0));
        highp float relative = trackTexel(cellEntry) - step;
        float marker = relative < 0.0 ? 0.0 : floor(geometry / 1048576.0);
        vec4 layer = trackTileInk(TEXTURE_0, local, entry, exit, relative, marker, tempoFrame, halfWidth) * opacity;
        color += transmission * layer.rgb;
        transmission *= 1.0 - layer.a;
    }
    return color + transmission * background;
}

#endif
