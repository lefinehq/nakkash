/**
 * The numbers ledger. Every numeral the landing shows comes from an entry
 * here, and every entry names the repository file it was copied from. The
 * page renders an entry inside an element carrying `data-n="<id>"`; the
 * build writes the ledger to `/numbers.json`, and `scripts/check-site.mjs`
 * fails when
 *
 * - a digit on the landing sits outside a `data-n` element,
 * - a `data-n` element's text is not its entry's value,
 * - an entry's source file does not exist, or does not contain the value
 *   (or the entry's `quote`, when the value is shown shortened).
 *
 * So a number cannot be typed into the page: it has to be copied from a
 * file in the repository, and the check reads that file.
 */

export type Entry = {
  /** Exactly the text the page shows. */
  value: string;
  /** A repository path, relative to the repository root. */
  source: string;
  /** The text to find in the source when it differs from `value`. */
  quote?: string;
  /**
   * For a value worked out from other entries, the sum: `"<id> / <id>"` divides the first entry's number by the second's. The
   * guard computes it and checks the value's number; `source` and `quote` still cite where the inputs come from.
   */
  derive?: string;
  /**
   * For a count of files: the repository paths counted. The guard checks
   * that every one exists and that `value` is how many there are; `source`
   * names the module that lists them.
   */
  files?: string[];
};

import { SCENES } from "./scenes";

const PROOF = "site/proof/agent-loop.txt";

/**
 * The agent loop, as `site/scripts/capture-proof.sh` captured it from the
 * binary. The ids keep the order the page shows them in.
 */
export const LOOP: { id: string; kind: "in" | "out" | "fix"; value: string }[] = [
  { id: "loop.check", kind: "in", value: "$ nakkash check kinetic-type.json" },
  { id: "loop.check.out", kind: "out", value: "OK 30" },
  { id: "loop.edit", kind: "in", value: `$ nakkash edit kinetic-type.json 'has-a-job at="center 1000"'` },
  { id: "loop.edit.out", kind: "fix", value: `E offscreen has-a-job 0-86f +25px; fix: has-a-job at="center 921"` },
  { id: "loop.fix", kind: "in", value: `$ nakkash edit kinetic-type.json 'has-a-job at="center 921"'` },
  { id: "loop.fix.out", kind: "out", value: "OK 23" },
  { id: "loop.at", kind: "in", value: "$ nakkash at kinetic-type.json 1s has-a-job" },
  { id: "loop.at.out", kind: "out", value: "has-a-job x=960 y=921 w=752.23 h=203.27" },
  { id: "loop.render", kind: "in", value: "$ nakkash render kinetic-type.json --out kinetic-type.mp4" },
  {
    id: "loop.render.out",
    kind: "out",
    value: "300 frames written to kinetic-type.mp4 (H.264, web, 1920x1080, 30 fps, 10 s)",
  },
];

const GUIDE = "docs/guide/first-render.md";
const MEASURE = "site/proof/engine-measure.txt";
const MEASURED = "kinetic-type 30 frames at 1920x1080 on one thread drawn in 1.1 s";
const ENGINE_MEDIA = "site/proof/engine-media.txt";

const STATIC: Record<string, Entry> = {
  ...Object.fromEntries(LOOP.map((l) => [l.id, { value: l.value, source: PROOF }])),
  // The engine section's measurement: 30 frames of examples/advanced/kinetic-type.json at 1920x1080 drawn on one thread, the
  // `render` step of `--timings`, the fastest of nine runs (site/proof/engine-measure.txt has every run, the median and the
  // spread). Until 2026-12-20 it was the first-render guide's 72 ms for examples/launch.json; a number never pairs with frames
  // of another scene.
  "engine.frames": { value: "30", source: MEASURE, quote: MEASURED },
  "engine.size": { value: "1920x1080", source: MEASURE, quote: MEASURED },
  "engine.draw": { value: "1.1 s", source: MEASURE, quote: MEASURED },
  // Codec names with digits in them, as the guide names them.
  "codec.h264": { value: "H.264", source: GUIDE },
  "codec.av1": { value: "AV1", source: GUIDE },
  // The container H.264, HEVC and AV1 write, as the rendering design's codec table names it.
  "container.mp4": { value: ".mp4", source: "docs/design/rendering.md", quote: "`.mp4`" },
  // The Imports card's layer names with digits in them, as `nakkash inspect` reads Star.aep (the capture is in ENGINE_MEDIA).
  "layer.shape": { value: "Shape Layer 1", source: ENGINE_MEDIA, quote: 'layer 13 "Shape Layer 1" shape' },
  "layer.group": { value: "Polystar 1", source: ENGINE_MEDIA, quote: 'ADBE Vector Group "Polystar 1"' },
  "layer.path": { value: "Polystar Path 1", source: ENGINE_MEDIA, quote: 'ADBE Vector Shape - Star "Polystar Path 1"' },
  // The star count in the nav, as `scripts/capture-stars.sh` last read it.
  // How many scene files the gallery shows: the guard checks each path.
  "scenes.count": { value: String(SCENES.length), source: "site/src/content/scenes.ts", files: SCENES.map((f) => f.path) },
  // A scene title with figures in it: "9:16" is that scene's canvas, 1080x1920.
  "scene.social-916": { value: "Social 9:16", source: "examples/social-916.json", quote: '"size":"1080x1920"' },
  "github.stars": { value: "25", source: "site/proof/github.json", quote: '"stargazers_count": 25' },
};

const dynamic = new Map<string, Entry>();

/** Adds an entry read from a file at build time (a film's scene line). */
export function record(id: string, entry: Entry): string {
  dynamic.set(id, entry);
  return id;
}

export function entry(id: string): Entry {
  const e = STATIC[id] ?? dynamic.get(id);
  if (!e) throw new Error(`numbers ledger: no entry ${id}`);
  return e;
}

export function ledger(): Record<string, Entry> {
  return { ...STATIC, ...Object.fromEntries(dynamic) };
}

/** Whether a text needs a ledger entry: it holds a digit. */
export const hasDigit = (s: string) => /\d/.test(s);
