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
    highp vec2 pixel = vec2(mod(address, TRACK_ATLAS_SIZE.x), floor(address / TRACK_ATLAS_SIZE.x));
    highp vec3 bytes = floor(texture2D(TEXTURE_2, (pixel + 0.5) / TRACK_ATLAS_SIZE).rgb * 255.0 + 0.5);
    return dot(bytes, vec3(1.0, 256.0, 65536.0));
}

highp float trackCell(highp vec2 cell, highp float header, highp float base) {
    highp float size = trackTexel(header);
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

highp float trackPoseChannels(highp float address, highp float variant) {
    highp float channels = trackTexel(address + 7.0);
    return channels == 0.0 ? 0.0 : channels + 6.0 * variant;
}

highp vec2 trackCenter(highp float pose, highp float channels, highp float tick) {
    return vec2(trackAnimatedPose(pose, channels, 0.0, tick), trackAnimatedPose(pose, channels, 1.0, tick));
}

float trackSegmentDistance(vec2 p, vec2 a, vec2 b) {
    vec2 pa = p - a;
    vec2 ba = b - a;
    float h = clamp(dot(pa, ba) / max(dot(ba, ba), 1e-10), 0.0, 1.0);
    return length(pa - ba * h);
}

float trackRoundFactor(float shortAngle) {
    float t = 0.0;
    if (shortAngle < 0.08726646) {
        t = 1.0;
    } else if (shortAngle < 0.52359878) {
        t = mix(1.0, 0.83, sqrt((shortAngle - 0.08726646) / 0.43633231));
    } else if (shortAngle < 0.78539816) {
        t = mix(0.83, 0.77, (shortAngle - 0.52359878) / 0.26179939);
    } else if (shortAngle < 1.57079633) {
        t = mix(0.77, 0.15, pow(max(1e-6, (shortAngle - 0.78539816) / 0.78539816), 0.7));
    } else if (shortAngle < 2.09439510) {
        t = mix(0.15, 0.0, sqrt((shortAngle - 1.57079633) / 0.52359878));
    }
    return t < 0.001 ? 0.0 : t;
}

float trackLongEdge(vec2 local, highp float geometry, float halfWidth) {
    // 端头外延半个边框宽，让相邻两砖的连接边框在接缝处重合为一道边框。
    const float baseHalfLength = 0.5;
    const float halfLength = baseHalfLength + 0.5 * TRACK_BORDER_WIDTH;
    highp float entryCode = mod(geometry, 1024.0);
    highp float exitCode = mod(floor(geometry / 1024.0), 1024.0);
    bool midSpin = floor(geometry / 1048576.0) >= 8.0;
    vec2 d0 = -directionVector(entryCode);
    vec2 d1 = directionVector(exitCode);
    if (entryCode < 0.5) {
        d0 = midSpin ? d1 : -d1;
    }
    if (exitCode < 0.5) {
        d1 = -d0;
    }

    float cosTheta = clamp(dot(d0, d1), -1.0, 1.0);
    if (cosTheta < -0.99999) {
        vec2 box = vec2(abs(dot(local, d0)) - halfLength, abs(dot(local, vec2(-d0.y, d0.x))) - halfWidth);
        return length(max(box, 0.0)) + min(max(box.x, box.y), 0.0);
    }
    if (cosTheta > 0.99999) {
        vec2 shifted = local + d0 * (baseHalfLength / 12.0);
        float x = dot(shifted, d0);
        float y = abs(dot(shifted, vec2(-d0.y, d0.x)));
        float shortLength = baseHalfLength * (2.0 / 3.0);
        if (!midSpin) {
            if (x <= 0.0) {
                return length(vec2(x, y)) - halfWidth;
            }
            vec2 box = vec2(x - shortLength, y - halfWidth);
            return length(max(box, 0.0)) + min(max(box.x, box.y), 0.0);
        }
        bool inside = x <= shortLength && y <= halfWidth && (y - x) <= halfWidth;
        vec2 q = vec2(x, y);
        float dist = min(
            trackSegmentDistance(q, vec2(-halfWidth, 0.0), vec2(0.0, halfWidth)),
            min(
                trackSegmentDistance(q, vec2(0.0, halfWidth), vec2(shortLength, halfWidth)),
                trackSegmentDistance(q, vec2(shortLength, halfWidth), vec2(shortLength, 0.0))
            )
        );
        return inside ? -dist : dist;
    }

    vec2 bisector = normalize(d0 + d1);
    vec2 q = vec2(dot(local, bisector), abs(dot(local, vec2(-bisector.y, bisector.x))));
    float c = clamp(dot(d0, bisector), 0.0, 1.0);
    float s = sqrt(max(0.0, 1.0 - c * c));
    float t = trackRoundFactor(2.0 * atan(s, c));
    float dc = (1.0 - t) * halfWidth / s;
    float radius = t * halfWidth;

    vec2 u1 = vec2(c, s);
    vec2 n1 = vec2(-s, c);
    vec2 u0 = vec2(c, -s);
    vec2 m0 = vec2(s, c);

    float along1 = dot(q, u1);
    float side1 = dot(q, n1);
    float along0 = dot(q, u0);
    float side0 = dot(q, m0);
    float ut = -dc * c;
    float arcDist = length(q - vec2(-dc, 0.0)) - radius;
    float outerDist = along1 <= ut ? arcDist : (side1 - halfWidth);
    bool inside = (along1 >= 0.0 && along1 <= halfLength && abs(side1) <= halfWidth)
        || (along0 >= 0.0 && along0 <= halfLength && abs(side0) <= halfWidth)
        || (along1 <= 0.0 && outerDist <= 0.0);

    vec2 p1 = vec2(-dc - radius * s, radius * c);
    vec2 p2 = u1 * halfLength + n1 * halfWidth;
    float dist = trackSegmentDistance(q, p1, p2);
    if (radius > 0.0 && along1 <= ut) {
        dist = min(dist, abs(arcDist));
    }

    if (s * halfLength >= c * halfWidth) {
        vec2 p3 = u1 * halfLength - n1 * halfWidth;
        vec2 p4 = vec2(halfWidth / s, 0.0);
        dist = min(dist, min(trackSegmentDistance(q, p2, p3), trackSegmentDistance(q, p3, p4)));
    } else {
        float h = (halfWidth - 2.0 * s * c * halfLength) / (c * c - s * s);
        vec2 p3 = u1 * halfLength + n1 * h;
        vec2 p4 = u0 * halfLength + m0 * halfWidth;
        vec2 p5 = vec2(halfLength / c, 0.0);
        dist = min(
            dist,
            min(
                trackSegmentDistance(q, p2, p3),
                min(trackSegmentDistance(q, p3, p4), trackSegmentDistance(q, p4, p5))
            )
        );
    }
    return inside ? -dist : dist;
}

float trackEffectProgress(highp float from, highp float tick) {
    highp float end = trackTexel(from + 1.0);
    if (tick >= end) return 1.0;
    highp float start = trackTexel(from);
    if (tick <= start) return 0.0;
    return (tick - start) / (end - start);
}

float trackEffectLinear(float base, highp float timeline, highp float tick) {
    if (timeline == 0.0) return base;
    highp float count = trackTexel(timeline);
    for (int i = 0; i < TRACK_EFFECT_TWEENS; ++i) {
        if (float(i) >= count) break;
        highp float from = timeline + 1.0 + (count - 1.0 - float(i)) * 5.0;
        highp float start = trackTexel(from);
        if (tick < start) continue;
        highp float end = trackTexel(from + 1.0);
        float target = trackPose(from + 3.0);
        if (tick >= end) return target;
        return mix(trackPose(from + 2.0), target, (tick - start) / (end - start));
    }
    return base;
}

void applyTrackEffect(
    highp float address, highp float tick, inout highp vec2 center, inout highp vec2 scale,
    inout float angle, inout float opacity, out vec4 tint, out vec4 flash
) {
    highp float mode = trackTexel(address);
    highp float channels = trackTexel(address + 1.0);
    float alpha = trackTexel(address + 3.0);
    tint = vec4(0.0);
    flash = vec4(1.0, 1.0, 1.0, 0.0);
    if (alpha > 0.0) {
        highp float rgb = trackTexel(address + 2.0);
        tint = vec4(mod(floor(rgb / vec3(1.0, 256.0, 65536.0)), 256.0) / 255.0, 1.0);
        opacity *= (alpha - 1.0) / 255.0;
    }
    if (channels == 0.0) return;

    float appearType = mod(mode, 4.0);
    float disappearType = mod(floor(mode / 4.0), 4.0);
    if (appearType > 0.0) {
        float appear = trackEffectProgress(trackTexel(channels) + 1.0, tick);
        if (appearType == 1.0) {
            opacity *= appear;
        } else {
            appear = sin(appear * 1.57079632679);
            center += vec2(trackPose(address + 4.0), trackPose(address + 5.0)) * (1.0 - appear);
            scale *= appear;
        }
    }
    if (disappearType > 0.0) {
        float disappear = trackEffectProgress(trackTexel(channels + 1.0) + 1.0, tick);
        if (disappearType == 1.0) {
            opacity *= 1.0 - disappear;
        } else {
            disappear = sin(disappear * 1.57079632679);
            center += vec2(trackPose(address + 6.0), trackPose(address + 7.0)) * disappear;
            scale *= 1.0 - disappear;
        }
    }
    opacity *= trackEffectLinear(floor(mode / 16.0), trackTexel(channels + 2.0), tick);
    flash.a = trackEffectLinear(0.0, trackTexel(channels + 3.0), tick);
    if (flash.a > 0.0) {
        highp float red = trackTexel(channels + 5.0);
        if (red > 0.0) {
            flash.rgb = vec3(
                trackEffectLinear(1.0, red, tick),
                trackEffectLinear(1.0, trackTexel(channels + 6.0), tick),
                trackEffectLinear(1.0, trackTexel(channels + 7.0), tick)
            );
        }
    }

    highp float collectTimeline = trackTexel(channels + 4.0);
    float collect = collectTimeline > 0.0 ? trackEffectProgress(collectTimeline + 1.0, tick) : 0.0;
    if (collect > 0.0) {
        collect = collect * collect * collect;
        vec2 target = vec2(trackPose(address + 8.0), trackPose(address + 9.0));
        center = mix(center, target, collect);
        angle += radians(trackPose(address + 10.0)) * collect;
        scale *= 1.0 - smoothstep(0.65, 1.0, collect);
    }
}

vec3 drawTrack(vec3 background, highp vec2 point, highp float word, highp float step, float tempoFrame) {
    highp float chart = mod(word, TRACK_CHART_BASE);
    if (chart < 0.5) return background;
    highp float header = (chart - 1.0) * TRACK_CHART_HEADER;
    highp float variant = floor(mod(word, TRACK_WORD_BASE) / TRACK_CHART_BASE);
    highp float tick = floor(word / TRACK_WORD_BASE);
    highp float effectRoot = TRACK_EFFECT_INDEX > 0.0 ? trackTexel(TRACK_EFFECT_INDEX + chart - 1.0) : 0.0;
    highp float bucketBase = trackTexel(header + 1.0);
    highp float start = trackCell(floor(point), header, bucketBase);
    if (start == 0.0) return background;
    highp float count = trackTexel(start);
    // 空间索引紧接在最后一块地砖的 8 个数据像素之后。
    highp float finishAddress = bucketBase - 8.0;
    vec3 color = vec3(0.0);
    float transmission = 1.0;
    float shadow = 0.0;

    // 候选格覆盖砖的整个动作范围；先计算所在帧的轮廓，再按砖号合成。
    for (int tile = 0; tile < TRACK_CELL_TILES; ++tile) {
        if (float(tile) >= count || transmission <= 0.0) break;
        highp float cellEntry = start + 1.0 + 2.0 * float(tile);
        highp float address = trackTexel(cellEntry + 1.0);
        highp float pose = address + 1.0;
        highp float channels = trackPoseChannels(address, variant);
        highp float tileIndex = 0.0;
        highp vec2 center = trackCenter(pose, channels, tick);
        highp vec2 scale = vec2(
            trackAnimatedPose(pose, channels, 3.0, tick), trackAnimatedPose(pose, channels, 4.0, tick)
        );
        vec4 tint = vec4(0.0);
        vec4 flash = vec4(1.0, 1.0, 1.0, 0.0);
        float effectRotation = 0.0;
        float effectOpacity = 1.0;
        if (effectRoot > 0.0) {
            tileIndex = trackTexel(cellEntry);
            highp float effect = trackTexel(effectRoot + tileIndex);
            if (effect > 0.0) {
                applyTrackEffect(effect, tick, center, scale, effectRotation, effectOpacity, tint, flash);
            }
        }
        highp vec2 delta = point - center;
        if (effectOpacity == 0.0 || any(equal(scale, vec2(0.0))) || length(delta) > 0.75 * max(abs(scale.x), abs(scale.y))) continue;
        float opacity = clamp(trackAnimatedPose(pose, channels, 5.0, tick), 0.0, 1.0) * effectOpacity;
        if (opacity == 0.0) continue;
        float angle = radians(trackAnimatedPose(pose, channels, 2.0, tick)) + effectRotation;
        float c = cos(angle);
        float s = sin(angle);
        highp vec2 local = mat2(c, -s, s, c) * delta / scale;
        highp float geometry = trackTexel(address);
        float edge = trackLongEdge(local, geometry, TRACK_LONG_HALF_WIDTH);
        if (edge >= TRACK_SHADOW_EXTENT) continue;
        // 阴影统一垫在全部地砖背后，避免相邻砖的阴影压暗连接边框。
        shadow = max(shadow, trackTileShadow(edge) * opacity);
        if (edge >= TRACK_EDGE_AA) continue;
        highp float relative = (effectRoot > 0.0 ? tileIndex : trackTexel(cellEntry)) - step;
        float marker = relative < 0.0 ? 0.0 : mod(floor(geometry / 1048576.0), 8.0);
        vec4 layer = trackTileInk(
            local, edge, relative, marker, tempoFrame, address == finishAddress, tint, flash
        ) * opacity;
        color += transmission * layer.rgb;
        transmission *= 1.0 - layer.a;
    }
    vec3 shaded = mix(background, vec3(0.025, 0.031, 0.038), shadow * 0.72);
    return color + transmission * shaded;
}

#endif
