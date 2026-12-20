/**
 * The light assets the closing call's trial takes use (round 2, 2026-12-20, `?cf=4|5`): the T2 family, "light and
 * horizon", which Fatih picked in the Lué asset round (reports/nakkash-landing/lue-assets/out/t2, Blender renders).
 * A refined T2 render is in the works (lue-assets/out/t2b): to swap it in, copy its files into public/media/light/
 * and change the names and the measured places here; the markup, the CSS and the behaviour read only this file.
 */
export const LIGHT = {
  /** T2 "end": a render beam rising out of a planet horizon (take 4, after Reflect's black hole over its footer). */
  end: {
    poster: "/media/light/t2-end.webp",
    /** a 6 s breath, loaded near view and paused off screen; the poster alone under reduced motion */
    video: [
      ["/media/light/t2-end.webm", "video/webm"],
      ["/media/light/t2-end.mp4", "video/mp4"],
    ] as [string, string][],
    /** the poster's size in pixels, and where its horizon line is (a fraction of its height) */
    w: 2880,
    h: 1100,
    horizon: 0.8,
    /** the horizon's brightest row, measured on the poster 2026-12-20 (round 3, take 8 sets the tile on it) */
    line: 0.77,
  },
  /** T2 "hero": a black film frame eclipsing its own light on a horizon (take 5, Railway's world behind its prompt) */
  stage: {
    poster: "/media/light/t2-stage.webp",
    w: 2880,
    h: 1200,
    /** the frame's black face, measured on the poster (left, top, right, bottom as fractions): the film plays in it */
    face: [0.3715, 0.425, 0.632, 0.775] as [number, number, number, number],
  },
  /** launch.json's frame 105 drawn by the engine in this site (behaviour/closing.js draws the rest live) */
  still: "/media/light/launch-still.webp",
};
