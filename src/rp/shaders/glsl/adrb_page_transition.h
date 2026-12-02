#ifndef ADRB_PAGE_TRANSITION_H
#define ADRB_PAGE_TRANSITION_H

const float DOMINO_TILE_SIZE = 64.0;
const float PAGE_PI = 3.14159265;
const mat2 DOMINO_AXES = mat2(0.70710678, -0.70710678, 0.70710678, 0.70710678);

struct DominoFace {
    vec2 point;
    float side;
    float blue;
    float highlight;
};

DominoFace dominoFaceAt(vec2 p, highp vec2 motion) {
    // 菱形网格沿模板的蛇形次序，从中心向外错开每块砖的翻面。
    vec2 pixels = (p - 0.5) * TITLE_SIZE;
    vec2 axes = DOMINO_AXES * pixels / DOMINO_TILE_SIZE;
    vec2 cell = floor(axes + 0.5);
    float order = cell.y * 0.4 + sin(cell.x * 0.7) * 1.5 + length(cell) * 0.83205;
    float start = 0.62 * smoothstep(-0.35, 9.35, order);
    float turn = clamp((motion.x - start) / 0.34, 0.0, 1.0);
    bool front = turn < 0.5;
    float phase = front ? 2.0 * turn : 2.0 * turn - 1.0;
    float pop = 1.0 + sin(phase * PAGE_PI) * 0.12;
    vec2 scale = front ? vec2(cos(phase * PAGE_PI * 0.5), 1.0 - phase * 0.15)
                       : vec2(sin(phase * PAGE_PI * 0.5), 1.0) * pop;
    vec2 face = (axes - cell) / max(vec2(0.001), scale);
    float edge = (0.5 - max(abs(face.x), abs(face.y))) * DOMINO_TILE_SIZE;
    if (edge < 0.0 || scale.x <= 0.001) {
        return DominoFace(p, 0.0, 0.0, 0.0);
    }
    vec2 sampleAxes = (cell + face) * DOMINO_TILE_SIZE;
    vec2 point = sampleAxes * DOMINO_AXES / TITLE_SIZE + 0.5;
    bool mapFace = front == (motion.y > 0.5);
    // 翻起的背面带有短暂的红蓝高光，翻完即露出平整画面。
    float outline = 1.0 - smoothstep(1.0, 2.5, edge);
    float pulse = !front && phase < 1.0 ? sin(PAGE_PI * phase) : 0.0;
    return DominoFace(point, mapFace ? 1.0 : 2.0, mod(cell.x + cell.y, 2.0), pulse * (0.10 + 0.72 * outline));
}

struct BallFlightPath {
    highp vec2 start;
    highp vec2 guide;
    highp vec2 finish;
    highp vec2 drift;
    highp vec3 radii;
    highp vec2 angles;
    highp vec2 speeds;
};

highp vec4 flightPlanetsAt(BallFlightPath path, highp float time) {
    // 球体和历史采样使用同一条双星轨迹，坐标以屏面上的一砖距为单位。
    highp float t = clamp(time, 0.0, 1.0);
    highp float travel = t * t * t * (t * (6.0 * t - 15.0) + 10.0);
    highp float rest = 1.0 - travel;
    highp vec3 weights = vec3(rest * rest, 2.0 * rest * travel, travel * travel);
    highp float carry = t * (1.0 - t) * (1.0 - t);
    highp vec2 center = path.start * weights.x + path.guide * weights.y + path.finish * weights.z + path.drift * carry;
    highp float radius = dot(path.radii, weights);
    highp float angle = path.angles.x + path.angles.y * t * t * (3.0 - 2.0 * t)
        + path.speeds.x * carry - path.speeds.y * t * t * (1.0 - t);
    highp vec2 swing = vec2(cos(angle), -sin(angle)) * radius;
    return vec4(center + swing, center - swing);
}

vec3 drawFlightTrails(
    vec3 color, BallFlightPath path, highp vec4 head, highp float elapsed, highp float duration
) {
    highp float firstTick = max(0.0, floor(elapsed / SMOKE_SAMPLE_SECONDS) - 7.0);
    highp float phaseStep = SMOKE_SAMPLE_SECONDS / duration;
    highp vec4 from = flightPlanetsAt(path, firstTick * phaseStep);
    highp vec4 next = flightPlanetsAt(path, (firstTick + 1.0) * phaseStep);
    highp vec4 before = firstTick > 0.0 ? flightPlanetsAt(path, (firstTick - 1.0) * phaseStep) : 2.0 * from - next;
    float clock = elapsed / SMOKE_LIFETIME;
    vec2 redSmoke = vec2(0.0);
    vec2 blueSmoke = vec2(0.0);
    vec4 sparks = vec4(0.0);

    for (int i = 0; i < 8; ++i) {
        highp float tick = firstTick + float(i);
        float age = elapsed - tick * SMOKE_SAMPLE_SECONDS;
        if (age <= 0.0) break;
        float interval = min(age, SMOKE_SAMPLE_SECONDS);
        bool partial = age < SMOKE_SAMPLE_SECONDS;
        highp vec4 to = partial ? head : next;
        highp vec4 after = partial ? 2.0 * to - from : flightPlanetsAt(path, (tick + 2.0) * phaseStep);
        highp vec4 lead = partial ? mix(2.0 * from - to, before, interval / SMOKE_SAMPLE_SECONDS) : before;
        float segmentAge = (age - interval) / SMOKE_LIFETIME;
        float ageStep = interval / SMOKE_LIFETIME;
        redSmoke = max(redSmoke, smokeCurveSegment(vec2(0.0), lead.xy, from.xy, to.xy, after.xy, segmentAge, ageStep, clock));
        blueSmoke = max(blueSmoke, smokeCurveSegment(vec2(0.0), lead.zw, from.zw, to.zw, after.zw, segmentAge, ageStep, clock));

        float slot = mod(tick + 1.0, 8.0);
        vec2 radial = from.xy - from.zw;
        sparks = trailSparks(sparks, -from.xy, from.xy - before.xy, radial, age, slot, 0.0);
        sparks = trailSparks(sparks, -from.zw, from.zw - before.zw, -radial, age, slot, 1.0);
        before = from;
        from = next;
        next = after;
    }

    vec3 smoke = smokeColor(smokeColor(color, RED, redSmoke), BLUE, blueSmoke);
    vec3 trail = smoke * (1.0 - sparks.a) + sparks.rgb;
    // 落位时用一个采样间隔交给目标页原有的球和拖尾。
    return mix(color, trail, smoothstep(0.0, SMOKE_SAMPLE_SECONDS, duration - elapsed));
}

vec3 drawBallFlight(vec3 color, vec2 p, highp vec4 session, highp vec4 scene, highp vec3 screen, highp vec3 planetView) {
    highp vec3 clock = decodeRenderWord(session.y * 2.0);
    highp float time = clock.x / 1023.0;
    highp float duration = clock.y / 500.0;
    float shade = smoothstep(0.04, 0.5, time) * (1.0 - smoothstep(0.5, 0.97, time));
    color = mix(color, PANEL_BACKGROUND, 0.96 * shade);

    highp vec3 start = decodeRenderWord(scene.y) / 512.0;
    highp vec3 finish = decodeRenderWord(scene.z) / 512.0;
    highp vec2 guide = decodeRenderWord(scene.w).xy / 512.0;
    highp vec3 orbit = decodeRenderWord(session.w) * (6.283185307179586 / vec3(1024.0, 512.0, 500.0));
    highp float total = start.z + finish.z;
    highp float difference = start.z - finish.z;
    highp float guideRadius = 0.25 * total + 0.65 * difference * difference / max(0.001, total);

    // 根据当前页镜头还原原有球体的屏幕比例与光照方向。
    float edge = abs(2.0 * time - 1.0);
    float viewWeight = smoothstep(0.0, 1.0, edge);
    highp vec2 scale = BOARD_GRID_SCALE * mix(1.0, planetView.z, viewWeight);
    highp vec2 pixel = p + 0.5;
    BallFlightPath path;
    path.start = (start.xy - pixel) / scale;
    path.finish = (finish.xy - pixel) / scale;
    path.guide = (guide - pixel) / scale;
    path.radii = vec3(start.z, guideRadius, finish.z) / abs(scale.y);
    path.angles = orbit.xy;
    bool fromMap = mod(clock.z, 2.0) > 0.5;
    float driftSign = clock.z >= 2.0 ? -1.0 : 1.0;
    path.speeds = fromMap ? vec2(orbit.z, 0.0) : vec2(0.0, orbit.z);
    path.drift = driftSign * path.radii.x * path.speeds.x * vec2(sin(orbit.x), cos(orbit.x));

    highp vec2 padding = vec2(max(path.radii.x, path.radii.z) + 1.0) + abs(path.drift) * (4.0 / 27.0);
    highp vec2 lower = min(min(path.start, path.finish), path.guide);
    highp vec2 upper = max(max(path.start, path.finish), path.guide);
    if (any(greaterThan(lower, padding)) || any(lessThan(upper, -padding))) return color;

    highp vec4 balls = flightPlanetsAt(path, time);
    color = drawFlightTrails(color, path, balls, time * duration, duration);
    float anchorWeight = smoothstep(0.6, 1.0, edge);
    bool redAnchor = anchorWeight == 0.0 || mod(floor(screen.z / 8.0), 2.0) < 0.5;
    highp float rotation = atan(planetView.y, planetView.x) * viewWeight;
    highp vec2 axis = vec2(cos(rotation), sin(rotation));
    highp mat2 lightAxes = mat2(axis, vec2(-axis.y, axis.x));
    vec2 anchor = lightAxes * (redAnchor ? balls.xy : balls.zw);
    vec2 moving = lightAxes * (redAnchor ? balls.zw : balls.xy);
    return drawPlanetPair(color, vec2(0.0), anchor, moving, redAnchor ? RED : BLUE, redAnchor ? BLUE : RED, true, anchorWeight);
}

#endif
