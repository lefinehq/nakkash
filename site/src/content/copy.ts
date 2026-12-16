/**
 * The landing's fixed words. They stay short on purpose (`site/DESIGN.md`:
 * under 350 on the page, 45 on the first screen, no digit outside the
 * numbers ledger); `scripts/check-design.mjs` counts them on every build.
 */

export const hero = {
  /** The accent word is static: one violet word, no moving highlight. */
  title: ["Motion graphics your ", "agent", " can edit"] as const,
  sub: "Open-source, in Rust. Agents write small scene files, run a check, render natively.",
};

export const spec = [
  { label: "Renders", items: ["H.264", "HEVC", "ProRes", "AV1", "PNG"] },
  { label: "Imports", items: [".aep", ".mogrt", ".ai", ".pdf", ".eps"], tag: "Beta" },
];

export const band = {
  label: "// scene files",
  title: "Every part of a film is a line in a scene file.",
};

export type ChapterSpec = {
  id: string;
  noun: string;
  sentence: string;
  hue: string;
  /** Words a film's name or title is matched against, in order. */
  films?: string[];
  /** The check transcript instead of a film. */
  loop?: boolean;
};

export const chapters: ChapterSpec[] = [
  {
    id: "check",
    noun: "Check",
    sentence: "An edit changes one value. The check answers in numbers, with the fix.",
    hue: "violet",
    loop: true,
  },
  {
    id: "depth",
    noun: "Depth",
    sentence: "A camera moves through layers placed in depth, with true motion blur.",
    hue: "blue",
    films: ["camera-depth", "depth"],
  },
  {
    id: "type",
    noun: "Type",
    sentence: "Text animates by character, word and line, from a few keys.",
    hue: "magenta",
    films: ["kinetic", "type"],
  },
  {
    id: "data",
    noun: "Data",
    sentence: "Charts are plain shapes in the scene, so new data is an edit.",
    hue: "teal",
    films: ["data"],
  },
  {
    id: "variants",
    noun: "Variants",
    sentence: "One master becomes many versions: new copy, sizes and cuts.",
    hue: "orange",
    films: ["variants", "variant"],
  },
  {
    id: "films",
    noun: "Long films",
    sentence: "Several acts, each one a composition, written from scratch as text.",
    hue: "green",
    films: ["product-launch", "launch", "brand"],
  },
];

export const madeWith = {
  label: "// made with nakkash",
  title: "Each film is rendered from a scene file in the repository.",
  more: "All films",
};

export const install = {
  label: "// install",
  title: "Build it from source, then give your agent the skill.",
  commands: [
    "git clone https://github.com/lefinehq/nakkash.git",
    "cargo build --release --locked -p nakkash-cli",
    "nakkash skill install",
  ],
};
