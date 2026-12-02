// 12-X 高画质场景。位置、颜色和贴图来自 Unity level18，时间使用原曲秒数。
const highp vec4 CHARIOT_SURROUND = vec4(513.0, 1.0, 896.0, 480.0);
const highp vec4 CHARIOT_LIGHTS = vec4(1411.0, 1.0, 384.0, 416.0);
const highp vec4 CHARIOT_MONITOR = vec4(1411.0, 419.0, 512.0, 332.0);
const highp vec4 CHARIOT_GEAR_A = vec4(513.0, 483.0, 256.0, 256.0);
const highp vec4 CHARIOT_GEAR_B = vec4(771.0, 483.0, 256.0, 256.0);
const highp vec4 CHARIOT_GEAR_C = vec4(1029.0, 483.0, 256.0, 256.0);
const highp vec4 CHARIOT_DRONE = vec4(1.0, 513.0, 256.0, 256.0);
const highp vec4 CHARIOT_DRONE_EYES = vec4(259.0, 741.0, 256.0, 256.0);
const highp vec4 CHARIOT_SPOTLIGHT = vec4(1797.0, 1.0, 128.0, 128.0);
const highp vec4 CHARIOT_PARTICLE = vec4(1927.0, 1.0, 64.0, 64.0);
const highp vec2 CHARIOT_GOAT_FRAMES = vec2(518.0, 742.0);
const highp vec2 CHARIOT_TV_FRAMES = vec2(967.0, 742.0);
const highp vec2 CHARIOT_ZODIAC_FRAMES = vec2(1407.0, 754.0);

const highp float CHARIOT_BEAT = 0.375;
const highp float CHARIOT_OFFSET = 0.058;
const highp float CHARIOT_BLACKOUT = 12.058;
const highp float CHARIOT_REVEAL = 37.183;
const highp float CHARIOT_MONITOR_REVEAL = 73.558;
const highp float CHARIOT_MONITOR_RETREAT = 85.558;

const vec3 CHARIOT_FRAME_TINT = vec3(0.566);
const vec3 CHARIOT_STATIC_TINT = vec3(0.7, 0.526577, 0.526577);
const vec3 CHARIOT_RED_GLASS = vec3(0.685, 0.1918, 0.1918);
const float CHARIOT_STATIC_SCREEN = 0.0;
const float CHARIOT_LARGE_STATIC_SCREEN = 1.0;
const float CHARIOT_ZODIAC_SCREEN = 2.0;
const float CHARIOT_GOAT_SCREEN = 3.0;

highp vec2 chariotRotate(highp vec2 p, highp float angle) {
    highp vec2 axis = vec2(cos(angle), sin(angle));
    return vec2(dot(p, axis), dot(p, vec2(-axis.y, axis.x)));
}

bool chariotInside(highp vec2 p, highp vec2 halfSize) {
    return all(lessThan(abs(p), halfSize));
}

vec3 chariotSprite(
    vec3 color, highp vec2 point, highp vec2 size, highp vec4 rect, vec3 tint, float opacity
) {
    if (!chariotInside(point, size * 0.5)) {
        return color;
    }
    vec4 sprite = graphicsSample(rect.xy, rect.zw, point / size * vec2(1.0, -1.0) + 0.5);
    return mix(color, sprite.rgb * tint, sprite.a * opacity);
}

float chariotOutQuad(highp float progress) {
    highp float remaining = 1.0 - clamp(progress, 0.0, 1.0);
    return 1.0 - remaining * remaining;
}

highp float chariotGearSegment(highp float t, highp vec4 key) {
    // 两端的切线已乘上本段时长。
    return mix(key.x, key.y, t * t * (3.0 - 2.0 * t))
        + t * (t - 1.0) * ((t - 1.0) * key.z + t * key.w);
}

highp float chariotGearTurns(highp float time, highp float start) {
    // scrACGear 每四拍追加一次转角，沿 DOTween 原曲线启动、回弹和停顿。
    highp float measure = max(0.0, (time - start) / (4.0 * CHARIOT_BEAT));
    highp float t = fract(measure);
    const highp float endValue = 0.997517;
    highp float value = endValue;
    if (t < 0.583910) {
        value = chariotGearSegment(t / 0.583910, vec4(-0.002350, 0.994619, 0.991511, -0.887331));
    } else if (t < 0.727194) {
        value = chariotGearSegment((t - 0.583910) / 0.143284, vec4(0.994619, 0.997460, -0.217739, -0.001505));
    } else if (t < 0.799744) {
        value = chariotGearSegment((t - 0.727194) / 0.072550, vec4(0.997460, endValue, -0.000762, 0.0));
    }
    return time < start ? 0.0 : floor(measure) * endValue + value;
}

vec3 chariotGear(
    vec3 color, highp vec2 p, highp vec4 rect, float size, highp float angle, float brightness
) {
    if (!chariotInside(p, vec2(size * 0.72))) {
        return color;
    }
    highp vec2 center = rect.x == CHARIOT_GEAR_A.x ? vec2(size * 0.005) : vec2(0.0);
    return chariotSprite(color, chariotRotate(p, angle) - center, vec2(size), rect, vec3(brightness), 1.0);
}

vec3 chariotFactory(highp vec2 world, highp vec2 focus, highp float time) {
    highp vec2 farPoint = world - focus * 0.85;
    highp vec2 deepPoint = world - focus * 0.9;
    highp vec2 gearPoint = world - focus * 0.5;
    highp float gearFirstBeat = chariotGearTurns(time, CHARIOT_OFFSET);
    highp float gearThirdBeat = chariotGearTurns(time, CHARIOT_OFFSET + 2.0 * CHARIOT_BEAT);

    // 灯阵的常亮灯和三秒亮、两秒灭的灯分别打入红绿通道。
    vec3 color = vec3(0.0);
    if (chariotInside(farPoint - vec2(8.0, 7.0), vec2(10.0, 11.0))) {
        highp vec2 lampUV = (farPoint - vec2(-2.0, 18.0)) / vec2(20.0, -22.0);
        vec2 lampMask = graphicsSample(CHARIOT_LIGHTS.xy, CHARIOT_LIGHTS.zw, lampUV).rg;
        float blinking = mod(time, 5.0) < 3.0 ? lampMask.g : 0.0;
        color = vec3(0.3, 0.101, 0.091) * (lampMask.r + blinking * (1.0 - lampMask.r));
    }

    color = chariotGear(color, farPoint - vec2(17.041, 4.358), CHARIOT_GEAR_B, 9.107, -0.034907 * time, 0.08);
    color = chariotGear(color, deepPoint - vec2(-3.316, -0.489), CHARIOT_GEAR_C, 14.327, -0.034907 * time, 0.06);
    color = chariotGear(color, farPoint - vec2(10.643, 7.437), CHARIOT_GEAR_A, 4.396, 0.034907 * time, 0.14);
    color = chariotGear(color, farPoint - vec2(6.954, 4.529), CHARIOT_GEAR_A, 5.941, -0.034907 * time, 0.12);
    color = chariotGear(color, gearPoint - vec2(20.181, 4.743), CHARIOT_GEAR_A, 2.633, 0.080122 - 2.094395 * gearThirdBeat, 0.42);
    color = chariotGear(color, gearPoint - vec2(17.783, 1.504), CHARIOT_GEAR_B, 6.554, -0.059815 + 2.094395 * gearThirdBeat, 0.35);
    color = chariotGear(color, gearPoint - vec2(35.053, -5.476), CHARIOT_GEAR_A, 4.748, 2.267111 + 0.320280 * time, 0.25);
    color = chariotGear(color, gearPoint - vec2(29.333, 10.434), CHARIOT_GEAR_B, 6.554, 0.059839 - 2.094395 * gearFirstBeat, 0.32);
    color = chariotGear(color, gearPoint - vec2(26.223, 13.964), CHARIOT_GEAR_C, 4.206, -0.064889 + 2.094395 * gearFirstBeat, 0.34);
    color = chariotGear(color, gearPoint - vec2(31.293, -0.754), CHARIOT_GEAR_A, 2.633, 2.267111 + 0.320280 * time, 0.25);
    color = chariotGear(color, gearPoint - vec2(14.153, 5.064), CHARIOT_GEAR_A, 4.748, 0.080122 - 2.094395 * gearThirdBeat, 0.40);
    color = chariotGear(color, gearPoint - vec2(-10.640, 0.029), CHARIOT_GEAR_C, 5.022, -1.052998 + 2.094395 * gearFirstBeat, 0.34);
    color = chariotGear(color, gearPoint - vec2(-12.517, -5.266), CHARIOT_GEAR_B, 7.826, -1.033230 - 2.094395 * gearFirstBeat, 0.32);
    return chariotGear(color, gearPoint - vec2(35.308, -0.398), CHARIOT_GEAR_B, 6.554, 2.303407 - 0.113233 * time, 0.23);
}

vec3 chariotExhaust(vec3 color, highp vec2 point, highp float time, highp float seed) {
    // 每 0.5 秒产生一团烟。按发射序号求位置，跳到检查点也能得到同一帧。
    highp vec2 exhaust = point - vec2(-82.0, -71.0);
    if (!chariotInside(exhaust + vec2(39.0, 0.0), vec2(90.0, 48.0))) {
        return color;
    }

    highp float clock = time * 2.0 + fract(seed * 0.37);
    for (int i = 5; i >= 0; --i) {
        highp float age = (fract(clock) + float(i)) / 6.0;
        highp float n = fract((floor(clock) - float(i) + seed) * 0.618034);
        highp vec2 puff = vec2(-82.0, (n - 0.5) * 58.0) * age;
        float opacity = smoothstep(0.0, 0.22, age) * (1.0 - age) * 0.45;
        color = chariotSprite(color, exhaust - puff, vec2(16.0 + 38.0 * age), CHARIOT_PARTICLE,
                              vec3(0.361, 0.364, 0.383), opacity);
    }
    return color;
}

vec3 chariotDrone(
    vec3 color, highp vec2 world, highp vec2 center, float mirror, highp vec3 turn, highp float time
) {
    highp vec2 delta = world - center;
    if (!chariotInside(delta, vec2(3.7))) {
        return color;
    }

    highp float activation = time - turn.z;
    highp float lightAge = clamp(activation / (CHARIOT_BEAT * 0.5), 0.0, 1.0);
    // 三次明灭完成后探照灯保持点亮，并在下一拍转向。
    float lit = 1.0 - abs(mod(lightAge * 3.0, 2.0) - 1.0);
    highp float stillTurning = 1.0 - clamp((activation - CHARIOT_BEAT * 0.5) / CHARIOT_BEAT, 0.0, 1.0);
    highp float angle = mix(turn.y, turn.x, stillTurning * stillTurning * stillTurning);
    highp vec2 point = chariotRotate(delta, angle) / vec2(0.013451 * mirror, 0.013451);

    if (lit > 0.0) {
        highp vec2 beam = chariotRotate(point - vec2(35.1, -13.6), -1.614102) / vec2(26.740503, 38.089714);
        color = chariotSprite(color, beam - vec2(0.016538, 2.563307), vec2(5.12), CHARIOT_SPOTLIGHT,
                              vec3(0.816, 0.243902, 0.213792), 0.3 * lit);
    }
    color = chariotExhaust(color, point, time, center.x);
    color = chariotSprite(color, point, vec2(256.0), CHARIOT_DRONE, vec3(1.0), 1.0);
    return chariotSprite(color, point - vec2(0.659, -0.327), vec2(256.0), CHARIOT_DRONE_EYES,
                         mix(vec3(0.688, 0.473344, 0.473344), vec3(1.0), lit), 1.0);
}

vec3 chariotDrones(vec3 color, highp vec2 p, highp float time) {
    if (!chariotInside(p - vec2(38.5, 16.0), vec2(21.0, 16.0))) {
        return color;
    }
    color = chariotDrone(color, p, vec2(41.63, 27.45), -1.0, vec3(0.256276, 0.715585, 38.1205), time);
    color = chariotDrone(color, p, vec2(45.66, 27.93), -1.0, vec3(0.256276, 0.703368, 38.8705), time);
    color = chariotDrone(color, p, vec2(48.54, 25.16), -1.0, vec3(0.256276, 0.349066, 39.6205), time);
    color = chariotDrone(color, p, vec2(49.63, 20.55), -1.0, vec3(0.256276, -0.486947, 40.3705), time);
    highp vec2 maskPoint = chariotRotate(p - vec2(28.5423, 12.9608), -0.550128);
    if (time >= 15.058 || !chariotInside(maskPoint, vec2(7.4956, 7.1565))) {
        color = chariotDrone(color, p, vec2(25.36, 14.22), 1.0, vec3(-0.256284, -0.877901, 56.1205), time);
        color = chariotDrone(color, p, vec2(22.1, 12.26), 1.0, vec3(-0.256284, -0.514872, 56.8705), time);
    }
    color = chariotDrone(color, p, vec2(49.63, 12.10), -1.0, vec3(0.256284, 0.993092, 68.1205), time);
    color = chariotDrone(color, p, vec2(52.82, 13.13), -1.0, vec3(0.256284, 0.710349, 68.1205), time);
    color = chariotDrone(color, p, vec2(54.58, 6.58), -1.0, vec3(0.238831, -0.563741, 69.6205), time);
    return chariotDrone(color, p, vec2(48.38, 4.22), 1.0, vec3(-0.238831, 0.928515, 69.6205), time);
}

highp vec4 chariotTubeFrame(highp float time) {
    highp float frame = mod(floor(time * 12.0), 3.0);
    return vec4(CHARIOT_TV_FRAMES + vec2(frame * 146.0, 0.0), vec2(144.0));
}

highp vec4 chariotZodiacFrame(highp float time) {
    highp float frame = mod(floor(time * 2.0), 11.0);
    highp vec2 cell = vec2(mod(frame, 6.0), floor(frame / 6.0));
    return vec4(CHARIOT_ZODIAC_FRAMES + cell * 66.0, vec2(64.0));
}

highp vec4 chariotGoatFrame(highp float time) {
    highp float beat = mod(floor(time * 12.0), 29.0);
    highp float frame = step(12.0, beat) - step(14.0, beat) + step(20.0, beat) - step(24.0, beat);
    frame += step(13.0, beat) - step(14.0, beat);
    return vec4(CHARIOT_GOAT_FRAMES + vec2(frame * 149.0, 0.0), 147.0, 192.0);
}

vec3 chariotWorldMonitor(
    vec3 color, highp vec2 world, highp vec2 center, float scale, highp float angle, float screen,
    highp vec4 picture
) {
    highp vec2 p = chariotRotate(world - center, angle) / vec2(scale, abs(scale));
    if (!chariotInside(p, vec2(259.0, 169.0))) {
        return color;
    }

    if (screen == CHARIOT_STATIC_SCREEN || screen == CHARIOT_LARGE_STATIC_SCREEN) {
        highp vec2 glass = chariotRotate(p - vec2(-16.3, -4.9), 0.011);
        bool insideGlass = chariotInside(glass, vec2(219.72, 144.69));
        if (insideGlass) {
            color = vec3(0.0);
        }
        if (screen == CHARIOT_LARGE_STATIC_SCREEN) {
            if (insideGlass) {
                color = chariotSprite(color, chariotRotate(p - vec2(-19.0, -5.0), 0.043),
                                      vec2(524.945, 404.189), picture, CHARIOT_STATIC_TINT, 1.0);
            }
        } else {
            color = chariotSprite(color, chariotRotate(p - vec2(-15.0, -9.0), 0.034),
                                  vec2(477.223, 367.444), picture, CHARIOT_STATIC_TINT, 1.0);
            color = chariotSprite(color, chariotRotate(p - vec2(-159.0, 82.0), 0.080),
                                  vec2(191.484, 150.847), picture, CHARIOT_STATIC_TINT, 1.0);
        }
    } else {
        if (chariotInside(p - vec2(-20.067, -3.49), vec2(223.88, 155.61))) {
            color = CHARIOT_RED_GLASS;
        }
        if (screen == CHARIOT_GOAT_SCREEN) {
            color = chariotSprite(color, p - vec2(-18.06, -14.74), vec2(203.59, 264.56),
                                  picture, vec3(1.0), 1.0);
        } else {
            color = chariotSprite(color, p - vec2(-12.0, -1.0), vec2(240.40),
                                  picture, vec3(1.0), 0.745098);
        }
    }
    return chariotSprite(color, p, vec2(512.0, 332.0), CHARIOT_MONITOR, CHARIOT_FRAME_TINT, 1.0);
}

vec3 chariotWorldMonitors(vec3 color, highp vec2 p, highp float time, highp vec4 tube) {
    highp vec4 zodiac = chariotZodiacFrame(time);
    highp vec4 goat = chariotGoatFrame(time);
    if (p.x < 0.75) {
        color = chariotWorldMonitor(color, p, vec2(-3.59, 9.39), -0.004527, 0.158825, CHARIOT_STATIC_SCREEN, tube);
        color = chariotWorldMonitor(color, p, vec2(-0.88, 16.10), -0.004527, -0.514348, CHARIOT_STATIC_SCREEN, tube);
        return chariotWorldMonitor(color, p, vec2(-4.15, 13.33), -0.011462, -0.239058, CHARIOT_LARGE_STATIC_SCREEN, tube);
    }
    if (p.x < 40.0) {
        return color;
    }

    color = chariotWorldMonitor(color, p, vec2(43.94, 12.64), 0.011462, 0.239055, CHARIOT_GOAT_SCREEN, goat);
    color = chariotWorldMonitor(color, p, vec2(64.49, 19.48), -0.005802, -0.243229, CHARIOT_ZODIAC_SCREEN, zodiac);
    if (p.y < 38.0) {
        return color;
    }
    color = chariotWorldMonitor(color, p, vec2(72.74, 45.92), 0.014254, 0.201360, CHARIOT_ZODIAC_SCREEN, zodiac);
    color = chariotWorldMonitor(color, p, vec2(63.14, 45.46), -0.018291, -0.211885, CHARIOT_GOAT_SCREEN, goat);
    color = chariotWorldMonitor(color, p, vec2(64.88, 41.68), -0.005802, 0.192780, CHARIOT_ZODIAC_SCREEN, zodiac);
    color = chariotWorldMonitor(color, p, vec2(73.83, 43.21), 0.007568, 0.101614, CHARIOT_GOAT_SCREEN, goat);
    color = chariotWorldMonitor(color, p, vec2(73.13, 40.41), 0.004245, -0.250563, CHARIOT_STATIC_SCREEN, tube);
    color = chariotWorldMonitor(color, p, vec2(61.483, 41.025), -0.006683, -0.250332, CHARIOT_STATIC_SCREEN, tube);
    return chariotWorldMonitor(color, p, vec2(69.10, 48.446), 0.002936, 0.361700, CHARIOT_STATIC_SCREEN, tube);
}

vec3 chariotSideStatic(vec3 color, highp vec2 p, highp vec4 tube) {
    if (!chariotInside(p - vec2(-10.0, -2.0), vec2(222.0, 148.0))) {
        return color;
    }
    return chariotSprite(color, (p - vec2(-8.9, -9.1)) * vec2(-1.0, 1.0),
                         vec2(477.184, 361.549), tube, CHARIOT_STATIC_TINT, 0.102);
}

vec3 chariotSideExhaust(
    vec3 color, highp vec2 p, highp vec2 center, highp vec2 scale, highp float angle, highp float time
) {
    highp vec2 delta = p - center;
    if (!chariotInside(delta, vec2(184.0 * max(abs(scale.x), scale.y)))) {
        return color;
    }
    return chariotExhaust(color, chariotRotate(delta, angle) / scale, time, center.x);
}

vec3 chariotSurroundExhaust(vec3 color, highp vec2 p, highp float time) {
    // 这组无人机跟随镜头缩放，机体和常亮探照灯合并在外围贴图中。
    if (p.x < 0.0) {
        color = chariotSideExhaust(color, p, vec2(-346.1, -27.6), vec2(-0.21697, 0.21697), -0.23510, time);
        color = chariotSideExhaust(color, p, vec2(-338.8, -130.8), vec2(0.06703), -0.74351, time);
        color = chariotSideExhaust(color, p, vec2(-381.9, 25.9), vec2(-0.26460, 0.26460), 0.0, time);
        color = chariotSideExhaust(color, p, vec2(-349.0, -150.0), vec2(0.06703), -0.29496, time);
        color = chariotSideExhaust(color, p, vec2(-354.9, 171.5), vec2(0.08820), 0.09076, time);
        color = chariotSideExhaust(color, p, vec2(-319.3, -150.0), vec2(0.06703), -0.43110, time);
        return chariotSideExhaust(color, p, vec2(-298.9, 149.7), vec2(-0.08820, 0.08820), 0.25628, time);
    }
    color = chariotSideExhaust(color, p, vec2(333.5, 151.6), vec2(0.17375, 0.19580), 0.37176, time);
    color = chariotSideExhaust(color, p, vec2(372.6, 162.9), vec2(0.08514, 0.09594), -0.15708, time);
    color = chariotSideExhaust(color, p, vec2(291.7, -125.6), vec2(0.05253), 0.09076, time);
    color = chariotSideExhaust(color, p, vec2(315.4, -127.3), vec2(0.05253), 0.09076, time);
    color = chariotSideExhaust(color, p, vec2(416.2, 33.2), vec2(-0.13865, 0.13865), -0.27925, time);
    color = chariotSideExhaust(color, p, vec2(380.4, -30.3), vec2(0.10584), 0.61959, time);
    color = chariotSideExhaust(color, p, vec2(333.2, 11.9), vec2(0.26460), 0.09076, time);
    color = chariotSideExhaust(color, p, vec2(333.8, -136.4), vec2(0.05253), 0.09076, time);
    color = chariotSideExhaust(color, p, vec2(322.6, -42.2), vec2(0.10584), -0.31870, time);
    color = chariotSideExhaust(color, p, vec2(294.8, 161.6), vec2(-0.08514, 0.09594), 0.37176, time);
    return chariotSideExhaust(color, p, vec2(302.6, -139.4), vec2(0.05253), 0.09076, time);
}

vec3 chariotCameraMonitors(vec3 color, highp vec2 screen, highp vec4 tube, highp float time) {
    float reveal = chariotOutQuad((time - CHARIOT_MONITOR_REVEAL) / 2.0);
    float retreat = chariotOutQuad((time - CHARIOT_MONITOR_RETREAT) / 2.0);
    highp float scale = mix(mix(0.12, 0.05, reveal), 0.09, retreat);
    highp vec2 p = screen / scale;
    if (p.x < -242.17 || p.x > 223.97 || p.y < -153.0 || p.y > 150.0) {
        color = vec3(0.179245, 0.0, 0.0);
    }

    // 外围屏和无人机与大屏共用一个镜头局部坐标系。
    if (abs(p.x) > 250.0) {
        color = chariotSurroundExhaust(color, p, time);
    }
    color = chariotSprite(color, p, vec2(1360.0, 730.0), CHARIOT_SURROUND, vec3(1.0), 1.0);
    if (abs(p.x) > 250.0) {
        highp vec2 side = vec2(abs(p.x), p.y);
        color = chariotSideStatic(color, (side - vec2(400.0, 0.0)) * 2.0, tube);
        color = chariotSideStatic(color, (side - vec2(337.0, 150.0)) * 4.0, tube);
        color = chariotSideStatic(color, (side - vec2(337.0, -150.0)) * 4.0, tube);
    }

    float transmission = chariotOutQuad((time - CHARIOT_MONITOR_REVEAL) * 2.0)
        * (1.0 - chariotOutQuad((time - CHARIOT_MONITOR_RETREAT) * 2.0));
    if (transmission > 0.0 && chariotInside(p - vec2(-7.38, 0.0), vec2(233.01, 150.22))) {
        color = chariotSprite(color, (p - vec2(-8.9, -4.2)) * vec2(-1.0, 1.0),
                              vec2(494.771, 417.536), tube, CHARIOT_STATIC_TINT, 0.1 * transmission);
    }
    color = chariotSprite(color, p, vec2(512.0, 332.0), CHARIOT_MONITOR, CHARIOT_FRAME_TINT, 1.0);
    if (transmission > 0.0) {
        color = chariotSprite(color, p - vec2(0.0, -105.0), vec2(216.58, 281.44),
                              vec4(CHARIOT_GOAT_FRAMES, 147.0, 192.0), vec3(0.0), transmission);
    }
    return color;
}

vec3 drawBackground_artificial_chariot(vec2 uv, highp vec2 world, highp float songTime) {
    BoardView camera = decodeBoardView(decodeRenderWord(EXTRA_ACTOR_UNIFORM1.z), vec2(0.0), 0.0);
    highp vec2 focus = world - boardPoint(uv, camera);
    highp vec2 screen = (uv - 0.5) / BOARD_WORLD_SCALE * camera.zoom;
    highp vec4 tube = chariotTubeFrame(songTime);

    // 黑场只遮住远景和移动背景层，镜头上的监视器仍在其前方。
    float light = 1.0 - clamp((songTime - CHARIOT_BLACKOUT) / 2.0, 0.0, 1.0)
        + clamp(songTime - CHARIOT_REVEAL, 0.0, 1.0);
    vec3 color = vec3(0.0);
    if (light > 0.0) {
        color = chariotFactory(world, focus, songTime);
        color = chariotDrones(color, world, songTime);
        color = chariotWorldMonitors(color, world, songTime, tube) * light;
    }

    color = chariotWorldMonitor(color, world, vec2(30.60, 30.0), -0.005802, -0.243229,
                                CHARIOT_ZODIAC_SCREEN, chariotZodiacFrame(songTime));
    return chariotCameraMonitors(color, screen, tube, songTime);
}
