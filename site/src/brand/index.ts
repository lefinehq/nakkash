/**
 * The brand, in one place. The mark is M04, the favicon F02
 * (`public/favicon.svg`), the app icon M04 on an ink tile
 * (`public/icon.svg`, `public/apple-touch-icon.png`). The wordmark pick is
 * still open: swap `WORDMARK` and `LOCKUP` here and every page follows.
 * Flat, one colour (`currentColor`), no gradients.
 */
import m04 from "./M04.svg?raw";
import w22 from "./W22.svg?raw";
import l12 from "./L12.svg?raw";

const ink = (svg: string, label: string) =>
  svg
    .replace(/fill="#16171D"/gi, 'fill="currentColor"')
    .replace("<svg ", `<svg role="img" aria-label="${label}" `);

/** Geist 600 with the chisel and the kk ligature. */
export const WORDMARK = ink(w22, "nakkash");
/** The mark beside the wordmark on an optical baseline. */
export const LOCKUP = ink(l12, "nakkash");
export const MARK = ink(m04, "nakkash");
