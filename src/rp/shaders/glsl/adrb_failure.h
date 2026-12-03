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

#endif
