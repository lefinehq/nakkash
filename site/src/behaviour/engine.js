// The Engine section's cards (components/site/engine.tsx), ported from the picked prototype (2026-12-19, l3 "layered panels on
// a bloom", reports/nakkash-landing/delight/engine-ab/lue).
//
// Calm motion, on clocks that only advance while the cards are on screen and the tab is shown:
// - Renders (10 s): the menu steps H.264, HEVC, ProRes, AV1, PNG every 2 s; the pill glides on the spring, the chips follow (the
//   container fades out and in), and the frame behind is encoded again: the line under it fills. Hovering a codec picks it and
//   holds it for 3.5 s.
// - Imports (7.2 s): the selection steps down Star.aep's tree, composition to path, one layer every 1.5 s; the star nakkash drew
//   from it plays behind at a little over half speed, fades, and starts again with the tree.
// - Measured (9 s): the digits count up on a critically damped spring and land on the ledger's value (the text the page was rendered
//   with is written back exactly, in its own decimals); the 30 frames light in order and the line under the number fills on the same spring. It holds,
//   fades, and counts again.
// Reduced motion shows everything settled (H.264, the path, the draw time with its frames drawn) and nothing moves; the star shows its
// first frame. `behaviour/engine-light.js` (the bloom) is loaded the first time the cards are seen.

const RM = matchMedia('(prefers-reduced-motion: reduce)');
const spring = (t) => (t >= 1 ? 1 : 1 - (1 + 8 * t) * Math.exp(-8 * t)); // the nav's critically damped spring, as a curve over 0..1
const ease = (t) => (t >= 1 ? 1 : 1 - Math.pow(1 - t, 3));

/** A looping timeline: `at(ms, f)` fires f when the clock passes ms; `step(dt)` advances it. */
function timeline(period) {
  const T = [];
  let clock = 0;
  return {
    at: (ms, f) => T.push([ms, f]),
    get clock() { return clock; },
    step(dt) {
      const c0 = clock;
      clock += dt;
      if (clock >= period) clock -= period;
      for (const [ms, f] of T) if ((c0 < ms && clock >= ms) || (clock < c0 && (ms > c0 || ms <= clock))) f();
    },
  };
}

export function wireEngine(root) {
  if (root.__engine) return;
  root.__engine = true;
  // the clocks wait for the cards to have entered with the section's title (behaviour/titles.js holds them hidden, then raises
  // them one by one), so the first count is seen from 0
  let entered = false;
  const on = () => entered && root.vis && !document.hidden && !RM.matches;
  const lines = [];

  // ---------------------------------------------------------------- renders
  {
    const card = root.querySelector('.en-cr'), menu = card.querySelector('.en-menu'), li = [...menu.querySelectorAll('li')];
    const cv = card.querySelector('.en-cv'), ce = card.querySelector('.en-ce'), bp = card.querySelector('.en-bp');
    let r = 0, hold = 0;
    // a chip keeps its ledger id only while it shows the ledger's text (H.264, .mp4); the other names have no digits
    const swap = (el, t) => {
      if (el.textContent === t) return;
      el.classList.add('sw');
      setTimeout(() => {
        el.textContent = t; el.classList.remove('sw');
        if (el.dataset.n0) { if (t === el.dataset.v0) el.setAttribute('data-n', el.dataset.n0); else el.removeAttribute('data-n'); }
      }, 170);
    };
    [cv, ce].forEach((e) => { e.dataset.v0 = e.textContent; if (e.dataset.n) e.dataset.n0 = e.dataset.n; });
    const pick = (i) => {
      if (i === r) return;
      li[r].classList.remove('sel'); r = i; li[r].classList.add('sel'); menu.style.setProperty('--row', String(r));
      swap(cv, li[r].textContent.trim()); swap(ce, li[r].dataset.ext);
      if (!RM.matches) bp.animate([{ scale: '0 1' }, { scale: '1 1' }], { duration: 1500, easing: 'cubic-bezier(.6,.6,0,1)' });
    };
    li.forEach((e, i) => e.addEventListener('pointerenter', () => { hold = performance.now() + 3500; pick(i); }));
    const T = timeline(10000);
    for (let k = 0; k < 5; k++) T.at(k * 2000 + 1, () => { if (performance.now() > hold) pick(k); });
    lines.push(T);
  }

  // ---------------------------------------------------------------- imports
  {
    const card = root.querySelector('.en-ci'), tree = card.querySelector('.en-tree'), li = [...tree.querySelectorAll('li')];
    const pill = tree.querySelector('.en-pill'), v = card.querySelector('video');
    const pick = (i) => { li.forEach((e, k) => e.classList.toggle('sel', k === i)); pill.style.setProperty('--row', String(i)); };
    let want = false;
    const sync = () => {
      if (want && on()) { if (v.paused && !(v.currentTime >= v.duration - 0.05)) v.play().catch(() => {}); } else if (!v.paused) v.pause();
    };
    v.playbackRate = 0.55;
    v.addEventListener('loadedmetadata', () => { v.playbackRate = 0.55; });
    v.addEventListener('ended', () => { want = false; });
    const T = timeline(7200);
    T.at(1, () => { pick(0); v.classList.remove('out'); if (v.readyState) v.currentTime = 0; want = true; sync(); });
    for (let k = 1; k < li.length; k++) T.at(k * 1500, () => pick(k));
    T.at(6300, () => v.classList.add('out'));
    T.at(6800, () => { want = false; sync(); });
    card.__sync = sync;
    lines.push(T);
  }

  // ---------------------------------------------------------------- measured
  {
    const card = root.querySelector('.en-cm'), val = card.querySelector('.en-v'), dig = card.querySelector('.en-d');
    // the figure's own decimals ("1.1"), so every step of the count is written the way the ledger writes the value
    const FINAL = dig.textContent, TO = Number(FINAL), DP = (FINAL.split('.')[1] || '').length, COUNT = 1900, FADE = 7400, BACK = 800;
    const ZERO = (0).toFixed(DP);
    const T = timeline(9000);
    let shown = FINAL, pShown = -1;
    // everything is a function of the card's clock, so a count left off screen resumes where it was
    const show = () => {
      const c = T.clock;
      let p, txt;
      if (c < COUNT) { p = spring(c / COUNT); txt = c / COUNT >= 1 ? FINAL : (p * TO).toFixed(DP); }
      else if (c < FADE) { p = 1; txt = FINAL; }
      else { p = 1 - ease((c - FADE) / BACK); txt = FINAL; }
      if (txt !== shown) dig.textContent = shown = txt;
      if (Math.abs(p - pShown) > 1e-4) { card.style.setProperty('--p', p.toFixed(4)); pShown = p; }
      card.__glow = c < COUNT ? Math.sin(Math.PI * p) : 0;
    };
    T.at(1, () => { val.style.opacity = ''; });
    T.at(FADE, () => { val.style.opacity = '0'; });
    card.__show = show;
    // the figure keeps its final width (in its own em, so it follows the card's size) while it counts: the unit never moves
    const w = dig.getBoundingClientRect().width, fs = parseFloat(getComputedStyle(dig).fontSize);
    if (w && fs) dig.style.minWidth = `${(w / fs).toFixed(3)}em`;
    if (!RM.matches) { card.style.setProperty('--p', '0'); dig.textContent = shown = ZERO; pShown = 0; val.style.transition = 'opacity .3s var(--ease)'; }
    lines.push(T);
  }

  // ---------------------------------------------------------------- the clock, and the light the first time the cards are seen
  const ci = root.querySelector('.en-ci'), cm = root.querySelector('.en-cm');
  let last = 0, raf = 0, started = false;
  const tick = (now) => {
    raf = 0;
    const dt = last ? Math.min(100, now - last) : 0;
    last = now;
    if (!on()) { last = 0; ci.__sync(); return; }
    for (const T of lines) T.step(dt);
    cm.__show();
    raf = requestAnimationFrame(tick);
  };
  const kick = () => { if (!raf && on()) raf = requestAnimationFrame(tick); else ci.__sync(); };
  const io = new IntersectionObserver((es) => {
    for (const e of es) {
      root.vis = e.isIntersecting;
      root.classList.toggle('vis', e.isIntersecting && !RM.matches);
      if (e.isIntersecting && !started) { started = true; import('./engine-light.js').then((x) => x.wireEngineLight(root)); }
    }
    kick();
  }, { threshold: [0, 0.15] });
  io.observe(root);
  document.addEventListener('visibilitychange', kick);
  const enter = () => {
    if (entered || (document.documentElement.classList.contains('tt-wait') && !root.classList.contains('tt-shown'))) return false;
    Promise.all([...root.children].flatMap((c) => c.getAnimations()).map((a) => a.finished.catch(() => {}))).then(() => { entered = true; kick(); });
    return true;
  };
  if (!enter()) { const mo = new MutationObserver(() => { if (enter()) mo.disconnect(); }); mo.observe(root, { attributes: true, attributeFilter: ['class'] }); mo.observe(document.documentElement, { attributes: true, attributeFilter: ['class'] }); }
}
