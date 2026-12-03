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

#endif
