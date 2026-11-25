#ifndef ADRB_PLANETS_H
#define ADRB_PLANETS_H

const float ORBIT_DASH_COUNT = 20.0;
const float BALL_SCALE = 1.2;
const float ANCHOR_BALL_RADIUS = 0.218 * BALL_SCALE;
const float MOVING_BALL_RADIUS = 0.189 * BALL_SCALE;

vec3 sphere(vec3 color, vec2 p, vec2 center, vec3 accent, float radius) {
    vec2 q = (p - center) / radius;
    float d = length(q);
    float halo = 1.0 - smoothstep(1.0, 1.56, d);
    float body = 1.0 - smoothstep(0.91, 1.07, d);
    color = mix(color, accent, halo * 0.25);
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

vec3 openingSmokeTrail(vec3 color, vec2 p, vec2 movingCenter, vec3 accent, highp float word) {
    if (word >= 0.0 || dot(p, p) > 2.20) {
        return color;
    }
    highp vec3 samples = decodeRenderWord(word);
    vec2 angles = samples.xy * (6.2831853 / 1023.0);
    float phase = samples.z * (2.0 / 1023.0);
    vec2 tip = phase < 1.0 ? movingCenter : vec2(cos(angles.x), sin(angles.x));
    float middleRadius = smoothstep(0.0, 1.0, min(phase, 1.0) * 0.5);
    vec2 middle = middleRadius * vec2(cos(angles.y), sin(angles.y));
    // 二次曲线经过砖心、中段采样点和出场路径的末端。
    vec2 control = 2.0 * middle - 0.5 * tip;

    vec2 start = tip;
    float distanceSquared = 2.20;
    float along = 0.0;
    for (int i = 1; i <= 4; ++i) {
        float t = float(i) * 0.25;
        vec2 end = (1.0 - t) * ((1.0 - t) * tip + 2.0 * t * control);
        vec2 segment = end - start;
        float fraction = clamp(dot(p - start, segment) / max(dot(segment, segment), 0.0001), 0.0, 1.0);
        vec2 offset = p - start - fraction * segment;
        float candidate = dot(offset, offset);
        if (candidate < distanceSquared) {
            distanceSquared = candidate;
            along = t - (1.0 - fraction) * 0.25;
        }
        start = end;
    }

    float age = along + max(0.0, phase - 1.0);
    if (age >= 1.0) {
        return color;
    }
    float travel = along * 2.6;
    float puffA = sin(travel * 19.0 + angles.x * 3.0);
    float puffB = cos(travel * 33.0 - angles.x * 5.0);
    return shadeSmoke(color, accent, age, sqrt(distanceSquared), puffA, puffB);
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

vec3 drawPlanets(
    vec3 color, vec2 point, vec2 orbit, bool redAtCenter, float dashPhase,
    float span, vec2 previousPivot, vec3 previousTrail, highp float openingTrail
) {
    // 旧支点可相隔一格，它的拖尾仍需留在裁剪范围内。
    if (dot(point, point) > 6.25) {
        return color;
    }
    vec3 anchor = redAtCenter ? RED : BLUE;
    vec3 moving = redAtCenter ? BLUE : RED;
    float movingExtent = length(orbit);
    vec2 movingCenter = orbit / max(1.0, movingExtent);
    float departingRadius = clamp(movingExtent - 1.0, 0.0, 1.0);
    color = drawOrbitGuides(color, point, movingCenter, anchor, moving, 1.0, departingRadius, dashPhase);
    color = smokeTrail(color, point, previousPivot, anchor, previousTrail.x, previousTrail.y, previousTrail.z);
    color = openingSmokeTrail(color, point, movingCenter, moving, openingTrail);
    float heading = orbit.x == 0.0 ? sign(orbit.y) * 1.570796 : atan(orbit.y, orbit.x);
    color = smokeTrail(color, point, vec2(0.0), moving, heading, span, 0.0);
    color = sphere(color, point, movingCenter, moving, MOVING_BALL_RADIUS);
    return sphere(color, point, vec2(0.0), anchor, ANCHOR_BALL_RADIUS);
}

vec3 drawBoardPlanets(vec3 color, vec2 gridPoint, vec4 session, vec2 orbit, highp vec4 feedback, vec2 previousPivot) {
    bool redAtCenter = session.w < 0.5;
    float span = 0.0;
    vec3 previousTrail = vec3(0.0);
    highp float openingTrail = 0.0;
    if (session.y < 3.5) {
        // 页面编号和球色的偏移分别编码当前拖尾及交接前的带方向弧长。
        span = (session.y - 3.0) * 8.0;
        if (feedback.w < 0.0) {
            openingTrail = feedback.w;
        } else if (feedback.z <= 0.0) {
            float oldSpan = (session.w - (redAtCenter ? 0.0 : 1.0)) * 8.0;
            previousTrail = vec3(feedback.w, oldSpan, -feedback.z);
        }
    }
    return drawPlanets(
        color, gridPoint, orbit, redAtCenter, (session.x - 2.0) * 2.0,
        span, previousPivot, previousTrail, openingTrail
    );
}

vec3 drawMenuPlanets(
    vec3 color, vec2 point, vec4 session, bool redAtCenter, float extent, float span,
    vec2 previousPivot, vec3 previousTrail, highp float openingTrail
) {
    float heading = session.w;
    vec2 orbit = vec2(cos(heading), sin(heading)) * extent;
    return drawPlanets(
        color, point, orbit, redAtCenter, (session.x - 2.0) * 2.0,
        span, previousPivot, previousTrail, openingTrail
    );
}

#endif
