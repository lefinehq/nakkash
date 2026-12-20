import { asset } from "./asset";
/**
 * The light at the end of the home page (Fatih's pick, 2026-12-20: "burdaki cta güzel, bunu geliştirerek devam edelim",
 * reports/nakkash-landing/delight/lue-assets-ab/t2d): the T2d "end" render, a beam rising out of a planet horizon
 * (Blender, the Lué asset round, reports/nakkash-landing/lue-assets/out/t2d). It stands beside the closing call on wide
 * screens and under its button on phones (components/site/end-light.tsx, styles/site.css, behaviour/end-light.js).
 * To swap the render, copy its files into public/media/light/ and change the names and the measured places here; the
 * markup, the CSS and the behaviour read only this file.
 */
export const LIGHT = {
  /** the poster: the LCP-safe still, WebP with a JPEG fallback, drawn at half its pixel size (2x screens) */
  poster: asset("/media/light/end.webp"),
  fallback: asset("/media/light/end.jpg"),
  /** a 6 s loop at 1440 x 550, loaded near view after the page has loaded, paused off screen; none under reduced motion */
  video: [
    [asset("/media/light/end-loop.webm"), "video/webm"],
    [asset("/media/light/end-loop.mp4"), "video/mp4"],
  ] as [string, string][],
  /** the poster's size in pixels */
  w: 2880,
  h: 1100,
  /**
   * The horizon: the planet's flat edge under the beam, as a fraction of the asset's height. Measured 2026-12-20 as the
   * row of the sharpest fall in light down the columns at 40-60 % of the width: row 880 of 1100 on the poster, row 440
   * of 550 on every frame of the loop. The end section sets the footer's top hairline on it.
   */
  horizon: 0.8,
};

/** One render of an edge light: its poster (WebP, JPEG fallback), its 8 s loop, its pixel size, and its edge (below). */
export type EdgeRender = {
  poster: string;
  fallback: string;
  video: [string, string][];
  w: number;
  h: number;
  /**
   * Where the lit element's top edge falls, as a fraction of the render's height (the renders were drawn round the
   * element's measured box, the box itself exactly black). The light is pinned by its bottom to the element's top edge
   * and moved down by `1 - edge` of its own height, so the drawn edge sits on the real one.
   */
  edge: number;
};

/** A spot that an edge light sits in: the wide render, the narrow one and the width that swaps them, the top fade. */
export type EdgeSpot = {
  wide: EdgeRender;
  narrow: EdgeRender & { media: string };
  /** the mask's fade-in at the top (the render's own top is black), as a fraction of its height */
  fade: number;
  /**
   * The sides, kept inside the content column (Fatih, 2026-12-20: "köşelere kadar gitmesin effectler"): the light is
   * gone from the element's side edges (the column's edges, the seams' rails beside them) in to `inset` px, past its
   * rounded corners, then eases in over `ramp` of the element's width. The lit edge itself stays where it is.
   */
  side: { inset: number; ramp: number };
};

const r = (n: string, w: number, h: number, edge: number): EdgeRender => ({
  poster: asset(`/media/light/${n}.webp`),
  fallback: asset(`/media/light/${n}.jpg`),
  video: [
    [asset(`/media/light/${n}-loop.webm`), "video/webm"],
    [asset(`/media/light/${n}-loop.mp4`), "video/mp4"],
  ],
  w,
  h,
  edge,
});

/**
 * The edge lights (Fatih's go, 2026-12-20: "diğer effectler qwik'e düşmemiş"): the Lué asset round's T2c/T2d renders
 * that light the top edge of a page element as an eclipse, the hero's and the Loop's (the Engine's T2d light was left
 * out on his review, "3 karta uygun değil", and is being redesigned), ported from the picked page
 * (reports/nakkash-landing/delight/lue-assets-ab/t2d, la/la.css; notes in lue-assets/t2b/GAPS.md; sources in
 * lue-assets/out/t2c and out/t2d). Each render is 125 % of its element's width, so it scales with it; the posters are
 * drawn at 2x, the loops at 1x (wide) or the poster's size (narrow). Markup: components/site/edge-light.tsx; CSS:
 * styles/light.css (it reads `edge`, the aspect, `fade` and `side` from here as custom properties); loop: behaviour/edge-light.js.
 * To swap a render, copy its files into public/media/light/ and change the names and the measured edges here.
 */
export const EDGE: Record<"hero" | "loop", EdgeSpot> = {
  /** T2c: the hero's film window (#player, 24 px corners) is the eclipsing body; drawn for a 1152 px window (362 px narrow) */
  hero: {
    wide: r("hero", 2880, 960, 0.875),
    narrow: { ...r("hero-m", 905, 480, 400 / 480), media: "(max-width: 700px)" },
    fade: 0.28,
    side: { inset: 24, ramp: 0.2 },
  },
  /** T2d: the pillar stands on the Loop card's top edge (.lo-frame, drawn r 40 for its 24 px corners) with a razor lip */
  loop: {
    wide: r("loop", 2880, 800, 0.9),
    narrow: { ...r("loop-m", 905, 460, 400 / 460), media: "(max-width: 700px)" },
    fade: 0.28,
    side: { inset: 24, ramp: 0.2 },
  },
};
