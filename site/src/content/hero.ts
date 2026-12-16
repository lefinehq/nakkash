/**
 * The hero: an agent's real nakkash session on one scene (`rich.json`, a
 * lit tile field with a camera push), read at build time from
 * `site/proof/hero-session.json`, which records every command line as
 * typed, its stdout verbatim, its exit code and its wall time.
 *
 * The page shows the commands and their output as recorded, with two
 * display changes only: runs of three or more spaces are shown as two,
 * and a summary line holding "·" is left out (the site has no dots). The
 * agent's notes are the reasons it gave for its choices in that session.
 * Every shown line with a digit is a numbers-ledger entry that cites the
 * proof file (`numbers.ts`), so a line cannot be typed into the page.
 *
 * Server-side only.
 */
import { readFileSync } from "node:fs";
import { join } from "node:path";
import { REPO_ROOT } from "./repo";
import { hasDigit, record } from "./numbers";

export const HERO_PROOF = "site/proof/hero-session.json";

type Rec = { cmd: string; out: string[]; exit: number; ms: number };
type Proof = {
  session: ({ note: string; key: string } | (Rec & { key: string }))[];
  variants: { id: string; recipe: string; size: string; image: string }[];
  pick: string;
};

export type Line = { cls: "o" | "e" | "n" | "t"; text: string; n?: string };
export type Step = {
  kind: "note" | "cmd";
  key: string;
  text: string;
  /** Ledger id of the command or note text, when it holds a digit. */
  n?: string;
  out: Line[];
  hold: number;
};
export type Hero = {
  steps: Step[];
  /** The step the loop opens on (a rendered state) and the still frame. */
  start: string;
  variants: { id: string; label: string; image: string; w: number; h: number }[];
  pick: string;
  /** Where the card sits on the 1920x1080 frame, measured on the renders. */
  geo: { off: number[]; suggested: number[]; kept: number[] };
  frames: { broken: string; fixed: string; render: string[] };
};

const HOLD: Record<string, number> = {
  check1: 2.6,
  note: 1.6,
  edit: 1.4,
  check2: 1.6,
  render: 6.6,
  vary: 3.4,
  pick: 4.8,
};

const tidy = (s: string) => s.replace(/ {3,}/g, "  ");

function ledger(id: string, shown: string, original: string): string | undefined {
  if (!hasDigit(shown)) return undefined;
  return record(id, {
    value: shown,
    source: HERO_PROOF,
    quote: shown === original ? undefined : original,
  });
}

export function hero(): Hero {
  const proof = JSON.parse(readFileSync(join(REPO_ROOT, HERO_PROOF), "utf8")) as Proof;
  const steps: Step[] = proof.session.map((s, i) => {
    if ("note" in s) {
      return { kind: "note", key: s.key, text: s.note, n: ledger(`hero.${i}`, s.note, s.note), out: [], hold: HOLD[s.key] ?? 1.6 };
    }
    const out: Line[] = s.out
      .filter((l) => !/[·•]/.test(l))
      .map((l, j) => {
        const text = tidy(l);
        const cls = l.startsWith("E ") ? "e" : /^OK\b|check OK/.test(l) || / written to /.test(l) ? "o" : "n";
        return { cls, text, n: ledger(`hero.${i}.${j}`, text, l) };
      });
    // The one speed number: an edit's recorded wall time.
    if (s.key === "edit") {
      const t = `${s.ms} ms`;
      out.push({ cls: "t", text: t, n: record(`hero.${i}.ms`, { value: t, source: HERO_PROOF, quote: `"ms": ${s.ms}` }) });
    }
    return { kind: "cmd", key: s.key, text: s.cmd, n: ledger(`hero.${i}`, s.cmd, s.cmd), out, hold: HOLD[s.key] ?? 1.6 };
  });
  const size = (s: string) => s.split("x").map(Number) as [number, number];
  return {
    steps,
    start: "render",
    variants: proof.variants.map((v) => {
      const [w, h] = size(v.size);
      return { id: v.id, label: `${v.id}  ${tidy(v.recipe)}`, image: v.image, w, h };
    }),
    pick: proof.pick,
    geo: { off: [801, 1000, 442, 564], suggested: [801, 468, 442, 564], kept: [802, 150, 442, 564] },
    frames: {
      broken: "/media/hero/rich-broken-060.jpg",
      fixed: "/media/hero/rich-060.jpg",
      render: ["000", "030", "060", "090", "120", "149"].map((f) => `/media/hero/rich-${f}.jpg`),
    },
  };
}
