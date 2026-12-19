// The loop section's terminal (components/site/loop.tsx), ported from the picked prototype (2026-12-19,
// delight/loop-ab/left3/f3c-docs/d4: the T3g terminal of the type round, the f3 layout, the f3c light, d4's docs).
//
// - The four steps run in order and overlap: each new command enters under the last two, the oldest fades and the
//   rest slides up on a spring; at most two steps show, the older one dimmed.
// - A command is typed as one sweep (a soft mask edge running across it in 420 ms) with a caret on the edge and a
//   glow trail behind it: a copy of the line in ice, masked to the light the edge has just passed. Its output
//   follows as a shorter sweep.
// - Hover (mouse, after 120 ms), focus or a click on a command shows only that step, faster; leaving the whole
//   loop (or a tap, 6 s later) resumes it from the next step. A docs link with the focus or the pointer holds the
//   step, so it never changes under the reader. Replay types the active step again.
// - The active row's fill glides between rows on the nav's spring with a motion blur from its speed.
// - The frame's light is a fine ordered dither of a slowly drifting horizon, painted 8 times a second.
// - Off screen or in a hidden tab nothing runs and the clocks stop; reduced motion shows each step whole, at once,
//   and paints the dither once.
// - `behaviour/loop-light.js` (the light behind the active command) is loaded the first time the loop is seen.
// The canonical step groups carry the ledger lines (`data-n`): they only hide, the typed copies come and go.

const RM = matchMedia('(prefers-reduced-motion: reduce)');
const GAP = [300, 420, 420, 1700]; // ms from a step's last output to the next step
const FIRST = 2200, RESUME = 900, TOUCH_HOLD = 6000;
const SWEEP = 420, SOFT = 28, FADE = 340; // the sweep's duration and soft edge, the glow trail's fade
const ease = (t) => 1 - Math.pow(1 - t, 3);
// critically damped springs, stepped in slices so a long frame cannot overshoot; `k` and `c` per unit mass
const HL = { k: 420, c: 41 }; // the nav's spring (behaviour/nav.js), for the gliding fill
const springStep = (o, to, k, c, dt) => { for (let i = 0, n = Math.max(1, Math.ceil(dt * Math.sqrt(k) / 0.25)), h = dt / n; i < n; i++) { o.v += (k * (to - o.x) - c * o.v) * h; o.x += o.v * h; } };

const mask = (el, p, soft) => { const v = p == null ? '' : `linear-gradient(90deg,#000 ${p - soft}px,transparent ${p}px)`; el.style.webkitMaskImage = v; el.style.maskImage = v; };

/** The fill's motion blur: an SVG blur whose deviation follows the fill's speed, once per document. */
function blurFilter() {
  let f = document.getElementById('lo-mb');
  if (!f) {
    const svg = document.createElementNS('http://www.w3.org/2000/svg', 'svg');
    svg.setAttribute('aria-hidden', 'true'); svg.style.cssText = 'position:absolute;width:0;height:0;overflow:hidden';
    f = document.createElementNS('http://www.w3.org/2000/svg', 'filter');
    f.id = 'lo-mb'; f.setAttribute('x', '-30%'); f.setAttribute('y', '-60%'); f.setAttribute('width', '160%'); f.setAttribute('height', '220%');
    const g = document.createElementNS('http://www.w3.org/2000/svg', 'feGaussianBlur'); g.setAttribute('stdDeviation', '0 0');
    f.append(g); svg.append(f); document.body.append(svg);
  }
  return f.firstChild;
}

/**
 * The frame's dither: 2 px cells, an 8 x 8 Bayer threshold, eight tones from the panel's ground to the horizon rim.
 * On the black ground (2026-12-19) the two darkest tones are graphite, the surface's own (--win #0A0A0B and one step
 * up), so only the light is blue; they were navy (10 17 34, 14 26 52) on the old ground. The upper-left glow is held
 * to the graphite steps too (0.25, was 0.45), so the frame's top reads as the surface and not as a blue patch.
 */
function dither(root, isVisible) {
  const cv = root.querySelector('.lo-dither'), ctx = cv.getContext('2d');
  const B = [0, 32, 8, 40, 2, 34, 10, 42, 48, 16, 56, 24, 50, 18, 58, 26, 12, 44, 4, 36, 14, 46, 6, 38, 60, 28, 52, 20, 62, 30, 54, 22, 3, 35, 11, 43, 1, 33, 9, 41, 51, 19, 59, 27, 49, 17, 57, 25, 15, 47, 7, 39, 13, 45, 5, 37, 63, 31, 55, 23, 61, 29, 53, 21];
  const P = [[10, 10, 11], [14, 16, 21], [18, 28, 48], [28, 52, 94], [44, 84, 142], [66, 118, 186], [104, 160, 226], [178, 206, 246]];
  let last = 0, raf = 0;
  const paint = (now) => {
    const W = Math.ceil(cv.clientWidth / 2), H = Math.ceil(cv.clientHeight / 2);
    if (!W || !H) return;
    if (cv.width !== W || cv.height !== H) { cv.width = W; cv.height = H; }
    const im = ctx.createImageData(W, H), d = im.data, t = now / 1000;
    const cx = W * (0.52 + 0.1 * Math.sin(t * 0.08)), cy = H * (1.02 + 0.04 * Math.cos(t * 0.06)), cx2 = W * (0.2 + 0.1 * Math.cos(t * 0.05)), cy2 = H * (0.06 + 0.05 * Math.sin(t * 0.045));
    for (let y = 0; y < H; y++) for (let x = 0; x < W; x++) {
      const a = Math.hypot(((x - cx) / W) * 0.8, (y - cy) / H), b = Math.hypot((x - cx2) / W, (y - cy2) / H);
      let v = Math.max(0, 1 - a) ** 1.6 * 1.05 + Math.max(0, 0.45 - b * 1.4) * 0.25 + 0.06;
      v = Math.min(0.999, v) * (P.length - 1);
      const i = Math.floor(v), c = P[Math.min(P.length - 1, i + (v - i > (B[(y & 7) * 8 + (x & 7)] + 0.5) / 64 ? 1 : 0))], o = (y * W + x) * 4;
      d[o] = c[0]; d[o + 1] = c[1]; d[o + 2] = c[2]; d[o + 3] = 255;
    }
    ctx.putImageData(im, 0, 0);
  };
  const loop = (now) => {
    raf = 0;
    if (!isVisible() || document.hidden || RM.matches) return;
    if (now - last > 125) { last = now; paint(now); }
    raf = requestAnimationFrame(loop);
  };
  paint(performance.now());
  new ResizeObserver(() => paint(performance.now())).observe(cv);
  return () => { if (!raf && !RM.matches) raf = requestAnimationFrame(loop); };
}

export function wireLoop(root) {
  if (root.__loop) return;
  const tabs = [...root.querySelectorAll('.lo-tab')], rows = [...root.querySelectorAll('.lo-row')];
  const box = root.querySelector('.lo-tabs'), hl = root.querySelector('.lo-hl'), term = root.querySelector('.lo-term');
  const pre = root.querySelector('.lo-pre'), log = root.querySelector('.lo-log'), canon = [...log.querySelectorAll('.lo-g')];
  const N = tabs.length, blur = RM.matches ? null : blurFilter();
  let s = N, row = N - 1, vis = false, raf = 0, last = 0, step = null, nextAt = 0, paused = 0, solo = false, leaveT = 0;
  root.__loop = { state: () => ({ s, row, solo }) };

  // ---- the gliding fill: x and y on the nav's spring, a motion blur from the speed
  const X = { x: null, v: 0 }, Y = { x: null, v: 0 };
  const geo = () => { const b = box.getBoundingClientRect(), r = rows[row].getBoundingClientRect(); return { x: r.left - b.left, y: r.top - b.top, w: r.width, h: r.height }; };
  const place = (g) => { hl.style.width = `${g.w}px`; hl.style.height = `${g.h}px`; hl.style.transform = `translate(${X.x}px,${Y.x}px)`; };
  const snap = () => { const g = geo(); X.x = g.x; Y.x = g.y; X.v = Y.v = 0; place(g); };

  function setRow(r) {
    row = r;
    tabs.forEach((t, i) => { const on = i === r; t.setAttribute('aria-selected', String(on)); t.tabIndex = on ? 0 : -1; });
    rows.forEach((x, i) => x.classList.toggle('on', i === r));
    pre.setAttribute('aria-labelledby', tabs[r].id);
    root.dataset.row = String(r);
    if (X.x == null || RM.matches) snap();
    kick();
  }

  // ---- the glow trail: an ice copy of the line, its mask rebuilt each frame from when each point was swept
  const G = [];
  function glow(host, t0, D, soft, I, fade) {
    const g = document.createElement('span'), c = host.cloneNode(true);
    c.querySelectorAll('.caret,.glw').forEach((x) => x.remove());
    g.className = 'glw'; g.setAttribute('aria-hidden', 'true'); g.append(...c.childNodes); host.append(g);
    G.push({ g, t0, D, soft, I, fade, w: host.offsetWidth });
  }
  function updG(now) {
    for (let i = G.length - 1; i >= 0; i--) {
      const o = G[i], end = o.t0 + o.D;
      if (now > end + o.fade || !o.g.isConnected) { o.g.remove(); G.splice(i, 1); continue; }
      const pos = (t) => ease(Math.min(1, Math.max(0, (t - o.t0) / o.D))) * (o.w + o.soft) - o.soft, st = [];
      for (let k = 7; k >= 0; k--) { const tk = now - (k * o.fade) / 7, a = o.I * Math.max(0, 1 - (now - Math.min(tk, end)) / o.fade); st.push(`rgba(0,0,0,${a.toFixed(3)}) ${pos(tk).toFixed(1)}px`); }
      const v = `linear-gradient(90deg,${st.join(',')},rgba(0,0,0,${o.I * Math.max(0, 1 - Math.max(0, now - end) / o.fade)}) ${(pos(now) + o.soft).toFixed(1)}px,transparent ${(pos(now) + o.soft + 2).toFixed(1)}px)`;
      o.g.style.webkitMaskImage = v; o.g.style.maskImage = v;
    }
  }

  // ---- the log scrolls on a spring toward "newest line in view"
  const SY = { x: 0, v: 0 }; let ty = 0, still = false;
  const target = () => { const c = getComputedStyle(pre), room = pre.clientHeight - parseFloat(c.paddingTop) - parseFloat(c.paddingBottom); return Math.max(0, log.offsetHeight - room); };
  const setY = () => { log.style.transform = `translateY(${-SY.x}px)`; };

  /** A step cut short finishes at once. */
  function finish() {
    G.splice(0).forEach((o) => o.g.remove());
    if (!step) return;
    const st = step; step = null;
    mask(st.line, null);
    st.outs.forEach((o) => { o.classList.remove('wait'); mask(o, null); o._t = null; });
    st.caret.classList.add('out'); setTimeout(() => st.caret.remove(), 400);
  }

  let pend = 0;
  function run(n, now, opt = {}) {
    finish(); clearTimeout(pend);
    s = (n + N) % N; setRow(s);
    const f = opt.fast ? 0.55 : 1;
    // solo: only this step; auto: at most the last two, the older dimmed; the one before fades out and the rest slides up
    const live = [...log.children].filter((e) => !e.classList.contains('hid') && !e.classList.contains('gone'));
    if (opt.solo) live.forEach((e) => e.classList.add('gone'));
    else live.forEach((e, i) => { e.classList.add('past'); e.classList.remove('cur'); if (i < live.length - 1) e.classList.add('gone'); });
    const gone = [...log.querySelectorAll('.gone')];
    /** The faded steps go; the canonical groups carry the ledger lines, so they only hide. */
    const drop = () => {
      const keep = [...log.children].find((e) => !e.classList.contains('gone') && !e.classList.contains('hid')), y0 = keep ? keep.offsetTop : 0;
      gone.forEach((e) => { if (!e.classList.contains('gone')) return; if (canon.includes(e)) { e.classList.add('hid'); e.classList.remove('gone', 'shown', 'past', 'cur'); } else e.remove(); });
      SY.x -= keep ? y0 - keep.offsetTop : 0;
      // the frame that moves the layout shows the slide compensated exactly; the spring moves on from the next one,
      // so the slide is a transform alone (no layout shift)
      ty = target(); setY(); still = true; kick();
    };
    const start = () => {
      const g = canon[s].cloneNode(true);
      g.querySelectorAll('[data-n]').forEach((e) => e.removeAttribute('data-n'));
      g.className = 'lo-g shown cur'; g.removeAttribute('data-row');
      const outs = [...g.querySelectorAll('.ln-out')]; outs.forEach((o) => o.classList.add('wait'));
      const line = g.querySelector('.ln-in');
      mask(line, 0, SOFT);
      log.append(g); ty = target();
      const t0 = now + (opt.solo ? 210 : 180), lw = line.offsetWidth, typed = t0 + SWEEP * f;
      const caret = document.createElement('i'); caret.className = 'caret'; line.append(caret);
      glow(line, t0, SWEEP * f, SOFT, 1, FADE * (f < 1 ? 0.8 : 1));
      const outAt = outs.map((_, i) => typed + 120 * f + i * 70 * f), lastOut = outs.length ? outAt[outAt.length - 1] : typed;
      step = { line, t0, typed, outs, outAt, caret, c: { x: 0, v: 0 }, lw, f };
      root._tw = [t0, typed];
      nextAt = opt.solo ? 0 : lastOut + GAP[s];
      kick();
    };
    if (opt.solo) {
      // alone: the old steps fade out first and the step starts at the top, so nothing that is shown moves
      nextAt = 0;
      if (gone.length) pend = setTimeout(() => { drop(); SY.x = SY.v = 0; ty = target(); setY(); start(); }, 190); else start();
    } else {
      start();
      if (gone.length) setTimeout(drop, 320);
    }
  }

  function frame(now) {
    raf = 0;
    const dt = Math.min(1 / 30, (now - last) / 1000 || 0); last = now;
    let busy = false;
    if (step) {
      const st = step, e = now - st.t0, D = SWEEP * st.f, p = e < 0 ? 0 : ease(Math.min(1, e / D)) * (st.lw + SOFT);
      mask(st.line, p, SOFT); if (e >= D) mask(st.line, null);
      const tx = Math.max(0, Math.min(st.lw + 1, p - SOFT + 2));
      springStep(st.c, tx, 900, 60, dt); // the caret, on a stiff critically damped spring (w 30)
      if (Math.abs(tx - st.c.x) < 0.2 && Math.abs(st.c.v) < 2) { st.c.x = tx; st.c.v = 0; }
      st.caret.style.transform = `translateX(${st.c.x}px)`;
      st.caret.classList.toggle('idle', now > st.typed + 260);
      if (st.outs.length && now >= st.outAt[0]) st.caret.classList.add('out');
      // output: after its command, whole lines, each a shorter sweep with a fainter trail
      st.outs.forEach((o, i) => {
        if (now < st.outAt[i]) return;
        if (o.classList.contains('wait')) { o.classList.remove('wait'); o._t = now; o._w = o.offsetWidth; mask(o, 0, 24); glow(o, now, 240, 24, 0.5, 180); ty = target(); }
        if (o._t != null) { const q = Math.min(1, (now - o._t) / 240); mask(o, ease(q) * (o._w + 24), 24); if (q >= 1) { mask(o, null); o._t = null; } }
      });
      if (G.length) { updG(now); busy = true; }
      if (now < (st.outs.length ? st.outAt[st.outs.length - 1] + 300 : st.typed + 300) || st.c.v !== 0) busy = true;
    }
    if (!RM.matches && !solo && nextAt && now >= nextAt) { run(s + 1, now); busy = true; }
    if (still) { still = false; busy = true; }
    else if (Math.abs(ty - SY.x) > 0.2 || Math.abs(SY.v) > 1) { springStep(SY, ty, 121, 22, dt); setY(); busy = true; } else if (SY.x !== ty) { SY.x = ty; SY.v = 0; setY(); }
    const g = geo();
    for (const [S, to] of [[X, g.x], [Y, g.y]]) {
      if (Math.abs(to - S.x) > 0.3 || Math.abs(S.v) > 4) { springStep(S, to, HL.k, HL.c, dt); busy = true; } else { S.x = to; S.v = 0; }
    }
    place(g);
    if (blur) {
      const bx = Math.min(6, Math.abs(X.v) / 260), by = Math.min(6, Math.abs(Y.v) / 260);
      blur.setAttribute('stdDeviation', `${bx.toFixed(2)} ${by.toFixed(2)}`);
      hl.style.filter = Math.max(bx, by) > 0.15 ? 'url(#lo-mb)' : '';
    }
    if (vis && !document.hidden && (busy || (!RM.matches && nextAt))) raf = requestAnimationFrame(frame);
  }
  function kick() { if (!raf && vis && !document.hidden) { last = performance.now(); raf = requestAnimationFrame(frame); } }

  // ---- reduced motion: a step shows whole, at once, alone
  function show(r) {
    setRow(r);
    [...log.children].forEach((e) => { if (!canon.includes(e)) e.remove(); });
    canon.forEach((g, i) => { g.classList.toggle('hid', i !== r); g.classList.toggle('shown', i === r); g.classList.toggle('cur', i === r); g.classList.remove('past', 'gone'); });
    SY.x = ty = 0; log.style.transform = '';
  }
  function pick(r) {
    clearTimeout(leaveT);
    if (RM.matches) { show(r); return; }
    if (solo && r === s && step) return;
    solo = true; nextAt = 0; run(r, performance.now(), { solo: true, fast: true });
  }
  function hold() { clearTimeout(leaveT); solo = true; nextAt = 0; }
  function release(ms) { if (!solo) return; clearTimeout(leaveT); leaveT = setTimeout(() => { solo = false; run(s + 1, performance.now()); }, ms); }

  let hv = 0, lastPT = '';
  tabs.forEach((t, i) => {
    t.addEventListener('pointerdown', (e) => { lastPT = e.pointerType; });
    t.addEventListener('click', () => { pick(i); if (lastPT && lastPT !== 'mouse') release(TOUCH_HOLD); lastPT = ''; });
    t.addEventListener('focus', () => pick(i));
    t.addEventListener('pointerenter', (e) => { if (e.pointerType !== 'mouse') return; clearTimeout(hv); hv = setTimeout(() => pick(i), 120); });
    t.addEventListener('pointerleave', () => clearTimeout(hv));
    t.addEventListener('keydown', (e) => {
      const d = { ArrowDown: 1, ArrowRight: 1, ArrowUp: -1, ArrowLeft: -1 }[e.key];
      let n = d ? row + d : e.key === 'Home' ? 0 : e.key === 'End' ? N - 1 : null;
      if (n != null) { e.preventDefault(); tabs[(n + N) % N].focus(); }
    });
  });
  // a docs link with the focus or the pointer holds the step
  root.querySelectorAll('.lo-docs a').forEach((a) => {
    a.addEventListener('focus', hold);
    a.addEventListener('pointerenter', (e) => { if (e.pointerType === 'mouse') hold(); });
  });
  const replay = root.querySelector('.lo-replay');
  let rpt = '';
  replay.addEventListener('pointerdown', (e) => { rpt = e.pointerType; });
  replay.addEventListener('click', () => {
    clearTimeout(leaveT);
    if (RM.matches) show(row); else { solo = true; nextAt = 0; run(row, performance.now(), { solo: true }); }
    if (rpt && rpt !== 'mouse') release(TOUCH_HOLD); rpt = '';
  });
  // leaving the whole loop resumes it; a tap holds the step longer, since touch has no hover
  root.addEventListener('pointerleave', (e) => release(e.pointerType === 'mouse' ? RESUME : TOUCH_HOLD));
  root.addEventListener('focusout', (e) => { if (!root.contains(e.relatedTarget)) release(RESUME); });

  // ---- off screen or in a hidden tab: the clocks stop, and start again where they were
  const pause = () => { if (!paused) paused = performance.now(); };
  const resume = () => {
    if (paused) { const d = performance.now() - paused; if (nextAt) nextAt += d; if (step) { step.t0 += d; step.typed += d; step.outAt = step.outAt.map((x) => x + d); } G.forEach((o) => { o.t0 += d; }); paused = 0; }
    kick(); paintDither();
  };
  const paintDither = dither(root, () => vis);
  let lit = false;
  new IntersectionObserver((es) => es.forEach((e) => {
    vis = e.isIntersecting;
    if (vis && !document.hidden) resume(); else pause();
    if (vis && !lit) { lit = true; import('./loop-light.js').then((m) => m.wireLight(root)).catch(() => {}); }
  })).observe(root);
  document.addEventListener('visibilitychange', () => (document.hidden ? pause() : vis && resume()));
  new ResizeObserver(() => { snap(); ty = target(); SY.x = ty; SY.v = 0; setY(); }).observe(root);
  // a line wider than the body (390 px) can scroll; the edge fades while there is more to the right
  const fit = () => term.classList.toggle('ovf', pre.scrollWidth > pre.clientWidth + 1 && pre.scrollLeft < pre.scrollWidth - pre.clientWidth - 1);
  pre.addEventListener('scroll', fit, { passive: true });
  new MutationObserver(fit).observe(log, { childList: true });
  document.fonts.ready.then(() => { fit(); snap(); ty = target(); SY.x = ty; setY(); });
  setRow(N - 1);
  if (!RM.matches) nextAt = performance.now() + FIRST;
}
