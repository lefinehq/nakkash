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
};

const PROOF = "site/proof/agent-loop.txt";

/**
 * The agent loop, as `site/scripts/capture-proof.sh` captured it from the
 * binary. The ids keep the order the page shows them in.
 */
export const LOOP: { id: string; kind: "in" | "out" | "fix"; value: string }[] = [
  { id: "loop.check", kind: "in", value: "$ nakkash check launch.json" },
  { id: "loop.check.out", kind: "out", value: "OK 12" },
  { id: "loop.edit", kind: "in", value: `$ nakkash edit launch.json 'card at="center 1300"'` },
  { id: "loop.edit.out", kind: "fix", value: `E offscreen card 16-149f +472px; fix: card at="center 774"` },
  { id: "loop.fix", kind: "in", value: `$ nakkash edit launch.json 'card at="center 774"'` },
  { id: "loop.fix.out", kind: "out", value: "OK 10" },
  { id: "loop.at", kind: "in", value: "$ nakkash at launch.json 1s card" },
  { id: "loop.at.out", kind: "out", value: "card x=960 y=774 w=300 h=400" },
  { id: "loop.render", kind: "in", value: "$ nakkash render launch.json --out launch.mp4" },
  {
    id: "loop.render.out",
    kind: "out",
    value: "150 frames written to launch.mp4 (H.264, web, 1920x1080, 30 fps, 5 s)",
  },
];

const STATIC: Record<string, Entry> = Object.fromEntries(
  LOOP.map((l) => [l.id, { value: l.value, source: PROOF }]),
);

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
