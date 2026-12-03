#ifndef ADRB_PLANETS_H
#define ADRB_PLANETS_H

struct PlanetFlight {
    highp vec3 timing; // 飞行或余尾进度、飞行时长（秒）、方向和支点标记。
    highp vec3 orbit;
    highp vec3 start;
    highp vec3 finish;
    highp vec2 guide;
    highp vec3 view;   // 镜头轴向和一砖距的屏幕比例。
    highp vec2 uv;
};

const float PLANET_FLIGHT_LANDED = 4.0;
// 零时长使用当前页面的轨道和历史采样。
const PlanetFlight NO_PLANET_FLIGHT = PlanetFlight(
    vec3(0.0), vec3(0.0), vec3(0.0), vec3(0.0), vec2(0.0), vec3(0.0), vec2(0.0)
);

PlanetFlight decodePlanetFlight(highp vec3 timing, highp vec4 path, highp vec2 uv) {
    return PlanetFlight(
        timing, decodeRenderWord(path.x), decodeRenderWord(path.y), decodeRenderWord(path.z),
        decodeRenderWord(path.w).xy, vec3(1.0, 0.0, 1.0), uv
    );
}

PlanetFlight decodeBoardFlightTail(
    highp float start, highp float duration, highp vec4 labels, highp float lastLabel, highp vec2 uv
) {
    highp vec4 points = vec4(labels.yzw, lastLabel);
    highp float age = dot(floor(points / 1024.0), vec4(1.0, 8.0, 64.0, 512.0)) / 1023.0;
    highp float flags = floor(labels.x / 1024.0);
    points = mod(points, 1024.0);
    // 飞往棋盘统一转 0.85 圈。从地图起飞时沿用地图一秒一圈的初速度。
    highp vec3 orbit = vec3(mod(labels.x, 1024.0), floor(0.85 * 512.0 + 0.5), mod(flags, 2.0) * duration);
    return PlanetFlight(
        vec3(age, duration / 500.0, flags), orbit, decodeRenderWord(start), vec3(points.xy, 0.0),
        points.zw, vec3(1.0, 0.0, 1.0), uv
    );
}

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

vec3 drawPlanetPair(
    vec3 color, vec2 point, vec2 anchorCenter, vec2 movingCenter,
    vec3 anchor, vec3 moving, bool showMoving, float anchorWeight
) {
    float radius = mix(MOVING_BALL_RADIUS, ANCHOR_BALL_RADIUS, anchorWeight);
    float anchorDistance = length(point - anchorCenter) / radius;
    float halo = 0.36 * (1.0 - smoothstep(0.98, 1.18, anchorDistance));
    color = mix(color, anchor, halo * anchorWeight);
    if (showMoving) {
        color = sphere(color, point, movingCenter, moving, MOVING_BALL_RADIUS);
    }
    return sphere(color, point, anchorCenter, anchor, radius);
}

vec3 smokeColor(vec3 color, vec3 accent, vec2 coverage) {
    return color * (1.0 - coverage.x) + accent * coverage.y;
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

vec4 trailSparks(
    vec4 layer, vec2 offset, vec2 travel, vec2 radial, float age, float slot, float blue
) {
    float speedSquared = dot(travel, travel);
    if (speedSquared <= 0.000001 || dot(offset, offset) >= 0.64
        || age >= SPARK_MAX_LIFETIME + SMOKE_SAMPLE_SECONDS) {
        return layer;
    }
    vec2 direction = travel * inversesqrt(speedSquared);
    vec2 outward = vec2(-direction.y, direction.x);
    if (dot(outward, radial) < 0.0) outward = -outward;
    vec2 local = vec2(dot(offset, direction), dot(offset, outward));
    return sprayTrailSparks(layer, local, age, slot, blue);
}

vec3 drawSmoke(
    vec3 color, vec2 point, vec2 movingCenter, highp vec4 history, highp vec3 screen, float mode
) {
    float clock = floor(screen.z / 16.0);
    float liveLink = floor(screen.x / 256.0);
    const float interval = 0.125;
    float phase = mod(clock, 8.0) * interval;
    bool shrinking = mode == 5.0;
    bool circular = mode == 4.0 || mode == 7.0;
    bool opening = !circular && history.x < 0.0;
    vec4 samples[8];
    vec4 arcFits[8];
    if (circular) {
        bool full = mod(liveLink, 2.0) > 0.5;
        bool separated = liveLink >= 2.0;
        float count = full ? 8.0 : floor(clock / 8.0);
        highp float turn = (screen.y - 512.0) * (6.283185307179586 / 1024.0);
        if (count < 0.5 || (turn == 0.0 && !separated)) {
            return color;
        }
        liveLink = separated ? 0.0 : (turn < 0.0 ? 2.0 : 3.0);
        float blue = 1.0 - mod(floor(screen.z / 8.0), 2.0);
        // 快速跳过半圈时保留离散粒子。转角以八分之一采样间隔编码。
        if (separated) turn *= 8.0;
        highp float angle = -turn * (7.0 + phase);
        highp vec2 oldest = vec2(cos(angle), sin(angle));
        highp vec2 step = vec2(cos(turn), sin(turn));
        highp vec2 center = mat2(oldest, vec2(-oldest.y, oldest.x)) * movingCenter;
        highp mat2 advance = mat2(step, vec2(-step.y, step.x));
        for (int i = 0; i < 8; ++i) {
            float link = 7.0 - float(i) < count ? liveLink : -1.0;
            samples[i] = vec4(center, link, blue);
            arcFits[i] = vec4(0.0, 0.0, 0.0, liveLink > 0.5 ? 1.0 : 0.0);
            center = advance * center;
        }
    } else {
        if (all(equal(abs(history), vec4(1.0)))) {
            return color;
        }
        // 就地填充采样数组，避免通过 out 数组传递时的片元耗时回退。
        float coordinateScale = opening ? 31.0 : 8.0;
        // 当前圆弧用球的实际支点。旧圆弧用同一组采样估算共享圆心，避免在格点处折转。
        vec3 fit = vec3(0.0);
        vec3 next = vec3(movingCenter, liveLink);
        vec2 arcEnd = movingCenter;
        bool activeArc = liveLink > 1.5;
        for (int i = 3; i >= 0; --i) {
            if (shrinking) coordinateScale = history[i] < 0.0 ? 31.0 : 8.0;
            highp vec2 codes = vec2(0.0);
            highp float word = abs(history[i]);
            if (word > 1.0) {
                // 两个十五位采样点跨越中间的十位字段。
                highp vec3 digits = decodeRenderWord(word);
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
    }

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
            if (link > 0.5) {
                // 环形采样移位时，同一粒子的种子仍取出生时对应的采样槽。
                float slot = mod(smokeTick + float(i) + 1.0, 8.0);
                sparks = trailSparks(sparks, offset, motion, center - pivot, sparkAge, slot, sampleData.w);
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
            color = smokeColor(color, accent, coverage);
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
    color = smokeColor(color, accent, coverage);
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

vec3 drawOrbitGuides(
    vec3 color, vec2 point, vec2 movingCenter, vec3 anchor, vec3 moving,
    float radius, float departing, float phase, float opacity
) {
    color = mix(color, moving, orbitGuide(point - movingCenter, radius * departing, phase) * opacity);
    return mix(color, anchor, orbitGuide(point, radius * (1.0 - departing), phase) * opacity);
}

vec3 drawFailureBurst(vec3 color, vec2 point, highp vec3 screen) {
    float age = failureAge(screen) - FAIL_COLLISION_TIME;
    if (age < 0.0 || age >= 0.72 || dot(point, point) > 20.25) return color;

    float fade = 1.0 - smoothstep(0.12, 0.72, age);
    float ringRadius = 0.26 + 5.64 * age;
    float ringDistance = length(point) - ringRadius;
    float ring = smoothstep(-0.36, 0.028, ringDistance)
        * (1.0 - smoothstep(0.028, 0.104, ringDistance));
    color = mix(color, vec3(0.87, 0.81, 1.0), ring * fade * 0.65);

    for (int i = 0; i < 36; ++i) {
        float seed = fract(sin(float(i) * 127.1 + 31.7) * 437.585);
        float heading = float(i) * 2.399963 + seed * 0.65;
        float life = 0.44 + 0.28 * seed;
        float progress = age / life;
        if (progress >= 1.0) continue;
        float travel = (2.66 + 6.28 * seed) * age * (1.0 - 0.4 * progress);
        vec2 center = vec2(cos(heading), sin(heading)) * travel - vec2(0.0, 0.48 * age * age);
        float radius = (0.048 + 0.080 * fract(seed * 13.7)) * pow(1.0 - progress, 0.65);
        float distanceToParticle = length(point - center);
        float core = 1.0 - smoothstep(radius * 0.45, radius, distanceToParticle);
        float glow = 1.0 - smoothstep(radius, radius * 3.5, distanceToParticle);
        vec3 accent = mod(float(i), 2.0) < 0.5 ? RED : BLUE;
        color += accent * glow * (1.0 - progress) * 0.15;
        color = mix(color, accent, core * (1.0 - progress));
    }

    float flash = 1.0 - smoothstep(0.0, 0.14, age);
    float centerFlash = (1.0 - smoothstep(0.0, 0.56, length(point))) * flash;
    return mix(color, vec3(1.0, 0.97, 1.0), centerFlash);
}

struct BallFlightPath {
    highp vec2 start;
    highp vec2 guide;
    highp vec2 finish;
    highp vec2 departureDrift;
    highp vec2 arrivalDrift;
    highp vec3 radii;
    highp vec2 angles;
    highp vec2 speeds;
};

highp vec4 flightPlanetsAt(BallFlightPath path, highp float time) {
    // 球体和历史采样使用同一条双星轨迹，坐标以屏面上的一砖距为单位。
    highp float t = clamp(time, 0.0, 1.0);
    highp float travel = t * t * t * (t * (6.0 * t - 15.0) + 10.0);
    highp float rest = 1.0 - travel;
    highp vec3 weights = vec3(rest * rest, 2.0 * rest * travel, travel * travel);
    highp float leave = t * (1.0 - t) * (1.0 - t);
    highp float arrive = t * t * (1.0 - t);
    highp vec2 center = path.start * weights.x + path.guide * weights.y + path.finish * weights.z
        + path.departureDrift * leave - path.arrivalDrift * arrive;
    highp float radius = dot(path.radii, weights);
    highp float angle = path.angles.x + path.angles.y * t * t * (3.0 - 2.0 * t)
        + path.speeds.x * leave - path.speeds.y * arrive;
    highp vec2 swing = vec2(cos(angle), -sin(angle)) * radius;
    return vec4(center + swing, center - swing);
}

vec3 drawFlightTrails(
    vec3 color, BallFlightPath path, highp vec4 head, highp float elapsed, highp float duration
) {
    highp float emissionEnd = min(elapsed, duration);
    highp float firstTick = max(0.0, floor((elapsed - SMOKE_LIFETIME) / SMOKE_SAMPLE_SECONDS));
    if (firstTick * SMOKE_SAMPLE_SECONDS >= emissionEnd) return color;
    highp float phaseStep = SMOKE_SAMPLE_SECONDS / duration;
    highp vec4 from = flightPlanetsAt(path, firstTick * phaseStep);
    highp vec4 next = flightPlanetsAt(path, (firstTick + 1.0) * phaseStep);
    highp vec4 before = firstTick > 0.0 ? flightPlanetsAt(path, (firstTick - 1.0) * phaseStep) : 2.0 * from - next;
    float clock = elapsed / SMOKE_LIFETIME;
    vec2 redSmoke = vec2(0.0);
    vec2 blueSmoke = vec2(0.0);
    vec4 sparks = vec4(0.0);

    // 八个采样间隔的寿命窗口最多与九段相交。
    for (int i = 0; i < 9; ++i) {
        highp float tick = firstTick + float(i);
        highp float born = tick * SMOKE_SAMPLE_SECONDS;
        float interval = min(SMOKE_SAMPLE_SECONDS, emissionEnd - born);
        if (interval <= 0.0) break;
        float age = elapsed - born;
        bool partial = interval < SMOKE_SAMPLE_SECONDS;
        highp vec4 to = partial ? head : next;
        highp vec4 after = partial ? 2.0 * to - from : flightPlanetsAt(path, (tick + 2.0) * phaseStep);
        highp vec4 lead = partial ? mix(2.0 * from - to, before, interval / SMOKE_SAMPLE_SECONDS) : before;
        float segmentAge = (age - interval) / SMOKE_LIFETIME;
        float ageStep = interval / SMOKE_LIFETIME;
        redSmoke = max(redSmoke, smokeCurveSegment(vec2(0.0), lead.xy, from.xy, to.xy, after.xy, segmentAge, ageStep, clock));
        blueSmoke = max(blueSmoke, smokeCurveSegment(vec2(0.0), lead.zw, from.zw, to.zw, after.zw, segmentAge, ageStep, clock));

        float slot = mod(tick + 1.0, 8.0);
        vec2 radial = from.xy - from.zw;
        sparks = trailSparks(sparks, -from.xy, from.xy - before.xy, radial, age, slot, 0.0);
        sparks = trailSparks(sparks, -from.zw, from.zw - before.zw, -radial, age, slot, 1.0);
        before = from;
        from = next;
        next = after;
    }

    vec3 smoke = smokeColor(smokeColor(color, RED, redSmoke), BLUE, blueSmoke);
    return smoke * (1.0 - sparks.a) + sparks.rgb;
}

vec3 drawFlightPlanets(
    vec3 color, highp vec3 screen, PlanetFlight flight, bool landed, highp vec2 point, vec2 nativeOrbit
) {
    highp float time = landed ? 1.0 : flight.timing.x;
    highp float duration = flight.timing.y;
    highp float elapsed = landed ? duration + flight.timing.x * SMOKE_LIFETIME : time * duration;
    highp vec3 start = flight.start / 512.0;
    highp vec3 finish = flight.finish / 512.0;
    highp vec2 guide = flight.guide / 512.0;
    highp vec3 orbit = flight.orbit * (6.283185307179586 / vec3(1024.0, 512.0, 500.0));
    highp float total = start.z + finish.z;
    highp float difference = start.z - finish.z;
    highp float guideRadius = 0.25 * total + 0.65 * difference * difference / max(0.001, total);
    // 重开准备页时起落两端都重叠，飞行途中仍要分开。
    if (total == 0.0) guideRadius = abs(BOARD_GRID_SCALE.y);

    // 根据当前页镜头还原原有球体的屏幕比例与光照方向。
    float edge = abs(2.0 * time - 1.0);
    float viewWeight = smoothstep(0.0, 1.0, edge);
    highp float viewScale = mix(1.0, flight.view.z, viewWeight);
    highp vec2 scale = BOARD_GRID_SCALE * viewScale;
    highp vec2 pixel = flight.uv + 0.5;
    BallFlightPath path;
    path.start = (start.xy - pixel) / scale;
    path.finish = (finish.xy - pixel) / scale;
    path.guide = (guide - pixel) / scale;
    path.radii = vec3(start.z, guideRadius, finish.z) / abs(scale.y);
    path.angles = orbit.xy;
    bool fromMap = mod(flight.timing.z, 2.0) > 0.5;
    float driftSign = mod(flight.timing.z, PLANET_FLIGHT_LANDED) >= 2.0 ? -1.0 : 1.0;
    path.speeds = fromMap ? vec2(orbit.z, 0.0) : vec2(0.0, orbit.z);
    highp float endAngle = orbit.x + orbit.y;
    // 起落两端的质心切线抵消支点球的公转分量，与地图的单支点公转相接。
    path.departureDrift = driftSign * path.radii.x * path.speeds.x * vec2(sin(orbit.x), cos(orbit.x));
    path.arrivalDrift = driftSign * path.radii.z * path.speeds.y * vec2(sin(endAngle), cos(endAngle));

    highp vec2 padding = vec2(max(path.radii.x, path.radii.z) + 1.0)
        + (abs(path.departureDrift) + abs(path.arrivalDrift)) * (4.0 / 27.0);
    highp vec2 lower = min(min(path.start, path.finish), path.guide);
    highp vec2 upper = max(max(path.start, path.finish), path.guide);
    if (any(greaterThan(lower, padding)) || any(lessThan(upper, -padding))) return color;

    highp vec4 balls = flightPlanetsAt(path, time);
    color = drawFlightTrails(color, path, balls, elapsed, duration);
    if (landed) return color;
    float anchorWeight = smoothstep(0.6, 1.0, edge);
    bool redAnchor = anchorWeight == 0.0 || mod(floor(screen.z / 8.0), 2.0) < 0.5;
    if (time > 0.85) {
        // 末段对齐接手页面的实际投影，消除打包坐标与原生公转之间的像素偏差。
        highp mat2 inverse = mat2(flight.view.x, -flight.view.y, flight.view.y, flight.view.x);
        highp float ratio = flight.view.z / viewScale;
        highp vec2 pivot = inverse * -point * ratio;
        highp vec2 moving = pivot + inverse * (nativeOrbit / max(1.0, length(nativeOrbit))) * ratio;
        highp vec4 target = redAnchor ? vec4(pivot, moving) : vec4(moving, pivot);
        balls = mix(balls, target, smoothstep(0.85, 1.0, time));
    }
    highp float rotation = atan(flight.view.y, flight.view.x) * viewWeight;
    highp vec2 axis = vec2(cos(rotation), sin(rotation));
    highp mat2 lightAxes = mat2(axis, vec2(-axis.y, axis.x));
    vec2 anchor = lightAxes * (redAnchor ? balls.xy : balls.zw);
    vec2 moving = lightAxes * (redAnchor ? balls.zw : balls.xy);
    return drawPlanetPair(color, vec2(0.0), anchor, moving, redAnchor ? RED : BLUE, redAnchor ? BLUE : RED, true, anchorWeight);
}

// 页面传入一砖距坐标、轨道和拖尾历史，flight 携带飞行或落位后的屏面历史。
vec3 drawPlanets(vec3 color, highp vec2 point, vec2 orbit, highp vec3 screen, highp vec4 history, PlanetFlight flight) {
    bool landed = flight.timing.z >= PLANET_FLIGHT_LANDED;
    if (flight.timing.y > 0.0) {
        color = drawFlightPlanets(color, screen, flight, landed, point, orbit);
        if (!landed) return color;
    }

    float mode = mod(screen.z, 8.0);
    bool failing = mode == 5.0;
    if (failing && failureAge(screen) >= FAIL_COLLISION_TIME) {
        return drawFailureBurst(color, point, screen);
    }
    if (max(abs(point.x), abs(point.y)) > 4.5) {
        return color;
    }

    float dashPhase = mod(screen.x, 256.0) / 256.0;
    bool ready = mode == 0.0;
    bool redAtCenter = mod(floor(screen.z / 8.0), 2.0) < 0.5;
    vec3 anchor = redAtCenter ? RED : BLUE;
    vec3 moving = redAtCenter ? BLUE : RED;
    float extent = length(orbit);
    vec2 movingCenter = orbit / max(1.0, extent);
    bool nearPlanets = dot(point, point) <= 6.25;

    if (nearPlanets) {
        float departingRadius = failing ? 0.0 : clamp(extent - 1.0, 0.0, 1.0);
        float opacity = 0.40;
        if (landed) opacity *= smoothstep(0.0, 0.25, flight.timing.x);
        color = drawOrbitGuides(color, point, movingCenter, anchor, moving, failing ? min(extent, 1.0) : 1.0,
            departingRadius, dashPhase, opacity);
    }
    color = drawSmoke(color, point, movingCenter, history, screen, mode);
    if (nearPlanets) {
        color = drawPlanetPair(color, point, vec2(0.0), movingCenter, anchor, moving, !ready, 1.0);
    }
    return color;
}

#endif
