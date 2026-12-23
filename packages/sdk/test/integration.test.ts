import { describe, expect, test } from "bun:test";
import { spawnSync } from "node:child_process";
import { checkScene, renderScene } from "../src/runner.ts";
import { buildTwoBeat } from "../examples/two-beat.ts";

const bin = process.env.NAKKASH_BIN ?? "nakkash";
const hasNakkash = spawnSync(bin, ["--version"], { encoding: "utf8" }).status === 0;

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
});
