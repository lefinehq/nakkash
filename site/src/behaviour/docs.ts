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
 *   choice, and the "On this page" list following the scroll.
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

const CHECK = '<svg viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.6"><path d="M3 8.5l3 3 7-7"/></svg><span class="code-copy-t">Copied</span>';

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
  document.addEventListener("visibilitychange", () => {
    if (!document.hidden) wake();
  });
}
