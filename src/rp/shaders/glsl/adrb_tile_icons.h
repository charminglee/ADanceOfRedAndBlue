#ifndef ADRB_TILE_ICONS_H
#define ADRB_TILE_ICONS_H

vec3 drawFinishVortex(vec3 color, highp vec2 point, float edge) {
    const highp float radius = 0.315;
    highp float r = length(point) / radius;
    if (r >= 1.0 || edge >= -0.038) {
        return color;
    }

    const highp float tau = 6.28318530718;
    // TIME 每 210 秒回零，60 圈正好接回初始相位。
    highp float turn = fract(TIME * (60.0 / 210.0));
    highp float angle = (r * (0.52 + 0.39 * r) - turn) * tau;
    highp vec2 axis = vec2(cos(angle), sin(angle));
    highp vec2 radial = point / radius;
    highp float tangent = r * (0.52 + 0.78 * r) * tau;
    float distanceToArm = abs(dot(radial, vec2(-axis.y, axis.x))) * inversesqrt(1.0 + tangent * tangent);
    float blueArm = smoothstep(-0.09, 0.09, dot(radial, axis));

    float taper = smoothstep(0.125, 0.34, r) * (1.0 - smoothstep(0.74, 1.0, r));
    float brush = 1.0 - smoothstep(0.028, 0.142, distanceToArm);
    float feather = 1.0 - smoothstep(0.075, 0.175, distanceToArm);
    float flow = 0.5 + 0.5 * cos(tau * (1.21 * r + 2.0 * turn + 0.23 * blueArm));

    float well = 1.0 - smoothstep(0.16, 0.98, r);
    vec3 ink = mix(color, vec3(0.072, 0.052, 0.108), 0.66 * well);
    vec3 tint = mix(RED, BLUE, blueArm);
    vec3 shadow = mix(vec3(0.28, 0.15, 0.40), tint * 0.63, 0.56);
    vec3 light = mix(tint, vec3(0.94, 0.86, 1.0), 0.11 + 0.14 * flow);
    vec3 paint = mix(shadow, light, brush);
    float coverage = taper * feather * (0.38 + 0.53 * brush) * (0.79 + 0.21 * flow);
    float face = 1.0 - smoothstep(-0.072, -0.038, edge);
    return mix(color, mix(ink, paint, coverage), face);
}

vec3 drawCheckpointIcon(vec3 color, vec2 point, vec3 tint) {
    float extent = (abs(point.x) + abs(point.y)) * sqrt(0.5);
    float stamp = 1.0 - smoothstep(0.085, 0.112, extent);
    return mix(color, tint, stamp * 0.9);
}

vec3 drawTempoIcon(vec3 color, vec2 point, vec2 origin) {
    if (max(abs(point.x), abs(point.y)) >= 0.19) {
        return color;
    }
    vec2 local = point * vec2(1.0, -1.0) / 0.38 + 0.5;
    vec4 icon = graphicsSample(origin, vec2(38.0), local);
    return mix(color, icon.rgb, icon.a);
}

vec3 drawRabbitIcon(vec3 color, vec2 point, float frame) {
    return drawTempoIcon(color, point, RABBIT_SPRITES + vec2(0.0, mod(frame, 5.0)) * 38.0);
}

vec3 drawSnailIcon(vec3 color, vec2 point, float frame) {
    return drawTempoIcon(color, point, SNAIL_SPRITES + vec2(mod(frame, 5.0), floor(frame / 5.0)) * 38.0);
}

vec3 drawTwirlIcon(vec3 color, vec2 point, bool clockwise) {
    if (max(abs(point.x), abs(point.y)) >= 0.17) {
        return color;
    }
    vec2 local = point * vec2(clockwise ? -1.0 : 1.0, -1.0) / 0.34 + 0.5;
    float stamp = graphicsSample(TWIRL_SPRITE, vec2(128.0), local).a;
    return mix(color, vec3(0.78, 0.60, 0.98), stamp * 0.9);
}

vec3 drawDiamondIcon(vec3 color, vec2 point, float scale, vec3 tint) {
    float diamond = (abs(point.x) + abs(point.y)) / scale;
    return mix(color, tint, 1.0 - smoothstep(0.021, 0.05, abs(diamond - 0.23)));
}

vec3 drawWrongInput(vec3 color, highp vec2 point, float opacity) {
    vec2 local = abs(point) / 0.18;
    float disk = 1.0 - smoothstep(0.90, 1.06, length(local));
    float diagonal = min(0.36, (local.x + local.y) * 0.5);
    float crossInk = 1.0 - smoothstep(0.10, 0.18, length(local - vec2(diagonal)));
    return mix(color, mix(INK, RED, crossInk), disk * opacity);
}

vec3 drawNoFailMarker(vec3 color, highp vec2 point, float opacity) {
    const float size = 0.44;
    if (max(abs(point.x), abs(point.y)) >= size * 0.5) {
        return color;
    }
    vec2 local = point * vec2(1.0, -1.0) / size + 0.5;
    vec4 icon = graphicsSample(NO_FAIL_SPRITE, vec2(64.0), local);
    return mix(color, icon.rgb, opacity * icon.a);
}

#endif
