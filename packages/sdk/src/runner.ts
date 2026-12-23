/**
 * Bun / Node CLI bridge for checking, rendering, and inspecting scenes built
 * with `@nakkash/sdk`.
 *
 * Temporary files are always written inside a fresh directory under `os.tmpdir()`
 * and removed in `finally` blocks so script runs never leave stale artifacts.
 */

import { spawnSync } from "node:child_process";
import { mkdtempSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { dirname, join, resolve } from "node:path";
import { SceneBuilder } from "./scene.ts";
import type { SceneDoc } from "./types.ts";

/** Input accepted by runner functions: a builder, plain document, or path on disk. */
export type SceneInput = SceneBuilder | SceneDoc | string;

/** Common options for invoking the `nakkash` binary. */
export interface BinaryOptions {
  /** Path to the `nakkash` executable (default `process.env.NAKKASH_BIN ?? "nakkash"`). */
  bin?: string;
  /** Working directory for relative asset paths inside the scene. */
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
}

/** One parsed diagnostic line from `nakkash check`. */
export interface CheckFinding {
  severity: "E" | "W";
  line: string;
  fix?: string;
}

/** Structured outcome of `nakkash check`. */
export interface CheckResult {
  ok: boolean;
  exitCode: number;
  checkedCount: number | null;
  errors: CheckFinding[];
  warnings: CheckFinding[];
  stdout: string;
  stderr: string;
  durationMs: number;
}

/** Options for `renderScene(...)`. */
export interface RenderOptions extends BinaryOptions {
  /** Output video file (`.mp4`) or PNG directory (`--out`). */
  out?: string;
  /** Render a single frame (`--frame`). */
  frame?: number;
  /** Render an inclusive frame range (`--frames A-B`). */
  frames?: `${number}-${number}` | [number, number];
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
  durationMs: number;
}

/** Options for `renderContactSheet(...)`. */
export interface ContactSheetOptions extends BinaryOptions {
  /** Frame numbers to sample into the contact sheet. */
  frames: number[];
  /** Destination PNG path for the tiled sheet. */
  out: string;
  /** Number of columns in the grid (default `min(frames.length, 4)`). */
  columns?: number;
  /** Width of each tile in pixels (default `640`). */
  tileWidth?: number;
  /** Quality passed to `nakkash render` (default `"fast"`). */
  quality?: "precise" | "fast";
  /** Path to `ffmpeg` executable (default `"ffmpeg"`). */
  ffmpegBin?: string;
}

/** Structured outcome of `renderContactSheet(...)`. */
export interface ContactSheetResult {
  ok: boolean;
  outPath: string;
  frames: number[];
  durationMs: number;
  stderr: string;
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

function withSceneFile<T>(
  input: SceneInput,
  cwd: string | undefined,
  fn: (scenePath: string) => T,
): T {
  if (typeof input === "string") {
    return fn(resolve(cwd ?? process.cwd(), input));
  }
  const dir = mkdtempSync(join(tmpdir(), "nakkash-sdk-"));
  const filePath = join(dir, "scene.json");
  try {
    writeFileSync(filePath, serialiseInput(input, false), "utf8");
    return fn(filePath);
  } finally {
    rmSync(dir, { recursive: true, force: true });
  }
}

/** Parses `nakkash check` stdout lines into structured findings. */
export function parseCheckOutput(stdout: string): {
  checkedCount: number | null;
  errors: CheckFinding[];
  warnings: CheckFinding[];
} {
  const errors: CheckFinding[] = [];
  const warnings: CheckFinding[] = [];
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
    if (line.startsWith("E ") || line.startsWith("W ")) {
      const severity = line[0] as "E" | "W";
      const fixIdx = line.indexOf("; fix:");
      const fix = fixIdx >= 0 ? line.slice(fixIdx + 6).trim() : undefined;
      lastFinding = fix ? { severity, line, fix } : { severity, line };
      if (severity === "E") errors.push(lastFinding);
      else warnings.push(lastFinding);
      continue;
    }
    if (line.startsWith("fix:") && lastFinding) {
      lastFinding.fix = line.slice(4).trim();
    }
  }

  return { checkedCount, errors, warnings };
}

/** Runs `nakkash check` on a scene and returns structured findings. */
export function checkScene(
  input: SceneInput,
  opts: CheckOptions = {},
): CheckResult {
  const bin = resolveBin(opts);
  const started = performance.now();

  return withSceneFile(input, opts.cwd, (scenePath) => {
    const args = ["check", scenePath];
    if (opts.baseline) args.push("--baseline", opts.baseline);
    if (opts.threads !== undefined) args.push("--threads", String(opts.threads));
    if (opts.timings) args.push("--timings");

    const proc = spawnSync(bin, args, {
      cwd: opts.cwd ?? dirname(scenePath),
      encoding: "utf8",
    });

    if (proc.error) {
      throw new Error(`failed to run "${bin}": ${proc.error.message}`);
    }

    const stdout = proc.stdout ?? "";
    const stderr = proc.stderr ?? "";
    const parsed = parseCheckOutput(stdout);
    const exitCode = proc.status ?? 1;

    return {
      ok: exitCode === 0 && parsed.errors.length === 0,
      exitCode,
      checkedCount: parsed.checkedCount,
      errors: parsed.errors,
      warnings: parsed.warnings,
      stdout,
      stderr,
      durationMs: Math.round(performance.now() - started),
    };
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

/** Runs `nakkash render` on a scene for full video, PNG frames, or SHA-256 digests. */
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
    if (opts.frames !== undefined) {
      const range = Array.isArray(opts.frames)
        ? `${opts.frames[0]}-${opts.frames[1]}`
        : opts.frames;
      args.push("--frames", range);
    }
    if (opts.quality) args.push("--quality", opts.quality);
    if (opts.codec) args.push("--codec", opts.codec);
    if (opts.videoQuality) args.push("--video-quality", opts.videoQuality);
    if (opts.gpu) args.push("--gpu");
    if (opts.dither) args.push("--dither");
    if (opts.digest) args.push("--digest");
    if (opts.threads !== undefined) args.push("--threads", String(opts.threads));
    if (opts.timings) args.push("--timings");

    const proc = spawnSync(bin, args, {
      cwd: opts.cwd ?? dirname(scenePath),
      encoding: "utf8",
    });

    if (proc.error) {
      throw new Error(`failed to run "${bin}": ${proc.error.message}`);
    }

    const stdout = proc.stdout ?? "";
    const stderr = proc.stderr ?? "";
    const exitCode = proc.status ?? 1;
    const digests = opts.digest ? parseDigests(stdout) : [];

    return {
      ok: exitCode === 0,
      exitCode,
      stdout,
      stderr,
      digests,
      durationMs: Math.round(performance.now() - started),
    };
  });
}

/**
 * Renders selected milestone frames with `nakkash render --frame` and tiles
 * them into a single PNG contact sheet using `ffmpeg`.
 */
export function renderContactSheet(
  input: SceneInput,
  opts: ContactSheetOptions,
): ContactSheetResult {
  if (opts.frames.length === 0) {
    throw new Error("renderContactSheet requires at least one frame number");
  }
  const started = performance.now();
  const outPath = resolve(opts.cwd ?? process.cwd(), opts.out);
  const cols = opts.columns ?? Math.min(opts.frames.length, 4);
  const rows = Math.ceil(opts.frames.length / cols);
  const tileWidth = opts.tileWidth ?? 640;
  const ffmpeg = opts.ffmpegBin ?? "ffmpeg";

  const frameDir = mkdtempSync(join(tmpdir(), "nakkash-sheet-"));
  try {
    return withSceneFile(input, opts.cwd, (scenePath) => {
      const inputs: string[] = [];
      for (const frameNum of opts.frames) {
        const res = renderScene(scenePath, {
          bin: opts.bin,
          cwd: opts.cwd,
          frame: frameNum,
          out: frameDir,
          quality: opts.quality ?? "fast",
          threads: opts.threads,
        });
        if (!res.ok) {
          return {
            ok: false,
            outPath,
            frames: opts.frames,
            durationMs: Math.round(performance.now() - started),
            stderr: res.stderr || res.stdout,
          };
        }
        const padded = String(frameNum).padStart(5, "0");
        inputs.push(join(frameDir, `frame-${padded}.png`));
      }

      const ffArgs: string[] = ["-y", "-hide_banner", "-loglevel", "error"];
      for (const file of inputs) {
        ffArgs.push("-i", file);
      }
      const scaleChain = inputs
        .map((_, idx) => `[${idx}:v]scale=${tileWidth}:-1[v${idx}]`)
        .join(";");
      const concatInputs = inputs.map((_, idx) => `[v${idx}]`).join("");
      const filter = `${scaleChain};${concatInputs}concat=n=${inputs.length}:v=1:a=0,tile=${cols}x${rows}:padding=8:margin=8:color=0x111318`;

      ffArgs.push("-filter_complex", filter, "-frames:v", "1", outPath);

      const proc = spawnSync(ffmpeg, ffArgs, { encoding: "utf8" });
      if (proc.error) {
        throw new Error(`failed to run "${ffmpeg}": ${proc.error.message}`);
      }

      return {
        ok: (proc.status ?? 1) === 0,
        outPath,
        frames: opts.frames,
        durationMs: Math.round(performance.now() - started),
        stderr: proc.stderr ?? "",
      };
    });
  } finally {
    rmSync(frameDir, { recursive: true, force: true });
  }
}

const CLI_HELP = `Usage: bun run <scene.ts> [options]

Options:
  --scale <n>           Resolution multiplier (1 = 1080p, 2 = 4K)
  --write <path>        Write scene JSON to disk
  --json-only           Print scene JSON to stdout and exit
  --pretty              Pretty-print emitted JSON
  --out <file|dir>      Render MP4 video or PNG frames via nakkash
  --frame <n>           Render one frame
  --frames <a-b>        Render an inclusive frame range
  --sheet <f1,f2,...>   Render milestone frames into a tiled PNG contact sheet
  --fast                Use --quality fast for preview renders
  --gpu                 Enable GPU acceleration for preview renders
  --dither              Enable ordered dither
  --codec <name>        h264 | hevc | prores | av1
  --video-quality <q>   draft | web | master
  --digest              Print per-frame SHA-256 digests without writing files
  --timings             Print nakkash step timings
  --no-check            Skip nakkash check before rendering
  --bin <path>          Explicit path to nakkash binary
  -h, --help            Show this help
`;

/**
 * Drop-in CLI entrypoint for any TypeScript scene script.
 *
 * Default behaviour (`bun run film.ts`) builds the scene and runs `nakkash check`.
 */
export function runCli(
  sceneOrFactory:
    | SceneBuilder
    | SceneDoc
    | ((ctx: CliBuildContext) => SceneBuilder | SceneDoc),
  argv: string[] = process.argv.slice(2),
): number {
  let scale = 1;
  let writePath: string | undefined;
  let jsonOnly = false;
  let pretty = false;
  let out: string | undefined;
  let frame: number | undefined;
  let frames: `${number}-${number}` | undefined;
  let sheetFrames: number[] | undefined;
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
    switch (arg) {
      case "-h":
      case "--help":
        process.stdout.write(CLI_HELP);
        return 0;
      case "--scale":
        scale = Number(takeValue(i++, arg));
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
      case "--out":
        out = takeValue(i++, arg);
        break;
      case "--frame":
        frame = Number(takeValue(i++, arg));
        break;
      case "--frames":
        frames = takeValue(i++, arg) as `${number}-${number}`;
        break;
      case "--sheet":
        sheetFrames = takeValue(i++, arg)
          .split(",")
          .map((s) => Number(s.trim()))
          .filter((n) => Number.isFinite(n));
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

  if (writePath) {
    process.stderr.write(`wrote ${target}\n`);
  }

  if (!skipCheck) {
    const check = checkScene(target, { bin, timings });
    if (check.stdout) process.stdout.write(check.stdout);
    if (check.stderr) process.stderr.write(check.stderr);
    if (!check.ok) {
      return check.exitCode || 1;
    }
  }

  if (sheetFrames && sheetFrames.length > 0) {
    const sheetOut = out ?? "contact-sheet.png";
    const sheet = renderContactSheet(target, {
      bin,
      frames: sheetFrames,
      out: sheetOut,
      quality: quality ?? "fast",
    });
    if (sheet.stderr) process.stderr.write(sheet.stderr);
    if (!sheet.ok) return 1;
    process.stderr.write(
      `sheet ${sheet.outPath} (${sheet.frames.length} frames, ${sheet.durationMs}ms)\n`,
    );
    return 0;
  }

  if (out || digest || frame !== undefined || frames !== undefined) {
    const res = renderScene(target, {
      bin,
      out,
      frame,
      frames,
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
