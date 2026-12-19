/**
 * The scene files the home page and the gallery show, as d2b listed them
 * (size and length read from each file on 2026-12-16). Every path is a
 * file in the repository; the numbers ledger counts them (`scenes.count`)
 * and the design guard checks that each one exists.
 */
export type Scene = {
  id: string;
  title: string;
  path: string;
  size: string;
  dur: string;
  tags: string;
  blurb: string;
};

const ROWS: [string, string, string, string, string, string, string][] = [
  ["product-launch", "Product launch", "examples/showcase/product-launch.json", "1920x1080", "1172 frames", "long product", "Several acts, each one a composition, written from scratch as text."],
  ["kinetic-type", "Kinetic type", "examples/advanced/kinetic-type.json", "1920x1080", "10 s", "type", "Text animates by character, word and line, from a few keys."],
  ["data-story", "Data story", "examples/showcase/data-story.json", "1920x1080", "1176 frames", "long data", "Charts are plain shapes in the scene, so new data is an edit."],
  ["social-916", "Social 9:16", "examples/social-916.json", "1080x1920", "9 s", "social type", "A vertical cut for phones, from the same scene format."],
  ["camera-depth", "Camera depth", "examples/advanced/camera-depth.json", "1920x1080", "8 s", "depth", "A camera moves through layers placed in depth, with true motion blur."],
  ["brand-system", "Brand system", "examples/showcase/brand-system.json", "1920x1080", "960 frames", "long brand", "A brand told through its marks, colours and type, as one long scene."],
  ["ui-reveal", "UI reveal", "examples/advanced/ui-reveal.json", "1920x1080", "8 s", "product", "An interface assembles itself panel by panel."],
  ["stagger-wave", "Stagger wave", "examples/advanced/stagger-wave.json", "1920x1080", "4 s", "data", "Bars rise in a wave and change colour as they land."],
  ["lower-third", "Lower third", "examples/lower-third.json", "1920x1080", "5 s", "broadcast", "A name plate slides in with motion blur and an accent bar."],
  ["variants-master", "Variants master", "examples/advanced/variants/master.json", "1920x1080", "6 s", "variants", "One master becomes many versions: new copy, sizes and cuts."],
  ["title-card", "Title card", "examples/title-card.json", "1920x1080", "4 s", "type depth", "A title card in 3D space with motion blur."],
  ["shape-mark", "Shape mark", "examples/advanced/shape-mark.json", "1920x1080", "7 s", "brand", "A logo mark drawn from plain shapes."],
  ["styled-cards", "Styled cards", "examples/styled-cards.json", "1920x1080", "4 s", "product", "Cards with fills, strokes and shadows, all from the scene file."],
  ["ink-lines", "Ink lines", "examples/advanced/ink-lines.json", "1920x1080", "5 s", "brand", "Lines that draw themselves on."],
  ["screen-pin", "Screen pin", "examples/advanced/screen-pin.json", "1920x1080", "6 s", "product depth", "A screen pinned into a moving shot."],
  ["crossing-planes", "Crossing planes", "examples/advanced/crossing-planes.json", "1280x720", "4 s", "depth", "Planes that pass through each other in 3D."],
];

export const SCENES: Scene[] = ROWS.map(([id, title, path, size, dur, tags, blurb]) => ({ id, title, path, size, dur, tags, blurb }));

/** The gallery's filters: a tag and its label. */
export const TAGS: [string, string][] = [
  ["all", "All"], ["type", "Type"], ["product", "Product"], ["data", "Data"],
  ["brand", "Brand"], ["depth", "3D"], ["social", "Social"], ["long", "Long films"],
];

export const countTag = (t: string) =>
  t === "all" ? SCENES.length : SCENES.filter((f) => f.tags.split(" ").includes(t)).length;

/** A card's placeholder keeps the film's final aspect ratio. */
export const aspect = (f: Scene) => (f.size === "1080x1920" ? "9 / 16" : "16 / 9");
