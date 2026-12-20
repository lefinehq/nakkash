/**
 * The films the site shows besides the hero, read at build time from the
 * repository itself, so a new showcase appears on the site the day it
 * merges, with no change here:
 *
 * - the entries are the `## ` sections of `examples/showcase/README.md`
 *   and `examples/advanced/README.md`, in their order: each section's
 *   first image names the film (`docs/media/<dir>/<name>.gif`), its
 *   first link to a `.json` file or folder names the scene;
 * - a film plays from `docs/media/<dir>/<name>.mp4` (and `.webm`) when the
 *   repository has one, with the poster beside it (`.jpg`, `.webp` or
 *   `.png`); else from the H.264 copy in `site/public/media/made/`; else
 *   the GIF is shown as an image.
 *
 * Server-side only.
 */
import { existsSync, readFileSync } from "node:fs";
import { join, posix } from "node:path";
import { asset } from "./asset";
import { REPO_ROOT, routeOf } from "./repo";
import { site } from "../../site.config";

export type Film = {
  id: string;
  title: string;
  /** The scene as a repository path. */
  scene: string;
  sceneUrl: string;
  /** The docs page that describes it, with its anchor. */
  page: string;
  group: "showcase" | "advanced";
  poster: string;
  mp4?: string;
  webm?: string;
  w: number;
  h: number;
};

const SOURCES = [
  { readme: "examples/showcase/README.md", group: "showcase" as const },
  { readme: "examples/advanced/README.md", group: "advanced" as const },
];

const FALLBACK = "site/public/media/made";
const SHOWCASE_MEDIA = "site/public/media/showcase";

/** Width and height of a JPEG, PNG or GIF, read from its header. */
export function imageSize(path: string): [number, number] | undefined {
  const b = readFileSync(path);
  if (b[0] === 0x89 && b[1] === 0x50) return [b.readUInt32BE(16), b.readUInt32BE(20)];
  if (b[0] === 0x47 && b[1] === 0x49) return [b.readUInt16LE(6), b.readUInt16LE(8)];
  if (b[0] === 0xff && b[1] === 0xd8) {
    let i = 2;
    while (i < b.length) {
      if (b[i] !== 0xff) return undefined;
      const marker = b[i + 1];
      const len = b.readUInt16BE(i + 2);
      if (marker >= 0xc0 && marker <= 0xcf && ![0xc4, 0xc8, 0xcc].includes(marker)) {
        return [b.readUInt16BE(i + 7), b.readUInt16BE(i + 5)];
      }
      i += 2 + len;
    }
  }
  if (b.toString("ascii", 0, 4) === "RIFF" && b.toString("ascii", 8, 12) === "WEBP") {
    const chunk = b.toString("ascii", 12, 16);
    if (chunk === "VP8X") return [1 + b.readUIntLE(24, 3), 1 + b.readUIntLE(27, 3)];
    if (chunk === "VP8 ") return [b.readUInt16LE(26) & 0x3fff, b.readUInt16LE(28) & 0x3fff];
  }
  return undefined;
}

const have = (p: string) => existsSync(join(REPO_ROOT, p));
const slug = (s: string) =>
  s
    .toLowerCase()
    .replace(/[^\p{L}\p{N}\s-]/gu, "")
    .trim()
    .replace(/\s+/g, "-");

function filmFor(dir: string, name: string): Pick<Film, "poster" | "mp4" | "webm" | "w" | "h"> | undefined {
  const base = `docs/media/${dir}/${name}`;
  const at = `/media/${dir}/${name}`;
  const poster = [".jpg", ".webp", ".png"].find((e) => have(base + e));
  const size = (p: string) => imageSize(join(REPO_ROOT, p)) ?? [640, 360];
  if (have(`${base}.mp4`) && poster) {
    const [w, h] = size(base + poster);
    return { poster: at + poster, mp4: `${at}.mp4`, webm: have(`${base}.webm`) ? `${at}.webm` : undefined, w, h };
  }
  if (have(`${SHOWCASE_MEDIA}/${name}-960.mp4`) && have(`${SHOWCASE_MEDIA}/${name}.webp`)) {
    const [w, h] = size(`${SHOWCASE_MEDIA}/${name}.webp`);
    return { poster: asset(`/media/showcase/${name}.webp`), mp4: asset(`/media/showcase/${name}-960.mp4`), w, h };
  }
  if (have(`${FALLBACK}/${name}.mp4`) && have(`${FALLBACK}/${name}.jpg`)) {
    const [w, h] = size(`${FALLBACK}/${name}.jpg`);
    return { poster: asset(`/media/made/${name}.jpg`), mp4: asset(`/media/made/${name}.mp4`), w, h };
  }
  if (have(`${base}.gif`)) {
    const [w, h] = size(`${base}.gif`);
    return { poster: `${at}.gif`, w, h };
  }
  return undefined;
}

let cache: Film[] | undefined;

/** Every film the examples' READMEs show, showcase first. */
export function gallery(): Film[] {
  if (cache) return cache;
  const out: Film[] = [];
  for (const { readme, group } of SOURCES) {
    if (!have(readme)) continue;
    const dir = posix.dirname(readme);
    const text = readFileSync(join(REPO_ROOT, readme), "utf8");
    for (const section of text.split(/^## /m).slice(1)) {
      const title = section.split("\n")[0].trim();
      const img = section.match(/!\[[^\]]*\]\(([^)\s]+\/docs\/media\/([\w-]+)\/([\w.-]+)\.(?:gif|png|jpg|webp|mp4))\)/);
      if (!img) continue;
      const [, , mediaDir, name] = img;
      const link = [...section.matchAll(/\]\(([^)\s#]+)\)/g)]
        .map((m) => m[1])
        .find((t) => !/^(https?:|\.\.\/)/.test(t) && (t.endsWith(".json") || !t.includes(".")));
      const scene = link ? posix.normalize(posix.join(dir, link)).replace(/\/$/, "") : dir;
      const media = filmFor(mediaDir, name);
      if (!media) continue;
      out.push({
        id: name,
        title,
        scene,
        sceneUrl: `${site.repo}/${have(scene) && !scene.endsWith(".json") ? "tree" : "blob"}/${site.branch}/${scene}`,
        page: `${routeOf(readme)}#${slug(title)}`,
        group,
        ...media,
      });
    }
  }
  cache = out;
  return out;
}

/** The first film whose name holds one of the words, not taken yet. */
export function pick(films: Film[], words: string[], taken: Set<string>): Film | undefined {
  for (const w of words) {
    const f = films.find((x) => !taken.has(x.id) && (x.id.includes(w) || x.title.toLowerCase().includes(w)));
    if (f) {
      taken.add(f.id);
      return f;
    }
  }
  return undefined;
}

/** The first short layer line of a repository scene file, if it has one. */
export function sceneLine(scene: string): string | undefined {
  const path = join(REPO_ROOT, scene);
  if (!scene.endsWith(".json") || !existsSync(path)) return undefined;
  return readFileSync(path, "utf8")
    .split("\n")
    .map((l) => l.trim().replace(/,$/, ""))
    .find((l) => l.startsWith('{"id"') && l.length <= 96 && !/[·•]/.test(l));
}
