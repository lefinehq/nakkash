// Ported from delight/d2b/core.js (2026-12-19); the module's top-level listeners moved into start(), which the
// site layout calls once per page with the page's films and commands, so nothing runs before Qwik asks for it.
// nakkash delight: shared behaviour. Springs, media that behaves like media, chips that animate the grid,
// the card that becomes the detail, the command palette, copy, toasts. Every move honours reduced motion.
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

// ---- view transitions, same document ----
export function vt(update, cls = 'vt-same') {
  if (!document.startViewTransition || reduced.matches) { update(); return Promise.resolve(); }
  document.documentElement.classList.add(cls);
  const t = document.startViewTransition(update);
  return t.finished.finally(() => document.documentElement.classList.remove(cls));
}

// ---- toast ----
export function toast(msg, ic = 'check') {
  $$('.toast').forEach((t) => t.remove());
  const t = document.createElement('div'); t.className = 'toast'; t.innerHTML = `${icon(ic)}<span>${msg}</span>`;
  document.body.append(t); setTimeout(() => t.remove(), 2300);
}

// ---- copy buttons ----

// ---- cards: hover state for the placeholder, a glow that follows the pointer; hero glows follow it too ----
export function wireMedia(root = document) {
  for (const m of $$('.m', root)) {
    if (m.__wired) continue; m.__wired = true;
    m.addEventListener('pointerenter', (e) => { if (e.pointerType === 'mouse') m.classList.add('is-hover'); });
    m.addEventListener('pointerleave', () => m.classList.remove('is-hover'));
  }
}

// ---- chips with a sliding indicator; optional grid filter through a view transition (rule 11) ----
function placeInd(group, chip, instant) {
  const ind = group.querySelector('.chip-ind'); if (!ind || !chip) return;
  if (instant) ind.style.transition = 'none';
  if (group.dataset.axis === 'y') { ind.style.height = chip.offsetHeight + 'px'; ind.style.transform = `translateY(${chip.offsetTop}px)`; }
  else { ind.style.width = chip.offsetWidth + 'px'; ind.style.transform = `translateX(${chip.offsetLeft}px)`; }
  if (instant) { ind.offsetWidth; ind.style.transition = ''; }
}
// Filter without overlap (d2 break: cards crossed each other mid-morph). Three phases, each card is only ever at its
// old place or its new one: (1) cards that leave or will move fade out in place, (2) the grid commits, (3) moved and
// entering cards fade up at their new places, staggered. Cards that keep their place never move.
export const EASE = 'cubic-bezier(.6,.6,0,1)';
let filtering = Promise.resolve();
export function filterTo(grid, test) {
  filtering = filtering.then(() => runFilter(grid, test)); return filtering;
}
async function runFilter(grid, test) {
  const items = $$('[data-tags]', grid);
  const was = new Map(items.map((it) => [it, !it.hidden]));
  const next = new Map(items.map((it) => [it, !!test(it)]));
  if (items.every((it) => was.get(it) === next.get(it))) return;
  if (reduced.matches) { items.forEach((it) => { it.hidden = !next.get(it); }); return; }
  // dry run (no paint between these reads): where does every card land?
  const r0 = new Map(items.filter((it) => was.get(it)).map((it) => [it, it.getBoundingClientRect()]));
  items.forEach((it) => { it.hidden = !next.get(it); });
  const r1 = new Map(items.filter((it) => next.get(it)).map((it) => [it, it.getBoundingClientRect()]));
  items.forEach((it) => { it.hidden = !was.get(it); });
  const moved = (it) => { const a = r0.get(it), b = r1.get(it); return a && b && (Math.abs(a.left - b.left) > 1 || Math.abs(a.top - b.top) > 1); };
  const out = items.filter((it) => was.get(it) && (!next.get(it) || moved(it)));
  const inn = items.filter((it) => next.get(it) && (!was.get(it) || moved(it)));
  await Promise.all(out.map((it) => it.animate([{ opacity: 1, transform: 'none' }, { opacity: 0, transform: 'scale(.97)' }], { duration: 150, easing: 'ease-in', fill: 'forwards' }).finished));
  items.forEach((it) => { it.hidden = !next.get(it); });
  out.forEach((it) => it.getAnimations().forEach((a) => a.cancel()));
  const order = inn.sort((a, b) => r1.get(a).top - r1.get(b).top || r1.get(a).left - r1.get(b).left);
  const step = Math.min(28, 200 / Math.max(1, order.length));
  await Promise.all(order.map((it, i) => it.animate([{ opacity: 0, transform: 'translateY(10px) scale(.98)' }, { opacity: 1, transform: 'none' }], { duration: 380, delay: i * step, easing: EASE, fill: 'backwards' }).finished));
  grid.dispatchEvent(new CustomEvent('filtered'));
}
export const filterGrid = filterTo;
export function wireChips(root = document) {
  for (const g of $$('[data-chips]', root)) {
    if (!g.querySelector('.chip-ind')) g.insertAdjacentHTML('afterbegin', '<span class="chip-ind" aria-hidden="true"></span>');
    const on = () => g.querySelector('.chip.is-on');
    requestAnimationFrame(() => placeInd(g, on(), true));
    addEventListener('resize', () => placeInd(g, on(), true));
    g.addEventListener('click', (e) => {
      const c = e.target.closest('.chip'); if (!c || c.classList.contains('is-on')) return;
      const grid = g.dataset.chips && document.getElementById(g.dataset.chips);
      const apply = () => { const was = on(); was?.classList.remove('is-on'); was?.setAttribute('aria-pressed', 'false'); c.classList.add('is-on'); c.setAttribute('aria-pressed', 'true'); placeInd(g, c); };
      if (grid) { const f = c.dataset.filter; apply();
        const ev = new CustomEvent('filter', { detail: f, cancelable: true }); grid.dispatchEvent(ev);
        if (!ev.defaultPrevented) filterTo(grid, (it) => f === 'all' || it.dataset.tags.split(' ').includes(f));
      } else { apply(); g.dispatchEvent(new CustomEvent('chip', { detail: c.dataset.filter ?? c.dataset.v })); }
    });
  }
}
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

// ---- the card becomes the detail (rule 10) ----
let FILMS = [];
let open = null;
export function filmById(id) { return FILMS.find((f) => f.id === id); }
function detailEl() {
  let d = $('#detail'); if (d) return d;
  d = document.createElement('div'); d.id = 'detail'; d.className = 'detail'; d.hidden = true;
  d.innerHTML = `<div class="detail-scrim" data-close></div><div class="detail-card" role="dialog" aria-modal="true" aria-labelledby="detail-title"><button class="detail-close press" data-close aria-label="Close">${icon('x')}</button><div class="detail-media"></div><div class="detail-body"></div></div>`;
  document.body.append(d); d.addEventListener('click', (e) => { if (e.target.closest('[data-close]')) close(); }); return d;
}
export function openFilm(card, extra = '') {
  const f = filmById(card.dataset.film); if (!f || open) return;
  const d = detailEl(); const m = card.querySelector('.m') || card;
  const clone = m.cloneNode(true); clone.__wired = false; clone.classList.remove('is-hover'); clone.style.viewTransitionName = '';
  const title = card.querySelector('[data-title]');
  m.style.viewTransitionName = 'film'; if (title) title.style.viewTransitionName = 'film-title';
  open = { card, m, title, y: scrollY };
  vt(() => {
    m.style.viewTransitionName = ''; if (title) title.style.viewTransitionName = '';
    d.querySelector('.detail-media').replaceChildren(clone); const tgt = document.body.dataset.expand === 'card' ? d.querySelector('.detail-card') : clone; tgt.style.viewTransitionName = 'film'; open.tgt = tgt;
    d.querySelector('.detail-body').innerHTML = `<h2 id="detail-title" style="view-transition-name:film-title">${f.title}</h2><p>${f.blurb}</p>
      <dl class="kv"><dt>Scene</dt><dd>${f.path}</dd><dt>Canvas</dt><dd>${f.size}</dd><dt>Length</dt><dd>${f.dur}</dd><dt>Film</dt><dd>placeholder for now</dd></dl>
      <div class="cmd"><code>nakkash render ${f.path}</code><button class="copy press" data-copy="nakkash render ${f.path}">${icon('copy').replace('class="ic"', 'class="ic ic-cp"')}${icon('check').replace('class="ic"', 'class="ic ic-ok"')}Copy</button></div>${extra}`;
    d.hidden = false; document.documentElement.style.overflow = 'hidden'; document.documentElement.classList.add('is-modal');
  }).then(() => { open.tgt.style.viewTransitionName = ''; d.querySelector('.detail-close').focus({ preventScroll: true }); wireMedia(d); });
  history.pushState({ film: f.id }, '', `#${f.id}`);
}
export function close(fromPop) {
  if (!open || open.closing) return; open.closing = true; const o = open; const d = $('#detail'); const { m, title } = open; const clone = o.tgt || d.querySelector('.detail-media .m');
  if (clone) clone.style.viewTransitionName = 'film'; const h = null; // the title does not fly back: it was larger than both ends mid-flight (critic, esc+50)
  vt(() => { if (clone) clone.style.viewTransitionName = ''; if (h) h.style.viewTransitionName = ''; d.hidden = true; document.documentElement.style.overflow = ''; m.style.viewTransitionName = 'film'; })
    .then(() => { m.style.viewTransitionName = ''; if (title) title.style.viewTransitionName = ''; o.card.focus?.({ preventScroll: true }); open = null; document.documentElement.classList.remove('is-modal'); });
  if (!fromPop && history.state?.film) history.back();
}

// ---- command palette (rule 9) ----
let CMDS = [];
let pal = null, sel = 0, shown = [];
function renderPal(q) {
  const ql = q.trim().toLowerCase();
  shown = CMDS.filter((c) => !ql || (c.label + ' ' + (c.group || '') + ' ' + (c.hint || '')).toLowerCase().includes(ql));
  for (const f of FILMS) if (ql && f.title.toLowerCase().includes(ql) && shown.length < 14) shown.push({ group: 'Films', label: f.title, hint: f.path, icon: 'film-strip', film: f.id });
  sel = Math.min(sel, Math.max(0, shown.length - 1));
  const list = pal.querySelector('.pal-list'); let g = null, html = '<span class="pal-sel"></span>';
  shown.forEach((c, i) => { if (c.group !== g) { g = c.group; html += `<div class="pal-group">${g}</div>`; } html += `<div class="pal-item" role="option" data-i="${i}">${icon(c.icon || 'arrow-right')}<span>${c.label}</span>${c.hint ? `<small>${c.hint}</small>` : ''}</div>`; });
  list.innerHTML = shown.length ? html : '<div class="pal-empty">Nothing matches. Try "docs", "render" or a film name.</div>';
  moveSel(true);
}
function moveSel(instant) {
  const it = pal.querySelector(`.pal-item[data-i="${sel}"]`); const s = pal.querySelector('.pal-sel'); if (!it || !s) return;
  if (instant) s.style.transition = 'none'; s.style.transform = `translateY(${it.offsetTop}px)`; if (instant) { s.offsetWidth; s.style.transition = ''; }
  it.scrollIntoView({ block: 'nearest' });
}
function runCmd(c) {
  closePal();
  if (c.film) { const card = $(`[data-film="${c.film}"]`); if (card) { card.scrollIntoView({ block: 'center', behavior: reduced.matches ? 'auto' : 'smooth' }); setTimeout(() => openFilm(card), reduced.matches ? 0 : 450); } else location.href = (document.body.dataset.gallery || '') + '#' + c.film; return; }
  if (c.copy) { navigator.clipboard?.writeText(c.copy).catch(() => {}); toast('Copied to clipboard'); return; }
  if (c.href) { if (c.href.startsWith('#')) $(c.href)?.scrollIntoView({ behavior: reduced.matches ? 'auto' : 'smooth' }); else location.href = c.href; }
  if (c.event) document.dispatchEvent(new CustomEvent(c.event));
}
export function openPal() {
  if (!pal) {
    pal = document.createElement('div'); pal.className = 'pal'; pal.hidden = true;
    pal.innerHTML = `<div class="pal-scrim"></div><div class="pal-box" role="dialog" aria-label="Command palette"><label class="pal-in">${icon('magnifying-glass')}<input placeholder="Search pages, films, commands" aria-label="Search"><kbd>esc</kbd></label><div class="pal-list" role="listbox"></div></div>`;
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
export function closePal() { if (pal) pal.hidden = true; if (!open) document.documentElement.classList.remove('is-modal'); }

// ---- scroll spy for a table of contents with a sliding marker ----
export function wireSpy(toc) {
  if (!toc) return; const links = $$('a[href^="#"]', toc); const marks = links.map((a) => $(a.getAttribute('href'))).filter(Boolean);
  const bar = toc.querySelector('.toc-ind');
  const set = (i) => { links.forEach((a, j) => a.classList.toggle('is-on', j === i)); const a = links[i]; if (bar && a) { bar.style.transform = `translateY(${a.offsetTop}px)`; bar.style.height = a.offsetHeight + 'px'; } };
  const ob = new IntersectionObserver(() => { let i = 0; marks.forEach((m, j) => { if (m.getBoundingClientRect().top < innerHeight * 0.35) i = j; }); set(i); }, { rootMargin: '0px 0px -60% 0px', threshold: [0, 1] });
  marks.forEach((m) => ob.observe(m)); set(0);
}


let started = false;
/** Wires the page: copy buttons, card glow, card → detail, ⌘K palette (unless `palette` is false), chips, reveals. */
/** @param {{ films?: object[], cmds?: object[], palette?: boolean }} [opts] */
export function start({ films = [], cmds = [], palette = true } = {}) {
  FILMS = films; CMDS = cmds;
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
      const c = t.closest?.('.card, .glowcard'); if (c) { const r = c.getBoundingClientRect(); c.style.setProperty('--mx', `${((x - r.left) / r.width) * 100}%`); c.style.setProperty('--my', `${((y - r.top) / r.height) * 100}%`); }
      const h = t.closest?.('[data-glow]'); if (h) { const r0 = h.querySelector('.hz-rim'); if (r0) r0.style.setProperty('--dx', `${Math.round((x / innerWidth - 0.5) * 360)}px`); const g = h.querySelector(':scope > .glow'); const r = h.getBoundingClientRect(); if (g) { g.style.setProperty('--gx', `${20 + ((x - r.left) / r.width) * 60}%`); g.style.setProperty('--gy', `${20 + ((y - r.top) / r.height) * 50}%`); } }
    });
  }, { passive: true });
  addEventListener('popstate', () => { if (open) close(true); });
  document.addEventListener('click', (e) => { const c = e.target.closest('.card[data-film]'); if (c && !e.target.closest('[data-copy]') && !e.defaultPrevented) { e.preventDefault(); openFilm(c); } });
  document.addEventListener('keydown', (e) => { if (e.key === 'Enter' && e.target.matches?.('[data-film]')) openFilm(e.target); });
  if (palette) document.addEventListener('keydown', (e) => {
    if ((e.metaKey || e.ctrlKey) && e.key.toLowerCase() === 'k') { e.preventDefault(); pal && !pal.hidden ? closePal() : openPal(); }
    else if (e.key === 'Escape') { if (pal && !pal.hidden) closePal(); else if (open) close(); }
  });
  document.addEventListener('click', (e) => { if (e.target.closest('[data-palette]')) openPal(); });
  wireMedia(); wireChips(); wireHoverPill();
  { const rv = $$('.reveal'); rv.forEach((el, i) => el.style.setProperty('--i', i % 4));
    const io = new IntersectionObserver((es) => es.forEach((e) => { if (e.isIntersecting) { e.target.classList.add('in'); io.unobserve(e.target); } }), { rootMargin: '0px 0px -8% 0px' });
    rv.forEach((el) => io.observe(el)); }
  if (location.hash && filmById(location.hash.slice(1))) { const c = $(`[data-film="${location.hash.slice(1)}"]`); if (c) { history.replaceState(null, '', location.pathname); requestAnimationFrame(() => { c.scrollIntoView({ block: 'center' }); openFilm(c); }); } }
}
