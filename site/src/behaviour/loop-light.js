// The light behind the loop's active command (picked 2026-12-19 as f3c; delight/loop-ab/_build/gpu.py, mode 0).
// Loaded by behaviour/loop.js the first time the loop is seen.
//
// One canvas under the sidebar's rows, screened onto it at 55 %: a soft light at the active command, drawn as the
// frame's own dither (the same 8 x 8 Bayer threshold, 2 px cells, the panel's tones from black through its graphite
// step to its third blue, loop.js's P[1..3]), so it adds light and never a ground of its own. The light follows the active command on a critically damped
// spring (w 15), stretches with its speed, leans 8 % toward the pointer, and breathes 5 % while a command types.
// Paths: WebGPU, then WebGL2 (the same shader in GLSL) on a fresh canvas, then a CSS gradient. It redraws only when
// something moved, at most 60 times a second, never off screen or in a hidden tab; reduced motion holds it still.
// `root._gl` reports the path and how long it took to start.

const RM = matchMedia('(prefers-reduced-motion: reduce)');

const WGSL = `
struct U{a:vec4f,b:vec4f,c:vec4f};
@group(0) @binding(0) var<uniform> u:U;
@vertex fn vs(@builtin(vertex_index) i:u32)->@builtin(position) vec4f{
  var p=array<vec2f,3>(vec2f(-1.,-1.),vec2f(3.,-1.),vec2f(-1.,3.));return vec4f(p[i],0.,1.);}
fn bay(c:vec2i)->f32{let x=c.x&7;let y=c.y&7;let q=x^y;
  let v=((q&1)<<5u)|((y&1)<<4u)|((q&2)<<2u)|((y&2)<<1u)|((q&4)>>1u)|((y&4)>>2u);return (f32(v)+.5)/64.;}
fn tone(j:i32)->vec3f{if(j<=0){return vec3f(0.);}if(j==1){return vec3f(14.,16.,21.)/255.;}if(j==2){return vec3f(18.,28.,48.)/255.;}return vec3f(28.,52.,94.)/255.;}
fn field(p:vec2f)->f32{let st=vec2f(1.+min(abs(u.c.x)/1400.,.5),1.+min(abs(u.c.y)/900.,.6));let d=(p-u.b.xy)/(u.b.zw*st);return u.c.z*exp(-dot(d,d));}
fn dith(v:f32,p:vec2f)->vec3f{let x=clamp(v,0.,.999)*3.;let i=i32(floor(x));let f=x-f32(i);return tone(i+select(0,1,f>bay(vec2i(floor(p/2.)))));}
@fragment fn fs(@builtin(position) fp:vec4f)->@location(0) vec4f{let p=fp.xy/u.a.z;return vec4f(dith(field(p),p),1.);}
`;
const GLSL_V = '#version 300 es\nvoid main(){vec2 p=vec2(gl_VertexID==1?3.:-1.,gl_VertexID==2?3.:-1.);gl_Position=vec4(p,0.,1.);}';
const GLSL_F = `#version 300 es
precision highp float;precision highp int;
uniform vec4 u[3];out vec4 o;
float bay(ivec2 c){int x=c.x&7,y=c.y&7,q=x^y;int v=((q&1)<<5)|((y&1)<<4)|((q&2)<<2)|((y&2)<<1)|((q&4)>>1)|((y&4)>>2);return (float(v)+.5)/64.;}
vec3 tone(int j){if(j<=0)return vec3(0.);if(j==1)return vec3(14.,16.,21.)/255.;if(j==2)return vec3(18.,28.,48.)/255.;return vec3(28.,52.,94.)/255.;}
float field(vec2 p){vec2 st=vec2(1.+min(abs(u[2].x)/1400.,.5),1.+min(abs(u[2].y)/900.,.6));vec2 d=(p-u[1].xy)/(u[1].zw*st);return u[2].z*exp(-dot(d,d));}
vec3 dith(float v,vec2 p){float x=clamp(v,0.,.999)*3.;int i=int(floor(x));float f=x-float(i);return tone(i+(f>bay(ivec2(floor(p/2.)))?1:0));}
void main(){vec2 p=vec2(gl_FragCoord.x,u[0].w-gl_FragCoord.y)/u[0].z;o=vec4(dith(field(p),p),1.);}
`;

let devP = null;
const device = () => devP || (devP = (async () => {
  if (!navigator.gpu) throw new Error('no navigator.gpu');
  const a = await navigator.gpu.requestAdapter();
  if (!a) throw new Error('no adapter');
  return a.requestDevice();
})());

const spring = (o, k, kv, to, w, dt) => { for (let i = 0, n = Math.max(1, Math.ceil((dt * w) / 0.25)), h = dt / n; i < n; i++) { o[kv] += (w * w * (to - o[k]) - 2 * w * o[kv]) * h; o[k] += o[kv] * h; } };

export function wireLight(root) {
  const side = root.querySelector('.lo-side');
  if (!side || root._gl) return;
  const T0 = performance.now(), rows = [...root.querySelectorAll('.lo-tab')];
  const make = () => { const c = document.createElement('canvas'); c.className = 'lo-light'; c.setAttribute('aria-hidden', 'true'); return c; };
  let cv = make(); side.prepend(cv);
  const U = new Float32Array(12), Ud = new Float32Array(12);
  let draw = null, path = '', vis = false, raf = 0, last = 0, dirty = true, ptr = null;
  const S = { x: null, y: 0, vx: 0, vy: 0, w: 120, h: 50 }, LN = { v: 0, vv: 0 };
  side.addEventListener('pointermove', (e) => { const L = side.getBoundingClientRect(); ptr = { x: e.clientX - L.left, y: e.clientY - L.top }; });
  side.addEventListener('pointerleave', () => { ptr = null; });
  const setPath = (p) => { path = p; side.classList.toggle('gl-flat', p === 'css'); root._gl = { path: p, init: +(performance.now() - T0).toFixed(1) }; root.dataset.gl = p; };

  async function gpu() {
    const dev = await device(), ctx = cv.getContext('webgpu');
    if (!ctx) throw new Error('no webgpu context');
    const fmt = navigator.gpu.getPreferredCanvasFormat();
    ctx.configure({ device: dev, format: fmt, alphaMode: 'opaque' });
    const mod = dev.createShaderModule({ code: WGSL });
    const info = mod.getCompilationInfo ? await mod.getCompilationInfo() : null;
    if (info && info.messages.some((m) => m.type === 'error')) throw new Error(info.messages.map((m) => `${m.lineNum}: ${m.message}`).join('; '));
    const pipe = await dev.createRenderPipelineAsync({ layout: 'auto', vertex: { module: mod, entryPoint: 'vs' }, fragment: { module: mod, entryPoint: 'fs', targets: [{ format: fmt }] }, primitive: { topology: 'triangle-list' } });
    const ub = dev.createBuffer({ size: U.byteLength, usage: GPUBufferUsage.UNIFORM | GPUBufferUsage.COPY_DST });
    const bg = dev.createBindGroup({ layout: pipe.getBindGroupLayout(0), entries: [{ binding: 0, resource: { buffer: ub } }] });
    draw = () => {
      dev.queue.writeBuffer(ub, 0, U);
      const e = dev.createCommandEncoder(), p = e.beginRenderPass({ colorAttachments: [{ view: ctx.getCurrentTexture().createView(), loadOp: 'clear', storeOp: 'store', clearValue: { r: 0, g: 0, b: 0, a: 1 } }] });
      p.setPipeline(pipe); p.setBindGroup(0, bg); p.draw(3); p.end(); dev.queue.submit([e.finish()]);
    };
    dev.lost.then(() => { if (path === 'webgpu') fresh().then(webgl).then(setPath).catch(css); });
    fill(0); draw(); await dev.queue.onSubmittedWorkDone();
    return 'webgpu';
  }
  async function webgl() {
    const g = cv.getContext('webgl2', { antialias: false, alpha: false, depth: false, stencil: false, premultipliedAlpha: false });
    if (!g) throw new Error('no webgl2');
    const sh = (t, s) => { const o = g.createShader(t); g.shaderSource(o, s); g.compileShader(o); if (!g.getShaderParameter(o, g.COMPILE_STATUS)) throw new Error(g.getShaderInfoLog(o)); return o; };
    const pr = g.createProgram(); g.attachShader(pr, sh(g.VERTEX_SHADER, GLSL_V)); g.attachShader(pr, sh(g.FRAGMENT_SHADER, GLSL_F)); g.linkProgram(pr);
    if (!g.getProgramParameter(pr, g.LINK_STATUS)) throw new Error(g.getProgramInfoLog(pr));
    const loc = g.getUniformLocation(pr, 'u'); g.bindVertexArray(g.createVertexArray());
    draw = () => { g.viewport(0, 0, cv.width, cv.height); g.useProgram(pr); g.uniform4fv(loc, U); g.drawArrays(g.TRIANGLES, 0, 3); };
    fill(0); draw(); g.finish();
    return 'webgl2';
  }
  /** A canvas that held one context cannot take another: WebGL2 gets a fresh one. */
  function fresh() { const n = make(); cv.replaceWith(n); cv = n; draw = null; return Promise.resolve(); }
  function css() { cv.remove(); draw = null; setPath('css'); }

  function size() {
    const W = side.clientWidth, H = side.clientHeight, d = Math.min(2, devicePixelRatio || 1);
    const pw = Math.max(1, Math.round(W * d)), ph = Math.max(1, Math.round(H * d));
    if (cv.width !== pw || cv.height !== ph) { cv.width = pw; cv.height = ph; dirty = true; }
    return { W, H, d: pw / Math.max(1, W), ph };
  }
  /** The uniforms for this frame; whether anything is still moving. */
  function fill(dt) {
    const sz = size(), L = side.getBoundingClientRect(), el = rows[+(root.dataset.row || rows.length - 1)], rm = RM.matches;
    let moving = false;
    if (el) {
      const R = el.getBoundingClientRect(), tx = R.left - L.left + R.width / 2, ty = R.top - L.top + R.height / 2;
      if (S.x == null || rm || !dt) { S.x = tx; S.y = ty; S.vx = S.vy = 0; }
      else {
        spring(S, 'x', 'vx', tx, 15, dt); spring(S, 'y', 'vy', ty, 15, dt);
        if (Math.abs(tx - S.x) > 0.3 || Math.abs(ty - S.y) > 0.3 || Math.abs(S.vx) + Math.abs(S.vy) > 3) moving = true;
        else { S.x = tx; S.y = ty; S.vx = S.vy = 0; }
      }
      S.w = R.width * 0.55; S.h = R.height * 0.5;
    }
    if (rm || !dt) { LN.v = 0; LN.vv = 0; } else { spring(LN, 'v', 'vv', ptr ? 1 : 0, 8, dt); if (Math.abs((ptr ? 1 : 0) - LN.v) > 0.004) moving = true; }
    let cx = S.x, cy = S.y;
    const lean = ptr || root._lp;
    if (lean && LN.v > 0.004) { cx += (lean.x - S.x) * 0.08 * LN.v; cy += (lean.y - S.y) * 0.08 * LN.v; }
    if (ptr) root._lp = ptr;
    // the typing pulse: +-5 % while a command writes, one slow breath per 0.62 s
    let amp = 0.7;
    const tw = root._tw, now = performance.now();
    if (!rm && tw && now > tw[0] && now < tw[1] + 240) { amp *= 1 + 0.05 * Math.sin(((now - tw[0]) / 1000) * Math.PI * 2 * 1.6); moving = true; }
    U.set([sz.W, sz.H, sz.d, sz.ph, cx, cy, S.w, S.h, S.vx, S.vy, amp, 0]);
    if (path === 'css') { side.style.setProperty('--gx', `${cx.toFixed(1)}px`); side.style.setProperty('--gy', `${cy.toFixed(1)}px`); }
    return moving;
  }
  function tick(now) {
    raf = 0;
    if (!vis || document.hidden) return;
    if (last && now - last < 15.5) { raf = requestAnimationFrame(tick); return; } // at most 60 fps, whatever the display
    const dt = last ? Math.min(1 / 30, (now - last) / 1000) : 0; last = now;
    fill(dt);
    if (draw) { let ch = dirty; for (let i = 0; i < U.length && !ch; i++) if (Math.abs(U[i] - Ud[i]) > 1e-3) ch = true; if (ch) { draw(); Ud.set(U); dirty = false; } }
    raf = requestAnimationFrame(tick);
  }
  const go = () => { if (!raf && vis && !document.hidden) { last = 0; raf = requestAnimationFrame(tick); } };
  new IntersectionObserver((es) => es.forEach((e) => { vis = e.isIntersecting; go(); })).observe(root);
  document.addEventListener('visibilitychange', go);
  RM.addEventListener('change', () => { dirty = true; go(); });
  gpu().then(setPath)
    .catch((e) => { root._glWhy = String(e?.message || e); return fresh().then(webgl).then(setPath); })
    .catch((e) => { root._glWhy2 = String(e?.message || e); css(); })
    .finally(() => { dirty = true; go(); });
}
