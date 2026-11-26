#ifndef ADRB_TRACK_EASE_H
#define ADRB_TRACK_EASE_H

// DOTween 曲线编号与 renderer/camera/easing.py 的 EASE_NAMES 一致。
float trackBounceOut(float t) {
    float x = 2.75 * t;
    if (x < 1.0) return x * x;
    if (x < 2.0) return (x - 1.5) * (x - 1.5) + 0.75;
    if (x < 2.5) return (x - 2.25) * (x - 2.25) + 0.9375;
    return (x - 2.625) * (x - 2.625) + 0.984375;
}

float trackEase(float code, float t) {
    if (t <= 0.0 || t >= 1.0 || code == 1.0 || code == 32.0) return t;
    if (code == 0.0 || code == 34.0) code = 6.0;
    if (code == 33.0) code = 5.0;
    if (code == 35.0) code = 7.0;
    float family = floor((code - 2.0) / 3.0);
    float mode = mod(code - 2.0, 3.0);
    float span = mode == 2.0 ? 0.5 : 1.0;
    float u = mod(t, span) / span;
    bool reverse = mode == 1.0 || (mode == 2.0 && t >= 0.5);
    float f = reverse ? 1.0 - u : u;
    float v;
    if (family == 0.0) v = 1.0 - cos(f * 1.570796326794897);
    else if (family <= 4.0) v = pow(f, family + 1.0);
    else if (family == 5.0) v = exp2(10.0 * (f - 1.0));
    else if (family == 6.0) v = 1.0 - sqrt(1.0 - f * f);
    else if (family == 7.0) {
        float wave = 6.283185307179586 / (span == 1.0 ? 0.3 : 0.45);
        float phase = asin(1.0 / 1.70158);
        if (reverse) return 1.0 + span * 1.70158 * exp2(-10.0 * u) * sin(u * wave - phase);
        v = -1.70158 * exp2(10.0 * (f - 1.0)) * sin((f - 1.0) * wave - phase);
    } else if (family == 8.0) {
        float overshoot = 1.70158 * (span == 1.0 ? 1.0 : 1.525);
        v = f * f * ((overshoot + 1.0) * f - overshoot);
    } else v = 1.0 - trackBounceOut(1.0 - f);
    return reverse ? 1.0 - span * v : span * v;
}

#endif
