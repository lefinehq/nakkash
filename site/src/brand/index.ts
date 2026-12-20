/**
 * The brand, in one place. The mark is M04. Since 2026-12-20 the favicon and
 * the app icons are the nav's key: L17's black mark on the ice-blue tile
 * (#AAE7FF, --acc in sRGB; `public/favicon.svg` and `.ico`, `icon.svg`,
 * `icon-512.png`, and `apple-touch-icon.png` full bleed, as iOS rounds it). The wordmark pick is
 * still open: swap `WORDMARK` and `LOCKUP` here and every page follows.
 * Flat, one colour (`currentColor`), no gradients.
 */
import m04 from "./M04.svg?raw";
import w22 from "./W22.svg?raw";
import l12 from "./L12.svg?raw";
import l17 from "./L17.svg?raw";

const ink = (svg: string, label: string) =>
  svg
    .replace(/fill="#16171D"/gi, 'fill="currentColor"')
    .replace("<svg ", `<svg role="img" aria-label="${label}" `);

/** Geist 600 with the chisel and the kk ligature. */
export const WORDMARK = ink(w22, "nakkash");
/** The mark beside the wordmark on an optical baseline. */
export const LOCKUP = ink(l12, "nakkash");
export const MARK = ink(m04, "nakkash");

const vb = (svg: string) => svg.match(/viewBox="([^"]+)"/)![1];
const paths = (svg: string) => [...svg.matchAll(/ d="([^"]+)"/g)].map((m) => m[1]);

/**
 * The picked logo (2026-12-19): L17's black mark on the ice-blue key tile,
 * alone in the nav. The tile's colours come from CSS (`.hf-tile.acc`).
 */
export const TILE_D = paths(l17)[0];

/** The footer's lockup: the mark M04 and the wordmark W22, in one colour. */
export const FOOT_LOCKUP =
  `<svg class="mark" viewBox="${vb(m04)}" aria-hidden="true"><path fill-rule="evenodd" d="${paths(m04)[0]}"/></svg>` +
  `<svg class="word" viewBox="${vb(w22)}" aria-hidden="true">${paths(w22).map((d) => `<path d="${d}"/>`).join("")}</svg>`;

/** The wordmark W22's box and paths, for the footer's giant wordmark (drawn, filled or outlined, by CSS). */
export const WORD_VB = vb(w22);
export const WORD_D = paths(w22);
