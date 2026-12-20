// The star count, live: the page is built with the count of its build day (scripts/github-stars.mjs, the numbers
// ledger); once the page is idle this asks GitHub's public API for today's and writes it into every
// [data-n="github.stars"] and the labels that name it. One request an hour at most (sessionStorage); on any failure
// the built number stays.
const REPO = 'lefinehq/nakkash', KEY = 'nk-stars', HOUR = 36e5;

async function count() {
  try {
    const c = JSON.parse(sessionStorage.getItem(KEY) || 'null');
    if (c && Date.now() - c.t < HOUR) return c.n;
  } catch {}
  const res = await fetch(`https://api.github.com/repos/${REPO}`, { headers: { accept: 'application/vnd.github+json' } });
  if (!res.ok) return null;
  const n = (await res.json()).stargazers_count;
  if (!Number.isInteger(n) || n < 0) return null;
  try { sessionStorage.setItem(KEY, JSON.stringify({ n, t: Date.now() })); } catch {}
  return n;
}

export function startStars() {
  if (navigator.connection?.saveData) return;
  const run = async () => {
    const n = await count().catch(() => null);
    if (n == null) return;
    for (const el of document.querySelectorAll('[data-n="github.stars"]')) {
      const old = el.textContent.trim();
      if (old === String(n)) continue;
      el.textContent = String(n);
      const a = el.closest('[aria-label]');
      if (a) a.setAttribute('aria-label', a.getAttribute('aria-label').replace(`${old} stars`, `${n} stars`));
    }
  };
  (window.requestIdleCallback || ((f) => setTimeout(f, 1500)))(run, { timeout: 4000 });
}
