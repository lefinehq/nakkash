// The title videos, ported from delight/title-ab/rt.js (R2, picked 2026-12-19). <Title> (components/site/title.tsx)
// renders a box per render; this module, loaded when a title first comes into view, finds every box on the page.
//
// - Nothing loads until a box nears the viewport: the <video> is made then, with its sources (metadata first).
// - A box plays once when 40 % of it is in view, then holds its last frame; a box that leaves mid-play pauses and
//   resumes when it comes back. A subtitle (data-after) starts when its main render has finished.
// - Boxes with data-sparks then keep live sparks crawling along the letters' outlines, drawn on a canvas over the
//   held title. Off-screen or in a hidden tab no spark starts, and the canvas stops once the last one has died out.
// - prefers-reduced-motion: reduce (or a file that will not play): the final-frame PNG, no video, no sparks.
// The box's mask (styles/titles.css) bounds what the video and the canvas can paint; the sparks are also clipped
// to the render's held glow, so they never draw where the title itself does not.
// - The neighbours enter with the title (2026-12-19): in each section, what is marked data-tt-in is held hidden
//   (styles/titles.css, html.tt-wait) until the main render starts playing, then keyed to its timeline, measured
//   on the video (content/titles.json: `start`, the letters appear; `settle`, they have landed): "lead" (the
//   eyebrow) rises just before the letters, "follow" and the children of "each" (the CTAs, the editor, the cards,
//   the steps) rise as the letters settle, 60 ms apart. Opacity, a few px of rise and a blur that clears, on the
//   nav's spring (critically damped, no bounce). If the render cannot play (still, error, or not started 1.2 s
//   after the section is on screen) everything shows at once.
// - A subtitle (data-after) starts so its letters land as the main render's settle, not after it has ended.
// window.__tt reads a box's state and sparks, and starts or stops new sparks, for checks.
import { spring } from './core.js';

const reduced = matchMedia('(prefers-reduced-motion: reduce)');
const S = new Map();
const G = new Map(); // .tt slot -> { els, state: 'wait' | 'run' | 'shown', timer }
let near, view, gio;
const SPR = spring(420, 41); // the nav panel's spring (behaviour/nav.js: k 420, c 40), damped to critical

// ---- the neighbours: one group per title, the [data-tt-in] elements of its section
const groupOf = (b) => G.get(b.closest('.tt'));
const showAll = (g) => { if (!g || g.state !== 'wait') return; g.state = 'shown'; for (const el of g.els) el.classList.add('tt-shown'); };
const rise = (el, delay, dy, blur) => el.animate(
  [{ opacity: 0, transform: `translateY(${dy}px)`, filter: `blur(${blur}px)` }, { opacity: 1, transform: 'none', filter: 'blur(0)' }],
  { duration: Math.max(SPR.ms, 420), delay, easing: SPR.ease, fill: 'backwards' });
const choreo = (b) => {
  const g = groupOf(b);
  if (!g || g.state !== 'wait') return;
  g.state = 'run'; clearTimeout(g.timer);
  const t = S.get(b).v.currentTime, at = (s) => Math.max(0, (s - t) * 1000);
  const lead = at(+b.dataset.start - 0.2), land = at(+b.dataset.settle - 0.45);
  let i = 0;
  for (const el of g.els) {
    if (el.dataset.ttIn === 'lead') rise(el, lead, 6, 4);
    else for (const c of el.dataset.ttIn === 'each' ? el.children : [el]) rise(c, land + Math.min(i++, 6) * 60, 12, 6);
    el.classList.add('tt-shown');
  }
};

// Source choice, done here and not by <source> order:
// - Chrome, Edge and Firefox play VP9 WebM with its alpha channel. Chrome on macOS also plays HEVC MP4 but drops
//   the HEVC alpha, so with the MP4 first Chrome would paint an opaque box.
// - Safari plays HEVC with alpha (hvc1). Recent Safari also answers "probably" for VP9 WebM yet ignores its alpha,
//   so every WebKit-only browser (Safari, and every browser on iOS) gets the MP4.
// The chosen file is the first <source>; the other stays second, so a decode error falls through.
const ua = navigator.userAgent;
const webkitOnly = /AppleWebKit\//.test(ua) && !/(Chrome|Chromium|Edg|OPR)\//.test(ua);
export const pick = (v, mp4Type) => {
  const vp9 = v.canPlayType('video/webm; codecs="vp09.00.10.08"'), mp4 = v.canPlayType(mp4Type);
  if (vp9 && !webkitOnly) return 'webm';
  if (mp4) return 'mp4';
  return vp9 ? 'webm' : 'mp4';
};
const url = (b, ext) => `/titles/${b.dataset.tt}.${ext}`;

const arm = (b, preload = 'metadata') => {
  const s = S.get(b);
  if (s.state !== 'idle') return;
  s.state = 'armed';
  const v = Object.assign(document.createElement('video'), { muted: true, playsInline: true, preload, disablePictureInPicture: true, tabIndex: -1 });
  v.setAttribute('aria-hidden', 'true');
  v.setAttribute('disableremoteplayback', '');
  const types = { webm: 'video/webm; codecs="vp9"', mp4: b.dataset.mp4Type }, first = pick(v, types.mp4);
  b.dataset.src = first;
  for (const k of first === 'webm' ? ['webm', 'mp4'] : ['mp4', 'webm']) v.append(Object.assign(document.createElement('source'), { src: url(b, k), type: types[k] }));
  v.addEventListener('ended', () => done(b));
  if (b.classList.contains('tt-main')) {
    v.addEventListener('playing', () => { choreo(b); cue(b); });
    v.addEventListener('timeupdate', () => cue(b));
  }
  v.addEventListener('error', () => still(b), true); // the last <source> failing fires on the <source>; capture it
  b.prepend(v);
  s.v = v;
};

// the final-frame PNG; resolves once decoded, so a swap never flashes empty
const png = (b) => {
  const s = S.get(b);
  if (!s.img) { s.img = Object.assign(new Image(), { alt: '', decoding: 'async', src: url(b, 'png') }); s.ready = s.img.decode().catch(() => {}); }
  return s.ready;
};
const showPng = (b) => png(b).then(() => { const s = S.get(b); if (!s.img.isConnected) b.append(s.img); b.classList.add('tt-still'); });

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
  s.state = s.ratio < 0.4 ? 'spark-paused' : 'sparking';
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

// reduced motion (or a file that will not play): the PNG, no video, no download
const still = (b) => {
  const s = S.get(b);
  if (s.state === 'still') return;
  s.state = 'still';
  showAll(groupOf(b));
  if (s.v) { s.v.pause(); s.v.replaceChildren(); s.v.removeAttribute('src'); s.v.load(); } // drops the resource and any decoder
  if (s.sp) { cancelAnimationFrame(s.sp.raf); s.sp.canvas.remove(); s.sp = null; }
  // a lazy <img> right away: the box was empty until now, so there is nothing to flash, and an off-screen still is
  // not fetched or decoded until it nears the viewport
  if (!s.img) { s.img = Object.assign(new Image(), { alt: '', loading: 'lazy', decoding: 'async', src: url(b, 'png') }); s.ready = Promise.resolve(); }
  if (!s.img.isConnected) b.append(s.img);
  b.classList.add('tt-still');
};

const byTt = (slug) => [...S.keys()].find((b) => b.dataset.tt === slug);
// a subtitle may start once its main render is far enough in that the subtitle's letters land as the main settles
const lag = (sub, main) => +main.dataset.settle - +sub.dataset.start;
const canStart = (b) => {
  const a = b.dataset.after && byTt(b.dataset.after);
  if (!a) return true;
  const m = S.get(a);
  return ['done', 'still', 'sparking', 'spark-paused'].includes(m.state) || (m.state === 'playing' && m.v.currentTime >= lag(b, a) - 0.02);
};
// on the main render's clock: start the subtitles that are due, and wake again when the next one is
const cue = (main) => {
  const m = S.get(main);
  for (const [n, t] of S) {
    if (n.dataset.after !== main.dataset.tt || t.state !== 'armed' && t.state !== 'idle' && t.state !== 'paused') continue;
    if (t.ratio >= 0.4 && canStart(n)) play(n);
    else if (m.state === 'playing') { clearTimeout(t.cue); t.cue = setTimeout(() => cue(main), Math.max(0, (lag(n, main) - m.v.currentTime) * 1000)); }
  }
};
const play = (b) => {
  const s = S.get(b);
  if (s.state === 'spark-paused') { s.state = 'sparking'; sparksGo(b, true); return; }
  if (s.state === 'idle') arm(b, 'auto');
  if ((s.state !== 'armed' && s.state !== 'paused') || !canStart(b)) return;
  s.state = 'playing';
  if ('sparks' in b.dataset) png(b); // the sparks trace the final frame: fetch it now, so it is decoded at the end
  s.v.play().catch(() => { if (s.state === 'playing') still(b); }); // autoplay refused (e.g. iOS Low Power Mode): the still
};
const pause = (b) => {
  const s = S.get(b);
  if (s.state === 'playing') { s.v.pause(); s.state = 'paused'; }
  else if (s.state === 'sparking') { s.state = 'spark-paused'; sparksGo(b, false); }
};
// after `ended` the video keeps its last frame painted (no loop, no seek back). If the engine shows nothing then
// (no frame data, no size), the PNG of the same frame takes its place.
const done = (b) => {
  const s = S.get(b);
  if (s.state !== 'playing') return;
  s.state = 'done';
  if (s.v.readyState < 2 || !s.v.videoWidth) showPng(b);
  if ('sparks' in b.dataset) startSparks(b);
  for (const [n, t] of S) if (n.dataset.after === b.dataset.tt && t.ratio >= 0.4) play(n);
};
// Safari repaints a restored (bfcache) or long-hidden page's videos from their first frame, an empty title:
// finished titles switch to their PNG then, which is the same final frame
const holdAll = () => { for (const [b, s] of S) if (['done', 'sparking', 'spark-paused'].includes(s.state)) showPng(b); };

/** Finds the title boxes on the page not yet wired and starts watching them; safe to call once per <Title>. */
export function wireTitles() {
  const fresh = [...document.querySelectorAll('.tt-box')].filter((b) => !S.has(b));
  if (!fresh.length) return;
  if (!near) {
    addEventListener('pageshow', (e) => { if (e.persisted) holdAll(); });
    document.addEventListener('visibilitychange', () => {
      if (document.visibilityState === 'visible') holdAll();
      for (const [b, s] of S) if (s.state === 'sparking') sparksGo(b, true);
    });
    reduced.addEventListener('change', (e) => { if (e.matches) for (const b of S.keys()) still(b); });
    // near: fetch metadata a little ahead of the viewport; view: play at 40 %, pause when fully out
    near = new IntersectionObserver((es) => { for (const e of es) if (e.isIntersecting) { arm(e.target); near.unobserve(e.target); } }, { rootMargin: '25% 0px' });
    view = new IntersectionObserver((es) => {
      for (const e of es) {
        const b = e.target;
        S.get(b).ratio = e.isIntersecting ? e.intersectionRatio : 0;
        if (e.intersectionRatio >= 0.4) play(b); else if (!e.isIntersecting) pause(b);
      }
    }, { threshold: [0, 0.4] });
    // the failsafe: a section on screen whose render has not started in 1.2 s shows its neighbours at once
    gio = new IntersectionObserver((es) => {
      for (const e of es) {
        const g = G.get(e.target.closest('.tt')) ?? [...G.values()].find((x) => x.els.includes(e.target));
        if (e.isIntersecting && g && g.state === 'wait' && !g.timer) g.timer = setTimeout(() => showAll(g), 1200);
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
  for (const slot of document.querySelectorAll('.tt')) {
    if (G.has(slot)) continue;
    const els = [...(slot.closest('section') ?? slot.parentElement).querySelectorAll('[data-tt-in]')];
    G.set(slot, { els, state: 'wait', timer: 0 });
    if (reduced.matches) { showAll(G.get(slot)); continue; }
    gio.observe(slot); for (const el of els) gio.observe(el);
  }
  for (const b of fresh) {
    S.set(b, { state: 'idle', ratio: 0, v: null, img: null });
    if (reduced.matches) { still(b); continue; }
    near.observe(b); view.observe(b);
  }
}
