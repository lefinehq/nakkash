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
  tabs();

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
      const a = toc.get(cur.id);
      if (a?.getAttribute("aria-current")) return;
      toc.forEach((x) => x.removeAttribute("aria-current"));
      a?.setAttribute("aria-current", "true");
      mark(a, true);
    };
    // the heading in view is marked by one bar on the list's edge that glides from heading to heading (Fatih:
    // "indicator'ü animate edelim"); off while the list is hidden (below 1180 px it folds into the body)
    const list = document.querySelector<HTMLElement>(".toc");
    const mark = (a: HTMLAnchorElement | undefined, animate: boolean) => {
      if (!list || !a || !list.offsetParent) return;
      glide(list, "toc-ind", "y", a.offsetTop + 5, a.offsetHeight - 10, animate);
    };
    if (list) new ResizeObserver(() => mark([...toc.values()].find((a) => a.getAttribute("aria-current")), false)).observe(list);
    addEventListener("scroll", () => {
      if (!ticking) {
        ticking = true;
        requestAnimationFrame(update);
      }
    }, { passive: true });
    update();
    mark([...toc.values()].find((a) => a.getAttribute("aria-current")), false);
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

/*
 * Code tabs (Fatih: "tab'leri motion ile animate edelim fluent"). A choice applies to every block with a tab of that
 * name and is remembered. In the block the reader works in (and any other on screen):
 * - the indicator glides to the new tab on the nav's spring (k 420, c 40, mass 1; behaviour/nav.js), simulated per
 *   frame so a new choice mid-glide keeps its speed and turns, never snaps;
 * - the old panel fades out and drifts 12 px against the direction of travel while the new one fades in from 12 px
 *   on the other side, on the site's spring curve (--spring, --t-spring);
 * - the terminal's height eases from the old panel's to the new one's.
 * Every animation starts from where the last one is (read before anything is cancelled), so clicks mid-way retarget.
 * Only transforms, opacity and the one height animate (WAAPI); each switch reads once, then writes. Blocks off screen
 * switch at once. Under reduced motion: no glide, no drift; the new panel fades in over 120 ms. Keys: arrows,
 * Home and End move the choice (tablist, tab, tabpanel and aria-selected are in the markup).
 */
type Glide = { el: HTMLElement; x: number; w: number; vx: number; vw: number; tx: number; tw: number; raf: number; t: number };
const glides = new WeakMap<HTMLElement, Glide>();

/**
 * One indicator per host (a tab row, "On this page"): a 1 px element scaled to its item, its offset and length on
 * the nav's spring (k 420, c 40, mass 1), simulated per frame so a new target mid-glide keeps the speed and turns.
 * `axis` is the direction the offset runs; reduced motion, or `animate` false, puts it in place at once.
 */
export function glide(host: HTMLElement, cls: string, axis: "x" | "y", to: number, len: number, animate: boolean) {
  let g = glides.get(host);
  if (!g) {
    const el = document.createElement("i");
    el.className = cls;
    el.setAttribute("aria-hidden", "true");
    host.append(el);
    host.classList.add("ind");
    g = { el, x: to, w: len, vx: 0, vw: 0, tx: to, tw: len, raf: 0, t: 0 };
    glides.set(host, g);
  }
  g.tx = to;
  g.tw = len;
  const draw = (q: Glide) => (q.el.style.transform = axis === "x" ? `translateX(${q.x}px) scaleX(${q.w})` : `translateY(${q.x}px) scaleY(${q.w})`);
  if (!animate || reduced()) {
    cancelAnimationFrame(g.raf);
    g.raf = 0;
    g.x = to;
    g.w = len;
    g.vx = g.vw = 0;
    draw(g);
    return;
  }
  if (g.raf) return;
  const q = g;
  q.t = performance.now();
  const step = (now: number) => {
    let dt = Math.min(0.05, (now - q.t) / 1000);
    q.t = now;
    // semi-implicit Euler in steps of at most 1/240 s
    while (dt > 0) {
      const h = Math.min(dt, 1 / 240);
      q.vx += (-420 * (q.x - q.tx) - 40 * q.vx) * h;
      q.vw += (-420 * (q.w - q.tw) - 40 * q.vw) * h;
      q.x += q.vx * h;
      q.w += q.vw * h;
      dt -= h;
    }
    const rest = Math.abs(q.x - q.tx) < 0.2 && Math.abs(q.w - q.tw) < 0.2 && Math.abs(q.vx) < 2 && Math.abs(q.vw) < 2;
    if (rest) {
      q.x = q.tx;
      q.w = q.tw;
      q.vx = q.vw = 0;
    }
    draw(q);
    q.raf = rest ? 0 : requestAnimationFrame(step);
  };
  q.raf = requestAnimationFrame(step);
}

/** The tab row's underline, under the chosen tab. */
const place = (list: HTMLElement, tab: HTMLElement, animate: boolean) => glide(list, "code-tab-ind", "x", tab.offsetLeft, tab.offsetWidth, animate);

function swap(term: HTMLElement, from: HTMLElement[], to: HTMLElement, dir: number) {
  const root = getComputedStyle(document.documentElement);
  const spring = root.getPropertyValue("--spring").trim() || "cubic-bezier(.6,.6,0,1)";
  const dur = (parseFloat(root.getPropertyValue("--t-spring")) || 0.55) * 1000;
  // read: where everything is now, mid-animation included
  const h0 = term.getBoundingClientRect().height;
  const now = (el: HTMLElement) => {
    const cs = getComputedStyle(el);
    return { o: el.hidden ? 0 : parseFloat(cs.opacity), t: el.hidden || cs.transform === "none" ? null : cs.transform, top: el.offsetTop };
  };
  const was = from.map(now);
  const toWas = now(to);
  // write
  term.getAnimations().forEach((a) => a.cancel());
  from.forEach((el, i) => {
    el.getAnimations().forEach((a) => a.cancel());
    if (reduced()) return (el.hidden = true);
    Object.assign(el.style, { position: "absolute", top: `${was[i].top}px`, left: "0", right: "0" });
    const a = el.animate(
      [
        { opacity: was[i].o, transform: was[i].t ?? "none" },
        { opacity: 0, transform: `translateX(${-12 * dir}px)` },
      ],
      { duration: 220, easing: "cubic-bezier(.4,0,1,1)", fill: "forwards" },
    );
    a.onfinish = () => {
      el.hidden = true;
      for (const k of ["position", "top", "left", "right"]) el.style.removeProperty(k);
      a.cancel();
    };
  });
  to.getAnimations().forEach((a) => a.cancel());
  to.hidden = false;
  for (const k of ["position", "top", "left", "right"]) to.style.removeProperty(k);
  if (reduced()) {
    to.animate([{ opacity: 0 }, { opacity: 1 }], { duration: 120, easing: "linear" });
    return;
  }
  to.animate(
    [
      { opacity: toWas.o, transform: toWas.t ?? `translateX(${12 * dir}px)` },
      { opacity: 1, transform: "none" },
    ],
    { duration: dur, easing: spring },
  );
  // the one read after the switch: the new height
  const h1 = term.getBoundingClientRect().height;
  if (Math.abs(h1 - h0) > 0.5)
    term.animate([{ height: `${h0}px`, overflow: "hidden" }, { height: `${h1}px`, overflow: "hidden" }], { duration: dur, easing: spring });
}

function tabs() {
  const groups = [...document.querySelectorAll<HTMLElement>("[data-tabs]")];
  if (!groups.length) return;
  const seen = (g: HTMLElement) => {
    const r = g.getBoundingClientRect();
    return r.bottom > 0 && r.top < innerHeight;
  };
  const parts = (g: HTMLElement) => {
    const list = g.querySelector<HTMLElement>("[role=tablist]")!;
    const ts = [...g.querySelectorAll<HTMLButtonElement>("[role=tab]")];
    const panel = (t: HTMLElement) => document.getElementById(t.getAttribute("aria-controls")!)!;
    return { list, ts, panel, term: g.querySelector<HTMLElement>(".code-term") ?? g };
  };
  const choose = (name: string, save: boolean, animate: boolean) => {
    for (const g of groups) {
      const { list, ts, panel, term } = parts(g);
      const next = ts.find((t) => t.dataset.tab === name);
      if (!next) continue;
      const prev = ts.find((t) => t.getAttribute("aria-selected") === "true");
      for (const t of ts) {
        const on = t === next;
        t.setAttribute("aria-selected", String(on));
        t.tabIndex = on ? 0 : -1;
      }
      const move = animate && seen(g);
      const target = panel(next);
      const others = ts.filter((t) => t !== next).map(panel);
      if (move && prev !== next) {
        const dir = prev && ts.indexOf(next) < ts.indexOf(prev) ? -1 : 1;
        swap(term, others.filter((p) => !p.hidden), target, dir);
      } else if (!move) {
        others.forEach((p) => (p.hidden = true));
        target.hidden = false;
      }
      place(list, next, move);
    }
    if (save) localStorage.setItem("nakkash-tab", name);
  };
  for (const g of groups) {
    const { list, ts } = parts(g);
    ts.forEach((t, i) => {
      t.addEventListener("click", () => choose(t.dataset.tab!, true, true));
      t.addEventListener("keydown", (e) => {
        const k = e.key;
        const j = k === "ArrowRight" ? i + 1 : k === "ArrowLeft" ? i - 1 : k === "Home" ? 0 : k === "End" ? ts.length - 1 : null;
        if (j === null) return;
        e.preventDefault();
        const n = ts[(j + ts.length) % ts.length];
        choose(n.dataset.tab!, true, true);
        n.focus();
      });
    });
    // the indicator stands on the chosen tab from the start, and again whenever the row changes size
    const cur = () => ts.find((t) => t.getAttribute("aria-selected") === "true") ?? ts[0];
    place(list, cur(), false);
    new ResizeObserver(() => place(list, cur(), false)).observe(list);
  }
  const saved = localStorage.getItem("nakkash-tab");
  if (saved) choose(saved, false, false);
}
