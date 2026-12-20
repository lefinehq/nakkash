// The footer's giant wordmark in relief (trial take 6, 2026-12-20, after Unicorn Studio's footer, reports/nakkash-landing/
// cta-footer/round2), loaded by components/site/footer.tsx when the footer is first seen with `?cf=6`.
//
// The brand's W22 is set across the page and cut by the page's end. Its letters are glossy graphite slabs seen from a little
// above: a front face with a rounded bevel and, behind it, the slab's top running back to a vanishing point far above the
// page. One light stands behind the letters (the T2 family's rule: an ice key from behind, a cool white rim, emission only
// where nakkash acts): it blooms ice into blue over the letters' tops, draws a white-hot line along each slab's back edge
// and catches the bevels. It drifts along the word over 16 s, and follows the pointer while it is over the footer.
//
// The letters are measured once per size on 2D canvases (the face, its bevel as a blurred height field, the slab's depth as
// 24 scaled copies toward the vanishing point, a wide blur for the bloom) and packed into one texture; the shader only lights
// them. Paths: WebGPU on the page's one device (behaviour/gpu.js), else WebGL2 with the same maths, else the SVG under the
// canvas, filled by CSS (`wm-css` on the box). `?gl=webgpu|webgl|css` forces one; `box.__wm` reports the path and the draws.
// It draws only while the box is on screen and the tab is shown; reduced motion draws one still frame.
import { gpuDevice } from './gpu.js';

const RM = matchMedia('(prefers-reduced-motion: reduce)');
/** where the word sits in its box: its width, and its top (fractions of the box); the CSS fallback reads the same numbers */
const FILL = 0.98, TOP = 0.42, STEPS = 24, DEPTH = 0.024, VP = -3.2;

function textures(w, h, vb, ds) {
  const [vx, vy, vw, vh] = vb.split(/[\s,]+/).map(Number);
  const s = (w * FILL) / vw, x0 = (w - vw * s) / 2, y0 = h * TOP, Hw = vh * s;
  const path = new Path2D(); ds.forEach((d) => path.addPath(new Path2D(d)));
  const vpx = w / 2, vpy = y0 + VP * Hw;
  const layer = (fn) => { const c = new OffscreenCanvas(w, h), x = c.getContext('2d', { willReadFrequently: true }); fn(x); return x.getImageData(0, 0, w, h).data; };
  // the word, scaled by k about the vanishing point (k = 1 is the face)
  const word = (x, k = 1) => { x.setTransform(s * k, 0, 0, s * k, vpx + (x0 - vx * s - vpx) * k, vpy + (y0 - vy * s - vpy) * k); x.fill(path); };
  const face = layer((x) => { x.fillStyle = '#fff'; word(x); });
  const bev = layer((x) => { x.filter = `blur(${Math.max(1.5, Hw * 0.022)}px)`; x.fillStyle = '#fff'; word(x); });
  const dep = layer((x) => {
    x.fillStyle = '#fff'; x.fillRect(0, 0, w, h);
    for (let i = STEPS; i >= 1; i--) { const g = Math.round((i / (STEPS + 1)) * 250); x.fillStyle = `rgb(${g},${g},${g})`; word(x, 1 - (DEPTH * i) / STEPS); }
    x.fillStyle = '#000'; word(x);
  });
  const glow = layer((x) => { x.filter = `blur(${Hw * 0.16}px)`; x.fillStyle = '#fff'; word(x, 1 - DEPTH); });
  const out = new Uint8Array(w * h * 4);
  for (let i = 0; i < out.length; i += 4) { out[i] = face[i + 3]; out[i + 1] = (bev[i + 3] * bev[i]) / 255; out[i + 2] = dep[i]; out[i + 3] = (glow[i + 3] * glow[i]) / 255; }
  return { data: out, top: y0 / h, hw: Hw / h };
}

const GLSL = `#version 300 es
precision highp float;
uniform sampler2D T;
uniform vec4 U0; // res.x, res.y, time, light x (fraction)
uniform vec4 U1; // word top, word height (fractions of the box height), motion, -
out vec4 o;
float h12(vec2 p){ vec3 q=fract(vec3(p.xyx)*.1031); q+=dot(q,q.yzx+33.33); return fract((q.x+q.y)*q.z); }
const vec3 WH=vec3(1.), ICE=vec3(.80,.91,1.), BLU=vec3(.16,.46,1.), DEEP=vec3(.03,.09,.30);
void main(){
  vec2 R=U0.xy; vec2 fc=vec2(gl_FragCoord.x, R.y-gl_FragCoord.y); vec2 uv=fc/R; vec2 px=1./R;
  vec4 s=texture(T,uv);
  float hw=U1.y*R.y;                                   // the word's height in pixels
  float gx=texture(T,uv+vec2(px.x,0.)).g-texture(T,uv-vec2(px.x,0.)).g;
  float gy=texture(T,uv+vec2(0.,px.y)).g-texture(T,uv-vec2(0.,px.y)).g;
  float gb=texture(T,uv+vec2(0.,.05*hw/R.y)).a;         // the bloom, risen over the letters
  float face=s.r, dep=s.b, inslab=step(dep,.985)*(1.-step(.5,face));
  float lx=U0.w*R.x, dx=(fc.x-lx)/hw;
  float Lw=exp(-dx*dx*.18), Lc=exp(-dx*dx*1.1);        // the light's wide body and its core, along the word
  float above=clamp((U1.x*R.y+.15*hw-fc.y)/(hw*.9),0.,1.);
  // behind: the bloom over the letters, and a low haze along the word's top
  vec3 col=(DEEP*.4+BLU*.62*Lw+ICE*1.25*Lc)*gb*(.35+.65*above);
  col+=BLU*.05*Lw*exp(-pow((fc.y-U1.x*R.y)/(hw*.55),2.));
  // the slabs' tops: graphite, brighter toward the back, a white-hot line on the back edge where the light is
  float d=dep/.985;
  vec3 top=mix(vec3(.016,.018,.024),vec3(.05,.058,.075),d)*(.6+.8*Lw);
  float rim=smoothstep(.72,.97,d);
  top+=(mix(ICE,WH,.5)*3.*Lc+BLU*.6*Lw)*rim*rim+ICE*.12*Lc*d;
  col=mix(col,top,inslab);
  // the faces: dark glossy graphite, the bevels catching the light (from behind and above, at the light's place)
  vec3 n=normalize(vec3(-gx*3.2,-gy*3.2,1.));
  vec3 L=normalize(vec3(clamp(-dx*.8,-1.,1.),-1.,.45));
  float spec=pow(max(dot(n,normalize(L+vec3(0.,0.,1.))),0.),26.);
  float edge=1.-n.z;
  float fy=clamp((fc.y-U1.x*R.y)/hw,0.,1.);
  vec3 fcol=vec3(.014,.015,.019)+vec3(.022,.026,.034)*(1.-fy)*(.5+Lw)+mix(ICE,WH,.3)*spec*(.3+2.6*Lc)*edge*2.6+BLU*.18*edge*Lw;
  col=mix(col,fcol,face);
  // the box's edges: the light dies before its sides and its top
  col*=smoothstep(0.,.07,uv.x)*smoothstep(1.,.93,uv.x)*smoothstep(0.,.3,uv.y);
  col=1.-exp(-col*1.15);
  float nz=h12(gl_FragCoord.xy)+h12(gl_FragCoord.xy+17.)-1.;
  col+=nz*(1.6/255.);
  o=vec4(col,1.);
}`;

const VERT_GL = `#version 300 es
const vec2 P[3]=vec2[3](vec2(-1.,-1.),vec2(3.,-1.),vec2(-1.,3.));
void main(){ gl_Position=vec4(P[gl_VertexID],0.,1.); }`;

// the same maths in WGSL (its position's y already runs down; every sample is taken before any choice, as WGSL asks)
const WGSL = `
struct U { u0: vec4f, u1: vec4f };
@group(0) @binding(0) var<uniform> u: U;
@group(0) @binding(1) var S: sampler;
@group(0) @binding(2) var T: texture_2d<f32>;
@vertex fn vs(@builtin(vertex_index) i: u32) -> @builtin(position) vec4f {
  var P = array<vec2f,3>(vec2f(-1.,-1.), vec2f(3.,-1.), vec2f(-1.,3.)); return vec4f(P[i], 0., 1.); }
fn h12(p: vec2f) -> f32 { var q = fract(vec3f(p.x,p.y,p.x)*.1031); q += dot(q, q.yzx+33.33); return fract((q.x+q.y)*q.z); }
const WH=vec3f(1.); const ICE=vec3f(.80,.91,1.); const BLU=vec3f(.16,.46,1.); const DEEP=vec3f(.03,.09,.30);
@fragment fn fs(@builtin(position) fc: vec4f) -> @location(0) vec4f {
  let R=u.u0.xy; let uv=fc.xy/R; let px=1./R;
  let s=textureSample(T,S,uv);
  let hw=u.u1.y*R.y;
  let gx=textureSample(T,S,uv+vec2f(px.x,0.)).g-textureSample(T,S,uv-vec2f(px.x,0.)).g;
  let gy=textureSample(T,S,uv+vec2f(0.,px.y)).g-textureSample(T,S,uv-vec2f(0.,px.y)).g;
  let gb=textureSample(T,S,uv+vec2f(0.,.05*hw/R.y)).a;
  let face=s.r; let dep=s.b; let inslab=step(dep,.985)*(1.-step(.5,face));
  let lx=u.u0.w*R.x; let dx=(fc.x-lx)/hw;
  let Lw=exp(-dx*dx*.18); let Lc=exp(-dx*dx*1.1);
  let above=clamp((u.u1.x*R.y+.15*hw-fc.y)/(hw*.9),0.,1.);
  var col=(DEEP*.4+BLU*.62*Lw+ICE*1.25*Lc)*gb*(.35+.65*above);
  col+=BLU*.05*Lw*exp(-pow((fc.y-u.u1.x*R.y)/(hw*.55),2.));
  let d=dep/.985;
  var top=mix(vec3f(.016,.018,.024),vec3f(.05,.058,.075),vec3f(d))*(.6+.8*Lw);
  let rim=smoothstep(.72,.97,d);
  top+=(mix(ICE,WH,vec3f(.5))*3.*Lc+BLU*.6*Lw)*rim*rim+ICE*.12*Lc*d;
  col=mix(col,top,vec3f(inslab));
  let n=normalize(vec3f(-gx*3.2,-gy*3.2,1.));
  let L=normalize(vec3f(clamp(-dx*.8,-1.,1.),-1.,.45));
  let spec=pow(max(dot(n,normalize(L+vec3f(0.,0.,1.))),0.),26.);
  let edge=1.-n.z;
  let fy=clamp((fc.y-u.u1.x*R.y)/hw,0.,1.);
  let fcol=vec3f(.014,.015,.019)+vec3f(.022,.026,.034)*(1.-fy)*(.5+Lw)+mix(ICE,WH,vec3f(.3))*spec*(.3+2.6*Lc)*edge*2.6+BLU*.18*edge*Lw;
  col=mix(col,fcol,vec3f(face));
  col*=smoothstep(0.,.07,uv.x)*smoothstep(1.,.93,uv.x)*smoothstep(0.,.3,uv.y);
  col=1.-exp(-col*1.15);
  let nz=h12(fc.xy)+h12(fc.xy+17.)-1.;
  col+=nz*(1.6/255.);
  return vec4f(col,1.); }`;

export async function wireWordmark(box, vb, ds) {
  if (box.__wm) return box.__wm;
  const FORCE = new URLSearchParams(location.search).get('gl');
  const S = (box.__wm = { path: 'css', initMs: 0, frames: 0, builds: 0, buildMs: 0 });
  const T0 = performance.now();
  let cv = box.querySelector('canvas.ft-lit');
  const css = () => { box.classList.add('wm-css'); box.classList.remove('wm-gpu'); S.path = 'css'; return S; };
  if (FORCE === 'css' || typeof OffscreenCanvas === 'undefined') return css();
  const u = new Float32Array(8);
  let tex = null, W = 0, H = 0;
  const measure = () => {
    const dpr = Math.min(2, devicePixelRatio || 1), cw = cv.clientWidth, ch = cv.clientHeight;
    const k = Math.min(dpr, Math.sqrt(2.4e6 / Math.max(1, cw * ch)));
    return [Math.max(2, Math.round(cw * k)), Math.max(2, Math.round(ch * k))];
  };
  const build = () => {
    const [w, h] = measure();
    if (w === W && h === H && tex) return false;
    const t = performance.now(); tex = textures(w, h, vb, ds); W = w; H = h; S.builds++; S.buildMs = Math.round(performance.now() - t);
    cv.width = w; cv.height = h; u[4] = tex.top; u[5] = tex.hw;
    return true;
  };
  let upload = null, draw = null;
  const order = FORCE === 'webgl' ? ['webgl'] : FORCE === 'webgpu' ? ['webgpu'] : ['webgpu', 'webgl'];
  build();
  for (const p of order) {
    try {
      if (p === 'webgpu') {
        const dev = await gpuDevice(), fmt = navigator.gpu.getPreferredCanvasFormat();
        const mod = dev.createShaderModule({ code: WGSL });
        const info = await mod.getCompilationInfo();
        if (info.messages.some((m) => m.type === 'error')) throw new Error(info.messages.map((m) => m.message).join('; '));
        const pipe = await dev.createRenderPipelineAsync({ layout: 'auto', vertex: { module: mod, entryPoint: 'vs' }, fragment: { module: mod, entryPoint: 'fs', targets: [{ format: fmt }] }, primitive: { topology: 'triangle-list' } });
        const ctx = cv.getContext('webgpu');
        if (!ctx) throw new Error('no webgpu canvas');
        ctx.configure({ device: dev, format: fmt, alphaMode: 'opaque' });
        const buf = dev.createBuffer({ size: 32, usage: GPUBufferUsage.UNIFORM | GPUBufferUsage.COPY_DST });
        const smp = dev.createSampler({ magFilter: 'linear', minFilter: 'linear' });
        let gt = null, bg = null;
        upload = () => {
          gt?.destroy();
          gt = dev.createTexture({ size: [W, H], format: 'rgba8unorm', usage: GPUTextureUsage.TEXTURE_BINDING | GPUTextureUsage.COPY_DST });
          dev.queue.writeTexture({ texture: gt }, tex.data, { bytesPerRow: W * 4 }, [W, H]);
          bg = dev.createBindGroup({ layout: pipe.getBindGroupLayout(0), entries: [{ binding: 0, resource: { buffer: buf } }, { binding: 1, resource: smp }, { binding: 2, resource: gt.createView() }] });
        };
        draw = () => {
          u[0] = W; u[1] = H; dev.queue.writeBuffer(buf, 0, u);
          const enc = dev.createCommandEncoder();
          const pass = enc.beginRenderPass({ colorAttachments: [{ view: ctx.getCurrentTexture().createView(), loadOp: 'clear', storeOp: 'store', clearValue: { r: 0, g: 0, b: 0, a: 1 } }] });
          pass.setPipeline(pipe); pass.setBindGroup(0, bg); pass.draw(3); pass.end(); dev.queue.submit([enc.finish()]);
        };
      } else {
        const gl = cv.getContext('webgl2', { alpha: false, antialias: false, premultipliedAlpha: false });
        if (!gl) throw new Error('no webgl2');
        const sh = (t, s) => { const o = gl.createShader(t); gl.shaderSource(o, s); gl.compileShader(o); if (!gl.getShaderParameter(o, gl.COMPILE_STATUS)) throw new Error(gl.getShaderInfoLog(o)); return o; };
        const pr = gl.createProgram();
        gl.attachShader(pr, sh(gl.VERTEX_SHADER, VERT_GL)); gl.attachShader(pr, sh(gl.FRAGMENT_SHADER, GLSL)); gl.linkProgram(pr);
        if (!gl.getProgramParameter(pr, gl.LINK_STATUS)) throw new Error(gl.getProgramInfoLog(pr));
        const loc = ['U0', 'U1'].map((n) => gl.getUniformLocation(pr, n)), vao = gl.createVertexArray(), t = gl.createTexture();
        upload = () => {
          gl.bindTexture(gl.TEXTURE_2D, t); gl.pixelStorei(gl.UNPACK_ALIGNMENT, 1);
          gl.texImage2D(gl.TEXTURE_2D, 0, gl.RGBA8, W, H, 0, gl.RGBA, gl.UNSIGNED_BYTE, tex.data);
          gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MIN_FILTER, gl.LINEAR); gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MAG_FILTER, gl.LINEAR);
          gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_WRAP_S, gl.CLAMP_TO_EDGE); gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_WRAP_T, gl.CLAMP_TO_EDGE);
        };
        draw = () => {
          u[0] = W; u[1] = H;
          gl.viewport(0, 0, W, H); gl.useProgram(pr); gl.bindVertexArray(vao); gl.activeTexture(gl.TEXTURE0); gl.bindTexture(gl.TEXTURE_2D, t);
          gl.uniform4fv(loc[0], u.subarray(0, 4)); gl.uniform4fv(loc[1], u.subarray(4, 8));
          gl.drawArrays(gl.TRIANGLES, 0, 3);
        };
      }
      upload();
      S.path = p;
      break;
    } catch (e) {
      draw = upload = null;
      console.info(`wordmark: ${p} unavailable (${e.message || e})`);
      const n = cv.cloneNode(false); cv.replaceWith(n); cv = n; W = 0; build();
    }
  }
  if (!draw) return css();
  box.classList.add('wm-gpu'); box.classList.remove('wm-css');
  S.initMs = Math.round(performance.now() - T0);

  // the light: drifts along the word over 16 s; over the footer it eases to the pointer
  const foot = box.closest('footer') || box;
  let vis = false, raf = 0, last = 0, tAcc = 0, lx = 0.38, aim = null;
  const still = () => { u[2] = 0; u[3] = 0.38; u[6] = 0; draw(); };
  const frame = (now) => {
    raf = 0;
    if (RM.matches || document.hidden || !vis) { last = 0; return; }
    const dt = last ? Math.min(100, now - last) / 1000 : 0; last = now; tAcc += dt;
    const drift = 0.5 + 0.36 * Math.sin((tAcc / 16) * Math.PI * 2 - 0.4);
    lx += ((aim ?? drift) - lx) * (1 - Math.exp(-dt * (aim == null ? 1.2 : 4)));
    u[2] = tAcc; u[3] = lx; u[6] = 1; draw(); S.frames++;
    raf = requestAnimationFrame(frame);
  };
  const kick = () => { if (!raf && !RM.matches) raf = requestAnimationFrame(frame); };
  foot.addEventListener('pointermove', (e) => { if (e.pointerType !== 'mouse') return; const r = box.getBoundingClientRect(); aim = Math.min(1, Math.max(0, (e.clientX - r.left) / r.width)); }, { passive: true });
  foot.addEventListener('pointerleave', () => { aim = null; });
  still();
  let rq = 0;
  new ResizeObserver(() => { cancelAnimationFrame(rq); rq = requestAnimationFrame(() => { if (build()) { upload(); RM.matches || !vis ? still() : kick(); } }); }).observe(cv);
  new IntersectionObserver(([e]) => { vis = e.isIntersecting; RM.matches ? still() : kick(); }).observe(box);
  document.addEventListener('visibilitychange', kick);
  RM.addEventListener('change', () => { still(); kick(); });
  return S;
}
