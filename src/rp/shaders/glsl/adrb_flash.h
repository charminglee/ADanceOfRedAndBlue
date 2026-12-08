#ifndef ADRB_FLASH_H
#define ADRB_FLASH_H

highp float screenFlashTable(highp float chart) {
    return TRACK_EFFECT_INDEX > 0.0 && chart >= 1.0
        ? trackTexel(TRACK_EFFECT_INDEX + TRACK_CHART_BASE + chart - 1.0) : 0.0;
}

highp float flashBackgroundTick(highp float table, highp float tick) {
    highp float start = trackTexel(table + 4.0);
    highp float end = trackTexel(table + 5.0);
    return clamp((tick - start) / max(1.0, end - start), 0.0, 1.0) * 16383.0;
}

vec3 flashRgb(highp float word) {
    return vec3(mod(word, 256.0), mod(floor(word / 256.0), 256.0), floor(word / 65536.0)) / 255.0;
}

vec4 screenFlashAt(highp float channel, highp float tick) {
    highp float base = trackTexel(channel);
    highp float low = 0.0;
    highp float high = trackTexel(channel + 1.0);
    // 每个事件占五个数据像素，二分查找最后一个已开始的事件。
    for (int i = 0; i < 21; ++i) {
        if (low >= high) break;
        highp float mid = floor((low + high) * 0.5);
        if (trackTexel(base + mid * 5.0) <= tick) {
            low = mid + 1.0;
        } else {
            high = mid;
        }
    }
    if (low == 0.0) return vec4(0.0);
    highp float record = base + (low - 1.0) * 5.0;
    highp float start = trackTexel(record);
    highp float end = trackTexel(record + 1.0);
    highp float word = trackTexel(record + 4.0);
    float amount = end <= tick ? 1.0 : trackEase(floor(word / 65536.0), (tick - start) / (end - start));
    vec4 first = vec4(flashRgb(trackTexel(record + 2.0)), mod(word, 256.0) / 255.0);
    vec4 last = vec4(flashRgb(trackTexel(record + 3.0)), mod(floor(word / 256.0), 256.0) / 255.0);
    return clamp(mix(first, last, amount), 0.0, 1.0);
}

#endif
