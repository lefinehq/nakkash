/**
 * The scripts of the skills, run as a user has them: copied into a project of
 * their own beside the SDK, under Node and under Bun.
 */
import { afterAll, beforeAll, describe, expect, test } from "bun:test";
import { spawnSync } from "node:child_process";
import { chmodSync, cpSync, existsSync, mkdirSync, mkdtempSync, readFileSync, readdirSync, rmSync, symlinkSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join, resolve } from "node:path";
import { RATE, type Sound, loudness, mastered, peak, readWav, writeWav } from "../../../skills/nakkash-sound/master.ts";

const REPO = resolve(import.meta.dir, "../../..");
const BIN = process.env.NAKKASH_BIN ?? "nakkash";
const hasNakkash = spawnSync(BIN, ["--version"]).status === 0;
const SKILLS = ["nakkash-shots", "nakkash-data", "nakkash-sound"];

/** Sines of `[dBFS, seconds]` one after the other, eased in and out: an abrupt start is a peak of its own. */
function tone(parts: [number, number][], hz = 1000, degrees = 0): Sound {
  const length = parts.reduce((sum, [, s]) => sum + s * RATE, 0);
  const wave = new Float32Array(length);
  let at = 0;
  for (const [db, seconds] of parts) {
    for (const end = at + seconds * RATE; at < end; at++) {
      const ease = Math.min(1, at / 480, (length - at) / 480);
      wave[at] = ease * 10 ** (db / 20) * Math.sin((2 * Math.PI * hz * at) / RATE + (degrees * Math.PI) / 180);
    }
  }
  return [wave, wave.slice()];
}

describe("the loudness meter", () => {
  // EBU Tech 3341, table 1: cases 1 to 5.
  test.each([
    [-23, [[-23, 20]]],
    [-33, [[-33, 20]]],
    [-23, [[-36, 10], [-23, 60], [-36, 10]]],
    [-23, [[-72, 10], [-36, 10], [-23, 60], [-36, 10], [-72, 10]]],
    [-23, [[-26, 20], [-20, 20.1], [-26, 20]]],
  ] as [number, [number, number][]][])("reads %d LUFS as EBU Tech 3341 asks", (want, parts) => {
    expect(Math.abs(loudness(tone(parts)) - want)).toBeLessThan(0.1);
  });

  // Cases 15 to 18: the peak lies between the samples.
  test.each([[4, 0], [4, 45], [6, 60], [8, 67.5]])("reads the true peak at fs/%d, %d°", (part, degrees) => {
    const got = peak(tone([[-6, 1]], RATE / part, degrees));
    expect(got).toBeLessThan(-5.8);
    expect(got).toBeGreaterThan(-6.4);
  });

  test("a peak in a quiet sound is read as well as in a loud one", () => {
    expect(Math.abs(peak(tone([[-46, 1]], RATE / 4, 45)) + 46)).toBeLessThan(0.2);
  });

  test("mastering reaches the loudness and holds every peak", () => {
    const sound = tone([[-30, 12]]);
    for (let hit = 0; hit < 10; hit++) {
      for (let i = 0; i < 2400; i++) {
        for (const channel of sound) channel[hit * RATE + 9000 + i]! += Math.exp(-i / 500) * Math.sin(i / 9 + hit);
      }
    }
    const done = mastered(sound, -14);
    expect(Math.abs(loudness(done) + 14)).toBeLessThan(0.5);
    expect(peak(done)).toBeLessThan(-1.95);
  });
});

let project = "";
beforeAll(() => {
  project = mkdtempSync(join(tmpdir(), "nakkash-skills-"));
  mkdirSync(join(project, "node_modules/@nakkash"), { recursive: true });
  symlinkSync(join(REPO, "packages/sdk"), join(project, "node_modules/@nakkash/sdk"), "junction");
  for (const skill of SKILLS) cpSync(join(REPO, "skills", skill), join(project, "skills", skill), { recursive: true });
  // What `npm init` writes today, which a skill's own package.json has to stand against.
  writeFileSync(join(project, "package.json"), '{"name":"film","type":"commonjs"}');
  const box = { id: "box", rect: "200x200", at: "center center", fill: "#e5484d", anim: { x: [[0, 100], [59, 300]] } };
  writeFileSync(join(project, "film.json"), JSON.stringify({ nakkash: 1, size: "640x360", fps: 30, dur: "4s", bg: "#111111", labels: { cut: "60f" }, layers: [box] }));
  // A stand-in for earshot: the same sound for every wish, loudest 0.2 s in.
  const click = Float32Array.from({ length: RATE / 2 }, (_, i) => 0.5 * Math.exp(-Math.abs(i - 0.2 * RATE) / 400) * Math.sin(i / 7));
  writeWav(join(project, "click.wav"), [click, click.slice()]);
  writeWav(join(project, "music.wav"), tone([[-20, 4]], 220));
  writeFileSync(
    join(project, "earshot"),
    `#!/usr/bin/env node
const { copyFileSync, mkdirSync, readFileSync, writeFileSync } = require("node:fs");
const args = process.argv.slice(2);
if (args[0] === "--version") { console.log("earshot 1.0.0"); process.exit(0); }
const { sounds } = JSON.parse(readFileSync(args[2], "utf8"));
if (sounds.some((s) => s.sound === "no/such")) { console.error("no design no/such"); process.exit(1); }
mkdirSync(args[4], { recursive: true });
for (const s of sounds) copyFileSync(${JSON.stringify(join(project, "click.wav"))}, args[4] + "/" + s.name + ".wav");
writeFileSync(args[4] + "/manifest.json", JSON.stringify({ sounds: sounds.map((s) => ({ name: s.name, file: s.name + ".wav" })) }));
console.log("made\\n" + sounds.length + " sounds");
`,
  );
  chmodSync(join(project, "earshot"), 0o755);
});
afterAll(() => rmSync(project, { recursive: true, force: true }));

function run(runtime: string, args: string[], env: Record<string, string> = {}) {
  return spawnSync(runtime, args, {
    cwd: project,
    encoding: "utf8",
    env: { ...process.env, NAKKASH_BIN: BIN, EARSHOT_BIN: join(project, "earshot"), ...env },
  });
}
const read = (name: string) => JSON.parse(readFileSync(join(project, name), "utf8"));
const cues = (name: string, list: unknown): string => {
  writeFileSync(join(project, name), JSON.stringify(list));
  return name;
};

describe.if(hasNakkash).each(["node", "bun"])("the skills' scripts under %s", (runtime) => {
  const SOUND = "skills/nakkash-sound/sound.ts";

  test("a hit's loudest moment lands on its frame and stands over the music", () => {
    const list = cues("cues.json", [
      { at: 0, until: "4s", file: "music.wav", volume: 0.5, stops: ["cut-10f"] },
      { at: "cut", want: "a click", over: 14 },
    ]);
    const done = run(runtime, [SOUND, "film.json", list, "--write", `laid-${runtime}.json`]);
    expect(done.stderr).toBe("");
    expect(done.status).toBe(0);
    expect(run(BIN, ["render", `laid-${runtime}.json`, "--out", "mix.wav"]).status).toBe(0);
    const [left] = readWav(join(project, "mix.wav"));
    const loudest = left!.reduce((best, v, i) => (Math.abs(v) > Math.abs(left![best]!) ? i : best), 0);
    expect(Math.abs(loudest / RATE - 2)).toBeLessThan(1 / 30);
    // The music is silent just before frame 50, where it comes back.
    expect(Math.max(...left!.slice(1.5 * RATE, 1.6 * RATE).map(Math.abs))).toBeLessThan(0.001);
  }, 30_000);

  test("laying twice leaves one set of sounds", () => {
    const list = cues("again.json", [{ at: 30, sound: "tick/key" }]);
    run(runtime, [SOUND, "film.json", list, "--write", "once.json"]);
    run(runtime, [SOUND, "once.json", list, "--write", "twice.json"]);
    expect(read("twice.json").layers).toEqual(read("once.json").layers);
  }, 30_000);

  test("the finished film has the loudness asked for and leaves nothing behind", () => {
    const list = cues("film-cues.json", [{ at: 0, until: "4s", file: "music.wav" }, { at: "cut", want: "a click" }]);
    const done = run(runtime, [SOUND, "film.json", list, "-o", "final.mov", "--to", "-18"]);
    expect(done.stderr).toBe("");
    const [, level] = /final\.mov: (\S+) LUFS/.exec(done.stdout)!;
    expect(Math.abs(Number(level) + 18)).toBeLessThan(0.5);
    expect(existsSync(join(project, "final.mov"))).toBe(true);
    expect(readdirSync(project).filter((name) => name.startsWith(".nakkash"))).toEqual([]);
  }, 60_000);

  test.each([
    [[{ want: "a click", volum: 1 }], "cue 1 has `volum`"],
    [[{ at: 3 }], "cue 1 has no `want`, `sound` or `file`"],
    [[{ file: "gone.wav" }], "cue 1: no file at gone.wav"],
    [[{ at: "nope+3f", file: "click.wav" }], 'no label "nope"; the film has cut'],
    [[{ file: "click.wav", stops: [10] }], "only a bed stops"],
    [[{ sound: "no/such" }], "earshot: no design no/such"],
  ])("a wrong cue is one clear line: %j", (list, message) => {
    const done = run(runtime, [SOUND, "film.json", cues("wrong.json", list), "--write", "wrong-out.json"]);
    expect(done.status).toBe(2);
    expect(done.stderr).toContain(message);
    expect(done.stderr.trim().split("\n")).toHaveLength(1);
  }, 30_000);

  const wide = () => ({ ...read("film.json"), size: "1920x1080" });

  test("a shot is placed from the command line and the film is checked", () => {
    writeFileSync(join(project, "wide.json"), JSON.stringify({ ...wide(), dur: "5s" }));
    const done = run(runtime, ["skills/nakkash-shots/place.ts", "wide.json", "lockup", "--at", "1s", "-o", "placed.json"]);
    expect(done.stderr).toBe("");
    expect(done.status).toBe(0);
  }, 60_000);

  // Every shot by itself is held to `nakkash check` in the CLI's `examples` test.
  test("a film takes all the shots at once, each under names of its own", () => {
    const shots = readdirSync(join(project, "skills/nakkash-shots/shots")).map((name) => name.replace(".json", ""));
    expect(shots).toHaveLength(22);
    writeFileSync(join(project, "wide.json"), JSON.stringify({ ...wide(), dur: `${shots.length * 5}s` }));
    writeFileSync(
      join(project, "all.mts"),
      `import { readFileSync, writeFileSync } from "node:fs";
import { placeShot } from "./skills/nakkash-shots/place.ts";
const film = JSON.parse(readFileSync("wide.json", "utf8"));
${JSON.stringify(shots)}.forEach((shot, i) => placeShot(film, shot, { at: \`\${i * 5}s\` }));
writeFileSync("all.json", JSON.stringify(film));
`,
    );
    const done = run(runtime, ["all.mts"]);
    expect(done.stderr).toBe("");
    // A frame inside each shot, all in one run.
    const frames = shots.map((_, i) => (i * 5 + 2) * 30).join(",");
    const sheet = run(BIN, ["render", "all.json", "--quality", "fast", "--frames", frames, "--digest"]);
    expect(sheet.stderr).toBe("");
    const digests = sheet.stdout.trim().split("\n");
    expect(new Set(digests.map((line) => line.split(" ").at(-1))).size).toBe(22);
  }, 60_000);

  test("a chart is made from a table and agrees with it", () => {
    const args = ["skills/nakkash-data/chart.ts", "race", "skills/nakkash-data/data/ice-cream.csv", "--verify", "--write", "race.json"];
    const done = run(runtime, args);
    expect(done.stderr.replace(/^wrote .*\n/, "")).toBe("");
    expect(done.status).toBe(0);
    expect(read("race.json").layers.length).toBeGreaterThan(0);
  }, 60_000);
});
