// The page titles (T3 + the live sparks, picked 2026-12-20: "t3 ama elektrik loopu olmalı", the loop being the sparks
// the site already had). <Title> (components/site/title.tsx) renders a box per render; this module, loaded when a
// title first comes into view, finds every box on the page. Before 2026-12-20 each title entered as a video (R2);
// playing those videos held the whole page at 30 Hz, so the title is now its render's final frame (the PNG), entered
// by the Web Animations API on the site's own clock. The videos stay in public/titles/ for now, unused.
//
// - The PNGs load when a title nears the viewport (25 % ahead) and are decoded before anything moves.
// - The entrance, once 40 % of the title is in view (title-fit take t3, "depth settle"): the head (eyebrow and
//   title, the hero's copy) arrives as one piece, from scale 1.04 and an 8 px blur to rest, on the nav's spring;
//   then one ice sweep runs inside the glyphs, left to right, the main render first and its subtitle after. The
//   rest of the section's neighbours (data-tt-in "follow" and the children of "each") rise as the head lands,
//   60 ms apart.
// - Boxes with data-sparks then keep live sparks crawling along the letters' outlines, drawn on a canvas over the
//   title. Off screen or in a hidden tab no spark starts, and the canvas stops once the last one has died out.
// - prefers-reduced-motion: reduce (or a PNG that will not decode): the settled title, nothing moves, no sparks.
//   A section on screen whose title has not entered 1.6 s later shows everything at once.
// The box's mask (styles/titles.css) bounds what the title, its sweep and the canvas can paint; the sparks are also
// clipped to the render's held glow.
// window.__tt reads a box's state and sparks, and starts or stops new sparks, for checks.
import { spring } from './core.js';

const reduced = matchMedia('(prefers-reduced-motion: reduce)');
const S = new Map(); // .tt-box -> { state: 'idle' | 'loading' | 'ready' | 'in' | 'sparking' | 'spark-paused' | 'still', ratio, img, ready, sp }
const G = new Map(); // .tt slot -> { boxes, els, state: 'wait' | 'run' | 'shown', timer, ratio }
let near, view, gio;
const SPR = spring(420, 41); // the nav panel's spring (behaviour/nav.js: k 420, c 40), damped to critical
const T = Math.max(SPR.ms, 550); // one duration for the head and its neighbours (--t-spring, .55 s)
try { CSS.registerProperty({ name: '--tt-p', syntax: '<length>', inherits: false, initialValue: '0px' }); } catch {}

// the final-frame PNG's URL, versioned (content/asset.ts via components/site/title.tsx); the videos by name
const url = (b, ext) => (ext === 'png' && b.dataset.src) || `/titles/${b.dataset.tt}.${ext}`;
// the final-frame PNG; resolves once decoded, so the entrance never starts on an empty box
const png = (b) => {
  const s = S.get(b);
  if (!s.img) { s.img = Object.assign(new Image(), { alt: '', decoding: 'async', src: url(b, 'png') }); s.ready = s.img.decode().then(() => true, () => false); }
  return s.ready;
};
const put = (b) => { const s = S.get(b); if (!s.img.isConnected) b.prepend(s.img); b.classList.add('tt-still'); };

// ---- the neighbours
const showAll = (g) => {
  if (!g || g.state === 'shown') return;
  g.state = 'shown'; clearTimeout(g.timer);
  for (const el of g.els) el.classList.add('tt-shown');
  for (const b of g.boxes) { const s = S.get(b); if (s.state !== 'still') png(b).then(() => { put(b); if (s.state !== 'still' && 'sparks' in b.dataset && !s.sp) startSparks(b); }); }
};
const rise = (el, delay, dy, blur) => el.animate(
  [{ opacity: 0, transform: `translateY(${dy}px)`, filter: `blur(${blur}px)` }, { opacity: 1, transform: 'none', filter: 'blur(0)' }],
  { duration: T, delay, easing: SPR.ease, fill: 'backwards' });
// geometry of a box's ink in CSS px (content/titles.json through the box's custom properties)
const ink = (b) => {
  const st = getComputedStyle(b), k = b.getBoundingClientRect().width / +st.getPropertyValue('--w');
  return { L: +st.getPropertyValue('--il') * k, R: +st.getPropertyValue('--ir') * k };
};

const enter = (g) => {
  if (g.state !== 'wait') return;
  g.state = 'run'; clearTimeout(g.timer);
  const t0 = 80, slot = g.boxes[0].closest('.tt');
  const head = slot.closest('.sec-head, .hero-copy') ?? slot.parentElement;
  head.animate([{ opacity: 0, transform: 'scale(1.04)', filter: 'blur(8px)' }, { opacity: 1, transform: 'none', filter: 'blur(0)' }], { duration: T, delay: t0, easing: SPR.ease, fill: 'backwards' });
  g.boxes.forEach((b, j) => {
    const s = S.get(b), { L, R } = ink(b), soft = Math.max(36, (R - L) * 0.14), d = t0 + T * 0.7 + j * T * 0.3;
    put(b); s.state = 'in';
    const trail = document.createElement('i');
    trail.className = 'tt-trail';
    trail.style.cssText = `--tt-src:url("${url(b, 'png')}");--tt-s:${soft}px;--tt-t:${soft * 2.6}px`;
    b.append(trail);
    trail.animate([{ '--tt-p': `${L}px` }, { '--tt-p': `${R + soft * 2.6}px` }], { duration: T * 1.4, delay: d, easing: SPR.ease, fill: 'both' });
    trail.animate([{ opacity: 0 }, { opacity: 0.8, offset: 0.15 }, { opacity: 0.8, offset: 0.7 }, { opacity: 0 }], { duration: T * 1.4, delay: d, easing: 'linear', fill: 'both' })
      .finished.then(() => { trail.remove(); if (s.state === 'in') { if ('sparks' in b.dataset) startSparks(b); else s.state = 'done'; } }, () => {});
  });
  let i = 0;
  for (const el of g.els) {
    if (!head.contains(el) || el.dataset.ttIn === 'each') for (const c of el.dataset.ttIn === 'each' ? el.children : [el]) rise(c, t0 + T * 0.6 + Math.min(i++, 6) * 60, 12, 6);
    el.classList.add('tt-shown');
  }
};
// a group enters once its PNGs are decoded and its main box is 40 % in view
const tryEnter = (g) => {
  if (g.state !== 'wait' || g.ratio < 0.4) return;
  if (g.boxes.every((b) => S.get(b).state === 'ready')) enter(g);
};
const load = (g) => {
  for (const b of g.boxes) {
    const s = S.get(b);
    if (s.state !== 'idle') continue;
    s.state = 'loading';
    png(b).then((ok) => { if (s.state !== 'loading') return; if (!ok) { still(b); showAll(g); return; } s.state = 'ready'; tryEnter(g); });
  }
};

// ---- live sparks: after the entrance, small sparks crawl along the letters' outlines, drawn each frame on a canvas
// over the held title, so they never repeat and nothing is left on screen: every frame is cleared first and a spark
// past its life is dropped. The outline is the edge of the letters' faces (opaque and bright) in the final-frame
// PNG, traced by marching squares. Sparks start as a Poisson process (11-16 a second per title); each runs 10-24 px
// along an outline at its own speed and direction for 120-450 ms, jittering across the edge, now and then with a
// small fork; sometimes a short arc jumps a gap between two letters instead. Colours: R2's, ice glow and white core
// (hue 254°, within the site's one hue; the held glow of the renders sits at --hue-hi).
const SPARK = { glow: '46,155,255', core: '242,250,255' };
const rnd = (a, b) => a + Math.random() * (b - a);
const outline = (img) => {
  const W = img.naturalWidth, H = img.naturalHeight, k = 2, gw = Math.ceil(W / k), gh = Math.ceil(H / k);
  const c = document.createElement('canvas'); c.width = W; c.height = H;
  const g = c.getContext('2d', { willReadFrequently: true }); g.drawImage(img, 0, 0);
  const d = g.getImageData(0, 0, W, H).data, f = new Float32Array(gw * gh);
  let gl = W, gt = H, gr = 0, gb = 0; // the held glow's box (alpha > 3), the sparks' clip
  for (let y = 0; y < H; y++) for (let x = 0; x < W; x++) if (d[(y * W + x) * 4 + 3] > 3) { if (x < gl) gl = x; if (x >= gr) gr = x + 1; if (y < gt) gt = y; if (y >= gb) gb = y + 1; }
  for (let y = 0; y < gh; y++) for (let x = 0; x < gw; x++) {
    const i = (Math.min(H - 1, y * k) * W + Math.min(W - 1, x * k)) * 4;
    f[y * gw + x] = d[i + 3] > 230 ? (0.299 * d[i] + 0.587 * d[i + 1] + 0.114 * d[i + 2]) / 255 : 0;
  }
  const T = 0.8, at = (x, y) => f[y * gw + x];
  // edge ids: horizontal edge (x,y)-(x+1,y) = 2(y*gw+x), vertical edge (x,y)-(x,y+1) = 2(y*gw+x)+1
  const pt = new Map(), nb = new Map();
  const cross = (e) => {
    if (pt.has(e)) return;
    const n = e >> 1, x = n % gw, y = (n - x) / gw, v = e & 1;
    const a = at(x, y), b = v ? at(x, y + 1) : at(x + 1, y), t = Math.min(1, Math.max(0, (T - a) / (b - a || 1e-6)));
    pt.set(e, v ? [x * k, (y + t) * k] : [(x + t) * k, y * k]);
  };
  const link = (e1, e2) => { cross(e1); cross(e2); (nb.get(e1) || nb.set(e1, []).get(e1)).push(e2); (nb.get(e2) || nb.set(e2, []).get(e2)).push(e1); };
  const SEG = [[], [[3, 2]], [[2, 1]], [[3, 1]], [[0, 1]], [[3, 0], [2, 1]], [[0, 2]], [[3, 0]], [[3, 0]], [[0, 2]], [[3, 2], [0, 1]], [[0, 1]], [[3, 1]], [[2, 1]], [[3, 2]], []];
  for (let y = 0; y < gh - 1; y++) for (let x = 0; x < gw - 1; x++) {
    const cs = (at(x, y) > T) << 3 | (at(x + 1, y) > T) << 2 | (at(x + 1, y + 1) > T) << 1 | (at(x, y + 1) > T);
    if (!cs || cs === 15) continue;
    const E = [2 * (y * gw + x), 2 * (y * gw + x + 1) + 1, 2 * ((y + 1) * gw + x), 2 * (y * gw + x) + 1]; // top right bottom left
    for (const [a, b] of SEG[cs]) link(E[a], E[b]);
  }
  const seen = new Set(), paths = [];
  const face = (x, y) => { const gx = Math.round(x / k), gy = Math.round(y / k); return gx >= 0 && gy >= 0 && gx < gw && gy < gh && at(gx, gy) > T; };
  for (const e0 of nb.keys()) {
    if (seen.has(e0)) continue;
    const P = [pt.get(e0)]; seen.add(e0);
    let prev = -1, cur = e0;
    for (;;) {
      const nx = (nb.get(cur) || []).find((e) => e !== prev && !seen.has(e));
      if (nx === undefined) break;
      seen.add(nx); P.push(pt.get(nx)); prev = cur; cur = nx;
    }
    // resample every 2 px, keep outlines long enough to crawl on
    const R = [P[0]]; let acc = 0;
    for (let i = 1; i < P.length; i++) { acc += Math.hypot(P[i][0] - P[i - 1][0], P[i][1] - P[i - 1][1]); if (acc >= 2) { R.push(P[i]); acc = 0; } }
    if (R.length < 20) continue;
    const closed = Math.hypot(R[0][0] - R[R.length - 1][0], R[0][1] - R[R.length - 1][1]) < 4;
    // normals point out of the face, so a spark sits on the rim and the glow, not on the white face where it vanishes
    const N = R.map((p, i) => {
      const a = R[Math.max(0, i - 2)], b = R[Math.min(R.length - 1, i + 2)], dx = b[0] - a[0], dy = b[1] - a[1], l = Math.hypot(dx, dy) || 1;
      const nx = -dy / l, ny = dx / l;
      return face(p[0] + nx * 4, p[1] + ny * 4) && !face(p[0] - nx * 4, p[1] - ny * 4) ? [-nx, -ny] : [nx, ny];
    });
    paths.push({ p: R, n: N, closed });
  }
  // a coarse grid of outline points, to find a neighbouring letter's outline for an arc
  const grid = new Map(), G = 24;
  paths.forEach((o, ci) => { for (let i = 0; i < o.p.length; i += 3) { const key = `${Math.floor(o.p[i][0] / G)},${Math.floor(o.p[i][1] / G)}`; (grid.get(key) || grid.set(key, []).get(key)).push([ci, i]); } });
  return { W, H, paths, grid, G, clip: [gl, gt, gr - gl, gb - gt], total: paths.reduce((s, o) => s + o.p.length, 0) };
};
const wrap = (o, i) => { const L = o.p.length; i = Math.round(i); return o.closed ? ((i % L) + L) % L : Math.max(0, Math.min(L - 1, i)); };
const spawn = (sp, now) => {
  const ol = sp.ol;
  // a start point weighted by outline length
  let r = Math.random() * ol.total, ci = 0;
  while (r >= ol.paths[ci].p.length) r -= ol.paths[ci++].p.length;
  const o = ol.paths[ci], i = Math.floor(r);
  if (Math.random() < 0.1) {
    // an arc across a gap to another letter's outline, 10-40 px away
    const [x, y] = o.p[i], cands = [];
    for (let gx = -2; gx <= 2; gx++) for (let gy = -2; gy <= 2; gy++) for (const [cj, j] of ol.grid.get(`${Math.floor(x / ol.G) + gx},${Math.floor(y / ol.G) + gy}`) || []) {
      if (cj === ci) continue;
      const q = ol.paths[cj].p[j], dd = Math.hypot(q[0] - x, q[1] - y);
      if (dd > 10 && dd < 40) cands.push(q);
    }
    if (cands.length) { sp.list.push({ kind: 'arc', a: [x, y], b: cands[Math.floor(Math.random() * cands.length)], born: now, life: rnd(80, 180) }); return; }
  }
  sp.list.push({ kind: 'crawl', o, i, dir: Math.random() < 0.5 ? -1 : 1, v: rnd(60, 360) / 2, len: rnd(10, 24) / 2, amp: rnd(1.5, 3.5), lift: rnd(2.5, 5), born: now, life: rnd(120, 450),
    fork: Math.random() < 0.3 ? { at: Math.random(), len: rnd(5, 12), side: Math.random() < 0.5 ? -1 : 1 } : null });
};
const jag = (ctx, pts) => { ctx.moveTo(pts[0][0], pts[0][1]); for (let i = 1; i < pts.length; i++) ctx.lineTo(pts[i][0], pts[i][1]); };
const shape = (z, now) => {
  if (z.kind === 'arc') {
    const [ax, ay] = z.a, [bx, by] = z.b, dx = bx - ax, dy = by - ay, l = Math.hypot(dx, dy), nx = -dy / l, ny = dx / l, n = 6, P = [];
    for (let k = 0; k <= n; k++) { const t = k / n, j = k && k < n ? rnd(-0.18, 0.18) * l : 0; P.push([ax + dx * t + nx * j, ay + dy * t + ny * j]); }
    return [P];
  }
  const o = z.o, head = z.i + z.dir * z.v * (now - z.born) / 1000, n = Math.max(3, Math.round(z.len)), P = [];
  for (let k = 0; k <= n; k++) {
    const q = wrap(o, head - z.dir * z.len * (k / n)), [x, y] = o.p[q], [nx, ny] = o.n[q], j = z.lift + (k && k < n ? rnd(-z.amp, z.amp) : rnd(-0.5, 0.5));
    P.push([x + nx * j, y + ny * j]);
  }
  const out = [P];
  if (z.fork) {
    const q = wrap(o, head - z.dir * z.len * z.fork.at), [x, y] = o.p[q], [nx, ny] = o.n[q], F = [[x + nx * z.lift, y + ny * z.lift]];
    for (let k = 1; k <= 3; k++) { const s = z.lift + z.fork.len * k / 3; F.push([x + nx * s + rnd(-2, 2), y + ny * s + rnd(-2, 2)]); }
    out.push(F);
  }
  return out;
};
const sparkFrame = (b) => {
  const sp = S.get(b).sp;
  if (!sp) return;
  const now = performance.now();
  if (sp.spawning) {
    if (sp.next < now - 250) sp.next = now; // back from a pause: no backlog
    while (sp.next <= now) { spawn(sp, now); sp.spawned++; sp.next += -Math.log(1 - Math.random()) * 1000 / sp.rate; }
  }
  sp.list = sp.list.filter((z) => now - z.born < z.life);
  const { ctx, canvas: c } = sp;
  ctx.setTransform(1, 0, 0, 1, 0, 0); ctx.clearRect(0, 0, c.width, c.height);
  if (sp.list.length) {
    const k = c.width / sp.ol.W;
    ctx.setTransform(k, 0, 0, k, 0, 0);
    ctx.save(); ctx.beginPath(); ctx.rect(...sp.ol.clip); ctx.clip();
    ctx.globalCompositeOperation = 'lighter'; ctx.lineJoin = 'round'; ctx.lineCap = 'round';
    for (const z of sp.list) {
      const u = (now - z.born) / z.life, env = Math.min(1, u / 0.18, (1 - u) / 0.3), a = Math.max(0, env) * rnd(0.6, 1), P = shape(z, now);
      for (const [w, col, al] of [[16, SPARK.glow, 0.16], [6, SPARK.glow, 0.55], [2.2, SPARK.core, 1]]) {
        ctx.beginPath(); for (const p of P) jag(ctx, p);
        ctx.lineWidth = w; ctx.strokeStyle = `rgba(${col},${(al * a).toFixed(3)})`; ctx.stroke();
      }
      // a hot point where the spark is: its head, or both ends of an arc
      for (const [x, y] of z.kind === 'arc' ? [P[0][0], P[0][P[0].length - 1]] : [P[0][0]]) {
        ctx.beginPath(); ctx.arc(x, y, 4.5, 0, 6.2832); ctx.fillStyle = `rgba(${SPARK.glow},${(0.35 * a).toFixed(3)})`; ctx.fill();
        ctx.beginPath(); ctx.arc(x, y, 1.8, 0, 6.2832); ctx.fillStyle = `rgba(${SPARK.core},${a.toFixed(3)})`; ctx.fill();
      }
    }
    ctx.restore();
  }
  sp.drawn = sp.list.length;
  if (!sp.spawning && !sp.list.length) { sp.raf = 0; return; } // all gone and the canvas cleared: stop until resumed
  sp.raf = requestAnimationFrame(() => sparkFrame(b));
};
const sparksGo = (b, on) => {
  const sp = S.get(b).sp;
  if (!sp) return;
  sp.spawning = on && document.visibilityState === 'visible';
  if (sp.spawning) sp.next = performance.now() + -Math.log(1 - Math.random()) * 1000 / sp.rate;
  if (!sp.raf) sp.raf = requestAnimationFrame(() => sparkFrame(b));
};
const startSparks = (b) => {
  const s = S.get(b);
  s.state = s.ratio > 0 ? 'sparking' : 'spark-paused';
  png(b).then(() => {
    if (!s.state.startsWith('spark')) return;
    let ol; try { ol = outline(s.img); } catch { return; }
    if (!ol.paths.length) return;
    const canvas = document.createElement('canvas');
    b.append(canvas);
    const fit = () => { const r = b.getBoundingClientRect(), d = devicePixelRatio || 1; canvas.width = Math.round(r.width * d); canvas.height = Math.round(r.height * d); };
    fit(); new ResizeObserver(fit).observe(b);
    s.sp = { ol, canvas, ctx: canvas.getContext('2d'), rate: rnd(11, 16), list: [], spawned: 0, drawn: 0, spawning: false, raf: 0, next: 0 };
    sparksGo(b, s.state === 'sparking');
  });
};

// reduced motion (or a PNG that will not decode): the settled title, no animation, no sparks
const still = (b) => {
  const s = S.get(b);
  if (s.state === 'still') return;
  s.state = 'still';
  const g = G.get(b.closest('.tt')); if (g) showAll(g);
  if (s.sp) { cancelAnimationFrame(s.sp.raf); s.sp.canvas.remove(); s.sp = null; }
  b.querySelector('.tt-trail')?.remove();
  // a lazy <img>: an off-screen still is not fetched or decoded until it nears the viewport
  if (!s.img) { s.img = Object.assign(new Image(), { alt: '', loading: 'lazy', decoding: 'async', src: url(b, 'png') }); s.ready = Promise.resolve(true); }
  put(b);
};

/** Finds the title boxes on the page not yet wired and starts watching them; safe to call once per <Title>. */
export function wireTitles() {
  const fresh = [...document.querySelectorAll('.tt-box')].filter((b) => !S.has(b));
  if (!fresh.length) return;
  if (!near) {
    document.addEventListener('visibilitychange', () => { for (const [b, s] of S) if (s.state === 'sparking') sparksGo(b, true); });
    reduced.addEventListener('change', (e) => { if (e.matches) for (const b of S.keys()) still(b); });
    // near: load the PNGs a little ahead of the viewport; view: enter at 40 %, sparks only while on screen
    near = new IntersectionObserver((es) => { for (const e of es) if (e.isIntersecting) { const g = G.get(e.target); if (g) load(g); near.unobserve(e.target); } }, { rootMargin: '25% 0px' });
    view = new IntersectionObserver((es) => {
      for (const e of es) {
        const b = e.target, s = S.get(b), g = G.get(b.closest('.tt'));
        s.ratio = e.isIntersecting ? e.intersectionRatio : 0;
        if (g && b === g.boxes[0]) { g.ratio = s.ratio; tryEnter(g); }
        if (s.state === 'sparking' && !e.isIntersecting) { s.state = 'spark-paused'; sparksGo(b, false); }
        else if (s.state === 'spark-paused' && e.isIntersecting) { s.state = 'sparking'; sparksGo(b, true); }
      }
    }, { threshold: [0, 0.4] });
    // the failsafe: a section on screen whose title has not entered in 1.6 s shows everything at once
    gio = new IntersectionObserver((es) => {
      for (const e of es) {
        const g = G.get(e.target.closest('.tt')) ?? [...G.values()].find((x) => x.els.includes(e.target));
        if (e.isIntersecting && g && g.state === 'wait' && !g.timer) g.timer = setTimeout(() => showAll(g), 1600);
      }
    });
    window.__tt = {
      group: (slot) => { const g = G.get(slot); return g && { state: g.state, n: g.els.length }; },
      boxes: () => [...S.keys()], state: (b) => S.get(b)?.state,
      sparks: (b) => { const sp = S.get(b)?.sp; return sp && { alive: sp.list.length, drawn: sp.drawn, spawned: sp.spawned, spawning: sp.spawning, running: !!sp.raf, clip: sp.ol.clip, w: sp.canvas.width, h: sp.canvas.height }; },
      spawn: (on) => { for (const [b, s] of S) if (s.state === 'sparking') sparksGo(b, on); },
    };
  }
  document.documentElement.classList.add('tt-on');
  for (const b of fresh) S.set(b, { state: 'idle', ratio: 0, img: null, ready: null, sp: null });
  for (const slot of document.querySelectorAll('.tt')) {
    if (G.has(slot)) continue;
    const els = [...(slot.closest('section') ?? slot.parentElement).querySelectorAll('[data-tt-in]')];
    const g = { boxes: [...slot.querySelectorAll('.tt-box')], els, state: 'wait', timer: 0, ratio: 0 };
    G.set(slot, g);
    if (reduced.matches) { for (const b of g.boxes) still(b); showAll(g); continue; }
    near.observe(slot);
    gio.observe(slot); for (const el of els) gio.observe(el);
    for (const b of g.boxes) view.observe(b);
  }
}
