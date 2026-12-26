/**
 * Runs earshot, which makes sound effects from words: https://github.com/Leonxlnx/earshot
 *
 * It is taken from PATH when it is there. Otherwise uv runs it, in a place of
 * its own: the version, the Python and the date of its packages are fixed, so
 * every machine makes the same sounds, and only ready-built packages are
 * taken, so no compiler is needed. Python 3.12 is the one that has them on
 * macOS (both processors), Windows and Linux.
 */
import { spawnSync } from "node:child_process";
import { mkdirSync, mkdtempSync, readFileSync, renameSync, rmSync, writeFileSync } from "node:fs";
import { join } from "node:path";

const VERSION = "1.0.0";
const COMMIT = "7a7f7c5c70d4a763a1eca4b3666af7c77e313f97";
const PACKAGES_UNTIL = "2026-12-20";
const SIZE = "800 MB";
const COMPILED = ["numpy", "scipy", "numba", "llvmlite", "soxr", "soundfile", "cffi"];

/** One sound to make: the fields of earshot's own spec that a cue can set. */
export interface Wanted {
  name: string;
  want?: string;
  sound?: string;
  seed?: number;
  dur?: number;
}

const works = (command: string): boolean => spawnSync(command, ["--version"]).status === 0;

/**
 * The command and first arguments that run earshot here. Only `fetch` lets uv
 * use the network: a film never starts a download of its own accord.
 */
function launcher(fetch = false): [string, string[]] {
  const own = process.env.EARSHOT_BIN ?? "earshot";
  if (works(own)) return [own, []];
  if (process.env.EARSHOT_BIN) throw new Error(`EARSHOT_BIN is ${own}, which does not run`);
  if (!works("uvx")) {
    throw new Error(
      "sounds in words need earshot, which uv runs, and uv is not installed. " +
        "Install it (macOS: brew install uv; Windows: winget install astral-sh.uv; " +
        "others: https://docs.astral.sh/uv/getting-started/installation), or name a `file` in each cue",
    );
  }
  const source = `earshot @ https://github.com/Leonxlnx/earshot/archive/${COMMIT}.tar.gz`;
  const first = [
    ...(fetch ? [] : ["--offline"]),
    ...["--managed-python", "--python", "3.12", "--exclude-newer", PACKAGES_UNTIL],
    ...COMPILED.flatMap((name) => ["--no-build-package", name]),
    ...["--from", source, "earshot"],
  ];
  if (!fetch && spawnSync("uvx", [...first, "--version"]).status !== 0) {
    throw new Error(`earshot is not here yet; fetch it once with \`node sound.ts --setup\` (about ${SIZE} on disk)`);
  }
  return ["uvx", first];
}

/** Fetches earshot, so that the first film does not wait for it. */
export function setUp(): void {
  const [command, first] = launcher(true);
  if (command === "uvx") process.stderr.write(`fetching earshot ${VERSION} and its Python, about ${SIZE} on disk; once\n`);
  // uv shows its progress on stderr.
  const done = spawnSync(command, [...first, "--version"], { encoding: "utf8", stdio: ["ignore", "pipe", "inherit"] });
  if (done.status !== 0) throw new Error("earshot could not be fetched; the lines above say why");
  process.stdout.write(`${done.stdout.trim()} is ready\n`);
}

/**
 * Makes `wanted` in one run, which balances the sounds with each other, and
 * puts them in `folder` as `<name>.wav`. What earshot says of each is printed:
 * the design it chose, and the words it could not follow.
 */
export function make(wanted: Wanted[], folder: string): void {
  if (!wanted.length) return;
  const [command, first] = launcher();
  mkdirSync(folder, { recursive: true });
  // Beside where they go, so a finished sound is moved there whole.
  const work = mkdtempSync(join(folder, ".making-"));
  try {
    const spec = join(work, "spec.json");
    writeFileSync(spec, JSON.stringify({ format: "wav", sounds: wanted }));
    const done = spawnSync(command, [...first, "make", "--spec", spec, "-o", join(work, "out")], {
      encoding: "utf8",
      stdio: ["ignore", "pipe", "pipe"],
    });
    if (done.status !== 0) {
      throw new Error(`earshot: ${(done.stderr || done.stdout).trim().split("\n").at(-1)}`);
    }
    process.stdout.write(done.stdout.split("\n").slice(1).join("\n"));
    const { sounds } = JSON.parse(readFileSync(join(work, "out", "manifest.json"), "utf8")) as {
      sounds: { name: string; file: string }[];
    };
    for (const { name, file } of sounds) renameSync(join(work, "out", file), join(folder, `${name}.wav`));
  } finally {
    rmSync(work, { recursive: true, force: true });
  }
}
