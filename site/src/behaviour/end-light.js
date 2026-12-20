// The end light's loop (components/site/end-light.tsx, content/light.ts). Ported from the Lué asset round's la.js
// (reports/nakkash-landing/delight/lue-assets-ab/la/la.js), which the picked t2d page ran:
// - The loop is made only after the page has loaded, an idle moment and 1.5 s, so the poster stays the light's paint and
//   the editor's wasm goes first.
// - Then it loads when the light comes within 150 px of the screen, plays while it is there and the tab is shown, and
//   pauses otherwise. It fades in over the poster once it plays (`.on`, styles/site.css), so a slow or failed load
//   changes nothing.
// - Under reduced motion it is never made, and is removed if the reader turns reduced motion on; the poster stays.
// `el.__end` reports what happened (for the checks in reports/nakkash-landing/cta-footer/round4).
import { reduced } from './core.js';

export function wireEndLight(el, L) {
  if (el.__end) return;
  const st = (el.__end = { armed: false, loaded: false, playing: false, paused: 0 });
  let v = null, near = false, io = null;
  const make = () => {
    if (v || reduced.matches) return;
    v = document.createElement('video');
    v.muted = true; v.loop = true; v.playsInline = true; v.preload = 'auto'; v.poster = L.poster;
    v.disablePictureInPicture = true; v.tabIndex = -1; v.setAttribute('aria-hidden', 'true');
    for (const [src, type] of L.video) { const s = document.createElement('source'); s.src = src; s.type = type; v.append(s); }
    v.addEventListener('playing', () => { v.classList.add('on'); st.playing = true; });
    v.addEventListener('pause', () => { st.playing = false; });
    el.append(v); st.loaded = true;
  };
  const sync = () => {
    if (!v) return;
    if (near && !document.hidden && !reduced.matches) v.play().catch(() => {});
    else if (!v.paused) { v.pause(); st.paused++; }
  };
  const arm = () => {
    st.armed = true;
    io = new IntersectionObserver(([e]) => { near = e.isIntersecting; if (near) make(); sync(); }, { rootMargin: '150px 0px' });
    io.observe(el);
  };
  document.addEventListener('visibilitychange', sync);
  reduced.addEventListener('change', () => {
    if (reduced.matches) { if (v) { v.pause(); v.remove(); v = null; st.loaded = st.playing = false; } }
    else if (near) { make(); sync(); }
  });
  const later = () => setTimeout(() => (window.requestIdleCallback || setTimeout)(arm, { timeout: 2000 }), 1500);
  if (document.readyState === 'complete') later(); else addEventListener('load', later, { once: true });
}
