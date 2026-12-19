// The Engine cards' light (components/site/engine.tsx, styles/engine.css), loaded by behaviour/engine.js the first time the cards
// are seen. The l3 port (2026-12-19), drawn per pixel as the l2x light was (reports/nakkash-landing/delight/engine-ab/lue/l2x).
//
// One shader, one light per card: a soft ice bloom far behind the panels, with real depth.
// - The bloom: a hot core, an ice falloff, a wide blue body and a deep tail, a slow fbm haze drifting through it, and a breath of
//   12 s; the Measured card's bloom brightens while its frames are drawn. (No dust: at card size its streaks read as scratches.)
// - The back panel stands in it: its silhouette is wrapped by a thin rim and a soft spill, as bright as the bloom is there.
// - The front panel catches it: a line of light along its top edge, and the ground darkens under it (a contact shadow).
// - Tone-mapped (1 - e^-x), then dithered (two hashes, +-1.6/255) and grained, so the falloffs never band on 8-bit screens.
// The panels' places come from the page (their boxes, measured on resize), the bloom's from engine.css (--lx, --ly, --lr), so the
// CSS bloom that stands in until a GPU path draws, and stays when there is none, sits where this one does. The rim's highlight
// on each glass (--rx) and the breath (--br) are set here for every path.
//
// Paths: WebGPU on the page's one device (behaviour/gpu.js, shared with behaviour/loop-light.js), else WebGL2 with the same
// maths, else the CSS bloom (`lt-css` on the section). `?gl=webgpu|webgl|css` forces one; `root.__light` reports the path, its
// start time and the draws. It draws only while a card is on screen and the tab is shown; reduced motion draws one still frame.
import { gpuDevice } from './gpu.js';

const RM = matchMedia('(prefers-reduced-motion: reduce)');

const GLSL = `#version 300 es
precision highp float;
uniform vec4 U0; // res.x, res.y, time, glow
uniform vec4 U1; // back panel x, y, w, h (in thumb heights)
uniform vec4 U2; // front panel x, y, w, h
uniform vec4 U3; // bloom x, y (fractions), radius, motion
out vec4 o;
float h12(vec2 p){ vec3 q=fract(vec3(p.xyx)*.1031); q+=dot(q,q.yzx+33.33); return fract((q.x+q.y)*q.z); }
float n2(vec2 p){ vec2 i=floor(p), f=fract(p); f=f*f*(3.-2.*f); return mix(mix(h12(i),h12(i+vec2(1.,0.)),f.x),mix(h12(i+vec2(0.,1.)),h12(i+vec2(1.,1.)),f.x),f.y); }
float fbm(vec2 p){ float s=0., a=.5; for(int i=0;i<4;i++){ s+=a*n2(p); p=p*2.03+vec2(1.7,9.2); a*=.5; } return s; }
float sdRR(vec2 p, vec4 r, float k){ vec2 q=abs(p-(r.xy+r.zw*.5))-r.zw*.5+k; return length(max(q,0.))+min(max(q.x,q.y),0.)-k; }
const vec3 WH=vec3(1.), ICE=vec3(.80,.91,1.), BLU=vec3(.16,.46,1.), DEEP=vec3(.03,.09,.30), GROUND=vec3(.008,.009,.012);
void main(){
  vec2 R=U0.xy; float t=U0.z, GL=U0.w, MO=U3.w, A=R.x/R.y;
  vec2 p=vec2(gl_FragCoord.x, R.y-gl_FragCoord.y)/R.y;
  vec2 c=U3.xy*vec2(A,1.)+vec2(.012*sin(t*.21),.008*cos(t*.17))*MO; float r=U3.z;
  float br=1.+.07*sin(t*.5236)*MO+.3*GL;
  vec2 dp=(p-c)*vec2(1.,1.12); float d=length(dp);
  vec3 col = ICE*1.2*br*exp(-d*d/(r*r*.16)) + mix(BLU,ICE,.35)*br*exp(-d/(r*.42)) + BLU*.26*exp(-d/(r*.9)) + DEEP*.55*exp(-d/(r*1.7));
  col += BLU*.1*fbm(p*3.6+vec2(t*.012,-t*.009))*exp(-d/(r*1.3));
  float k=1./23.;
  float eb=sdRR(p,U1,k), Lb=exp(-d/(r*.55));
  if(eb>0.) col += mix(ICE,WH,.25)*1.3*br*Lb*exp(-eb/.0035) + mix(BLU,ICE,.4)*.45*Lb*exp(-eb/.035);
  float ef=sdRR(p,U2,k), Lf=exp(-d/(r*.75)), top=1.-smoothstep(-.005,.03,p.y-U2.y);
  if(ef>0.){ col += mix(ICE,WH,.3)*1.1*br*Lf*exp(-ef/.004)*top; col *= 1.-.6*exp(-ef/.05)*smoothstep(-.02,.06,p.y-U2.y); }
  col *= mix(1.,.35,smoothstep(.2,.95,length(p-vec2(.5*A,.45))));
  col = 1.-exp(-col*1.1);
  col += GROUND;
  float n=h12(gl_FragCoord.xy)+h12(gl_FragCoord.xy+17.)-1.;
  col += n*(1.6/255.) + (h12(gl_FragCoord.yx*1.3)-.5)*.012*(1.-col);
  o=vec4(col,1.);
}`;

const VERT_GL = `#version 300 es
const vec2 P[3]=vec2[3](vec2(-1.,-1.),vec2(3.,-1.),vec2(-1.,3.));
void main(){ gl_Position=vec4(P[gl_VertexID],0.,1.); }`;

// the same maths in WGSL (its position's y already runs down)
const WGSL = `
struct U { u0: vec4f, u1: vec4f, u2: vec4f, u3: vec4f };
@group(0) @binding(0) var<uniform> u: U;
@vertex fn vs(@builtin(vertex_index) i: u32) -> @builtin(position) vec4f {
  var P = array<vec2f,3>(vec2f(-1.,-1.), vec2f(3.,-1.), vec2f(-1.,3.)); return vec4f(P[i], 0., 1.); }
fn h12(p: vec2f) -> f32 { var q = fract(vec3f(p.x,p.y,p.x)*.1031); q += dot(q, q.yzx+33.33); return fract((q.x+q.y)*q.z); }
fn n2(p: vec2f) -> f32 { let i=floor(p); var f=fract(p); f=f*f*(3.-2.*f);
  return mix(mix(h12(i),h12(i+vec2f(1.,0.)),f.x), mix(h12(i+vec2f(0.,1.)),h12(i+vec2f(1.,1.)),f.x), f.y); }
fn fbm(p0: vec2f) -> f32 { var p=p0; var s=0.; var a=.5; for (var i=0; i<4; i++) { s+=a*n2(p); p=p*2.03+vec2f(1.7,9.2); a*=.5; } return s; }
fn sdRR(p: vec2f, r: vec4f, k: f32) -> f32 { let q=abs(p-(r.xy+r.zw*.5))-r.zw*.5+k; return length(max(q,vec2f(0.)))+min(max(q.x,q.y),0.)-k; }
const WH=vec3f(1.); const ICE=vec3f(.80,.91,1.); const BLU=vec3f(.16,.46,1.); const DEEP=vec3f(.03,.09,.30); const GROUND=vec3f(.008,.009,.012);
@fragment fn fs(@builtin(position) fc: vec4f) -> @location(0) vec4f {
  let R=u.u0.xy; let t=u.u0.z; let GL=u.u0.w; let MO=u.u3.w; let A=R.x/R.y;
  let p=fc.xy/R.y;
  let c=u.u3.xy*vec2f(A,1.)+vec2f(.012*sin(t*.21),.008*cos(t*.17))*MO; let r=u.u3.z;
  let br=1.+.07*sin(t*.5236)*MO+.3*GL;
  let dp=(p-c)*vec2f(1.,1.12); let d=length(dp);
  var col = ICE*1.2*br*exp(-d*d/(r*r*.16)) + mix(BLU,ICE,vec3f(.35))*br*exp(-d/(r*.42)) + BLU*.26*exp(-d/(r*.9)) + DEEP*.55*exp(-d/(r*1.7));
  col += BLU*.1*fbm(p*3.6+vec2f(t*.012,-t*.009))*exp(-d/(r*1.3));
  let k=1./23.;
  let eb=sdRR(p,u.u1,k); let Lb=exp(-d/(r*.55));
  if (eb>0.) { col += mix(ICE,WH,vec3f(.25))*1.3*br*Lb*exp(-eb/.0035) + mix(BLU,ICE,vec3f(.4))*.45*Lb*exp(-eb/.035); }
  let ef=sdRR(p,u.u2,k); let Lf=exp(-d/(r*.75)); let top=1.-smoothstep(-.005,.03,p.y-u.u2.y);
  if (ef>0.) { col += mix(ICE,WH,vec3f(.3))*1.1*br*Lf*exp(-ef/.004)*top; col *= 1.-.6*exp(-ef/.05)*smoothstep(-.02,.06,p.y-u.u2.y); }
  col *= mix(1.,.35,smoothstep(.2,.95,length(p-vec2f(.5*A,.45))));
  col = 1.-exp(-col*1.1);
  col += GROUND;
  let n=h12(fc.xy)+h12(fc.xy+17.)-1.;
  col += n*(1.6/255.) + (h12(fc.yx*1.3)-.5)*.012*(1.-col);
  return vec4f(col,1.); }`;

export async function wireEngineLight(root) {
  if (root.__light) return root.__light;
  const FORCE = new URLSearchParams(location.search).get('gl');
  const S = (root.__light = { path: 'css', initMs: 0, frames: 0, ready: false });
  const T0 = performance.now();
  const L = [...root.querySelectorAll('.en-c')].map((card) => ({
    card, th: card.querySelector('.en-th'), cv: card.querySelector('canvas.en-lt'), bk: card.querySelector('.en-bk'), fp: card.querySelector('.en-fp'),
    vis: false, u: new Float32Array(16),
  }));

  // the places: the bloom from the CSS, the panels from their boxes, in thumb heights; the rim's highlight under the bloom
  const place = () => {
    for (const l of L) {
      const cs = getComputedStyle(l.th), b = l.th.getBoundingClientRect(), H = b.height || 1;
      const box = (e) => { const r = e.getBoundingClientRect(); return [(r.left - b.left) / H, (r.top - b.top) / H, r.width / H, r.height / H]; };
      const lx = parseFloat(cs.getPropertyValue('--lx')) || 0.6, ly = parseFloat(cs.getPropertyValue('--ly')) || 0.35, lr = parseFloat(cs.getPropertyValue('--lr')) || 0.34;
      // a back plane that is not a flat panel (the Measured sheet, tilted) has no silhouette to wrap: its box goes off the thumb
      l.u.set(l.bk.hasAttribute('data-free') ? [-9, -9, 0.01, 0.01] : box(l.bk), 4); l.u.set(box(l.fp), 8); l.u[12] = lx; l.u[13] = ly; l.u[14] = lr;
      const f = l.fp.getBoundingClientRect(), rx = ((lx * b.width + b.left - f.left) / (f.width || 1)) * 100;
      l.fp.style.setProperty('--rx', `${Math.max(12, Math.min(88, rx)).toFixed(1)}%`);
    }
  };
  let draw = null, still = null, raf = 0;
  place();
  new ResizeObserver(() => { place(); if (still && (RM.matches || !raf)) still(); }).observe(root);

  const css = () => { root.classList.add('lt-css'); root.classList.remove('lt-gpu'); S.path = 'css'; S.initMs = performance.now() - T0; S.ready = true; return S; };
  if (FORCE === 'css') return css();
  const size = (l) => {
    const d = Math.min(2, devicePixelRatio || 1), w = Math.round(l.cv.clientWidth * d), h = Math.round(l.cv.clientHeight * d);
    if (l.cv.width !== w || l.cv.height !== h) { l.cv.width = w; l.cv.height = h; }
    return [w, h];
  };
  const order = FORCE === 'webgl' ? ['webgl'] : FORCE === 'webgpu' ? ['webgpu'] : ['webgpu', 'webgl'];
  for (const p of order) {
    try {
      if (p === 'webgpu') {
        const dev = await gpuDevice(), fmt = navigator.gpu.getPreferredCanvasFormat();
        const mod = dev.createShaderModule({ code: WGSL });
        const info = await mod.getCompilationInfo();
        if (info.messages.some((m) => m.type === 'error')) throw new Error(info.messages.map((m) => m.message).join('; '));
        const pipe = await dev.createRenderPipelineAsync({ layout: 'auto', vertex: { module: mod, entryPoint: 'vs' }, fragment: { module: mod, entryPoint: 'fs', targets: [{ format: fmt }] }, primitive: { topology: 'triangle-list' } });
        for (const l of L) {
          l.ctx = l.cv.getContext('webgpu');
          if (!l.ctx) throw new Error('no webgpu canvas');
          l.ctx.configure({ device: dev, format: fmt, alphaMode: 'opaque' });
          l.buf = dev.createBuffer({ size: 64, usage: GPUBufferUsage.UNIFORM | GPUBufferUsage.COPY_DST });
          l.bg = dev.createBindGroup({ layout: pipe.getBindGroupLayout(0), entries: [{ binding: 0, resource: { buffer: l.buf } }] });
        }
        draw = (l) => {
          const [w, h] = size(l); l.u[0] = w; l.u[1] = h; dev.queue.writeBuffer(l.buf, 0, l.u);
          const enc = dev.createCommandEncoder();
          const pass = enc.beginRenderPass({ colorAttachments: [{ view: l.ctx.getCurrentTexture().createView(), loadOp: 'clear', storeOp: 'store', clearValue: { r: 0, g: 0, b: 0, a: 1 } }] });
          pass.setPipeline(pipe); pass.setBindGroup(0, l.bg); pass.draw(3); pass.end(); dev.queue.submit([enc.finish()]);
        };
      } else {
        for (const l of L) {
          const gl = (l.gl = l.cv.getContext('webgl2', { alpha: false, antialias: false, premultipliedAlpha: false }));
          if (!gl) throw new Error('no webgl2');
          const sh = (t, s) => { const o = gl.createShader(t); gl.shaderSource(o, s); gl.compileShader(o); if (!gl.getShaderParameter(o, gl.COMPILE_STATUS)) throw new Error(gl.getShaderInfoLog(o)); return o; };
          const pr = gl.createProgram();
          gl.attachShader(pr, sh(gl.VERTEX_SHADER, VERT_GL)); gl.attachShader(pr, sh(gl.FRAGMENT_SHADER, GLSL)); gl.linkProgram(pr);
          if (!gl.getProgramParameter(pr, gl.LINK_STATUS)) throw new Error(gl.getProgramInfoLog(pr));
          l.pr = pr; l.loc = ['U0', 'U1', 'U2', 'U3'].map((n) => gl.getUniformLocation(pr, n)); l.vao = gl.createVertexArray();
        }
        draw = (l) => {
          const gl = l.gl, [w, h] = size(l); l.u[0] = w; l.u[1] = h;
          gl.viewport(0, 0, w, h); gl.useProgram(l.pr); gl.bindVertexArray(l.vao);
          l.loc.forEach((loc, i) => gl.uniform4fv(loc, l.u.subarray(i * 4, i * 4 + 4)));
          gl.drawArrays(gl.TRIANGLES, 0, 3);
        };
      }
      S.path = p;
      break;
    } catch (e) {
      draw = null;
      console.info(`light: ${p} unavailable (${e.message || e})`);
      // a canvas that got a context of one kind cannot take another: fresh canvases before the next path
      L.forEach((l) => { l.ctx = l.gl = null; const n = l.cv.cloneNode(false); l.cv.replaceWith(n); l.cv = n; });
    }
  }
  if (!draw) return css();
  root.classList.add('lt-gpu'); root.classList.remove('lt-css');
  S.initMs = performance.now() - T0;

  let tAcc = 0, last = 0;
  const frame = (now) => {
    raf = 0;
    const live = !RM.matches && !document.hidden && L.some((l) => l.vis);
    if (!live) { last = 0; return; }
    tAcc += last ? Math.min(100, now - last) / 1000 : 0;
    last = now;
    const br = (0.5 + 0.5 * Math.sin(tAcc * 0.5236)).toFixed(3);
    for (const l of L) {
      if (!l.vis) continue;
      l.u[2] = tAcc + 20; l.u[3] = l.card.__glow || 0; l.u[15] = 1;
      draw(l); S.frames++;
      l.card.style.setProperty('--br', br);
    }
    raf = requestAnimationFrame(frame);
  };
  const kick = () => { if (!raf) raf = requestAnimationFrame(frame); };
  // reduced motion, or before the first frame: one settled frame per card, no drift, no breath
  still = () => L.forEach((l) => { l.u[2] = 20; l.u[3] = 0; l.u[15] = 0; draw(l); l.card.style.setProperty('--br', '.5'); });
  still();
  const io = new IntersectionObserver((es) => {
    es.forEach((e) => { const l = L.find((x) => x.card === e.target); if (l) l.vis = e.isIntersecting; });
    if (RM.matches) still(); else kick();
  }, { threshold: 0 });
  L.forEach((l) => io.observe(l.card));
  document.addEventListener('visibilitychange', kick);
  RM.addEventListener('change', () => { still(); kick(); });
  S.ready = true;
  return S;
}
