#ifndef ADRB_TRACK_H
#define ADRB_TRACK_H

#include "adrb_track_layout.h"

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

highp float trackCell(highp vec2 cell, highp float chart) {
    highp float header = (chart - 1.0) * 4.0;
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

vec3 drawTrack(vec3 background, highp vec2 point, highp float chart, highp float step, float tempoFrame) {
    if (chart < 0.5) return background;
    highp vec2 cell = floor(point);
    highp float start = trackCell(cell, chart);
    if (start == 0.0) return background;
    highp float count = trackTexel(start);
    highp vec2 local = point - cell;
    vec3 color = vec3(0.0);
    float transmission = 1.0;

    // 按砖号从前到后累加。前层完全不透明时，后续图层不再影响这个像素。
    for (int tile = 0; tile < TRACK_CELL_TILES; ++tile) {
        if (float(tile) >= count || transmission <= 0.0) break;
        highp float address = start + 1.0 + 3.0 * float(tile);
        highp float center = trackTexel(address + 1.0);
        highp vec2 offset = vec2(mod(center, 4096.0), floor(center / 4096.0)) / 1024.0 - 1.0;
        if (any(greaterThan(abs(local - offset), vec2(0.62)))) continue;
        highp float geometry = trackTexel(address + 2.0);
        vec2 entry = -directionVector(mod(geometry, 1024.0));
        vec2 exit = directionVector(mod(floor(geometry / 1024.0), 1024.0));
        highp float relative = trackTexel(address) - step;
        float marker = relative < 0.0 ? 0.0 : floor(geometry / 1048576.0);
        vec4 layer = trackTileInk(TEXTURE_0, local - offset, entry, exit, relative, marker, tempoFrame);
        color += transmission * layer.rgb;
        transmission *= 1.0 - layer.a;
    }
    return color + transmission * background;
}

#endif
