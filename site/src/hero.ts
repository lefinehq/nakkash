/**
 * The hero, in the browser: the agent's recorded session types itself into
 * the terminal on the shared clock (`motion.ts`), and the graphic beside it
 * draws nakkash's own renders of the scene with line annotations: the card
 * the check found off the frame, the fix the check suggested, the place the
 * agent kept instead, the render filling a strip of real frames, and the
 * four checked variants, one picked and enlarged in place.
 *
 * The server renders the opening state (`routes/index.tsx`), so the page
 * reads the same before this runs, without scripts and under reduced
 * motion, where the clock never starts.
 */
import type { Hero, Step } from "./content/hero";

type Rect = { x: number; y: number; w: number; h: number };
type Tick = (t: number) => void;
type Subscribe = (el: Element, tick: Tick) => void;

const INK = "#16171D";
const GREY = "#6F6878";
const VIO = "#6C3BFF";
const LINE = "#CFCBD5";
const MONO = '"Geist Mono", ui-monospace, monospace';
const CPS = { note: 0.02, cmd: 0.012 };
const LINE_T = 0.12;

const clamp01 = (x: number) => (x < 0 ? 0 : x > 1 ? 1 : x);
const ease = (x: number) => {
  x = clamp01(x);
  return x < 0.5 ? 4 * x * x * x : 1 - Math.pow(-2 * x + 2, 3) / 2;
};
const lerp = (a: number, b: number, k: number) => a + (b - a) * k;
const crisp = (x: number, dpr: number) => (Math.round(x * dpr - 0.5) + 0.5) / dpr;
const esc = (s: string) => s.replace(/&/g, "&amp;").replace(/</g, "&lt;");

type Timed = Step & { t0: number; typed: number; on: number; outT: number; t1: number };

export function startHero(root: HTMLElement, subscribe: Subscribe, reduced: boolean) {
  const data = JSON.parse(root.querySelector("script[type='application/json']")!.textContent!) as Hero;
  const term = root.querySelector<HTMLElement>(".term-body")!;
  const copy = root.querySelector<HTMLButtonElement>(".term-copy");
  const art = root.querySelector<HTMLElement>(".hart")!;
  const frameEl = art.querySelector<HTMLElement>(".hart-frame")!;
  const boardEl = art.querySelector<HTMLElement>(".hart-board")!;
  const cv = art.querySelector("canvas")!;
  const ctx = cv.getContext("2d")!;

  // Timeline: each step types, prints its lines, then holds.
  let acc = 0;
  const steps: Timed[] = data.steps.map((s) => {
    const t0 = acc;
    const typed = t0 + 0.25 + s.text.length * CPS[s.kind];
    const on = typed + (s.kind === "note" ? 0.15 : 0.35);
    const outT = on + s.out.length * LINE_T;
    const t1 = outT + s.hold;
    acc = t1;
    return { ...s, t0, typed, on, outT, t1 };
  });
  const R = acc;
  const at = (key: string) => steps.find((s) => s.key === key)!;
  // Open on a rendered state: the render step with its strip already full.
  const start = at(data.start);
  const offset = start.on + 3.7;

  // Images, decoded once.
  const imgs = new Map<string, HTMLImageElement>();
  const img = (src: string) => {
    let i = imgs.get(src);
    if (!i) {
      i = new Image();
      i.decoding = "async";
      i.src = src;
      i.onload = () => paint(last);
      imgs.set(src, i);
    }
    return i;
  };
  [data.frames.broken, data.frames.fixed, ...data.frames.render, ...data.variants.map((v) => v.image)].forEach(img);

  let w = 0;
  let h = 0;
  let dpr = 1;
  let F: Rect = { x: 0, y: 0, w: 0, h: 0 };
  let B: Rect = { x: 0, y: 0, w: 0, h: 0 };
  let last = 0;
  let lastHTML = "";
  let cur: Timed = start;

  const fit = () => {
    const r = cv.getBoundingClientRect();
    dpr = Math.min(devicePixelRatio || 1, 2);
    w = r.width;
    h = r.height;
    cv.width = Math.round(w * dpr);
    cv.height = Math.round(h * dpr);
    const fr = frameEl.getBoundingClientRect();
    const br = boardEl.getBoundingClientRect();
    F = { x: fr.left - r.left, y: fr.top - r.top, w: fr.width, h: fr.height };
    B = { x: br.left - r.left, y: br.top - r.top, w: br.width, h: br.height };
    paint(last);
  };

  // ------------------------------------------------------------ drawing
  const draw = (src: string, r: Rect, alpha = 1) => {
    const i = img(src);
    if (!i.complete || !i.naturalWidth) return;
    ctx.save();
    ctx.globalAlpha = alpha;
    ctx.drawImage(i, r.x, r.y, r.w, r.h);
    ctx.restore();
  };
  const box = (r: Rect, colour: string, dash?: number[], alpha = 1) => {
    ctx.save();
    ctx.globalAlpha = alpha;
    ctx.lineWidth = 1;
    ctx.strokeStyle = colour;
    if (dash) ctx.setLineDash(dash);
    ctx.strokeRect(crisp(r.x, dpr), crisp(r.y, dpr), Math.round(r.w), Math.round(r.h));
    ctx.restore();
  };
  const small = () => w < 520;
  /** A mono label on a white chip, kept inside the graphic. */
  const label = (x: number, y: number, text: string, colour = VIO, alpha = 1, align: "left" | "right" = "left") => {
    ctx.save();
    ctx.globalAlpha = alpha;
    const size = small() ? 11 : 12.5;
    ctx.font = `500 ${size}px ${MONO}`;
    const tw = ctx.measureText(text).width;
    const pw = tw + 12;
    const ph = size + 9;
    let x0 = align === "left" ? x : x - pw;
    x0 = Math.max(1, Math.min(w - pw - 1, x0));
    const y0 = Math.max(1, Math.min(h - ph - 1, y - ph / 2));
    ctx.fillStyle = "#fff";
    ctx.fillRect(x0, y0, pw, ph);
    ctx.lineWidth = 1;
    ctx.strokeStyle = colour === VIO ? "#D9CCFF" : LINE;
    ctx.strokeRect(crisp(x0, dpr), crisp(y0, dpr), Math.round(pw), Math.round(ph));
    ctx.fillStyle = colour;
    ctx.textBaseline = "middle";
    ctx.fillText(text, x0 + 6, y0 + ph / 2 + 0.5);
    ctx.restore();
  };
  /** Comp px (1920x1080) on the frame rect. */
  const comp = (c: number[]): Rect => {
    const s = F.w / 1920;
    return { x: F.x + c[0] * s, y: F.y + c[1] * s, w: c[2] * s, h: c[3] * s };
  };
  const cardBox = (r: Rect, colour: string, dash: number[] | undefined, alpha: number) => {
    ctx.save();
    ctx.globalAlpha = alpha;
    ctx.beginPath();
    ctx.rect(0, 0, w, h);
    ctx.clip();
    ctx.lineWidth = 1;
    ctx.strokeStyle = colour;
    if (dash) ctx.setLineDash(dash);
    ctx.beginPath();
    ctx.roundRect(r.x + 0.5, r.y + 0.5, r.w, r.h, 24 * (F.w / 1920));
    ctx.stroke();
    ctx.restore();
  };

  /** The card past the frame's bottom edge: its outline in the board below,
      clipped to the graphic, and the check's own overflow number. */
  const overflow = (alpha: number, text: string) => {
    const r = comp(data.geo.off);
    const y0 = F.y + F.h;
    ctx.save();
    ctx.beginPath();
    ctx.rect(F.x - 1, y0, F.w + 2, B.y + B.h - y0);
    ctx.clip();
    cardBox(r, VIO, [4, 3], alpha);
    ctx.restore();
    const xa = r.x + r.w + 14;
    const y1 = Math.min(r.y + r.h, B.y + B.h - 2);
    ctx.save();
    ctx.globalAlpha = alpha;
    ctx.strokeStyle = VIO;
    ctx.lineWidth = 1;
    ctx.beginPath();
    ctx.moveTo(xa, y0);
    ctx.lineTo(xa, y1);
    ctx.moveTo(xa - 5, y0);
    ctx.lineTo(xa + 5, y0);
    ctx.stroke();
    ctx.restore();
    label(xa + 8, (y0 + y1) / 2, text, VIO, alpha);
  };

  const strip = (p: number) => {
    const n = 4;
    const gap = 8;
    const cw = (B.w - gap * (n - 1)) / n;
    const ch = Math.min(B.h, (cw * 9) / 16);
    const cwf = (ch * 16) / 9;
    for (let j = 0; j < n; j++) {
      const k = clamp01((p - j / n) * n);
      if (k <= 0) continue;
      const r = { x: B.x + j * (cwf + gap), y: B.y, w: cwf, h: ch };
      const src = data.frames.render[Math.round((j / (n - 1)) * (data.frames.render.length - 1))];
      draw(src, r, ease(k));
      box(r, LINE, undefined, ease(k));
    }
  };

  /** The four variants in a 2x2 grid over the whole graphic; the pick
      grows in place and the others step back. */
  const variants = (fan: number, pick: number) => {
    const gap = small() ? 10 : 16;
    const lab = small() ? 22 : 26;
    const cw = (w - gap) / 2;
    const ch = (h - gap) / 2 - lab;
    data.variants.forEach((v, j) => {
      const col = j % 2;
      const row = Math.floor(j / 2);
      const a = v.w / v.h;
      let bw = Math.min(cw, ch * a);
      let bh = bw / a;
      const cx = col * (cw + gap) + cw / 2;
      const cy = row * (ch + lab + gap) + ch / 2;
      const isPick = v.id === data.pick;
      let x = cx - bw / 2;
      let y = cy - bh / 2;
      if (isPick && pick > 0) {
        // Anchored on its corner nearest the centre, up to 1.4x.
        const k = lerp(1, Math.min(1.4, (w * 0.62) / bw, (h * 0.78) / bh), ease(pick));
        const ax = col === 0 ? x + bw : x;
        const ay = row === 0 ? y + bh : y;
        bw *= k;
        bh *= k;
        x = col === 0 ? ax - bw : ax;
        y = row === 0 ? ay - bh : ay;
        x = Math.max(0, Math.min(w - bw, x));
        y = Math.max(0, Math.min(h - lab - bh, y));
      }
      const from = F;
      const r = {
        x: lerp(from.x + from.w / 2 - bw / 2, x, ease(fan)),
        y: lerp(from.y + from.h / 2 - bh / 2, y, ease(fan)),
        w: bw,
        h: bh,
      };
      const alpha = clamp01(fan * 1.4) * (isPick ? 1 : 1 - 0.72 * ease(pick));
      if (alpha < 0.02) return;
      draw(v.image, r, alpha);
      box(r, isPick && pick > 0 ? VIO : LINE, undefined, alpha);
      ctx.save();
      ctx.globalAlpha = alpha;
      ctx.font = `${isPick && pick > 0 ? 500 : 400} ${small() ? 11 : 12.5}px ${MONO}`;
      ctx.fillStyle = isPick && pick > 0 ? VIO : INK;
      ctx.textBaseline = "middle";
      const text = isPick && pick > 0.5 ? `${v.label}  picked` : v.label;
      ctx.fillText(text, Math.max(0, Math.min(r.x, w - ctx.measureText(text).width)), r.y + r.h + lab / 2);
      ctx.restore();
    });
  };

  // -------------------------------------------------------------- frame
  const block = (s: Timed, n: number, live: boolean, outN: number) => {
    const caret = live ? '<span class="caret"></span>' : "";
    const head =
      s.kind === "note"
        ? `<div class="m"># ${esc(s.text.slice(0, n))}${caret}</div>`
        : `<div><span class="p">agent › </span><span class="c">${esc(s.text.slice(0, n))}</span>${caret}</div>`;
    return head + s.out.slice(0, outN).map((l) => `<div class="${l.cls}">${esc(l.text)}</div>`).join("");
  };

  // `?hero-step=<key>&hero-at=<s>` holds the loop at a moment, for review shots.
  const q = new URLSearchParams(location.search);
  const hold = q.get("hero-step") ? at(q.get("hero-step")!).on + Number(q.get("hero-at") ?? 1) : undefined;

  function paint(t: number) {
    last = t;
    const L = hold ?? (t + offset) % R;
    let i = steps.findIndex((s) => L < s.t1);
    if (i < 0) i = steps.length - 1;
    const s = steps[i];
    cur = s;
    const n = Math.max(0, Math.min(s.text.length, Math.floor((L - s.t0 - 0.25) / CPS[s.kind])));
    const entered = L >= s.on;
    const since = entered ? L - s.on : 0;
    const outN = entered ? Math.min(s.out.length, Math.floor(since / LINE_T) + 1) : 0;

    // Terminal: the last few steps, then the live one.
    let hist = "";
    for (let k = 4; k >= 1; k--) {
      const p = steps[(i - k + steps.length) % steps.length];
      hist += `<div class="step hist${k === 1 ? " last" : ""}">${block(p, p.text.length, false, p.out.length)}</div>`;
    }
    const html = hist + `<div class="step">${block(s, n, !entered, outN)}</div>`;
    if (html !== lastHTML) {
      term.innerHTML = html;
      lastHTML = html;
      while (term.scrollHeight > term.clientHeight + 1 && term.firstElementChild?.classList.contains("hist")) {
        term.removeChild(term.firstElementChild);
      }
    }

    if (!w) return;
    ctx.setTransform(dpr, 0, 0, dpr, 0, 0);
    ctx.clearRect(0, 0, w, h);
    const key = s.key;
    const ran = (k: string) => steps.some((x, j) => x.key === k && (j < i || (j === i && entered)));
    const sinceOf = (k: string) => L - at(k).on;

    // The variants own the whole graphic while they are up.
    if (key === "vary" || key === "pick") {
      const fan = key === "vary" ? (entered ? clamp01(since / 0.9) : 0) : 1;
      const pick = key === "pick" ? clamp01(sinceOf("pick") / 0.9) : 0;
      if (fan < 1) {
        draw(data.frames.render[data.frames.render.length - 1], F, 1 - ease(fan));
        box(F, LINE, undefined, 1 - ease(fan));
        ctx.save();
        ctx.globalAlpha = 1 - ease(fan);
        strip(1);
        ctx.restore();
      }
      variants(fan, pick);
      return;
    }

    if (key === "render") {
      const p = entered ? clamp01(since / 3.6) : 0;
      const fr = data.frames.render;
      draw(entered ? fr[Math.min(fr.length - 1, Math.floor(p * fr.length))] : data.frames.fixed, F);
      box(F, LINE);
      if (p > 0) strip(p);
      return;
    }

    // check, note, edit, check: the card, the suggested fix, the kept place.
    const fixed = ran("edit");
    const swap = fixed && key === "edit" ? ease(since / 0.6) : fixed ? 1 : 0;
    draw(data.frames.broken, F);
    if (swap > 0) draw(data.frames.fixed, F, swap);
    box(F, key === "check2" && entered && since < 1.2 ? VIO : LINE);

    const off = s.key === "check1" ? (entered ? ease(since / 0.6) : 0) : key === "note" ? 1 : key === "edit" ? 1 - swap : 0;
    if (off > 0.01) {
      const over = steps[0].out.map((l) => l.text.match(/\+\d+px/)?.[0]).find(Boolean) ?? "";
      overflow(off, over);
    }
    // The check's suggestion, then the agent's own place for the card.
    const sug = key === "check1" ? (entered ? ease((since - 0.8) / 0.6) : 0) : key === "note" ? 1 : key === "edit" ? 1 - swap * 0.6 : 0;
    const fix = steps[0].out.map((l) => l.text.match(/at="([^"]+)"/)?.[1]).find(Boolean) ?? "";
    const keep = steps.find((x) => x.key === "edit")?.text.match(/at="([^"]+)"/)?.[1] ?? "";
    if (sug > 0.01) {
      const r = comp(data.geo.suggested);
      ctx.save();
      ctx.beginPath();
      ctx.rect(F.x, F.y, F.w, F.h);
      ctx.clip();
      cardBox(r, GREY, [3, 4], sug);
      ctx.restore();
      label(r.x + r.w + 10, Math.min(r.y + 14, F.y + F.h - 14), `check: ${fix.split(" ")[1] ?? fix}`, GREY, sug);
    }
    const kept = key === "note" ? ease(since / 0.6) : key === "edit" || (key === "check2" && entered) ? 1 : 0;
    if (kept > 0.01) {
      const r = comp(data.geo.kept);
      cardBox(r, VIO, undefined, kept);
      label(r.x + r.w + 10, r.y + 14, `agent: ${keep.split(" ")[1] ?? keep}`, VIO, kept);
    }
  }

  copy?.addEventListener("click", () => {
    const c = cur.kind === "cmd" ? cur.text : steps.find((x) => x.kind === "cmd")!.text;
    navigator.clipboard?.writeText(c).catch(() => {});
    copy.classList.add("done");
    setTimeout(() => copy.classList.remove("done"), 1200);
  });

  const go = () => {
    art.classList.add("live");
    new ResizeObserver(fit).observe(cv);
    fit();
    if (reduced) paint(0);
    else subscribe(root, paint);
  };
  (document.fonts ? document.fonts.ready : Promise.resolve()).then(go);
}
