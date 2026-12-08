#ifndef ADRB_POST_FILTER_H
#define ADRB_POST_FILTER_H

#include "fragmentVersionCentroidUV.h"
#ifndef LAYOUT_BINDING
#define LAYOUT_BINDING(slot)
#endif

LAYOUT_BINDING(0) uniform sampler2D TEXTURE_0;

bool chartFilterEnabled(highp float mask, highp float flag) {
    return mod(floor(mask / flag), 2.0) >= 1.0;
}

highp float chartFilterNoise(highp vec2 point) {
    highp vec3 state = fract(vec3(point.xyx) * 0.1031);
    state += dot(state, state.yzx + 33.33);
    return fract((state.x + state.y) * state.z);
}

#endif
