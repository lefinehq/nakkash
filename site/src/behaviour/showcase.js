// The showcase (components/site/showcase.tsx), 2026-12-20.
// - A card's loop loads only when the card is half in view, plays while it is, and pauses when it leaves; under
//   reduced motion or Save-Data nothing loads and the posters stay.
// - The reels (9:16, tall) open tall, the info beside them, and play their sound.
// - A click opens the film's 1080p cut in a modal <dialog> that grows out of the card (FLIP on transform and
//   opacity only) and shrinks back into it; Esc, the scrim and the close button close it. The loops pause meanwhile.
const reduced = matchMedia('(prefers-reduced-motion: reduce)');
const EASE = 'cubic-bezier(.6,.6,0,1)';
const icon = (n) => `<svg class="ic" aria-hidden="true"><use href="#i-${n}"/></svg>`;

export function startShowcase(root, films) {
  const cards = [...root.querySelectorAll('[data-sc]')];
  const vids = cards.map((c) => c.querySelector('video'));
  const saveData = navigator.connection?.saveData === true;
  let modal = null;

  const play = (v) => {
    if (reduced.matches || saveData || modal) return;
    if (!v.src) { v.src = v.dataset.src; v.preload = 'auto'; }
    v.play().then(() => v.closest('.sc-m').classList.add('is-on'), () => {});
  };
  const seen = new Set();
  const io = new IntersectionObserver((es) => {
    for (const e of es) {
      const v = e.target;
      if (e.intersectionRatio >= 0.5) { seen.add(v); play(v); } else { seen.delete(v); v.pause(); }
    }
  }, { threshold: [0, 0.5] });
  vids.forEach((v) => io.observe(v));
  document.addEventListener('visibilitychange', () => {
    for (const v of seen) document.hidden ? v.pause() : play(v);
  });

  // ---- the open view ----
  const dlg = document.createElement('dialog');
  dlg.className = 'sc-dlg';
  dlg.setAttribute('aria-labelledby', 'sc-dlg-t');
  dlg.innerHTML = `<div class="sc-win"><div class="sc-stage"><video controls playsinline preload="auto"></video></div>
    <div class="sc-info"><div><h3 id="sc-dlg-t"></h3><p class="sc-kind"></p></div><p class="sc-blurb"></p>
    <button class="sc-x press" type="button" aria-label="Close">${icon('x')}</button></div></div>`;
  document.body.append(dlg);
  const win = dlg.querySelector('.sc-win');
  const big = dlg.querySelector('video');

  const flip = (from, back) => {
    if (reduced.matches) return Promise.resolve();
    const a = from.getBoundingClientRect();
    const b = dlg.querySelector('.sc-stage').getBoundingClientRect();
    const s = a.width / b.width;
    const t = `translate(${a.left - b.left}px, ${a.top - b.top}px) scale(${s})`;
    const frames = [{ transform: t, opacity: 0.6 }, { transform: 'none', opacity: 1 }];
    win.style.transformOrigin = '0 0';
    const anim = win.animate(back ? frames.reverse() : frames, { duration: back ? 360 : 480, easing: EASE, fill: back ? 'forwards' : 'none' });
    return anim.finished;
  };

  const open = (card) => {
    const f = films.find((x) => x.id === card.dataset.sc);
    if (!f || modal) return;
    modal = { card };
    vids.forEach((v) => v.pause());
    dlg.querySelector('#sc-dlg-t').textContent = f.title;
    dlg.querySelector('.sc-kind').textContent = f.kind;
    dlg.querySelector('.sc-blurb').textContent = f.blurb;
    dlg.classList.toggle('is-tall', !!f.tall);
    big.poster = f.poster;
    big.src = f.full;
    big.muted = !f.sound; // the reels carry voice-over and music; the films have no audio track
    document.documentElement.classList.add('is-modal');
    dlg.showModal();
    dlg.classList.add('is-open');
    flip(card.querySelector('.sc-m'));
    big.play().catch(() => { big.muted = true; big.play().catch(() => {}); });
    dlg.querySelector('.sc-x').focus({ preventScroll: true });
  };

  const close = async () => {
    if (!modal || modal.closing) return;
    modal.closing = true;
    big.pause();
    dlg.classList.remove('is-open');
    await flip(modal.card.querySelector('.sc-m'), true).catch(() => {});
    dlg.close();
    win.getAnimations().forEach((a) => a.cancel());
    big.removeAttribute('src'); big.load();
    document.documentElement.classList.remove('is-modal');
    const card = modal.card;
    modal = null;
    card.focus({ preventScroll: true });
    seen.forEach(play);
  };

  root.addEventListener('click', (e) => {
    const card = e.target.closest('[data-sc]');
    if (!card || e.metaKey || e.ctrlKey || e.shiftKey || e.button) return;
    e.preventDefault();
    open(card);
  });
  dlg.addEventListener('cancel', (e) => { e.preventDefault(); close(); });
  dlg.addEventListener('click', (e) => {
    if (e.target === dlg || e.target.closest('.sc-x')) close();
  });

  // hover: the poster's play mark rises; on touch the loop already plays in view
  for (const c of cards) {
    c.addEventListener('pointerenter', (e) => { if (e.pointerType === 'mouse') c.classList.add('is-hover'); });
    c.addEventListener('pointerleave', () => c.classList.remove('is-hover'));
  }
}
