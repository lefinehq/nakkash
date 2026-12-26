/**
 * Sound for a nakkash film: makes each cue, lays its loudest moment on its
 * frame, sets it against the music, and brings the mix to web loudness.
 *
 *   node sound.ts --setup                                      fetch earshot once
 *   node sound.ts film.json cues.json -o final.mp4             make, lay, check, level, render
 *   node sound.ts film.json cues.json --write film-sound.json  only the scene with its sounds
 *
 *   --to LUFS   the loudness to aim at (-14 without it)
 *
 * cues.json is a list. A bed (music, a room) has `until`; a hit has not.
 *
 *   at       the frame it lands on: 90, "2.4s", a label, "close+4f", "close-0.2s"
 *   want     what to make, in words; or `sound`, a design from `earshot sounds`;
 *            or `file`, a recording of yours
 *   over     a hit's level in dB over what plays around it (12 without it)
 *   volume   a fixed level instead, 0 to 4; a bed's is 0.5 without it
 *   until    where a bed ends, with a fade
 *   stops    times at which a bed comes back after 0.3 s of silence
 *   from     "start" to begin at `at` instead of being loudest there
 *   seed     another take of the same sound
 *   seconds  how long the sound should be
 *
 * In a film.ts: `const film = scene.toJSON(); laySounds(film, cues); process.exit(runCli(film));`
 */
import { randomUUID } from "node:crypto";
import { existsSync, readFileSync, realpathSync, rmSync } from "node:fs";
import { dirname, join, relative, resolve } from "node:path";
import { pathToFileURL } from "node:url";
import { type SceneDoc, checkScene, renderScene, toFrames, writeSceneFile } from "@nakkash/sdk";
import { type Wanted, make, setUp } from "./earshot.ts";
import { type Sound, RATE, loudness, mastered, peak, readWav, writeWav } from "./master.ts";

export interface Cue {
  at?: number | string;
  want?: string;
  sound?: string;
  file?: string;
  over?: number;
  volume?: number;
  until?: number | string;
  stops?: (number | string)[];
  from?: "start" | "peak";
  seed?: number;
  seconds?: number;
}

const FIELDS = ["at", "want", "sound", "file", "over", "volume", "until", "stops", "from", "seed", "seconds"];

/** Layers this script laid before start with this, and are laid anew. */
const OURS = "sound-";
/** Measures a second of an envelope. */
const STEPS = 500;
/**
 * How far a hit stands over its surroundings. In 35 motion films with sound,
 * ticks and the hit after a stop stood about 8 dB over the music, pops 13 to
 * 15 and title hits 18, the loudest 50 ms against the median of the 1.5 s
 * around: earshot's docs/motion-sfx-study.md.
 */
const OVER = 12;
const BEAT = 0.05;
const AROUND = 1.5;
/** How long a bed is silent before it comes back. The same study: 0.15 to 0.5 s. */
const STOP = 0.3;
/** The most gain nakkash gives a sound. */
const MOST = 4;

/** A time of a cue as a frame of the film. */
export function frameOf(time: number | string, film: SceneDoc): number {
  const fps = film.fps ?? 30;
  if (typeof time === "number") return time;
  const labels = (film.labels ?? {}) as Record<string, number | string>;
  const [, name, sign, shift] = /^\s*([A-Za-z][\w-]*?)?\s*(?:([+-]?)\s*(\d[\d.]*(?:f|s|ms)?))?\s*$/.exec(time) ?? [];
  if (!name && !shift) throw new Error(`cannot read the time "${time}"`);
  if (name && !(name in labels)) {
    throw new Error(`no label "${name}"; the film has ${Object.keys(labels).join(", ") || "none"}`);
  }
  const start = name ? frameOf(labels[name]!, film) : 0;
  const by = !shift ? 0 : /[a-z]$/.test(shift) ? toFrames(shift, fps) : Number(shift);
  return start + (sign === "-" ? -by : by);
}

/** The sound of `film` as nakkash mixes it. */
function mix(film: SceneDoc, folder: string): Sound {
  const path = resolve(folder, `.nakkash-mix-${randomUUID()}.wav`);
  try {
    const done = renderScene(film, { out: path, cwd: folder });
    if (!done.ok) throw new Error(done.stderr.trim().split("\n")[0]);
    return readWav(path);
  } finally {
    rmSync(path, { force: true });
  }
}

/** The first `seconds` of a sound file, in any format nakkash plays. */
function heard(audio: string, seconds: number, folder: string): Sound {
  const layers = [{ id: "sound", audio }];
  const sound = mix({ nakkash: 1, size: "16x16", fps: 60, dur: `${seconds}s`, layers } as SceneDoc, folder);
  if (!sound.some((channel) => channel.some(Boolean))) throw new Error(`${audio} holds no sound`);
  return sound;
}

/** The loudest sample of each step of a sound, from its start. */
function envelope(sound: Sound): number[] {
  const step = RATE / STEPS;
  const loudest: number[] = new Array(Math.ceil(sound[0]!.length / step)).fill(0);
  for (const channel of sound) {
    channel.forEach((v, i) => {
      const at = Math.floor(i / step);
      loudest[at] = Math.max(loudest[at]!, Math.abs(v));
    });
  }
  return loudest;
}

/** The level of each 50 ms of a sound between two times, a step of 10 ms apart. */
function levels(sound: Sound, from: number, to: number): number[] {
  const [size, hop] = [BEAT * RATE, 0.01 * RATE];
  const found: number[] = [];
  const end = Math.min(sound[0]!.length, to * RATE);
  for (let at = Math.max(0, Math.floor(from * RATE)); at + size <= end; at += hop) {
    let sum = 0;
    for (const channel of sound) for (let i = at; i < at + size; i++) sum += channel[i]! ** 2;
    found.push(Math.sqrt(sum / (size * sound.length)));
  }
  return found;
}

const median = (values: number[]): number => values.sort((a, b) => a - b)[Math.floor(values.length / 2)] ?? 0;

function checked(cue: Cue, number: number): void {
  const unknown = Object.keys(cue).find((key) => !FIELDS.includes(key));
  if (unknown) throw new Error(`cue ${number} has \`${unknown}\`; a cue takes ${FIELDS.join(", ")}`);
  const sources = [cue.want, cue.sound, cue.file].filter(Boolean).length;
  if (sources === 0) throw new Error(`cue ${number} has no \`want\`, \`sound\` or \`file\``);
  if (cue.file && sources > 1) throw new Error(`cue ${number} has a \`file\` and something to make; keep one`);
  if (cue.file && !existsSync(cue.file)) throw new Error(`cue ${number}: no file at ${cue.file}`);
  if (cue.stops && cue.until === undefined) throw new Error(`cue ${number} has \`stops\` and no \`until\`; only a bed stops`);
  if (cue.over !== undefined && (cue.until !== undefined || cue.volume !== undefined)) {
    throw new Error(`cue ${number}: \`over\` sets a hit's level by itself; leave out \`until\` and \`volume\``);
  }
}

/** The files of the cues' sounds; those that are not there yet are made, all in one run. */
function files(cues: Cue[], folder: string): string[] {
  const wanted = new Map<string, Wanted>();
  const paths = cues.map((cue) => {
    if (cue.file) return cue.file;
    const words = [cue.want, cue.sound].filter(Boolean).join(" ").toLowerCase();
    const slug = words.replace(/[^a-z0-9]+/g, "-").replace(/^-|-$/g, "").slice(0, 60);
    const name = [slug, cue.seed ?? 1, ...(cue.seconds ? [`${cue.seconds}s`] : [])].join("-");
    const path = join(folder, "sounds", `${name}.wav`);
    if (!existsSync(path)) {
      const { want, sound, seconds } = cue;
      wanted.set(name, { name, want, sound, seed: cue.seed ?? 1, dur: seconds });
    }
    return path;
  });
  make([...wanted.values()], join(folder, "sounds"));
  return paths;
}

/** A bed's volume in its own time: in, down to nothing before each stop, out. */
function bedKeys(volume: number, length: number, stops: number[], fps: number): [number, number][] {
  const fade = Math.round(Math.min(0.8 * fps, length / 4));
  const gap = Math.max(2, Math.round(STOP * fps));
  const keys: [number, number][] = [[0, 0], [Math.max(1, Math.round(fade / 4)), volume]];
  for (const stop of [...stops].sort((a, b) => a - b)) {
    if (stop - gap <= keys.at(-1)![0] || stop >= length - fade) {
      throw new Error("a stop falls in a bed's fade, outside the bed or on another stop");
    }
    keys.push([stop - gap, volume], [stop - gap + 1, 0], [stop - 1, 0], [stop, volume]);
  }
  keys.push([length - fade, volume], [length, 0]);
  return keys;
}

/**
 * Adds a sound layer for each cue to `film`, in place of those laid before.
 * `folder` is where the scene file is or will be: paths are written from
 * there, and new sounds go to its `sounds/`.
 */
export function laySounds(film: SceneDoc, cues: Cue[], folder = "."): SceneDoc {
  const fps = film.fps ?? 30;
  cues.forEach((cue, i) => checked(cue, i + 1));
  const made = files(cues, folder).map((path) => relative(resolve(folder), resolve(path)).replaceAll("\\", "/"));
  const id = (i: number): string => `${OURS}${String(i + 1).padStart(2, "0")}`;
  film.layers = film.layers.filter((layer) => !layer.id.startsWith(OURS));

  cues.forEach((cue, i) => {
    if (cue.until === undefined) return;
    const at = Math.round(frameOf(cue.at ?? 0, film));
    const length = Math.round(frameOf(cue.until, film)) - at;
    if (length < 8) throw new Error(`cue ${i + 1} ends before it starts, or right after`);
    const steps = envelope(heard(made[i]!, length / fps, folder));
    const short = (steps.length - 1 - steps.findLastIndex((step) => step > 0)) / STEPS;
    if (short > 0.05) {
      process.stderr.write(`note: cue ${i + 1} runs out ${short.toFixed(1)} s before its \`until\`; ask for more \`seconds\`\n`);
    }
    const stops = (cue.stops ?? []).map((stop) => Math.round(frameOf(stop, film)) - at);
    const volume = bedKeys(cue.volume ?? 0.5, length, stops, fps);
    film.layers.push({ id: id(i), audio: made[i], offset: `${at}f`, anim: { volume } });
  });

  // The beds and the film's own sound, which the hits are set against.
  const around = mix(film, folder);
  cues.forEach((cue, i) => {
    if (cue.until !== undefined) return;
    const sound = heard(made[i]!, 30, folder);
    const steps = envelope(sound);
    const loudest = steps.reduce((best, step, at) => (step > steps[best]! ? at : best), 0);
    const at = frameOf(cue.at ?? 0, film);
    const start = Math.round(cue.from === "start" ? at : at - (loudest / STEPS) * fps);
    let volume = cue.volume ?? 1;
    const middle = start / fps + loudest / STEPS;
    const bed = median(levels(around, middle - AROUND / 2, middle + AROUND / 2));
    if (cue.volume === undefined && bed > 1e-4) {
      volume = (bed * 10 ** ((cue.over ?? OVER) / 20)) / Math.max(...levels(sound, 0, 30));
      if (volume > MOST) {
        process.stderr.write(`note: cue ${i + 1} cannot be loud enough over the bed; turn the bed down there\n`);
      }
    }
    film.layers.push({ id: id(i), audio: made[i], offset: `${start}f`, volume: Number(Math.min(volume, MOST).toFixed(3)) });
  });
  return film;
}

/**
 * `film` with `sound` in place of its own: the film whole in a composition
 * that is silent, and the finished mix beside it. Effects that read a layer's
 * sound still do.
 */
function withMaster(film: SceneDoc, sound: string): SceneDoc {
  const { size, fps, dur, bg, shutter, labels, layers, comps, ...shared } = film;
  const whole = JSON.parse(JSON.stringify({ size, fps, dur, bg, shutter, labels, layers }));
  return {
    ...shared,
    size,
    fps,
    dur,
    ...(shutter ? { shutter } : {}),
    comps: { ...comps, "whole-film": whole },
    layers: [
      { id: "whole-film", comp: "whole-film", at: "center center", volume: 0 },
      { id: "master", audio: sound },
    ],
  } as SceneDoc;
}

/** Renders `film` to `out` with its mix at `aim` LUFS; returns nakkash's exit code. */
export function renderLevelled(film: SceneDoc, out: string, folder = ".", aim = -14): number {
  const sound = mastered(mix(film, folder), aim);
  const master = resolve(folder, `.nakkash-master-${randomUUID()}.wav`);
  try {
    writeWav(master, sound);
    const render = renderScene(withMaster(film, master), { out: resolve(out), quality: "precise", cwd: folder });
    if (!render.ok) {
      process.stderr.write(render.stderr);
      return render.exitCode || 1;
    }
  } finally {
    rmSync(master, { force: true });
  }
  const level = loudness(sound);
  process.stdout.write(`${out}: ${level.toFixed(1)} LUFS, peak ${peak(sound).toFixed(1)} dBFS\n`);
  if (level < aim - 1) {
    process.stdout.write("note: single hits stand far above the rest; set them lower, or lay a bed under them\n");
  }
  return 0;
}

function main(argv: string[]): number {
  if (argv.length === 1 && argv[0] === "--setup") {
    setUp();
    return 0;
  }
  const names: string[] = [];
  const given: Record<string, string> = {};
  for (let i = 0; i < argv.length; i++) {
    const arg = argv[i] === "-o" ? "--out" : argv[i]!;
    if (!arg.startsWith("-")) {
      names.push(arg);
      continue;
    }
    if (!["--out", "--write", "--to"].includes(arg)) throw new Error(`unknown option ${arg}`);
    const value = argv[++i];
    if (value === undefined) throw new Error(`missing value for ${arg}`);
    given[arg.slice(2)] = value;
  }
  const { out, write } = given;
  const aim = Number(given.to ?? -14);
  if (!(aim < 0)) throw new Error(`--to takes a loudness such as -14, not ${given.to}`);
  const [path, list] = names;
  if (!path || !list || names.length > 2 || !(out || write)) {
    process.stderr.write("usage: node sound.ts film.json cues.json (-o final.mp4 | --write scene.json) [--to LUFS]\n       node sound.ts --setup\n");
    return 2;
  }
  const film = JSON.parse(readFileSync(path, "utf8")) as SceneDoc;
  const cues = JSON.parse(readFileSync(list, "utf8")) as Cue[];
  if (!Array.isArray(cues)) throw new Error(`${list} is not a list of cues`);
  // The other files of the scene are named from its own folder, so it stays there.
  const folder = dirname(path);
  if (write && resolve(dirname(write)) !== resolve(folder)) {
    throw new Error(`write the scene beside ${path}, where the files it names are`);
  }
  laySounds(film, cues, folder);
  const target = write ? writeSceneFile(film, write, true) : film;
  const check = checkScene(target, { json: false, cwd: folder });
  process.stdout.write(check.stdout + check.stderr);
  return check.ok && out ? renderLevelled(film, out, folder, aim) : check.exitCode;
}

// A skill is often installed as a link, so the paths are compared as the files they lead to.
if (process.argv[1] && import.meta.url === pathToFileURL(realpathSync(process.argv[1])).href) {
  try {
    process.exit(main(process.argv.slice(2)));
  } catch (error) {
    process.stderr.write(`sound.ts: ${(error as Error).message}\n`);
    process.exit(2);
  }
}
