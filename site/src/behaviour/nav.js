// The nav's behaviour, ported from delight/work/nav.mjs (NAV_JS). One panel for every menu: it glides and
// resizes to the menu; pages slide by direction. Hover opens, click pins, Esc / outside click close, arrow keys
// move inside the menu. Under 760 px a Menu button opens a sheet instead.
export function wireNav(bar) {
  if (bar.__wired) return;
  bar.__wired = true;
  const pan = bar.querySelector('.nv-pan'), pgs = [...pan.querySelectorAll('.nv-pg')], btns = [...bar.querySelectorAll('[data-menu]')];
  let cur = null, t = null, pinned = false;
  const ix = (id) => btns.findIndex((b) => b.dataset.menu === id);
  const open = (id, focus) => {
    clearTimeout(t);
    const b = btns[ix(id)], pg = pgs.find((p) => p.dataset.pg === id), r = b.getBoundingClientRect(), br = bar.getBoundingClientRect();
    pan.style.width = pg.scrollWidth + 'px'; pan.style.height = pg.scrollHeight + 'px'; pan.style.left = Math.max(0, r.left - br.left - 12) + 'px';
    for (const p of pgs) { p.classList.remove('from-l', 'from-r'); if (p !== pg) p.classList.remove('on'); }
    if (cur && cur !== id) pg.classList.add(ix(id) > ix(cur) ? 'from-r' : 'from-l');
    requestAnimationFrame(() => pg.classList.add('on'));
    if (!cur) { pan.style.transition = 'none'; pan.offsetWidth; pan.style.transition = ''; }
    pan.classList.add('open');
    for (const x of btns) x.setAttribute('aria-expanded', x === b);
    cur = id;
    if (focus) setTimeout(() => pg.querySelector('.nv-i').focus(), 60);
  };
  const close = (back) => {
    if (!cur) return;
    const b = btns[ix(cur)];
    pan.classList.remove('open');
    for (const p of pgs) p.classList.remove('on');
    for (const x of btns) x.setAttribute('aria-expanded', 'false');
    cur = null; pinned = false;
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
  const mb = bar.querySelector('.nv-menu'), sh = bar.querySelector('.nv-sheet');
  const setSheet = (v) => { sh.hidden = !v; mb.setAttribute('aria-expanded', v); mb.textContent = v ? 'Close' : 'Menu'; document.documentElement.style.overflow = v ? 'hidden' : ''; };
  addEventListener('keydown', (e) => { if (e.key === 'Escape') { close(true); if (!sh.hidden) setSheet(false); } });
  addEventListener('pointerdown', (e) => { if (!e.target.closest('.nv-pan,[data-menu]')) close(); });
  mb.addEventListener('click', () => setSheet(sh.hidden));
  sh.addEventListener('click', (e) => { if (e.target.closest('a')) setSheet(false); });
}
