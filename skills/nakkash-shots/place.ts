/**
 * Puts a ready shot into a film as one composition.
 *
 *   node place.ts film.json crane-rise --at 180f --set title="Friday's bake" -o film.json
 *
 *   --at TIME          where it starts: a frame, 3s, or a label of the film (0 without it)
 *   --as NAME          its name in the film (the shot's own without it); needed to use one twice
 *   --set SLOT=VALUE   a word or a colour of the shot, as `nakkash slots` lists them; repeatable
 *   -o FILE            the film to write (the one that was read, without it)
 *
 * In a film.ts: `const film = scene.toJSON(); placeShot(film, "crane-rise", { at: "open" });`
 */
import { existsSync, readFileSync, realpathSync } from "node:fs";
import { basename, dirname, join } from "node:path";
import { fileURLToPath, pathToFileURL } from "node:url";
import { type SceneDoc, checkScene, toFrames, writeSceneFile } from "@nakkash/sdk";

type Json = null | boolean | number | string | Json[] | { [key: string]: Json };
type Slots = Record<string, unknown>;
type Comp = Record<string, unknown> & { slots?: Slots };

export interface PlaceOptions {
  at?: string | number;
  as?: string;
  set?: Record<string, string>;
}

const here = dirname(fileURLToPath(import.meta.url));

/** The scene of a shot, by its name or the path of its file. */
export function readShot(shot: string): SceneDoc {
  const path = shot.endsWith(".json") ? shot : join(here, "shots", `${shot}.json`);
  if (!existsSync(path)) throw new Error(`no shot at ${path}`);
  return JSON.parse(readFileSync(path, "utf8")) as SceneDoc;
}

/**
 * `value` with the shot's own names led by `prefix`: `$title` for a slot of
 * the shot, unless the composition it is in has a slot of that name, and the
 * composition a layer draws. The keys of `overrides` name slots of that
 * composition and stay.
 */
function renamed(value: Json, prefix: string, slots: Set<string>, comps: Set<string>): Json {
  if (typeof value === "string") {
    return value.replace(/\$([A-Za-z][\w-]*)/g, (all, name: string) => (slots.has(name) ? `$${prefix}-${name}` : all));
  }
  if (Array.isArray(value)) return value.map((item) => renamed(item, prefix, slots, comps));
  if (value === null || typeof value !== "object") return value;
  const entries = Object.entries(value).map(([key, item]): [string, Json] =>
    key === "comp" && typeof item === "string" && comps.has(item)
      ? [key, `${prefix}-${item}`]
      : [key, renamed(item, prefix, slots, comps)],
  );
  return Object.fromEntries(entries);
}

/** A slot with its value replaced, in the form it was written in. */
function filled(slot: unknown, value: string): unknown {
  if (slot === null || typeof slot !== "object") return value;
  const key = ["text", "color", "image", "video"].find((kind) => kind in slot);
  if (!key) throw new Error("this slot takes no word or colour; change it in the film");
  return { ...slot, [key]: value };
}

/** A size as `1920x1080`; `1080p` is a name for that. */
const inPixels = (size: unknown): string => (size === "1080p" ? "1920x1080" : String(size));

/** Adds a shot to `film`, on top of what is there, and returns the film. */
export function placeShot(film: SceneDoc, shot: string | SceneDoc, options: PlaceOptions = {}): SceneDoc {
  const { nakkash: _, slots = {}, comps = {}, ...scene } = (typeof shot === "string" ? readShot(shot) : shot) as Comp &
    SceneDoc & { comps?: Record<string, Comp> };
  const name = options.as ?? (typeof shot === "string" ? basename(shot, ".json") : "shot");
  const all = (film.comps ??= {}) as Record<string, unknown>;
  if (name in all || film.layers.some((layer) => layer.id === name)) {
    throw new Error(`the film already has "${name}"; give this one a name with --as`);
  }
  if (inPixels(scene.size) !== inPixels(film.size)) {
    process.stderr.write(`note: ${name} is ${scene.size} and the film ${film.size}; it is centred at its own size\n`);
  }

  const fps = scene.fps ?? 30;
  const own = new Set(Object.keys(comps));
  const move = (comp: Comp): unknown => {
    const inner = Object.keys(comp.slots ?? {});
    const outer = new Set(Object.keys(slots).filter((slot) => !inner.includes(slot)));
    const { slots: kept, ...rest } = comp;
    // A shot is timed in its own frames, whatever the film's are.
    return { fps, ...(renamed(rest as Json, name, outer, own) as object), ...(kept ? { slots: kept } : {}) };
  };
  all[name] = move(scene as Comp);
  for (const [id, comp] of Object.entries(comps)) all[`${name}-${id}`] = move(comp);

  const given = { ...options.set };
  const target = (film.slots ??= {}) as Slots;
  for (const [slot, value] of Object.entries(slots as Slots)) {
    target[`${name}-${slot}`] = slot in given ? filled(value, given[slot]!) : value;
    delete given[slot];
  }
  const unknown = Object.keys(given);
  if (unknown.length) {
    throw new Error(`${name} has no slot "${unknown[0]}"; it has ${Object.keys(slots).join(", ") || "none"}`);
  }

  const labels = (film.labels ?? {}) as Record<string, string | number>;
  const at = options.at ?? 0;
  const start = Math.round(toFrames(labels[at] ?? at, film.fps ?? 30));
  const length = Math.round((toFrames(scene.dur ?? "3s", fps) / fps) * (film.fps ?? 30));
  film.layers.push({
    id: name,
    comp: name,
    at: "center center",
    offset: `${start}f`,
    span: `${start}f-${start + length}f`,
  });
  return film;
}

function main(argv: string[]): number {
  const names: string[] = [];
  const options: PlaceOptions = { set: {} };
  let out: string | undefined;
  for (let i = 0; i < argv.length; i++) {
    const arg = argv[i]!;
    if (!arg.startsWith("-")) {
      names.push(arg);
      continue;
    }
    const value = argv[++i];
    if (value === undefined) throw new Error(`missing value for ${arg}`);
    if (arg === "--at") options.at = /^\d+$/.test(value) ? Number(value) : value;
    else if (arg === "--as") options.as = value;
    else if (arg === "-o" || arg === "--out") out = value;
    else if (arg === "--set" && value.includes("=")) {
      const cut = value.indexOf("=");
      options.set![value.slice(0, cut)] = value.slice(cut + 1);
    } else throw new Error(`cannot read ${arg} ${value}`);
  }
  const [path, shot] = names;
  if (!path || !shot || names.length > 2) {
    process.stderr.write("usage: node place.ts film.json SHOT [--at TIME] [--as NAME] [--set SLOT=VALUE] [-o FILE]\n");
    return 2;
  }
  const film = placeShot(JSON.parse(readFileSync(path, "utf8")) as SceneDoc, shot, options);
  const written = writeSceneFile(film, out ?? path, true);
  const check = checkScene(written, { json: false });
  process.stdout.write(check.stdout + check.stderr);
  return check.exitCode;
}

// A skill is often installed as a link, so the paths are compared as the files they lead to.
if (process.argv[1] && import.meta.url === pathToFileURL(realpathSync(process.argv[1])).href) {
  try {
    process.exit(main(process.argv.slice(2)));
  } catch (error) {
    process.stderr.write(`place.ts: ${(error as Error).message}\n`);
    process.exit(2);
  }
}
