// The page's lights drawn live (Fatih, 2026-12-20: "webgpu olarak render edemez miyiz"): the hero's and the Loop's edge lights,
// the end light and, on trial, the Engine cards' lights, each a canvas in the box its poster fills, drawn per pixel by the
// shaders in behaviour/gpu-light-src.js (the renders' own light fields, ported from their numpy sources).
//
// On trial only: the page draws these when the address carries `?gl=…` (root.tsx sets `data-gl` from it before the first paint);
// without it the page keeps its posters and video loops (behaviour/edge-light.js, end-light.js). Tokens in `gl`, joined by `+`:
//   1        the lights live, WebGPU first, then WebGL2
//   webgpu   WebGPU only;  webgl  WebGL2 only (both also force behaviour/engine-light.js, which reads the same parameter)
//   e1, e2   also the Engine cards' light, take t2e1 (three eclipses) or t2e2 (one horizon traced card by card)
//
// - One GPU device for every light (behaviour/gpu.js, shared with the Loop's and the Engine's own lights) and one render loop.
//   Under WebGL2 each canvas has its own context (WebGL cannot share one across canvases), still on the one loop.
// - Nothing starts before the page has loaded, an idle moment and 1.5 s (the media path's timing), so the poster stays the first
//   paint and the LCP image. A canvas fades in over its poster once its first frame is on screen.
// - A light draws only while it is on screen and the tab is shown; the loop stops when none is. Canvases are sized to their
//   boxes (ResizeObserver) at up to 2 device px per CSS px, and every element edge is placed from the box at every width.
// - Reduced motion or Save-Data: nothing is made, the posters stay; if reduced motion is turned on later the canvases go.
//   No WebGPU and no WebGL2 (with float targets): `fallback()` wires the media path instead.
// `el.__gl` reports each light (path, frames, first frame); `window.__gpuLight` the loop (frame times, rAF cadence).
import { gpuDevice } from './gpu.js';
import { reduced } from './core.js';
import { source, GL_VERT, NU, NP } from './gpu-light-src.js';

const TOK = (document.documentElement.dataset.gl || '').split(/\s+/);
const FORCE = TOK.includes('webgl') ? 'webgl' : TOK.includes('webgpu') ? 'webgpu' : '';
const ENGINE = TOK.includes('e1') ? 'en1' : TOK.includes('e2') ? 'en2' : '';

// ---- the renders' constants (reports/nakkash-landing/lue-assets/src). Design px: the CSS px the render was drawn for.
const POST = {
  hero: { top: 0.55, edge: 0.1, expo: 1.2, whiten: 0.7, hot0: 0.8, bloom: [0.24, 0.36, 0.5, 0.6, 0.6, 0.45], haze: 0.08, rays: 0.55 },
  loop: { top: 0.32, edge: 0.1, expo: 1.1, whiten: 0.55, hot0: 0.85, bloom: [0.25, 0.36, 0.5, 0.58, 0.55, 0.42], haze: 0.05, rays: 0 },
  en: { top: 0.5, edge: 0.002, expo: 1.1, whiten: 0.6, hot0: 0.82, bloom: [0.22, 0.3, 0.36, 0.3, 0.12, 0], haze: 0, rays: 0 },
  end: { top: 0.3, edge: 0.08, expo: 0.9, whiten: 0.5, hot0: 0.85, bloom: [0.26, 0.38, 0.5, 0.55, 0.45, 0.32], haze: 0.03, rays: 0.25 },
};
// t2c_hero / t2d_light VARIANTS: the element's design width, the render's height above and below the edge, the hero's arcs (as a
// share of the width), the glow's scale (kf), the rays' step (4 px of the 1x wide loop, 4 of the 2x narrow one), the pillar
const EDGE_V = {
  hero: { wide: { Ew: 1152, above: 420, below: 60, a: [0.09, 0.3, 0.5], kf: 1, step: 4 }, narrow: { Ew: 362, above: 200, below: 40, a: [0.19, 0.48, 0.8], kf: 0.4, step: 2 } },
  loop: { wide: { Ew: 1152, above: 360, below: 40, pw: 250, ph: 145, kf: 1, Sp: 0.5 }, narrow: { Ew: 362, above: 200, below: 30, pw: 120, ph: 78, kf: 0.4, Sp: 0.3 } },
};
// t2e_light GEOM: a card's design width, the light's height over and under its top edge, the inner pads (t2e2, 8 px into a gap)
const EN_V = { en1: { wide: { above: 96, below: 2 }, narrow: { above: 26, below: 2 } }, en2: { wide: { above: 64, below: 18 }, narrow: { above: 26, below: 18 } } };
const SIG = [24, 60, 150, 340];
const HARM = [[3, 0.5, 3.92759, 1], [7, 0.35, 4.87378, -1], [13, 0.3, 1.886, 1], [29, 0.22, 0.03308, 1], [61, 0.16, 5.00813, -1], [127, 0.1, 1.90401, -1]];

const M = (window.__gpuLight = { path: '', lights: [], frames: 0, cpu: [], raf: [], gpu: [], startMs: 0, error: '' });
let armed = null, started = null, raf = 0, last = 0, tAcc = 0, seed = 0, dev = null, fmt = '', R = null, io = null;

const whenArmed = () => armed ??= new Promise((go) => {
  const later = () => setTimeout(() => (window.requestIdleCallback || setTimeout)(go, { timeout: 2000 }), 1500);
  if (document.readyState === 'complete') later(); else addEventListener('load', later, { once: true });
});
const saveData = () => !!navigator.connection?.saveData;

/**
 * Wires one light. `cfg`: { kind: 'hero' | 'loop' | 'end', spec } with `spec` the spot's entry in content/light.ts (EDGE[spot]
 * or LIGHT); `fallback` wires the media path when no GPU path draws. Called from components/site/edge-light.tsx, end-light.tsx.
 */
export function wireGpuLight(el, cfg, fallback) {
  if (el.__gl) return;
  el.__gl = { kind: cfg.kind, path: '', frames: 0, firstMs: 0 };
  if (reduced.matches || saveData()) { el.__gl.path = reduced.matches ? 'poster (reduced motion)' : 'poster (save-data)'; return; }
  const c = { ...cfg, fallback };
  if (cfg.kind !== 'end') { c.narrow = cfg.spec.narrow.media; c.litSel = cfg.kind === 'hero' ? '#player' : '.lo-frame'; }
  whenArmed().then(start).then((ok) => {
    if (!ok) { el.__gl.path = 'media'; fallback?.(); return; }
    add(el, c);
    if (!M.engineWired && ENGINE) { M.engineWired = true; wireEngine(); }
  });
}

// ---- the path: WebGPU on the page's one device, else WebGL2 with float targets
function start() {
  return started ??= (async () => {
    const T0 = performance.now();
    for (const p of FORCE ? [FORCE] : ['webgpu', 'webgl']) {
      try {
        if (p === 'webgpu') await initGpu(); else initGl();
        M.path = p; M.startMs = +(performance.now() - T0).toFixed(1);
        io = new IntersectionObserver((es) => { for (const e of es) { const L = M.lights.find((x) => x.el === e.target); if (L) L.vis = e.isIntersecting; } kick(); });
        document.addEventListener('visibilitychange', kick);
        reduced.addEventListener('change', () => { for (const L of M.lights) L.cv.classList.toggle('on', !reduced.matches && L.drawn); kick(); });
        return true;
      } catch (e) { console.info(`gpu-light: ${p} unavailable (${e.message || e})`); M.error = String(e.message || e); }
    }
    return false;
  })();
}

async function initGpu() {
  dev = await gpuDevice();
  fmt = navigator.gpu.getPreferredCanvasFormat();
  const bgl = dev.createBindGroupLayout({ entries: [
    { binding: 0, visibility: GPUShaderStage.VERTEX | GPUShaderStage.FRAGMENT, buffer: { type: 'uniform' } },
    { binding: 1, visibility: GPUShaderStage.FRAGMENT, texture: { sampleType: 'float' } },
    { binding: 2, visibility: GPUShaderStage.FRAGMENT, sampler: { type: 'filtering' } },
  ] });
  const layout = dev.createPipelineLayout({ bindGroupLayouts: [bgl] });
  const pipes = new Map();
  const pipe = (kind, pass) => {
    const key = pass === 'blur' ? 'blur' : `${kind}:${pass}`;
    if (!pipes.has(key)) pipes.set(key, (async () => {
      const mod = dev.createShaderModule({ code: source(kind, pass, 'wgsl') });
      const info = await mod.getCompilationInfo();
      const err = info.messages.filter((m) => m.type === 'error');
      if (err.length) throw new Error(`${key}: ${err.map((m) => `${m.lineNum}: ${m.message}`).join('; ')}`);
      return dev.createRenderPipelineAsync({ layout, vertex: { module: mod, entryPoint: 'vs' },
        fragment: { module: mod, entryPoint: 'fs', targets: [{ format: pass === 'final' ? fmt : 'rgba16float' }] }, primitive: { topology: 'triangle-list' } });
    })());
    return pipes.get(key);
  };
  const sampler = dev.createSampler({ magFilter: 'linear', minFilter: 'linear', addressModeU: 'clamp-to-edge', addressModeV: 'clamp-to-edge' });
  const dummy = dev.createTexture({ size: [1, 1], format: 'rgba16float', usage: GPUTextureUsage.TEXTURE_BINDING });
  await pipe('hero', 'blur'); // compile once now: a failure here falls back before any canvas is touched
  dev.lost.then((i) => { console.info(`gpu-light: device lost (${i.message})`); for (const L of M.lights) { L.dead = true; L.cv.classList.remove('on'); } });
  R = {
    async make(L) {
      const ctx = L.cv.getContext('webgpu');
      if (!ctx) throw new Error('no webgpu canvas context');
      ctx.configure({ device: dev, format: fmt, alphaMode: 'opaque' });
      const [pre, blur, fin] = await Promise.all([pipe(L.kind, 'pre'), pipe(L.kind, 'blur'), pipe(L.kind, 'final')]);
      const buf = dev.createBuffer({ size: NU * 16, usage: GPUBufferUsage.UNIFORM | GPUBufferUsage.COPY_DST });
      const tex = (h) => dev.createTexture({ size: [NP, h], format: 'rgba16float', usage: GPUTextureUsage.RENDER_ATTACHMENT | GPUTextureUsage.TEXTURE_BINDING });
      const t1 = tex(5), t2 = tex(10);
      const bg = (view) => dev.createBindGroup({ layout: bgl, entries: [{ binding: 0, resource: { buffer: buf } }, { binding: 1, resource: view }, { binding: 2, resource: sampler }] });
      L.g = { ctx, pre, blur, fin, buf, v1: t1.createView(), v2: t2.createView(), b0: bg(dummy.createView()), b1: bg(t1.createView()), b2: bg(t2.createView()) };
    },
    encode(enc, L, ts) {
      const g = L.g;
      dev.queue.writeBuffer(g.buf, 0, L.u);
      let n = 0;
      const run = (view, pipeline, group, w, h) => {
        const tw = ts && ((ts.first && n === 0) || (ts.last && n === 2)) ? { timestampWrites: { querySet: ts.qs, ...(ts.first && n === 0 ? { beginningOfPassWriteIndex: 0 } : {}), ...(ts.last && n === 2 ? { endOfPassWriteIndex: 1 } : {}) } } : {};
        n++;
        const p = enc.beginRenderPass({ colorAttachments: [{ view, loadOp: 'clear', storeOp: 'store', clearValue: { r: 0, g: 0, b: 0, a: 1 } }], ...tw });
        p.setPipeline(pipeline); p.setBindGroup(0, group); p.setViewport(0, 0, w, h, 0, 1); p.draw(3); p.end();
      };
      run(g.v1, g.pre, g.b0, NP, L.rows);
      run(g.v2, g.blur, g.b1, NP, 10);
      run(g.ctx.getCurrentTexture().createView(), g.fin, g.b2, L.cv.width, L.cv.height);
    },
    frame(list, qs) {
      const enc = dev.createCommandEncoder();
      list.forEach((L, i) => R.encode(enc, L, qs && { qs, first: i === 0, last: i === list.length - 1 }));
      if (qs) { enc.resolveQuerySet(qs, 0, 2, R.qr, 0); enc.copyBufferToBuffer(R.qr, 0, R.qm, 0, 16); }
      dev.queue.submit([enc.finish()]);
      return dev.queue.onSubmittedWorkDone();
    },
    /** GPU time of one frame of `list` in ms, from timestamp queries; null where the device has none */
    async gpuMs(list) {
      if (!dev.features.has('timestamp-query')) return null;
      R.qs ??= dev.createQuerySet({ type: 'timestamp', count: 2 });
      R.qr ??= dev.createBuffer({ size: 16, usage: GPUBufferUsage.QUERY_RESOLVE | GPUBufferUsage.COPY_SRC });
      R.qm ??= dev.createBuffer({ size: 16, usage: GPUBufferUsage.MAP_READ | GPUBufferUsage.COPY_DST });
      await R.frame(list, R.qs);
      await R.qm.mapAsync(GPUMapMode.READ);
      const t = new BigInt64Array(R.qm.getMappedRange().slice(0)); R.qm.unmap();
      return Number(t[1] - t[0]) / 1e6;
    },
  };
}

function initGl() {
  const probe = document.createElement('canvas').getContext('webgl2');
  if (!probe) throw new Error('no webgl2');
  if (!probe.getExtension('EXT_color_buffer_float') && !probe.getExtension('EXT_color_buffer_half_float')) throw new Error('no float render targets');
  probe.getExtension('WEBGL_lose_context')?.loseContext();
  R = {
    async make(L) {
      const gl = L.cv.getContext('webgl2', { alpha: false, antialias: false, depth: false, stencil: false, premultipliedAlpha: false, preserveDrawingBuffer: false });
      if (!gl) throw new Error('no webgl2 canvas context');
      gl.getExtension('EXT_color_buffer_float') || gl.getExtension('EXT_color_buffer_half_float');
      const sh = (t, s) => { const o = gl.createShader(t); gl.shaderSource(o, s); gl.compileShader(o); if (!gl.getShaderParameter(o, gl.COMPILE_STATUS)) throw new Error(gl.getShaderInfoLog(o)); return o; };
      const vs = sh(gl.VERTEX_SHADER, GL_VERT);
      const prog = (pass) => {
        const p = gl.createProgram(); gl.attachShader(p, vs); gl.attachShader(p, sh(gl.FRAGMENT_SHADER, source(L.kind, pass, 'glsl'))); gl.linkProgram(p);
        if (!gl.getProgramParameter(p, gl.LINK_STATUS)) throw new Error(gl.getProgramInfoLog(p));
        return { p, U: gl.getUniformLocation(p, 'U'), T: gl.getUniformLocation(p, 'T0') };
      };
      const tex = (h, lin) => {
        const t = gl.createTexture(); gl.bindTexture(gl.TEXTURE_2D, t);
        gl.texStorage2D(gl.TEXTURE_2D, 1, gl.RGBA16F, NP, h);
        for (const [k, v] of [[gl.TEXTURE_MIN_FILTER, lin ? gl.LINEAR : gl.NEAREST], [gl.TEXTURE_MAG_FILTER, lin ? gl.LINEAR : gl.NEAREST], [gl.TEXTURE_WRAP_S, gl.CLAMP_TO_EDGE], [gl.TEXTURE_WRAP_T, gl.CLAMP_TO_EDGE]]) gl.texParameteri(gl.TEXTURE_2D, k, v);
        const fb = gl.createFramebuffer(); gl.bindFramebuffer(gl.FRAMEBUFFER, fb); gl.framebufferTexture2D(gl.FRAMEBUFFER, gl.COLOR_ATTACHMENT0, gl.TEXTURE_2D, t, 0);
        if (gl.checkFramebufferStatus(gl.FRAMEBUFFER) !== gl.FRAMEBUFFER_COMPLETE) throw new Error('float target incomplete');
        gl.bindFramebuffer(gl.FRAMEBUFFER, null);
        return { t, fb };
      };
      const dummy = gl.createTexture(); gl.bindTexture(gl.TEXTURE_2D, dummy); gl.texStorage2D(gl.TEXTURE_2D, 1, gl.RGBA8, 1, 1);
      L.g = { gl, pre: prog('pre'), blur: prog('blur'), fin: prog('final'), a: tex(5, false), b: tex(10, true), dummy, vao: gl.createVertexArray() };
    },
    frame(list) {
      for (const L of list) {
        const { gl, pre, blur, fin, a, b, dummy, vao } = L.g;
        gl.bindVertexArray(vao); gl.activeTexture(gl.TEXTURE0);
        const run = (P, fb, tex, w, h) => {
          gl.bindFramebuffer(gl.FRAMEBUFFER, fb); gl.viewport(0, 0, w, h); gl.useProgram(P.p);
          gl.uniform4fv(P.U, L.u); gl.bindTexture(gl.TEXTURE_2D, tex); gl.uniform1i(P.T, 0); gl.drawArrays(gl.TRIANGLES, 0, 3);
        };
        run(pre, a.fb, dummy, NP, L.rows);
        run(blur, b.fb, a.t, NP, 10);
        run(fin, null, b.t, L.cv.width, L.cv.height);
      }
      return null;
    },
  };
}

// ---- the lights
function add(el, cfg) {
  const cv = document.createElement('canvas');
  cv.className = 'gl-light'; cv.setAttribute('aria-hidden', 'true');
  el.append(cv);
  if (cfg.kind === 'end') el.classList.add('gl');
  const L = { el, cv, kind: cfg.kind, cfg, vis: false, drawn: false, rows: cfg.kind === 'end' ? 4 : 1, u: new Float32Array(NU * 4),
    narrow: cfg.narrow ? matchMedia(cfg.narrow) : null, lit: cfg.lit || null, period: cfg.kind === 'end' ? 6 : 8, flare: null };
  if (cfg.kind === 'end') L.flare = wireFlare(el);
  M.lights.push(L);
  R.make(L).then(() => {
    el.__gl.path = M.path;
    new ResizeObserver(() => { L.sized = false; kick(); }).observe(el);
    L.narrow?.addEventListener('change', () => { L.sized = false; kick(); });
    io.observe(el);
  }).catch((e) => { console.info(`gpu-light: ${cfg.kind} not drawn (${e.message || e})`); L.dead = true; cv.remove(); el.__gl.path = 'error'; cfg.fallback?.(); });
}

/** The Engine cards' light, on trial: a box above each card (styles/light.css, `.el-en`), its canvas drawn like the others. */
function wireEngine() {
  const cards = [...document.querySelectorAll('#engine .en-c')];
  if (cards.length !== 3) return;
  document.documentElement.dataset.en = ENGINE;
  cards.forEach((card, k) => {
    const box = document.createElement('div');
    box.className = `el-en el-en${k + 1}`; box.setAttribute('aria-hidden', 'true');
    card.prepend(box);
    box.__gl = { kind: ENGINE, path: '', frames: 0, firstMs: 0 };
    add(box, { kind: ENGINE, k, narrow: '(max-width: 860px)', lit: card.querySelector('.en-th') });
  });
}

/** The end's answer to its button (styles/site.css): hover or keyboard focus lights it over --t-light with --ease. */
function wireFlare(el) {
  const F = { v: 0, from: 0, to: 0, t0: 0, dur: 300 };
  const btn = el.closest('.end')?.querySelector('.btn.primary');
  if (!btn) return F;
  const cs = getComputedStyle(document.documentElement).getPropertyValue('--t-light').trim();
  F.dur = cs.endsWith('ms') ? parseFloat(cs) : (parseFloat(cs) || 0.3) * 1000;
  const set = () => { const on = btn.matches(':hover') || btn.matches(':focus-visible'); if ((on ? 1 : 0) !== F.to) { F.from = F.v; F.to = on ? 1 : 0; F.t0 = performance.now(); kick(); } };
  for (const ev of ['pointerenter', 'pointerleave', 'focus', 'blur']) btn.addEventListener(ev, () => requestAnimationFrame(set));
  return F;
}
// cubic-bezier(.6, .6, 0, 1), the site's --ease
const ease = (x) => {
  const bz = (t, a, b) => 3 * a * t * (1 - t) ** 2 + 3 * b * t * t * (1 - t) + t ** 3;
  let lo = 0, hi = 1;
  for (let i = 0; i < 24; i++) { const m = (lo + hi) / 2; if (bz(m, 0.6, 0) < x) lo = m; else hi = m; }
  return bz((lo + hi) / 2, 0.6, 1);
};

const px = (v) => parseFloat(v) || 0;
/** The light's static uniforms (layout in behaviour/gpu-light-src.js): its canvas size, box, variant and element edge. Run when
 *  its box or the breakpoint changes, never per frame (no layout or style reads in the loop). */
function measure(L) {
  const u = L.u, cv = L.cv, rect = L.el.getBoundingClientRect(), bw = rect.width, bh = rect.height;
  const d = Math.min(2, devicePixelRatio || 1);
  const w = Math.max(1, Math.round(bw * d)), h = Math.max(1, Math.round(bh * d));
  if (cv.width !== w || cv.height !== h) { cv.width = w; cv.height = h; }
  const dpr = w / Math.max(bw, 1), narrow = !!L.narrow?.matches;
  u.fill(0);
  let P = POST[L.kind], q = 1, x0 = 0, ye = 0, Ew = 0, r = 0, Wd = 0, Hd = 0;
  const radius = (e, dflt) => (e ? px(getComputedStyle(e).borderTopLeftRadius) : 0) || dflt;
  if (L.kind === 'hero' || L.kind === 'loop') {
    const V = EDGE_V[L.kind][narrow ? 'narrow' : 'wide'], S = L.cfg.spec[narrow ? 'narrow' : 'wide'];
    // the element spans the light's middle 80 % and its top edge is `edge` down the box (styles/light.css places the box so)
    x0 = 0.1 * bw; ye = S.edge * bh; q = V.Ew / (0.8 * bw); Ew = V.Ew; Wd = 1.25 * V.Ew; Hd = V.above + V.below;
    L.lit ??= L.el.parentElement?.querySelector(L.cfg.litSel) || null;
    r = radius(L.lit, 24) * q;
    if (L.kind === 'hero') { u.set([...V.a, V.below], 12); u.set([V.kf, V.step], 16); }
    else { u.set([V.above, V.below, V.pw, V.ph], 12); u.set([V.kf, V.Sp], 16); }
  } else if (L.kind === 'en1' || L.kind === 'en2') {
    // stacked, every card shows the one phone render, drawn as the middle card (t2e_light.jobs)
    const k = narrow ? 1 : L.cfg.k, V = EN_V[L.kind][narrow ? 'narrow' : 'wide'], cw = narrow ? 362 : 368;
    const pl = L.kind === 'en2' && !narrow && k > 0 ? 8 : 0, pr = L.kind === 'en2' && !narrow && k < 2 ? 8 : 0;
    const span = cw + pl + pr;
    x0 = (pl / span) * bw; ye = (V.above / (V.above + V.below)) * bh; q = span / bw; Ew = cw; Wd = span; Hd = V.above + V.below;
    r = radius(L.lit, 16) * q;
    u.set([k, narrow ? 1 : 0, V.above, pl], 12); u[16] = pr;
    P = { ...POST.en, top: narrow ? 0.4 : 0.5 };
  } else {
    q = 1440 / bw; Ew = 1440; Wd = 1440; Hd = 550;
    // the dome the box's mask cuts (site.css, --fo wide each side): pixels outside it are not drawn
    const pr = document.createElement('i');
    pr.style.cssText = 'position:absolute;visibility:hidden;width:var(--fo,0px);height:0';
    L.el.append(pr); u[92] = pr.getBoundingClientRect().width; pr.remove();
  }
  u.set([w, h, 0, 0], 0);
  u.set([dpr, q, x0, ye], 4);
  u.set([Ew, r, Wd / 2880, Hd], 8);
  u.set([P.top, P.edge, P.expo, P.whiten], 20);
  u.set([P.hot0, 8, P.haze, P.rays], 24);
  u.set(P.bloom.slice(0, 4), 28);
  u.set([P.bloom[4], P.bloom[5], 0, 0], 32);
  // the blur's sigmas in strip texels: finish()'s px at 2880 wide scaled to the render (Wd / 2880), over design px per texel
  const sp = Wd / 2880, tx = (bw * q) / NP, ty = (bh * q) / NP;
  const sig = (t) => SIG.map((s) => (s * sp) / t);
  u.set(sig(tx), 36); u.set([(220 * sp) / tx, -1, -1, -1], 40);
  if (L.kind === 'end') {
    u.set(sig(ty), 44); u.set([(220 * sp) / ty, -1, -1, -1], 48);
    u.set(sig(ty), 52); u.set([(220 * sp) / ty, -1, -1, -1], 56);
    // the streak's source (row 6): raw; its layers' lengths along the rows in U[22]
    u.set([-1, -1, -1, -1], 60);
    u.set([60, 220, 620].map((l) => l * 0.45 * sp).concat(0), 88);
  }
  u.set([ye * q, NP, 0, 0], 76);
  u.set([1, 0.986, 0.85, 1.25], 80);
  u.set([0, 0.2, 0, 0], 84);
  L.sized = true;
  L.el.__gl.box = { w: bw, h: bh, dpr, x0, ye, q, r: r / q, narrow };
}
/** The per-frame uniforms: the clock, the end's flare, the hero's harmonic peak, the dither's seed. */
function fill(L, now) {
  if (!L.sized) measure(L);
  const u = L.u, phase = (tAcc / L.period) % 1;
  u[2] = phase; u[3] = tAcc; u[86] = seed % 61;
  if (L.flare) {
    const F = L.flare, k = F.dur ? Math.min(1, (now - F.t0) / F.dur) : 1;
    F.v = F.from + (F.to - F.from) * ease(k);
    u[34] = F.v;
  }
  if (L.kind === 'hero') {
    // the harmonics' peak this frame (t2b_post.ang_noise normalises the angular noise by it)
    let mx = 0;
    for (let i = 0; i < 1024; i++) { const th = (i / 1024) * 6.2831853; let a = 0; for (const [k, amp, ph, s] of HARM) a += amp * Math.cos(k * th + ph + 6.2831853 * s * phase); mx = Math.max(mx, Math.abs(a)); }
    u[80] = mx;
  }
}

// ---- the loop
function kick() { if (!raf && M.lights.length) raf = requestAnimationFrame(frame); }
function frame(now) {
  raf = 0;
  const live = !reduced.matches && !document.hidden;
  if (M.hold) return;
  const list = live ? M.lights.filter((L) => L.vis && L.g && !L.dead) : [];
  if (!list.length) { last = 0; return; }
  if (last) { M.raf.push(now - last); if (M.raf.length > 600) M.raf.shift(); }
  tAcc += last ? Math.min(100, now - last) / 1000 : 0;
  last = now; seed++;
  if (M.fix != null) tAcc = M.fix; // the checks hold the clock (reports/nakkash-landing/lue-assets/gpu)
  const t0 = performance.now();
  for (const L of list) fill(L, now);
  const done = R.frame(list);
  const cpu = performance.now() - t0;
  M.cpu.push(cpu); if (M.cpu.length > 600) M.cpu.shift();
  M.frames++;
  if (done && M.frames % 10 === 0) done.then(() => { M.gpu.push(performance.now() - t0); if (M.gpu.length > 120) M.gpu.shift(); });
  for (const L of list) {
    L.el.__gl.frames++;
    if (!L.drawn) {
      L.drawn = true;
      const show = () => requestAnimationFrame(() => { L.cv.classList.add('on'); L.el.__gl.firstMs = Math.round(performance.now()); });
      if (done) done.then(show); else show();
    }
  }
  raf = requestAnimationFrame(frame);
}

/** For the checks: `n` frames of the lights on screen, outside the render loop, each timed on the GPU from its first pass's
 *  start to its last pass's end (WebGPU timestamp queries; WebGL2 has none here: the main thread's time to finish()).
 *  Resolves with the times in ms. */
M.bench = async (n = 60) => {
  const list = M.lights.filter((L) => L.vis && L.g && !L.dead), ts = [];
  M.hold = true; // the render loop stands still meanwhile, so each time is this frame's alone
  await new Promise((go) => setTimeout(go, 50));
  for (let i = 0; i < n; i++) {
    const t0 = performance.now();
    for (const L of list) fill(L, t0);
    const g = R.gpuMs ? await R.gpuMs(list) : null;
    if (g == null) { for (const L of list) L.g.gl.finish(); }
    ts.push(g ?? performance.now() - t0);
  }
  M.hold = false; kick();
  return ts;
};
