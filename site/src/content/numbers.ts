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

import GITHUB from "../../proof/github.json";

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


const PROOF = "site/proof/agent-loop.txt";

/**
 * The agent loop, as `site/scripts/capture-proof.sh` captured it from the
 * binary. The ids keep the order the page shows them in.
 */
export const LOOP: { id: string; kind: "in" | "out" | "fix"; value: string }[] = [
  { id: "loop.check", kind: "in", value: "$ nakkash check launch.json" },
  { id: "loop.check.out", kind: "out", value: "OK 20" },
  { id: "loop.edit", kind: "in", value: `$ nakkash edit launch.json 'sub at="center 1100"'` },
  { id: "loop.edit.out", kind: "fix", value: `E offscreen sub 0-119f +63px; fix: sub at="center 983"` },
  { id: "loop.fix", kind: "in", value: `$ nakkash edit launch.json 'sub at="center 983"'` },
  { id: "loop.fix.out", kind: "out", value: "OK 16" },
  { id: "loop.at", kind: "in", value: "$ nakkash at launch.json 1s sub" },
  { id: "loop.at.out", kind: "out", value: "sub x=960 y=983 w=508.77 h=53.24" },
  { id: "loop.render", kind: "in", value: "$ nakkash render launch.json --out launch.mp4" },
  {
    id: "loop.render.out",
    kind: "out",
    value: "120 frames written to launch.mp4 (H.264, web, 1920x1080, 30 fps, 4 s)",
  },
];

const GUIDE = "docs/guide/first-render.md";
const MEASURE = "site/proof/engine-measure.txt";
const MEASURED = "measured 30 frames at 1920x1080 on one thread drawn in 162 ms";
const ENGINE_MEDIA = "site/proof/engine-media.txt";
const CMP_BENCH = "site/proof/compare-bench.txt";

const STATIC: Record<string, Entry> = {
  ...Object.fromEntries(LOOP.map((l) => [l.id, { value: l.value, source: PROOF }])),
  // The engine section's measurement: 30 frames of site/proof/measured.json at 1920x1080 drawn on one thread, the `render`
  // step of `--timings`, the fastest of five runs (site/proof/engine-measure.txt has every run, the median and the spread).
  // A number never pairs with frames of another scene.
  "engine.frames": { value: "30", source: MEASURE, quote: MEASURED },
  "engine.size": { value: "1920x1080", source: MEASURE, quote: MEASURED },
  "engine.draw": { value: "162 ms", source: MEASURE, quote: MEASURED },
  // Codec names with digits in them, as the guide names them.
  "codec.h264": { value: "H.264", source: GUIDE },
  "codec.av1": { value: "AV1", source: GUIDE },
  // The container H.264, HEVC and AV1 write, as the rendering design's codec table names it.
  "container.mp4": { value: ".mp4", source: "docs/design/rendering.md", quote: "`.mp4`" },
  // The Imports card's layer names with digits in them, as `nakkash inspect` reads Star.aep (the capture is in ENGINE_MEDIA).
  "layer.shape": { value: "Shape Layer 1", source: ENGINE_MEDIA, quote: 'layer 13 "Shape Layer 1" shape' },
  "layer.group": { value: "Polystar 1", source: ENGINE_MEDIA, quote: 'ADBE Vector Group "Polystar 1"' },
  "layer.path": { value: "Polystar Path 1", source: ENGINE_MEDIA, quote: 'ADBE Vector Shape - Star "Polystar Path 1"' },
  // The comparison (content/compare.ts): the benchmark's scene and medians, as site/proof/compare-bench.txt records them
  // (every run, the spread, the machine and the commands are there and in site/proof/compare-tools.md), and the Remotion
  // License's free tier as Remotion's pricing page words it (quoted, with the licence file, in site/proof/compare-tools.md).
  "cmp.bench.dur": { value: "10 s", source: CMP_BENCH, quote: "scene: 10 s at 1080p" },
  "cmp.bench.size": { value: "1080p", source: CMP_BENCH, quote: "scene: 10 s at 1080p" },
  "cmp.bench.nakkash": { value: "0.8 s", source: CMP_BENCH, quote: "nakkash median 0.8 s" },
  "cmp.bench.hyperframes": { value: "3.7 s", source: CMP_BENCH, quote: "HyperFrames median 3.7 s" },
  "cmp.bench.remotion": { value: "4.0 s", source: CMP_BENCH, quote: "Remotion median 4.0 s" },
  "cmp.mem.nakkash": { value: "195 MiB", source: "site/proof/compare-tools.md", quote: "nakkash 195 MiB, HyperFrames 2.6 GiB, Remotion 1.6 GiB" },
  "cmp.mem.hyperframes": { value: "2.6 GiB", source: "site/proof/compare-tools.md", quote: "nakkash 195 MiB, HyperFrames 2.6 GiB, Remotion 1.6 GiB" },
  "cmp.mem.remotion": { value: "1.6 GiB", source: "site/proof/compare-tools.md", quote: "nakkash 195 MiB, HyperFrames 2.6 GiB, Remotion 1.6 GiB" },
  "cmp.size.nakkash": { value: "51 MB", source: "site/proof/compare-tools.md", quote: "nakkash 51 MB" },
  "cmp.size.hyperframes": { value: "342 MB", source: "site/proof/compare-tools.md", quote: "HyperFrames 342 MB" },
  "cmp.size.remotion": { value: "882 MB", source: "site/proof/compare-tools.md", quote: "Remotion 882 MB" },
  "cmp.rm.free": { value: "Up to 3 people", source: "site/proof/compare-tools.md", quote: "For individuals and companies of up to 3 people" },
  // The star count (nav and closing call), as `scripts/github-stars.mjs` read it from GitHub's API at the start of this build.
  "github.stars": { value: String(GITHUB.stargazers_count), source: "site/proof/github.json", quote: `"stargazers_count": ${GITHUB.stargazers_count}` },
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
