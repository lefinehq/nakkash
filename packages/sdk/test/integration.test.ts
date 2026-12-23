import { describe, expect, test } from "bun:test";
import { spawnSync } from "node:child_process";
import { existsSync, mkdtempSync, rmSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import {
  checkScene,
  renderContactSheet,
  renderScene,
  verifyScene,
} from "../src/runner.ts";
import { buildTwoBeat } from "../examples/two-beat.ts";

const bin = process.env.NAKKASH_BIN ?? "nakkash";
const hasNakkash = spawnSync(bin, ["--version"], { encoding: "utf8" }).status === 0;
const helpOut = hasNakkash
  ? spawnSync(bin, ["render", "--help"], { encoding: "utf8" }).stdout ?? ""
  : "";
const hasNativeSheet = helpOut.includes("--sheet");

describe.if(hasNakkash)("live nakkash CLI integration", () => {
  test("two-beat example passes nakkash check with zero errors and zero warnings at 1080p", () => {
    const scene = buildTwoBeat(1);
    const res = checkScene(scene, { bin });
    expect(res.stderr).toBe("");
    expect(res.errors).toEqual([]);
    expect(res.warnings).toEqual([]);
    expect(res.ok).toBe(true);
    expect(res.checkedCount).not.toBeNull();
  }, 20_000);

  test("two-beat example passes nakkash check with zero errors and zero warnings at 4K", () => {
    const scene = buildTwoBeat(2);
    const res = checkScene(scene, { bin });
    expect(res.stderr).toBe("");
    expect(res.errors).toEqual([]);
    expect(res.warnings).toEqual([]);
    expect(res.ok).toBe(true);
  }, 30_000);

  test("two-beat example renders deterministic frame digests across beats", () => {
    const scene = buildTwoBeat(1);
    const r1 = renderScene(scene, { bin, frame: 24, quality: "fast", digest: true });
    const r2 = renderScene(scene, { bin, frame: 24, quality: "fast", digest: true });
    expect(r1.ok).toBe(true);
    expect(r1.digests.length).toBe(1);
    expect(r1.digests).toEqual(r2.digests);

    const outro = renderScene(scene, { bin, frame: 84, quality: "fast", digest: true });
    expect(outro.ok).toBe(true);
    expect(outro.digests[0]).not.toBe(r1.digests[0]);
  }, 20_000);

  test.if(hasNativeSheet)(
    "verifyScene and renderContactSheet run natively with zero ffmpeg and track unchanged frames",
    () => {
      const dir = mkdtempSync(join(tmpdir(), "nakkash-sdk-verify-"));
      try {
        const scene = buildTwoBeat(1);
        const sheetOut = join(dir, "qa.png");
        const stateFile = join(dir, "state.json");

        const first = verifyScene(scene, {
          bin,
          sheetOut,
          stateFile,
          tileWidth: 320,
        });
        expect(first.ok).toBe(true);
        expect(first.check.ok).toBe(true);
        expect(first.sheet?.ok).toBe(true);
        expect(existsSync(sheetOut)).toBe(true);
        expect(first.sheet?.frames.length).toBeGreaterThanOrEqual(2);
        expect(first.changedFrames?.length).toBe(first.sheet?.frames.length);
        expect(first.unchangedFrames).toEqual([]);

        // Second pass with identical scene reports zero changed frames.
        const second = verifyScene(scene, {
          bin,
          sheetOut,
          stateFile,
          tileWidth: 320,
        });
        expect(second.ok).toBe(true);
        expect(second.changedFrames).toEqual([]);
        expect(second.unchangedFrames?.length).toBe(second.sheet?.frames.length);

        // Standalone native contact sheet on one named beat.
        const beatSheet = join(dir, "intro.png");
        const cs = renderContactSheet(scene, {
          bin,
          beat: "intro",
          out: beatSheet,
          tileWidth: 240,
        });
        expect(cs.ok).toBe(true);
        expect(existsSync(beatSheet)).toBe(true);
      } finally {
        rmSync(dir, { recursive: true, force: true });
      }
    },
    30_000,
  );
});
