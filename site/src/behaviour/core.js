// Ported from delight/d2b/core.js (2026-12-19); the module's top-level listeners moved into start(), which the
// site layout calls once per page with the page's commands, so nothing runs before Qwik asks for it.
// nakkash delight: shared behaviour. Springs, the command palette, copy, toasts. Every move honours reduced motion.
// The showcase's parts (scene cards, filter chips, the card that becomes the detail, the palette's Films) were
// removed on 2026-12-20 with the showcase; DESIGN.md names the commit to restore them from.
export const reduced = matchMedia('(prefers-reduced-motion: reduce)');
export const touch = matchMedia('(hover: none)');
const $ = (s, r = document) => r.querySelector(s);
const $$ = (s, r = document) => [...r.querySelectorAll(s)];
const icon = (n) => `<svg class="ic"><use href="#i-${n}"/></svg>`;

// ---- springs as CSS linear() curves (a damped spring sampled until it settles) ----
export function spring(k, c, m = 1) {
  let x = 0, v = 0; const dt = 1 / 600; const pts = []; let t = 0, still = 0;
  while (t < 2) { const a = (-k * (x - 1) - c * v) / m; v += a * dt; x += v * dt; t += dt; pts.push(x); if (Math.abs(x - 1) < 0.001 && Math.abs(v) < 0.01) { if (++still > 30) break; } else still = 0; }
  const n = 40; const out = []; for (let i = 0; i <= n; i++) out.push(+pts[Math.min(pts.length - 1, Math.round((i / n) * (pts.length - 1)))].toFixed(4));
  out[n] = 1; return { ease: `linear(${out.join(', ')})`, ms: Math.round(t * 1000), peak: Math.max(...pts) };
}

// ---- toast ----
export function toast(msg, ic = 'check') {
  $$('.toast').forEach((t) => t.remove());
  const t = document.createElement('div'); t.className = 'toast'; t.innerHTML = `${icon(ic)}<span>${msg}</span>`;
  document.body.append(t); setTimeout(() => t.remove(), 2300);
}

// ---- copy buttons ----

// a pill that follows the hovered item in a nav (rule 2: answers on the event)
export function wireHoverPill(root = document) {
  for (const n of $$('[data-hoverpill]', root)) {
    const p = document.createElement('span'); p.className = 'hoverpill'; n.prepend(p); let first = true;
    n.addEventListener('pointerover', (e) => { const a = e.target.closest('a, button'); if (!a || !n.contains(a)) return;
      if (first) { p.style.transition = 'opacity var(--t-color)'; requestAnimationFrame(() => (p.style.transition = '')); first = false; }
      p.style.width = a.offsetWidth + 'px'; p.style.transform = `translateX(${a.offsetLeft}px)`; p.style.opacity = 1; });
    n.addEventListener('pointerleave', () => { p.style.opacity = 0; first = true; });
  }
}

// ---- command palette (rule 9) ----
let CMDS = [];
let pal = null, sel = 0, shown = [];
function renderPal(q) {
  const ql = q.trim().toLowerCase();
  shown = CMDS.filter((c) => !ql || (c.label + ' ' + (c.group || '') + ' ' + (c.hint || '')).toLowerCase().includes(ql));
  sel = Math.min(sel, Math.max(0, shown.length - 1));
  const list = pal.querySelector('.pal-list'); let g = null, html = '<span class="pal-sel"></span>';
  shown.forEach((c, i) => { if (c.group !== g) { g = c.group; html += `<div class="pal-group">${g}</div>`; } html += `<div class="pal-item" role="option" data-i="${i}">${icon(c.icon || 'arrow-right')}<span>${c.label}</span>${c.hint ? `<small>${c.hint}</small>` : ''}</div>`; });
  list.innerHTML = shown.length ? html : '<div class="pal-empty">Nothing matches. Try "docs" or "render".</div>';
  moveSel(true);
}
function moveSel(instant) {
  const it = pal.querySelector(`.pal-item[data-i="${sel}"]`); const s = pal.querySelector('.pal-sel'); if (!it || !s) return;
  if (instant) s.style.transition = 'none'; s.style.transform = `translateY(${it.offsetTop}px)`; if (instant) { s.offsetWidth; s.style.transition = ''; }
  it.scrollIntoView({ block: 'nearest' });
}
function runCmd(c) {
  closePal();
  if (c.copy) { navigator.clipboard?.writeText(c.copy).catch(() => {}); toast('Copied to clipboard'); return; }
  if (c.href) { if (c.href.startsWith('#')) $(c.href)?.scrollIntoView({ behavior: reduced.matches ? 'auto' : 'smooth' }); else location.href = c.href; }
  if (c.event) document.dispatchEvent(new CustomEvent(c.event));
}
export function openPal() {
  if (!pal) {
    pal = document.createElement('div'); pal.className = 'pal'; pal.hidden = true;
    pal.innerHTML = `<div class="pal-scrim"></div><div class="pal-box" role="dialog" aria-label="Command palette"><label class="pal-in">${icon('magnifying-glass')}<input placeholder="Search pages and commands" aria-label="Search"><kbd>esc</kbd></label><div class="pal-list" role="listbox"></div></div>`;
    document.body.append(pal);
    const inp = pal.querySelector('input');
    inp.addEventListener('input', () => { sel = 0; renderPal(inp.value); });
    inp.addEventListener('keydown', (e) => {
      if (e.key === 'ArrowDown') { sel = Math.min(shown.length - 1, sel + 1); moveSel(); e.preventDefault(); }
      else if (e.key === 'ArrowUp') { sel = Math.max(0, sel - 1); moveSel(); e.preventDefault(); }
      else if (e.key === 'Enter' && shown[sel]) runCmd(shown[sel]);
    });
    pal.addEventListener('pointermove', (e) => { const it = e.target.closest('.pal-item'); if (it && +it.dataset.i !== sel) { sel = +it.dataset.i; moveSel(); } });
    pal.addEventListener('click', (e) => { const it = e.target.closest('.pal-item'); if (it) runCmd(shown[+it.dataset.i]); else if (e.target.classList.contains('pal-scrim')) closePal(); });
  }
  pal.hidden = false; document.documentElement.classList.add('is-modal'); const inp = pal.querySelector('input'); inp.value = ''; sel = 0; renderPal(''); inp.focus();
}
export function closePal() { if (pal) pal.hidden = true; document.documentElement.classList.remove('is-modal'); }

// ---- scroll spy for a table of contents with a sliding marker ----
export function wireSpy(toc) {
  if (!toc) return; const links = $$('a[href^="#"]', toc); const marks = links.map((a) => $(a.getAttribute('href'))).filter(Boolean);
  const bar = toc.querySelector('.toc-ind');
  const set = (i) => { links.forEach((a, j) => a.classList.toggle('is-on', j === i)); const a = links[i]; if (bar && a) { bar.style.transform = `translateY(${a.offsetTop}px)`; bar.style.height = a.offsetHeight + 'px'; } };
  const ob = new IntersectionObserver(() => { let i = 0; marks.forEach((m, j) => { if (m.getBoundingClientRect().top < innerHeight * 0.35) i = j; }); set(i); }, { rootMargin: '0px 0px -60% 0px', threshold: [0, 1] });
  marks.forEach((m) => ob.observe(m)); set(0);
}


let started = false;
/** Wires the page: copy buttons, the hero glow, ⌘K palette (unless `palette` is false), reveals. */
/** @param {{ cmds?: object[], palette?: boolean }} [opts] */
export function start({ cmds = [], palette = true } = {}) {
  CMDS = cmds;
  if (started) return; started = true;
  document.addEventListener('click', async (e) => {
    const b = e.target.closest('[data-copy]'); if (!b || !b.dataset.copy) return; // an empty data-copy is a docs code block's (behaviour/docs.ts)
    try { await navigator.clipboard.writeText(b.dataset.copy); } catch {}
    b.classList.add('is-done'); toast('Copied to clipboard'); setTimeout(() => b.classList.remove('is-done'), 1400);
  });
  let gq = null;
  document.addEventListener('pointermove', (e) => {
    if (e.pointerType !== 'mouse' || reduced.matches || gq) return;
    const x = e.clientX, y = e.clientY, t = e.target;
    gq = requestAnimationFrame(() => { gq = null;
      const h = t.closest?.('[data-glow]'); if (h) { const r0 = h.querySelector('.hz-rim'); if (r0) r0.style.setProperty('--dx', `${Math.round((x / innerWidth - 0.5) * 360)}px`); const g = h.querySelector(':scope > .glow'); const r = h.getBoundingClientRect(); if (g) { g.style.setProperty('--gx', `${20 + ((x - r.left) / r.width) * 60}%`); g.style.setProperty('--gy', `${20 + ((y - r.top) / r.height) * 50}%`); } }
    });
  }, { passive: true });
  if (palette) document.addEventListener('keydown', (e) => {
    if ((e.metaKey || e.ctrlKey) && e.key.toLowerCase() === 'k') { e.preventDefault(); pal && !pal.hidden ? closePal() : openPal(); }
    else if (e.key === 'Escape' && pal && !pal.hidden) closePal();
  });
  document.addEventListener('click', (e) => { if (e.target.closest('[data-palette]')) openPal(); });
  wireHoverPill();
  { const rv = $$('.reveal'); rv.forEach((el, i) => el.style.setProperty('--i', i % 4));
    const io = new IntersectionObserver((es) => es.forEach((e) => { if (e.isIntersecting) { e.target.classList.add('in'); io.unobserve(e.target); } }), { rootMargin: '0px 0px -8% 0px' });
    rv.forEach((el) => io.observe(el)); }
}
