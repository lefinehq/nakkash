/**
 * Bun / Node CLI bridge for checking, verifying, and rendering scenes built
 * with `@nakkash/sdk`.
 *
 * `nakkash` reads the files a scene names from the scene file's own folder, so
 * a built scene is written for the run into the folder its paths are relative
 * to (`cwd`), as a hidden file that is removed when the run ends, also when it
 * is interrupted.
 */

import { type SpawnSyncReturns, spawnSync } from "node:child_process";
import { randomUUID } from "node:crypto";
import {
  existsSync,
  mkdtempSync,
  readFileSync,
  rmSync,
  writeFileSync,
} from "node:fs";
import { tmpdir } from "node:os";
import { dirname, join, resolve } from "node:path";
import { SceneBuilder } from "./scene.ts";
import { toFrames } from "./time.ts";
import type { SceneDoc, TimeValue } from "./types.ts";

/** Input accepted by runner functions: a builder, plain document, or path on disk. */
export type SceneInput = SceneBuilder | SceneDoc | string;

/** Common options for invoking the `nakkash` binary. */
export interface BinaryOptions {
  /** Path to the `nakkash` executable (default `process.env.NAKKASH_BIN ?? "nakkash"`). */
  bin?: string;
  /**
   * The folder relative paths inside a built scene are read from, and the
   * working directory of `nakkash` (default `process.cwd()`). A scene given
   * as a path on disk reads them from its own folder.
   */
  cwd?: string;
  /** Cap render worker threads (`--threads`). */
  threads?: number;
  /** Print timing breakdown to stderr (`--timings`). */
  timings?: boolean;
}

/** Options for `checkScene(...)`. */
export interface CheckOptions extends BinaryOptions {
  /** Optional baseline scene path for diff-only checks (`--baseline`). */
  baseline?: string;
  /** Apply the edits of what is listed in place before reporting (`--fix`, file inputs only). */
  fix?: boolean;
  /** List what was measured: `true` for all of it, or the rules by name, such as `["contrast", "judder"]` (`--measure`). */
  measure?: boolean | string[];
  /** Request structured JSON from `nakkash check --json` (default `true`). */
  json?: boolean;
}

/** One parsed diagnostic line from `nakkash check`. */
export interface CheckFinding {
  /** `E` and `W` are broken; `M` is a measurement, told without a verdict. */
  severity: "E" | "W" | "M";
  line: string;
  fix?: string;
  code?: string;
  layer?: string;
  firstFrame?: number;
  lastFrame?: number;
  measure?: string;
  value?: number | null;
  limit?: number | null;
  unit?: string | null;
}

/** Structured outcome of `nakkash check`. */
export interface CheckResult {
  ok: boolean;
  exitCode: number;
  checkedCount: number | null;
  knownCount: number;
  errors: CheckFinding[];
  warnings: CheckFinding[];
  /** How many findings each measuring rule has past its reference. */
  measured: Record<string, number>;
  /** The measurements that `measure` asked for, or that a `baseline` does not have. */
  measurements: CheckFinding[];
  appliedFixes: string[];
  skippedFixes: Array<{ fix: string; error: string }>;
  stdout: string;
  stderr: string;
  durationMs: number;
}

/** Options for `renderScene(...)`. */
export interface RenderOptions extends BinaryOptions {
  /** Output video file (`.mp4`), single `.png` (for 1 frame), or PNG directory (`--out`). */
  out?: string;
  /** Render a single frame (`--frame`). */
  frame?: number;
  /** Render a range (`"0-60"` / `[0, 60]`), or a sparse list (`"0,24,48"` / `[0, 24, 48]`). */
  frames?: string | [number, number] | number[];
  /** Render one named beat or root label (`--beat`). */
  beat?: string;
  /** Preview downscale factor in `(0, 1]` (`--scale`). */
  renderScale?: number;
  /** Compositing quality (`--quality`). */
  quality?: "precise" | "fast";
  /** Video codec (`--codec`). */
  codec?: "h264" | "hevc" | "prores" | "av1";
  /** Video quality tier (`--video-quality`). */
  videoQuality?: "draft" | "web" | "master";
  /** Enable GPU acceleration (`--gpu`). */
  gpu?: boolean;
  /** Enable ordered dither (`--dither`). */
  dither?: boolean;
  /** Compute per-frame SHA-256 digests without writing files (`--digest`). */
  digest?: boolean;
}

/** Structured outcome of `nakkash render`. */
export interface RenderResult {
  ok: boolean;
  exitCode: number;
  stdout: string;
  stderr: string;
  digests: string[];
  frameDigests: Record<number, string>;
  durationMs: number;
}

/** Options for native single-session `renderContactSheet(...)`. */
export interface ContactSheetOptions extends BinaryOptions {
  /** Explicit frame numbers to sample; when omitted, `nakkash` auto-samples beat midpoints. */
  frames?: number[];
  /** Sample milestone frames within one named beat (`--beat`). */
  beat?: string;
  /** Destination PNG path for the tiled sheet. */
  out: string;
  /** Explicit column count (`--columns`); automatic grid when omitted. */
  columns?: number;
  /** Target width of each tile in pixels (`--tile-width`, default `480`). */
  tileWidth?: number;
  /** Stamp frame numbers, timestamps, and beat labels onto tiles (default `true`). */
  labels?: boolean;
  /** Quality passed to `nakkash render --sheet` (default `"fast"`). */
  quality?: "precise" | "fast";
  /** Enable GPU acceleration (`--gpu`). */
  gpu?: boolean;
}

/** Structured outcome of `renderContactSheet(...)`. */
export interface ContactSheetResult {
  ok: boolean;
  outPath: string;
  frames: number[];
  width: number | null;
  height: number | null;
  durationMs: number;
  stdout: string;
  stderr: string;
}

/** Options for single-command `verifyScene(...)`. */
export interface VerifyOptions extends BinaryOptions {
  /** Destination PNG path for the labeled contact sheet (default `<cwd>/verify-sheet.png`). */
  sheetOut?: string;
  /** Skip contact-sheet rendering (check only). */
  noSheet?: boolean;
  /** Explicit frame list for the contact sheet; auto-sampled from beats when omitted. */
  frames?: number[];
  /** Restrict contact sheet & change detection to one named beat. */
  beat?: string;
  /** Baseline scene path for diff-only check (`--baseline`). */
  baseline?: string;
  /** List what was measured, all of it or that of these rules (`--measure`). */
  measure?: boolean | string[];
  /** Tile width in pixels for the contact sheet (default `480`). */
  tileWidth?: number;
  /** Explicit columns for the contact sheet. */
  columns?: number;
  /** Stamp frame/beat labels onto tiles (default `true`). */
  labels?: boolean;
  /** Quality for sheet & digest probes (default `"fast"`). */
  quality?: "precise" | "fast";
  /** Enable GPU acceleration for preview rendering (`--gpu`). */
  gpu?: boolean;
  /**
   * Optional JSON state file tracking per-frame digests across iterations.
   * When set, `verifyScene` reports which sampled frames visually changed
   * since the prior run and updates the state file.
   */
  stateFile?: string;
}

/** Compact single-turn verification outcome returned by `verifyScene(...)`. */
export interface VerifyResult {
  ok: boolean;
  check: CheckResult;
  sheet: ContactSheetResult | null;
  changedFrames: number[] | null;
  unchangedFrames: number[] | null;
  durationMs: number;
}

/** Context passed to scene factory functions invoked by `runCli(...)`. */
export interface CliBuildContext {
  scale: number;
}

function resolveBin(opts?: BinaryOptions): string {
  return opts?.bin ?? process.env.NAKKASH_BIN ?? "nakkash";
}

function serialiseInput(scene: SceneBuilder | SceneDoc, pretty = false): string {
  if (scene instanceof SceneBuilder) {
    return scene.serialize(pretty);
  }
  return `${JSON.stringify(scene, null, pretty ? 2 : undefined)}\n`;
}

/** Writes a `SceneBuilder` or `SceneDoc` to `outPath` as JSON. */
export function writeSceneFile(
  scene: SceneBuilder | SceneDoc,
  outPath: string,
  pretty = false,
): string {
  const abs = resolve(outPath);
  writeFileSync(abs, serialiseInput(scene, pretty), "utf8");
  return abs;
}

/** Thrown when Ctrl-C ended `nakkash`, so the scene file goes before we do. */
class Interrupted extends Error {}

function run(
  bin: string,
  args: string[],
  cwd: string,
): SpawnSyncReturns<string> {
  const proc = spawnSync(bin, args, { cwd, encoding: "utf8" });
  if (proc.error) {
    throw new Error(`failed to run "${bin}": ${proc.error.message}`);
  }
  if (proc.signal === "SIGINT") throw new Interrupted(`"${bin}" was interrupted`);
  return proc;
}

/**
 * Writes `text` as a new file in `folder`, or in a temporary folder when
 * `folder` cannot be written to; there only absolute paths are found.
 */
function writeTemporary(
  text: string,
  folder: string,
): { path: string; remove: () => void } {
  const path = join(folder, `.nakkash-sdk-${randomUUID()}.json`);
  try {
    writeFileSync(path, text, { encoding: "utf8", flag: "wx" });
    return { path, remove: () => rmSync(path, { force: true }) };
  } catch (error) {
    const code = (error as NodeJS.ErrnoException).code ?? "";
    if (!["EACCES", "EPERM", "EROFS"].includes(code)) throw error;
  }
  const dir = mkdtempSync(join(tmpdir(), "nakkash-sdk-"));
  const inDir = join(dir, "scene.json");
  writeFileSync(inDir, text, "utf8");
  return {
    path: inDir,
    remove: () => rmSync(dir, { recursive: true, force: true }),
  };
}

function withSceneFile<T>(
  input: SceneInput,
  cwd: string | undefined,
  fn: (scenePath: string) => T,
): T {
  const folder = resolve(cwd ?? process.cwd());
  if (typeof input === "string") {
    return fn(resolve(folder, input));
  }
  const scene = writeTemporary(serialiseInput(input, false), folder);
  // While something listens, Ctrl-C ends `nakkash` and not this process,
  // which then removes the file and ends as it would have.
  const hold = () => {};
  process.on("SIGINT", hold);
  let interrupted = false;
  try {
    return fn(scene.path);
  } catch (error) {
    interrupted = error instanceof Interrupted;
    throw error;
  } finally {
    scene.remove();
    process.off("SIGINT", hold);
    // A listener of the caller's own is told by the signal itself.
    if (interrupted && process.listenerCount("SIGINT") === 0) {
      process.kill(process.pid, "SIGINT");
    }
  }
}

function formatFramesSpec(frames: RenderOptions["frames"]): string | undefined {
  if (frames === undefined) return undefined;
  if (typeof frames === "string") return frames;
  if (Array.isArray(frames)) {
    if (frames.length === 0) return undefined;
    return frames.join(",");
  }
  return undefined;
}

/** Parses plain-text `nakkash check` stdout lines into structured findings. */
export function parseCheckOutput(stdout: string): {
  checkedCount: number | null;
  errors: CheckFinding[];
  warnings: CheckFinding[];
  measurements: CheckFinding[];
} {
  const errors: CheckFinding[] = [];
  const warnings: CheckFinding[] = [];
  const measurements: CheckFinding[] = [];
  let checkedCount: number | null = null;
  let lastFinding: CheckFinding | null = null;

  for (const rawLine of stdout.split(/\r?\n/)) {
    const line = rawLine.trim();
    if (!line) continue;
    const okMatch = /^OK\s+(\d+)$/.exec(line);
    if (okMatch) {
      checkedCount = Number(okMatch[1]);
      continue;
    }
    if (/^[EWM] /.test(line)) {
      const severity = line[0] as CheckFinding["severity"];
      const fix = /; (?:fix|edit):(.*)$/.exec(line)?.[1]?.trim();
      lastFinding = fix ? { severity, line, fix } : { severity, line };
      if (severity === "E") errors.push(lastFinding);
      else if (severity === "W") warnings.push(lastFinding);
      else measurements.push(lastFinding);
      continue;
    }
    if (line.startsWith("fix:") && lastFinding) {
      lastFinding.fix = line.slice(4).trim();
    }
  }

  return { checkedCount, errors, warnings, measurements };
}

interface RawCheckJson {
  ok?: boolean;
  passed?: number;
  known?: number;
  applied_fixes?: string[];
  skipped_fixes?: Array<{ fix: string; error: string }>;
  violations?: RawFinding[];
  measured?: Record<string, number>;
  measurements?: RawFinding[];
}

interface RawFinding {
  severity: "E" | "W" | "M";
  code?: string;
  layer?: string;
  first_frame?: number;
  last_frame?: number;
  measure?: string;
  value?: number | null;
  limit?: number | null;
  unit?: string | null;
  fix?: string | null;
  line: string;
}

function finding(v: RawFinding): CheckFinding {
  return {
    severity: v.severity,
    line: v.line,
    ...(v.fix ? { fix: v.fix } : {}),
    ...(v.code !== undefined ? { code: v.code } : {}),
    ...(v.layer !== undefined ? { layer: v.layer } : {}),
    ...(v.first_frame !== undefined ? { firstFrame: v.first_frame } : {}),
    ...(v.last_frame !== undefined ? { lastFrame: v.last_frame } : {}),
    ...(v.measure !== undefined ? { measure: v.measure } : {}),
    ...(v.value !== undefined ? { value: v.value } : {}),
    ...(v.limit !== undefined ? { limit: v.limit } : {}),
    ...(v.unit !== undefined ? { unit: v.unit } : {}),
  };
}

/** Parses structured `nakkash check --json` stdout when present, or `null`. */
export function parseCheckJson(stdout: string): {
  checkedCount: number | null;
  knownCount: number;
  errors: CheckFinding[];
  warnings: CheckFinding[];
  measured: Record<string, number>;
  measurements: CheckFinding[];
  appliedFixes: string[];
  skippedFixes: Array<{ fix: string; error: string }>;
} | null {
  const trimmed = stdout.trim();
  if (!trimmed.startsWith("{")) return null;
  try {
    const raw = JSON.parse(trimmed) as RawCheckJson;
    if (!Array.isArray(raw.violations)) return null;
    const errors: CheckFinding[] = [];
    const warnings: CheckFinding[] = [];
    for (const v of raw.violations) {
      const item = finding(v);
      if (v.severity === "E") errors.push(item);
      else warnings.push(item);
    }
    return {
      checkedCount: typeof raw.passed === "number" ? raw.passed : null,
      knownCount: typeof raw.known === "number" ? raw.known : 0,
      errors,
      warnings,
      measured: raw.measured ?? {},
      measurements: (raw.measurements ?? []).map(finding),
      appliedFixes: Array.isArray(raw.applied_fixes) ? raw.applied_fixes : [],
      skippedFixes: Array.isArray(raw.skipped_fixes) ? raw.skipped_fixes : [],
    };
  } catch {
    return null;
  }
}

/** Runs `nakkash check` on a scene and returns structured findings. */
export function checkScene(
  input: SceneInput,
  opts: CheckOptions = {},
): CheckResult {
  const bin = resolveBin(opts);
  const started = performance.now();
  const useJson = opts.json ?? true;

  return withSceneFile(input, opts.cwd, (scenePath) => {
    const args = ["check", scenePath];
    if (opts.baseline) args.push("--baseline", opts.baseline);
    if (useJson) args.push("--json");
    if (opts.fix) args.push("--fix");
    if (opts.measure === true) args.push("--measure");
    else if (opts.measure && opts.measure.length)
      args.push(`--measure=${opts.measure.join(",")}`);
    if (opts.threads !== undefined) args.push("--threads", String(opts.threads));
    if (opts.timings) args.push("--timings");

    const proc = run(bin, args, opts.cwd ?? dirname(scenePath));

    const stdout = proc.stdout ?? "";
    const stderr = proc.stderr ?? "";
    const exitCode = proc.status ?? 1;
    const jsonParsed = useJson ? parseCheckJson(stdout) : null;

    if (jsonParsed) {
      return {
        ok: exitCode === 0 && jsonParsed.errors.length === 0,
        exitCode,
        checkedCount: jsonParsed.checkedCount,
        knownCount: jsonParsed.knownCount,
        errors: jsonParsed.errors,
        warnings: jsonParsed.warnings,
        measured: jsonParsed.measured,
        measurements: jsonParsed.measurements,
        appliedFixes: jsonParsed.appliedFixes,
        skippedFixes: jsonParsed.skippedFixes,
        stdout,
        stderr,
        durationMs: Math.round(performance.now() - started),
      };
    }

    const parsed = parseCheckOutput(stdout);
    return {
      ok: exitCode === 0 && parsed.errors.length === 0,
      exitCode,
      checkedCount: parsed.checkedCount,
      knownCount: 0,
      errors: parsed.errors,
      warnings: parsed.warnings,
      measured: {},
      measurements: parsed.measurements,
      appliedFixes: [],
      skippedFixes: [],
      stdout,
      stderr,
      durationMs: Math.round(performance.now() - started),
    };
  });
}

/** Where a layer is at one moment, as `nakkash at` prints it. */
export interface LayerBox {
  /** The layer's address, such as `title` or `card/title`. */
  id: string;
  /** Where its anchor stands, in px of the canvas. */
  x: number;
  y: number;
  w: number;
  h: number;
}

/** Runs `nakkash at`: where the layers `ids`, or all of them, are at `time`. */
export function locate(
  input: SceneInput,
  time: string,
  ids: string[] = [],
  opts: BinaryOptions = {},
): LayerBox[] {
  return withSceneFile(input, opts.cwd, (scenePath) => {
    const args = ["at", scenePath, time, ...ids];
    const proc = run(resolveBin(opts), args, opts.cwd ?? dirname(scenePath));
    if (proc.status !== 0) {
      throw new Error((proc.stderr || proc.stdout || "nakkash at failed").trim());
    }
    return proc.stdout.split(/\r?\n/).flatMap((line) => {
      const [id, ...rest] = line.trim().split(/\s+/);
      const value = (key: string) =>
        Number(rest.find((part) => part.startsWith(`${key}=`))?.slice(key.length + 1));
      const box = { x: value("x"), y: value("y"), w: value("w"), h: value("h") };
      return id && Object.values(box).every(Number.isFinite) ? [{ id, ...box }] : [];
    });
  });
}

/** Extracts 64-hex SHA-256 digests from `nakkash render --digest` output. */
export function parseDigests(stdout: string): string[] {
  const digests: string[] = [];
  for (const rawLine of stdout.split(/\r?\n/)) {
    const line = rawLine.trim();
    if (!line) continue;
    const match = /(?:^|\bsha256:)([0-9a-f]{64})(?:$|\s)/.exec(line);
    if (match?.[1]) {
      digests.push(match[1]);
    }
  }
  return digests;
}

/** Extracts a map of `frameNumber -> sha256Hex` from `nakkash render --digest` output. */
export function parseFrameDigests(stdout: string): Record<number, string> {
  const map: Record<number, string> = {};
  for (const rawLine of stdout.split(/\r?\n/)) {
    const match = /^frame\s+(\d+)\s+\d+x\d+\s+sha256:([0-9a-f]{64})$/.exec(
      rawLine.trim(),
    );
    if (match?.[1] && match[2]) {
      map[Number(match[1])] = match[2];
    }
  }
  return map;
}

/** Parses metadata printed by `nakkash render --sheet`: dimensions and sampled frame numbers. */
export function parseSheetSummary(stdout: string): {
  frames: number[];
  width: number | null;
  height: number | null;
} {
  const dim = /(\d+)x(\d+),\s*frames:\s*([0-9,\s]+)/.exec(stdout);
  if (!dim) {
    return { frames: [], width: null, height: null };
  }
  const frames = (dim[3] ?? "")
    .split(",")
    .map((s) => Number(s.trim()))
    .filter((n) => Number.isFinite(n));
  return {
    frames,
    width: Number(dim[1]),
    height: Number(dim[2]),
  };
}

/** Runs `nakkash render` on a scene for full video, PNG frames, single PNG, or SHA-256 digests. */
export function renderScene(
  input: SceneInput,
  opts: RenderOptions = {},
): RenderResult {
  const bin = resolveBin(opts);
  const started = performance.now();

  return withSceneFile(input, opts.cwd, (scenePath) => {
    const args = ["render", scenePath];
    if (opts.out) args.push("--out", resolve(opts.cwd ?? process.cwd(), opts.out));
    if (opts.frame !== undefined) args.push("--frame", String(opts.frame));
    const frameSpec = formatFramesSpec(opts.frames);
    if (frameSpec !== undefined) args.push("--frames", frameSpec);
    if (opts.beat !== undefined) args.push("--beat", opts.beat);
    if (opts.renderScale !== undefined) args.push("--scale", String(opts.renderScale));
    if (opts.quality) args.push("--quality", opts.quality);
    if (opts.codec) args.push("--codec", opts.codec);
    if (opts.videoQuality) args.push("--video-quality", opts.videoQuality);
    if (opts.gpu) args.push("--gpu");
    if (opts.dither) args.push("--dither");
    if (opts.digest) args.push("--digest");
    if (opts.threads !== undefined) args.push("--threads", String(opts.threads));
    if (opts.timings) args.push("--timings");

    const proc = run(bin, args, opts.cwd ?? dirname(scenePath));

    const stdout = proc.stdout ?? "";
    const stderr = proc.stderr ?? "";
    const exitCode = proc.status ?? 1;
    const digests = opts.digest ? parseDigests(stdout) : [];
    const frameDigests = opts.digest ? parseFrameDigests(stdout) : {};

    return {
      ok: exitCode === 0,
      exitCode,
      stdout,
      stderr,
      digests,
      frameDigests,
      durationMs: Math.round(performance.now() - started),
    };
  });
}

/**
 * Renders a native labeled contact sheet in a single `nakkash render --sheet`
 * invocation (parallel tile rendering inside one session, zero external tools).
 */
export function renderContactSheet(
  input: SceneInput,
  opts: ContactSheetOptions,
): ContactSheetResult {
  const bin = resolveBin(opts);
  const started = performance.now();
  const outPath = resolve(opts.cwd ?? process.cwd(), opts.out);

  return withSceneFile(input, opts.cwd, (scenePath) => {
    const args = ["render", scenePath, "--sheet", outPath];
    if (opts.frames && opts.frames.length > 0) {
      args.push("--frames", opts.frames.join(","));
    } else if (opts.beat) {
      args.push("--beat", opts.beat);
    }
    if (opts.tileWidth !== undefined) {
      args.push("--tile-width", String(opts.tileWidth));
    }
    if (opts.columns !== undefined) {
      args.push("--columns", String(opts.columns));
    }
    if (opts.labels === false) {
      args.push("--no-labels");
    }
    if (opts.quality) {
      args.push("--quality", opts.quality);
    }
    if (opts.gpu) args.push("--gpu");
    if (opts.threads !== undefined) args.push("--threads", String(opts.threads));
    if (opts.timings) args.push("--timings");

    const proc = run(bin, args, opts.cwd ?? dirname(scenePath));

    const stdout = proc.stdout ?? "";
    const stderr = proc.stderr ?? "";
    const ok = (proc.status ?? 1) === 0;
    const parsed = parseSheetSummary(stdout);

    return {
      ok,
      outPath,
      frames: parsed.frames.length > 0 ? parsed.frames : (opts.frames ?? []),
      width: parsed.width,
      height: parsed.height,
      durationMs: Math.round(performance.now() - started),
      stdout,
      stderr,
    };
  });
}

/**
 * The frame each cut of a scene falls on: where a composition on the scene's
 * own timeline starts after another has shown. A `span` against a label is
 * read from the scene's `labels`.
 */
export function cutFrames(scene: SceneBuilder | SceneDoc): number[] {
  const doc = JSON.parse(serialiseInput(scene)) as SceneDoc;
  const fps = doc.fps ?? 30;
  const time = (value: TimeValue): number => {
    const label = doc.labels?.[String(value)];
    return label === undefined ? toFrames(value, fps) : time(label);
  };
  const starts = (doc.layers ?? []).flatMap((layer) => {
    if (typeof layer.comp !== "string" || typeof layer.span !== "string") return [];
    const start = /^(.+?)-[^-]+$/.exec(layer.span)?.[1];
    try {
      return start === undefined ? [] : [Math.round(time(start as TimeValue))];
    } catch {
      return []; // a time worked out from a label: name its frames yourself
    }
  });
  const sorted = [...new Set(starts)].sort((a, b) => a - b);
  // The first one shows the film's start, which nothing is cut from.
  return sorted.slice(1);
}

/**
 * A sheet of what happens at each cut, a row a cut: the frames just before
 * it and just after it, `around` frames from it (default 12, 5 and 1 before,
 * then the cut itself, 4 and 12 after). A layer that pops, a beat that ends
 * on an empty frame or a push whose halves do not meet show here and not in a
 * sheet of each beat's middle.
 */
export function renderCutSheet(
  scene: SceneBuilder | SceneDoc,
  opts: Omit<ContactSheetOptions, "frames" | "columns" | "beat"> & {
    around?: number[];
    /** The cuts, when they are not where `cutFrames` finds them. */
    cuts?: number[];
  },
): ContactSheetResult {
  const { around = [-12, -5, -1, 0, 4, 12], cuts = cutFrames(scene), ...rest } = opts;
  if (cuts.length === 0) {
    throw new Error("the scene has no cut: no second composition starts on its timeline");
  }
  const doc = JSON.parse(serialiseInput(scene)) as SceneDoc;
  const last = Math.max(0, Math.round(toFrames(doc.dur as TimeValue, doc.fps ?? 30)) - 1);
  const frames = cuts.flatMap((cut) =>
    around.map((d) => Math.min(last, Math.max(0, cut + d))),
  );
  return renderContactSheet(scene, { ...rest, frames, columns: around.length });
}

/**
 * Single-command verification loop: writes the scene once, runs structured
 * `nakkash check --json`, renders one native labeled contact sheet (auto-sampling
 * beats when no frames are given), and optionally diffs sampled frame digests
 * against a persisted `stateFile` so callers see exactly which frames changed.
 */
export function verifyScene(
  input: SceneInput,
  opts: VerifyOptions = {},
): VerifyResult {
  const started = performance.now();
  const sheetPath = resolve(
    opts.cwd ?? process.cwd(),
    opts.sheetOut ?? "verify-sheet.png",
  );

  return withSceneFile(input, opts.cwd, (scenePath) => {
    const check = checkScene(scenePath, {
      bin: opts.bin,
      cwd: opts.cwd,
      baseline: opts.baseline,
      measure: opts.measure,
      threads: opts.threads,
      timings: opts.timings,
      json: true,
    });

    // Skip rendering only when the scene failed to parse/compile (no checked count).
    const canRender = check.checkedCount !== null || check.ok;
    const sheet =
      opts.noSheet || !canRender
        ? null
        : renderContactSheet(scenePath, {
            bin: opts.bin,
            cwd: opts.cwd,
            frames: opts.frames,
            beat: opts.beat,
            out: sheetPath,
            tileWidth: opts.tileWidth,
            columns: opts.columns,
            labels: opts.labels,
            quality: opts.quality ?? "fast",
            gpu: opts.gpu,
            threads: opts.threads,
            timings: opts.timings,
          });

    let changedFrames: number[] | null = null;
    let unchangedFrames: number[] | null = null;

    if (opts.stateFile && canRender) {
      const statePath = resolve(opts.cwd ?? process.cwd(), opts.stateFile);
      const probeFrames =
        sheet && sheet.frames.length > 0 ? sheet.frames : (opts.frames ?? []);
      if (probeFrames.length > 0) {
        const digestRun = renderScene(scenePath, {
          bin: opts.bin,
          cwd: opts.cwd,
          frames: probeFrames,
          renderScale: 0.25,
          quality: opts.quality ?? "fast",
          digest: true,
          threads: opts.threads,
        });
        if (digestRun.ok) {
          let prev: Record<string, string> = {};
          if (existsSync(statePath)) {
            try {
              prev = JSON.parse(readFileSync(statePath, "utf8")) as Record<
                string,
                string
              >;
            } catch {
              prev = {};
            }
          }
          changedFrames = [];
          unchangedFrames = [];
          const next: Record<string, string> = {};
          for (const frame of probeFrames) {
            const hash = digestRun.frameDigests[frame];
            if (!hash) continue;
            next[String(frame)] = hash;
            if (prev[String(frame)] === hash) {
              unchangedFrames.push(frame);
            } else {
              changedFrames.push(frame);
            }
          }
          writeFileSync(statePath, `${JSON.stringify(next, null, 2)}\n`, "utf8");
        }
      }
    }

    return {
      ok: check.ok && (sheet === null || sheet.ok),
      check,
      sheet,
      changedFrames,
      unchangedFrames,
      durationMs: Math.round(performance.now() - started),
    };
  });
}

const CLI_HELP = `Usage: bun run <scene.ts> [options]

Options:
  --scale <n>               Scene resolution multiplier (1 = 1080p, 2 = 4K)
  --render-scale <factor>   Preview downscale factor in (0, 1] passed to nakkash render
  --write <path>            Write scene JSON to disk
  --json-only               Print scene JSON to stdout and exit
  --pretty                  Pretty-print emitted JSON
  --verify                  Single-command check + native labeled contact sheet
  --measure[=<rule,...>]    List what the check measured, all of it or that of these rules
  --cuts                    Draw a sheet of the frames around every cut, a row a cut (default cut-sheet.png)
  --state <file>            Track changed frames across --verify runs
  --json                    Print structured JSON output for check / --verify
  -o, --out <file|dir>      Render MP4, single PNG, PNG dir, or sheet destination
  --frame <n>               Render one frame
  --frames <spec>           Render range (0-60) or sparse list (0,24,48)
  --beat <label>            Scope --verify, --sheet, or render to one named beat
  --sheet <auto|f1,f2,...>  Render a native labeled contact sheet (no ffmpeg)
  --tile-width <px>         Contact-sheet tile width (default 480)
  --columns <n>             Explicit column count for contact sheets
  --no-labels               Omit frame/beat HUD stamps on contact sheets
  --fast                    Use --quality fast for preview renders
  --gpu                     Enable GPU acceleration for preview renders
  --dither                  Enable ordered dither
  --codec <name>            h264 | hevc | prores | av1
  --video-quality <q>       draft | web | master
  --digest                  Print per-frame SHA-256 digests without writing files
  --timings                 Print nakkash step timings
  --no-check                Skip nakkash check before rendering
  --bin <path>              Explicit path to nakkash binary
  -h, --help                Show this help
`;

/**
 * Drop-in CLI entrypoint for any TypeScript scene script.
 *
 * Default behaviour (`bun run film.ts`) builds the scene and runs `nakkash check`.
 * Pass `--verify` for a single-turn check + native labeled contact sheet.
 */
export function runCli(
  sceneOrFactory:
    | SceneBuilder
    | SceneDoc
    | ((ctx: CliBuildContext) => SceneBuilder | SceneDoc),
  argv: string[] = process.argv.slice(2),
): number {
  let scale = 1;
  let renderScale: number | undefined;
  let writePath: string | undefined;
  let jsonOnly = false;
  let pretty = false;
  let verify = false;
  let measure: boolean | string[] | undefined;
  let stateFile: string | undefined;
  let jsonOut = false;
  let out: string | undefined;
  let frame: number | undefined;
  let frames: string | undefined;
  let beat: string | undefined;
  let sheetMode = false;
  let cutsMode = false;
  let sheetFrames: number[] | undefined;
  let tileWidth: number | undefined;
  let columns: number | undefined;
  let labels = true;
  let quality: "precise" | "fast" | undefined;
  let gpu = false;
  let dither = false;
  let codec: RenderOptions["codec"];
  let videoQuality: RenderOptions["videoQuality"];
  let digest = false;
  let timings = false;
  let skipCheck = false;
  let bin: string | undefined;

  const takeValue = (i: number, flag: string): string => {
    const v = argv[i + 1];
    if (v === undefined) {
      throw new Error(`missing value for ${flag}`);
    }
    return v;
  };

  for (let i = 0; i < argv.length; i++) {
    const arg = argv[i]!;
    if (arg.startsWith("--measure=")) {
      measure = arg.slice("--measure=".length).split(",").filter(Boolean);
      continue;
    }
    switch (arg) {
      case "-h":
      case "--help":
        process.stdout.write(CLI_HELP);
        return 0;
      case "--scale":
        scale = Number(takeValue(i++, arg));
        break;
      case "--render-scale":
        renderScale = Number(takeValue(i++, arg));
        break;
      case "--write":
        writePath = takeValue(i++, arg);
        break;
      case "--json-only":
        jsonOnly = true;
        break;
      case "--pretty":
        pretty = true;
        break;
      case "--verify":
        verify = true;
        break;
      case "--measure":
        measure = true;
        break;
      case "--state":
        stateFile = takeValue(i++, arg);
        break;
      case "--json":
        jsonOut = true;
        break;
      case "-o":
      case "--out":
        out = takeValue(i++, arg);
        break;
      case "--frame":
        frame = Number(takeValue(i++, arg));
        break;
      case "--frames":
        frames = takeValue(i++, arg);
        break;
      case "--beat":
        beat = takeValue(i++, arg);
        break;
      case "--sheet": {
        sheetMode = true;
        const val = takeValue(i++, arg).trim();
        if (val !== "auto") {
          sheetFrames = val
            .split(",")
            .map((s) => Number(s.trim()))
            .filter((n) => Number.isFinite(n));
        }
        break;
      }
      case "--cuts":
        cutsMode = true;
        break;
      case "--tile-width":
        tileWidth = Number(takeValue(i++, arg));
        break;
      case "--columns":
        columns = Number(takeValue(i++, arg));
        break;
      case "--no-labels":
        labels = false;
        break;
      case "--fast":
        quality = "fast";
        break;
      case "--gpu":
        gpu = true;
        break;
      case "--dither":
        dither = true;
        break;
      case "--codec":
        codec = takeValue(i++, arg) as RenderOptions["codec"];
        break;
      case "--video-quality":
        videoQuality = takeValue(i++, arg) as RenderOptions["videoQuality"];
        break;
      case "--digest":
        digest = true;
        break;
      case "--timings":
        timings = true;
        break;
      case "--no-check":
        skipCheck = true;
        break;
      case "--bin":
        bin = takeValue(i++, arg);
        break;
      default:
        throw new Error(`unknown option "${arg}" (pass --help for usage)`);
    }
  }

  const scene =
    typeof sceneOrFactory === "function"
      ? sceneOrFactory({ scale })
      : sceneOrFactory;

  if (jsonOnly) {
    process.stdout.write(serialiseInput(scene, pretty));
    return 0;
  }

  const target: SceneInput = writePath
    ? writeSceneFile(scene, writePath, pretty)
    : scene;

  if (writePath && !jsonOut) {
    process.stderr.write(`wrote ${target}\n`);
  }

  if (verify) {
    const res = verifyScene(target, {
      bin,
      sheetOut: out ?? "verify-sheet.png",
      frames: sheetFrames,
      beat,
      tileWidth,
      columns,
      labels,
      quality: quality ?? "fast",
      gpu,
      stateFile,
      timings,
      measure,
    });
    if (jsonOut) {
      const compact = {
        ok: res.ok,
        durationMs: res.durationMs,
        check: {
          ok: res.check.ok,
          checked: res.check.checkedCount,
          errors: res.check.errors,
          warnings: res.check.warnings,
          measured: res.check.measured,
          measurements: res.check.measurements,
        },
        sheet: res.sheet
          ? {
              ok: res.sheet.ok,
              outPath: res.sheet.outPath,
              frames: res.sheet.frames,
              width: res.sheet.width,
              height: res.sheet.height,
              durationMs: res.sheet.durationMs,
            }
          : null,
        changedFrames: res.changedFrames,
        unchangedFrames: res.unchangedFrames,
      };
      process.stdout.write(`${JSON.stringify(compact, null, 2)}\n`);
    } else {
      for (const e of res.check.errors) process.stdout.write(`${e.line}\n`);
      for (const w of res.check.warnings) process.stdout.write(`${w.line}\n`);
      for (const m of res.check.measurements) {
        process.stdout.write(`${m.line}\n`);
      }
      if (res.check.ok && res.check.warnings.length === 0) {
        process.stdout.write(`OK ${res.check.checkedCount ?? 0}\n`);
      }
      if (res.sheet?.ok) {
        process.stdout.write(
          `sheet: ${res.sheet.outPath} (${res.sheet.frames.length} tiles, frames: ${res.sheet.frames.join(",")}, ${res.sheet.durationMs}ms)\n`,
        );
      } else if (res.sheet?.stderr) {
        process.stderr.write(res.sheet.stderr);
      }
      if (res.changedFrames !== null) {
        process.stdout.write(
          `changed: [${res.changedFrames.join(",")}] unchanged: [${(res.unchangedFrames ?? []).join(",")}]\n`,
        );
      }
    }
    return res.ok ? 0 : res.check.exitCode || 1;
  }

  if (!skipCheck) {
    const check = checkScene(target, {
      bin,
      timings,
      json: jsonOut,
      measure,
    });
    if (check.stdout) process.stdout.write(check.stdout);
    if (check.stderr) process.stderr.write(check.stderr);
    if (!check.ok) {
      return check.exitCode || 1;
    }
  }

  if (cutsMode) {
    const sheet = renderCutSheet(scene, {
      bin,
      out: out ?? "cut-sheet.png",
      tileWidth: tileWidth ?? 320,
      labels,
      quality: quality ?? "fast",
      gpu,
      timings,
    });
    if (sheet.stderr) process.stderr.write(sheet.stderr);
    if (!sheet.ok) return 1;
    process.stderr.write(
      `cuts ${sheet.outPath} (${sheet.frames.length} frames, ${sheet.durationMs}ms)\n`,
    );
    return 0;
  }

  if (sheetMode) {
    const sheetOut = out ?? "contact-sheet.png";
    const sheet = renderContactSheet(target, {
      bin,
      frames: sheetFrames,
      beat,
      out: sheetOut,
      tileWidth,
      columns,
      labels,
      quality: quality ?? "fast",
      gpu,
      timings,
    });
    if (sheet.stderr) process.stderr.write(sheet.stderr);
    if (!sheet.ok) return 1;
    process.stderr.write(
      `sheet ${sheet.outPath} (${sheet.frames.length} frames, ${sheet.durationMs}ms)\n`,
    );
    return 0;
  }

  if (
    out ||
    digest ||
    frame !== undefined ||
    frames !== undefined ||
    beat !== undefined
  ) {
    const res = renderScene(target, {
      bin,
      out,
      frame,
      frames,
      beat,
      renderScale,
      quality,
      codec,
      videoQuality,
      gpu,
      dither,
      digest,
      timings,
    });
    if (res.stdout) process.stdout.write(res.stdout);
    if (res.stderr) process.stderr.write(res.stderr);
    return res.exitCode;
  }

  return 0;
}
