/* =========================================================
   红与蓝之舞 · 界面重设计预览脚本（设计评审用，不对应游戏代码）
   画面按 768×512 参考坐标搭建；动画只使用位移、缩放、透明度、
   着色与帧切换，便于改写为现有粒子图元（ParticleSurface）。
   ========================================================= */
'use strict';

/* ---------- 常量与全局状态 ---------- */
const W = 768, H = 512;
const PI = Math.PI, TAU = PI * 2, HALF = PI / 2;
const BEAT = 60 / 130;                       // 校准节拍，对应 calibration.DESKTOP_BPM
const ENTRY = [0.885, 0.04, 0.972, 0.17];    // 设置入口，沿用 settings.ENTRY
const COMPACT_BUTTON_H = 40;
const EASE = 'cubic-bezier(.45,0,.55,1)';
const OUT = 'cubic-bezier(.22,1,.36,1)';

const G = {
  screen: 'pause', state: '', input: 'pc', rate: 1, hits: false, k: 1,
  t: 0, tasks: [], tickers: new Set(), scene: [], keyHandler: null,
};

/* ---------- 预览时钟：所有延时都按速度倍率缩放 ---------- */
function after(sec, fn) { const task = { at: G.t + sec, fn }; G.tasks.push(task); return task; }
function cancel(task) { const i = G.tasks.indexOf(task); if (i >= 0) G.tasks.splice(i, 1); }
function onTick(fn) { G.tickers.add(fn); G.scene.push(() => G.tickers.delete(fn)); return fn; }
function clearScene() { G.tasks.length = 0; G.scene.forEach(f => f()); G.scene = []; G.keyHandler = null; }

let lastNow = performance.now();
function frameStep(dt) {
  G.t += dt;
  for (let i = 0; i < G.tasks.length;) {
    const task = G.tasks[i];
    if (task.at <= G.t) { G.tasks.splice(i, 1); try { task.fn(); } catch (e) { console.error(e); } } else i++;
  }
  G.tickers.forEach(fn => { try { fn(G.t, dt); } catch (e) { console.error(e); } });
}
function loop(now) {
  const dt = Math.min(0.05, (now - lastNow) / 1000) * G.rate;
  lastNow = now;
  frameStep(dt);
  for (const a of document.getAnimations()) if (a.playbackRate !== G.rate) a.playbackRate = G.rate;
  requestAnimationFrame(loop);
}
/** 检查用：页面在后台没有逐帧回调时，手动推进预览时钟和全部 CSS 动画（单位：秒）。 */
window.__advance = (sec, fps = 30) => {
  const n = Math.max(1, Math.ceil(sec * fps)), dt = sec / n;
  for (let i = 0; i < n; i++) {
    frameStep(dt);
    for (const a of document.getAnimations()) a.currentTime = (a.currentTime || 0) + dt * 1000 * G.rate;
  }
};

/* ---------- 工具 ---------- */
const $ = (s, r = document) => r.querySelector(s);
const $$ = (s, r = document) => Array.from(r.querySelectorAll(s));
function el(html) { const t = document.createElement('template'); t.innerHTML = html.trim(); return t.content.firstElementChild; }
const f1 = n => (Math.round(n * 10) / 10).toString();
/** u,v 矩形转为参考像素样式。 */
function box(b) { return `left:${f1(b[0] * W)}px;top:${f1(b[1] * H)}px;width:${f1((b[2] - b[0]) * W)}px;height:${f1((b[3] - b[1]) * H)}px`; }
/** 像素矩形换算为 u,v 矩形。 */
function uv(x, y, w, h) { return [x / W, y / H, (x + w) / W, (y + h) / H]; }
function centered(x, y, w, h) { return [x - w / 2, y - h / 2, x + w / 2, y + h / 2]; }
const clamp01 = v => Math.max(0, Math.min(1, v));
const smooth = v => { const t = clamp01(v); return t * t * (3 - 2 * t); };
const easeOut = v => 1 - Math.pow(1 - clamp01(v), 3);
function restart(node, cls) { node.classList.remove(cls); void node.offsetWidth; node.classList.add(cls); }
function mixColor(t) {
  const a = t < .5 ? [255, 59, 77] : [173, 41, 250], b = t < .5 ? [173, 41, 250] : [61, 173, 255];
  const k = t < .5 ? t * 2 : (t - .5) * 2;
  return `rgb(${a.map((v, i) => Math.round(v + (b[i] - v) * k)).join(',')})`;
}

/* ---------- 像素图标（16×16 为主，游戏内按 3 倍绘制） ---------- */
const PAL = { '#': 'var(--ink)', a: 'var(--accent)', r: 'var(--red)', b: 'var(--blue)', o: 'var(--dim)',
  m: 'var(--muted)', w: '#ffffff', v: 'var(--violet)', t: 'var(--teal)' };
function pix(rows, cls = '') {
  const h = rows.length, w = rows[0].length;
  let out = '';
  for (let y = 0; y < h; y++) {
    const row = rows[y];
    for (let x = 0; x < w;) {
      const c = row[x];
      if (!PAL[c]) { x++; continue; }
      let x2 = x + 1;
      while (x2 < w && row[x2] === c) x2++;
      out += `<rect x="${x}" y="${y}" width="${x2 - x}" height="1" style="fill:${PAL[c]}"/>`;
      x = x2;
    }
  }
  return `<svg class="pix ${cls}" viewBox="0 0 ${w} ${h}" shape-rendering="crispEdges" aria-hidden="true">${out}</svg>`;
}
function grid(n, m = n) {
  const g = Array.from({ length: m }, () => Array(n).fill('.'));
  const api = {
    set(x, y, c) { if (x >= 0 && y >= 0 && x < n && y < m) g[y][x] = c; return api; },
    pts(list, c) { list.forEach(([x, y]) => api.set(x, y, c)); return api; },
    disc(cx, cy, r, c) {
      for (let y = 0; y < m; y++) for (let x = 0; x < n; x++) if (Math.hypot(x + .5 - cx, y + .5 - cy) <= r) g[y][x] = c;
      return api;
    },
    ring(cx, cy, r, w, c) {
      for (let y = 0; y < m; y++) for (let x = 0; x < n; x++) if (Math.abs(Math.hypot(x + .5 - cx, y + .5 - cy) - r) <= w / 2) g[y][x] = c;
      return api;
    },
    rows() { return g.map(r => r.join('')); },
  };
  return api;
}
/** 8 齿齿轮，rot 为旋转弧度；转 45° 与首帧重合。 */
function gearRows(n, rot) {
  const g = grid(n), c = n / 2;
  for (let y = 0; y < n; y++) for (let x = 0; x < n; x++) {
    const dx = x + .5 - c, dy = y + .5 - c, r = Math.hypot(dx, dy);
    const tooth = Math.cos(8 * (Math.atan2(dy, dx) - rot)) > 0.1;
    if (r < n * 0.16) continue;
    if (r <= n * 0.33 || (r <= n * 0.48 && tooth)) g.set(x, y, '#');
  }
  return g.rows();
}
const GEAR_FRAMES = 6;
function gearFrames(n = 16) {
  let s = '';
  for (let i = 0; i < GEAR_FRAMES; i++) s += `<div class="fr${i ? '' : ' on'}">${pix(gearRows(n, i * (PI / 4) / GEAR_FRAMES))}</div>`;
  return `<div class="frames">${s}</div>`;
}
function autoRows() {
  return grid(16).ring(8, 8, 6.4, 1.15, 'o').disc(3.6, 3.8, 2.15, 'r').set(3, 3, 'w')
    .disc(12.4, 12.2, 2.15, 'b').set(12, 11, 'w')
    .pts([[6, 5], [6, 6], [6, 7], [6, 8], [6, 9], [6, 10], [7, 6], [7, 7], [7, 8], [7, 9], [8, 6], [8, 7], [8, 8], [8, 9],
      [9, 7], [9, 8], [10, 7], [10, 8]], '#').rows();
}
function versusRows() {
  return grid(16).disc(4.2, 11, 3.3, 'r').set(3, 9, 'w').disc(11.8, 11, 3.3, 'b').set(10, 9, 'w')
    .pts([[9, 0], [10, 0], [8, 1], [9, 1], [7, 2], [8, 2], [6, 3], [7, 3], [8, 3], [9, 3], [10, 3], [8, 4], [9, 4],
      [7, 5], [8, 5], [7, 6]], '#').rows();
}
function emptyRows() {
  const g = grid(16).ring(8, 8, 6.4, 1.15, 'o').disc(8, 8, 1.6, 'o');
  [[2, 7], [2, 8], [13, 7], [13, 8]].forEach(([x, y]) => g.set(x, y, '.'));
  return g.rows();
}
const ICONS = {
  back: [
    '................', '.....#..........', '....##..........', '...###..........',
    '..###########...', '..############..', '...###......###.', '....##.......##.',
    '.....#.......##.', '.............##.', '.............##.', '............###.',
    '....##########..', '....#########...', '................', '................'],
  exit: [
    '................', '.aaaaaaa........', '.a.....a........', '.a.....a........',
    '.a.....a..#.....', '.a.....a..##....', '.a........###...', '.a..##########..',
    '.a..##########..', '.a........###...', '.a.....a..##....', '.a.....a..#.....',
    '.a.....a........', '.a.....a........', '.aaaaaaa........', '................'],
  restart: [
    '................', '................', '.rr.............', '.rr....###......',
    '.rr...####......', '.rr..#####......', '.rr.######......', '.rr#######......',
    '.rr#######......', '.rr.######......', '.rr..#####......', '.rr...####......',
    '.rr....###......', '.rr.............', '................', '................',
  ],
  checkpoint: [
    '................', '................', '.....oooooo.....', '....o......o....',
    '...o...tt...o...', '...o..tttt..o...', '...o.tttttt.o...', '...otttttttto...',
    '...otttttttto...', '...o.tttttt.o...', '...o..tttt..o...', '...o...tt...o...',
    '....o......o....', '.....oooooo.....', '................', '................',
  ],
  chevL: ['....##', '...##.', '..##..', '.##...', '##....', '##....', '.##...', '..##..', '...##.', '....##'],
  chevR: ['##....', '.##...', '..##..', '...##.', '....##', '....##', '...##.', '..##..', '.##...', '##....'],
  lock: ['...####...', '..#....#..', '.#......#.', '.#......#.', '##########', '##########', '####..####',
    '####..####', '#####.####', '##########', '##########'],
  close: ['##........##', '###......###', '.###....###.', '..###..###..', '...######...', '....####....',
    '....####....', '...######...', '..###..###..', '.###....###.', '###......###', '##........##'],
  flag: ['#.........', '#tttttt...', '#ttttttt..', '#tttttt...', '#ttttt....', '#.........', '#.........',
    '#.........', '#.........', '#.........', '##........', '###.......'],
};
function iconFor(name) {
  if (name === 'gear') return gearFrames(16);
  if (name === 'auto') return pix(autoRows());
  if (name === 'versus') return pix(versusRows());
  return pix(ICONS[name]);
}

/* ---------- 星空背景（对应标题图的深蓝星空） ---------- */
const Sky = {
  init() {
    const cv = $('#sky');
    const dpr = Math.min(2, window.devicePixelRatio || 1) * 1.5;
    cv.width = W * dpr; cv.height = H * dpr;
    this.ctx = cv.getContext('2d');
    this.ctx.scale(dpr, dpr);
    let seed = 11;
    const rnd = () => (seed = (seed * 16807) % 2147483647) / 2147483647;
    this.stars = Array.from({ length: 150 }, () => ({
      x: rnd() * W, y: rnd() * H, s: rnd() < .14 ? 2 : 1, a: .2 + rnd() * .55, p: rnd() * TAU, f: .5 + rnd() * 1.8,
      c: rnd() < .12 ? '#ffb3ba' : rnd() < .2 ? '#b8e0ff' : '#e9ecff',
    }));
    const bg = document.createElement('canvas');
    bg.width = W; bg.height = H;
    const g = bg.getContext('2d');
    g.fillStyle = '#080a12'; g.fillRect(0, 0, W, H);
    let gr = g.createRadialGradient(W * .5, H * .48, 20, W * .5, H * .5, W * .62);
    gr.addColorStop(0, 'rgba(36,40,72,.9)'); gr.addColorStop(1, 'rgba(8,10,18,0)');
    g.fillStyle = gr; g.fillRect(0, 0, W, H);
    gr = g.createRadialGradient(0, H, 10, 0, H, W * .55);
    gr.addColorStop(0, 'rgba(255,59,77,.12)'); gr.addColorStop(1, 'rgba(255,59,77,0)');
    g.fillStyle = gr; g.fillRect(0, 0, W, H);
    gr = g.createRadialGradient(W, 0, 10, W, 0, W * .55);
    gr.addColorStop(0, 'rgba(61,173,255,.13)'); gr.addColorStop(1, 'rgba(61,173,255,0)');
    g.fillStyle = gr; g.fillRect(0, 0, W, H);
    this.bg = bg;
    G.tickers.add(t => this.draw(t));
  },
  draw(t) {
    this.n = (this.n || 0) + 1;
    if (this.n % 2) return;
    const g = this.ctx;
    g.drawImage(this.bg, 0, 0);
    for (const s of this.stars) {
      g.globalAlpha = s.a * (.55 + .45 * Math.sin(t * s.f + s.p));
      g.fillStyle = s.c;
      g.fillRect(s.x, s.y, s.s, s.s);
    }
    g.globalAlpha = 1;
  },
};

/* ---------- 棋盘：沿闭合轨道交替公转的红蓝双球（背景语境） ---------- */
const LOOP_TILES = (() => {
  const t = [];
  for (let x = 0; x <= 7; x++) t.push([x, 0]);
  t.push([7, 1]);
  for (let x = 7; x >= 0; x--) t.push([x, 2]);
  t.push([0, 1]);
  return t;
})();
class Board {
  constructor(parent, { cx = 384, cy = 292, pitch = 57, mode = 'play', pivot = 3, progress = .6, beat = .42 } = {}) {
    this.root = el('<div class="board"></div>');
    parent.appendChild(this.root);
    this.pitch = pitch; this.mode = mode; this.beat = beat;
    const ox = cx - 3.5 * pitch, oy = cy - pitch;
    this.P = LOOP_TILES.map(([gx, gy]) => [ox + gx * pitch, oy + gy * pitch]);
    this.tiles = this.P.map(([x, y]) => {
      const d = el(`<div class="tile" style="left:${x}px;top:${y}px"></div>`);
      this.root.appendChild(d);
      return d;
    });
    this.trails = Array.from({ length: 5 }, () => { const d = el('<div class="trail"></div>'); this.root.appendChild(d); return d; });
    this.planets = [el('<div class="planet red"></div>'), el('<div class="planet blue"></div>')];
    this.planets.forEach(p => this.root.appendChild(p));
    this.k = pivot; this.pivot = 0; this.s = 0;
    this.setup();
    this.s = Math.min(progress, this.delta * .99);
    this.place();
  }
  idx(i) { const n = this.P.length; return ((i % n) + n) % n; }
  setup() {
    const [px, py] = this.P[this.k], prev = this.P[this.idx(this.k - 1)], next = this.P[this.idx(this.k + 1)];
    this.a0 = Math.atan2(prev[1] - py, prev[0] - px);
    let d = ((Math.atan2(next[1] - py, next[0] - px) - this.a0) % TAU + TAU) % TAU;
    this.delta = d < 1e-4 ? TAU : d;
    this.tiles.forEach((t, i) => t.classList.toggle('pv', i === this.k));
  }
  step(dt) {
    if (this.mode === 'frozen') return;
    this.s += PI / this.beat * dt;
    if (this.mode === 'play') {
      while (this.s >= this.delta) { this.s -= this.delta; this.k = this.idx(this.k + 1); this.pivot ^= 1; this.setup(); }
    }
    this.place();
  }
  place() {
    const [px, py] = this.P[this.k], R = this.pitch;
    const pivot = this.planets[this.pivot], mover = this.planets[this.pivot ^ 1];
    pivot.style.left = px + 'px'; pivot.style.top = py + 'px';
    const a = this.a0 + this.s;
    mover.style.left = (px + R * Math.cos(a)) + 'px'; mover.style.top = (py + R * Math.sin(a)) + 'px';
    const col = this.pivot === 0 ? 'var(--blue)' : 'var(--red)';
    this.trails.forEach((tr, i) => {
      const b = a - (i + 1) * .16;
      tr.style.left = (px + R * Math.cos(b)) + 'px'; tr.style.top = (py + R * Math.sin(b)) + 'px';
      tr.style.setProperty('--c', col);
      tr.style.opacity = this.mode === 'frozen' ? 0 : Math.max(0, .3 - i * .06);
      tr.style.transform = `scale(${1 - i * .14})`;
    });
  }
}

/* ---------- 通用控件 ---------- */
const ODOTS = '<i class="odot r"></i><i class="odot b"></i>';
function btnHTML(content, { accent = '', cls = '' } = {}) {
  return `<div class="btn np ${cls}"${accent ? ` data-accent="${accent}"` : ''}><div class="edge"></div><div class="face"></div>`
    + `<div class="glow"></div>${content}${ODOTS}</div>`;
}
function slot(bounds, inner, cls = '') { return el(`<div class="slot ${cls}" style="${box(bounds)}">${inner}</div>`); }
/** 键鼠悬停视为准星瞄准；触屏只在按下时反馈。 */
function bindHit(node, { onPress = null, onFocus = null, onDown = null, onUp = null } = {}) {
  node.classList.add('hit');
  node.addEventListener('pointerenter', () => {
    if (G.input !== 'pc' || node.classList.contains('focus')) return;
    node.classList.add('focus');
    if (onFocus) onFocus(node);
  });
  node.addEventListener('pointerleave', () => { node.classList.remove('focus'); if (onUp) onUp(node, true); });
  if (onDown) node.addEventListener('pointerdown', e => { e.preventDefault(); onDown(node, e); });
  if (onUp) node.addEventListener('pointerup', () => onUp(node, false));
  if (onPress) node.addEventListener('click', e => { e.stopPropagation(); onPress(node, e); });
  return node;
}
function pressFx(node) {
  const b = node.classList.contains('btn') ? node : node.querySelector(':scope > .btn');
  if (!b) return;
  restart(b, 'press');
  restart(b, 'flash');
}
function toast(text, kind = '', y = 360, dur = 1.6) {
  const layer = $('#layer');
  let t = layer.querySelector(':scope > .toast');
  if (!t) { t = el('<div class="toast"></div>'); layer.appendChild(t); }
  t.className = 'toast ' + kind;
  t.style.top = y + 'px';
  t.innerHTML = text;
  void t.offsetWidth;
  t.classList.add('show');
  if (t._task) cancel(t._task);
  t._task = after(dur, () => t.classList.remove('show'));
}
function spinGear(node) {
  const frs = $$('.frames .fr', node);
  if (!frs.length || node._spinning) return;
  node._spinning = true;
  let i = 0;
  const tick = () => {
    i++;
    frs.forEach((f, k) => f.classList.toggle('on', k === i % GEAR_FRAMES));
    if (i < GEAR_FRAMES) after(.05, tick); else node._spinning = false;
  };
  after(.05, tick);
}
/** 沿矩形边框的位置，供红蓝双点绕行。 */
function perim(w, h, s) {
  const P = 2 * (w + h);
  s = ((s % P) + P) % P;
  if (s < w) return [s, 0];
  s -= w; if (s < h) return [w, s];
  s -= h; if (s < w) return [w - s, h];
  s -= w; return [0, h - s];
}
function orbitDots(t) {
  $$('#layer .focus > .btn, #gallery .focus > .btn').forEach(btn => {
    const r = btn.querySelector(':scope > .odot.r'), b = btn.querySelector(':scope > .odot.b');
    if (!r) return;
    const w = btn.offsetWidth, h = btn.offsetHeight, s = (t / 1.6 % 1) * 2 * (w + h);
    const [rx, ry] = perim(w, h, 2 * w + h + s), [bx, by] = perim(w, h, w + s);
    r.style.transform = `translate(${rx}px,${ry}px)`;
    b.style.transform = `translate(${bx}px,${by}px)`;
  });
}

/* ---------- 设置按钮 ---------- */
function gearButton({ esc = false, ghost = false } = {}) {
  const s = el(`<div class="slot gear-slot${ghost ? ' ghost' : ''}" style="${box(ENTRY)}">
    ${btnHTML(`<div class="gi">${gearFrames(16)}</div><div class="gx">${pix(ICONS.close)}</div><div class="hold"></div>`, { cls: 'gearbtn' })}
    ${esc ? '<div class="esc-cap"><span class="key">Esc</span></div>' : ''}</div>`);
  const hold = s.querySelector('.hold');
  for (let i = 0; i < 16; i++) {
    const a = -HALF + i / 16 * TAU;
    hold.append(el(`<i style="left:${f1(33 * Math.cos(a))}px;top:${f1(33 * Math.sin(a))}px;--c:${mixColor(i / 15)}"></i>`));
  }
  return s;
}
/** 在指定图层挂入口按钮，并负责打开 / 关闭菜单。 */
function attachGear(parent, { variant = 'map', esc = false, ghost = false, longPress = false, startOpen = false, onClosed = null } = {}) {
  const g = gearButton({ esc, ghost });
  parent.append(g);
  let menu = null;
  const open = () => {
    if (menu) return;
    g.classList.add('open');
    menu = buildPause(parent, variant, {
      gear: g,
      onClose: () => { menu = null; g.classList.remove('open'); g.style.display = ''; if (onClosed) onClosed(); },
    });
    parent.append(g);
    if (variant === 'play') g.style.display = 'none';   // 本局中止后入口隐藏，沿用现状
  };
  const close = () => { if (menu) menu.close(); };
  if (longPress) {
    let holdStart = -1, holdVal = 0;
    const pips = $$('.hold i', g);
    bindHit(g, {
      onDown: () => { holdStart = G.t; g.classList.add('holding'); },
      onUp: () => { holdStart = -1; g.classList.remove('holding'); },
    });
    onTick((t, dt) => {
      if (holdStart >= 0) {
        holdVal = Math.min(1, (t - holdStart) / .4);
        if (holdVal >= 1) { holdStart = -1; g.classList.remove('holding'); pressFx(g); open(); holdVal = 0; }
      } else holdVal = Math.max(0, holdVal - dt / .2);
      pips.forEach((p, i) => p.classList.toggle('on', holdVal * 16 > i + .01));
    });
  } else {
    bindHit(g, { onFocus: () => spinGear(g), onPress: n => { pressFx(n); if (menu) close(); else open(); } });
  }
  if (startOpen) open();
  return { g, open, close, isOpen: () => !!menu, menu: () => menu };
}

/* ---------- 暂停 / 菜单 ---------- */
const PAUSE_ACTIONS = [
  { key: 'map', label: '返回', sub: '回到开始地图', icon: 'back', accent: 'red' },
  { key: 'auto', label: '自动模式', sub: '本曲自动演示', icon: 'auto', accent: 'blue' },
  { key: 'versus', label: '多人对战', sub: '暂未开放', icon: 'versus', accent: 'red' },
  { key: 'details', label: '设置', sub: '更多选项', icon: 'gear', accent: 'blue' },
  { key: 'exit', label: '退出', sub: '离开街机', icon: 'exit', accent: 'red' },
];
const CLEAR_PAUSE_ACTIONS = [
  { key: 'restart', label: '从头开始', icon: 'restart', accent: 'red' },
  { key: 'restart_checkpoint', label: '从检查点开始', icon: 'checkpoint', accent: 'blue' },
  { ...PAUSE_ACTIONS[1], accent: 'red' },
  ...PAUSE_ACTIONS.slice(-2),
];
const ACTION_TEXT = { restart: '从头开始', map: '返回开始地图', auto: '从头开始自动演示「铜线回路」', exit: '退出街机，恢复进入前的视角' };
function footText(variant) {
  if (variant === 'clear') return '由于引擎限制，暂停后无法继续游玩歌曲。';
  if (variant === 'play') return '本局已中止 · 请选择一项继续';
  return G.input === 'pc' ? '<span class="key">Esc</span>关闭菜单' : '点右上角 × 关闭菜单';
}
function divider(left, top, width, split, d = '0s') {
  return el(`<div class="divider${split ? ' split' : ''}" style="left:${left}px;width:${width}px;top:${top}px;--d:${d}">`
    + '<div class="ln"></div><div class="dr"></div><div class="db"></div><div class="dm"></div></div>');
}
function screenHeader(title, context) {
  const header = el('<div class="screen-header"></div>');
  header.append(el(`<div class="p-title ana drop-in" data-t="${title}" style="top:0;--d:.04s">${title}</div>`),
    divider(264, 55, 240, true, '.08s'));
  if (context) header.append(el(`<div class="p-ctx fade-in" style="top:74px;--d:.14s">${context}</div>`));
  return header;
}
function buildPause(parent, variant, opts = {}) {
  const cleared = variant === 'clear';
  const root = el(`<div class="layer pause${cleared ? ' clear-pause' : ''}"></div>`);
  parent.append(root);
  const dim = el('<div class="dim fade-in"></div>');
  const main = el('<div class="layer"></div>');
  root.append(dim, main);
  const header = cleared
    ? screenHeader('暂停', `<em>${SONGS[0].t}</em> · 进度 0% · 本局已中止`)
    : variant === 'play'
    ? screenHeader('暂停', '<em>铜线回路</em> · 进度 44% · 本局已中止')
    : screenHeader('菜单', '<em>开始地图</em> · 尚未选择曲目');
  const foot = el(`<div class="p-foot fade-in${variant === 'play' || cleared ? ' warn' : ''}" style="top:398px;--d:.5s">${footText(variant)}</div>`);
  main.append(header, foot);
  let closing = false, det = null, mainAnim = null;

  const cards = (cleared ? CLEAR_PAUSE_ACTIONS : PAUSE_ACTIONS).map((a, i) => {
    const cx = .5 + (i - 2) * .177;
    const noChart = variant === 'map' && a.key === 'auto';
    const off = a.key === 'restart_checkpoint' ? '本局没有可用检查点'
      : a.key === 'versus' ? '多人对战暂未开放' : noChart ? '先在选曲页选择一首曲目' : '';
    const s = slot([cx - .079, .4195, cx + .079, .6405], btnHTML(`<div class="content card"><div class="bar"></div>`
      + `<div class="ico dimmable">${iconFor(a.icon)}</div><div class="lbl dimmable">${a.label}</div>`
      + (cleared ? '' : `<div class="sub">${noChart ? '先选择曲目' : a.sub}</div>`)
      + `${off ? `<div class="lock">${pix(ICONS.lock)}</div>` : ''}</div>`,
    { accent: a.accent }), 'in-up' + (off ? ' off' : ''));
    s.style.setProperty('--i', i);
    s.style.setProperty('--d', '.06s');
    bindHit(s, {
      onFocus: () => { if (a.key === 'details') spinGear(s); },
      onPress: () => {
        if (closing) return;
        if (off) { restart(s, 'shake'); toast(off, 'bad', 352); return; }
        pressFx(s);
        if (a.key === 'details') { after(.14, () => api.details()); return; }
        after(.14, () => api.close(() => {
          toast(`执行：${ACTION_TEXT[a.key]}（预览）`, 'info', 240, 1.3);
          if (opts.onAction) opts.onAction(a.key);
        }));
      },
    });
    main.append(s);
    return s;
  });

  const api = {
    root,
    variant,
    inDetails: () => !!det,
    close(cb) {
      if (closing) return;
      closing = true;
      cards.forEach((c, i) => { c.classList.remove('in-up', 'focus'); c.style.setProperty('--i', 4 - i); c.classList.add('out-down'); });
      [...header.children, foot].forEach(n => { n.style.setProperty('--d', '0s'); n.classList.add('fade-out'); });
      if (det) det.animate([{ opacity: 1 }, { opacity: 0 }], { duration: 200, fill: 'forwards' });
      dim.classList.remove('fade-in');
      dim.style.setProperty('--d', '.1s');
      dim.classList.add('fade-out');
      after(.34, () => { root.remove(); if (opts.onClose) opts.onClose(); if (cb) cb(); });
    },
    flashFoot() { restart(foot, 'shake'); foot.animate([{ color: '#fff' }, { color: 'var(--red-ink)' }, { color: '#fff' }], { duration: 500 }); },
    details() {
      if (det) return;
      if (mainAnim) mainAnim.cancel();
      mainAnim = main.animate([{ opacity: 1, transform: 'none' }, { opacity: 0, transform: 'translateX(-40px)' }],
        { duration: 200, easing: EASE, fill: 'forwards' });
      main.style.pointerEvents = 'none';
      det = el('<div class="layer"></div>');
      det.append(el('<div class="p-title ana" data-t="设置" style="top:92px">设置</div>'), divider(264, 147, 240, false));
      det.append(el('<div class="ph-box" style="left:204px;top:178px;width:360px;height:84px"><div>设置项待定<br>'
        + '<span style="font-size:var(--ui-body)">现有代码此页只有「返回」，本稿只定义页面切换</span></div></div>'));
      const back = slot(centered(.5, .61, .16, .15), btnHTML(`<div class="content" style="display:flex;align-items:center;`
        + `justify-content:center;gap:8px;font-size:var(--ui-body)"><span class="chev" style="width:9px;height:15px">${pix(ICONS.chevL)}</span>返回</div>`,
      { accent: 'blue' }));
      bindHit(back, { onPress: n => { pressFx(n); after(.14, () => api.back()); } });
      det.append(back, el(`<div class="p-foot" style="top:398px">${G.input === 'pc' ? '<span class="key">Esc</span>回到上一页' : '点「返回」回到上一页'}</div>`));
      root.append(det);
      det.animate([{ opacity: 0, transform: 'translateX(40px)' }, { opacity: 1, transform: 'none' }], { duration: 200, easing: EASE, fill: 'both' });
      if (opts.gear) root.parentNode.append(opts.gear);
    },
    back() {
      if (!det) return;
      const d = det;
      det = null;
      d.animate([{ opacity: 1, transform: 'none' }, { opacity: 0, transform: 'translateX(40px)' }], { duration: 200, easing: EASE, fill: 'forwards' });
      after(.2, () => d.remove());
      if (mainAnim) mainAnim.cancel();
      mainAnim = main.animate([{ opacity: 0, transform: 'translateX(-40px)' }, { opacity: 1, transform: 'none' }],
        { duration: 200, easing: EASE, fill: 'forwards' });
      main.style.pointerEvents = '';
    },
  };
  return api;
}

/* ---------- 曲目示例数据与像素封面 ---------- */
const SONGS = [
  { t: '铜线回路', a: '回路工坊', bpm: '150→165', n: 96, clear: true, bestAccuracy: 97.25, style: 'circuit' },
  { t: '霓虹信标', a: '北岸电台', bpm: '128', n: 112, clear: false, style: 'beacon' },
  { t: '双星圆舞曲', a: '星轨合奏团', bpm: '174', n: 140, clear: true, bestAccuracy: 91.80, style: 'orbit' },
  { t: 'Midnight Copper Express', a: 'Lowlight Arcade', bpm: '192', n: 208, clear: false, style: 'express' },
  { t: '雨夜电车', a: '夜航电台', bpm: '96→120', n: 88, clear: true, bestAccuracy: 96.56, style: 'rain' },
  { t: '红蓝交接', a: '回路工坊', bpm: '165', n: 128, clear: false, style: 'split' },
  { t: '晶格心跳', a: '像素合成社', bpm: '140', n: 100, clear: false, style: 'lattice' },
  { t: '极光回声', a: '北岸电台', bpm: '110', n: 76, clear: true, bestAccuracy: 99.13, style: 'aurora' },
  { t: '终端之舞', a: 'Lowlight Arcade', bpm: '200', n: 256, clear: false, style: 'terminal' },
  { t: '熔铜节拍', a: '回路工坊', bpm: '155', n: 120, clear: false, style: 'molten' },
];
const LAST_PLAYED = 0;
function drawCover(cv, song) {
  const S = 52, g = cv.getContext('2d');
  cv.width = S; cv.height = S;
  g.clearRect(0, 0, S, S);
  let seed = song ? song.t.length * 977 + song.n * 31 : 5;
  const rnd = () => (seed = (seed * 16807) % 2147483647) / 2147483647;
  const lin = (x0, y0, x1, y1, stops) => { const gr = g.createLinearGradient(x0, y0, x1, y1); stops.forEach(([o, c]) => gr.addColorStop(o, c)); return gr; };
  const planet = (x, y, r, c, dark) => {
    const gr = g.createRadialGradient(x - r * .35, y - r * .4, r * .1, x, y, r);
    gr.addColorStop(0, '#fff'); gr.addColorStop(.38, c); gr.addColorStop(1, dark);
    g.fillStyle = gr; g.beginPath(); g.arc(x, y, r, 0, TAU); g.fill();
  };
  const glow = (x, y, r, c) => {
    const gr = g.createRadialGradient(x, y, 0, x, y, r);
    gr.addColorStop(0, c); gr.addColorStop(1, 'rgba(0,0,0,0)');
    g.fillStyle = gr; g.fillRect(x - r, y - r, r * 2, r * 2);
  };
  const stars = (n, a = .7) => { for (let i = 0; i < n; i++) { g.fillStyle = `rgba(235,240,255,${a * rnd()})`; g.fillRect(rnd() * S | 0, rnd() * S | 0, 1, 1); } };
  const R = '#FF3B4D', RD = '#6b1420', B = '#3DADFF', BD = '#0e3560';
  if (!song) { g.fillStyle = '#0b0e16'; g.fillRect(0, 0, S, S); return; }
  switch (song.style) {
    case 'circuit': {
      g.fillStyle = lin(0, 0, 0, S, [[0, '#2a1710'], [1, '#0d0a12']]); g.fillRect(0, 0, S, S);
      g.strokeStyle = '#c77a4a'; g.lineWidth = 2; g.lineJoin = 'miter';
      [[[2, 14], [18, 14], [24, 20], [42, 20]], [[4, 40], [20, 40], [26, 34], [50, 34]], [[30, 2], [30, 12], [36, 18]],
        [[14, 50], [14, 42]], [[40, 34], [40, 48]], [[8, 26], [22, 26]]].forEach(p => {
        g.beginPath(); g.moveTo(p[0][0], p[0][1]); p.slice(1).forEach(q => g.lineTo(q[0], q[1])); g.stroke();
      });
      g.fillStyle = '#f0b07c'; [[42, 20], [30, 2], [14, 50], [40, 48], [8, 26]].forEach(([x, y]) => g.fillRect(x - 2, y - 2, 4, 4));
      glow(18, 14, 12, 'rgba(255,59,77,.5)'); planet(18, 14, 5, R, RD);
      glow(40, 34, 12, 'rgba(61,173,255,.5)'); planet(40, 34, 5, B, BD);
      break;
    }
    case 'beacon': {
      const gr = g.createRadialGradient(26, 34, 2, 26, 34, 40); gr.addColorStop(0, '#13285a'); gr.addColorStop(1, '#05070d');
      g.fillStyle = gr; g.fillRect(0, 0, S, S);
      for (let r = 6; r < 40; r += 6) { g.strokeStyle = `rgba(61,173,255,${.55 - r / 80})`; g.lineWidth = 1.5; g.beginPath(); g.arc(26, 34, r, 0, TAU); g.stroke(); }
      g.fillStyle = '#9eb0bf'; g.fillRect(25, 12, 2, 24); g.fillRect(21, 36, 10, 3);
      glow(26, 11, 14, 'rgba(255,59,77,.75)'); planet(26, 11, 3.5, R, RD);
      break;
    }
    case 'orbit': {
      g.fillStyle = '#0b0d1c'; g.fillRect(0, 0, S, S); stars(26);
      g.strokeStyle = 'rgba(255,255,255,.32)'; g.lineWidth = 1;
      g.beginPath(); g.ellipse(26, 27, 21, 9, -.35, 0, TAU); g.stroke();
      g.beginPath(); g.ellipse(26, 27, 13, 5, -.35, 0, TAU); g.stroke();
      glow(17, 31, 14, 'rgba(255,59,77,.45)'); planet(17, 31, 7, R, RD);
      glow(37, 22, 11, 'rgba(61,173,255,.45)'); planet(37, 22, 5, B, BD);
      break;
    }
    case 'express': {
      g.fillStyle = lin(0, 0, 0, S, [[0, '#1d2d63'], [.48, '#0b1026'], [1, '#140a10']]); g.fillRect(0, 0, S, S); stars(14, .6);
      g.fillStyle = 'rgba(61,173,255,.35)'; g.fillRect(0, 25, S, 2);
      g.strokeStyle = '#8c97ad'; g.lineWidth = 1.5;
      g.beginPath(); g.moveTo(2, S); g.lineTo(24, 27); g.moveTo(S - 2, S); g.lineTo(28, 27); g.stroke();
      for (let i = 0; i < 6; i++) { const y = 29 + i * i * .7 + i * 2; const w = 4 + i * 4; g.fillStyle = 'rgba(140,151,173,.6)'; g.fillRect(26 - w, y, w * 2, 1); }
      glow(23, 30, 7, 'rgba(255,59,77,.8)'); glow(29, 30, 7, 'rgba(255,59,77,.8)');
      g.fillStyle = '#ffd0d4'; g.fillRect(22, 29, 2, 2); g.fillRect(28, 29, 2, 2);
      break;
    }
    case 'rain': {
      g.fillStyle = lin(0, 0, 0, S, [[0, '#14335f'], [1, '#081221']]); g.fillRect(0, 0, S, S);
      g.strokeStyle = 'rgba(166,216,255,.5)'; g.lineWidth = 1;
      for (let i = 0; i < 34; i++) { const x = rnd() * 60, y = rnd() * 52; g.beginPath(); g.moveTo(x, y); g.lineTo(x - 3, y + 7); g.stroke(); }
      g.fillStyle = '#0a1018'; g.fillRect(0, 44, S, 8);
      glow(38, 30, 14, 'rgba(255,59,77,.7)'); planet(38, 30, 4, R, RD);
      g.fillStyle = 'rgba(255,59,77,.45)'; g.fillRect(37, 45, 3, 6);
      break;
    }
    case 'split': {
      g.fillStyle = '#10355e'; g.fillRect(0, 0, S, S);
      g.fillStyle = '#6b1622'; g.beginPath(); g.moveTo(0, 0); g.lineTo(S, 0); g.lineTo(0, S); g.fill();
      g.globalCompositeOperation = 'lighter';
      g.fillStyle = 'rgba(255,59,77,.75)'; g.beginPath(); g.arc(20, 27, 12, 0, TAU); g.fill();
      g.fillStyle = 'rgba(61,173,255,.75)'; g.beginPath(); g.arc(32, 25, 12, 0, TAU); g.fill();
      g.globalCompositeOperation = 'source-over';
      g.strokeStyle = 'rgba(255,255,255,.8)'; g.lineWidth = 1; g.beginPath(); g.moveTo(S, 0); g.lineTo(0, S); g.stroke();
      break;
    }
    case 'lattice': {
      g.fillStyle = '#0d0f1a'; g.fillRect(0, 0, S, S);
      for (let i = 0; i < 6; i++) for (let j = 0; j < 6; j++) {
        const x = i * 10 + (j % 2) * 5 - 2, y = j * 9 + 2, k = (i + j) / 10;
        g.fillStyle = mixColor(k); g.globalAlpha = .25 + .5 * rnd();
        g.save(); g.translate(x, y); g.rotate(PI / 4); g.fillRect(-3, -3, 6, 6); g.restore();
      }
      g.globalAlpha = 1; g.fillStyle = '#fff'; g.save(); g.translate(28, 29); g.rotate(PI / 4); g.fillRect(-3, -3, 6, 6); g.restore();
      glow(28, 29, 12, 'rgba(173,41,250,.45)');
      break;
    }
    case 'aurora': {
      g.fillStyle = '#070b16'; g.fillRect(0, 0, S, S); stars(22, .8);
      ['rgba(102,219,176,.55)', 'rgba(61,173,255,.5)', 'rgba(173,41,250,.45)'].forEach((c, k) => {
        g.strokeStyle = c; g.lineWidth = 4; g.beginPath();
        for (let x = 0; x <= S; x += 2) { const y = 16 + k * 7 + Math.sin(x * .16 + k * 1.3) * 4; x ? g.lineTo(x, y) : g.moveTo(x, y); }
        g.stroke();
      });
      g.fillStyle = '#0b0f1b'; g.fillRect(0, 42, S, 10);
      break;
    }
    case 'terminal': {
      g.fillStyle = '#06080d'; g.fillRect(0, 0, S, S);
      for (let y = 0; y < S; y += 3) { g.fillStyle = 'rgba(61,173,255,.07)'; g.fillRect(0, y, S, 1); }
      for (let i = 0; i < 6; i++) { g.fillStyle = `rgba(61,173,255,${.35 + rnd() * .4})`; g.fillRect(8, 8 + i * 5, 8 + rnd() * 28 | 0, 2); }
      g.fillStyle = R; [[8, 40], [9, 41], [10, 42], [9, 43], [8, 44]].forEach(([x, y]) => g.fillRect(x, y, 2, 1));
      g.fillRect(14, 39, 5, 7); glow(16, 42, 10, 'rgba(255,59,77,.4)');
      break;
    }
    default: {
      g.fillStyle = lin(0, 0, 0, S, [[0, '#2c0c08'], [1, '#0e0606']]); g.fillRect(0, 0, S, S);
      for (let i = 0; i < 7; i++) glow(rnd() * S, 18 + rnd() * 34, 6 + rnd() * 10, i % 3 ? 'rgba(255,111,78,.6)' : 'rgba(255,59,77,.7)');
      glow(38, 12, 8, 'rgba(61,173,255,.55)');
      g.fillStyle = 'rgba(255,190,140,.8)'; g.fillRect(10, 40, 32, 1);
    }
  }
}

/* ---------- 选曲界面（也作为设置按钮页的背景） ---------- */
function buildSongs(layer, { mode = 'normal', inert = false } = {}) {
  const root = el(`<div class="layer songs${mode === 'auto' ? ' auto-on' : ''}"></div>`);
  if (inert) root.style.pointerEvents = 'none';
  layer.appendChild(root);
  const empty = mode === 'empty';
  const worldName = '铜线回路';
  root.append(el(`<div class="s-title ana drop-in" data-t="${worldName}" style="left:36px;top:34px">${worldName}</div>`));

  // 左侧大封面
  const feat = slot(uv(36, 96, 240, 386), btnHTML(`<div class="content">
      <div class="cov" style="left:16px;top:14px;width:208px;height:208px"><canvas width="52" height="52"></canvas><div class="sheen"></div><div class="tag">上次游玩</div></div>
      <div class="cov-frame" style="left:16px;top:14px;width:208px;height:208px"></div>
      <div class="f-swap"><div class="f-title"></div><div class="f-author"></div>
        <div class="f-meta"></div><div class="f-badges"></div></div>
      <div class="f-auto">自动演示 · 不保存成绩</div></div>`, { cls: 'feat' }), 'from-left');
  feat.style.setProperty('--d', '.05s');
  root.append(feat);
  const cov = feat.querySelector('.cov canvas'), swap = feat.querySelector('.f-swap'), sheen = feat.querySelector('.sheen');
  let featIdx = -1;
  const fillFeat = i => {
    const s = SONGS[i];
    drawCover(cov, s);
    feat.querySelector('.tag').style.display = i === LAST_PLAYED ? '' : 'none';
    feat.querySelector('.f-title').textContent = s ? s.t : '—';
    feat.querySelector('.f-author').textContent = s ? s.a : '暂无曲目';
    feat.querySelector('.f-meta').textContent = s ? `BPM ${s.bpm}` : '';
    const best = s?.bestAccuracy == null ? '—' : accuracyText(s.bestAccuracy) + '%';
    feat.querySelector('.f-badges').innerHTML = !s ? '' : s.clear
      ? `<span class="badge ok">已通关</span><span class="badge best">最佳准度 ${best}</span>` : '<span class="badge new">新曲</span>';
  };
  const setFeat = i => {
    if (i === featIdx) return;
    featIdx = i;
    const parts = [swap, cov];
    parts.forEach(n => n.getAnimations().forEach(a => a.cancel()));
    const outA = parts.map(n => n.animate([{ opacity: 1, transform: 'none' }, { opacity: 0, transform: 'translateX(-14px)' }],
      { duration: 90, easing: 'ease-in', fill: 'forwards' }));
    outA[0].onfinish = () => {
      if (featIdx !== i) return;
      fillFeat(i);
      parts.forEach(n => {
        n.getAnimations().forEach(a => a.cancel());
        n.animate([{ opacity: 0, transform: 'translateX(14px)' }, { opacity: 1, transform: 'none' }], { duration: 140, easing: OUT });
      });
      restart(sheen, 'go');
    };
  };
  if (empty) { fillFeat(-1); featIdx = -1; } else { fillFeat(LAST_PLAYED); featIdx = LAST_PLAYED; }

  // 右侧列表
  const list = el('<div class="layer"></div>');
  root.append(list);
  const pages = Math.max(1, Math.ceil(SONGS.length / 4));
  let page = 0, busy = false;
  const launch = (i, node) => {
    if (busy) return;
    busy = true;
    pressFx(node);
    setFeat(i);
    after(.16, () => {
      [...root.children].forEach(c => { if (c !== feat) c.animate([{ opacity: 1 }, { opacity: 0 }], { duration: 220, fill: 'forwards' }); });
      feat.animate([{ transform: 'none', opacity: 1 }, { transform: 'scale(1.06)', opacity: 0 }], { duration: 300, easing: EASE, fill: 'forwards' });
      after(.3, () => {
        const st = el(`<div class="ready-stub"><div class="t fade-in">${SONGS[i].t}</div><div class="k blink" style="--d:.3s">按任意键开始</div>`
          + '<div class="r-note" style="position:static">准备页（不在本次设计范围）</div></div>');
        layer.append(st);
        after(1.8, () => { st.animate([{ opacity: 1 }, { opacity: 0 }], { duration: 200, fill: 'forwards' }); after(.2, () => show(G.screen, G.state)); });
      });
    });
  };
  // 大封面同样是开局入口：点哪首显示的曲目就开哪首
  bindHit(feat, {
    onPress: n => {
      if (featIdx < 0) { restart(n, 'shake'); toast('本世界暂无谱面', 'bad', 404); return; }
      launch(featIdx, n);
    },
  });
  const rowHeight = 76.5, rowGap = 10;
  const buildRows = enter => {
    list.innerHTML = '';
    if (empty) {
      list.append(el(`<div class="empty fade-in" style="left:296px;top:96px;width:436px;height:312px;--d:.15s">`
        + `<div class="ei">${pix(emptyRows())}</div>本世界暂无谱面<span style="font-size:var(--ui-body);color:var(--dim)">曲包上架后会显示在这里</span></div>`));
      return;
    }
    SONGS.slice(page * 4, page * 4 + 4).forEach((s, j) => {
      const i = page * 4 + j;
      const r = slot(uv(296, 96 + j * (rowHeight + rowGap), 436, rowHeight), btnHTML(`<div class="content row">
          <div class="mini"><canvas width="52" height="52"></canvas></div>
          <div class="rt">${s.t}</div><div class="ra">${s.a}</div>
          <div class="rs">${s.clear ? '<span class="badge ok">已通关</span>' : '<span class="badge new">新曲</span>'}</div>
          <div class="rauto"><span class="badge auto">AUTO</span></div>
          <div class="no">${String(i + 1).padStart(2, '0')}</div></div>`, { cls: 'row-btn', accent: j % 2 ? 'blue' : 'red' }), enter ? 'from-right' : '');
      r.style.setProperty('--i', j);
      r.style.setProperty('--d', enter === 'first' ? '.12s' : '0s');
      drawCover(r.querySelector('canvas'), s);
      bindHit(r, { onFocus: () => setFeat(i), onPress: n => launch(i, n) });
      list.append(r);
    });
  };
  buildRows('first');

  // 翻页与自动模式
  const footerTop = 442;
  const prev = slot(uv(296, footerTop, 92, COMPACT_BUTTON_H), btnHTML(`<div class="content dimmable"><span class="chev">${pix(ICONS.chevL)}</span>上一页</div>`, { cls: 'pager-btn' }), 'fade-in');
  const next = slot(uv(492, footerTop, 92, COMPACT_BUTTON_H), btnHTML(`<div class="content dimmable">下一页<span class="chev">${pix(ICONS.chevR)}</span></div>`, { cls: 'pager-btn' }), 'fade-in');
  const pageLabel = el(`<div class="page-label fade-in" style="left:388px;top:${footerTop}px;width:104px;height:${COMPACT_BUTTON_H}px"></div>`);
  [prev, next, pageLabel].forEach(n => n.style.setProperty('--d', '.35s'));
  const syncPager = () => {
    prev.classList.toggle('off', empty || page === 0);
    next.classList.toggle('off', empty || page >= pages - 1);
    pageLabel.textContent = empty ? '0 / 0' : `${page + 1}/${pages}`;
  };
  const flip = (d, node) => {
    if (node.classList.contains('off')) { restart(node, 'shake'); toast(d < 0 ? '已经是第一页' : '已经是最后一页', 'bad', 404); return; }
    pressFx(node);
    $$('.slot', list).forEach((r, k) => { r.classList.remove('from-right'); r.style.setProperty('--i', k); r.classList.add('to-left'); });
    after(.24, () => { page += d; buildRows(true); syncPager(); });
  };
  bindHit(prev, { onPress: n => flip(-1, n) });
  bindHit(next, { onPress: n => flip(1, n) });
  syncPager();
  const autoSwitch = slot(uv(596, footerTop, 136, COMPACT_BUTTON_H), btnHTML(`<div class="content"><span>自动模式</span>
    <span class="switch-states"><span class="switch-off">关</span><span class="switch-on">开</span></span></div>`,
    { cls: 'auto-switch', accent: 'blue' }), 'fade-in');
  autoSwitch.style.setProperty('--d', '.4s');
  bindHit(autoSwitch, {
    onPress: n => {
      pressFx(n);
      root.classList.toggle('auto-on');
    },
  });
  root.append(prev, next, pageLabel, autoSwitch);
  if (mode === 'error') after(.7, () => toast('谱面加载失败，请重试或换一首', 'bad', 404, 2.6));
  return root;
}

/* ---------- 1. 设置按钮 ---------- */
function mountGear(layer, state) {
  if (state === 'play') {
    const board = new Board(layer, { mode: 'play' });
    onTick((t, dt) => board.step(dt));
    layer.append(el('<div class="r-note blink" style="left:0;right:0;top:470px">游玩中：长按右上角入口 0.4 秒打开菜单，松手取消（建议方案）</div>'));
    const gear = attachGear(layer, { variant: 'play', ghost: true, longPress: true, onClosed: () => after(1.2, () => show('gear', 'play')) });
    G.keyHandler = e => { if (e.key === 'Escape' && !gear.isOpen()) { gear.open(); } };
    return;
  }
  buildSongs(layer, { inert: true });
  const gear = attachGear(layer, { variant: 'map', esc: G.input === 'pc', startOpen: state === 'menu' });
  G.keyHandler = e => {
    if (e.key !== 'Escape') return;
    const m = gear.menu();
    if (m && m.inDetails()) m.back(); else if (m) gear.close(); else gear.open();
  };
}
function buildGallery() {
  const gal = $('#gallery');
  const items = [
    ['idle', '常态', '描边 62% 亮度，齿轮静止'],
    ['focus', '瞄准', '上浮、边框全亮，齿轮转 45°，红蓝双点绕行'],
    ['press', '按下', '0.14 秒缩至 0.91 回弹'],
    ['open', '菜单已打开', '图标变 ×，原位再点即关闭'],
    ['hold', '游玩中长按', '半透明常驻，长按 0.4 秒逐格点亮'],
    ['pc', '键鼠提示', '下方显示 Esc 键帽'],
  ];
  items.forEach(([k, name, desc]) => {
    const card = el(`<div class="gal"><div class="gstage"><div class="gscale"></div></div><b>${name}</b><span>${desc}</span></div>`);
    const g = gearButton({ esc: k === 'pc', ghost: k === 'hold' });
    g.style.left = '0px';
    g.style.top = '0px';
    card.querySelector('.gscale').append(g);
    if (k === 'pc') card.querySelector('.gscale').style.marginTop = '-42px';
    gal.append(card);
    if (k === 'focus') {
      g.classList.add('focus');
      spinGear(g);
      onTick(t => { if (!g._spinning && (t % 2) < .03) spinGear(g); });
    }
    if (k === 'press') onTick(t => { if ((t % 1.2) < .02 && !g._p) { g._p = true; pressFx(g); after(.2, () => { g._p = false; }); } });
    if (k === 'open') g.classList.add('open');
    if (k === 'hold') {
      const pips = $$('.hold i', g);
      g.classList.add('holding');
      onTick(t => {
        const c = t % 1.4, v = c < .4 ? c / .4 : c < .8 ? 1 : Math.max(0, 1 - (c - .8) / .2);
        pips.forEach((p, i) => p.classList.toggle('on', v * 16 > i + .01));
      });
    }
  });
}

/* ---------- 2. 暂停界面 ---------- */
function mountPause(layer, state) {
  const board = new Board(layer, { mode: 'frozen', pivot: 4, progress: 1.1 });
  const variant = state === 'map' ? 'map' : 'play';
  let menu = null;
  const open = () => {
    menu = buildPause(layer, variant, {
      onAction: () => after(1.5, () => show(G.screen, G.state)),
      onClose: () => { menu = null; },
    });
    if (state === 'details') after(.45, () => menu && menu.details());
  };
  open();
  G.keyHandler = e => {
    if (e.key !== 'Escape') return;
    if (menu && menu.inDetails()) { menu.back(); return; }
    if (variant === 'play') { if (menu) menu.flashFoot(); return; }
    if (menu) { menu.close(() => toast('菜单已关闭 · 按 Esc 重新打开', 'info', 240, 1.4)); } else open();
  };
  void board;
}

/* ---------- 3. 结算界面 ---------- */
const RESULT = { tooEarly: 1, veryEarly: 2, slightEarly: 6, perfect: 83, slightLate: 3, veryLate: 1, tooLate: 0, checkpoints: 1 };
function xAccuracy(r) {
  const n = r.tooEarly + r.veryEarly + r.slightEarly + r.perfect + r.slightLate + r.veryLate + r.tooLate;
  const w = 100 * r.perfect + 75 * (r.slightEarly + r.slightLate) + 40 * (r.veryEarly + r.veryLate) + 20 * (r.tooEarly + r.tooLate);
  return Math.round(w * 100 / n * Math.pow(.9875, r.checkpoints));
}
function accuracyText(value) {
  return value === 100 ? '100' : value.toFixed(2);
}
const RESULT_JUDGMENTS = [
  { label: '稍快', value: RESULT.slightEarly, color: 'var(--j-slight)' },
  { label: '完美', value: RESULT.perfect, color: 'var(--j-perfect)' },
  { label: '稍慢', value: RESULT.slightLate, color: 'var(--j-slight)' },
  { label: '提前', value: RESULT.tooEarly, color: 'var(--j-too)' },
  { label: '太快', value: RESULT.veryEarly, color: 'var(--j-very)' },
  { label: '太慢', value: RESULT.veryLate + RESULT.tooLate, color: 'var(--j-very)' },
];
function mountResult(layer, state) {
  const legacy = state === 'legacy';
  const board = new Board(layer, { mode: 'orbit', pivot: 7, cy: 300, beat: .55 });
  onTick((t, dt) => board.step(dt));
  const resultLayer = el('<div class="layer"></div>');
  const root = el('<div class="layer r-summary"></div>');
  resultLayer.append(el('<div class="dim soft fade-in"></div>'), root);
  layer.append(resultLayer);
  const acc = el('<div class="acc"></div>');
  root.append(screenHeader('通关！', `<em>${SONGS[0].t}</em>`), acc);
  const pips = Array.from({ length: 24 }, (_, i) => {
    const a = -HALF + i / 24 * TAU;
    const p = el(`<i class="pip" style="left:${f1(66 * Math.cos(a))}px;top:${f1(66 * Math.sin(a))}px;--c:${mixColor(i / 23)}"></i>`);
    acc.append(p);
    return p;
  });
  acc.append(el('<div class="lab fade-in" style="top:-44px;--d:.55s">精准度</div>'));
  const num = el(`<div class="num">${legacy ? '<span>—</span>' : '<span>0.00</span><small>%</small>'}</div>`);
  const digits = num.firstElementChild;
  acc.append(num, el('<div class="xa fade-in" style="top:24px;--d:.6s">X-ACCURACY</div>'));
  const stats = el('<div class="r-stats"></div>');
  const counts = RESULT_JUDGMENTS.map(({ label, value, color }, i) => {
    const delay = .7 + i * .06;
    const stat = el(`<div class="r-stat fade-in" style="--c:${color};--d:${delay.toFixed(2)}s">`
      + `<span>${label}</span><b>${legacy ? '—' : 0}</b></div>`);
    stats.append(stat);
    return { number: stat.lastElementChild, value, delay };
  });
  stats.append(el(`<div class="r-stat r-checkpoints"><span>已用检查点</span><b>${legacy ? '—' : RESULT.checkpoints}</b></div>`));
  root.append(stats);
  const t0 = G.t;
  if (!legacy) {
    const acc100 = xAccuracy(RESULT);
    onTick(t => {
      const e = t - t0;
      const progress = easeOut((e - .6) / .9);
      digits.textContent = accuracyText(acc100 * progress / 100);
      const lit = Math.round(progress * acc100 / 10000 * pips.length);
      pips.forEach((pip, i) => pip.classList.toggle('on', i < lit));
      counts.forEach(({ number, value, delay }) => {
        number.textContent = Math.round(value * easeOut((e - delay) / .45));
      });
    });
  }
  let leaving = false, menu = null;
  const gear = G.input === 'touch' ? gearButton() : null;
  const togglePause = () => {
    if (leaving) return;
    if (menu) {
      if (menu.inDetails()) menu.back();
      else menu.close();
      return;
    }
    resultLayer.hidden = true;
    menu = buildPause(layer, 'clear', {
      gear,
      onClose: () => { menu = null; resultLayer.hidden = false; if (gear) gear.classList.remove('open'); },
      onAction: () => after(1.5, () => show('result', 'normal')),
    });
    if (gear) { gear.classList.add('open'); layer.append(gear); }
  };
  if (gear) {
    layer.append(gear);
    bindHit(gear, { onPress: togglePause });
  }
  if (state === 'paused') togglePause();
  G.keyHandler = e => {
    if (e.key === 'Escape') { togglePause(); return; }
    // 通关后留出保护时间，避免最后一拍多按直接跳过结算。
    if (menu || leaving || G.t - t0 < 1) return;
    leaving = true;
    root.animate([{ opacity: 1, transform: 'none' }, { opacity: 0, transform: 'translateY(8px)' }], { duration: 200, easing: EASE, fill: 'forwards' });
    after(.35, () => toast('返回开始地图（预览将重播）', 'info', 240, 1));
    after(1.4, () => show(G.screen, G.state));
  };
}

/* ---------- 4. 校准界面 ---------- */
function checkConsistency(samples) {
  const dev = a => { const m = a.reduce((x, y) => x + y, 0) / a.length; return Math.sqrt(a.reduce((x, y) => x + (y - m) ** 2, 0) / a.length); };
  const offs = samples.map(s => s.o);
  const neg = offs.filter(o => o < 0).length;
  const wrapped = neg > Math.floor(offs.length / 2) ? offs.map(o => o > 0 ? o - BEAT : o) : offs.map(o => o < 0 ? o + BEAT : o);
  const chosen = dev(offs) < dev(wrapped) ? offs : wrapped;
  const ordered = chosen.map((o, i) => [i, o]).sort((a, b) => a[1] - b[1]);
  const median = ordered[Math.floor(ordered.length / 2)][1];
  const inl = [], outl = new Set();
  ordered.forEach(([i, o]) => { if (Math.abs(o - median) > BEAT * .25) outl.add(i); else inl.push(o); });
  const avg = inl.reduce((a, b) => a + b, 0) / inl.length;
  let rank = 0;
  if (outl.size < 3) {
    const d = dev(inl);
    for (const [th, r] of [[.010, 5], [.015, 4], [.020, 3], [.025, 2], [.050, 1]]) if (d < th) { rank = r; break; }
  }
  return { avg, rank, outl };
}
const RANKS = 'EDCBAS';
function mountCalib(layer, state) {
  const root = el('<div class="layer calib"></div>');
  layer.append(root);
  const header = screenHeader('校准');
  header.hidden = true;
  root.append(header);
  if (G.input === 'touch') attachGear(root, { variant: 'map' });

  // 表盘
  const R = 86;
  const dialArea = el('<div class="dial-area" hidden></div>');
  const dial = el('<div class="dial fade-in" style="--d:.12s"></div>');
  for (let i = 0; i < 60; i++) { const a = i / 60 * TAU; dial.append(el(`<i class="rd" style="left:${f1(R * Math.cos(a))}px;top:${f1(R * Math.sin(a))}px"></i>`)); }
  const axis = Array.from({ length: 17 }, () => { const d = el('<i class="ax" style="opacity:0"></i>'); dial.append(d); return d; });
  const pc = el('<div class="planet red c" style="left:0;top:0"></div>'), po = el('<div class="planet blue o"></div>');
  dial.append(pc, po);
  const marks = el('<div></div>');
  dial.append(marks);
  const dialHit = el('<div class="slot dial-hit"></div>');
  dialArea.append(dial, dialHit);
  root.append(dialArea);
  const flashEl = el('<div class="violet-flash"></div>');
  root.append(flashEl);

  const panel = el('<div class="cpanel"></div>');
  const action = el('<div class="calib-action fade-in" hidden><div class="blink"></div></div>');
  root.append(panel, action);

  const C = { phase: '', offset: 12, samples: [], overload: 0, last: 0, start: G.t + .6, rank: 0, avg: 0, outl: new Set(), axisA: 0, shownAxis: 0 };
  const heading = t => -(t - C.start) / BEAT * PI;
  let valueEl = null;
  const fmt = ms => `${ms > 0 ? '+' : ''}${ms}`;
  const renderPanel = () => {
    const old = [...panel.children];
    old.forEach(n => n.animate([{ opacity: 1 }, { opacity: 0 }], { duration: 120, fill: 'forwards' }));
    after(old.length ? .12 : 0, () => {
      old.forEach(n => n.remove());
      const P = C.phase;
      const ready = P === 'ready';
      header.hidden = !ready;
      dialArea.hidden = ready;
      panel.classList.toggle('ready', ready);
      action.hidden = P !== 'complete' && P !== 'overload';
      let html = '';
      if (ready) {
        html = `<div class="big offset-value"><span class="vroll">${fmt(C.offset)}</span><small>ms</small></div>`
          + '<div class="start-hint blink">按任意键开始校准</div>';
      } else if (P === 'sampling') {
        html = '<div class="head">跟随节拍按键</div>'
          + '<div class="lab sample-count">采样 <span class="cnt" style="color:var(--ink)">0</span> / 15</div>'
          + `<div class="pips">${'<i></i>'.repeat(15)}</div>`
          + '<div class="lab offset-label">平均偏移</div><div class="big offset-value"><span class="avg">—</span><small>ms</small></div>'
          + '<div class="lab stability-label">稳定度</div><div class="rank E">—</div>';
      } else if (P === 'complete') {
        html = '<div class="head" style="color:var(--teal)">校准完成</div>'
          + '<div class="lab offset-label">输入偏移</div>'
          + `<div class="big offset-value">${fmt(Math.round(C.avg * 1000))}<small>ms</small></div>`
          + '<div class="lab stability-label">稳定度</div>'
          + `<div class="rank ${RANKS[C.rank]}">${RANKS[C.rank]}</div>`;
        action.firstElementChild.textContent = '按任意键返回';
      } else if (P === 'overload') {
        html = '<div class="head" style="color:var(--j-miss)">按得太快了</div>'
          + '<div class="tip">连续按键过多，本轮采样已作废</div>'
          + '<div class="tip">每个节拍只按一次</div>';
        action.firstElementChild.textContent = '按任意键重试';
      } else {
        html = '<div class="head" style="color:var(--muted)">玩家正在校准</div>';
      }
      panel.innerHTML = html;
      valueEl = panel.querySelector('.vroll');
      if (ready) {
        [[-10, 0], [-1, 56], [1, 234], [10, 290]].forEach(([delta, x]) => {
          const b = slot(uv(x, 0, 44, 44), btnHTML(`<div class="content">${fmt(delta)}</div>`, { cls: 'pm', accent: delta < 0 ? 'red' : 'blue' }));
          bindHit(b, {
            onPress: n => {
              pressFx(n);
              const offset = Math.max(-999, Math.min(999, C.offset + delta));
              if (offset === C.offset) return;
              C.offset = offset;
              valueEl.textContent = fmt(C.offset);
              restart(valueEl, delta > 0 ? 'up' : 'down');
            },
          });
          panel.append(b);
        });
      }
      [...panel.children].forEach(n => n.animate([{ opacity: 0, transform: 'translateX(12px)' }, { opacity: 1, transform: 'none' }], { duration: 200, easing: OUT, fill: 'backwards' }));
      if (P === 'sampling') syncSampling();
    });
  };
  const setPhase = p => {
    C.phase = p;
    C.phaseAt = G.t;
    renderPanel();
    if (p === 'sampling' || p === 'complete') marks.style.opacity = 1;
    else marks.style.opacity = p === 'overload' ? .35 : 0;
  };
  const syncSampling = () => {
    const cnt = panel.querySelector('.cnt');
    if (!cnt) return;
    cnt.textContent = C.samples.length;
    $$('.pips i', panel).forEach((p, i) => { p.className = i < C.samples.length ? (C.outl.has(i) ? 'out' : 'on') : ''; });
    const avg = panel.querySelector('.avg'), rk = panel.querySelector('.rank');
    if (C.samples.length >= 4) {
      avg.textContent = fmt(Math.round(C.avg * 1000));
      rk.textContent = RANKS[C.rank];
      rk.className = 'rank ' + RANKS[C.rank];
    }
  };
  const drawMarks = pop => {
    marks.innerHTML = '';
    C.samples.forEach((s, i) => {
      const m = el(`<i class="mk${C.outl.has(i) ? ' out' : ''}${pop && i === C.samples.length - 1 ? ' pop' : ''}"></i>`);
      m.style.left = f1(R * Math.cos(s.h)) + 'px';
      m.style.top = f1(-R * Math.sin(s.h)) + 'px';
      marks.append(m);
    });
  };
  const tap = t => {
    if (C.phase !== 'sampling' || t < C.start) return;
    const h = heading(t);
    let angle = (HALF - h) % TAU;
    if (angle < 0) angle += TAU;
    const target = angle < HALF * .5 ? -HALF : angle < PI + HALF * .5 ? HALF : 3 * HALF;
    C.samples.push({ h: ((h % TAU) + TAU) % TAU, o: (angle - target) * (60 / 130) / PI });
    if (C.samples.length > 15) C.samples.shift();
    C.overload += .3;
    const r = checkConsistency(C.samples);
    C.avg = r.avg; C.rank = r.rank; C.outl = r.outl;
    C.axisA = -C.avg / BEAT * PI;
    drawMarks(true);
    syncSampling();
    const n = C.samples.length;
    if ((n > 10 && C.rank >= 4) || (n >= 15 && C.rank >= 1)) after(.3, () => { if (C.phase === 'sampling') setPhase('complete'); });
  };
  const startSampling = () => {
    C.samples = []; C.outl = new Set(); C.overload = 0; C.start = G.t + .6; C.last = G.t;
    drawMarks(false);
    setPhase('sampling');
  };
  const presetComplete = () => {
    C.samples = []; C.start = G.t - 20;
    for (let k = 0; k < 11; k++) {
      const off = .018 + (Math.sin(k * 2.1) * .006);
      const h = -(k * BEAT + off) / BEAT * PI;
      let angle = (HALF - h) % TAU; if (angle < 0) angle += TAU;
      const target = angle < HALF * .5 ? -HALF : angle < PI + HALF * .5 ? HALF : 3 * HALF;
      C.samples.push({ h: ((h % TAU) + TAU) % TAU, o: (angle - target) * (60 / 130) / PI });
    }
    const r = checkConsistency(C.samples);
    C.avg = r.avg; C.rank = r.rank; C.outl = r.outl; C.axisA = C.shownAxis = -C.avg / BEAT * PI;
    C.start = G.t;
    drawMarks(false);
  };

  // 逐帧：公转、过载衰减、平均轴
  onTick((t, dt) => {
    if (C.phase === 'ready') return;
    const h = heading(t);
    po.style.left = f1(R * Math.cos(h)) + 'px';
    po.style.top = f1(-R * Math.sin(h)) + 'px';
    if (C.phase === 'sampling') {
      C.overload = Math.max(0, C.overload - (t - C.last) / BEAT);
      C.last = t;
      if (C.overload > 1) {
        setPhase('overload');
        restart(panel, 'shake');
        restart(flashEl, 'go');
      }
    }
    const showAxis = (C.phase === 'sampling' || C.phase === 'complete') && C.samples.length >= 4;
    C.shownAxis += (C.axisA - C.shownAxis) * (1 - Math.exp(-dt / .08));
    axis.forEach((d, i) => {
      const fr = (i - 8) / 8;
      d.style.left = f1(R * fr * Math.cos(C.shownAxis)) + 'px';
      d.style.top = f1(-R * fr * Math.sin(C.shownAxis)) + 'px';
      d.style.opacity = showAxis ? .75 : 0;
    });
  });

  const anyKey = e => {
    if (e && e.key === 'Shift') return;
    // 沿用 continue_at：完成或过载后 1 秒内的按键不生效
    if ((C.phase === 'complete' || C.phase === 'overload') && G.t - C.phaseAt < 1) return;
    if (C.phase === 'ready') startSampling();
    else if (C.phase === 'sampling') tap(G.t);
    else if (C.phase === 'complete') { toast('返回开始地图（预览回到准备）', 'info', 444, 1.2); after(1, () => { C.samples = []; drawMarks(false); setPhase('ready'); }); }
    else if (C.phase === 'overload') startSampling();
  };
  G.keyHandler = anyKey;
  bindHit(dialHit, { onPress: () => anyKey() });

  if (state === 'sampling') startSampling();
  else if (state === 'complete') { presetComplete(); setPhase('complete'); }
  else if (state === 'overload') { presetComplete(); C.samples = C.samples.slice(0, 6); drawMarks(false); setPhase('overload'); after(.3, () => { restart(panel, 'shake'); restart(flashEl, 'go'); }); }
  else if (state === 'observing') setPhase('observing');
  else setPhase('ready');
}

/* ---------- 5. 选曲界面 ---------- */
function mountSongs(layer, state) {
  buildSongs(layer, { mode: state });
  if (G.input === 'touch') attachGear(layer, { variant: 'map' });
}

/* ---------- 设计规范页 ---------- */
function buildSpec() {
  const sw = (c, name, hex, from) => `<div class="row2"><span class="chipc" style="background:${c}"></span><div><b class="px">${name}</b> <span class="mono">${hex}</span><br><span style="color:#7d889a">${from}</span></div></div>`;
  const icons = [['返回', pix(ICONS.back)], ['自动模式', pix(autoRows())], ['多人对战', pix(versusRows())], ['设置', gearFrames(16)], ['退出', pix(ICONS.exit)],
    ['上一页', pix(ICONS.chevL)], ['下一页', pix(ICONS.chevR)], ['未开放', pix(ICONS.lock)], ['关闭', pix(ICONS.close)], ['检查点', pix(ICONS.flag)]];
  $('#spec').innerHTML = `
  <section><h3>双星主色</h3>
    ${sw('var(--red)', '红', '#FF3B4D', 'adrb_screen.fragment RED，红球')}
    ${sw('var(--blue)', '蓝', '#3DADFF', 'adrb_screen.fragment BLUE，蓝球')}
    ${sw('var(--violet)', '紫（红蓝交汇）', '#AD29FA', 'drawFrame violet，外框亮带')}
    ${sw('linear-gradient(90deg,var(--scarlet),var(--violet),var(--cobalt))', '外框亮带', '#FC2E26 → #AD29FA → #0A38FC', 'drawFrame，4.8 秒绕行一周')}
    <p style="color:#7d889a;font-size:12px;margin:6px 0 0">红蓝在本稿只表示阵营与节奏，不表示好坏；可不可用用亮度和灰度区分。</p></section>
  <section><h3>中性色与语义色</h3>
    ${sw('var(--ink)', '正文', '#F2F2EB', 'widgets.INK / 着色器 INK')}
    ${sw('var(--muted)', '次要', '#9EB0BF', 'widgets.MUTED')}
    ${sw('var(--face)', '控件面板', '#11151F', '接近 PANEL_BACKGROUND #0C0E11')}
    ${sw('var(--slate)', '地砖', '#39485D', 'adrb_tiles.h face')}
    ${sw('var(--teal)', '完成 / 成功', '#66DBB0', 'widgets.TEAL')}</section>
  <section><h3>判定色（结算须与局内一致）</h3><table>
    <tr><th>局内文字</th><th>结算项</th><th>颜色</th></tr>
    <tr><td style="color:var(--j-too)">太快!!</td><td>提前</td><td class="mono">#FF0000</td></tr>
    <tr><td style="color:var(--j-very)">太快! / 太慢!</td><td>太快 / 太慢</td><td class="mono">#FF6F4E</td></tr>
    <tr><td style="color:var(--j-slight)">稍快! / 稍慢!</td><td>稍快 / 稍慢</td><td class="mono">#FCFF4D</td></tr>
    <tr><td style="color:var(--j-perfect)">完美!</td><td>完美</td><td class="mono">#60FF4E</td></tr>
    <tr><td style="color:var(--j-too)">太慢!!</td><td>计入「太慢」</td><td class="mono">#FF0000</td></tr>
    <tr><td style="color:var(--j-miss)">失误…… / 按太快……</td><td>—（校准过载借用）</td><td class="mono">#D958FF</td></tr>
    <tr><td style="color:var(--j-multi)">多次按键!!</td><td>—</td><td class="mono">#00FFED</td></tr></table>
    <p style="color:#7d889a;font-size:12px;margin:6px 0 0">来源：adrb_judgments.h gradeTint。局内判定字随镜头缩放，深色下投影沿用到结算。</p></section>
  <section><h3>字号（参考像素，屏高 512）</h3><table>
    <tr><th>用途</th><th>字号</th></tr>
    <tr><td>开场主标题（红与蓝之舞）</td><td class="px">80</td></tr>
    <tr><td>倒数数字和「预备」</td><td class="px">54</td></tr>
    <tr><td>倒数结束的「开始！」</td><td class="px">46</td></tr>
    <tr><td>标题（校准）</td><td class="px">40</td></tr>
    <tr><td>二级标题（跟随节拍按键）</td><td class="px">24</td></tr>
    <tr><td>正文（平均偏移）</td><td class="px">18</td></tr></table>
    <p style="color:#7d889a;font-size:12px;margin:6px 0 0">字体为仓库自带 TerrarumSansBitmap（OFL）。屏幕占画面约 87% 高时，1 参考像素约等于 1080p 下 1.8 像素。</p></section>
  <section><h3>动效参数</h3><table>
    <tr><th>动作</th><th>时长</th><th>对应现有代码</th></tr>
    <tr><td>页面显隐</td><td>0.26s smooth</td><td>SettingsMenu.visible</td></tr>
    <tr><td>子页切换</td><td>0.20s smooth</td><td>SettingsMenu.details</td></tr>
    <tr><td>依次入场</td><td>间隔 0.08s，位移 16px</td><td>enter_pose</td></tr>
    <tr><td>瞄准</td><td>0.12s smooth</td><td>focus Transition</td></tr>
    <tr><td>按下</td><td>0.14s，最小 0.91</td><td>press_scale</td></tr>
    <tr><td>校准印章</td><td>0.34s 回弹</td><td>新增 back_out 缓动</td></tr>
    <tr><td>结算计数</td><td>0.45s 减速递增</td><td>Canvas.number</td></tr>
    <tr><td>齿轮转动</td><td>6 帧 × 0.05s</td><td>新增帧切换</td></tr>
    <tr><td>双点绕行</td><td>1.6s 一周</td><td>每帧改位置</td></tr></table></section>
  <section><h3>图标（16×16 像素，按钮内放大 3 倍）</h3><div class="icons">
    ${icons.map(([n, s]) => `<div><div class="ib">${s}</div>${n}</div>`).join('')}</div>
    <p style="color:#7d889a;font-size:12px;margin:8px 0 0">白色为主体，红 / 蓝只用于双球与按钮强调色（「a」位随卡片强调色变化）。</p></section>
  <section><h3>控件图元组成</h3><table>
    <tr><th>控件</th><th>图元</th></tr>
    <tr><td>按钮</td><td>边框 + 面板（同现有 edge / face）+ 光晕 + 图标 / 字 + 2 个绕行点</td></tr>
    <tr><td>暂停卡片</td><td>按钮 + 强调色条 + 说明字，约 8 个</td></tr>
    <tr><td>精准度环</td><td>24 个方格 + 数字逐位</td></tr>
    <tr><td>判定统计</td><td>六组判定名称和计数，另有一组检查点名称和次数</td></tr>
    <tr><td>刻角</td><td>边框与面板贴图四角各切 6 / 5 像素</td></tr></table></section>`;
}

/* ---------- 说明文字 ---------- */
const NOTES = {
  gear: `<h2>设置按钮</h2><p>屏幕右上角的菜单入口。点开后进入「菜单 / 暂停」界面。</p>
  <h3>布局</h3><ul>
  <li>命中区沿用 <code>ENTRY</code> (0.885, 0.040)–(0.972, 0.170)；可视主体 53×53 居中，四周各留 7 像素，便于触屏点按。</li>
  <li>刻角方块，描边为红→紫→蓝，与屏幕外框亮带同色；齿轮为 16×16 像素图，放大 2 倍。</li></ul>
  <h3>交互</h3><ul>
  <li>点一次打开菜单，图标变为 ×；在同一位置再点一次关闭。</li>
  <li>键鼠在按钮下方显示 <span class="key">Esc</span> 提示（现有代码只在触屏绘制入口）。</li>
  <li>本局中止后入口隐藏（沿用现状），只能经菜单里的「返回」离开。</li></ul>
  <div class="warn"><b>建议（需改代码）：</b>游玩中打拍和点按钮都用触屏点击。现状轻点入口就会打开菜单并中止本局，容易误触。建议游玩中改为长按 0.4 秒打开：16 格环形进度依次点亮，松手后回退。可在「游玩中 · 触屏长按」里试按。</div>
  <h3>动画</h3><table><tr><th>动作</th><th>时长</th><th>表现</th></tr>
  <tr><td>瞄准</td><td>0.12s</td><td>上浮 4px，边框全亮，光晕淡入；齿轮 6 帧转 45°；红蓝双点沿边框绕行（1.6s 一周）</td></tr>
  <tr><td>按下</td><td>0.14s</td><td>缩至 0.91 后回弹，面板闪色</td></tr>
  <tr><td>打开 / 关闭</td><td>0.16s</td><td>齿轮缩小淡出，× 回弹放大</td></tr>
  <tr><td>长按</td><td>0.4s</td><td>16 格依次点亮（红→紫→蓝），松手 0.2s 回退</td></tr></table>
  <h3>实现提示</h3><ul>
  <li>粒子目前没有旋转变量，齿轮转动用 6 帧字图切换（每帧 7.5°，第 6 帧与首帧重合）。</li>
  <li>描边渐变烘焙进底板贴图；双点绕行就是每帧改两个圆点粒子的位置。</li></ul>`,

  pause: `<h2>暂停界面</h2><p>一排五张卡片：返回、自动模式、多人对战、设置、退出。卡片强调色红蓝交替；图标为 16×16 像素图，放大 3 倍。</p>
  <h3>布局</h3><ul>
  <li>卡片坐标沿用 <code>SettingsMenu._buttons</code>：中心 v = 0.53，间距 0.177，宽 0.158，高 0.221；强调色沿用 <code>ACTIONS</code> 的红蓝交替。</li>
  <li>卡片自上而下：强调色条、图标、名称、一行后果说明（回到开始地图、本曲自动演示、离开街机），避免「返回」的去向不清楚。</li>
  <li>标题下是左红右蓝的分隔线；副标题写曲名、进度和本局状态。</li></ul>
  <h3>交互与不可用状态</h3><ul>
  <li>每项点一次生效。「设置」进入子页，子页的「返回」或 Esc 回到首页。</li>
  <li>多人对战：灰卡、锁、「暂未开放」；点击时卡片抖动，底部提示原因。</li>
  <li>未选曲时打开：自动模式置灰并写「先选择曲目」。现状是直接隐藏，其他卡片会挪位；置灰后五格位置固定。</li>
  <li>游玩中打开：现状按 Esc 不能关闭（本局已中止），所以底部写「请选择一项继续」，按 Esc 时提示条抖动。</li></ul>
  <div class="warn"><b>与现有代码的差异：</b>中途打开菜单会调用 <code>_interrupt_song</code>，且 <code>interrupted</code> 时只保留「返回」。要在暂停时显示五项，需要放开这条限制：自动模式改为从头自动演示本曲，设置和退出照常可用。</div>
  <h3>动画</h3><table><tr><th>动作</th><th>时长</th><th>表现</th></tr>
  <tr><td>打开</td><td>0.26s</td><td>遮罩淡入到 80%（现状 68%，选曲页封面较亮需要更暗），左右边缘透出红 / 蓝光；标题下落；分隔线从中心向两侧展开，红蓝球分开；卡片每隔 0.08s 上浮就位</td></tr>
  <tr><td>瞄准</td><td>0.12s</td><td>卡片上浮 4px，边框全亮，图标放大 1.08，双点绕行；设置卡的齿轮转 45°</td></tr>
  <tr><td>按下</td><td>0.14s</td><td>缩放回弹并闪色，随后整页退场 0.2s 再执行（沿用 pending 机制）</td></tr>
  <tr><td>不可用</td><td>0.28s</td><td>左右抖动 3px，底部提示 1.6s</td></tr>
  <tr><td>切到设置</td><td>0.2s</td><td>首页左移淡出，子页从右侧滑入</td></tr>
  <tr><td>关闭</td><td>0.2s</td><td>卡片逆序下沉淡出，遮罩随后淡出</td></tr></table>
  <h3>实现提示</h3><ul><li>每张卡约 8 个图元，整页约 50 个。</li><li>遮罩边缘光用一张横向渐变贴图；其余都是纯色矩形加字图。</li></ul>`,

  result: `<h2>结算界面</h2><p>通关后，标题栏、精准度和判定统计从上到下垂直居中排列。按任意打拍键或轻点屏幕返回地图。</p>
  <p>通关后打开菜单时，隐藏结算，按从头开始时的暂停状态显示进度 0%、锁定的检查点卡和底部说明。关闭菜单后恢复结算。</p>
  <h3>布局</h3><ul>
  <li>标题栏复用暂停界面的布局，依次显示「通关！」、左红右蓝的分割线和曲名。</li>
  <li>精准度沿用 X-Accuracy（已乘 0.9875 的检查点次数次方），100% 时显示整数，其余值保留两位小数。精准度数字居中，百分号贴在右侧并与数字底边对齐。外圈 24 格以黑色为底，按精准度比例填色并泛光。</li>
  <li>判定统计以每项中文名称为居中基准，数字放在名称右侧。第一行是「稍快、完美、稍慢」，第二行是「提前、太快、太慢」，第三行显示已用检查点。</li></ul>
  <h3>判定颜色（与局内判定字一致）</h3><table><tr><th>结算项</th><th>局内文字</th><th>颜色</th></tr>
  <tr><td>稍快</td><td>稍快!</td><td><span class="sw" style="background:#FCFF4D"></span>#FCFF4D</td></tr>
  <tr><td>完美</td><td>完美!</td><td><span class="sw" style="background:#60FF4E"></span>#60FF4E</td></tr>
  <tr><td>稍慢</td><td>稍慢!</td><td><span class="sw" style="background:#FCFF4D"></span>#FCFF4D</td></tr>
  <tr><td>提前</td><td>太快!!</td><td><span class="sw" style="background:#FF0000"></span>#FF0000</td></tr>
  <tr><td>太快</td><td>太快!</td><td><span class="sw" style="background:#FF6F4E"></span>#FF6F4E</td></tr>
  <tr><td>太慢</td><td>太慢! + 太慢!!</td><td><span class="sw" style="background:#FF6F4E"></span>#FF6F4E</td></tr></table>
  <p>颜色和深色下投影沿用局内判定字。「太慢」合计 <code>very_late + too_late</code>，显示为「太慢!」的橙色。</p>
  <div class="warn"><b>旧存档</b>缺少判定快照。预览用「—」显示六项判定数、精准度和检查点次数。实装的 <code>_clear_result</code> 目前对缺失的六项判定数返回 0。</div>
  <h3>动画时间线</h3><table><tr><th>时刻</th><th>表现</th></tr>
  <tr><td>0–0.46s</td><td>遮罩淡入，标题下落，红蓝分割线从中间展开，曲名淡入</td></tr>
  <tr><td>0.6–1.5s</td><td>精准度从 0 减速递增，外圈按比例逐格点亮</td></tr>
  <tr><td>0.7s 起</td><td>六项判定按显示顺序每隔 0.06s 淡入，数字各用 0.45s 递增</td></tr>
  <tr><td>1.0s</td><td>开始接受返回输入</td></tr>
  <tr><td>1.55s</td><td>第三行检查点次数弹出</td></tr>
  <tr><td>返回时</td><td>0.2s 淡出，再回到地图</td></tr></table>
  <div class="warn"><b>建议（需改代码，按代码推断、未实机）：</b>现状进入通关页后，任意打拍键会立即回地图，没有保护时间（失败页有 1.68 秒动画保护）。最后一拍多按一下，结算会一闪而过。建议通关后 1 秒内忽略返回输入。</div>
  <h3>实现提示</h3><ul><li>数字沿用现有数字字图逐位排版（<code>Canvas.number</code>），递增时只换字图区域。</li></ul>`,

  calib: `<h2>校准界面</h2><p>跟随 130 BPM 的节拍按键，测量输入偏移。阶段依次为准备、采样、完成，另有过载和旁观两种状态。</p>
  <h3>布局</h3><ul>
  <li>准备页标题沿用暂停界面的居中样式与红蓝分隔线。</li>
  <li>准备页将 −10、−1、当前偏移、+1、+10 居中排成一行，下方显示「按任意键开始校准」。开始采样时显示表盘和公转双球。</li>
  <li>采样、完成、过载和旁观共用居中的表盘与信息面板。表盘中心为 (0.340, 0.500)，公转半径为 (0.112, 0.168)。</li>
  <li>偏移数值用标题字号，阶段标题、稳定度评级和步长数值用二级标题字号，采样、偏移、稳定度标签、单位和按键说明用正文字号。</li>
  <li>采样判定的节拍位置在表盘左右两侧（heading 为 0 与 π）。</li>
  <li>偏移按钮命中区均为 44×44 px，左上角依次为 (217, 224)、(273, 224)、(451, 224)、(507, 224)，对应 <code>CALIBRATION_OFFSET_BUTTONS</code>。</li></ul>
  <h3>交互</h3><ul>
  <li>准备：点击偏移按钮按标值调整，范围为 −999 至 +999 ms。按任意键开始采样。</li>
  <li>采样：15 格进度。满足「超过 10 个且稳定度 ≥ A」或「满 15 个且稳定度 ≥ D」即完成（沿用 <code>CalibrationRun</code>）。满 4 个样本后显示平均偏移和青色平均轴。</li>
  <li>离群点改为灰色空心方点。现状用红色，与红球和红色强调色容易混淆。</li>
  <li>过载提示用局内「按太快……」的紫色 #D958FF；按任意键重试。</li>
  <li>进入完成或过载 1 秒后接受按键（沿用 <code>continue_at</code>），下方居中的「按任意键返回」或「按任意键重试」同时淡入。</li>
  <li>「校准完成」随面板淡入时触发现有 <code>random.orb</code> 音效；稳定度 A 以上另有 <code>random.levelup</code>。过载闪光对应 <code>random.explode</code>。</li>
  <li>预览里按键或点击表盘时记录采样。</li></ul>
  <h3>动画</h3><table><tr><th>动作</th><th>时长</th><th>表现</th></tr>
  <tr><td>采样点</td><td>0.18s</td><td>在按下时刻的公转角弹出，回弹到原大小</td></tr>
  <tr><td>平均轴</td><td>连续</td><td>每帧向新角度靠拢（时间常数约 0.08s）</td></tr>
  <tr><td>偏移数值</td><td>0.15s</td><td>增加时新值从下方滚入，减少时从上方滚入</td></tr>
  <tr><td>阶段切换</td><td>0.12s + 0.2s</td><td>旧内容淡出，新内容从右侧滑入</td></tr>
  <tr><td>过载</td><td>0.5s</td><td>面板抖动，四周紫色闪光</td></tr></table>`,

  songs: `<h2>选曲界面</h2><p>左侧大封面，右侧每页四首（沿用 <code>SONG_PAGE_SIZE</code> = 4），底部是翻页和自动模式开关。</p>
  <h3>交互</h3><ul>
  <li>点击规则统一：点列表行或大封面都直接进入准备页，和现状一样只需点一次。</li>
  <li>键鼠 / 手柄：准星瞄到哪一行，左侧就显示哪首的大封面和信息。触屏没有悬停，左侧显示「上次游玩」。</li>
  <li>自动模式开关并排显示「关」和「开」。关闭时左格灰白高亮，开启时右格亮蓝。打开后每行显示 AUTO，大封面下写明「自动演示 · 不保存成绩」（<code>_save_run</code> 在自动模式下直接返回）。</li>
  <li>已通关 / 新曲读 <code>PROGRESS_STORE</code> 的 cleared；「最佳准度」显示最高 X-Accuracy，100% 时显示整数，其余值保留两位小数。只有 X-Score 的旧通关存档显示「—」，完成一局带准度的成绩后更新。</li>
  <li>到第一页或最后一页时翻页键置灰（现状是隐藏），点击会抖动并提示原因。</li>
  <li>空世界和加载失败沿用现有两条提示；加载失败改为底部红框提示条。</li></ul>
  <div class="warn"><b>建议（不在本次范围）：</b>准备页现在不能回到选曲，点错曲目只能回地图重走一遍。可以在准备页加「返回选曲」。</div>
  <h3>动画</h3><table><tr><th>动作</th><th>时长</th><th>表现</th></tr>
  <tr><td>进入</td><td>0.32s</td><td>世界名称从上方落下，大封面从左滑入，列表行每隔 0.06s 从右滑入，翻页与开关淡入</td></tr>
  <tr><td>瞄准行</td><td>0.12s</td><td>行上浮，边框提亮，小封面放大 1.08，双点绕行；左侧旧内容 0.09s 左移淡出，新内容 0.14s 从右滑入，封面扫过一道光</td></tr>
  <tr><td>翻页</td><td>0.16s + 0.26s</td><td>旧行依次左移淡出，新行依次从右滑入，数字页码更新</td></tr>
  <tr><td>开关</td><td>0.16s</td><td>高亮切换到当前状态，开启时 AUTO 标记和封面下方的自动演示说明淡入</td></tr>
  <tr><td>开局</td><td>0.14s + 0.3s</td><td>按压回弹后其他元素淡出，封面放大，进入准备页</td></tr></table>
  <h3>新增资源</h3><ul><li>封面图集：建议每首 128×128（预览按 52×52 像素风绘制后放大）。</li><li>作者字图行：加进 build_charts 生成的曲名字图。</li><li>曲目、作者、封面都是示例数据，不对应实际曲库。</li></ul>`,

  spec: `<h2>设计规范</h2><p>五个界面共用的颜色、字号、动效参数、图标和图元组成。</p>
  <h3>原则</h3><ul>
  <li>红与蓝来自双球：红蓝成对出现（分隔线两端、按钮绕行双点、强调色交替），紫色只在二者交汇处出现。</li>
  <li>沿用现有视觉：深蓝星空、像素字体、地砖角标、外框流动亮带。</li>
  <li>动画只用位移、缩放、透明度、着色、帧切换，都能用现有 <code>ParticleSurface</code> 每帧改变量实现。</li>
  <li>不可用的控件只置灰，不隐藏，并在点击时说明原因。</li></ul>`,
};

/* ---------- 页面框架：标签、状态条、缩放、输入 ---------- */
const SCREENS = {
  gear: { states: [['songs', '选曲页上的入口'], ['menu', '菜单已打开'], ['play', '游玩中 · 触屏长按']], mount: mountGear,
    caption: '键鼠模式下把鼠标当准星：悬停 = 瞄准，点击 = 按下。下方是各状态的单独陈列。' },
  pause: { states: [['play', '游玩中打开'], ['map', '未选曲时打开'], ['details', '设置子页']], mount: mountPause,
    caption: '点卡片看按压与退场；多人对战与未选曲时的自动模式不可用，点击会说明原因。Esc 可试关闭 / 返回。' },
  result: { states: [['normal', '示例成绩'], ['legacy', '旧存档（无统计）'], ['paused', '通关后暂停']], mount: mountResult,
    caption: '示例成绩有 96 次判定，用过 1 次检查点。' },
  calib: { states: [['ready', '准备'], ['sampling', '采样'], ['complete', '完成'], ['overload', '过载'], ['observing', '旁观']], mount: mountCalib,
    caption: '采样阶段可按空格或点击表盘手动采样（连按过快会触发过载）；准备阶段点击内侧按钮微调 1 ms，点击外侧按钮调整 10 ms。' },
  songs: { states: [['normal', '常规'], ['auto', '自动模式开'], ['empty', '本世界暂无谱面'], ['error', '谱面加载失败']], mount: mountSongs,
    caption: '悬停列表行切换左侧大封面；点击行或大封面进入准备页；可试翻页与自动模式开关。曲目、作者、封面为示例。' },
  spec: { states: [], mount: null, caption: '' },
};

function show(screen, state) {
  const S = SCREENS[screen];
  G.screen = screen;
  G.state = state || (S.states[0] ? S.states[0][0] : '');
  clearScene();
  $$('.tab').forEach(t => t.classList.toggle('on', t.dataset.screen === screen));
  const sb = $('#statebar');
  sb.innerHTML = '';
  if (S.states.length) {
    sb.append(el('<span class="lab">状态</span>'));
    S.states.forEach(([k, name]) => {
      const b = el(`<button class="sbtn${k === G.state ? ' on' : ''}">${name}</button>`);
      b.onclick = () => show(screen, k);
      sb.append(b);
    });
    const re = el('<button class="sbtn">↻ 重播动画</button>');
    re.onclick = () => show(screen, G.state);
    sb.append(el('<span class="lab"></span>'), re);
  }
  $('#notes').innerHTML = NOTES[screen];
  $('#caption').textContent = S.caption;
  const isSpec = screen === 'spec';
  $('#stageBox').hidden = isSpec;
  $('#spec').hidden = !isSpec;
  if (isSpec) buildSpec();
  const gal = $('#gallery');
  gal.innerHTML = '';
  if (screen === 'gear') buildGallery();
  const layer = $('#layer');
  layer.innerHTML = '';
  layer.getAnimations({ subtree: false }).forEach(a => a.cancel());
  if (S.mount) S.mount(layer, G.state);
  after(1.2, drawHits);
  fit();
}

function drawHits() {
  const hl = $('#hitlayer');
  hl.innerHTML = '';
  hl.classList.toggle('on', G.hits);
  if (!G.hits) return;
  const sr = $('#stage').getBoundingClientRect(), k = sr.width / W;
  $$('#layer .hit').forEach(n => {
    if (n.closest('.gal')) return;
    const r = n.getBoundingClientRect();
    if (!r.width || getComputedStyle(n).display === 'none') return;
    const x = (r.left - sr.left) / k, y = (r.top - sr.top) / k, w = r.width / k, h = r.height / k;
    hl.append(el(`<div class="hb" style="left:${f1(x)}px;top:${f1(y)}px;width:${f1(w)}px;height:${f1(h)}px">`
      + `<span>(${(x / W).toFixed(3)}, ${(y / H).toFixed(3)})–(${((x + w) / W).toFixed(3)}, ${((y + h) / H).toFixed(3)})</span></div>`));
  });
}

function fit() {
  const col = $('.stage-col');
  const avail = col.clientWidth;
  const maxH = Math.max(320, window.innerHeight - 190);
  let k = Math.min(avail / W, maxH / H, 1.6);
  k = Math.max(.45, Math.floor(k * 40) / 40);
  G.k = k;
  const bx = $('#stageBox');
  bx.style.width = W * k + 'px';
  bx.style.height = H * k + 'px';
  $('#stage').style.transform = `scale(${k})`;
}

function setupControls() {
  $$('.tab').forEach(t => { t.onclick = () => show(t.dataset.screen); });
  const seg = (id, fn) => $$(`#${id} button`).forEach(b => {
    b.onclick = () => { $$(`#${id} button`).forEach(x => x.classList.toggle('on', x === b)); fn(b.dataset.v); };
  });
  seg('segInput', v => {
    G.input = v;
    $('#stage').classList.toggle('pc', v === 'pc');
    $('#xhair').classList.remove('on');
    show(G.screen, G.state);
  });
  seg('segRate', v => { G.rate = parseFloat(v); });
  seg('segHit', v => { G.hits = v === '1'; drawHits(); });

  const stage = $('#stage'), xh = $('#xhair');
  const toStage = e => { const r = stage.getBoundingClientRect(), k = r.width / W; return [(e.clientX - r.left) / k, (e.clientY - r.top) / k]; };
  stage.addEventListener('pointermove', e => {
    if (G.input !== 'pc') return;
    const [x, y] = toStage(e);
    xh.style.transform = `translate(${f1(x)}px,${f1(y)}px)`;
    xh.classList.add('on');
  });
  stage.addEventListener('pointerleave', () => xh.classList.remove('on'));
  stage.addEventListener('pointerdown', e => {
    if (G.input !== 'touch') return;
    const [x, y] = toStage(e);
    const r = el(`<div class="ripple" style="left:${f1(x)}px;top:${f1(y)}px"></div>`);
    stage.append(r);
    setTimeout(() => r.remove(), 600);
  });
  stage.addEventListener('click', e => {
    if (e.target.closest('.hit')) return;
    if (G.keyHandler) G.keyHandler({ key: 'Click' });
  });
  document.addEventListener('keydown', e => {
    if (e.repeat) return;
    if (e.key === ' ' || e.key === 'Escape') e.preventDefault();
    if (G.keyHandler && $('#spec').hidden) G.keyHandler(e);
  });
  window.addEventListener('resize', () => { fit(); after(.1, drawHits); });
  G.tickers.add(t => orbitDots(t));
  let hn = 0;
  G.tickers.add(() => { if (G.hits && ++hn % 20 === 0) drawHits(); });
}

/* ---------- 启动 ---------- */
Sky.init();
setupControls();
// 记录像素字体是否载入成功（file:// 打开时浏览器可能拦截字体，界面会退回系统字体）
document.fonts.load('16px Terrarum')
  .then(list => { document.documentElement.dataset.font = list.length ? 'ok' : 'none'; })
  .catch(() => { document.documentElement.dataset.font = 'error'; })
  .finally(() => show('pause', 'play'));
requestAnimationFrame(loop);
