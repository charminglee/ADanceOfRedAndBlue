// =============================================================================
//  Get After It (Esther Garcia / 126 BPM / 168.01s / 88 Bars)
//  《棱镜折射殿堂 · PRISM CATHEDRAL》 — 深空宇宙星海 × 3D透视棱镜拱廊 × 水晶八面体
//  最底层为深邃宇宙星空（斜向银河星云带 + 三层视差群星 + 十字亮星 + 偶发流星），
//  其上叠加 5 层 3D 透视棱镜拱廊与极淡世界晶格视差，死守暗底护轨与清晰读谱区。
// =============================================================================

const highp float GAI_PI     = 3.14159265;
const highp float GAI_TAU    = 6.28318530;
const highp float GAI_OFFSET = 0.1120;
const highp float GAI_BEAT   = 0.47619048; // 60 / 126
const highp float GAI_BAR    = 1.90476190; // 4 * beat

// 五幕乐章与检查点毫秒级精确锚点（对齐 Floor 0 / 147 / 310 / 408 / 569 / 664）
const highp float GAI_T_BASS1  = 15.3501;  // Bar 9  低音首入
const highp float GAI_T_DROP1  = 45.8263;  // Bar 25 CP1 Drop 1
const highp float GAI_T_CUT1   = 59.1596;  // Bar 32 抽空 Break 1
const highp float GAI_T_DROP1B = 61.0644;  // Bar 33 Drop 1 下半场高频织体
const highp float GAI_T_WATER_SURFACE_CUT = 75.82; // 285 砖停顿中的黑场切镜
const highp float GAI_T_VERSE2 = 76.3025;  // Bar 41 CP2 Verse 2 静水回廊
const highp float GAI_T_DROP2  = 106.7787; // Bar 57 CP3 Drop 2 终极折射
const highp float GAI_T_CUT2   = 120.1120; // Bar 64 抽空 Break 2
const highp float GAI_T_DROP2B = 122.0168; // Bar 65 Drop 2 巅峰织体
const highp float GAI_T_FREEZE = 135.3501; // Bar 72 Pause 全频急停天光
const highp float GAI_T_OUTRO  = 137.2549; // Bar 73 CP4 Outro 余韵升华
const highp float GAI_T_END    = 167.7310; // Bar 89 终点定格

// -----------------------------------------------------------------------------
//  基础数学、确定性哈希、轻量噪声、SDF 与物理霓虹发光工具
// -----------------------------------------------------------------------------
float gaiHash11(highp float p) {
    p = fract(p * 0.1031);
    p *= p + 33.33;
    p *= p + p;
    return fract(p);
}

vec2 gaiHash22(highp vec2 p) {
    highp vec3 p3 = fract(vec3(p.xyx) * vec3(0.1031, 0.1030, 0.0973));
    p3 += dot(p3, p3.yzx + 33.33);
    return fract((p3.xx + p3.yz) * p3.zy);
}

vec2 gaiRot(vec2 p, float a) {
    float c = cos(a);
    float s = sin(a);
    return vec2(c * p.x - s * p.y, s * p.x + c * p.y);
}

float gaiValueNoise(highp vec2 p) {
    highp vec2 i = floor(p);
    vec2 f = fract(p);
    vec2 u = f * f * (3.0 - 2.0 * f);
    float a = gaiHash22(i).x;
    float b = gaiHash22(i + vec2(1.0, 0.0)).x;
    float c = gaiHash22(i + vec2(0.0, 1.0)).x;
    float d = gaiHash22(i + vec2(1.0, 1.0)).x;
    return mix(mix(a, b, u.x), mix(c, d, u.x), u.y);
}

float gaiFbm(highp vec2 p) {
    float v = 0.0;
    float amp = 0.5;
    for (int i = 0; i < 4; ++i) {
        v += amp * gaiValueNoise(p);
        p = gaiRot(p * 2.03, 0.45) + vec2(17.1, 31.7);
        amp *= 0.5;
    }
    return v;
}

float gaiSdBox(vec2 p, vec2 b) {
    vec2 q = abs(p) - b;
    return length(max(q, 0.0)) + min(max(q.x, q.y), 0.0);
}

float gaiSdChamferBox(vec2 p, vec2 b, float chamfer) {
    vec2 q = abs(p) - b;
    float boxD = length(max(q, 0.0)) + min(max(q.x, q.y), 0.0);
    float diag = (abs(p.x) + abs(p.y) - (b.x + b.y - chamfer)) * 0.70710678;
    return max(boxD, diag);
}

float gaiSdHex(vec2 p, float r) {
    vec2 q = abs(p);
    return max(q.x * 0.8660254 + q.y * 0.5, q.y) - r;
}

float gaiSdOctagon(vec2 p, float r) {
    const vec3 k = vec3(-0.92387953, 0.38268343, 0.41421356);
    p = abs(p);
    p -= 2.0 * min(dot(vec2(k.x, k.y), p), 0.0) * vec2(k.x, k.y);
    p -= 2.0 * min(dot(vec2(-k.x, k.y), p), 0.0) * vec2(-k.x, k.y);
    p -= vec2(clamp(p.x, -k.z * r, k.z * r), r);
    return length(p) * sign(p.y);
}

float gaiSdSegment(vec2 p, vec2 a, vec2 b) {
    vec2 pa = p - a;
    vec2 ba = b - a;
    float h = clamp(dot(pa, ba) / max(dot(ba, ba), 1e-5), 0.0, 1.0);
    return length(pa - ba * h);
}

float gaiCross2(vec2 a, vec2 b) {
    return a.x * b.y - a.y * b.x;
}

float gaiTriMask(vec2 p, vec2 a, vec2 b, vec2 c) {
    float c1 = gaiCross2(b - a, p - a);
    float c2 = gaiCross2(c - b, p - b);
    float c3 = gaiCross2(a - c, p - c);
    float s = sign(gaiCross2(b - a, c - a));
    float d = min(min(c1 * s, c2 * s), c3 * s);
    return smoothstep(-0.0005, 0.0012, d);
}

// 三层物理霓虹发光（锋利白热芯 + 高饱和彩色近晕 + 克制紧贴辉光）
vec3 gaiNeonLine(float dist, vec3 color, float intensity, float coreWidth) {
    float filament = smoothstep(coreWidth, coreWidth * 0.12, dist);
    float inner    = exp(-dist * 155.0);
    float halo     = exp(-dist * 46.0) * 0.24;
    vec3 whiteHot  = mix(color, vec3(1.0, 0.99, 0.97), 0.78);
    return (whiteHot * filament * 1.15 + mix(color, whiteHot, 0.28) * inner * 0.65 + color * halo) * intensity;
}

highp float gaiStepSpring(highp float x) {
    highp float i = floor(x);
    float f = fract(x);
    float t = clamp(f / 0.36, 0.0, 1.0);
    float ease = 1.0 - pow(1.0 - t, 3.0);
    float bounce = sin(clamp((f - 0.28) / 0.26, 0.0, 1.0) * GAI_PI) * 0.055;
    return i + ease + bounce * (1.0 - step(0.54, f));
}

// -----------------------------------------------------------------------------
//  音乐导演引擎（严格对齐 6 轨音频结构与 88 小节乐章）
// -----------------------------------------------------------------------------
struct GaiMusic {
    highp float t;
    highp float beat;
    highp float bar;
    float beatF;
    float barF;
    float kick;
    float synth;
    float bassTier;
    float drop;
    float drop2;
    float verse2;
    float highLayer;
    float blackout;
    float comeback;
    float freeze;
    float outro;
    float transDip;
    float letterbox;
};

float gaiTierCycle(highp float localBar) {
    float cyc = mod(max(localBar, 0.0), 8.0);
    float t1 = smoothstep(0.0, 0.45, cyc) * 0.42;
    float t2 = smoothstep(3.85, 4.20, cyc) * 0.30;
    float t3 = smoothstep(5.85, 6.20, cyc) * 0.28;
    return clamp(t1 + t2 + t3, 0.0, 1.0);
}

GaiMusic gaiEvalMusic(highp float rawTime) {
    GaiMusic m;
    highp float t = clamp(rawTime, 0.0, GAI_T_END + 2.0);
    m.t = t;
    m.beat = max(0.0, (t - GAI_OFFSET) / GAI_BEAT);
    m.bar = m.beat * 0.25;
    m.beatF = fract(m.beat);
    m.barF = fract(m.bar);

    float d1 = smoothstep(GAI_T_DROP1 - 0.10, GAI_T_DROP1 + 0.06, t)
             * (1.0 - smoothstep(GAI_T_VERSE2 - 0.45, GAI_T_VERSE2 + 0.08, t));
    float d2 = smoothstep(GAI_T_DROP2 - 0.10, GAI_T_DROP2 + 0.06, t)
             * (1.0 - smoothstep(GAI_T_FREEZE - 0.12, GAI_T_FREEZE + 0.10, t));
    m.drop = clamp(d1 + d2, 0.0, 1.0);
    m.drop2 = d2;

    m.verse2 = smoothstep(GAI_T_VERSE2 - 0.25, GAI_T_VERSE2 + 0.35, t)
             * (1.0 - smoothstep(GAI_T_DROP2 - 0.55, GAI_T_DROP2 + 0.05, t));

    m.outro = smoothstep(GAI_T_OUTRO - 0.18, GAI_T_OUTRO + 0.45, t);

    float h1 = smoothstep(GAI_T_DROP1B - 0.12, GAI_T_DROP1B + 0.20, t)
             * (1.0 - smoothstep(GAI_T_VERSE2 - GAI_BAR, GAI_T_VERSE2 - 0.20, t));
    float h2 = smoothstep(GAI_T_DROP2B - 0.12, GAI_T_DROP2B + 0.20, t)
             * (1.0 - smoothstep(GAI_T_FREEZE - 0.20, GAI_T_FREEZE + 0.05, t));
    m.highLayer = clamp(h1 + h2, 0.0, 1.0);

    float cut1 = smoothstep(GAI_T_CUT1 - 0.06, GAI_T_CUT1 + 0.08, t)
               * (1.0 - smoothstep(GAI_T_CUT1 + GAI_BEAT * 3.35, GAI_T_CUT1 + GAI_BEAT * 3.55, t));
    float cut2 = smoothstep(GAI_T_CUT2 - 0.06, GAI_T_CUT2 + 0.08, t)
               * (1.0 - smoothstep(GAI_T_CUT2 + GAI_BEAT * 3.35, GAI_T_CUT2 + GAI_BEAT * 3.55, t));
    m.blackout = clamp(cut1 + cut2, 0.0, 1.0);

    float cb1 = exp(-abs(t - (GAI_T_CUT1 + GAI_BEAT * 3.60)) * 10.0) * step(GAI_T_CUT1 + GAI_BEAT * 3.45, t);
    float cb2 = exp(-abs(t - (GAI_T_CUT2 + GAI_BEAT * 3.60)) * 10.0) * step(GAI_T_CUT2 + GAI_BEAT * 3.45, t);
    m.comeback = clamp(cb1 + cb2, 0.0, 1.0);

    m.freeze = smoothstep(GAI_T_FREEZE - 0.08, GAI_T_FREEZE + 0.10, t)
             * (1.0 - smoothstep(GAI_T_OUTRO - 0.14, GAI_T_OUTRO + 0.06, t));

    float bIntro = step(GAI_T_BASS1 - 0.2, t) * (1.0 - step(GAI_T_DROP1, t))
                 * gaiTierCycle((t - GAI_T_BASS1) / GAI_BAR);
    float bV2    = m.verse2 * gaiTierCycle((t - GAI_T_VERSE2) / GAI_BAR);
    float bOut   = m.outro * gaiTierCycle((t - GAI_T_OUTRO) / GAI_BAR) * 0.78;
    float bDrop  = m.drop * (0.82 + 0.18 * m.drop2) * (1.0 - 0.85 * m.blackout);
    m.bassTier = clamp((bIntro + bV2 + bOut + bDrop) * (1.0 - m.freeze), 0.0, 1.0);

    float rawKick = exp(-m.beatF * 5.2);
    float verseKick = step(GAI_T_BASS1, t) * (1.0 - m.drop) * (1.0 - m.outro) * (1.0 - m.freeze) * (0.32 + 0.25 * m.bassTier);
    float dropKick = m.drop * (1.0 - m.blackout) * (0.95 + 0.12 * m.drop2);
    m.kick = clamp(rawKick * (dropKick + verseKick) + m.comeback * 0.98, 0.0, 1.0);

    float sub2 = fract(m.beat * 2.0);
    float sub4 = fract(m.beat * 4.0);
    float syncop = exp(-sub2 * 4.2) * 0.82 + exp(-sub4 * 6.5) * 0.40 * step(0.75, m.barF);
    float synthActive = (1.0 - 0.45 * m.drop) * (1.0 - 0.85 * m.freeze);
    m.synth = clamp(syncop * synthActive, 0.0, 1.0);

    float d_d1 = smoothstep(-0.30, -0.02, t - GAI_T_DROP1) * (1.0 - smoothstep(0.0, 0.20, t - GAI_T_DROP1));
    float d_v2 = smoothstep(-0.42, -0.04, t - GAI_T_VERSE2) * (1.0 - smoothstep(0.0, 0.36, t - GAI_T_VERSE2));
    float d_d2 = smoothstep(-0.30, -0.02, t - GAI_T_DROP2) * (1.0 - smoothstep(0.0, 0.20, t - GAI_T_DROP2));
    float d_ou = smoothstep(-0.24, -0.02, t - GAI_T_OUTRO) * (1.0 - smoothstep(0.0, 0.42, t - GAI_T_OUTRO));
    m.transDip = 1.0 - 0.65 * clamp(d_d1 + d_v2 * 0.8 + d_d2 + d_ou * 0.7, 0.0, 1.0);

    float endFade = smoothstep(GAI_T_END - 3.5, GAI_T_END + 0.5, t);
    m.letterbox = clamp(m.blackout * 0.50 + m.freeze * 0.96 + m.outro * 0.26 + endFade * 0.36, 0.0, 1.0);
    return m;
}

// -----------------------------------------------------------------------------
//  最底层宇宙星空：深空斜向银河星云 + 三层视差繁星 + 十字星芒 + 偶发流星
// -----------------------------------------------------------------------------
vec3 gaiStarLayer(highp vec2 uv, float density, highp float t, float starSize, float crossAmt, float threshold) {
    highp vec2 gv = uv * density;
    highp vec2 id = floor(gv);
    vec2 f = fract(gv) - 0.5;
    vec2 rnd = gaiHash22(id);
    float rnd3 = gaiHash11(dot(id, vec2(12.9898, 78.233)));
    if (rnd3 < threshold) {
        return vec3(0.0);
    }
    vec2 pos = (rnd - 0.5) * 0.56;
    vec2 d = f - pos;
    float r = length(d);

    float normB = clamp((rnd3 - threshold) / max(1.0 - threshold, 1e-4), 0.0, 1.0);
    float bright = pow(normB, 2.2);
    float twinkle = 0.65 + 0.35 * sin(t * (1.8 + 3.2 * rnd.x) + rnd.y * GAI_TAU);

    vec3 coolStar = vec3(0.70, 0.86, 1.00);
    vec3 pureStar = vec3(1.00, 0.98, 0.94);
    vec3 warmStar = vec3(1.00, 0.84, 0.62);
    vec3 starCol = rnd.y < 0.45 ? mix(coolStar, pureStar, rnd.y / 0.45)
                                : mix(pureStar, warmStar, (rnd.y - 0.45) / 0.55);

    float core = exp(-r / max(starSize, 0.004)) * 1.15 + exp(-r / max(starSize * 2.8, 0.01)) * 0.24;
    float cellFade = smoothstep(0.46, 0.18, max(abs(d.x), abs(d.y)));

    float crossRay = 0.0;
    if (crossAmt > 0.0 && normB > 0.55) {
        float rayH = exp(-abs(d.y) / (starSize * 0.45)) * exp(-abs(d.x) / (starSize * 4.5));
        float rayV = exp(-abs(d.x) / (starSize * 0.45)) * exp(-abs(d.y) / (starSize * 4.5));
        crossRay = (rayH + rayV) * crossAmt * (normB - 0.55) * 2.2;
    }

    return starCol * (core + crossRay) * bright * twinkle * cellFade;
}

vec3 gaiCosmicBackdrop(vec2 p, highp vec2 world, GaiMusic m, float isRefl) {
    float power = (1.0 - 0.86 * m.blackout) * (1.0 - 0.88 * m.freeze);

    // 深邃宇宙蓝黑底幕
    vec3 col = mix(vec3(0.004, 0.006, 0.015), vec3(0.010, 0.014, 0.034), smoothstep(-0.55, 0.55, p.y));

    // 斜向银河星云带（带远景超慢视差与暗尘裂隙）
    vec2 galP = gaiRot(p + vec2(world.x * 0.008, world.y * 0.006), 0.42);
    float n1 = gaiFbm(galP * vec2(1.4, 2.2) + vec2(0.0, m.t * 0.006));
    float n2 = gaiFbm(galP * vec2(2.9, 3.8) + vec2(n1 * 1.4, -m.t * 0.004));
    float band = exp(-pow(abs(galP.y + (n1 - 0.5) * 0.34) * 2.2, 1.7));
    float dustLane = smoothstep(0.26, 0.68, gaiFbm(galP * vec2(3.6, 5.2) + 4.1));

    vec3 nebIndigo = vec3(0.11, 0.06, 0.28);
    vec3 nebTeal   = vec3(0.03, 0.19, 0.26);
    vec3 nebGold   = vec3(0.24, 0.14, 0.06);
    vec3 nebCol = mix(nebIndigo, nebTeal, smoothstep(0.24, 0.76, n2));
    nebCol = mix(nebCol, nebGold, smoothstep(0.58, 0.90, n1) * (0.48 + 0.38 * m.outro));
    nebCol = mix(nebCol, vec3(0.12, 0.05, 0.30), m.drop2 * 0.35);

    float nebPow = mix(0.32, 1.0, power) * (0.76 + 0.28 * m.bassTier + 0.18 * m.outro);
    float nebDensity = band * (0.50 + 0.50 * n2) * mix(0.54, 1.0, dustLane);
    col += nebCol * nebDensity * nebPow;

    // 三层视差群星（在黑场与急停天光时仍保留幽静星辉）
    float starPow = mix(0.42, 1.0, power) * (0.88 + 0.18 * m.outro);
    float farReflFade = mix(1.0, 0.45, isRefl);
    vec3 starsFar  = gaiStarLayer(p + world * 0.006 + vec2(m.t * 0.008, -m.t * 0.004), 28.0, m.t, 0.024, 0.0, 0.34) * 0.68 * farReflFade;
    vec3 starsMid  = gaiStarLayer(p + world * 0.015 + vec2(m.t * 0.014, -m.t * 0.007), 14.0, m.t, 0.032, 0.0, 0.52) * 1.00;
    vec3 starsNear = gaiStarLayer(p + world * 0.026 + vec2(m.t * 0.020, -m.t * 0.010),  6.5, m.t, 0.038, 0.65, 0.78) * 1.22;
    col += (starsFar + starsMid + starsNear) * starPow;

    // 确定性偶发流星（4.6 秒周期，偏向中上外围天幕）
    highp float mPeriod = 4.6;
    highp float mIdx = floor(m.t / mPeriod);
    float mf = fract(m.t / mPeriod);
    if (mf < 0.22 && isRefl < 0.5) {
        float prog = mf / 0.22;
        float side = gaiHash11(mIdx * 5.7) > 0.5 ? 1.0 : -1.0;
        vec2 startP = vec2(side * (0.28 + 0.34 * gaiHash11(mIdx * 3.1)), 0.24 + 0.20 * gaiHash11(mIdx * 7.3));
        vec2 dir = normalize(vec2(-side * 0.86, -0.48));
        vec2 head = startP + dir * (prog * 0.42);
        vec2 tail = startP + dir * max(prog * 0.42 - 0.14, 0.0);

        vec2 pa = p - tail;
        vec2 ba = head - tail;
        float baLenSq = max(dot(ba, ba), 1e-5);
        float h = clamp(dot(pa, ba) / baLenSq, 0.0, 1.0);
        float dMet = length(pa - ba * h);
        float fadeTime = sin(prog * GAI_PI);
        float metGlow = exp(-dMet * 320.0) * pow(h, 1.8) * fadeTime;
        col += vec3(0.75, 0.96, 1.00) * metGlow * 0.75 * starPow;
    }

    return col;
}

// -----------------------------------------------------------------------------
//  3D 宝石八面体：真实 3D 切面菲涅尔折射 + 锋利白热晶棱 + 钻石十字星芒
// -----------------------------------------------------------------------------
vec3 gaiProject3D(vec3 v, float rotY, float rotX, float scale, out vec3 world3D) {
    vec2 xz = gaiRot(v.xz, rotY);
    vec2 yz = gaiRot(vec2(v.y, xz.y), rotX);
    world3D = vec3(xz.x, yz.x, yz.y);
    float persp = 2.65 / (2.65 - world3D.z * 0.85);
    return vec3(world3D.xy * scale * persp, world3D.z);
}

vec3 gaiFacetShade(vec2 p, vec3 pa, vec3 pb, vec3 pc, vec3 wa, vec3 wb, vec3 wc, vec3 colA, vec3 colB, float glint, float energy) {
    vec3 n = normalize(cross(wb - wa, wc - wa));
    if (n.z <= 0.0) {
        return vec3(0.0);
    }
    float mask = gaiTriMask(p, pa.xy, pb.xy, pc.xy);
    if (mask <= 0.001) {
        return vec3(0.0);
    }
    vec3 lightDir = normalize(vec3(0.55 * cos(glint * GAI_TAU), 0.65, 0.72));
    vec3 rimDir   = normalize(vec3(-0.65, -0.35, 0.55));
    float diff = max(dot(n, lightDir), 0.0);
    float spec = pow(max(dot(reflect(-lightDir, n), vec3(0.0, 0.0, 1.0)), 0.0), 16.0);
    float fres = pow(1.0 - clamp(n.z, 0.0, 1.0), 2.2);
    float rimL = max(dot(n, rimDir), 0.0);

    vec3 glass = mix(colB * 0.12, colA * 0.20, diff)
               + colB * rimL * 0.14
               + mix(colA, vec3(1.0, 0.99, 0.96), 0.68) * spec * 0.72
               + mix(colB, vec3(0.95, 1.0, 1.0), 0.42) * fres * 0.28;
    return glass * mask * energy;
}

vec3 gaiDrawEdge3D(vec2 p, vec3 a, vec3 b, vec3 frontCol, vec3 backCol, float intensity) {
    float d = gaiSdSegment(p, a.xy, b.xy);
    float depth = clamp((a.z + b.z) * 0.36 + 0.52, 0.0, 1.0);
    vec3 edgeCol = mix(backCol, frontCol, depth);
    float weight = mix(0.32, 1.0, depth) * intensity;
    return gaiNeonLine(d, edgeCol, weight, mix(0.0020, 0.0034, depth));
}

vec3 gaiDiamondStar(vec2 p, vec2 pos, float size, vec3 tint, float power) {
    vec2 d = p - pos;
    float r = length(d);
    if (r > size * 3.5) {
        return vec3(0.0);
    }
    float core = exp(-r / (size * 0.14)) * 1.45 + exp(-r / (size * 0.55)) * 0.35;
    float hRay = exp(-abs(d.y) / (size * 0.045)) * exp(-abs(d.x) / (size * 1.25));
    float vRay = exp(-abs(d.x) / (size * 0.045)) * exp(-abs(d.y) / (size * 1.25));
    vec3 c = vec3(1.0, 0.99, 0.97) * (core + (hRay + vRay) * 0.75) + tint * (exp(-r / (size * 1.1)) * 0.45 + (hRay + vRay) * 0.55);
    return c * power;
}

vec3 gaiCrystalOctahedron(vec2 p, float rotY, float rotX, float scale, float glintPhase, vec3 colA, vec3 colB, float energy) {
    vec3 wTop, wBot, w0, w1, w2, w3;
    vec3 vTop = gaiProject3D(vec3(0.0,  1.28, 0.0), rotY, rotX, scale, wTop);
    vec3 vBot = gaiProject3D(vec3(0.0, -1.28, 0.0), rotY, rotX, scale, wBot);
    vec3 v0   = gaiProject3D(vec3( 1.0, 0.0,  0.0), rotY, rotX, scale, w0);
    vec3 v1   = gaiProject3D(vec3( 0.0, 0.0,  1.0), rotY, rotX, scale, w1);
    vec3 v2   = gaiProject3D(vec3(-1.0, 0.0,  0.0), rotY, rotX, scale, w2);
    vec3 v3   = gaiProject3D(vec3( 0.0, 0.0, -1.0), rotY, rotX, scale, w3);

    vec3 outCol = vec3(0.0);
    outCol += gaiFacetShade(p, vTop, v0, v1, wTop, w0, w1, colA, colB, glintPhase, energy);
    outCol += gaiFacetShade(p, vTop, v1, v2, wTop, w1, w2, colA, colB, glintPhase, energy);
    outCol += gaiFacetShade(p, vTop, v2, v3, wTop, w2, w3, colA, colB, glintPhase, energy);
    outCol += gaiFacetShade(p, vTop, v3, v0, wTop, w3, w0, colA, colB, glintPhase, energy);
    outCol += gaiFacetShade(p, vBot, v1, v0, wBot, w1, w0, colA, colB, glintPhase, energy);
    outCol += gaiFacetShade(p, vBot, v2, v1, wBot, w2, w1, colA, colB, glintPhase, energy);
    outCol += gaiFacetShade(p, vBot, v3, v2, wBot, w3, w2, colA, colB, glintPhase, energy);
    outCol += gaiFacetShade(p, vBot, v0, v3, wBot, w0, w3, colA, colB, glintPhase, energy);

    outCol += gaiDrawEdge3D(p, v0, v1, colA, colB, energy);
    outCol += gaiDrawEdge3D(p, v1, v2, colA, colB, energy);
    outCol += gaiDrawEdge3D(p, v2, v3, colA, colB, energy);
    outCol += gaiDrawEdge3D(p, v3, v0, colA, colB, energy);
    outCol += gaiDrawEdge3D(p, vTop, v0, colA, colB, energy);
    outCol += gaiDrawEdge3D(p, vTop, v1, colA, colB, energy);
    outCol += gaiDrawEdge3D(p, vTop, v2, colA, colB, energy);
    outCol += gaiDrawEdge3D(p, vTop, v3, colA, colB, energy);
    outCol += gaiDrawEdge3D(p, vBot, v0, colA, colB, energy);
    outCol += gaiDrawEdge3D(p, vBot, v1, colA, colB, energy);
    outCol += gaiDrawEdge3D(p, vBot, v2, colA, colB, energy);
    outCol += gaiDrawEdge3D(p, vBot, v3, colA, colB, energy);

    outCol += gaiDiamondStar(p, vTop.xy, 0.036 * (0.8 + 0.35 * energy), colA, 0.72 * energy);
    outCol += gaiDiamondStar(p, vBot.xy, 0.036 * (0.8 + 0.35 * energy), colB, 0.72 * energy);
    return outCol;
}

// -----------------------------------------------------------------------------
//  3D 透视棱镜拱廊隧道（精确单调积分流速，绝不倒流跳变）
// -----------------------------------------------------------------------------
highp float gaiTunnelFlow(highp float t) {
    highp float base = t * 0.14;
    highp float d1 = clamp(t - GAI_T_DROP1, 0.0, GAI_T_VERSE2 - GAI_T_DROP1) * 0.09;
    highp float d2 = clamp(t - GAI_T_DROP2, 0.0, GAI_T_FREEZE - GAI_T_DROP2) * 0.11;
    highp float fz = clamp(t - GAI_T_FREEZE, 0.0, GAI_T_OUTRO - GAI_T_FREEZE) * 0.115;
    return base + d1 + d2 - fz;
}

vec3 gaiPrismTunnel(vec2 p, GaiMusic m, vec3 aqua, vec3 gold, vec3 royal, float power) {
    vec3 acc = vec3(0.0);
    highp float flow = gaiTunnelFlow(m.t);
    float beatWave = fract(m.beat * 0.5);

    for (int i = 0; i < 5; ++i) {
        float fi = float(i);
        float z = fract(fi * 0.2 - flow);
        float sc = 0.22 / (z + 0.17);

        vec2 sway = vec2(sin(m.t * 0.42 + z * 2.1), cos(m.t * 0.35 + z * 1.7)) * 0.018 * (1.0 - 0.8 * m.freeze);
        float rot = 0.055 * sin(m.t * 0.28 + z * 1.5) + 0.045 * m.drop * sin(m.bar * GAI_PI * 0.5);
        vec2 q = gaiRot(p - sway, rot) * vec2(0.84, 1.0);

        float sd = gaiSdOctagon(q, sc);
        float d = abs(sd);

        float fade = smoothstep(0.03, 0.28, z) * smoothstep(1.0, 0.42, z);
        float wave = exp(-abs(z - beatWave) * 7.5) * (0.35 * m.bassTier + 0.65 * m.drop);

        vec3 ringCol = mix(royal, aqua, smoothstep(0.15, 0.65, z));
        ringCol = mix(ringCol, gold, 0.26 * m.drop + 0.42 * wave);

        float amp = (0.14 + 0.13 * m.bassTier + 0.22 * wave + 0.10 * m.kick * m.drop) * fade * power;
        float coreLine = smoothstep(0.0030, 0.0005, d);
        float innerGlow = exp(-max(-sd, 0.0) * 32.0) * step(sd, 0.015) * 0.13;
        float outerHalo = exp(-d * 60.0) * 0.20;

        acc += mix(ringCol, vec3(1.0, 0.99, 0.97), 0.52) * coreLine * amp;
        acc += ringCol * (innerGlow + outerHalo) * amp;
    }

    return acc;
}

// -----------------------------------------------------------------------------
//  极淡世界空间六边形晶格视差暗纹（完全避开中央读谱区）
// -----------------------------------------------------------------------------
vec3 gaiWorldLattice(highp vec2 world, vec2 p, GaiMusic m, vec3 aqua, vec3 royal, float power) {
    highp vec2 wp = world * 0.24;
    const vec2 s = vec2(1.0, 1.7320508);
    highp vec2 a = mod(wp, s) - s * 0.5;
    highp vec2 b = mod(wp - s * 0.5, s) - s * 0.5;
    vec2 gv = dot(a, a) < dot(b, b) ? a : b;

    float hexD = 0.5 - max(abs(gv.x) * 0.8660254 + abs(gv.y) * 0.5, abs(gv.y));
    float line = smoothstep(0.026, 0.002, abs(hexD));
    float outerMask = smoothstep(0.24, 0.78, length(p * vec2(0.85, 1.0)));

    vec3 latCol = mix(royal, aqua, 0.5 + 0.35 * sin(m.t * 0.4));
    float intensity = (0.042 + 0.036 * m.bassTier + 0.032 * m.synth) * outerMask * power;
    return latCol * line * intensity;
}

// -----------------------------------------------------------------------------
//  《棱镜折射殿堂》核心空间场景
// -----------------------------------------------------------------------------
vec3 gaiCathedralScene(vec2 p, highp vec2 world, GaiMusic m, float isRefl) {
    float power = (1.0 - 0.86 * m.blackout) * (1.0 - 0.88 * m.freeze);
    float groove = clamp(0.42 + 0.45 * m.bassTier + 0.25 * m.synth + 0.35 * m.drop, 0.0, 1.35);

    vec3 gold  = vec3(1.00, 0.72, 0.14);
    vec3 aqua  = vec3(0.00, 1.00, 0.92);
    vec3 royal = vec3(0.30, 0.22, 1.00);

    // 1. 最底层：深空宇宙星空（斜向银河星云 + 三层视差群星 + 十字亮星 + 偶发流星）
    vec3 col = gaiCosmicBackdrop(p, world, m, isRefl);

    // 2. 圣殿柔光极光晕（克制强度，让宇宙星空清澈透出）与 1 条远景星穹柔弧
    float domeGlow = exp(-length(vec2(p.x * 0.78, p.y - 0.46)) * 2.3);
    float wideNebula = exp(-length(vec2(p.x * 0.48, p.y - 0.15)) * 1.65) * 0.38;
    col += mix(vec3(0.012, 0.105, 0.145), vec3(0.075, 0.035, 0.185), m.drop2) * (domeGlow + wideNebula) * (0.28 + 0.34 * m.bassTier) * power;

    {
        float arcDist = abs(length(p - vec2(0.0, -0.35)) - 0.96);
        float arcMask = smoothstep(-0.10, 0.32, p.y);
        col += mix(royal, aqua, 0.55) * exp(-arcDist * 85.0) * arcMask * (0.10 + 0.08 * m.bassTier) * power;
    }

    // 3. 柔化丝绸水光焦散波纹
    {
        vec2 cp = p * 4.4 + vec2(world.x * 0.038, world.y * 0.028);
        float c1 = sin(cp.x * 1.40 + m.t * 0.52 + sin(cp.y * 1.95 - m.t * 0.38));
        float c2 = cos(cp.y * 2.10 - m.t * 0.45 + cos(cp.x * 1.65 + m.t * 0.58));
        float filament = pow(max(0.0, 1.0 - abs(c1 + c2) * 0.70), 5.5);
        float caustMask = smoothstep(0.82, 0.12, length(p * vec2(0.86, 1.08)));
        vec3 cCol = mix(aqua, gold, 0.25 + 0.22 * sin(m.t * 0.50));
        col += cCol * filament * caustMask * (0.08 + 0.10 * m.synth + 0.07 * m.bassTier) * power;
    }

    // 4. 世界空间六边形晶格视差暗纹（外围微显，中区留白）
    col += gaiWorldLattice(world, p, m, aqua, royal, power);

    // 5. 5 层 3D 透视棱镜拱廊隧道
    col += gaiPrismTunnel(p, m, aqua, gold, royal, power);

    // 6. 精致化左右对称切角琉璃翼框（外移留出中心阅读区，薄透底+细双线）
    float stepPhase = float(gaiStepSpring(m.bar));
    float gateVis = 1.0 - m.outro * 0.72;
    if (gateVis > 0.02) {
        float gateOpen = clamp(0.18 + 0.44 * m.bassTier + 0.42 * m.drop, 0.0, 1.0) * (1.0 - 0.85 * m.blackout);
        float gateAngle = mix(0.08, 0.42, gateOpen) + 0.10 * sin(stepPhase * GAI_PI * 0.5);
        vec2 symP = vec2(abs(p.x), p.y);
        vec2 pivot = vec2(0.76, 0.0);
        vec2 gp = gaiRot(symP - pivot, gateAngle) + pivot;

        vec2 gLocal = gp - vec2(0.60, 0.0);
        float dGateOut = gaiSdChamferBox(gLocal, vec2(0.115, 0.340), 0.036);
        float dGateIn  = gaiSdChamferBox(gLocal, vec2(0.092, 0.312), 0.028);
        float gateFill = smoothstep(0.005, -0.005, dGateOut);

        col = mix(col, vec3(0.006, 0.010, 0.022), gateFill * 0.30 * gateVis);

        vec3 gateCol = mix(gold, aqua, m.drop2 * 0.42);
        float gateAmp = (0.32 + 0.22 * m.bassTier + 0.24 * m.kick + 0.12 * m.synth) * power * gateVis;
        col += gaiNeonLine(abs(dGateOut), gateCol, gateAmp, 0.0024);
        col += gaiNeonLine(abs(dGateIn), mix(gateCol, aqua, 0.40), gateAmp * 0.46, 0.0017);

        vec2 cornerD = abs(gLocal) - vec2(0.115, 0.340);
        col += gaiDiamondStar(cornerD, vec2(0.0), 0.011, gateCol, 0.18 * gateAmp);
    }

    // 7. 中央 3D 晶体八面体、六边形环与波纹
    float dropRestrain = mix(1.0, 0.72, m.drop);
    float prismEnergy = (0.60 + 0.30 * m.bassTier + 0.34 * m.kick + 0.20 * m.synth) * power * dropRestrain;
    float octScale = mix(0.200, 0.244 + 0.022 * m.kick, m.drop) * (1.0 - 0.36 * m.outro);
    float rotY = m.t * 0.58 + stepPhase * 0.785398 * m.drop;
    float rotX = 0.28 + 0.16 * sin(m.t * 0.42) + 0.12 * m.drop2;
    float glint = fract(m.beat * (0.5 + 0.5 * m.drop));

    if (prismEnergy > 0.02) {
        vec3 mainFront = mix(gold, vec3(1.0, 0.96, 0.84), 0.14 + 0.14 * m.kick);
        vec3 mainBack  = mix(aqua, royal, m.drop2 * 0.32);
        col += gaiCrystalOctahedron(p, rotY, rotX, octScale, glint, mainFront, mainBack, prismEnergy);

        if (m.drop2 > 0.02) {
            col += gaiCrystalOctahedron(
                p, -rotY * 1.45 + 0.7854, -rotX * 0.85,
                octScale * 0.55, fract(glint + 0.5),
                aqua, gold, prismEnergy * m.drop2 * 0.72
            );
        }

        float hexVis = clamp(0.25 + 0.75 * m.bassTier + 0.65 * m.drop, 0.0, 1.0) * (1.0 - 0.55 * m.outro);
        if (hexVis > 0.02) {
            float hexRot = -m.t * 0.22 - stepPhase * 0.5236 * m.drop;
            float dHex1 = abs(gaiSdHex(gaiRot(p, hexRot), octScale * 1.60));
            float dHex2 = abs(gaiSdHex(gaiRot(p, -hexRot * 0.7 + 0.5236), octScale * 1.88));
            vec3 hexCol = mix(aqua, gold, 0.38 + 0.35 * sin(m.beat * 0.7854));
            col += gaiNeonLine(dHex1, hexCol, hexVis * prismEnergy * 0.66, 0.0026);
            if (m.drop + m.highLayer > 0.02) {
                col += gaiNeonLine(dHex2, mix(gold, aqua, 0.4), (m.drop + 0.5 * m.highLayer) * prismEnergy * 0.44, 0.0020);
            }
        }

        if (m.drop > 0.02) {
            float pulseR = mix(0.16, 0.86, pow(m.beatF, 0.68));
            float pulseFade = (1.0 - m.beatF) * (1.0 - m.beatF);
            float dWave = abs(gaiSdHex(gaiRot(p, stepPhase * 0.5236), pulseR));
            col += gaiNeonLine(dWave, mix(aqua, gold, m.drop2 * 0.5), pulseFade * m.drop * power * 0.66, 0.0024);
        }
    }

    // 8. 高潮交叉折射光刃
    float bladeVis = (0.14 * m.bassTier + 0.84 * m.drop + 0.28 * m.highLayer) * power * (1.0 - m.outro * 0.75);
    if (bladeVis > 0.02) {
        float tilt = 0.56 + 0.38 * sin(floor(m.bar * 0.25) * 1.9 + m.drop2 * 0.9);
        vec2 bp1 = gaiRot(p, tilt + 0.10 * sin(m.beat * 0.7854));
        vec2 bp2 = gaiRot(p, -tilt - 0.10 * cos(m.beat * 0.7854));

        float centerGuard = smoothstep(0.08, 0.36, length(p)) * 0.76 + 0.24;
        float amp1 = (0.36 + 0.48 * m.kick) * bladeVis * 0.64 * centerGuard;
        float amp2 = (0.32 + 0.44 * m.kick) * bladeVis * 0.60 * centerGuard;
        col += gaiNeonLine(abs(bp1.x), aqua, amp1, 0.0026);
        col += gaiNeonLine(abs(bp2.x), gold, amp2, 0.0024);
        col += royal * exp(-abs(bp1.x + 0.0065) * 180.0) * amp1 * 0.60;
        col += gold  * exp(-abs(bp1.x - 0.0065) * 180.0) * amp1 * 0.36;
    }

    // 9. 特殊过场：Blackout 黑曜石棱镜、Comeback 星芒、Freeze 天光
    if (m.blackout > 0.01) {
        vec2 gp = gaiRot(p, 0.7854);
        float gd = gaiSdBox(gp, vec2(0.095));
        float blackGem = smoothstep(0.010, -0.006, gd);
        col = mix(col, vec3(0.003, 0.004, 0.009), blackGem * m.blackout);
        col += gaiNeonLine(abs(gd), gold, m.blackout * 1.05, 0.0035);
    }
    if (m.comeback > 0.01) {
        float starRays = pow(abs(cos(atan(p.y, p.x) * 6.0)), 14.0) * exp(-length(p) * 2.5);
        col += mix(aqua, vec3(1.0, 0.92, 0.70), 0.55) * starRays * m.comeback * 1.35;
        col += gaiDiamondStar(p, vec2(0.0), 0.14, gold, m.comeback * 1.1);
    }
    if (m.freeze > 0.01) {
        float shaftCore = smoothstep(0.008, 0.0, abs(p.x)) * 0.95 + exp(-abs(p.x) * 70.0) * 0.65 + exp(-abs(p.x) * 20.0) * 0.18;
        float shaftFade = smoothstep(-0.55, 0.45, p.y);
        col += mix(vec3(0.45, 0.96, 1.0), vec3(1.0), 0.42) * shaftCore * shaftFade * m.freeze * 0.85;
    }

    // 10. 前景上升金青微尘（收敛常规密度，与底层静谧星空区分开）
    float dustAmt = (0.14 + 0.48 * m.highLayer + 0.65 * m.outro + 0.35 * m.freeze) * (1.0 - 0.70 * isRefl);
    highp vec2 dGrid = p * 11.5 + vec2(0.0, -m.t * (0.52 + 0.38 * m.drop));
    vec2 dr = gaiHash22(floor(dGrid));
    float dDist = length(fract(dGrid) - 0.5 - (dr - 0.5) * 0.65);
    float dSpark = exp(-dDist * 34.0) * step(0.68, dr.x);
    vec3 sparkCol = mix(gold, aqua, dr.y);
    col += mix(sparkCol, vec3(1.0), 0.45 * dSpark) * dSpark * dustAmt * (0.65 + 0.30 * groove);

    return col;
}

// -----------------------------------------------------------------------------
//  高反差霓虹发光色调映射（护纯黑底 + 放开极细白热高光至 0.98）
// -----------------------------------------------------------------------------
vec3 gaiVibrantToneMap(vec3 col) {
    col = max(col, 0.0);
    vec3 mapped = (col * (2.51 * col + 0.03)) / (col * (2.43 * col + 0.59) + 0.14);
    float luma = dot(mapped, vec3(0.2126, 0.7152, 0.0722));
    mapped = mix(vec3(luma), mapped, 1.12);
    return clamp(mapped, 0.0, 0.98);
}

// =============================================================================
//  主入口函数
// =============================================================================
vec3 drawBackground_get_after_it(vec2 uv, highp vec2 world, highp float songTime) {
    vec2 p = vec2((uv.x - 0.5) * 1.5, 0.5 - uv.y);
    GaiMusic m = gaiEvalMusic(songTime);

    float waterVis = clamp(m.verse2 + m.outro * 0.78, 0.0, 1.0);
    float waterLine = songTime < GAI_T_WATER_SURFACE_CUT ? -0.14 : -0.085;
    vec3 color;
    if (waterVis > 0.02 && p.y < waterLine) {
        float depth = waterLine - p.y;
        float wave = sin(depth * 55.0 - m.t * 3.2 + sin(p.x * 8.0) * 0.9);
        float rip = wave * 0.0055 * (0.4 + 0.6 * m.bassTier);
        vec2 reflP = vec2(p.x + rip, waterLine + depth);

        vec3 reflCol = gaiCathedralScene(reflP, world, m, 1.0) * vec3(0.74, 0.89, 0.98) * exp(-depth * 1.75);
        float fresnel = pow(max(wave, 0.0), 8.0) * exp(-depth * 4.2) * (0.14 + 0.16 * m.synth);
        vec3 mist = vec3(0.00, 0.92, 0.90) * exp(-depth * 24.0) * 0.065;
        vec3 surfLine = gaiNeonLine(depth, vec3(0.15, 0.96, 0.94), 0.24 + 0.20 * m.synth, 0.0012);
        vec3 waterCol = vec3(0.003, 0.005, 0.012) + reflCol
                      + vec3(0.32, 0.96, 0.94) * fresnel + mist + surfLine;

        color = mix(gaiCathedralScene(p, world, m, 0.0), waterCol, waterVis);
    } else {
        color = gaiCathedralScene(p, world, m, 0.0);
    }

    color *= m.transDip;
    color = gaiVibrantToneMap(color);

    float rScreen = length(p * vec2(0.88, 1.0));
    color *= 1.0 - smoothstep(0.55, 1.12, rScreen) * 0.24;

    float barH = 0.082 * m.letterbox;
    if (barH > 0.002) {
        float edgeDist = min(uv.y, 1.0 - uv.y);
        float mask = smoothstep(barH, barH + 0.008, edgeDist);
        vec3 rim = gaiNeonLine(abs(edgeDist - barH), vec3(0.10, 0.98, 0.94), m.letterbox * 0.72, 0.0020);
        color = color * mask + rim;
    }

    return clamp(color, 0.0, 0.98);
}
