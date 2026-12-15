/**
 * The repository's own example renders, as the "made with nakkash" strip
 * shows them. The films in `site/public/media/made/` are the GIFs in
 * `docs/media/` re-encoded to H.264 so they can pause off screen; every
 * one names the scene file it was rendered from.
 */
import type { Film } from "./films";

const ENTRIES: [id: string, title: string, scene: string, w: number, h: number][] = [
  ["product-launch", "Product launch", "examples/showcase/product-launch.json", 640, 360],
  ["brand-system", "Brand system", "examples/showcase/brand-system.json", 640, 360],
  ["data-story", "Data story", "examples/showcase/data-story.json", 640, 360],
  ["kinetic-type", "Kinetic type", "examples/advanced/kinetic-type.json", 640, 360],
  ["shape-mark", "Shapes", "examples/advanced/shape-mark.json", 640, 360],
  ["camera-depth", "Camera and depth", "examples/advanced/camera-depth.json", 640, 360],
  ["ui-reveal", "Product reveal", "examples/advanced/ui-reveal.json", 640, 360],
  ["variants", "Variants of one master", "examples/advanced/variants", 640, 400],
];

export function made(): Film[] {
  return ENTRIES.map(([id, title, scene, w, h]) => ({
    id: `made-${id}`,
    mp4: `/media/made/${id}.mp4`,
    poster: `/media/made/${id}.jpg`,
    w,
    h,
    scene,
    source: "site/src/content/made.ts",
    title,
  }));
}
