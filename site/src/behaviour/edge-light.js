// The edge lights' loops (components/site/edge-light.tsx, content/light.ts EDGE). The end light's pattern
// (behaviour/end-light.js), which is la.js's from the picked t2d page (reports/nakkash-landing/delight/lue-assets-ab/la):
// - Nothing is made before the page has loaded, an idle moment and 1.5 s, so the posters stay the lights' paint and the
//   hero's film goes first. One timer arms every light on the page.
// - Then a light's loop is made when it comes within 150 px of the screen, plays while it is there and the tab is shown,
//   and pauses otherwise. It fades in over the poster once it plays (`.on`, styles/light.css), so a slow or failed load
//   changes nothing.
// - The narrow loop is picked under the spot's breakpoint (the same one the poster's `<source media>` uses), and the
//   loop is remade when the width crosses it, so the loop never shows the other render's geometry.
// - Under reduced motion it is never made, and is removed if the reader turns reduced motion on; the poster stays.
// - The hero's light holds its poster while the hero's film plays (`hero-film`, behaviour/player.js): Chrome drops the page to
//   30 Hz while that film and this loop play together (measured 2026-12-20: scroll p95 32.8 ms against 8.5 ms), and keeps its
//   full rate with either alone. The loop pauses and fades out, and comes back when the film stops.
// `el.__edge` reports what happened (for the checks in reports/nakkash-landing/lue-assets/port).
import { reduced } from './core.js';

let armed = null;
const whenArmed = () => armed ??= new Promise((go) => {
  const later = () => setTimeout(() => (window.requestIdleCallback || setTimeout)(go, { timeout: 2000 }), 1500);
  if (document.readyState === 'complete') later(); else addEventListener('load', later, { once: true });
});

export function wireEdgeLight(el, S) {
  if (el.__edge) return;
  const st = (el.__edge = { armed: false, loaded: 0, playing: false, paused: 0, src: '' });
  const narrow = matchMedia(S.narrow.media);
  const hero = el.classList.contains('el-hero');
  let v = null, near = false, film = false;
  st.film = 0;
  const drop = () => { if (v) { v.pause(); v.remove(); v = null; st.playing = false; } };
  const make = () => {
    if (v || reduced.matches || film) return;
    const R = narrow.matches ? S.narrow : S.wide;
    v = document.createElement('video');
    v.muted = true; v.loop = true; v.playsInline = true; v.preload = 'auto'; v.poster = R.poster;
    v.disablePictureInPicture = true; v.tabIndex = -1; v.setAttribute('aria-hidden', 'true');
    for (const [src, type] of R.video) { const s = document.createElement('source'); s.src = src; s.type = type; v.append(s); }
    const me = v;
    v.addEventListener('playing', () => { me.classList.add('on'); if (me === v) st.playing = true; });
    v.addEventListener('pause', () => { if (me === v) st.playing = false; });
    el.append(v); st.loaded++; st.src = R.video[0][0];
  };
  const sync = () => {
    if (!v) return;
    v.classList.toggle('held', film);
    if (near && !document.hidden && !reduced.matches && !film) v.play().catch(() => {});
    else if (!v.paused) { v.pause(); st.paused++; }
  };
  document.addEventListener('visibilitychange', sync);
  if (hero) document.addEventListener('hero-film', (e) => {
    film = !!e.detail?.playing; if (film) st.film++;
    if (!film && near && st.armed) make();
    sync();
  });
  reduced.addEventListener('change', () => { if (reduced.matches) drop(); else if (near && st.armed) { make(); sync(); } });
  narrow.addEventListener('change', () => { if (!v) return; drop(); if (near) { make(); sync(); } });
  whenArmed().then(() => {
    st.armed = true;
    new IntersectionObserver(([e]) => { near = e.isIntersecting; if (near) make(); sync(); }, { rootMargin: '150px 0px' }).observe(el);
  });
}
