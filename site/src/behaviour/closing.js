// The closing call's round-2 behaviour (trial, 2026-12-20, components/site/closing.tsx), loaded when its part is first seen.
//
// wireLight (takes 4 and 8): the T2 "end" light. Its poster is the part's CSS background; here, unless the reader asked for
//   reduced motion, its 6 s loop is made (poster, muted, no autoplay attribute), played while it is on screen and paused
//   off it and in a hidden tab. It shows over the poster once it plays, so a slow or failed load changes nothing.
// wireRun (take 5): Railway's prompt, run. Once the terminal is half in view the command types itself, then the engine
//   (the hero's nakkash_web, in its own worker) opens examples/launch.json, the very file the command names, and draws it
//   frame by frame into the film frame of the world above, at the frame's size. After one pass, 120 frames, the command's
//   real output shows (the ledger's line). The film loops while on screen. Under reduced motion, without workers or on
//   any error, the lines show and the frame holds the film's still, as without script.
//   The scene is public/engine/scenes/launch.json, a byte-for-byte copy of examples/launch.json (fetched, like the hero's
//   scenes: bundled into a script, its colours and font would read as the page's to the design guard).
import { reduced } from './core.js';

const cf = () => document.documentElement.dataset.cf;

export function wireLight(el, L) {
  if (el.__w || !/^[48]$/.test(cf() ?? '')) return;
  el.__w = true;
  let v = null, io = null;
  const make = () => {
    if (v || reduced.matches) return;
    v = document.createElement('video');
    v.className = 'el-v'; v.muted = true; v.loop = true; v.playsInline = true; v.preload = 'auto'; v.poster = L.poster;
    v.disablePictureInPicture = true; v.setAttribute('aria-hidden', 'true'); v.tabIndex = -1;
    for (const [src, type] of L.video) { const s = document.createElement('source'); s.src = src; s.type = type; v.append(s); }
    v.addEventListener('playing', () => el.classList.add('is-live'), { once: true });
    el.append(v);
  };
  const sync = (on) => { if (!v) return; if (on && !document.hidden && !reduced.matches) v.play().catch(() => {}); else v.pause(); };
  let on = false;
  io = new IntersectionObserver(([e]) => { on = e.isIntersecting; if (on) make(); sync(on); }, { rootMargin: '300px 0px' });
  io.observe(el);
  document.addEventListener('visibilitychange', () => sync(on));
  reduced.addEventListener('change', () => { if (reduced.matches && v) { v.pause(); v.remove(); v = null; el.classList.remove('is-live'); } else { make(); sync(on); } });
}

export function wireRun(T) {
  if (T.__w || cf() !== '5') return;
  T.__w = true;
  const sec = T.closest('.end'), face = sec.querySelector('.ew-face'), out = T.querySelector('.er-out'), cmd = T.querySelector('.er-in');
  const N = cmd.textContent.length;
  const S = (T.__run = { state: 'armed', typedMs: 0, readyMs: 0, frames: 0, drawMs: [] });
  if (reduced.matches || typeof Worker === 'undefined' || !('transferControlToOffscreen' in HTMLCanvasElement.prototype)) { S.state = 'still'; return; }
  sec.classList.add('run-armed');
  out.style.setProperty('--k', '2');
  const fail = (e) => { S.state = 'failed'; S.error = String(e?.message || e); sec.classList.add('run-done', 'run-still'); sec.classList.remove('run-armed'); };

  let vis = false;
  const seen = new IntersectionObserver(([e]) => { vis = e.isIntersecting; if (e.intersectionRatio >= 0.5 && S.state === 'armed') { S.state = 'typing'; type(); } if (vis) kick(); }, { threshold: [0, 0.5, 1] });
  seen.observe(T);
  document.addEventListener('visibilitychange', () => kick());

  const wait = (ms) => new Promise((r) => setTimeout(r, ms));
  async function type() {
    const t0 = performance.now();
    await wait(380);
    for (let k = 3; k <= N; k++) {
      out.style.setProperty('--k', String(k));
      await wait(k === 9 ? 120 : 22 + ((k * 37) % 23));
    }
    S.typedMs = Math.round(performance.now() - t0);
    await wait(260);
    sec.classList.add('run-go');
    run().catch(fail);
  }

  let w = null, info = null, busy = false, t0 = 0, raf = 0, shown = -1, done = false, paused = 0, pausedAt = 0;
  const call = (msg, transfer) => new Promise((res, rej) => {
    const on = ({ data: m }) => { if (m.type === 'error') { w.removeEventListener('message', on); rej(new Error(m.message)); } else if (m.type === (msg.type === 'init' ? 'ready' : 'drawn')) { w.removeEventListener('message', on); res(m); } };
    w.addEventListener('message', on); w.postMessage(msg, transfer || []);
  });
  async function run() {
    const t = performance.now();
    const cv = face.querySelector('canvas');
    const dpr = Math.min(2, devicePixelRatio || 1);
    const scale = Math.min(1, Math.max(0.25, Math.ceil(((face.clientWidth || 480) * dpr) / 1920 / 0.125) * 0.125));
    const text = await (await fetch('/engine/scenes/launch.json')).text();
    w = new Worker('/engine/worker.js', { type: 'module' });
    w.addEventListener('error', fail);
    const off = cv.transferControlToOffscreen();
    info = await call({ type: 'init', canvas: off, text, scale }, [off]);
    S.readyMs = Math.round(performance.now() - t); S.scale = scale; S.state = 'playing';
    t0 = performance.now(); kick();
  }
  function kick() { if (!raf && info) raf = requestAnimationFrame(tick); }
  async function tick(now) {
    raf = 0;
    if (!vis || document.hidden) { if (!pausedAt) pausedAt = now; return; }
    if (pausedAt) { paused += now - pausedAt; pausedAt = 0; }
    const f = Math.floor(((now - t0 - paused) / 1000) * info.fps);
    const fr = f % info.frames;
    if (fr !== shown && !busy) {
      busy = true;
      try { const m = await call({ type: 'frame', frame: fr }); S.frames++; S.drawMs.push(+m.ms.toFixed(2)); if (S.drawMs.length > 60) S.drawMs.shift(); shown = fr; if (S.frames === 1) sec.classList.add('run-lit'); } catch (e) { fail(e); return; } finally { busy = false; }
    }
    if (!done && f >= info.frames) { done = true; S.state = 'looping'; sec.classList.add('run-done'); }
    raf = requestAnimationFrame(tick);
  }
}

// wireCopyPill (round 3, takes 7 and 8, components/site/footer.tsx): lué.studio's copy pill, measured there on 2026-12-20
//   (reports/nakkash-landing/cta-footer/round3/measure.md). A click copies; the words swap: the old ones shrink to 0.7,
//   blur to 4 px and fade, the new ones come from 1.5 and 4 px blur; the pill's width follows the words; all on one
//   spring (670 ms, 3 % overshoot, styles/site.css --lue-spring), the blur on 200 ms ease-in-out. It swaps back after 2 s.
//   The pill rests at Lué's 200 px; the copied width is the new words' width plus its padding, measured here once the
//   font is in. Under reduced motion the words only cross-fade and the width stays (styles/site.css).
export function wireCopyPill(el) {
  if (el.__w) return;
  el.__w = true;
  const b = el.querySelector('.fp-b');
  // the words' own width (the span spans the pill), plus Lué's measured padding: 200 px rest, 130.6 px around "Copied"
  const r = document.createRange();
  const fit = () => { r.selectNodeContents(b); const k = parseFloat(getComputedStyle(b).scale) || 1; el.style.setProperty('--fp-done', `${Math.ceil(r.getBoundingClientRect().width / k) + 2 * 32}px`); }; // measured at rest, where the words wait at 1.5
  fit();
  document.fonts?.ready.then(fit);
  let t = 0;
  el.addEventListener('click', async () => {
    try { await navigator.clipboard.writeText(el.dataset.cmd); } catch {}
    el.classList.add('is-copied');
    clearTimeout(t);
    t = setTimeout(() => el.classList.remove('is-copied'), 2000);
  });
}
