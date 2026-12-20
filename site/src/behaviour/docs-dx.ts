/**
 * Trial, 2026-12-20 (REMOVE once Fatih picks): the behaviour of the docs' VoidZero terminal takes, `?dx=1|2|3`
 * (styles/docs-dx.css). Loaded by the docs layout only when `data-dx` is set.
 *
 * - The take follows the reader: links to other docs pages carry `?dx=`.
 * - VitePress's local bar: under 860 px, "On this page" on the Menu bar's right opens the page's own list.
 * - dx=2, dx=3: a terminal session's colour panel gets the Loop's ice dither (2 px cells, 8 x 8 Bayer, the same
 *   eight tones), painted once when it nears the screen and again on resize; the CSS gradient stands in before.
 * - dx=3: voidzero.dev's running terminal. When a session comes into view its panel lights, the terminal slides in,
 *   each command is typed after its prompt (1ch a character, the caret on the edge), output appears whole. Under
 *   reduced motion, or if this script never runs (the inline script's 3 s fallback), everything shows at once.
 */
const RM = matchMedia("(prefers-reduced-motion: reduce)");

export function startDx(dx: string) {
  const root = document.documentElement;
  root.classList.add("dx-on");
  carry(dx);
  localBar();
  if (dx === "2" || dx === "3") panels(dx);
  if (dx === "3") typing();
  else root.classList.remove("dx-wait");
}

/** Links to other docs pages keep the take. */
function carry(dx: string) {
  for (const a of document.querySelectorAll<HTMLAnchorElement>('a[href^="/docs/"]')) {
    const u = new URL(a.href, location.href);
    if (u.searchParams.has("dx")) continue;
    u.searchParams.set("dx", dx);
    a.setAttribute("href", u.pathname + u.search + u.hash);
  }
}

/** "On this page" on the local bar: opens and closes the page's list as a sheet under the bar. */
function localBar() {
  const btn = document.querySelector<HTMLButtonElement>(".nav-toc");
  const list = document.getElementById("toc-local") as HTMLDetailsElement | null;
  if (!btn) return;
  if (!list) {
    btn.hidden = true;
    return;
  }
  const set = (open: boolean) => {
    list.open = open;
    btn.setAttribute("aria-expanded", String(open));
  };
  btn.addEventListener("click", () => {
    set(!list.open);
    if (list.open) list.querySelector<HTMLAnchorElement>("a")?.focus({ preventScroll: true });
  });
  list.addEventListener("click", (e) => {
    if ((e.target as Element).closest("a")) set(false);
  });
  document.addEventListener("keydown", (e) => {
    if (e.key === "Escape" && list.open && matchMedia("(max-width: 860px)").matches) {
      set(false);
      btn.focus();
    }
  });
  document.addEventListener("pointerdown", (e) => {
    const t = e.target as Element;
    if (list.open && !list.contains(t) && !btn.contains(t) && matchMedia("(max-width: 860px)").matches) set(false);
  });
}

/* The Loop's dither (behaviour/loop.js): 8 x 8 Bayer thresholds and its eight tones, graphite to the horizon's rim. */
const B = [0, 32, 8, 40, 2, 34, 10, 42, 48, 16, 56, 24, 50, 18, 58, 26, 12, 44, 4, 36, 14, 46, 6, 38, 60, 28, 52, 20, 62, 30, 54, 22, 3, 35, 11, 43, 1, 33, 9, 41, 51, 19, 59, 27, 49, 17, 57, 25, 15, 47, 7, 39, 13, 45, 5, 37, 63, 31, 55, 23, 61, 29, 53, 21];
const P = [[10, 10, 11], [14, 16, 21], [18, 28, 48], [28, 52, 94], [44, 84, 142], [66, 118, 186], [104, 160, 226], [178, 206, 246]];

/**
 * One panel's light: dx=2, the horizon under the terminal (the hero's light from below); dx=3, a wider light from
 * the lower left, lifted, so the 40 px strips the terminal leaves (left and top) read as colour, as voidzero.dev's do.
 */
function paint(cv: HTMLCanvasElement, dx: string) {
  const W = Math.ceil(cv.clientWidth / 2), H = Math.ceil(cv.clientHeight / 2);
  if (!W || !H) return;
  cv.width = W;
  cv.height = H;
  const ctx = cv.getContext("2d")!;
  const im = ctx.createImageData(W, H), d = im.data;
  const [cx, cy, sx, lift] = dx === "2" ? [0.52, 1.02, 0.8, 0.06] : [0.1, 0.9, 0.42, 0.3];
  const [gx, gy] = dx === "2" ? [0.2, 0.06] : [0.5, 0.0];
  for (let y = 0; y < H; y++)
    for (let x = 0; x < W; x++) {
      const a = Math.hypot(((x - cx * W) / W) * sx, (y - cy * H) / H), b = Math.hypot((x - gx * W) / W, (y - gy * H) / H);
      let v = Math.max(0, 1 - a) ** 1.6 * 1.05 + Math.max(0, 0.45 - b * 1.4) * 0.25 + lift;
      v = Math.min(0.999, v) * (P.length - 1);
      const i = Math.floor(v), c = P[Math.min(P.length - 1, i + (v - i > (B[(y & 7) * 8 + (x & 7)] + 0.5) / 64 ? 1 : 0))], o = (y * W + x) * 4;
      d[o] = c[0];
      d[o + 1] = c[1];
      d[o + 2] = c[2];
      d[o + 3] = 255;
    }
  ctx.putImageData(im, 0, 0);
}

function panels(dx: string) {
  const bgs = [...document.querySelectorAll<HTMLElement>(".code[data-session] > .code-bg")];
  if (!bgs.length) return;
  const ro = new ResizeObserver((es) => {
    for (const e of es) {
      const cv = e.target.querySelector("canvas");
      if (cv) paint(cv, dx);
    }
  });
  const io = new IntersectionObserver(
    (es) => {
      for (const e of es) {
        if (!e.isIntersecting) continue;
        io.unobserve(e.target);
        const cv = document.createElement("canvas");
        e.target.append(cv);
        paint(cv, dx);
        ro.observe(e.target);
      }
    },
    { rootMargin: "400px 0px" },
  );
  bgs.forEach((b) => io.observe(b));
}

/** dx=3: a session types itself when it comes into view. */
function typing() {
  const root = document.documentElement;
  const figs = [...document.querySelectorAll<HTMLElement>(".code[data-session]")];
  const done = (f: HTMLElement) => f.classList.add("ran");
  if (RM.matches) {
    figs.forEach(done);
    root.classList.remove("dx-wait");
    return;
  }
  const io = new IntersectionObserver(
    (es) => {
      for (const e of es) {
        if (!e.isIntersecting) continue;
        io.unobserve(e.target);
        run(e.target as HTMLElement);
      }
    },
    { threshold: 0.45 },
  );
  figs.forEach((f) => io.observe(f));
  // the tab chosen later shows whole
  for (const f of figs) f.addEventListener("click", (e) => (e.target as Element).closest("[role=tab]") && finish(f));
}

const timers = new WeakMap<HTMLElement, number[]>();

function finish(f: HTMLElement) {
  (timers.get(f) ?? []).forEach(clearTimeout);
  f.classList.remove("run");
  f.querySelectorAll(".line").forEach((l) => l.classList.remove("wait", "typing"));
  f.querySelector(".dx-caret")?.remove();
  f.classList.add("ran");
}

function run(f: HTMLElement) {
  const pre = f.querySelector<HTMLElement>(".code-panel:not([hidden]) pre, pre");
  const term = f.querySelector<HTMLElement>(".code-term");
  if (!pre || !term) return done();
  const lines = [...pre.querySelectorAll<HTMLElement>(".line")];
  const T: number[] = [];
  timers.set(f, T);
  f.classList.add("run");
  lines.forEach((l) => l.classList.add("wait"));
  // the panel lights and the terminal slides in, then the first prompt appears
  f.classList.add("ran");
  const caret = document.createElement("i");
  caret.className = "dx-caret";
  caret.setAttribute("aria-hidden", "true");
  const at = (l: HTMLElement, n: number) => {
    const pl = parseFloat(getComputedStyle(l).paddingLeft);
    const ch = parseFloat(getComputedStyle(l).fontSize) * 0.6;
    const r = l.getBoundingClientRect(), tr = term.getBoundingClientRect();
    caret.style.left = `${r.left - tr.left + pl + n * ch}px`;
    caret.style.top = `${r.top - tr.top + (r.height - 14) / 2}px`;
  };
  let t = 520;
  for (const l of lines) {
    const cls = l.classList;
    const typed = cls.contains("ln-cmd") || cls.contains("ln-cont");
    const len = (l.textContent ?? "").length;
    if (!typed) {
      T.push(window.setTimeout(() => cls.remove("wait"), t));
      t += cls.contains("ln-out") ? 70 : 0;
      continue;
    }
    // the prompt shows first (2ch, its own `$ ` or the drawn one), then the command a character at a time
    const start = cls.contains("ln-cmd") ? 2 : 0;
    const own = cls.contains("ln-own");
    const chars = own ? len - 2 : len;
    const end = start + chars;
    T.push(
      window.setTimeout(() => {
        l.style.setProperty("--px-l", getComputedStyle(l).paddingLeft);
        l.style.setProperty("--n", String(start));
        cls.add("typing");
        cls.remove("wait");
        if (!caret.isConnected) term.append(caret);
        caret.classList.add("idle");
        at(l, start);
      }, t),
    );
    t += start ? 380 : 60;
    for (let n = start + 1; n <= end; n++) {
      t += 14 + ((n * 37) % 13);
      T.push(
        window.setTimeout(() => {
          caret.classList.remove("idle");
          l.style.setProperty("--n", String(n));
          at(l, n);
        }, t),
      );
    }
    T.push(
      window.setTimeout(() => {
        cls.remove("typing");
        caret.classList.add("idle");
      }, t + 20),
    );
    t += 260;
  }
  T.push(window.setTimeout(() => finish(f), t + 1400));
  function done() {
    f.classList.add("ran");
  }
}
