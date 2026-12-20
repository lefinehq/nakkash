/**
 * The docs' behaviour, started once per docs page by the docs layout (it
 * was direction A's `motion.ts`, without the landing's hero, band and
 * reveals):
 *
 * - one `requestAnimationFrame` clock, asleep when nothing that subscribed
 *   is on screen or the tab is hidden;
 * - films (`video[data-film]`) play while 35 % of them is in view, or on
 *   hover (`data-film="hover"`) where there is a mouse; posters stay first;
 * - copy buttons on code blocks, code tabs that remember the reader's
 *   choice, and the "On this page" list following the scroll;
 * - the terminals: the session panels' light and the typed sessions;
 * - the phone bar's "On this page".
 *
 * Under `prefers-reduced-motion` nothing plays.
 */

type Tick = (t: number) => void;
type Sub = { tick: Tick; visible: boolean };

const reduced = () => matchMedia("(prefers-reduced-motion: reduce)").matches;
const subs = new Set<Sub>();
let raf = 0;
const t0 = performance.now();

function loop(now: number) {
  raf = 0;
  let any = false;
  for (const s of subs) {
    if (!s.visible) continue;
    any = true;
    s.tick((now - t0) / 1000);
  }
  if (any && !document.hidden) raf = requestAnimationFrame(loop);
}
function wake() {
  if (!raf && !reduced()) raf = requestAnimationFrame(loop);
}

export function subscribe(el: Element, tick: Tick) {
  const s: Sub = { tick, visible: false };
  subs.add(s);
  new IntersectionObserver(
    ([e]) => {
      s.visible = e.isIntersecting;
      if (s.visible) wake();
    },
    { rootMargin: "80px" },
  ).observe(el);
}

function films() {
  const vids = [...document.querySelectorAll<HTMLVideoElement>("video[data-film]")];
  if (!vids.length || reduced()) return;
  const play = (v: HTMLVideoElement) => {
    v.preload = "auto";
    v.play().catch(() => {});
  };
  const fine = matchMedia("(hover: hover)").matches;
  const io = new IntersectionObserver(
    (es) => {
      for (const e of es) {
        const v = e.target as HTMLVideoElement;
        if (v.dataset.film === "hover" && fine) {
          if (!e.isIntersecting) v.pause();
        } else if (e.intersectionRatio >= 0.35) play(v);
        else v.pause();
      }
    },
    { threshold: [0, 0.35] },
  );
  for (const v of vids) {
    io.observe(v);
    if (v.dataset.film !== "hover" || !fine) continue;
    const host = v.closest<HTMLElement>("a, [data-card]") ?? v;
    host.addEventListener("pointerenter", () => play(v));
    host.addEventListener("pointerleave", () => v.pause());
    host.addEventListener("focusin", () => play(v));
    host.addEventListener("focusout", () => v.pause());
  }
}

const CHECK = '<svg viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.6"><path d="M3 8.5l3 3 7-7"/></svg>';

/** Copy buttons on code blocks; tabs over code; "On this page" follows. */
function docs() {
  for (const b of document.querySelectorAll<HTMLButtonElement>("[data-copy]")) {
    const html = b.innerHTML;
    b.addEventListener("click", () => {
      const pre = b.closest("figure")?.querySelector<HTMLElement>(".code-panel:not([hidden]) pre, pre");
      const text = [...(pre?.querySelectorAll<HTMLElement>(".line") ?? [])].map((l) => l.textContent ?? "").join("\n") || pre?.textContent || "";
      navigator.clipboard?.writeText(text.replace(/^\$ /gm, "")).catch(() => {});
      b.innerHTML = CHECK;
      b.setAttribute("aria-label", "Copied");
      setTimeout(() => {
        b.innerHTML = html;
        b.setAttribute("aria-label", "Copy the code");
      }, 1400);
    });
  }
  const groups = [...document.querySelectorAll<HTMLElement>("[data-tabs]")];
  const choose = (name: string, save: boolean) => {
    for (const g of groups) {
      const tabs = [...g.querySelectorAll<HTMLButtonElement>("[role=tab]")];
      if (!tabs.some((t) => t.dataset.tab === name)) continue;
      for (const t of tabs) {
        const on = t.dataset.tab === name;
        t.setAttribute("aria-selected", String(on));
        t.tabIndex = on ? 0 : -1;
        const panel = document.getElementById(t.getAttribute("aria-controls")!);
        if (panel) panel.hidden = !on;
      }
    }
    if (save) localStorage.setItem("nakkash-tab", name);
  };
  for (const g of groups) {
    const tabs = [...g.querySelectorAll<HTMLButtonElement>("[role=tab]")];
    tabs.forEach((t, i) => {
      t.addEventListener("click", () => choose(t.dataset.tab!, true));
      t.addEventListener("keydown", (e) => {
        const d = e.key === "ArrowRight" ? 1 : e.key === "ArrowLeft" ? -1 : 0;
        if (!d) return;
        const n = tabs[(i + d + tabs.length) % tabs.length];
        choose(n.dataset.tab!, true);
        n.focus();
      });
    });
  }
  const saved = localStorage.getItem("nakkash-tab");
  if (saved) choose(saved, false);

  const toc = new Map(
    [...document.querySelectorAll<HTMLAnchorElement>(".toc a[href^='#']")].map((a) => [decodeURIComponent(a.hash.slice(1)), a]),
  );
  if (toc.size) {
    const heads = [...toc.keys()].map((id) => document.getElementById(id)).filter(Boolean) as HTMLElement[];
    let ticking = false;
    const update = () => {
      ticking = false;
      let cur = heads[0];
      for (const h of heads) if (h.getBoundingClientRect().top < 120) cur = h;
      toc.forEach((a) => a.removeAttribute("aria-current"));
      toc.get(cur.id)?.setAttribute("aria-current", "true");
    };
    addEventListener("scroll", () => {
      if (!ticking) {
        ticking = true;
        requestAnimationFrame(update);
      }
    }, { passive: true });
    update();
  }
}

export function start() {
  films();
  docs();
  terminals();
  localBar();
  document.addEventListener("visibilitychange", () => {
    if (!document.hidden) wake();
  });
}

/**
 * The terminals (voidzero.dev's project terminals): a session's panel gets the Loop's ice dither when it nears the
 * screen, and a session that comes into view runs: its panel lights, the terminal slides in, each command is typed
 * after its prompt (a character is 1ch, the caret on the edge), output appears whole. Sessions on screen when the
 * page opens, and every session under reduced motion, show as they are; only those below are held (`pend`, hidden
 * without moving anything) until they run. A tab chosen later shows whole.
 */
function terminals() {
  const figs = [...document.querySelectorAll<HTMLElement>(".code[data-session]")];
  if (!figs.length) return;
  const ro = new ResizeObserver((es) => {
    for (const e of es) {
      const cv = e.target.querySelector("canvas");
      if (cv) paint(cv);
    }
  });
  const light = new IntersectionObserver(
    (es) => {
      for (const e of es) {
        if (!e.isIntersecting) continue;
        light.unobserve(e.target);
        const cv = document.createElement("canvas");
        e.target.append(cv);
        paint(cv);
        ro.observe(e.target);
      }
    },
    { rootMargin: "400px 0px" },
  );
  for (const f of figs) {
    const bg = f.querySelector(".code-bg");
    if (bg) light.observe(bg);
  }
  if (reduced()) return;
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
  for (const f of figs) {
    const r = f.getBoundingClientRect();
    if (r.top < innerHeight && r.bottom > 0) continue;
    f.classList.add("pend");
    io.observe(f);
    f.addEventListener("click", (e) => (e.target as Element).closest("[role=tab]") && finish(f));
  }
}

/* The Loop's dither (behaviour/loop.js): 8 x 8 Bayer thresholds and its eight tones, graphite to the horizon's rim. */
const B = [0, 32, 8, 40, 2, 34, 10, 42, 48, 16, 56, 24, 50, 18, 58, 26, 12, 44, 4, 36, 14, 46, 6, 38, 60, 28, 52, 20, 62, 30, 54, 22, 3, 35, 11, 43, 1, 33, 9, 41, 51, 19, 59, 27, 49, 17, 57, 25, 15, 47, 7, 39, 13, 45, 5, 37, 63, 31, 55, 23, 61, 29, 53, 21];
const P = [[10, 10, 11], [14, 16, 21], [18, 28, 48], [28, 52, 94], [44, 84, 142], [66, 118, 186], [104, 160, 226], [178, 206, 246]];

/**
 * A session panel's light: a wide light from the lower left, lifted, so the 40 px strips the terminal leaves (left
 * and top) read as colour, as voidzero.dev's panels do. Painted once (the panels do not move).
 */
function paint(cv: HTMLCanvasElement) {
  const W = Math.ceil(cv.clientWidth / 2), H = Math.ceil(cv.clientHeight / 2);
  if (!W || !H) return;
  cv.width = W;
  cv.height = H;
  const ctx = cv.getContext("2d")!;
  const im = ctx.createImageData(W, H), d = im.data;
  const [cx, cy, sx, lift, gx, gy] = [0.1, 0.9, 0.42, 0.3, 0.5, 0];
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

const timers = new WeakMap<HTMLElement, number[]>();

function finish(f: HTMLElement) {
  (timers.get(f) ?? []).forEach(clearTimeout);
  f.classList.remove("run");
  f.querySelectorAll(".line").forEach((l) => l.classList.remove("wait", "typing"));
  f.querySelector(".t-caret")?.remove();
}

function run(f: HTMLElement) {
  f.classList.remove("pend");
  const pre = f.querySelector<HTMLElement>(".code-panel:not([hidden]) pre, pre");
  const term = f.querySelector<HTMLElement>(".code-term");
  if (!pre || !term) return;
  const lines = [...pre.querySelectorAll<HTMLElement>(".line")];
  const T: number[] = [];
  timers.set(f, T);
  f.classList.add("run");
  lines.forEach((l) => l.classList.add("wait"));
  // the panel lights and the terminal slides in (CSS, as `pend` goes), then the first prompt appears
  const caret = document.createElement("i");
  caret.className = "t-caret";
  caret.setAttribute("aria-hidden", "true");
  const at = (l: HTMLElement, n: number) => {
    const pl = parseFloat(getComputedStyle(l).paddingLeft);
    const ch = parseFloat(getComputedStyle(l).fontSize) * 0.6;
    const r = l.getBoundingClientRect(), tr = term.getBoundingClientRect();
    // moved by transform, so its steps are not layout shifts
    caret.style.transform = `translate(${r.left - tr.left + pl + n * ch}px, ${r.top - tr.top + (r.height - 14) / 2}px)`;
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
}

/** "On this page" on the phone bar: opens and closes the page's list as a sheet under the bar. */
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
