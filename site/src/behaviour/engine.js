// The Engine section's live thumbs (components/site/engine.tsx), ported from the picked prototype (2026-12-19,
// reports/nakkash-landing/delight/engine-ab: p2's live thumbs, the m-a filmstrip, the w1 light).
//
// One calm 10 s cycle, on a clock that only advances while the cards are on screen and the tab is shown:
// - Renders: the menu steps H.264, HEVC, ProRes, AV1, PNG every 2 s; the pill and its check glide on the spring, the chips
//   follow (the container fades out and in), the picked codec's light arrives with the pill. Hovering a codec picks it and
//   holds it for 3.5 s.
// - Imports: the five rows arrive one by one and each ticks imported a beat later; all five hold, leave together, return.
// - Measured: the digits count up on a critically damped spring and land on the ledger's 72 (the text the page was rendered
//   with is written back exactly); the 30 frame ticks light as the playhead, riding the same spring, passes them.
// Reduced motion shows everything settled and nothing moves. `behaviour/engine-light.js` (the dither light and the masked
// shine) is loaded the first time the cards are seen.

const RM = matchMedia('(prefers-reduced-motion: reduce)');
const spring = (t) => 1 - (1 + 8 * t) * Math.exp(-8 * t); // the nav's critically damped spring, as a curve over 0..1

export function wireEngine(root) {
  if (root.__engine) return;
  root.__engine = true;
  const on = () => root.vis && !document.hidden && !RM.matches;

  // ---- renders
  const menu = root.querySelector('.en-menu'), li = [...menu.querySelectorAll('li')];
  const cv = root.querySelector('.en-cv'), ce = root.querySelector('.en-ce');
  let r = 0, hold = 0;
  // a chip keeps its ledger id only while it shows the ledger's text (H.264, .mp4); the other names have no digits
  const swap = (el, t) => {
    if (el.textContent === t) return;
    el.classList.add('sw');
    setTimeout(() => { el.textContent = t; el.classList.remove('sw'); if (el.dataset.n0) { if (t === el.dataset.v0) el.setAttribute('data-n', el.dataset.n0); else el.removeAttribute('data-n'); } }, 170);
  };
  [cv, ce].forEach((e) => { e.dataset.v0 = e.textContent; if (e.dataset.n) e.dataset.n0 = e.dataset.n; });
  const pick = (i) => {
    li[r].classList.remove('sel'); r = i; li[r].classList.add('sel'); menu.style.setProperty('--row', String(r));
    swap(cv, li[r].textContent.trim()); swap(ce, li[r].dataset.ext);
  };
  li.forEach((e, i) => e.addEventListener('pointerenter', () => { hold = performance.now() + 3500; pick(i); }));

  // ---- imports
  const rows = [...root.querySelectorAll('.en-i li')];

  // ---- measured
  const m = root.querySelector('.en-m'), dig = m.querySelector('.en-d'), ticks = [...m.querySelectorAll('.en-tk')];
  const FINAL = dig.textContent, TO = Number(FINAL);
  dig.dataset.final = FINAL;
  let lit = 0;
  const prog = (v) => {
    m.style.setProperty('--p', v.toFixed(4));
    const k = v >= 1 ? 30 : Math.min(29, Math.floor(v * 30));
    for (; lit < k; lit++) ticks[lit].classList.add('on');
    ticks.forEach((e, i) => e.classList.toggle('cur', v < 1 && i === k));
    if (v >= 1) m.classList.add('land');
  };
  const measure = () => {
    m.classList.remove('land'); ticks.forEach((e) => e.classList.remove('on', 'cur')); lit = 0; m.style.setProperty('--p', '0');
    const t0 = performance.now(), D = 1600;
    const f = (now) => {
      const t = (now - t0) / D;
      if (t >= 1) { dig.textContent = FINAL; prog(1); return; }
      const v = spring(Math.max(0, t)); dig.textContent = String(Math.round(v * TO)); prog(v); requestAnimationFrame(f);
    };
    requestAnimationFrame(f);
  };

  if (RM.matches) return;
  m.dataset.live = '';
  rows.forEach((e) => e.classList.remove('on', 'ok'));
  ticks.forEach((e) => e.classList.remove('on'));
  m.style.setProperty('--p', '0');
  dig.textContent = '0';

  // ---- the cycle
  const T = [];
  const at = (ms, f) => T.push([ms, f]);
  rows.forEach((e, k) => { at(300 + k * 380, () => e.classList.add('on')); at(700 + k * 380, () => e.classList.add('ok')); });
  at(8600, () => rows.forEach((e) => e.classList.remove('on', 'ok')));
  at(200, measure);
  for (let k = 1; k < 5; k++) at(k * 2000, () => { if (performance.now() > hold) pick(k); });
  at(9800, () => { if (performance.now() > hold) pick(0); });
  let last = 0, clock = 0, started = false, raf = 0;
  const tick = (now) => {
    raf = 0;
    const dt = last ? Math.min(100, now - last) : 0; last = now;
    if (!on()) { last = 0; return; }
    const c0 = clock; clock += dt; if (clock >= 10000) clock -= 10000;
    for (const [ms, f] of T) if ((c0 < ms && clock >= ms) || (clock < c0 && (ms >= c0 || ms <= clock))) f();
    raf = requestAnimationFrame(tick);
  };
  const kick = () => { if (!raf && on()) raf = requestAnimationFrame(tick); };
  const io = new IntersectionObserver((es) => {
    for (const e of es) {
      root.vis = e.isIntersecting;
      if (e.isIntersecting && !started) { started = true; menu.style.setProperty('--row', '0'); import('./engine-light.js').then((x) => x.wireEngineLight(root)); }
    }
    kick();
  }, { threshold: [0, 0.2] });
  io.observe(root);
  document.addEventListener('visibilitychange', kick);
}
