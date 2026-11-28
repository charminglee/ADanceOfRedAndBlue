#ifndef ADRB_FAILURE_H
#define ADRB_FAILURE_H

// 与 arcade/config.py 共用失败演出的时间点。
const float FAIL_COLLISION_TIME = 0.6;
const float FAIL_RESULT_TIME = 1.32;
const float FAIL_ANIMATION_DURATION = 1.68;

float failureAge(highp vec3 screen) {
    return screen.y * (FAIL_ANIMATION_DURATION / 1023.0);
}

float failureReveal(float age) {
    return smoothstep(FAIL_RESULT_TIME, FAIL_ANIMATION_DURATION, age);
}

vec3 failureBackdrop(vec2 p) {
    vec3 color = mix(vec3(0.052, 0.056, 0.086), vec3(0.19, 0.097, 0.104), p.y * p.y);
    highp vec2 grid = p * vec2(124.0, 82.0);
    highp vec2 cell = floor(grid);
    highp float seed = fract(dot(cell, vec2(0.347, 0.713)) * (1.0 + dot(cell, vec2(0.123, 0.087))));
    vec2 center = 0.22 + 0.56 * fract(seed * vec2(13.7, 23.1));
    float radius = mix(0.066, 0.18, seed);
    float star = (1.0 - smoothstep(radius * 0.15, radius, distance(fract(grid), center))) * seed * seed;
    return color + vec3(0.35, 0.32, 0.34) * star;
}

vec2 failureShake(float age) {
    float burstAge = age - FAIL_COLLISION_TIME;
    if (burstAge < 0.0 || burstAge >= 0.32) return vec2(0.0);
    float strength = (1.0 - burstAge / 0.32) * 0.005;
    return vec2(sin(burstAge * 125.0), cos(burstAge * 153.0) * 0.9) * strength;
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

#endif
