// Smooth wheel scrolling for the whole page.
//
// The page keeps its native scroll position (sticky, IntersectionObserver, anchors and find-in-page all see a
// normal document); only wheel input is taken over: each wheel event moves a target, and the real scroll
// position follows it on an exponential ease, so a notched mouse wheel glides instead of stepping. Everything
// else stays native: touch, keyboard, the scrollbar, anchor jumps (core.js scrolls them smoothly itself) and
// any scroll that does not come from us re-syncs the target. Off for reduced motion, coarse pointers, pinch
// zoom (ctrl+wheel), open dialogs, and inside anything that scrolls on its own.

const EASE = 9; // 1/s: about 0.33 s to cover 95 % of the distance, close to the nav's spring
const LINE = 16;

/** True when `el` (or an ancestor up to the page) can still scroll in the wheel's direction on its own. */
function ownScroller(el, dx, dy) {
  for (let n = el; n && n !== document.body && n !== document.documentElement; n = n.parentElement) {
    if (n.closest('[data-scroll-native], [role="dialog"], .nv-pan, .nv-sheet')) return true;
    const cs = getComputedStyle(n);
    if (dy && /(auto|scroll)/.test(cs.overflowY) && n.scrollHeight > n.clientHeight + 1) {
      if ((dy < 0 && n.scrollTop > 0) || (dy > 0 && n.scrollTop + n.clientHeight < n.scrollHeight - 1)) return true;
    }
    if (dx && /(auto|scroll)/.test(cs.overflowX) && n.scrollWidth > n.clientWidth + 1) {
      if ((dx < 0 && n.scrollLeft > 0) || (dx > 0 && n.scrollLeft + n.clientWidth < n.scrollWidth - 1)) return true;
    }
  }
  return false;
}

export function startSmooth() {
  const reduced = matchMedia('(prefers-reduced-motion: reduce)');
  const fine = matchMedia('(pointer: fine)');
  const root = document.documentElement;
  let target = scrollY, pos = scrollY, raf = 0, last = 0, set = -1;

  const max = () => root.scrollHeight - innerHeight;
  const stop = () => { cancelAnimationFrame(raf); raf = 0; };
  const sync = () => { target = pos = scrollY; };

  const step = (t) => {
    const dt = Math.min(0.05, (t - (last || t)) / 1000); last = t;
    pos += (target - pos) * (1 - Math.exp(-EASE * dt));
    if (Math.abs(target - pos) < 0.5) pos = target;
    scrollTo(0, pos); set = scrollY;
    raf = pos === target ? 0 : requestAnimationFrame(step);
    if (!raf) last = 0;
  };

  addEventListener('wheel', (e) => {
    if (reduced.matches || !fine.matches || e.ctrlKey || e.defaultPrevented) return;
    if (root.classList.contains('is-modal')) return;
    let dy = e.deltaY, dx = e.deltaX;
    if (Math.abs(dx) > Math.abs(dy)) return; // sideways gestures stay native
    if (ownScroller(e.target, dx, dy)) return;
    if (e.deltaMode === 1) dy *= LINE; else if (e.deltaMode === 2) dy *= innerHeight;
    e.preventDefault();
    if (!raf) sync();
    target = Math.max(0, Math.min(max(), target + dy));
    if (!raf) raf = requestAnimationFrame(step);
  }, { passive: false });

  // Any scroll we did not cause (keys, scrollbar, anchors, find, focus) takes over: drop the glide.
  addEventListener('scroll', () => {
    if (raf && Math.abs(scrollY - set) < 1.5) return; // our own step
    if (raf) stop();
    sync();
  }, { passive: true });

  addEventListener('resize', () => { target = Math.min(target, max()); }, { passive: true });
  addEventListener('pointerdown', () => { if (raf) { stop(); sync(); } }, { passive: true });
  reduced.addEventListener?.('change', () => { stop(); sync(); });
}
