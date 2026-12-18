/**
 * The site's one motion system. Everything that moves runs from here:
 *
 * - one clock (a single `requestAnimationFrame` loop) that every animated
 *   thing subscribes to, so things that change together share a time;
 * - films (`video[data-film]`) play only while enough of them is on
 *   screen, and never under `prefers-reduced-motion`, where the poster
 *   stays;
 * - reveals (`[data-reveal]`) rise once when they enter, with the tokens'
 *   duration and curve; transforms and opacity only, so nothing shifts;
 * - sequences (`[data-sequence]`) show their children one after another
 *   on the clock, then hold, then start again;
 * - the one dithered gradient canvas (`canvas[data-dither]`), WebGPU when
 *   the browser has it, Canvas 2D otherwise, static under reduced motion.
 *
 * The clock stops when nothing subscribed is on screen or the tab is
 * hidden, so an idle page costs nothing.
 */

type Tick = (t: number) => void;

const reduced = () => window.matchMedia("(prefers-reduced-motion: reduce)").matches;

// ------------------------------------------------------------------ clock

const subscribers = new Map<Element, Tick>();
const onScreen = new Set<Element>();
let frame = 0;
let started = 0;

function loop(now: number) {
  frame = 0;
  if (!started) started = now;
  const t = (now - started) / 1000;
  for (const el of onScreen) subscribers.get(el)?.(t);
  wake();
}

function wake() {
  if (frame || document.hidden || reduced() || onScreen.size === 0) return;
  frame = requestAnimationFrame(loop);
}

function sleep() {
  if (frame) cancelAnimationFrame(frame);
  frame = 0;
}

/** Calls `tick` with the shared time while `el` is on screen. */
export function subscribe(el: Element, tick: Tick) {
  subscribers.set(el, tick);
  watch.observe(el);
  // Under reduced motion the subscriber draws its still frame once.
  if (reduced()) tick(0);
}

const watch = new IntersectionObserver(
  (entries) => {
    for (const e of entries) {
      if (e.isIntersecting) onScreen.add(e.target);
      else onScreen.delete(e.target);
    }
    if (onScreen.size) wake();
    else sleep();
  },
  { rootMargin: "80px 0px" },
);

// ------------------------------------------------------------------ films

const filmWatch = new IntersectionObserver(
  (entries) => {
    for (const e of entries) {
      const v = e.target as HTMLVideoElement;
      if (v.dataset.film === "hover") continue;
      if (e.isIntersecting && e.intersectionRatio >= 0.35 && !reduced()) play(v);
      else v.pause();
    }
  },
  { threshold: [0, 0.35, 0.6] },
);

function play(v: HTMLVideoElement) {
  v.muted = true;
  if (v.preload === "none") v.preload = "auto";
  v.play().then(
    () => v.closest(".frame")?.classList.add("is-playing"),
    () => {
      // Autoplay refused (data saver, policy): the poster stays.
    },
  );
}

function films() {
  const hoverable = window.matchMedia("(hover: hover) and (pointer: fine)").matches;
  for (const v of document.querySelectorAll<HTMLVideoElement>("video[data-film]")) {
    if (v.dataset.film === "hover" && hoverable) {
      const card = v.closest<HTMLElement>("[data-card]") ?? v;
      card.addEventListener("pointerenter", () => !reduced() && play(v));
      card.addEventListener("pointerleave", () => {
        v.pause();
        v.closest(".frame")?.classList.remove("is-playing");
      });
      card.addEventListener("focusin", () => !reduced() && play(v));
      card.addEventListener("focusout", () => v.pause());
    } else {
      if (v.dataset.film === "hover") v.dataset.film = "view";
      filmWatch.observe(v);
    }
  }
}

// ---------------------------------------------------------------- reveals

function reveals() {
  const els = document.querySelectorAll<HTMLElement>("[data-reveal]");
  if (reduced()) {
    els.forEach((el) => el.classList.add("is-in"));
    return;
  }
  const io = new IntersectionObserver(
    (entries) => {
      for (const e of entries) {
        if (!e.isIntersecting) continue;
        e.target.classList.add("is-in");
        io.unobserve(e.target);
      }
    },
    { rootMargin: "0px 0px -8% 0px" },
  );
  els.forEach((el) => {
    // Already on screen at load: shown at once, no rise.
    if (el.getBoundingClientRect().top < innerHeight) el.classList.add("is-in", "no-rise");
    else io.observe(el);
  });
}

// -------------------------------------------------------------- sequences

/** Children appear one per `step` seconds, hold, then start over. */
function sequences() {
  for (const el of document.querySelectorAll<HTMLElement>("[data-sequence]")) {
    const items = [...el.children] as HTMLElement[];
    const step = Number(el.dataset.step ?? 0.9);
    const hold = Number(el.dataset.hold ?? 4);
    const period = items.length * step + hold;
    let begin = -1;
    el.classList.add("is-sequenced");
    subscribe(el, (t) => {
      if (reduced()) {
        items.forEach((i) => i.classList.add("is-on"));
        return;
      }
      if (begin < 0) begin = t;
      const local = (t - begin) % period;
      items.forEach((item, i) => item.classList.toggle("is-on", local >= i * step));
    });
  }
}

// ------------------------------------------------------------ live lines

/** A scene line that brightens across in step with its film's clock. */
function liveLines() {
  for (const el of document.querySelectorAll<HTMLElement>("[data-live-for]")) {
    const v = document.getElementById(el.dataset.liveFor!) as HTMLVideoElement | null;
    if (!v) continue;
    subscribe(el, () => {
      const p = v.duration ? v.currentTime / v.duration : 0;
      el.style.setProperty("--live", p.toFixed(4));
    });
  }
}

// ----------------------------------------------------------------- dither

const PASTELS = [
  [0xd3, 0xdd, 0xff],
  [0xb8, 0xda, 0xff],
  [0xd6, 0xc1, 0xff],
  [0xc4, 0xc3, 0xff],
].map((c) => c.map((x) => Math.pow(x / 255, 2.2)));

const WGSL = /* wgsl */ `
struct U { res: vec2f, t: f32, cell: f32, c0: vec4f, c1: vec4f, c2: vec4f, c3: vec4f };
@group(0) @binding(0) var<uniform> u: U;

@vertex fn vs(@builtin(vertex_index) i: u32) -> @builtin(position) vec4f {
  var p = array<vec2f, 3>(vec2f(-1.0, -3.0), vec2f(-1.0, 1.0), vec2f(3.0, 1.0));
  return vec4f(p[i], 0.0, 1.0);
}

fn bayer(p: vec2u) -> f32 {
  let x = p.x & 7u;
  let y = p.y & 7u;
  let xy = x ^ y;
  let v = ((xy & 1u) << 5u) | ((y & 1u) << 4u) | ((xy & 2u) << 2u) | ((y & 2u) << 1u) | ((xy & 4u) >> 1u) | ((y & 4u) >> 2u);
  return (f32(v) + 0.5) / 64.0;
}

fn blob(uv: vec2f, c: vec2f, r: f32) -> f32 {
  let d = length((uv - c) * vec2f(u.res.x / u.res.y, 1.0));
  return exp(-d * d / (r * r));
}

@fragment fn fs(@builtin(position) pos: vec4f) -> @location(0) vec4f {
  let uv = pos.xy / u.res;
  let t = u.t * 0.05;
  let w0 = blob(uv, vec2f(0.2 + 0.15 * sin(t * 1.3), 0.3 + 0.2 * cos(t)), 0.7);
  let w1 = blob(uv, vec2f(0.75 + 0.12 * cos(t * 0.9), 0.4 + 0.25 * sin(t * 1.1)), 0.75);
  let w2 = blob(uv, vec2f(0.5 + 0.3 * sin(t * 0.7 + 1.0), 0.8 + 0.1 * cos(t * 1.7)), 0.65);
  let w3 = blob(uv, vec2f(0.95 + 0.1 * sin(t * 1.9), 0.0 + 0.2 * sin(t * 0.8)), 0.6);
  let sum = w0 + w1 + w2 + w3 + 0.12;
  let lin = (u.c0.rgb * w0 + u.c1.rgb * w1 + u.c2.rgb * w2 + u.c3.rgb * w3 + vec3f(1.0) * 0.12) / sum;
  let srgb = pow(lin, vec3f(1.0 / 2.2));
  let levels = 48.0;
  let cell = vec2u(pos.xy / u.cell);
  let d = bayer(cell) - 0.5;
  let q = floor(srgb * levels + d + 0.5) / levels;
  return vec4f(q, 1.0);
}
`;

async function webgpu(canvas: HTMLCanvasElement): Promise<boolean> {
  // eslint-disable-next-line @typescript-eslint/no-explicit-any -- WebGPU types are not in the DOM lib yet.
  const gpu = (navigator as any).gpu;
  if (!gpu) return false;
  const adapter = await gpu.requestAdapter().catch(() => null);
  if (!adapter) return false;
  const device = await adapter.requestDevice();
  // eslint-disable-next-line @typescript-eslint/no-explicit-any
  const ctx = canvas.getContext("webgpu") as any;
  if (!ctx) return false;
  const format = gpu.getPreferredCanvasFormat();
  ctx.configure({ device, format, alphaMode: "opaque" });
  const module = device.createShaderModule({ code: WGSL });
  const pipeline = device.createRenderPipeline({
    layout: "auto",
    vertex: { module, entryPoint: "vs" },
    fragment: { module, entryPoint: "fs", targets: [{ format }] },
  });
  const ubo = device.createBuffer({ size: 80, // eslint-disable-next-line @typescript-eslint/no-explicit-any
    usage: (globalThis as any).GPUBufferUsage.UNIFORM | (globalThis as any).GPUBufferUsage.COPY_DST });
  const bind = device.createBindGroup({
    layout: pipeline.getBindGroupLayout(0),
    entries: [{ binding: 0, resource: { buffer: ubo } }],
  });
  const data = new Float32Array(20);
  PASTELS.forEach((c, i) => data.set([...c, 1], 4 + i * 4));
  const draw = (t: number) => {
    data[0] = canvas.width;
    data[1] = canvas.height;
    data[2] = t;
    data[3] = Math.max(1, Math.round(devicePixelRatio));
    device.queue.writeBuffer(ubo, 0, data);
    const enc = device.createCommandEncoder();
    const pass = enc.beginRenderPass({
      colorAttachments: [
        { view: ctx.getCurrentTexture().createView(), loadOp: "clear", storeOp: "store", clearValue: [1, 1, 1, 1] },
      ],
    });
    pass.setPipeline(pipeline);
    pass.setBindGroup(0, bind);
    pass.draw(3);
    pass.end();
    device.queue.submit([enc.finish()]);
  };
  subscribe(canvas, draw);
  draw(0);
  return true;
}

/** The fallback: the same gradient and dither, drawn at half size, slower. */
function canvas2d(canvas: HTMLCanvasElement) {
  const ctx = canvas.getContext("2d");
  if (!ctx) return;
  const B = [0, 32, 8, 40, 2, 34, 10, 42, 48, 16, 56, 24, 50, 18, 58, 26, 12, 44, 4, 36, 14, 46, 6, 38, 60, 28, 52, 20, 62, 30, 54, 22, 3, 35, 11, 43, 1, 33, 9, 41, 51, 19, 59, 27, 49, 17, 57, 25, 15, 47, 7, 39, 13, 45, 5, 37, 63, 31, 55, 23, 61, 29, 53, 21];
  const w = (canvas.width = Math.max(1, Math.round(canvas.clientWidth / 2)));
  const h = (canvas.height = Math.max(1, Math.round(canvas.clientHeight / 2)));
  const img = ctx.createImageData(w, h);
  let last = -1;
  const draw = (t: number) => {
    if (t - last < 0.25 && last >= 0) return;
    last = t;
    const s = t * 0.05;
    const centres = [
      [0.2 + 0.15 * Math.sin(s * 1.3), 0.3 + 0.2 * Math.cos(s), 0.7],
      [0.75 + 0.12 * Math.cos(s * 0.9), 0.4 + 0.25 * Math.sin(s * 1.1), 0.75],
      [0.5 + 0.3 * Math.sin(s * 0.7 + 1), 0.8 + 0.1 * Math.cos(s * 1.7), 0.65],
      [0.95 + 0.1 * Math.sin(s * 1.9), 0.2 * Math.sin(s * 0.8), 0.6],
    ];
    const ar = w / h;
    for (let y = 0; y < h; y++) {
      for (let x = 0; x < w; x++) {
        const u = x / w;
        const v = y / h;
        let sum = 0.12;
        const c = [0.12, 0.12, 0.12];
        centres.forEach(([cx, cy, r], i) => {
          const dx = (u - cx) * ar;
          const dy = v - cy;
          const wt = Math.exp(-(dx * dx + dy * dy) / (r * r));
          sum += wt;
          for (let k = 0; k < 3; k++) c[k] += PASTELS[i][k] * wt;
        });
        const d = (B[(y & 7) * 8 + (x & 7)] + 0.5) / 64 - 0.5;
        const o = (y * w + x) * 4;
        for (let k = 0; k < 3; k++) {
          const srgb = Math.pow(c[k] / sum, 1 / 2.2);
          img.data[o + k] = Math.round((Math.floor(srgb * 48 + d + 0.5) / 48) * 255);
        }
        img.data[o + 3] = 255;
      }
    }
    ctx.putImageData(img, 0, 0);
  };
  subscribe(canvas, draw);
  draw(0);
}

function dither() {
  const canvas = document.querySelector<HTMLCanvasElement>("canvas[data-dither]");
  if (!canvas) return;
  const size = () => {
    const dpr = Math.min(2, devicePixelRatio || 1);
    canvas.width = Math.round(canvas.clientWidth * dpr);
    canvas.height = Math.round(canvas.clientHeight * dpr);
  };
  size();
  webgpu(canvas)
    .catch(() => false)
    .then((ok) => {
      canvas.dataset.dither = ok ? "webgpu" : "canvas2d";
      if (!ok) canvas2d(canvas);
      canvas.closest(".frame")?.classList.add("is-drawn");
      if (ok) addEventListener("resize", size, { passive: true });
    });
}

// ------------------------------------------------------------------ start

let running = false;

/** Starts the motion system once per page load. */
export function start() {
  if (running) return;
  running = true;
  document.documentElement.classList.add("motion");
  films();
  reveals();
  sequences();
  liveLines();
  dither();
  document.addEventListener("visibilitychange", () => (document.hidden ? sleep() : wake()));
  window.matchMedia("(prefers-reduced-motion: reduce)").addEventListener("change", () => {
    if (reduced()) {
      sleep();
      document.querySelectorAll<HTMLVideoElement>("video[data-film]").forEach((v) => v.pause());
    } else wake();
  });
}
