// The gallery's filter, ported from delight/d2b/gallery.js: chips (wired by core's wireChips) and the search field
// narrow the grid through core's filterTo; the empty note shows when nothing matches.
import { filterTo } from './core.js';
export function start() {
  const grid = document.getElementById('grid'), find = document.getElementById('find'), empty = document.getElementById('empty');
  if (!grid || grid.__wired) return;
  grid.__wired = true;
  let tag = 'all', t = null;
  const match = (it) => { const q = find.value.trim().toLowerCase(); return (tag === 'all' || it.dataset.tags.split(' ').includes(tag)) && (!q || it.textContent.toLowerCase().includes(q)); };
  const settle = () => { empty.hidden = [...grid.children].some((c) => !c.hidden); };
  grid.addEventListener('filter', (e) => { tag = e.detail; e.preventDefault(); filterTo(grid, match).then(settle); });
  find.addEventListener('input', () => { clearTimeout(t); t = setTimeout(() => filterTo(grid, match).then(settle), 90); });
}
