// The hero's showreel (components/site/player.tsx), 2026-12-20: the five showcase films, one after another, in a loop.
// - The page paints the first film's poster (an <img>, the hero's first paint). Nothing loads before the page has loaded
//   and an idle moment; then two <video> elements are made here (no autoplay attribute: the script starts them, muted and
//   inline). The first film starts at its poster's frame (`still`), so the poster flows straight into motion.
// - Film after film: near the end of one, the next loads in the second element; at the end the two swap on the next
//   film's first painted frame, so the cut has no gap and no black frame. The menu jumps to a film and the run goes on.
// - Above 760 px the 1600 px cut plays, below it the 960 px card loop.
// - It plays only while the window is on screen and the tab is shown; a reader's pause holds until they play again.
// - Under reduced motion or Save-Data nothing loads: the poster stays with a play button; a press plays the film shown
//   and stops at its end (no run on into the next one). Turning reduced motion on pauses the films.
// - Controls: click the stage to play or pause, drag sideways or use the line to scrub, Space, arrows (1 s), Esc
//   closes the menu. `el.__hero` reports what happened (for the checks).
import { reduced } from './core.js';

const EASE = 'cubic-bezier(.6,.6,0,1)';
const ic = (n) => `<svg class="ic" aria-hidden="true"><use href="#i-${n}"/></svg>`;
const NEXT_AT = 4; // seconds before the end when the next film starts loading

export function startPlayer(P, films) {
  if (P.__hero) return;
  const st = (P.__hero = { i: 0, playing: false, held: false, paused: false, visible: true, started: false, swaps: 0, src: '', err: 0 });
  const $ = (id) => document.getElementById(id);
  const stage = $('stage'), poster = $('p-poster'), big = $('p-big'), playBtn = $('play'), tc = $('tc'), sc = $('scrub');
  const menu = $('scene-menu'), sbtn = $('scene-btn');
  const saveData = navigator.connection?.saveData === true;
  const wide = () => stage.clientWidth > 740;
  const url = (k) => (wide() ? films[k].wide : films[k].narrow);
  const clamp = (v, a, b) => Math.min(b, Math.max(a, v));

  // two elements, made on first play: `cur` is on screen, the other (`spare`) loads the next film
  const mk = () => {
    const v = document.createElement('video');
    v.muted = true; v.defaultMuted = true; v.playsInline = true; v.preload = 'none'; v.disablePictureInPicture = true;
    v.setAttribute('aria-hidden', 'true'); v.className = 'p-v';
    v.addEventListener('ended', () => { if (v === cur) ended(); });
    v.addEventListener('error', () => { st.err++; });
    stage.insertBefore(v, $('p-flash'));
    return v;
  };
  let A = null, B = null, cur = null;
  const spare = () => (cur === A ? B : A);

  // ---- the face: play button, time, progress ----
  function face() {
    const on = st.playing;
    P.classList.toggle('is-paused', !on);
    playBtn.innerHTML = ic(on ? 'pause' : 'play'); playBtn.setAttribute('aria-label', on ? 'Pause' : 'Play');
    // Chrome (macOS, 120 Hz) drops the page to 30 Hz while this film and the hero light's loop play together, and keeps
    // 120 Hz with either alone (measured 2026-12-20). Other loops in the hero can hold their poster on this event.
    if (on !== st.announced) { st.announced = on; document.dispatchEvent(new CustomEvent('hero-film', { detail: { playing: on } })); }
  }
  let tcLast = '';
  function ui() {
    const v = cur, d = v && v.duration > 0 ? v.duration : 0, t = v ? v.currentTime : films[st.i].still;
    const p = d ? clamp(t / d, 0, 1) : 0;
    P.style.setProperty('--p', p.toFixed(4));
    sc.setAttribute('aria-valuenow', String(Math.round(p * 100)));
    const s = d ? `${t.toFixed(1)} / ${d.toFixed(1)} s` : '';
    if (s !== tcLast) { tc.textContent = s; tcLast = s; sc.setAttribute('aria-valuetext', s); }
  }
  new ResizeObserver(() => P.style.setProperty('--sw', sc.clientWidth + 'px')).observe(sc);
  // the time follows the film's own frames (24 a second), not the display's refresh
  const follow = (v) => {
    if (v.__f) return;
    if (!v.requestVideoFrameCallback) { v.__f = true; v.addEventListener('timeupdate', () => { if (v === cur) { ui(); ahead(); } }); return; }
    v.__f = true;
    const f = () => { if (v !== cur) { v.__f = false; return; } ui(); ahead(); v.requestVideoFrameCallback(f); };
    v.requestVideoFrameCallback(f);
  };
  function glyph(p) {
    if (reduced.matches) return; const g = $('glyph'); g.innerHTML = ic(p ? 'play' : 'pause');
    g.animate([{ opacity: 1, transform: 'scale(.9)' }, { opacity: 1, transform: 'scale(1)', offset: 0.35 }, { opacity: 0, transform: 'scale(1.06)' }], { duration: 620, easing: EASE });
  }
  function flash() { const f = $('p-flash'); f.classList.remove('go'); void f.offsetWidth; f.classList.add('go'); }

  // ---- loading and showing ----
  // the new element is shown on its first painted frame (or once it plays, whichever comes first), never before
  const onFirstFrame = (v, go) => {
    let done = false; const fin = () => { if (!done) { done = true; go(); } };
    v.requestVideoFrameCallback?.(fin);
    v.addEventListener('playing', () => setTimeout(fin, 40), { once: true });
  };
  function show(v) {
    if (cur && cur !== v) { cur.classList.remove('is-on'); cur.pause(); }
    v.classList.add('is-on'); cur = v; follow(v); ui();
  }
  function setSrc(v, k) {
    if (v.dataset.k === String(k) && v.src) return;
    const s = url(k); v.dataset.k = String(k); v.preload = 'auto'; v.src = s; st.src = s;
  }
  // resolves once v holds film k at t (false if v was given another film meanwhile)
  const seekTo = (v, k, t) => new Promise((go) => {
    const mine = () => v.dataset.k === String(k);
    const set = () => {
      if (!mine()) return go(false);
      if (Math.abs(v.currentTime - t) < 0.02 && v.readyState >= 2) return go(true);
      v.addEventListener('seeked', () => go(mine()), { once: true }); v.currentTime = t;
    };
    if (v.readyState >= 1) set(); else v.addEventListener('loadedmetadata', set, { once: true });
  });
  // play film k from t; what is on screen stays until the new film paints its first frame. While an open is in flight
  // (`pending`) the film on screen neither preloads nor advances, so a pick is never overtaken by the run.
  let tok = 0, pending = 0;
  async function open(k, t = 0) {
    if (!A) { A = mk(); B = mk(); }
    const my = (pending = ++tok);
    st.i = k; menuMark(k);
    const v = cur && cur.dataset.k === String(k) ? cur : spare();
    if (v !== cur) nextFor = -1;
    setSrc(v, k);
    const ok = await seekTo(v, k, t);
    if (my !== tok || !ok) return; // a newer pick won
    const done = () => { if (pending === my) pending = 0; };
    if (!st.playing || !canPlay()) { show(v); done(); return; }
    if (v === cur) { v.play().catch(() => { st.err++; }); done(); return; }
    onFirstFrame(v, () => { if (my === tok) { show(v); st.swaps++; done(); } });
    v.play().catch(() => { st.err++; done(); });
  }
  const onScreen = () => (cur ? +cur.dataset.k : st.i);
  // the next film loads into the spare element a few seconds before this one ends
  let nextFor = -1;
  function ahead() {
    if (st.held || pending || !cur || !(cur.duration > 0)) return;
    const k = (onScreen() + 1) % films.length;
    if (nextFor !== k && cur.duration - cur.currentTime < NEXT_AT) { nextFor = k; setSrc(spare(), k); }
  }
  function ended() {
    if (pending) return; // a pick is on its way
    if (st.held) { setPlaying(false); return; } // reduced motion or Save-Data: the film the reader asked for, then stop
    open((onScreen() + 1) % films.length, 0);
  }

  // ---- playing and pausing ----
  const canPlay = () => st.visible && !document.hidden;
  function setPlaying(p) {
    st.playing = p; face();
    if (!cur) return;
    if (p && canPlay()) cur.play().catch(() => { st.err++; }); else cur.pause();
  }
  function begin() {
    if (st.started) return; st.started = true;
    st.playing = true; face();
    open(0, films[0].still);
  }
  function toggle() {
    if (!st.started) { big.hidden = true; begin(); return; }
    st.paused = st.playing; setPlaying(!st.playing);
  }
  function hold() { st.held = true; P.classList.add('is-held'); big.hidden = false; face(); }
  reduced.addEventListener('change', () => { if (reduced.matches) { st.held = true; P.classList.add('is-held'); setPlaying(false); } });

  // ---- the stage: click to play or pause, drag sideways to scrub ----
  let drag = null;
  const onChrome = (e) => e.target.closest('button, .menu, .scrub, .bar');
  stage.addEventListener('pointerdown', (e) => { if (e.button !== 0 || onChrome(e)) return; drag = { x: e.clientX, y: e.clientY, id: e.pointerId, moved: false, t: cur?.currentTime ?? 0, w: stage.clientWidth }; });
  stage.addEventListener('pointermove', (e) => {
    if (!drag || e.pointerId !== drag.id || !cur || !(cur.duration > 0)) return;
    const dx = e.clientX - drag.x;
    if (!drag.moved && Math.abs(dx) > 6 && Math.abs(dx) > Math.abs(e.clientY - drag.y)) { drag.moved = true; stage.setPointerCapture(e.pointerId); scrubStart(); }
    if (drag.moved) seek(drag.t + (dx / drag.w) * cur.duration);
  });
  stage.addEventListener('pointerup', (e) => {
    if (!drag || e.pointerId !== drag.id) return; const d = drag; drag = null;
    if (d.moved) { scrubEnd(); return; }
    if (onChrome(e)) return;
    toggle(); glyph(st.playing);
  });
  stage.addEventListener('pointercancel', () => { if (drag?.moved) scrubEnd(); drag = null; });
  big.addEventListener('click', (e) => { e.stopPropagation(); toggle(); });
  big.addEventListener('pointerup', (e) => e.stopPropagation());

  // ---- scrubbing ----
  let wasPlaying = false;
  function seek(t) { if (!cur || !(cur.duration > 0)) return; cur.currentTime = clamp(t, 0, cur.duration - 0.05); ui(); }
  function scrubStart() { P.classList.add('is-scrub'); wasPlaying = st.playing; if (cur) cur.pause(); }
  function scrubEnd() { P.classList.remove('is-scrub'); if (wasPlaying && cur && canPlay()) cur.play().catch(() => {}); }
  const scrubTo = (x) => { const r = sc.getBoundingClientRect(); if (cur && cur.duration > 0) seek(((x - r.left) / r.width) * cur.duration); };
  sc.addEventListener('pointerdown', (e) => { if (!cur) return; sc.setPointerCapture(e.pointerId); scrubStart(); scrubTo(e.clientX); });
  sc.addEventListener('pointermove', (e) => { if (sc.hasPointerCapture(e.pointerId)) scrubTo(e.clientX); });
  sc.addEventListener('pointerup', scrubEnd); sc.addEventListener('pointercancel', scrubEnd);
  playBtn.addEventListener('click', toggle);
  document.addEventListener('toggleplay', toggle);

  // ---- the film menu ----
  let menuOpen = false;
  function menuMark(k) {
    const f = films[k];
    $('scene-name').textContent = f.title; sbtn.setAttribute('aria-label', `Film: ${f.title}`);
    stage.setAttribute('aria-label', `Films made with nakkash, now ${f.title}`);
    menu.querySelectorAll('.mi').forEach((m) => { const on = m.dataset.v === f.id; m.classList.toggle('is-on', on); m.setAttribute('aria-checked', String(on)); });
  }
  function openMenu() { menuOpen = true; P.classList.add('is-menu'); menu.hidden = false; sbtn.setAttribute('aria-expanded', 'true'); (menu.querySelector('.is-on') || menu.firstElementChild).focus({ preventScroll: true }); }
  function closeMenu() { if (!menuOpen) return; menuOpen = false; P.classList.remove('is-menu'); menu.hidden = true; sbtn.setAttribute('aria-expanded', 'false'); }
  sbtn.addEventListener('click', () => (menuOpen ? closeMenu() : openMenu()));
  menu.addEventListener('click', (e) => {
    const b = e.target.closest('.mi'); if (!b) return; closeMenu(); sbtn.focus({ preventScroll: true });
    const k = films.findIndex((f) => f.id === b.dataset.v); if (k < 0) return;
    // picking a film plays it from its start (a press is the reader asking, under reduced motion too)
    if (st.held) { const f = films[k]; poster.srcset = `${f.poster} 960w, ${f.posterWide} 1600w`; poster.src = f.poster; }
    big.hidden = true; st.started = true; st.paused = false; st.playing = true; face(); flash();
    open(k, 0);
  });
  menu.addEventListener('keydown', (e) => {
    const items = [...menu.children], k = items.indexOf(document.activeElement);
    if (e.key === 'ArrowDown' || e.key === 'ArrowUp') { e.preventDefault(); items[(k + (e.key === 'ArrowDown' ? 1 : -1) + items.length) % items.length].focus(); }
  });
  document.addEventListener('pointerdown', (e) => { if (menuOpen && !e.target.closest('#scene-menu, #scene-btn')) closeMenu(); }, true);

  // ---- keys: Space, arrows (1 s), Esc ----
  document.addEventListener('keydown', (e) => {
    if (e.metaKey || e.ctrlKey || e.altKey) return;
    if (e.target.closest('input, textarea') || document.documentElement.classList.contains('is-modal')) return;
    const mine = st.visible && (P.contains(document.activeElement) || P.matches(':hover'));
    if (e.key === ' ' && st.visible && (e.target === document.body || P.contains(e.target)) && !e.target.closest('button')) { e.preventDefault(); toggle(); glyph(st.playing); return; }
    if (!mine) return;
    if (e.key === 'Escape') { if (menuOpen) { closeMenu(); sbtn.focus({ preventScroll: true }); } return; }
    if (menuOpen) return;
    if ((e.key === 'ArrowLeft' || e.key === 'ArrowRight') && cur) { e.preventDefault(); seek(cur.currentTime + (e.key === 'ArrowRight' ? 1 : -1)); }
  });

  // ---- only while seen ----
  new IntersectionObserver(([en]) => {
    st.visible = en.isIntersecting;
    if (!cur) return;
    if (st.visible && st.playing && !document.hidden) cur.play().catch(() => {}); else cur.pause();
  }).observe(P);
  document.addEventListener('visibilitychange', () => { if (!cur) return; if (document.hidden) cur.pause(); else if (st.visible && st.playing) cur.play().catch(() => {}); });
  ui(); // the bar stays quiet over the poster until the film starts (or the reader is offered the play button)
  if (reduced.matches || saveData) { hold(); return; }
  // after the page has loaded and an idle moment, so the poster stays the first paint
  const go = () => (window.requestIdleCallback || setTimeout)(() => { if (!st.started && !st.held) begin(); }, { timeout: 1200 });
  if (document.readyState === 'complete') go(); else addEventListener('load', go, { once: true });
}
