import { component$ } from "@builder.io/qwik";

/**
 * The page's one canvas: a soft pastel gradient under a fine ordered
 * dither, drawn by `motion.ts` (WebGPU, else Canvas 2D). It carries no
 * text and nothing sits on it; before it draws, the token wash shows.
 */
export const DitherBand = component$(() => (
  <div class="frame band" data-frame aria-hidden="true">
    <canvas data-dither />
  </div>
));
