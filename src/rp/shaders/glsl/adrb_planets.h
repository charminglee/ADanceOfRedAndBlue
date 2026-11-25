#ifndef ADRB_PLANETS_H
#define ADRB_PLANETS_H

const float ORBIT_DASH_COUNT = 20.0;
const float BALL_SCALE = 1.2;
const float ANCHOR_BALL_RADIUS = 0.218 * BALL_SCALE;
const float MOVING_BALL_RADIUS = 0.189 * BALL_SCALE;
const float SMOKE_MAX_RADIUS = 0.35;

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

vec2 smokeCoverage(float distanceSquared, float age) {
    // 从球面平滑展开，随寿命收窄并消散。
    float radius = mix(MOVING_BALL_RADIUS, SMOKE_MAX_RADIUS, smoothstep(0.0, 0.14, age)) * (1.0 - 0.48 * age);
    float widthSquared = radius * radius;
    float falloff = 1.0 - smoothstep(0.06 * widthSquared, widthSquared, distanceSquared);
    float opacity = 0.94 * (1.0 - smoothstep(0.05, 1.0, age)) * falloff;
    return vec2(opacity, opacity * mix(0.89, 0.49, age));
}

vec2 smokeSegment(vec2 point, vec2 from, vec2 to, float link, float age, float interval) {
    vec2 chord = to - from;
    float chordLength = length(chord);
    vec2 middle = (from + to) * 0.5;
    vec2 offset = point - middle;
    float halfChord = chordLength * 0.5;
    float bounds = halfChord + SMOKE_MAX_RADIUS;
    if (dot(offset, offset) > bounds * bounds) {
        return vec2(0.0);
    }
    if (chordLength < 0.001) {
        return smokeCoverage(dot(offset, offset), age);
    }

    vec2 tangent = chord / chordLength;
    float along = dot(offset, tangent);
    float progress = clamp(0.5 + along / chordLength, 0.0, 1.0);
    if (link > 1.5) {
        // 投影落在短弧内时使用径向距离，弧外使用端点距离画出圆头。
        vec2 outward = vec2(-tangent.y, tangent.x) * (link < 2.5 ? 1.0 : -1.0);
        float radius = max(1.0, halfChord);
        float depth = sqrt(max(0.0, 1.0 - halfChord * halfChord));
        vec2 radial = offset + outward * depth;
        float radialLength = length(radial);
        if (dot(radial, outward) * radius >= radialLength * depth) {
            float projected = along * (radius / max(0.0001, radialLength));
            progress = clamp(0.5 + projected / chordLength, 0.0, 1.0);
            float distance = radialLength - radius;
            return smokeCoverage(distance * distance, age + (1.0 - progress) * interval);
        }
        progress = step(0.0, along);
    }

    vec2 delta = point - mix(from, to, progress);
    return smokeCoverage(dot(delta, delta), age + (1.0 - progress) * interval);
}

vec3 drawSmoke(
    vec3 color, vec2 point, vec2 movingCenter, highp vec4 history, float clock, float liveLink
) {
    if (all(equal(history, vec4(1.0)))) {
        return color;
    }
    const float interval = 0.125;
    float phase = mod(clock, 8.0) * interval;
    vec2 previousPoint = vec2(0.0);
    bool previousAlive = false;
    vec2 coverage = vec2(0.0);
    vec3 accent = RED;

    for (int i = 0; i < 4; ++i) {
        if (history[i] <= 1.0) {
            previousAlive = false;
            continue;
        }
        // 两个十五位采样点跨越中间的十位字段。
        highp vec3 digits = decodeRenderWord(history[i]);
        highp vec2 codes = vec2(digits.x + 1024.0 * mod(digits.y, 32.0), floor(digits.y / 32.0) + 32.0 * digits.z);
        for (int j = 0; j < 2; ++j) {
            highp float code = codes[j];
            if (code < 0.5) {
                previousAlive = false;
                continue;
            }
            highp float flags = floor(code / 4096.0);
            vec2 center = (vec2(mod(code, 64.0), mod(floor(code / 64.0), 64.0)) - 32.0) * 0.125;
            float link = floor(flags * 0.5);
            float steps = 7.0 - float(i * 2 + j);
            float age = (steps + phase) * interval;

            // 同一段取连续轮廓的最大覆盖率，避免采样交接处叠出亮斑。
            if (previousAlive && link > 0.5) {
                coverage = max(coverage, smokeSegment(point, previousPoint, center, link, age, interval));
            } else {
                color = color * (1.0 - coverage.x) + accent * coverage.y;
                accent = mod(flags, 2.0) < 0.5 ? RED : BLUE;
                vec2 offset = point - center;
                coverage = smokeCoverage(dot(offset, offset), age);
            }
            previousPoint = center;
            previousAlive = true;
        }
    }
    if (previousAlive && liveLink > 0.5) {
        coverage = max(coverage, smokeSegment(point, previousPoint, movingCenter, liveLink, 0.0, phase * interval));
    }
    return color * (1.0 - coverage.x) + accent * coverage.y;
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

    bool redAtCenter = mod(floor(screen.z / 8.0), 2.0) < 0.5;
    vec3 anchor = redAtCenter ? RED : BLUE;
    vec3 moving = redAtCenter ? BLUE : RED;
    float extent = length(orbit);
    vec2 movingCenter = orbit / max(1.0, extent);
    bool nearPlanets = dot(point, point) <= 6.25;

    if (nearPlanets) {
        float departingRadius = clamp(extent - 1.0, 0.0, 1.0);
        float dashPhase = mod(screen.x, 256.0) / 256.0;
        color = drawOrbitGuides(color, point, movingCenter, anchor, moving, 1.0, departingRadius, dashPhase);
    }
    color = drawSmoke(color, point, movingCenter, history, floor(screen.z / 16.0), floor(screen.x / 256.0));
    if (nearPlanets) {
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
