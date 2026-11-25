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
    // 模拟原版 Tail 高密度粒子叠加: 头部略宽于球体，中段保持饱满，尾部平滑收尖
    float taper = 1.0 - 0.90 * pow(age, 1.25);
    float halfWidth = 0.26 * taper;
    // 叠加多频柔和扰动，还原粒子圆盘发射带来的蓬松边缘质感
    float puffA = sin(angleDiff * 19.0 + heading * 3.0);
    float puffB = cos(angleDiff * 33.0 - heading * 5.0);
    float radialShift = (puffA * 0.6 + puffB * 0.4) * 0.024 * (0.25 + 0.75 * age);
    float radialDist = abs(radius - (1.0 + radialShift));
    if (angleDiff < 0.0) {
        radialDist = length(vec2(angleDiff, radialDist));
    }
    float puffWidth = halfWidth * (1.0 + 0.10 * puffB * age);
    if (radialDist >= puffWidth) {
        return color;
    }
    float normDist = radialDist / puffWidth;
    float radialFalloff = 1.0 - smoothstep(0.05, 1.0, normDist);
    float lifeAlpha = 1.0 - pow(age, 1.35);
    float puffDensity = 0.93 + 0.07 * puffA;
    vec3 trailColor = mix(accent, accent * 0.45, age);
    float alpha = clamp(1.14 * radialFalloff * lifeAlpha * puffDensity, 0.0, 1.0);
    return mix(color, trailColor, alpha);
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
    float span, vec2 previousPivot, vec3 previousTrail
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
    float heading = orbit.x == 0.0 ? sign(orbit.y) * 1.570796 : atan(orbit.y, orbit.x);
    color = smokeTrail(color, point, vec2(0.0), moving, heading, span, 0.0);
    color = sphere(color, point, movingCenter, moving, MOVING_BALL_RADIUS);
    return sphere(color, point, vec2(0.0), anchor, ANCHOR_BALL_RADIUS);
}

vec3 drawBoardPlanets(vec3 color, vec2 gridPoint, vec4 session, vec2 orbit, vec4 feedback, vec2 previousPivot) {
    bool redAtCenter = session.w < 0.5;
    float span = 0.0;
    vec3 previousTrail = vec3(0.0);
    if (session.y < 3.5) {
        // 页面编号和球色的偏移分别编码当前拖尾及交接前的带方向弧长。
        span = (session.y - 3.0) * 8.0;
        if (feedback.z <= 0.0) {
            float oldSpan = (session.w - (redAtCenter ? 0.0 : 1.0)) * 8.0;
            previousTrail = vec3(feedback.w, oldSpan, -feedback.z);
        }
    }
    return drawPlanets(color, gridPoint, orbit, redAtCenter, (session.x - 2.0) * 2.0, span, previousPivot, previousTrail);
}

vec3 drawMenuPlanets(
    vec3 color, vec2 point, vec4 session, bool redAtCenter, float extent, float span,
    vec2 previousPivot, vec3 previousTrail
) {
    float heading = session.w;
    vec2 orbit = vec2(cos(heading), sin(heading)) * extent;
    return drawPlanets(color, point, orbit, redAtCenter, (session.x - 2.0) * 2.0, span, previousPivot, previousTrail);
}

#endif
