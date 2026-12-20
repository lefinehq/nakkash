/**
 * The comparison on the home page (`#compare`, components/site/compare.tsx): nakkash next to HyperFrames and Remotion,
 * the two tools an agent is most often handed to make a video from code. Every cell is sourced in
 * `site/proof/compare-tools.md` (the docs, repositories and licence files read on 2026-12-20, at the versions named
 * there); the render times are the benchmark in `site/proof/compare-bench.txt`. Other tools are named only in a factual,
 * reproducible comparison (D18); the column heads are the three tools' logos, the others' as published.
 *
 * A cell is a word or two, or a mark: `yes` and `no` are drawn as a tick and a cross and read as "Yes" and "No" by a
 * screen reader. A cell or label with a digit in it names its ledger entry (`content/numbers.ts`), as every numeral on
 * the landing does.
 */

export type Mark = "yes" | "no";
/** A cell: a mark or words; `n` is a ledger id. */
export type Cell = { mark?: Mark; text?: string; n?: string };
/** A row label: plain words, or parts of which some are ledger entries, optionally a link to its method. */
export type Label = { parts: { text: string; n?: string }[]; href?: string };

export const TOOLS = [
  { id: "nakkash", name: "nakkash" },
  { id: "hyperframes", name: "HyperFrames" },
  { id: "remotion", name: "Remotion" },
] as const;

const w = (text: string): Label => ({ parts: [{ text }] });
const Y: Cell = { mark: "yes" };
const N: Cell = { mark: "no" };
const t = (text: string, n?: string): Cell => ({ text, n });

/** The benchmark's method and every run, on the repository (the page links its row there). */
export const METHOD = "https://github.com/lefinehq/nakkash/blob/development/site/proof/compare-tools.md#benchmark";
/** What the install sizes count (Node, and FFmpeg for HyperFrames, are not counted), on the repository. */
export const SIZES = "https://github.com/lefinehq/nakkash/blob/development/site/proof/compare-tools.md#measuring-install-size";

export const ROWS: { id: string; label: Label; cells: [Cell, Cell, Cell] }[] = [
  // what an agent writes: a JSON scene; an HTML page (CSS, JS, GSAP or another seekable runtime); React components
  { id: "write", label: w("You write"), cells: [t("JSON"), t("HTML"), t("React")] },
  // what draws the frames: nakkash's own renderer, in Rust, on the CPU; both others capture each frame in headless Chrome
  { id: "draw", label: w("Renders in"), cells: [t("Rust"), t("Chrome"), t("Chrome")] },
  // what must be on the machine before the first render (both browser tools download their Chrome themselves)
  { id: "install", label: w("To install"), cells: [t("One binary"), t("Node, FFmpeg"), t("Node")] },
  // what the install weighs on disk, as measured (site/proof/compare-tools.md, "Measuring install size"): the nakkash binary; the
  // HyperFrames CLI with the Chrome it downloads; the Remotion project's node_modules with its Chrome. Node, and FFmpeg for
  // HyperFrames, are not counted
  {
    id: "size",
    label: { parts: [{ text: "Install size" }], href: SIZES },
    cells: [t("51 MB", "cmp.size.nakkash"), t("342 MB", "cmp.size.hyperframes"), t("882 MB", "cmp.size.remotion")],
  },
  // a check of the video itself before rendering, with fixes: `nakkash check`, `hyperframes lint` and `check`; Remotion's
  // template lints the code (ESLint, TypeScript), which does not look at the frames
  { id: "check", label: w("Pre-render check"), cells: [Y, Y, t("Code lint")] },
  // a visual editor: HyperFrames Studio and Remotion Studio; nakkash has none yet (planned, docs/design/scope.md)
  { id: "editor", label: w("Visual editor"), cells: [N, Y, Y] },
  // commercial use by a company: MIT or Apache-2.0; Apache-2.0; the Remotion License's free tier ends above three people
  { id: "licence", label: w("Free for companies"), cells: [Y, Y, t("Up to 3 people", "cmp.rm.free")] },
  // the measured row: the same 10 s 1080p30 scene rendered to H.264, the median of five runs
  {
    id: "bench",
    label: { parts: [{ text: "Renders " }, { text: "10 s", n: "cmp.bench.dur" }, { text: " at " }, { text: "1080p", n: "cmp.bench.size" }], href: METHOD },
    cells: [t("0.8 s", "cmp.bench.nakkash"), t("3.7 s", "cmp.bench.hyperframes"), t("4.0 s", "cmp.bench.remotion")],
  },
];
