// Ported from delight/d2b/live.js (2026-12-19). The module now exports start(player), which the hero's editor
// component calls when the player first comes into view; everything below ran at module load in the preview.
// The playable hero (d2d): nakkash's engine (wasm) in four workers, one stage and three variants.
// The main thread runs the clock and the UI; every frame is drawn off-thread into an OffscreenCanvas.
// One stage, two control sets: A (d2b) a floating bar, B (d2e) everything on the stage. Same behaviour underneath:
// click the text on the stage to edit it (its box is measured from the engine's own pixels), drag sideways to scrub,
// Vary opens a filmstrip, a pick flies to the stage, Z undoes. Keys: Space, arrows (Shift = 1 s), V, 1-3, Z, Esc, Enter.
import { reduced, toast } from './core.js';

export function start(P) {
  if (P.__wired) return;
  P.__wired = true;
  const $ = (id) => document.getElementById(id);
  // The engine is served from public/engine/ (worker, wasm pkg, scenes), outside the hashed build.
  const U = (p) => `/${p}`;
  const stage = $('stage'), input = $('field-in'), tbox = $('tbox'), tedit = $('tedit'), menu = $('scene-menu'), sbtn = $('scene-btn');
  const VER = P.dataset.ed;
  const EASE = 'cubic-bezier(.6,.6,0,1)';
  const ic = (n) => `<svg class="ic"><use href="#i-${n}"/></svg>`;
  // the scene -> the text layer the field edits and its text (public/engine/scenes: light cuts of the showcase films, 2026-12-20)
  const SCENES = { velo: ['label', 'Deploy'], solis: ['brand', 'Solis'], lumen: ['line', 'Consistent geometry'], koma: ['line', 'field instrument'], forma: ['name', 'Forma'] };
  const T0 = performance.now();
  // The layer the field edits is only on screen for part of the scene: read its span and hold the player inside it while editing.
  function spanOf(text, layerId) {
    try { const d = JSON.parse(text); const fps = d.fps || 30; const labels = d.labels || {};
      const dur = toF(d.dur, fps, labels); const L = d.layers.find((l) => l.id === layerId);
      if (!L || !L.span) return [0, dur];
      const [a, b] = L.span.split('-'); return [toF(a, fps, labels), Math.min(dur, toF(b, fps, labels))];
    } catch { return null; }
  }
  function toF(v, fps, labels) { v = String(v).trim(); if (labels[v]) v = labels[v]; const m = v.match(/^([\d.]+)\s*(s|f)?$/); if (!m) return 0; return m[2] === 'f' ? +m[1] : Math.round(+m[1] * fps); }
  // Engine look axis bug, worked around here: stacked hard drop-shadow steps go near-black on a near-black ground.
  function relight(text) {
    let d; try { d = JSON.parse(text); } catch { return text; }
    const hex = (h) => { const m = /^#?([0-9a-f]{6})$/i.exec(h || ''); if (!m) return null; const n = parseInt(m[1], 16); return [(n >> 16) / 255, ((n >> 8) & 255) / 255, (n & 255) / 255]; };
    const sat = (c) => Math.max(...c) - Math.min(...c);
    const fills = []; let changed = false;
    const walk = (o, f) => { if (Array.isArray(o)) o.forEach((x) => walk(x, f)); else if (o && typeof o === 'object') { f(o); Object.values(o).forEach((x) => walk(x, f)); } };
    walk(d, (o) => { const c = hex(o.fill); if (c && o.text) fills.push(c); });
    const accent = fills.sort((a, b) => sat(b) - sat(a))[0]; const bg = hex(d.bg) || [0.055, 0.06, 0.075];
    if (!accent || sat(accent) < 0.2) return text;
    walk(d, (o) => { if (!Array.isArray(o.fx)) return; const steps = o.fx.filter((x) => x && x['drop-shadow'] != null && !x.softness && Array.isArray(x.color));
      if (steps.length < 2) return; const lum = (c) => 0.2126 * c[0] + 0.7152 * c[1] + 0.0722 * c[2];
      if (!steps.every((x) => lum(x.color) < 0.12)) return;
      steps.forEach((x, k) => { const t = 0.35 + 0.5 * (k / (steps.length - 1)); x.color = [0, 1, 2].map((i) => +(accent[i] * (1 - t) + bg[i] * t).toFixed(3)).concat(1); }); changed = true; });
    return changed ? JSON.stringify(d) : text;
  }
  const stats = { frame: [], edit: null, e2p: [], box: [], vary: null, init: null, pick: [] };
  window.__live = stats; queueMicrotask(() => { window.__st = st; window.__ed = { seek, setPlaying, measure }; });

  class Engine {
    constructor(canvas, scale) {
      this.w = new Worker(U('engine/worker.js'), { type: 'module' }); this.seq = 0; this.wait = new Map(); this.busy = false; this.info = null;
      this.w.onmessage = ({ data: m }) => { const r = this.wait.get(m.seq ?? m.type); if (!r) return; this.wait.delete(m.seq ?? m.type); m.type === 'error' ? r.reject(new Error(m.message)) : r.resolve(m); };
      this.canvas = canvas; this.scale = scale;
    }
    call(msg, transfer) { const seq = ++this.seq; return new Promise((resolve, reject) => { this.wait.set(msg.type === 'init' ? 'ready' : seq, { resolve, reject }); this.w.postMessage({ ...msg, seq }, transfer || []); }); }
    async init(text) { const off = this.canvas.transferControlToOffscreen(); this.info = await this.call({ type: 'init', canvas: off, text, scale: this.scale }, [off]); this.text = text; return this.info; }
    async open(text) { this.info = { ...this.info, ...(await this.call({ type: 'open', text })) }; this.text = text; return this.info; }
    async frame(f) { if (this.busy) return null; this.busy = true; try { return await this.call({ type: 'frame', frame: f % this.info.frames }); } finally { this.busy = false; } }
  }

  const hero = new Engine($('hero-cv'), 0.5);
  const tileEls = [...P.querySelectorAll('.tile')];
  const tiles = tileEls.map((t) => new Engine(t.querySelector('canvas'), 0.2));
  const st = { span: null, scene: 'velo', playing: !reduced.matches, frame: 0, clock0: performance.now(), frame0: 0, seed: 1, visible: true,
    scrubbing: false, editing: false, open: false, menu: false, armed: false, picking: false, hist: [], box: null, boxFrame: -1, ptr: null };
  const fps = () => hero.info?.fps || 30, frames = () => hero.info?.frames || 1;
  const clamp = (v, a, b) => Math.min(b, Math.max(a, v));
  const layer = () => SCENES[st.scene][0];
  const val = () => input.value.replace(/["\\]/g, '') || ' ';

  // ---- clock, drawing ----
  function setPlaying(p) {
    st.playing = p; st.clock0 = performance.now(); st.frame0 = st.frame; P.classList.toggle('is-paused', !p);
    $('play').innerHTML = ic(p ? 'pause' : 'play'); $('play').setAttribute('aria-label', p ? 'Pause' : 'Play');
  }
  function glyph(p) { if (reduced.matches) return; const g = $('glyph'); g.innerHTML = ic(p ? 'play' : 'pause');
    g.animate([{ opacity: 1, transform: 'scale(.9)' }, { opacity: 1, transform: 'scale(1)', offset: .35 }, { opacity: 0, transform: 'scale(1.06)' }], { duration: 620, easing: EASE }); }
  const tc = $('tc'); let tcLast = '';
  function ui() {
    P.style.setProperty('--p', (st.frame / Math.max(1, frames() - 1)).toFixed(4));
    const t = `${(st.frame / fps()).toFixed(1)} / ${(frames() / fps()).toFixed(1)} s`; if (t !== tcLast) { tc.textContent = t; tcLast = t; }
  }
  new ResizeObserver(() => P.style.setProperty('--sw', $('scrub').clientWidth + 'px')).observe($('scrub'));
  async function drawAll() {
    const r = await hero.frame(st.frame);
    if (r) { stats.frame.push(r.ms); if (stats.frame.length > 30) stats.frame.shift();
      if (stats.init == null) { stats.init = performance.now() - T0; $('p-load').hidden = true; } }
    if (st.open) tiles.forEach((t) => t.info && t.frame(st.frame));
    return r;
  }
  // a draw that waits its turn (after an edit or a swap the new pixels must land even if a frame is in flight)
  async function drawNow() { for (let i = 0; i < 40; i++) { if (await drawAll()) return; await new Promise((r) => setTimeout(r, 4)); } }
  function tick(now) {
    if (st.playing && st.visible && !st.scrubbing && hero.info) { const adv = Math.floor(((now - st.clock0) / 1000) * fps());
      if (st.editing && st.span) { const [a, b] = st.span, len = Math.max(1, b - a); st.frame = a + ((st.frame0 - a + adv) % len + len) % len; } else st.frame = (st.frame0 + adv) % frames();
      drawAll(); ui(); if (st.editing) follow(); }
    requestAnimationFrame(tick);
  }
  function seek(f) { st.frame = clamp(Math.round(f), 0, frames() - 1); st.frame0 = st.frame; st.clock0 = performance.now(); ui(); drawAll(); }

  // ---- the text, edited where it is ----
  let boxQ = null;
  function measure() {
    if (!layer() || !hero.info) return Promise.resolve(null);
    if (boxQ) return boxQ; const f = st.frame, t = performance.now();
    boxQ = hero.call({ type: 'bbox', frame: f % frames(), layer: layer(), value: val() }).then((r) => { stats.box.push(performance.now() - t); st.box = r.box; st.boxFrame = f; return r.box; }).catch(() => null).finally(() => { boxQ = null; });
    return boxQ;
  }
  function showBox(b, kind) {
    tbox.classList.toggle('is-hover', kind === 'hover' && !!b); tbox.classList.toggle('is-edit', kind === 'edit' && !!b);
    if (!b) return; const s = tbox.style; s.setProperty('--x0', b.x0.toFixed(4)); s.setProperty('--y0', b.y0.toFixed(4)); s.setProperty('--x1', b.x1.toFixed(4)); s.setProperty('--y1', b.y1.toFixed(4));
  }
  const inSpan = () => !st.span || (st.frame >= st.span[0] && st.frame < st.span[1]);
  const inBox = (b, p, pad = 0.02) => b && p && inSpan() && p[0] >= b.x0 - pad && p[0] <= b.x1 + pad && p[1] >= b.y0 - pad && p[1] <= b.y1 + pad;
  // B: the field sits on the text (above it, or below when the text is near the top)
  function place(b) {
    if (VER !== 'b' || !b) return; const H = stage.clientHeight;
    const above = b.y0 * H - 46; tedit.style.top = `${above > 8 ? above : Math.min(H - 44, b.y1 * H + 10)}px`; tedit.style.left = `${clamp((b.x0 + b.x1) / 2, 0.18, 0.82) * 100}%`;
  }
  let followT = 0;
  function follow() { const n = performance.now(); if (n - followT < 120) return; followT = n; measure().then((b) => { if (st.editing) { showBox(b, 'edit'); place(b); } }); }
  function hold() {
    if (!st.span) return; const [a, b] = st.span;
    if (st.frame < a || st.frame >= b) st.frame = Math.round(a + (b - a) * 0.45);
    st.frame0 = st.frame; st.clock0 = performance.now(); ui();
  }
  async function beginEdit() {
    if (!layer()) return; if (st.editing) return; st.editing = true; P.classList.add('is-editing'); closeMenu();
    hold(); await drawNow(); const b = await measure(); if (st.editing) { showBox(b, 'edit'); place(b); }
  }
  function endEdit() { st.editing = false; P.classList.remove('is-editing'); showBox(null); st.frame0 = st.frame; st.clock0 = performance.now(); if (VER === 'b') input.tabIndex = -1; }
  function editHere() { if (!layer()) return; input.tabIndex = 0; input.focus({ preventScroll: true }); input.select(); }
  input.addEventListener('focus', beginEdit);
  input.addEventListener('blur', endEdit);
  let editQ = Promise.resolve();
  input.addEventListener('input', () => {
    if (!layer()) return; if (!st.editing) beginEdit(); const t0 = performance.now(); const line = `${layer()} text="${val()}"`;
    editQ = editQ.then(async () => {
      try { const r = await hero.call({ type: 'edit', line }); stats.edit = r.ms; hero.text = r.text;
        await drawNow(); stats.e2p.push(+(performance.now() - t0).toFixed(1));
        tiles.forEach((t) => t.info && t.call({ type: 'edit', line }).then((q) => { t.text = q.text; }).catch(() => {}));
        measure().then((b) => { if (st.editing) { showBox(b, 'edit'); place(b); } });
      } catch (err) { toast(String(err.message).slice(0, 80), 'warning'); }
    });
  });

  // ---- the stage: click the text to edit, click elsewhere to play/pause, drag sideways to scrub ----
  let drag = null, hoverT = 0;
  const rel = (e) => { const r = stage.getBoundingClientRect(); return [(e.clientX - r.left) / r.width, (e.clientY - r.top) / r.height]; };
  const onChrome = (e) => e.target.closest('button, input, label, .menu, .peek, .scrub, .bar');
  stage.addEventListener('pointerdown', (e) => {
    if (e.button !== 0 || onChrome(e)) return;
    drag = { x: e.clientX, y: e.clientY, f: st.frame, id: e.pointerId, moved: false, w: stage.clientWidth };
  });
  stage.addEventListener('pointermove', (e) => {
    if (drag && e.pointerId === drag.id) {
      const dx = e.clientX - drag.x;
      if (!drag.moved && Math.abs(dx) > 6 && Math.abs(dx) > Math.abs(e.clientY - drag.y)) { drag.moved = true; stage.setPointerCapture(e.pointerId); scrubStart(); }
      if (drag.moved) { st.frame = clamp(Math.round(drag.f + (dx / drag.w) * frames()), 0, frames() - 1); ui(); drawAll(); }
      return;
    }
    if (e.pointerType !== 'mouse' || st.editing || !layer() || onChrome(e)) { if (!st.editing) { stage.classList.remove('on-text'); showBox(null); } return; }
    st.ptr = rel(e); const n = performance.now();
    if (st.boxFrame !== st.frame && n - hoverT > 120) { hoverT = n; measure().then(hover); } else hover();
  });
  function hover() { if (st.editing) return; const on = inBox(st.box, st.ptr); stage.classList.toggle('on-text', on); showBox(on ? st.box : null, 'hover'); }
  stage.addEventListener('pointerleave', () => { st.ptr = null; if (!st.editing) { stage.classList.remove('on-text'); showBox(null); } });
  stage.addEventListener('pointerup', async (e) => {
    if (!drag || e.pointerId !== drag.id) return; const d = drag; drag = null;
    if (d.moved) { scrubEnd(); return; }
    const p = rel(e); let hit = layer() && st.boxFrame === st.frame && inBox(st.box, p);
    if (!hit && layer()) hit = inBox(await measure(), p);
    if (hit) editHere(); else { if (st.editing) input.blur(); setPlaying(!st.playing); glyph(st.playing); }
  });
  // a tap's compatibility mousedown comes after pointerup and would pull focus from the field to the stage
  stage.addEventListener('mousedown', (e) => { if (st.editing && !e.target.closest('input')) e.preventDefault(); });
  stage.addEventListener('pointercancel', () => { if (drag?.moved) scrubEnd(); drag = null; });
  function scrubStart() { st.scrubbing = true; P.classList.add('is-scrub'); }
  function scrubEnd() { st.scrubbing = false; P.classList.remove('is-scrub'); st.frame0 = st.frame; st.clock0 = performance.now(); }
  // the scrub line itself
  const sc = $('scrub');
  const scrubTo = (x) => { const r = sc.getBoundingClientRect(); st.frame = Math.round(clamp((x - r.left) / r.width, 0, 1) * (frames() - 1)); ui(); drawAll(); };
  sc.addEventListener('pointerdown', (e) => { sc.setPointerCapture(e.pointerId); scrubStart(); scrubTo(e.clientX); });
  sc.addEventListener('pointermove', (e) => { if (st.scrubbing && sc.hasPointerCapture(e.pointerId)) scrubTo(e.clientX); });
  sc.addEventListener('pointerup', scrubEnd); sc.addEventListener('pointercancel', scrubEnd);
  function showSpan() {
    const sp = $('scrub-span'); if (!st.span) { sp.hidden = true; return; }
    const n = Math.max(1, frames() - 1); sp.hidden = false; sp.style.left = (st.span[0] / n * 100) + '%'; sp.style.width = ((st.span[1] - st.span[0]) / n * 100) + '%';
  }

  // ---- variants: a filmstrip; a pick flies to the stage; Z undoes ----
  let made = false;
  async function gen(pop) {
    const btn = $('vary'); btn.classList.add('is-busy');
    const r = await hero.call({ type: 'vary', seed: st.seed++, count: tiles.length }); stats.vary = r.ms;
    r.made.forEach((m) => { m.text = relight(m.text); });
    await Promise.all(r.made.map((m, i) => tiles[i].info ? tiles[i].open(m.text) : tiles[i].init(m.text)));
    made = true; btn.classList.remove('is-busy');
    if (st.open) { tiles.forEach((t) => t.frame(st.frame)); if (pop && !reduced.matches) tileEls.forEach((t, i) => t.animate([{ opacity: .2, transform: 'scale(.94)' }, { opacity: 1, transform: 'none' }], { duration: 450, delay: i * 60, easing: EASE, fill: 'backwards' })); }
  }
  async function vary() {
    if (!hero.info) return;
    if (!st.open) { st.open = true; P.classList.add('is-open'); if (!made) await gen(true); else tiles.forEach((t) => t.info && t.frame(st.frame)); }
    else await gen(true);
  }
  function closePeek() { st.open = false; P.classList.remove('is-open'); }
  function updUndo() { $('undo').hidden = !st.hist.length; }
  async function pick(i) {
    const t = tiles[i], el = tileEls[i]; if (!t.info || !hero.text || st.picking) return;
    if (VER === 'b' && !st.open) { vary(); return; } // B: a click on the peeking edge opens the strip
    st.picking = true; const t0 = performance.now(); const a = hero.text, b = t.text; st.hist.push({ i, a, b }); updUndo();
    const swap = Promise.all([hero.open(b), t.open(a)]).then(() => drawNow());
    if (!reduced.matches) {
      const r0 = el.getBoundingClientRect(), r1 = stage.getBoundingClientRect(); el.classList.add('is-flying');
      const to = `translate(${r1.left - r0.left}px, ${r1.top - r0.top}px) scale(${r1.width / r0.width}, ${r1.height / r0.height})`;
      const fly = el.animate([{ transform: 'none', opacity: 1 }, { transform: to, opacity: 1, offset: 0.78 }, { transform: to, opacity: 0 }], { duration: 520, easing: EASE });
      await Promise.all([fly.finished, swap]); el.classList.remove('is-flying');
      el.animate([{ opacity: 0, transform: 'scale(.92)' }, { opacity: 1, transform: 'none' }], { duration: 300, easing: EASE });
    } else await swap;
    if (st.open) t.frame(st.frame);
    stats.pick.push(+(performance.now() - t0).toFixed(0)); st.picking = false;
  }
  async function undo() {
    const h = st.hist.pop(); if (!h) return; updUndo();
    await Promise.all([hero.open(h.a), tiles[h.i].open(h.b)]);
    $('p-flash').classList.remove('go'); void $('p-flash').offsetWidth; $('p-flash').classList.add('go');
    await drawNow(); if (st.open) tiles[h.i].frame(st.frame);
  }
  tileEls.forEach((el, i) => el.addEventListener('click', () => pick(i)));
  $('vary').addEventListener('click', vary);
  $('undo').addEventListener('click', undo);
  $('play').addEventListener('click', () => setPlaying(!st.playing));
  document.addEventListener('vary', vary); document.addEventListener('toggleplay', () => setPlaying(!st.playing));

  // ---- scenes: one small menu ----
  function openMenu() { st.menu = true; P.classList.add('is-menu'); menu.hidden = false; sbtn.setAttribute('aria-expanded', 'true'); (menu.querySelector('[data-on]') || menu.firstElementChild).focus({ preventScroll: true }); }
  function closeMenu() { if (!st.menu) return; st.menu = false; P.classList.remove('is-menu'); menu.hidden = true; sbtn.setAttribute('aria-expanded', 'false'); }
  sbtn.addEventListener('click', () => (st.menu ? closeMenu() : openMenu()));
  menu.addEventListener('click', (e) => { const b = e.target.closest('.mi'); if (!b) return; closeMenu(); sbtn.focus({ preventScroll: true }); if (b.dataset.v !== st.scene) loadScene(b.dataset.v); });
  menu.addEventListener('keydown', (e) => {
    const items = [...menu.children], k = items.indexOf(document.activeElement);
    if (e.key === 'ArrowDown' || e.key === 'ArrowUp') { e.preventDefault(); items[(k + (e.key === 'ArrowDown' ? 1 : -1) + items.length) % items.length].focus(); }
  });
  document.addEventListener('pointerdown', (e) => {
    st.armed = P.contains(e.target);
    if (st.menu && !e.target.closest('#scene-menu, #scene-btn')) closeMenu();
  }, true);
  async function loadScene(id) {
    st.scene = id; endEdit(); closePeek(); st.hist = []; updUndo(); made = false; st.box = null; st.boxFrame = -1;
    $('p-flash').classList.remove('go'); void $('p-flash').offsetWidth; $('p-flash').classList.add('go');
    $('scene-name').textContent = menu.querySelector(`[data-v="${id}"]`).firstChild.textContent;
    menu.querySelectorAll('.mi').forEach((m) => { const on = m.dataset.v === id; m.toggleAttribute('data-on', on); m.classList.toggle('is-on', on); m.setAttribute('aria-checked', on); });
    const text = await (await fetch(U(`engine/scenes/${id}.json`))).text();
    if (!hero.info) await hero.init(text); else await hero.open(text);
    st.frame = Math.min(st.frame, frames() - 1); if (reduced.matches) st.frame = Math.floor(frames() * 0.45);
    st.frame0 = st.frame; st.clock0 = performance.now();
    const [ly, def] = SCENES[id]; P.classList.toggle('no-text', !ly); input.value = def; input.disabled = !ly;
    st.span = ly ? spanOf(text, ly) : null; showSpan();
    await drawNow(); ui(); gen(false);
  }

  // ---- keys: Space, arrows (Shift = 1 s), V, 1-3, Z, Esc, Enter ----
  document.addEventListener('keydown', (e) => {
    if (e.metaKey || e.ctrlKey || e.altKey) return;
    if (e.target === input) { if (e.key === 'Escape' || e.key === 'Enter') { e.preventDefault(); input.blur(); stage.focus({ preventScroll: true }); } return; }
    if (e.target.closest('input, textarea') || document.documentElement.classList.contains('is-modal')) return;
    const mine = st.visible && (st.armed || P.contains(document.activeElement) || P.matches(':hover'));
    const k = e.key.length === 1 ? e.key.toLowerCase() : e.key;
    const kb = (el) => { el.classList.add('kb'); setTimeout(() => el.classList.remove('kb'), 120); };
    if (k === 'v' && st.visible) { kb($('vary')); vary(); return; }
    if (k === ' ' && st.visible && (e.target === document.body || P.contains(e.target)) && !e.target.closest('button')) { e.preventDefault(); setPlaying(!st.playing); glyph(st.playing); return; }
    if (!mine) return;
    if (k === 'Escape') { if (st.menu) { closeMenu(); sbtn.focus({ preventScroll: true }); } else if (st.open) closePeek(); return; }
    if (st.menu) return;
    if (k === 'ArrowLeft' || k === 'ArrowRight') { e.preventDefault(); if (st.playing) setPlaying(false); seek(st.frame + (k === 'ArrowRight' ? 1 : -1) * (e.shiftKey ? fps() : 1)); return; }
    if (k === 'z') { kb($('undo')); undo(); return; }
    if ((k === '1' || k === '2' || k === '3') && st.open) { pick(+k - 1); return; }
    if (k === 'Enter' && e.target === stage) { e.preventDefault(); editHere(); }
  });
  // only play while the player is on screen
  new IntersectionObserver(([en]) => { st.visible = en.isIntersecting; st.clock0 = performance.now(); st.frame0 = st.frame; }).observe(P);
  setPlaying(st.playing);
  loadScene('velo').catch((e) => { $('p-load').innerHTML = `<span>${String(e.message).slice(0, 80)}</span>`; });
  requestAnimationFrame(tick);
}
