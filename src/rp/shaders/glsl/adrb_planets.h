#ifndef ADRB_PLANETS_H
#define ADRB_PLANETS_H

const float ORBIT_DASH_COUNT = 20.0;
const float BALL_SCALE = 1.2;
const float ANCHOR_BALL_RADIUS = 0.218 * BALL_SCALE;
const float MOVING_BALL_RADIUS = 0.189 * BALL_SCALE;
const float SMOKE_RADIUS = 0.31;
const float SMOKE_ROUGHNESS = 0.12;
const float SMOKE_MAX_RADIUS = SMOKE_RADIUS * (1.0 + SMOKE_ROUGHNESS);
// 与 SmokeTrail 的 8 个采样间隔使用同一时间尺度。
const float SMOKE_LIFETIME = 0.42;
const float SMOKE_SAMPLE_SECONDS = SMOKE_LIFETIME / 8.0;
const float SPARK_MAX_LIFETIME = 0.34;
const float SPARK_SIZE_SCALE = 2.0;

vec3 sphere(vec3 color, vec2 p, vec2 center, vec3 accent, float radius) {
    vec2 q = (p - center) / radius;
    float d = length(q);
    float body = 1.0 - smoothstep(0.91, 1.07, d);
    float light = clamp(0.40 + 0.46 * sqrt(max(0.0, 1.0 - d * d)) + 0.18 * (q.y - q.x), 0.32, 1.0);
    return mix(color, accent * light, body);
}

vec3 shadeSmoke(vec3 color, vec3 accent, float age, float distance, float puffA, float puffB) {
    // 头部略宽于球体，尾端逐渐收尖。
    float taper = 1.0 - 0.90 * pow(age, 1.25);
    float halfWidth = 0.26 * taper * (1.0 + 0.10 * puffB * age);
    if (distance >= halfWidth) {
        return color;
    }
    float radialFalloff = 1.0 - smoothstep(0.05, 1.0, distance / halfWidth);
    float lifeAlpha = 1.0 - pow(age, 1.35);
    float density = 0.93 + 0.07 * puffA;
    vec3 trailColor = mix(accent, accent * 0.45, age);
    float alpha = clamp(1.14 * radialFalloff * lifeAlpha * density, 0.0, 1.0);
    return mix(color, trailColor, alpha);
}

vec3 smokeTrail(vec3 color, vec2 p, vec2 pivot, vec3 accent, float heading, float span, float elapsed) {
    float spanAbs = abs(span);
    vec2 local = p - pivot;
    float radiusSquared = dot(local, local);
    if (spanAbs < 0.001 || elapsed >= 1.0 || radiusSquared < 0.30 || radiusSquared > 2.20) {
        return color;
    }
    float radius = sqrt(radiusSquared);
    float theta = local.x == 0.0 ? sign(local.y) * 1.570796 : atan(local.y, local.x);
    float dir = sign(span);
    float angleDiff = mod((heading - theta) * dir + 3.14159265, 6.2831853) - 3.14159265;
    if (angleDiff < -0.30 || angleDiff > spanAbs) {
        return color;
    }
    float u = clamp(angleDiff / spanAbs, 0.0, 1.0);
    float age = u + elapsed;
    if (age >= 1.0) {
        return color;
    }
    // 叠加多频柔和扰动，还原粒子圆盘发射带来的蓬松边缘质感
    float puffA = sin(angleDiff * 19.0 + heading * 3.0);
    float puffB = cos(angleDiff * 33.0 - heading * 5.0);
    float radialShift = (puffA * 0.6 + puffB * 0.4) * 0.024 * (0.25 + 0.75 * age);
    float radialDist = abs(radius - (1.0 + radialShift));
    if (angleDiff < 0.0) {
        radialDist = length(vec2(angleDiff, radialDist));
    }
    return shadeSmoke(color, accent, age, radialDist, puffA, puffB);
}

vec2 smokeCoverage(vec2 offset, float age, float clock) {
    float radius = mix(MOVING_BALL_RADIUS, SMOKE_RADIUS, smoothstep(0.0, 0.14, age)) * (1.0 - 0.48 * age);
    float bounds = radius * (1.0 + SMOKE_ROUGHNESS);
    float distanceSquared = dot(offset, offset);
    if (distanceSquared >= bounds * bounds) {
        return vec2(0.0);
    }

    // 用出生相位与离中心线的偏移扰动边缘，让烟纹随拖尾停留并逐渐展开。
    float phase = (clock - age) * 6.2831853;
    float wisp = 0.68 * sin(3.0 * phase + dot(offset, vec2(11.0, -18.0)))
        + 0.32 * cos(7.0 * phase + dot(offset, vec2(29.0, 13.0)));
    wisp *= smoothstep(0.03, 0.26, age);
    radius *= 1.0 + SMOKE_ROUGHNESS * wisp;
    float widthSquared = radius * radius;
    float falloff = 1.0 - smoothstep(0.035 * widthSquared, widthSquared, distanceSquared);
    float opacity = 0.94 * (1.0 - smoothstep(0.05, 1.0, age)) * falloff * (1.0 + 0.06 * wisp);
    return vec2(opacity, opacity * mix(0.89, 0.49, age));
}

vec4 spiralSample(vec2 direction, vec2 remaining, float sweep, float progress) {
    float turn = sweep * progress;
    vec2 perpendicular = vec2(-direction.y, direction.x);
    vec2 radial = direction * cos(turn) + perpendicular * sin(turn);
    float distanceToEnd = mix(remaining.x, remaining.y, progress);
    float radius = 1.0 - distanceToEnd * distanceToEnd;
    vec2 tangent = vec2(-radial.y, radial.x) * (radius * sweep)
        + radial * (-2.0 * distanceToEnd * (remaining.y - remaining.x));
    return vec4(radial * radius, tangent);
}

vec2 spiralCenter(vec2 point, vec2 from, vec2 to, inout float progress) {
    vec2 radii = vec2(length(from), length(to));
    if (min(radii.x, radii.y) < 0.001) {
        return mix(from, to, progress);
    }

    // OutQuad 的 sqrt(1 - 半径) 随发射相位线性减小。
    vec2 remaining = sqrt(max(vec2(0.0), 1.0 - radii));
    float sweep = atan(from.x * to.y - from.y * to.x, dot(from, to));
    vec2 direction = from / radii.x;
    vec4 samplePoint = spiralSample(direction, remaining, sweep, progress);
    float tangentSquared = dot(samplePoint.zw, samplePoint.zw);
    progress = clamp(progress + dot(point - samplePoint.xy, samplePoint.zw) / max(0.000001, tangentSquared), 0.0, 1.0);
    return spiralSample(direction, remaining, sweep, progress).xy;
}

vec2 smokeSegment(
    vec2 point, vec2 from, vec2 to, float link, vec2 pivot, float age, float interval, float clock, bool spiral
) {
    vec2 radial = point - pivot;
    float radiusSquared = dot(radial, radial);
    if (link > 1.5 && (radiusSquared < (1.0 - SMOKE_MAX_RADIUS) * (1.0 - SMOKE_MAX_RADIUS)
        || radiusSquared > (1.0 + SMOKE_MAX_RADIUS) * (1.0 + SMOKE_MAX_RADIUS))) {
        return vec2(0.0);
    }

    vec2 chord = to - from;
    float chordLength = length(chord);
    vec2 middle = (from + to) * 0.5;
    vec2 offset = point - middle;
    float bounds = chordLength * 0.5 + SMOKE_MAX_RADIUS;
    if (link < 1.5 && dot(offset, offset) > bounds * bounds) {
        return vec2(0.0);
    }
    if (chordLength < 0.001) {
        return smokeCoverage(offset, age, clock);
    }

    vec2 tangent = chord / chordLength;
    float along = dot(offset, tangent);
    float progress = clamp(0.5 + along / chordLength, 0.0, 1.0);
    if (spiral) {
        vec2 center = spiralCenter(point, from, to, progress);
        return smokeCoverage(point - center, age + (1.0 - progress) * interval, clock);
    }
    if (link > 1.5) {
        // 走向保留半圈弧的方向，极短段的量化误差则可能使两端次序互换。
        vec2 outward = vec2(-tangent.y, tangent.x) * (link < 2.5 ? 1.0 : -1.0);
        float depth = dot(middle - pivot, outward);
        if (depth < 0.0 && chordLength < 1.0) {
            outward = -outward;
            depth = -depth;
        }
        float radialLength = sqrt(radiusSquared);
        if (dot(radial, outward) >= radialLength * depth) {
            float scale = 1.0 / radialLength;
            progress = clamp(0.5 + along * scale / chordLength, 0.0, 1.0);
            return smokeCoverage(radial * (1.0 - scale), age + (1.0 - progress) * interval, clock);
        }
        progress = step(0.0, along);
    }
    return smokeCoverage(point - mix(from, to, progress), age + (1.0 - progress) * interval, clock);
}

vec3 smokePivotFit(vec2 from, vec2 to, float link) {
    vec2 chord = to - from;
    float weight = dot(chord, chord);
    vec2 inward = vec2(chord.y, -chord.x) * (link < 2.5 ? 1.0 : -1.0);
    vec2 center = (from + to) * (0.5 * weight) + inward * sqrt(weight * max(0.0, 1.0 - 0.25 * weight));
    return vec3(center, weight);
}

vec2 smokeCurveSegment(
    vec2 point, vec2 before, vec2 from, vec2 to, vec2 after, float age, float interval, float clock
) {
    // 相邻段共享同一切线，消除收拢拖尾逐段直连产生的折角。
    vec2 firstTangent = (to - before) * 0.5;
    vec2 lastTangent = (after - from) * 0.5;
    vec2 middle = (from + to) * 0.5;
    float bounds = max(max(length(from - middle), length(to - middle)),
        max(length(from + firstTangent / 3.0 - middle), length(to - lastTangent / 3.0 - middle))) + SMOKE_MAX_RADIUS;
    if (dot(point - middle, point - middle) > bounds * bounds) return vec2(0.0);

    vec2 chord = to - from;
    float progress = clamp(dot(point - from, chord) / max(0.000001, dot(chord, chord)), 0.0, 1.0);
    vec2 cubic = 2.0 * (from - to) + firstTangent + lastTangent;
    vec2 quadratic = 3.0 * (to - from) - 2.0 * firstTangent - lastTangent;
    for (int iteration = 0; iteration < 3; ++iteration) {
        vec2 center = ((cubic * progress + quadratic) * progress + firstTangent) * progress + from;
        vec2 tangent = (3.0 * cubic * progress + 2.0 * quadratic) * progress + firstTangent;
        progress = clamp(progress + dot(point - center, tangent) / max(0.000001, dot(tangent, tangent)), 0.0, 1.0);
    }
    vec2 center = ((cubic * progress + quadratic) * progress + firstTangent) * progress + from;
    return smokeCoverage(point - center, age + (1.0 - progress) * interval, clock);
}

vec4 sprayTrailSparks(vec4 layer, vec2 point, float age, float slot, float blue) {
    // 八个采样间隔共发射十七粒，出生时刻在各间隔内错开。
    float count = slot < 0.5 ? 3.0 : 2.0;
    vec3 accent = blue < 0.5 ? RED : BLUE;
    for (int i = 0; i < 3; ++i) {
        if (float(i) >= count) break;
        highp float seed = slot * 3.0 + float(i) + 1.0 + blue * 29.0;
        highp float noise = fract(sin(seed * 127.1 + 31.7) * 437.585);
        vec4 timing = fract(noise * vec4(13.7, 23.1, 51.7, 37.19));
        float delay = (float(i) + mix(0.10, 0.68, timing.x)) * (SMOKE_SAMPLE_SECONDS / count);
        float seconds = age - delay;
        float life = mix(0.23, SPARK_MAX_LIFETIME, timing.y);
        if (seconds <= 0.0 || seconds >= life) continue;

        float progress = seconds / life;
        float remaining = 1.0 - progress;
        float side = timing.z < 0.76 ? 1.0 : -1.0;
        vec3 emission = fract(noise * vec3(5.31, 73.17, 67.11));
        vec2 origin = vec2(-mix(0.11, 0.19, emission.x), side * mix(0.05, 0.16, emission.y));
        vec2 velocity = vec2(-mix(0.75, 1.66, timing.w), side * mix(0.64, 1.53, emission.z));
        vec2 center = origin + velocity * (seconds * (1.0 - 0.35 * progress));
        vec2 offset = (point - center) / SPARK_SIZE_SCALE;
        if (dot(offset, offset) >= 0.0036) continue;

        vec4 shape = fract(noise * vec4(43.17, 81.67, 19.37, 29.53));
        float radius = (0.010 + 0.012 * pow(shape.x, 1.4)) * (1.0 - 0.44 * progress);
        float stretch = shape.y < 0.32 ? mix(0.009, 0.024, shape.z) : 0.004 * shape.z;
        stretch *= remaining * sqrt(remaining);
        vec2 direction = normalize(velocity);
        float along = clamp(dot(offset, direction), -stretch, stretch);
        float distanceToCore = length(offset - direction * along) / radius;
        float edge = 1.0 - smoothstep(0.41, 1.22, distanceToCore);
        float core = 1.0 - smoothstep(0.0, 0.72, distanceToCore);
        float opacity = mix(0.83, 1.0, shape.w) * min(1.0, seconds / 0.034) * pow(remaining, 0.86) * edge;
        vec3 tint = mix(accent, vec3(1.0), 0.06 + 0.35 * core);
        layer = mix(layer, vec4(tint, 1.0), opacity);
    }
    return layer;
}

vec3 drawSmoke(
    vec3 color, vec2 point, vec2 movingCenter, highp vec4 history, float clock, float liveLink, bool shrinking
) {
    bool opening = history.x < 0.0;
    highp vec4 packedHistory = history;
    history = abs(history);
    if (all(equal(history, vec4(1.0)))) {
        return color;
    }
    float coordinateScale = opening ? 31.0 : 8.0;
    vec4 samples[8];
    // 当前圆弧用球的实际支点。旧圆弧用同一组采样估算共享圆心，避免在格点处折转。
    vec4 arcFits[8];
    vec3 fit = vec3(0.0);
    vec3 next = vec3(movingCenter, liveLink);
    vec2 arcEnd = movingCenter;
    bool activeArc = liveLink > 1.5;
    for (int i = 3; i >= 0; --i) {
        if (shrinking) coordinateScale = packedHistory[i] < 0.0 ? 31.0 : 8.0;
        highp vec2 codes = vec2(0.0);
        if (history[i] > 1.0) {
            // 两个十五位采样点跨越中间的十位字段。
            highp vec3 digits = decodeRenderWord(history[i]);
            codes = vec2(digits.x + 1024.0 * mod(digits.y, 32.0), floor(digits.y / 32.0) + 32.0 * digits.z);
        }
        for (int j = 1; j >= 0; --j) {
            highp float code = codes[j];
            highp float flags = floor(code / 4096.0);
            vec2 center = (vec2(mod(code, 64.0), mod(floor(code / 64.0), 64.0)) - 32.0) / coordinateScale;
            float link = code < 0.5 ? -1.0 : floor(flags * 0.5);
            if (link < 0.0 || next.z < 1.5) {
                fit = vec3(0.0);
                arcEnd = center;
                activeArc = false;
            } else if (!activeArc) {
                fit += smokePivotFit(center, next.xy, next.z);
            }
            vec3 arcFit = fit;
            if (fit.z > 0.0 && fit.z < 1.0) {
                // 短距离内优先用跨多个采样的弦，减轻慢速时格点量化造成的圆心偏移。
                vec2 span = arcEnd - center;
                float spanSquared = dot(span, span);
                if (spanSquared >= fit.z && spanSquared <= 1.0) {
                    arcFit = smokePivotFit(center, arcEnd, next.z);
                }
            }
            samples[i * 2 + j] = vec4(center, link, mod(flags, 2.0));
            arcFits[i * 2 + j] = vec4(arcFit, activeArc ? 1.0 : 0.0);
            next = vec3(center, link);
        }
    }

    const float interval = 0.125;
    float phase = mod(clock, 8.0) * interval;
    float cycle = clock * (1.0 / 64.0);
    vec2 previousPoint = vec2(0.0);
    vec2 beforePreviousPoint = vec2(0.0);
    bool previousAlive = false;
    bool onArc = false;
    vec2 pivot = vec2(0.0);
    vec2 coverage = vec2(0.0);
    vec3 accent = RED;
    vec4 sparks = vec4(0.0);
    float smokeTick = floor(clock / 8.0);

    for (int i = 0; i < 8; ++i) {
        vec4 sampleData = samples[i];
        if (sampleData.z < 0.0) {
            previousAlive = false;
            continue;
        }
        if (!previousAlive || sampleData.z < 1.5) {
            vec4 arc = arcFits[i];
            onArc = arc.w > 0.5 || arc.z > 0.0;
            pivot = arc.z > 0.0 ? arc.xy / arc.z : vec2(0.0);
        }
        if (shrinking) onArc = false;
        vec2 center = sampleData.xy;
        if (onArc) {
            vec2 radius = center - pivot;
            center = pivot + radius / max(0.001, length(radius));
        }
        float age = (7.0 - float(i) + phase) * interval;

        vec2 offset = point - center;
        float sparkAge = age * SMOKE_LIFETIME;
        if (sparkAge < SPARK_MAX_LIFETIME + SMOKE_SAMPLE_SECONDS && dot(offset, offset) < 0.64) {
            float link = sampleData.z;
            vec2 motion = center - previousPoint;
            if (!previousAlive || link < 0.5) {
                vec3 after = vec3(movingCenter, liveLink);
                if (i < 7) after = samples[i + 1].xyz;
                link = after.z;
                motion = after.xy - center;
            }
            if (onArc && link > 1.5) {
                vec2 radial = center - pivot;
                motion = vec2(radial.y, -radial.x) * (link < 2.5 ? 1.0 : -1.0);
            }
            float speedSquared = dot(motion, motion);
            if (link > 0.5 && speedSquared > 0.000001) {
                vec2 direction = motion * inversesqrt(speedSquared);
                vec2 outward = vec2(-direction.y, direction.x);
                if (dot(outward, center - pivot) < 0.0) outward = -outward;
                vec2 local = vec2(dot(offset, direction), dot(offset, outward));
                // 环形采样移位时，同一粒子的种子仍取出生时对应的采样槽。
                float slot = mod(smokeTick + float(i) + 1.0, 8.0);
                sparks = sprayTrailSparks(sparks, local, sparkAge, slot, sampleData.w);
            }
        }

        // 同一段取最大覆盖率，避免采样交接处因重复混色叠出亮斑。
        if (previousAlive && sampleData.z > 0.5) {
            if (shrinking) {
                vec2 before = 2.0 * previousPoint - center;
                if (i > 1 && samples[i - 1].z > 0.5) before = beforePreviousPoint;
                vec2 after = 2.0 * center - previousPoint;
                if (i < 7) {
                    if (samples[i + 1].z > 0.5) after = samples[i + 1].xy;
                } else if (liveLink > 0.5) {
                    after = movingCenter;
                }
                coverage = max(coverage, smokeCurveSegment(
                    point, before, previousPoint, center, after, age, interval, cycle
                ));
            } else {
                float link = onArc ? sampleData.z : 1.0;
                coverage = max(coverage, smokeSegment(
                    point, previousPoint, center, link, pivot, age, interval, cycle, opening && sampleData.z < 1.5
                ));
            }
        } else {
            color = color * (1.0 - coverage.x) + accent * coverage.y;
            accent = sampleData.w < 0.5 ? RED : BLUE;
            coverage = smokeCoverage(point - center, age, cycle);
        }
        beforePreviousPoint = previousPoint;
        previousPoint = center;
        previousAlive = true;
    }
    if (previousAlive && liveLink > 0.5) {
        if (shrinking) {
            vec2 before = samples[7].z > 0.5 ? beforePreviousPoint : 2.0 * previousPoint - movingCenter;
            coverage = max(coverage, smokeCurveSegment(
                point, before, previousPoint, movingCenter, 2.0 * movingCenter - previousPoint,
                0.0, phase * interval, cycle
            ));
        } else {
            coverage = max(coverage, smokeSegment(
                point, previousPoint, movingCenter, liveLink, vec2(0.0), 0.0, phase * interval, cycle,
                opening && liveLink < 1.5
            ));
        }
    }
    color = color * (1.0 - coverage.x) + accent * coverage.y;
    return color * (1.0 - sparks.a) + sparks.rgb;
}

float orbitGuide(vec2 offset, float radius, float phase) {
    if (radius < 0.02) {
        return 0.0;
    }
    const float outerWidth = 0.033;
    float radialDistance = abs(length(offset) / radius - 1.0);
    if (radialDistance >= outerWidth) {
        return 0.0;
    }
    const float dashPeriod = 6.2831853 / ORBIT_DASH_COUNT;
    float angle = offset.x == 0.0 ? sign(offset.y) * 1.570796 : atan(offset.y, offset.x);
    float dashOffset = abs(fract(angle / dashPeriod - phase + 0.5) - 0.5);
    float endDistance = max(dashOffset - 0.20, 0.0) * dashPeriod;
    return 1.0 - smoothstep(0.013, outerWidth, length(vec2(radialDistance, endDistance)));
}

vec3 drawOrbitGuides(vec3 color, vec2 point, vec2 movingCenter, vec3 anchor, vec3 moving, float radius, float departing, float phase) {
    const float opacity = 0.40;
    color = mix(color, moving, orbitGuide(point - movingCenter, radius * departing, phase) * opacity);
    return mix(color, anchor, orbitGuide(point, radius * (1.0 - departing), phase) * opacity);
}

vec2 planetOrbit(float angleCode, float extent) {
    float heading = angleCode * (6.2831853 / 1023.0);
    return vec2(cos(heading), sin(heading)) * extent;
}

vec3 drawPlanets(vec3 color, vec2 point, vec2 orbit, highp vec3 screen, highp vec4 history) {
    if (max(abs(point.x), abs(point.y)) > 4.5) {
        return color;
    }

    float mode = mod(screen.z, 8.0);
    float dashPhase = mod(screen.x, 256.0) / 256.0;
    if (mode == 0.0) {
        color = mix(color, RED, orbitGuide(point, 1.0, dashPhase) * 0.40);
        return sphere(color, point, vec2(0.0), RED, ANCHOR_BALL_RADIUS);
    }

    bool redAtCenter = mod(floor(screen.z / 8.0), 2.0) < 0.5;
    vec3 anchor = redAtCenter ? RED : BLUE;
    vec3 moving = redAtCenter ? BLUE : RED;
    float extent = length(orbit);
    vec2 movingCenter = orbit / max(1.0, extent);
    bool nearPlanets = dot(point, point) <= 6.25;

    if (nearPlanets) {
        bool failing = mode == 5.0;
        float departingRadius = failing ? 0.0 : clamp(extent - 1.0, 0.0, 1.0);
        color = drawOrbitGuides(color, point, movingCenter, anchor, moving, failing ? min(extent, 1.0) : 1.0,
            departingRadius, dashPhase);
    }
    if (mode == 4.0) {
        // 通关状态的第二个字段编码 [-2.8, 2.8] 弧度，511 表示尚未生成拖尾。
        float span = (screen.y - 511.0) * (2.8 / 511.0);
        float heading = movingCenter.x == 0.0 ? sign(movingCenter.y) * 1.570796
            : atan(movingCenter.y, movingCenter.x);
        color = smokeTrail(color, point, vec2(0.0), moving, heading, span, 0.0);
    } else {
        color = drawSmoke(color, point, movingCenter, history, floor(screen.z / 16.0), floor(screen.x / 256.0), mode == 5.0);
    }
    if (nearPlanets) {
        float anchorDistance = length(point) / ANCHOR_BALL_RADIUS;
        float halo = 0.36 * (1.0 - smoothstep(0.98, 1.18, anchorDistance));
        color = mix(color, anchor, halo);
        color = sphere(color, point, movingCenter, moving, MOVING_BALL_RADIUS);
        color = sphere(color, point, vec2(0.0), anchor, ANCHOR_BALL_RADIUS);
    }
    return color;
}

vec3 drawCalibrationPlanets(vec3 color, vec2 point, float heading) {
    if (dot(point, point) > 6.25) {
        return color;
    }
    vec2 movingCenter = vec2(cos(heading), sin(heading));
    color = drawOrbitGuides(color, point, movingCenter, RED, BLUE, 1.0, 0.0, 0.0);
    color = smokeTrail(color, point, vec2(0.0), BLUE, heading, -0.78, 0.0);
    color = sphere(color, point, movingCenter, BLUE, MOVING_BALL_RADIUS);
    return sphere(color, point, vec2(0.0), RED, ANCHOR_BALL_RADIUS);
}

#endif
