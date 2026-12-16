/**
 * Everything the landing shows, decided once per build: the hero session,
 * the chapters with the films the examples' READMEs name (`media.ts`),
 * and the films made with nakkash. Every numeral it shows is put in the
 * numbers ledger here or in `hero.ts`.
 */
import { chapters, spec, type ChapterSpec } from "./copy";
import { hero, type Hero } from "./hero";
import { gallery, pick, sceneLine, type Film } from "./media";
import { hasDigit, record } from "./numbers";

export type Shown = Film & { line?: string; lineId?: string; sceneId?: string };
export type Chapter = ChapterSpec & { film?: Shown };
export type Landing = {
  hero: Hero;
  chapters: Chapter[];
  made: Shown[];
  spec: { label: string; items: { text: string; n?: string }[]; tag?: string }[];
};

function shown(f: Film): Shown {
  const out: Shown = { ...f };
  const line = sceneLine(f.scene);
  if (line) {
    out.line = line;
    if (hasDigit(line)) out.lineId = record(`film.${f.id}.line`, { value: line, source: f.scene });
  }
  if (hasDigit(f.scene)) out.sceneId = record(`film.${f.id}.scene`, { value: f.scene, source: "examples/README.md", quote: f.scene.split("/").pop() });
  return out;
}

let cache: Landing | undefined;

export function landing(): Landing {
  if (cache) return cache;
  const films = gallery();
  const taken = new Set<string>();
  const list: Chapter[] = [];
  for (const c of chapters) {
    if (c.loop) {
      list.push(c);
      continue;
    }
    const f = pick(films, c.films ?? [], taken);
    // A chapter without a film of its own is left out, not faked.
    if (f) list.push({ ...c, film: shown(f) });
  }
  cache = {
    hero: hero(),
    chapters: list,
    made: films.slice(0, 8).map(shown),
    spec: spec.map((row) => ({
      ...row,
      items: row.items.map((text) => ({
        text,
        n: hasDigit(text) ? record(`spec.${text}`, { value: text, source: "README.md" }) : undefined,
      })),
    })),
  };
  return cache;
}
