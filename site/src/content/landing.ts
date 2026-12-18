/**
 * The landing's chapters and the films behind them, decided at build time
 * (this module reads files; the page's fixed words are in `copy.ts`).
 */
import { existsSync, readFileSync } from "node:fs";
import { join } from "node:path";
import { films, pick, type Film } from "./films";
import { hasDigit, record } from "./numbers";
import { REPO_ROOT } from "./repo";

export type Status = "Beta" | "Coming";

type ChapterSpec = {
  id: string;
  noun: string;
  sentence: string;
  keywords: string[];
  status?: Status;
  /** Shown even without a film: its picture is drawn from the page. */
  always?: boolean;
};

const CHAPTERS: ChapterSpec[] = [
  {
    id: "loop",
    noun: "Agent loop",
    sentence: "An edit changes one value. The check answers in numbers, with the fix.",
    keywords: ["agent-loop", "loop", "agent"],
    always: true,
  },
  {
    id: "depth",
    noun: "Depth",
    sentence: "A camera moves through layers placed in depth, with true motion blur.",
    keywords: ["depth", "camera"],
  },
  {
    id: "effects",
    noun: "Effects",
    sentence: "Effects stack on any layer and composite in float precision.",
    keywords: ["effect", "fx"],
  },
  {
    id: "repeat",
    noun: "Repeaters",
    sentence: "One layer repeats into thousands of marks, each moving on its own.",
    keywords: ["repeat", "field", "tiles", "instance"],
  },
  {
    id: "vector",
    noun: "Vector",
    sentence: "AI, PDF and EPS artwork draws as vectors, sharp at any size.",
    keywords: ["vector"],
  },
  {
    id: "data",
    noun: "Data",
    sentence: "Charts are plain shapes in the scene, so new data is an edit.",
    keywords: ["data", "chart"],
  },
  {
    id: "variants",
    noun: "Variants",
    sentence: "One master becomes many versions: new copy, sizes and cuts.",
    keywords: ["variant"],
  },
  {
    id: "import",
    noun: "Import",
    sentence: "Desktop projects and templates come in as scenes your agent can edit.",
    keywords: ["import", "aep", "mogrt"],
    status: "Beta",
  },
];

/** A film as the page shows it, with its scene line in the ledger. */
export type Shown = Film & { lineId?: string; sceneId?: string; sceneUrl?: string };

const REPO_URL = "https://github.com/lefinehq/nakkash/blob/development/";

/** The first short layer line of a repository scene file, if it has one. */
function sceneLine(scene: string): string | undefined {
  const path = join(REPO_ROOT, scene);
  if (!scene.endsWith(".json") || !existsSync(path)) return undefined;
  return readFileSync(path, "utf8")
    .split("\n")
    .map((l) => l.trim().replace(/,$/, ""))
    .find((l) => l.startsWith('{"id"') && l.length <= 110);
}

function shown(f: Film): Shown {
  let line = f.line;
  let source = f.source;
  if (!line) {
    line = sceneLine(f.scene);
    source = f.scene;
  }
  // No dots on the page (site/DESIGN.md): a line holding "·" or "•" is
  // left out rather than shown.
  if (line && /[·•]/.test(line)) line = undefined;
  const inRepo = f.scene && existsSync(join(REPO_ROOT, f.scene)) && !f.scene.startsWith("reports/");
  const out: Shown = { ...f, line, sceneUrl: inRepo ? REPO_URL + f.scene : undefined };
  if (line && hasDigit(line)) {
    // A shortened line ends with "…"; the source holds the rest.
    const quote = line.endsWith("…") ? line.slice(0, -1) : undefined;
    out.lineId = record(`film.${f.id}.line`, { value: line, source, quote });
  }
  if (f.scene && hasDigit(f.scene)) {
    out.sceneId = record(`film.${f.id}.scene`, { value: f.scene, source: f.source });
  }
  return out;
}

export type Chapter = ChapterSpec & { film?: Shown };

export type Landing = {
  heroFilm?: Shown;
  chapters: Chapter[];
  made: Shown[];
  manifest: string | null;
};

/** Everything the landing shows, decided once per build. */
export function landing(): Landing {
  const { films: all, manifest } = films();
  const taken = new Set<string>();
  const fromManifest = all.filter((f) => !f.id.startsWith("made-"));
  const heroRaw =
    pick(fromManifest, ["hero", "reel", "sizzle", "showreel"], taken) ?? fromManifest[0] ?? all[0];
  if (heroRaw) taken.add(heroRaw.id);
  const chapters: Chapter[] = [];
  for (const spec of CHAPTERS) {
    const f = spec.keywords.length ? pick(all, spec.keywords, taken) : undefined;
    if (!f && !spec.always) continue;
    if (f) taken.add(f.id);
    chapters.push({ ...spec, film: f && shown(f) });
  }
  const madeFilms = all.filter((f) => f.id.startsWith("made-") && !taken.has(f.id)).map(shown);
  return { heroFilm: heroRaw && shown(heroRaw), chapters, made: madeFilms, manifest };
}
