// The Engine cards' light (components/site/engine.tsx), loaded by behaviour/engine.js the first time the cards are seen.
// Ported from the picked prototype (2026-12-19, reports/nakkash-landing/delight/engine-ab/p2x/w, take w2, picked "w2 iyi"; neon.js there).
//
// - The frame's light: each thumb's fine ordered dither (8 x 8 Bayer, 2 px cells) of a horizon low on the left, in the loop's
//   tones (black, its graphite step, its blues; behaviour/loop-light.js), painted about 8 times a second while on screen.
// - The lit text: every codec label and the readout's 72 and ms are drawn by one shader from a signed distance field of their own
//   glyphs; everything it adds is multiplied by the glyph coverage, so nothing outside the letters changes. Brightest on each
//   stroke's centre (a tube lit from inside), a band that travels through the letters on the nav's spring when a codec is picked or
//   the count lands, a faint shimmer, the scanlines and a fine grain in the same pass. Light never steps: a picked codec lights
//   behind the band (650 ms), the one it leaves fades over 250 ms, the 72 brightens as the count slows, sweeps as it lands and
//   settles toward ink over 850 ms.
// - Paths: WebGPU on the page's one device (behaviour/gpu.js) -> WebGL2 with the same shader -> engine.css's gradient clip.
//   `?gl=webgpu|webgl|css` forces one; `root.__light` reports the path, its start time and the draws.
// - Nothing runs off screen or in a hidden tab, and it draws only while something moves; reduced motion draws one still frame.
import { gpuDevice } from './gpu.js';

const TONES = [[0, 0, 0], [8, 9, 12], [14, 16, 21], [18, 28, 48], [22, 38, 66], [28, 52, 94], [40, 72, 124], [60, 102, 164]];
function wireDither(root) {
  const RM = matchMedia('(prefers-reduced-motion: reduce)');
  const B = [0, 32, 8, 40, 2, 34, 10, 42, 48, 16, 56, 24, 50, 18, 58, 26, 12, 44, 4, 36, 14, 46, 6, 38, 60, 28, 52, 20, 62, 30, 54, 22, 3, 35, 11, 43, 1, 33, 9, 41, 51, 19, 59, 27, 49, 17, 57, 25, 15, 47, 7, 39, 13, 45, 5, 37, 63, 31, 55, 23, 61, 29, 53, 21];
  const field = (x, y, W, H, t) => { const dx = x / W - 0.3 - 0.1 * Math.sin(t * 0.18), dy = y / H - 1, dx2 = x / W - 0.95, dy2 = y / H + 0.05; return 0.02 + 0.78 * Math.exp(-(dx * dx * 2.2 + dy * dy * 3.6)) + 0.26 * Math.exp(-(dx2 * dx2 * 6 + dy2 * dy2 * 8)); };
  const cvs = [...root.querySelectorAll('.en-dth')];
  const paint = (cv, now) => {
    const S = 2, W = Math.ceil(cv.clientWidth / S), H = Math.ceil(cv.clientHeight / S); if (!W || !H) return;
    if (cv.width !== W || cv.height !== H) { cv.width = W; cv.height = H; }
    const ctx = cv.getContext('2d'), im = ctx.createImageData(W, H), d = im.data, t = now / 1000;
    for (let y = 0; y < H; y++) for (let x = 0; x < W; x++) {
      const v = Math.min(0.999, Math.max(0, field(x, y, W, H, t))) * (TONES.length - 1), i = Math.floor(v), f = v - i, th = (B[(y & 7) * 8 + (x & 7)] + 0.5) / 64;
      const c = TONES[Math.min(TONES.length - 1, i + (f > th ? 1 : 0))], o = (y * W + x) * 4; d[o] = c[0]; d[o + 1] = c[1]; d[o + 2] = c[2]; d[o + 3] = 255;
    }
    ctx.putImageData(im, 0, 0);
  };
  let last = 0;
  const loop = (now) => { if (root.vis && !document.hidden && !RM.matches && now - last > 120) { last = now; cvs.forEach((c) => paint(c, now)); } requestAnimationFrame(loop); };
  const all = () => cvs.forEach((c) => paint(c, performance.now()));
  all(); new ResizeObserver(all).observe(root);
  if (!RM.matches) requestAnimationFrame(loop);
}

export function wireEngineLight(root) {
  if (root.__light) return;
  wireDither(root);

  const T0 = performance.now();
  const CFG = { disp: true }; // w2 picked: the faint chromatic split (at most 1 px) inside the glyphs
  const RM = matchMedia('(prefers-reduced-motion: reduce)');
  const FORCE = new URLSearchParams(location.search).get('gl');
  const S = (root.__light = { path: 'css', initMs: 0, frames: 0, ready: false, paused: false, seek: null });
  const RANGE = 8; // CSS px either side of the outline the SDF encodes
  const DPR = () => Math.min(devicePixelRatio || 1, 2);
  const sp = t => (t >= 1 ? 1 : 1 - (1 + 8 * t) * Math.exp(-8 * t)); // the nav's critically damped spring

  /* ---------- colours from the site's tokens ---------- */
  const cx = document.createElement('canvas').getContext('2d', { willReadFrequently: true });
  const rgb = c => { cx.clearRect(0, 0, 1, 1); cx.fillStyle = '#000'; cx.fillStyle = c; cx.fillRect(0, 0, 1, 1); const d = cx.getImageData(0, 0, 1, 1).data; return [d[0] / 255, d[1] / 255, d[2] / 255]; };
  const tok = n => getComputedStyle(document.documentElement).getPropertyValue(n).trim();
  let ACC, HI, ACCD;
  const readTokens = () => { ACC = rgb(tok('--acc') || 'oklch(.9 .08 235)'); HI = rgb(tok('--hue-hi') || 'oklch(.86 .08 245)'); ACCD = rgb(tok('--acc-d') || 'oklch(.74 .1 240)'); };
  const mix = (a, b, t) => a.map((v, i) => v + (b[i] - v) * t);

  /* ---------- the labels ---------- */
  const labels = [];
  const kindOf = el => (el.classList.contains('en-d') ? 'num' : el.matches('.en-v small') ? 'unit' : 'codec');
  root.querySelectorAll('.en-d, .en-v small, .en-menu .en-lb').forEach(el => labels.push({ el, kind: kindOf(el), text0: el.dataset.final || el.textContent, sweep0: -1e9, cv: null, gpu: null }));
  const numL = labels.find(l => l.kind === 'num');
  const mm = root.querySelector('.en-m');
  const INK = { num: ['--ink', 1], unit: ['--ink-2', 1], codec: ['--ink-2', 1] };
  labels.forEach(L => { L.cur = 0; L.anim = null; });
  const colours = L => {
    const ink = rgb(tok(INK[L.kind][0])), inkA = L.kind === 'num' ? 1 : 0.7; // --ink-2 is ink at 70 %
    const inkC = L.kind === 'num' ? ink : rgb(tok('--ink'));
    if (L.kind === 'unit') return { ink: inkC, inkA, edge: mix(HI, [0, 0, 0], 0.1), core: mix(HI, [1, 1, 1], 0.3), boost: 0.75 };
    if (L.kind === 'codec') return { ink: inkC, inkA, edge: mix(ACC, ACCD, 0.2), core: mix(ACC, [1, 1, 1], 0.4), boost: 1 };
    return { ink: inkC, inkA, edge: mix(ACC, ACCD, 0.2), core: mix(ACC, [1, 1, 1], 0.45), boost: 1.1 };
  };
  const easeOut = t => 1 - Math.pow(1 - Math.min(1, Math.max(0, t)), 3);
  const SWEEP = 650, FADE = 250, SETTLE = 850, REST_NUM = 0.12;
  // the lit level and the band at a time: {from, to, s, band}; s is the band centre across the label (0..1), behind it the level is `to`
  function litAt(L, now) {
    const A = L.anim;
    if (!A) return { from: L.cur, to: L.cur, s: 9, band: 0 };
    const t = (now - A.t0) / A.dur;
    if (t < 0) return { from: A.from, to: A.from, s: 9, band: 0 };
    if (A.type === 'sweep') {
      if (t >= 1) { L.cur = A.to; L.anim = A.then ? Object.assign(A.then, { t0: A.t0 + A.dur, from: A.to }) : null; return litAt(L, now); }
      return { from: A.from, to: A.to, s: -0.3 + 1.6 * sp(t), band: Math.min(1, (1 - t) * 4) };
    }
    if (t >= 1) { L.cur = A.to; L.anim = null; return { from: L.cur, to: L.cur, s: 9, band: 0 }; }
    const v = A.from + (A.to - A.from) * easeOut(t); return { from: v, to: v, s: 9, band: 0 };
  }
  const sweepTo = (L, to, now, then) => { const c = litAt(L, now), base = c.s < 9 ? c.to : c.from; L.anim = { type: 'sweep', t0: now, dur: SWEEP, from: base, to, then }; };
  const fadeTo = (L, to, now, dur) => { const c = litAt(L, now); L.anim = { type: 'fade', t0: now, dur, from: c.s < 9 ? c.to : c.from, to }; };
  const counting = () => !!numL && numL.el.textContent !== numL.text0; // the readout is counting up to the ledger value
  /* ---------- raster + SDF ---------- */
  function edt1(f, n, d, v, z) { // Felzenszwalb & Huttenlocher, squared distances
    let k = 0; v[0] = 0; z[0] = -1e20; z[1] = 1e20;
    for (let q = 1; q < n; q++) { let s; do { const r = v[k]; s = (f[q] + q * q - (f[r] + r * r)) / (2 * q - 2 * r); } while (s <= z[k] && --k > -1); k++; v[k] = q; z[k] = s; z[k + 1] = 1e20; }
    k = 0; for (let q = 0; q < n; q++) { while (z[k + 1] < q) k++; const r = v[k]; d[q] = (q - r) * (q - r) + f[r]; }
  }
  function edt(grid, W, H) {
    const n = Math.max(W, H), f = new Float64Array(n), d = new Float64Array(n), v = new Int32Array(n), z = new Float64Array(n + 1);
    for (let x = 0; x < W; x++) { for (let y = 0; y < H; y++) f[y] = grid[y * W + x]; edt1(f, H, d, v, z); for (let y = 0; y < H; y++) grid[y * W + x] = d[y]; }
    for (let y = 0; y < H; y++) { for (let x = 0; x < W; x++) f[x] = grid[y * W + x]; edt1(f, W, d, v, z); for (let x = 0; x < W; x++) grid[y * W + x] = Math.sqrt(d[x]); }
  }
  const CACHE = new Map();
  function build(L) {
    const el = L.el, box = el.getBoundingClientRect();
    if (!box.width) return false;
    const pad = 6, R = DPR() * 2, Wc = box.width + pad * 2, Hc = box.height + pad * 2, W = Math.ceil(Wc * R), H = Math.ceil(Hc * R);
    const key = L.kind + '|' + el.textContent + '|' + W + 'x' + H, hit = CACHE.get(key);
    if (hit) { L.tex = hit.tex; L.maxIn = hit.maxIn; } else {
    const c = new OffscreenCanvas(W, H), x = c.getContext('2d', { willReadFrequently: true });
    x.scale(R, R); x.fillStyle = '#fff';
    const tw = document.createTreeWalker(el, NodeFilter.SHOW_TEXT);
    while (tw.nextNode()) {
      const tn = tw.currentNode, par = tn.parentElement, cs = getComputedStyle(par);
      x.font = `${cs.fontStyle} ${cs.fontWeight} ${cs.fontSize} ${cs.fontFamily}`;
      const pr = document.createElement('span'); pr.style.cssText = 'display:inline-block;width:0;height:0;vertical-align:baseline';
      par.appendChild(pr); const base = pr.getBoundingClientRect().top; pr.remove();
      const ls = parseFloat(cs.letterSpacing) || 0, rg = document.createRange();
      for (let i = 0; i < tn.length; i++) {
        const ch = tn.data[i]; if (!ch.trim()) continue;
        rg.setStart(tn, i); rg.setEnd(tn, i + 1); const r = rg.getBoundingClientRect();
        const adv = x.measureText(ch).width, slot = r.width - ls; // tabular figures: centre the outline in its slot
        x.fillText(ch, r.left - box.left + pad + (slot - adv) / 2, base - box.top + pad);
      }
    }
    const a = x.getImageData(0, 0, W, H).data, N = W * H, gin = new Float64Array(N), gout = new Float64Array(N), al = new Float32Array(N);
    for (let i = 0; i < N; i++) { const v = a[i * 4 + 3] / 255; al[i] = v; gout[i] = v > 0.5 ? 0 : 1e20; gin[i] = v > 0.5 ? 1e20 : 0; }
    edt(gout, W, H); edt(gin, W, H);
    const px = new Uint8Array(N * 4); let maxIn = 0;
    for (let i = 0; i < N; i++) {
      let d = gout[i] > 0 ? gout[i] - 0.5 : -(gin[i] - 0.5); // raster px, outline at the pixel edge
      if (al[i] > 0 && al[i] < 1) d = 0.5 - al[i]; // sub-pixel: the raster's own coverage on edge pixels
      const dc = d / R; if (-dc > maxIn) maxIn = -dc;
      px[i * 4] = Math.round(Math.min(1, Math.max(0, 0.5 - dc / (2 * RANGE))) * 255); px[i * 4 + 1] = Math.round(al[i] * 255); px[i * 4 + 3] = 255;
    }
    L.tex = { W, H, px }; L.maxIn = Math.max(0.6, maxIn); CACHE.set(key, { tex: L.tex, maxIn: L.maxIn });
    }
    L.box = { w: Wc, h: Hc, pad };
    // the canvas over the label: same box (padded), inside the panel, never catching the pointer
    if (!L.cv) { L.cv = document.createElement('canvas'); L.cv.className = 'en-cv-gl'; L.cv.setAttribute('aria-hidden', 'true'); }
    const host = el.closest('.en-ui'), hb = host.getBoundingClientRect(), th = el.closest('.en-th').getBoundingClientRect();
    if (L.cv.parentNode !== host) host.appendChild(L.cv);
    const d = DPR();
    // placed by transform from the host's corner: moving a label (codec swap, count-up) is never a layout shift
    L.cv.style.left = '0px'; L.cv.style.top = '0px'; L.cv.style.transform = `translate(${box.left - hb.left - pad}px, ${box.top - hb.top - pad}px)`;
    L.cv.style.width = Wc + 'px'; L.cv.style.height = Hc + 'px';
    L.cv.width = Math.round(Wc * d); L.cv.height = Math.round(Hc * d);
    L.yOff = (box.top - pad - th.top) % 3; // scanline phase, locked to the thumb's 3 px grid
    L.col = colours(L); L.dirty = true;
    return true;
  }

  /* ---------- shaders ---------- */
  const WGSL = /* wgsl */ `
struct U{a:vec4f,b:vec4f,c:vec4f,e:vec4f,k:vec4f,f:vec4f,g:vec4f};
@group(0) @binding(0) var<uniform> u:U;
@group(0) @binding(1) var tx:texture_2d<f32>;
@group(0) @binding(2) var sm:sampler;
@vertex fn vs(@builtin(vertex_index) i:u32)->@builtin(position) vec4f{var p=array<vec2f,3>(vec2f(-1.,-1.),vec2f(3.,-1.),vec2f(-1.,3.));return vec4f(p[i],0.,1.);}
fn sd(uv:vec2f)->f32{return (.5-textureSampleLevel(tx,sm,uv,0.).r)*2.*u.c.z;}
fn h2(p:vec2f)->f32{return fract(sin(dot(p,vec2f(12.9898,78.233)))*43758.5453);}
fn lum(dep:f32)->f32{return smoothstep(.08,.95,dep);}
@fragment fn fs(@builtin(position) fp:vec4f)->@location(0) vec4f{
  let uv=fp.xy/u.a.xy;let d=sd(uv);let cov=clamp(.5-d*u.a.z,0.,1.);
  if(cov<=0.){return vec4f(0.);}
  let dep=clamp(-d/u.b.z,0.,1.);let m=lum(dep);
  let tube=mix(u.e.rgb,u.k.rgb,m)*(.9+.1*m);let hot=mix(u.k.rgb,vec3f(1.),.85);
  let bh=smoothstep(u.b.x+u.b.y*.5,u.b.x-u.b.y*.5,uv.x);let lit=mix(u.g.x,u.g.y,bh);
  var col=mix(u.f.rgb,tube,lit);let al=mix(u.f.w,1.,lit);
  let z=(uv.x-u.b.x)/u.b.y;let band=exp(-z*z*4.)*u.b.w;
  col+=band*u.c.w*((hot-col)*pow(dep,.45)*.95+u.e.rgb*.2*smoothstep(0.,.35,dep));
  if(u.c.y>.5){let fl=clamp(abs(z)*2.,0.,1.)*band;let o=vec2f(min(1.,fl*1.4)/u.a.x,0.);
    let mr=lum(clamp(-sd(uv+o)/u.b.z,0.,1.));let mb=lum(clamp(-sd(uv-o)/u.b.z,0.,1.));
    col.r+=(mr-m)*.7*fl*lit;col.b+=(mb-m)*.7*fl*lit;}
  let t=u.a.w;let sh=1.+.03*sin(uv.x*3.3+t*.55+sin(uv.y*2.1-t*.37)*1.7)*u.e.w;
  let yc=fp.y/u.a.z+u.c.x;let scan=1.-.025*step(fract(yc/3.),.34);
  let gr=1.+.035*(h2(floor(fp.xy)+floor(t*12.))-.5)*u.e.w;
  let shv=mix(1.,sh,lit);col=clamp(col*shv*scan*gr,vec3f(0.),vec3f(1.));let a=cov*clamp(al+band*.3,0.,1.);
  return vec4f(col*a,a);
}`;
  const VS = `#version 300 es
void main(){vec2 p[3]=vec2[3](vec2(-1.,-1.),vec2(3.,-1.),vec2(-1.,3.));gl_Position=vec4(p[gl_VertexID],0.,1.);}`;
  const FS = `#version 300 es
precision highp float;uniform vec4 ua,ub,uc,ue,uk,uf,ug;uniform sampler2D tx;out vec4 o;
float sd(vec2 uv){return (.5-texture(tx,uv).r)*2.*uc.z;}
float h2(vec2 p){return fract(sin(dot(p,vec2(12.9898,78.233)))*43758.5453);}
float lum(float dep){return smoothstep(.08,.95,dep);}
void main(){vec2 fp=vec2(gl_FragCoord.x,ua.y-gl_FragCoord.y);vec2 uv=fp/ua.xy;float d=sd(uv);float cov=clamp(.5-d*ua.z,0.,1.);
  if(cov<=0.){o=vec4(0.);return;}
  float dep=clamp(-d/ub.z,0.,1.);float m=lum(dep);
  vec3 tube=mix(ue.rgb,uk.rgb,m)*(.9+.1*m);vec3 hot=mix(uk.rgb,vec3(1.),.85);
  float bh=smoothstep(ub.x+ub.y*.5,ub.x-ub.y*.5,uv.x);float lit=mix(ug.x,ug.y,bh);
  vec3 col=mix(uf.rgb,tube,lit);float al=mix(uf.w,1.,lit);
  float z=(uv.x-ub.x)/ub.y;float band=exp(-z*z*4.)*ub.w;
  col+=band*uc.w*((hot-col)*pow(dep,.45)*.95+ue.rgb*.2*smoothstep(0.,.35,dep));
  if(uc.y>.5){float fl=clamp(abs(z)*2.,0.,1.)*band;vec2 of=vec2(min(1.,fl*1.4)/ua.x,0.);
    float mr=lum(clamp(-sd(uv+of)/ub.z,0.,1.));float mb=lum(clamp(-sd(uv-of)/ub.z,0.,1.));col.r+=(mr-m)*.7*fl*lit;col.b+=(mb-m)*.7*fl*lit;}
  float t=ua.w;float sh=1.+.03*sin(uv.x*3.3+t*.55+sin(uv.y*2.1-t*.37)*1.7)*ue.w;
  float yc=fp.y/ua.z+uc.x;float scan=1.-.025*step(fract(yc/3.),.34);
  float gr=1.+.035*(h2(floor(fp)+floor(t*12.))-.5)*ue.w;
  float shv=mix(1.,sh,lit);col=clamp(col*shv*scan*gr,0.,1.);float a=cov*clamp(al+band*.3,0.,1.);o=vec4(col*a,a);}`;

  const uni = (L, now) => {
    const d = DPR(); let c = litAt(L, now);
    if (L.kind !== 'codec' && !L.anim && counting()) { const p = parseFloat(mm.style.getPropertyValue('--p')) || 0, v = 0.5 * p * p * (L.kind === 'unit' ? 0.8 : 1); c = { from: v, to: v, s: 9, band: 0 }; L.cur = v; }
    if (S.seek != null) c = { from: L.kind === 'codec' && !L.el.closest('li').classList.contains('sel') ? 0 : REST_NUM, to: 1, s: S.seek, band: 1 };
    if (RM.matches) { c = { from: c.to, to: c.to, s: 9, band: 0 }; }
    if (S.dark) c = { from: 0, to: 0, s: 9, band: 0 }; // test hook: the same glyphs with no light at all
    return new Float32Array([
      L.cv.width, L.cv.height, d, S.paused ? 0 : (now - T0) / 1000,
      c.s, 0.35, L.maxIn, c.band,
      L.yOff, CFG.disp ? 1 : 0, RANGE, L.col.boost,
      ...L.col.edge, RM.matches ? 0 : 1, ...L.col.core, 0,
      ...L.col.ink, L.col.inkA, c.from, c.to, 0, 0]);
  };
  /* ---------- WebGPU ---------- */
  async function gpuPath() {
    if (!navigator.gpu) throw 'no navigator.gpu';
    const dev = await gpuDevice(), fmt = navigator.gpu.getPreferredCanvasFormat();
    const mod = dev.createShaderModule({ code: WGSL });
    const pipe = dev.createRenderPipeline({ layout: 'auto', vertex: { module: mod, entryPoint: 'vs' },
      fragment: { module: mod, entryPoint: 'fs', targets: [{ format: fmt }] }, primitive: { topology: 'triangle-list' } });
    const smp = dev.createSampler({ magFilter: 'linear', minFilter: 'linear', addressModeU: 'clamp-to-edge', addressModeV: 'clamp-to-edge' });
    return {
      setup(L) {
        if (!L.ctx) { L.ctx = L.cv.getContext('webgpu'); if (!L.ctx) throw 'no webgpu canvas'; }
        L.ctx.configure({ device: dev, format: fmt, alphaMode: 'premultiplied' });
        L.tx && L.tx.destroy();
        L.tx = dev.createTexture({ size: [L.tex.W, L.tex.H], format: 'rgba8unorm', usage: GPUTextureUsage.TEXTURE_BINDING | GPUTextureUsage.COPY_DST });
        dev.queue.writeTexture({ texture: L.tx }, L.tex.px, { bytesPerRow: L.tex.W * 4 }, [L.tex.W, L.tex.H]);
        L.ub = L.ub || dev.createBuffer({ size: 112, usage: GPUBufferUsage.UNIFORM | GPUBufferUsage.COPY_DST });
        L.bg = dev.createBindGroup({ layout: pipe.getBindGroupLayout(0), entries: [{ binding: 0, resource: { buffer: L.ub } }, { binding: 1, resource: L.tx.createView() }, { binding: 2, resource: smp }] });
      },
      draw(L, now) {
        dev.queue.writeBuffer(L.ub, 0, uni(L, now));
        const enc = dev.createCommandEncoder(), pass = enc.beginRenderPass({ colorAttachments: [{ view: L.ctx.getCurrentTexture().createView(), loadOp: 'clear', storeOp: 'store', clearValue: [0, 0, 0, 0] }] });
        pass.setPipeline(pipe); pass.setBindGroup(0, L.bg); pass.draw(3); pass.end(); dev.queue.submit([enc.finish()]);
      },
      done: () => dev.queue.onSubmittedWorkDone(),
    };
  }
  /* ---------- WebGL2 ---------- */
  function glPath() {
    return {
      setup(L) {
        let gl = L.gl;
        if (!gl) {
          gl = L.gl = L.cv.getContext('webgl2', { premultipliedAlpha: true, alpha: true, antialias: false });
          if (!gl) throw 'no webgl2';
          const sh = (t, s) => { const o = gl.createShader(t); gl.shaderSource(o, s); gl.compileShader(o); if (!gl.getShaderParameter(o, gl.COMPILE_STATUS)) throw gl.getShaderInfoLog(o); return o; };
          const p = gl.createProgram(); gl.attachShader(p, sh(gl.VERTEX_SHADER, VS)); gl.attachShader(p, sh(gl.FRAGMENT_SHADER, FS)); gl.linkProgram(p);
          if (!gl.getProgramParameter(p, gl.LINK_STATUS)) throw gl.getProgramInfoLog(p);
          L.prog = p; L.loc = ['ua', 'ub', 'uc', 'ue', 'uk', 'uf', 'ug'].map(n => gl.getUniformLocation(p, n)); L.gtx = gl.createTexture();
        }
        gl.bindTexture(gl.TEXTURE_2D, L.gtx); gl.pixelStorei(gl.UNPACK_ALIGNMENT, 1);
        gl.texImage2D(gl.TEXTURE_2D, 0, gl.RGBA, L.tex.W, L.tex.H, 0, gl.RGBA, gl.UNSIGNED_BYTE, L.tex.px);
        gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MIN_FILTER, gl.LINEAR); gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MAG_FILTER, gl.LINEAR);
        gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_WRAP_S, gl.CLAMP_TO_EDGE); gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_WRAP_T, gl.CLAMP_TO_EDGE);
      },
      draw(L, now) {
        const gl = L.gl, u = uni(L, now); gl.viewport(0, 0, L.cv.width, L.cv.height); gl.clearColor(0, 0, 0, 0); gl.clear(gl.COLOR_BUFFER_BIT);
        gl.useProgram(L.prog); for (let i = 0; i < 7; i++) gl.uniform4fv(L.loc[i], u.subarray(i * 4, i * 4 + 4));
        gl.activeTexture(gl.TEXTURE0); gl.bindTexture(gl.TEXTURE_2D, L.gtx); gl.drawArrays(gl.TRIANGLES, 0, 3);
      },
      done: () => Promise.resolve(),
    };
  }

  /* ---------- run ---------- */
  let R = null, raf = 0, lastShimmer = 0;
  const show = (L, on) => { L.el.classList.toggle('en-on', on); if (L.cv) L.cv.style.visibility = on ? 'visible' : 'hidden'; };
  const cache = new Map();
  function rebuildAll() { if (!R) return; CACHE.clear(); for (const L of labels) { L.text = null; } kick(); }
  function ensure(L) {
    // rebuilt when its text changes or it moves (the unit follows the counting digits); the field itself is cached per text and size
    const q = L.el.getBoundingClientRect(), txt = L.el.textContent + '|' + Math.round(q.left) + ',' + Math.round(q.top) + ',' + Math.round(q.width);
    if (L.built && L.text === txt) return;
    if (build(L)) { R.setup(L); L.built = true; L.text = txt; }
  }
  const moving = now => labels.some(L => L.anim) || counting();
  function frame(now) {
    raf = 0;
    if (!R || (!root.vis && !S.force) || document.hidden) return;
    const mv = moving(now), shimmer = !RM.matches && !S.paused && now - lastShimmer > 50;
    for (const L of labels) {
      ensure(L); show(L, L.built);
      if (L.built && (mv || shimmer || L.dirty)) { R.draw(L, now); L.dirty = false; S.frames++; }
    }
    if (shimmer) lastShimmer = now;
    if (mv || (!RM.matches && !S.paused)) raf = requestAnimationFrame(frame);
  }
  const kick = () => { labels.forEach(L => (L.dirty = true)); if (!raf) raf = requestAnimationFrame(frame); };
  S.kick = kick;
  // selection: the new codec's band starts as the pill starts to glide; the previous codec fades out over 250 ms, 100 ms of overlap
  // landing: the band runs through the 72 (its ms 90 ms behind), then the tube settles toward ink
  let landed = false;
  new MutationObserver(ms => {
    const now = performance.now();
    for (const m of ms) {
      const t = m.target;
      if (m.type !== 'attributes') continue;
      if (t.matches && t.matches('.en-menu li')) {
        const L = labels.find(l => l.el.closest('li') === t); if (!L) continue;
        if (t.classList.contains('sel') && !L.wasSel) sweepTo(L, 1, now + 0);
        if (!t.classList.contains('sel') && L.wasSel) fadeTo(L, 0, now + 0, FADE);
        L.wasSel = t.classList.contains('sel');
      }
      if (t === mm) {
        const isLand = mm.classList.contains('land');
        if (isLand && !landed) labels.filter(l => l.kind !== 'codec').forEach(l => { const top = l.kind === 'unit' ? 0.8 : 1; sweepTo(l, top, now + (l.kind === 'unit' ? 90 : 0), { type: 'fade', dur: SETTLE, to: l.kind === 'unit' ? REST_NUM * 0.8 : REST_NUM }); });
        if (!isLand && landed) labels.filter(l => l.kind !== 'codec').forEach(l => { l.anim = null; });
        landed = isLand;
      }
    }
    kick();
  }).observe(root, { attributes: true, attributeFilter: ['class', 'style'], subtree: true, characterData: true, childList: true });
  labels.filter(l => l.kind === 'codec').forEach(L => { L.wasSel = L.el.closest('li').classList.contains('sel'); L.cur = L.wasSel ? 1 : 0; });
  if (mm && mm.classList.contains('land')) { landed = true; labels.filter(l => l.kind !== 'codec').forEach(l => (l.cur = REST_NUM)); }
  root.addEventListener('eb:on', kick);
  document.addEventListener('visibilitychange', kick);
  new IntersectionObserver(() => setTimeout(kick, 0)).observe(root);
  let rz = 0; new ResizeObserver(() => { clearTimeout(rz); rz = setTimeout(rebuildAll, 120); }).observe(root);
  RM.addEventListener('change', kick);

  (async () => {
    await document.fonts.ready;
    readTokens();
    const order = FORCE === 'css' ? [] : FORCE === 'webgl' ? ['webgl'] : FORCE === 'webgpu' ? ['webgpu'] : ['webgpu', 'webgl'];
    for (const p of order) {
      try {
        const r = p === 'webgpu' ? await gpuPath() : glPath();
        // probe the path on a scratch label so a failure falls through cleanly
        const L0 = labels[0];
        if (!build(L0)) throw 'no layout';
        r.setup(L0); L0.built = true; R = r; S.path = p; break;
      } catch (e) { S.err = (S.err || '') + p + ': ' + e + '; '; labels.forEach(L => { if (L.cv) { L.cv.remove(); L.cv = null; } L.ctx = L.gl = null; L.built = false; }); }
    }
    if (!R) { S.path = 'css'; S.ready = true; S.initMs = performance.now() - T0; return; }
    root.classList.add('en-gl');
    S.ready = true; S.initMs = performance.now() - T0;
    document.fonts.addEventListener && document.fonts.addEventListener('loadingdone', rebuildAll);
    kick();
  })();
}
