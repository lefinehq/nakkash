// The nav's behaviour (from delight/work/nav.mjs), with its motion rebuilt on springs (2026-12-19, "blurlu,
// profesyonel, fluent, hareket bluru"):
// - one glass panel for every menu; its position and size follow critically damped springs, so a move that is
//   interrupted keeps its speed instead of restarting;
// - the content carries a directional motion blur while the panel glides (an SVG blur whose x deviation follows
//   the spring's velocity), the way a camera smears a fast pan;
// - the panel opens out of a blur (blur, scale, drop) and closes back into one, faster than it opens;
// - pages cross in the direction of travel, the old one blurring out as the new one sharpens;
// - a highlight glides under the links on hover, on the same spring and with the same motion blur.
// Hover opens, click pins, Esc / outside click close, arrow keys move inside the menu. Under 760 px a Menu button
// opens a sheet instead. Reduced motion: no springs, no blur, instant states.

const REDUCE = typeof matchMedia === 'function' && matchMedia('(prefers-reduced-motion: reduce)').matches;
const EASE_OUT = 'cubic-bezier(.16, 1, .3, 1)';

/** A spring on one number. Stiffness and damping per unit mass; `to` retargets without losing velocity. */
class Spring {
  constructor(v, k = 420, c = 40) { this.v = v; this.to = v; this.vel = 0; this.k = k; this.c = c; }
  step(dt) { const a = this.k * (this.to - this.v) - this.c * this.vel; this.vel += a * dt; this.v += this.vel * dt; }
  get rest() { return Math.abs(this.to - this.v) < 0.25 && Math.abs(this.vel) < 6; }
  snap(v) { this.v = this.to = v; this.vel = 0; }
}

/** The motion-blur filters, once per document: an SVG blur per element whose x deviation we drive per frame. */
function blurFilter(id) {
  let svg = document.getElementById('nv-mb-defs');
  if (!svg) {
    svg = document.createElementNS('http://www.w3.org/2000/svg', 'svg');
    svg.id = 'nv-mb-defs'; svg.setAttribute('aria-hidden', 'true');
    svg.style.cssText = 'position:absolute;width:0;height:0;overflow:hidden';
    document.body.append(svg);
  }
  const f = document.createElementNS('http://www.w3.org/2000/svg', 'filter');
  f.id = id; f.setAttribute('x', '-15%'); f.setAttribute('width', '130%'); f.setAttribute('color-interpolation-filters', 'sRGB');
  const g = document.createElementNS('http://www.w3.org/2000/svg', 'feGaussianBlur');
  g.setAttribute('stdDeviation', '0 0'); f.append(g); svg.append(f);
  return g;
}

/** Drives springs in one rAF loop; calls `paint` each frame until every spring rests. */
function animator(springs, paint) {
  let raf = 0, last = 0;
  const tick = (now) => {
    const dt = Math.min(0.032, (now - last) / 1000 || 0.016); last = now;
    for (const s of springs) s.step(dt);
    paint();
    if (springs.every((s) => s.rest)) { for (const s of springs) s.snap(s.to); paint(); raf = 0; return; }
    raf = requestAnimationFrame(tick);
  };
  return () => { if (!raf) { last = performance.now(); raf = requestAnimationFrame(tick); } };
}

export function wireNav(bar) {
  if (bar.__wired) return;
  bar.__wired = true;
  // the desktop menus (Product, Resources and their gliding panel): off while the bar shows none (nav.tsx, MENUS_ON)
  const close = bar.querySelector('.nv-links') ? wireMenus(bar) : () => {};

  // ---- mobile sheet: drops in out of a blur, items follow ----
  const mb = bar.querySelector('.nv-menu'), sh = bar.querySelector('.nv-sheet');
  const setSheet = (v) => {
    mb.setAttribute('aria-expanded', v); mb.textContent = v ? 'Close' : 'Menu'; document.documentElement.style.overflow = v ? 'hidden' : '';
    if (v) {
      sh.hidden = false;
      if (!REDUCE) {
        sh.animate([{ opacity: 0, filter: 'blur(12px)', transform: 'translateY(-12px)' }, { opacity: 1, filter: 'blur(0)', transform: 'none' }], { duration: 380, easing: EASE_OUT });
        sh.querySelectorAll('.nv-i, .nv-sh-h').forEach((it, k) => it.animate([{ opacity: 0, transform: 'translateY(10px)', filter: 'blur(6px)' }, { opacity: 1, transform: 'none', filter: 'blur(0)' }], { duration: 420, delay: 60 + k * 26, easing: EASE_OUT, fill: 'backwards' }));
      }
    } else if (!sh.hidden) {
      if (REDUCE) sh.hidden = true;
      else sh.animate([{ opacity: 1, filter: 'blur(0)' }, { opacity: 0, filter: 'blur(10px)', transform: 'translateY(-8px)' }], { duration: 200, easing: 'cubic-bezier(.4, 0, 1, 1)' }).finished.then(() => { if (mb.getAttribute('aria-expanded') === 'false') sh.hidden = true; });
    }
  };
  addEventListener('keydown', (e) => { if (e.key === 'Escape') { close(true); if (!sh.hidden) setSheet(false); } });
  addEventListener('pointerdown', (e) => { if (!e.target.closest('.nv-pan,[data-menu]')) close(); });
  mb.addEventListener('click', () => setSheet(sh.hidden));
  sh.addEventListener('click', (e) => { if (e.target.closest('a')) setSheet(false); });
}

/** The desktop menus: hover opens, click pins, the panel glides between them. Returns the panel's close. */
function wireMenus(bar) {
  const pan = bar.querySelector('.nv-pan'), pgs = [...pan.querySelectorAll('.nv-pg')], btns = [...bar.querySelectorAll('[data-menu]')];
  const links = bar.querySelector('.nv-links');
  // The bar carries view-transition-name, which makes it a backdrop root: a backdrop blur inside it sees nothing of
  // the page. So the panel lives on <body> and is placed under the bar when it opens.
  const stage = bar.querySelector('.nv-stage'); document.body.append(stage);
  const place = () => { const br = bar.getBoundingClientRect(); stage.style.left = `${br.left}px`; stage.style.top = `${br.top + 58}px`; };
  let cur = null, t = null, pinned = false;
  const ix = (id) => btns.findIndex((b) => b.dataset.menu === id);

  // ---- panel geometry on springs, content motion blur from the x velocity ----
  const X = new Spring(0), W = new Spring(0), H = new Spring(0);
  const panBlur = REDUCE ? null : blurFilter('nv-mb-pan');
  const paintPan = () => {
    pan.style.transform = `translate3d(${X.v}px,0,0)`;
    pan.style.width = `${W.v}px`; pan.style.height = `${H.v}px`;
    if (panBlur) {
      const b = Math.min(9, Math.abs(X.vel) / 260 + Math.abs(W.vel) / 900);
      panBlur.setAttribute('stdDeviation', `${b.toFixed(2)} 0`);
      pan.classList.toggle('nv-moving', b > 0.15);
    }
  };
  const runPan = animator([X, W, H], paintPan);

  // ---- hover highlight under the links ----
  const hl = document.createElement('span'); hl.className = 'nv-hl'; hl.setAttribute('aria-hidden', 'true'); links.prepend(hl);
  const HX = new Spring(0, 520, 46), HW = new Spring(0, 520, 46);
  const hlBlur = REDUCE ? null : blurFilter('nv-mb-hl');
  const paintHl = () => {
    hl.style.transform = `translate3d(${HX.v}px,0,0)`; hl.style.width = `${HW.v}px`;
    if (hlBlur) hlBlur.setAttribute('stdDeviation', `${Math.min(6, Math.abs(HX.vel) / 300).toFixed(2)} 0`);
  };
  const runHl = animator([HX, HW], paintHl);
  let hlOn = false;
  const hlTo = (el) => {
    const r = el.getBoundingClientRect(), lr = links.getBoundingClientRect();
    if (!hlOn || REDUCE) { HX.snap(r.left - lr.left); HW.snap(r.width); paintHl(); }
    else { HX.to = r.left - lr.left; HW.to = r.width; runHl(); }
    hlOn = true; hl.classList.add('on');
  };
  const hlOff = () => { if (cur) return hlTo(btns[ix(cur)]); hlOn = false; hl.classList.remove('on'); };
  for (const l of links.querySelectorAll('.nv-l')) { l.addEventListener('pointerenter', () => hlTo(l)); l.addEventListener('focus', () => hlTo(l)); }
  links.addEventListener('pointerleave', () => setTimeout(hlOff, 60));

  // ---- pages: cross in the direction of travel, blur out / sharpen in ----
  const showPage = (pg, dir) => {
    for (const p of pgs) {
      if (p === pg || !p.classList.contains('on')) continue;
      p.classList.remove('on');
      if (!REDUCE && dir) p.animate([{ visibility: 'visible', opacity: 1, transform: 'none', filter: 'blur(0)' }, { visibility: 'visible', opacity: 0, transform: `translateX(${-dir * 36}px)`, filter: 'blur(6px)' }], { duration: 220, easing: EASE_OUT });
    }
    pg.classList.add('on');
    if (REDUCE) return;
    if (dir) pg.animate([{ opacity: 0, transform: `translateX(${dir * 44}px)`, filter: 'blur(8px)' }, { opacity: 1, transform: 'none', filter: 'blur(0)' }], { duration: 380, easing: EASE_OUT });
    pg.querySelectorAll('.nv-i').forEach((it, k) => it.animate(
      [{ opacity: 0, transform: 'translateY(8px)', filter: 'blur(5px)' }, { opacity: 1, transform: 'none', filter: 'blur(0)' }],
      { duration: 420, delay: (dir ? 40 : 70) + k * 32, easing: EASE_OUT, fill: 'backwards' }));
  };

  const open = (id, focus) => {
    clearTimeout(t);
    const b = btns[ix(id)], pg = pgs.find((p) => p.dataset.pg === id), r = b.getBoundingClientRect(), br = bar.getBoundingClientRect();
    const x = Math.max(0, r.left - br.left - 12), w = pg.scrollWidth, h = pg.scrollHeight;
    const first = !cur;
    if (first) place();
    if (first || REDUCE) { X.snap(x); W.snap(w); H.snap(h); paintPan(); } else { X.to = x; W.to = w; H.to = h; runPan(); }
    showPage(pg, first ? 0 : Math.sign(ix(id) - ix(cur)));
    if (first) {
      pan.getAnimations().forEach((a) => a.cancel());
      pan.classList.add('open');
      if (!REDUCE) {
        pan.animate([{ opacity: 0, transform: `translate3d(${x}px,-10px,0) scale(.965)` }, { opacity: 1, transform: `translate3d(${x}px,0,0) scale(1)` }], { duration: 360, easing: EASE_OUT });
        pg.animate([{ filter: 'blur(10px)' }, { filter: 'blur(0)' }], { duration: 320, easing: EASE_OUT });
      }
    }
    for (const xb of btns) xb.setAttribute('aria-expanded', xb === b);
    cur = id; hlTo(b);
    if (focus) setTimeout(() => pg.querySelector('.nv-i').focus(), 60);
  };
  const close = (back) => {
    if (!cur) return;
    const b = btns[ix(cur)];
    cur = null; pinned = false;
    for (const xb of btns) xb.setAttribute('aria-expanded', 'false');
    hlOff();
    const done = () => { if (cur) return; pan.classList.remove('open'); for (const p of pgs) p.classList.remove('on'); };
    if (REDUCE) done();
    else {
      pan.querySelector('.nv-pg.on')?.animate([{ filter: 'blur(0)' }, { filter: 'blur(8px)' }], { duration: 200, easing: 'cubic-bezier(.4, 0, 1, 1)' });
      pan.animate([{ opacity: 1, transform: `translate3d(${X.v}px,0,0) scale(1)` }, { opacity: 0, transform: `translate3d(${X.v}px,-6px,0) scale(.975)` }], { duration: 200, easing: 'cubic-bezier(.4, 0, 1, 1)' }).finished.then(done, done);
    }
    if (back) b.focus();
  };
  const later = () => { if (!pinned) t = setTimeout(close, 160); };
  for (const b of btns) {
    b.addEventListener('pointerenter', (e) => { if (e.pointerType === 'mouse') open(b.dataset.menu); });
    b.addEventListener('pointerleave', later);
    b.addEventListener('click', (e) => { if (cur === b.dataset.menu && pinned) close(); else { open(b.dataset.menu, e.detail === 0); pinned = true; } });
    b.addEventListener('keydown', (e) => { if (e.key === 'ArrowDown') { e.preventDefault(); open(b.dataset.menu, true); pinned = true; } });
  }
  pan.addEventListener('pointerenter', () => clearTimeout(t));
  pan.addEventListener('pointerleave', later);
  pan.addEventListener('keydown', (e) => {
    const its = [...pan.querySelectorAll('.nv-pg.on .nv-i')], i = its.indexOf(document.activeElement);
    if (['ArrowDown', 'ArrowRight'].includes(e.key)) { e.preventDefault(); its[(i + 1) % its.length].focus(); }
    if (['ArrowUp', 'ArrowLeft'].includes(e.key)) { e.preventDefault(); its[(i - 1 + its.length) % its.length].focus(); }
    if (e.key === 'Tab') close();
  });

  addEventListener('resize', () => { if (cur) place(); });
  return close;
}
