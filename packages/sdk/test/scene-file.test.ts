/** Where a built scene is written for a run, and that it does not stay there. */

import { afterEach, beforeEach, describe, expect, test } from "bun:test";
import { spawn, spawnSync } from "node:child_process";
import {
  chmodSync,
  mkdirSync,
  mkdtempSync,
  readdirSync,
  realpathSync,
  rmSync,
  writeFileSync,
} from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { checkScene, renderScene } from "../src/runner.ts";
import { createScene } from "../src/scene.ts";

const nakkash = process.env.NAKKASH_BIN ?? "nakkash";
const hasNakkash = spawnSync(nakkash, ["--version"]).status === 0;

let folder: string;
/** Stands in for `nakkash`: prints the path of the scene it was given. */
let echo: string;

function script(name: string, body: string): string {
  const path = join(folder, "bin", name);
  writeFileSync(path, `#!/bin/sh\n${body}\n`);
  chmodSync(path, 0o755);
  return path;
}

beforeEach(() => {
  folder = realpathSync(mkdtempSync(join(tmpdir(), "nakkash-sdk-test-")));
  mkdirSync(join(folder, "bin"));
  mkdirSync(join(folder, "film"));
  echo = script("echo", 'test -f "$2" && echo "$2"');
});

afterEach(() => {
  chmodSync(join(folder, "film"), 0o755);
  rmSync(folder, { recursive: true, force: true });
});

const scene = () => createScene({ fps: 30, dur: "1s" });

describe("the file a built scene is written to", () => {
  test("lies in cwd, and is gone after the run", () => {
    const film = join(folder, "film");
    const seen = checkScene(scene(), { bin: echo, cwd: film }).stdout.trim();
    expect(seen.startsWith(`${film}/.nakkash-sdk-`)).toBe(true);
    expect(readdirSync(film)).toEqual([]);
  });

  test("is gone after a run that could not start", () => {
    const film = join(folder, "film");
    const bin = join(folder, "none");
    expect(() => checkScene(scene(), { bin, cwd: film })).toThrow("failed to run");
    expect(readdirSync(film)).toEqual([]);
  });

  test.if(process.getuid?.() !== 0)("lies elsewhere when cwd cannot be written to", () => {
    const film = join(folder, "film");
    chmodSync(film, 0o555);
    const res = checkScene(scene(), { bin: echo, cwd: film });
    expect(res.exitCode).toBe(0);
    expect(res.stdout.startsWith(film)).toBe(false);
  });

  test.each(["bun", "node"])("is gone after Ctrl-C, which ends the program: %s", async (runtime) => {
    if (spawnSync(runtime, ["--version"]).status !== 0) return;
    const film = join(folder, "film");
    const slow = script("slow", "echo started >&2\nexec sleep 20");
    const program = join(folder, "program.ts");
    const src = join(import.meta.dir, "../src/index.ts");
    writeFileSync(
      program,
      `import { createScene, checkScene } from ${JSON.stringify(src)};
for (let i = 0; i < 2; i++) checkScene(createScene(), { bin: ${JSON.stringify(slow)} });
`,
    );
    // Ctrl-C reaches every process of the group, as here.
    const child = spawn(runtime, [program], { cwd: film, detached: true, stdio: "ignore" });
    const ended = new Promise((done) => child.on("exit", (_, signal) => done(signal)));
    while (readdirSync(film).length === 0) await Bun.sleep(20);
    await Bun.sleep(300);
    process.kill(-child.pid!, "SIGINT");
    expect(await ended).toBe("SIGINT");
    expect(readdirSync(film)).toEqual([]);
  }, 15_000);

  test.if(hasNakkash)("has the files it names beside it", () => {
    const film = join(folder, "film");
    const still = createScene({ width: 64, height: 64, fps: 30, dur: "1s" });
    still.rect({ id: "r", w: 32, h: 32, fill: "#FFFFFF", at: "center center" });
    mkdirSync(join(film, "img"));
    const out = "img/still.png";
    expect(renderScene(still, { bin: nakkash, cwd: film, frame: 0, out }).stderr).toBe("");

    const other = createScene({ width: 64, height: 64, fps: 30, dur: "1s" });
    other.image({ id: "still", image: out, box: [64, 64], at: "center center" });
    const res = renderScene(other, { bin: nakkash, cwd: film, frame: 0, digest: true });
    expect(res.stderr).toBe("");
    expect(res.digests.length).toBe(1);
    expect(readdirSync(film)).toEqual(["img"]);
  });
});
