/**
 * The films the landing shows, read at build time. Three sources, the
 * first one present wins for each film:
 *
 * 1. `site/public/media/films/manifest.json`, the films rendered for the
 *    site (served at `/media/films/`);
 * 2. `site/.films-tmp/manifest.json`, an interim, uncommitted set cut from
 *    earlier renders (served at `/media/tmp/` by `vite-repo-media.ts`),
 *    used only while the first is missing;
 * 3. the committed catalogue of repository examples (`made.ts`), so the
 *    page still has a picture for every chapter on a clean checkout.
 *
 * Swapping in a new manifest needs no code change: chapters pick their
 * film by id keywords (`landing.ts`).
 */
import { existsSync, readFileSync } from "node:fs";
import { dirname, join, posix } from "node:path";
import { REPO_ROOT } from "./repo";
import { made } from "./made";

export type Film = {
  id: string;
  /** Site paths, `webm` preferred when both exist. */
  webm?: string;
  mp4?: string;
  poster: string;
  w: number;
  h: number;
  seconds?: number;
  /** The scene file, as a repository path when it is one. */
  scene: string;
  /** One real line from the scene file, shown in mono. */
  line?: string;
  /** Where the film came from: its manifest's repository path. */
  source: string;
  title?: string;
};

export const MANIFESTS = [
  { file: "site/public/media/films/manifest.json", at: "/media/films/" },
  { file: "site/.films-tmp/manifest.json", at: "/media/tmp/" },
];

type Raw = Record<string, unknown>;

function str(v: unknown): string | undefined {
  return typeof v === "string" && v ? v : undefined;
}

function num(v: unknown): number | undefined {
  return typeof v === "number" && Number.isFinite(v) ? v : undefined;
}

/** One manifest entry, whichever of the shapes the manifest uses. */
function normalise(raw: Raw, at: string, source: string): Film | null {
  const id = str(raw.id);
  if (!id) return null;
  const file = raw.file;
  const files: string[] = [];
  if (typeof file === "string") files.push(file);
  else if (file && typeof file === "object") {
    for (const v of Object.values(file as Raw)) if (typeof v === "string") files.push(v);
  }
  for (const k of ["webm", "mp4", "src"]) {
    const v = str(raw[k]);
    if (v) files.push(v);
  }
  const url = (p: string) => (p.startsWith("/") || /^https?:/.test(p) ? p : posix.join(at, p));
  const webm = files.find((f) => f.endsWith(".webm"));
  const mp4 = files.find((f) => f.endsWith(".mp4"));
  const poster = str(raw.poster);
  const w = num(raw.w) ?? num(raw.width);
  const h = num(raw.h) ?? num(raw.height);
  if ((!webm && !mp4) || !poster || !w || !h) return null;
  return {
    id,
    webm: webm && url(webm),
    mp4: mp4 && url(mp4),
    poster: url(poster),
    w,
    h,
    seconds: num(raw.seconds),
    scene: str(raw.scene) ?? str(raw.scenePath) ?? "",
    line: str(raw.line),
    source,
    title: str(raw.title),
  };
}

function readManifest(file: string, at: string): Film[] {
  const path = join(REPO_ROOT, file);
  if (!existsSync(path)) return [];
  const json = JSON.parse(readFileSync(path, "utf8"));
  const list: Raw[] = Array.isArray(json) ? json : (json.films ?? json.items ?? []);
  // Files must exist next to the manifest, or the film is left out.
  const dir = dirname(path);
  return list
    .map((r) => normalise(r, at, file))
    .filter((f): f is Film => {
      if (!f) return false;
      const local = [f.webm, f.mp4, f.poster].filter((p) => p?.startsWith(at));
      return local.every((p) => existsSync(join(dir, p!.slice(at.length))));
    });
}

let cache: { films: Film[]; manifest: string | null } | null = null;

/** The films of the first manifest that exists, then the catalogue. */
export function films(): { films: Film[]; manifest: string | null } {
  if (cache) return cache;
  for (const m of MANIFESTS) {
    const list = readManifest(m.file, m.at);
    if (list.length) return (cache = { films: [...list, ...made()], manifest: m.file });
  }
  return (cache = { films: made(), manifest: null });
}

/** The first film whose id contains one of the keywords, in keyword order. */
export function pick(list: Film[], keywords: string[], taken: Set<string>): Film | undefined {
  for (const k of keywords) {
    const f = list.find((x) => !taken.has(x.id) && x.id.toLowerCase().includes(k));
    if (f) return f;
  }
  return undefined;
}
