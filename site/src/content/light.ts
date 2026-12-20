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
  poster: "/media/light/end.webp",
  fallback: "/media/light/end.jpg",
  /** a 6 s loop at 1440 x 550, loaded near view after the page has loaded, paused off screen; none under reduced motion */
  video: [
    ["/media/light/end-loop.webm", "video/webm"],
    ["/media/light/end-loop.mp4", "video/mp4"],
  ] as [string, string][],
  /** the poster's size in pixels */
  w: 2880,
  h: 1100,
  /**
   * The horizon: the planet's flat edge under the beam, as a fraction of the asset's height. Measured 2026-12-20 as the
   * row of the sharpest fall in light down the columns at 40-60 % of the width: row 880 of 1100 on the poster, row 440
   * of 550 on every frame of the loop. Take 3 of the trial (`?ce=3`) sets the footer's top hairline on it.
   */
  horizon: 0.8,
};
