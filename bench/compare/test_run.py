#!/usr/bin/env python3
"""Unit tests for the reproducible 3-engine benchmark suite."""

from __future__ import annotations

import importlib.util
import json
from pathlib import Path
import sys
import tempfile
import unittest
from unittest import mock

BENCH_DIR = Path(__file__).resolve().parent
SPEC = importlib.util.spec_from_file_location("compare_run", BENCH_DIR / "run.py")
assert SPEC is not None and SPEC.loader is not None
run_mod = importlib.util.module_from_spec(SPEC)
sys.modules["compare_run"] = run_mod
SPEC.loader.exec_module(run_mod)


class CompareBenchTests(unittest.TestCase):
    def test_rss_to_mib_matches_platform_units(self) -> None:
        self.assertAlmostEqual(run_mod.rss_to_mib(1024 * 1024, "Linux"), 1024.0)
        self.assertAlmostEqual(run_mod.rss_to_mib(1024 * 1024 * 1024, "Darwin"), 1024.0)

    def test_summarize_runs_computes_cold_and_warm_stats(self) -> None:
        summary = run_mod.summarize_runs([2.0, 1.0, 0.5, 1.5], [120.0, 90.0, 100.0, 95.0], 150)
        self.assertEqual(summary["cold_seconds"], 2.0)
        self.assertEqual(summary["warm_seconds"], [1.0, 0.5, 1.5])
        self.assertEqual(summary["warm_median_seconds"], 1.0)
        self.assertEqual(summary["warm_min_seconds"], 0.5)
        self.assertEqual(summary["warm_max_seconds"], 1.5)
        self.assertEqual(summary["warm_median_fps"], 150.0)
        self.assertEqual(summary["cold_peak_rss_mib"], 120.0)
        self.assertEqual(summary["warm_peak_rss_mib"], 100.0)

    def test_summarize_runs_single_entry_falls_back_to_cold(self) -> None:
        summary = run_mod.summarize_runs([0.25], [40.0], 150)
        self.assertEqual(summary["cold_seconds"], 0.25)
        self.assertEqual(summary["warm_median_seconds"], 0.25)
        self.assertEqual(summary["warm_median_fps"], 600.0)

    def test_summarize_runs_rejects_empty(self) -> None:
        with self.assertRaises(ValueError):
            run_mod.summarize_runs([], [], 150)

    def test_parse_engine_list_dedupes_and_validates(self) -> None:
        self.assertEqual(run_mod.parse_engine_list("nakkash, remotion, nakkash"), ["nakkash", "remotion"])
        with self.assertRaises(ValueError):
            run_mod.parse_engine_list("")
        with self.assertRaises(ValueError):
            run_mod.parse_engine_list("nakkash,unknown")

    def test_count_engine_tokens_uses_counter_and_handles_missing(self) -> None:
        spec = run_mod.ENGINES["nakkash"]
        counted = run_mod.count_engine_tokens(spec, lambda s: len(s.split()), check_text="OK 41")
        self.assertGreater(counted["scene_bytes"], 0)
        self.assertGreater(counted["scene_tokens"], 0)
        self.assertEqual(counted["check_tokens"], 2)

        missing = run_mod.count_engine_tokens(spec, None, check_text="OK 41")
        self.assertIsNone(missing["scene_tokens"])
        self.assertIsNone(missing["edit_tokens"])
        self.assertIsNone(missing["check_tokens"])

    def test_spec_and_fixtures_agree_on_geometry_and_timing(self) -> None:
        spec = json.loads((BENCH_DIR / "spec.json").read_text(encoding="utf-8"))
        self.assertEqual(spec["width"], 1920)
        self.assertEqual(spec["height"], 1080)
        self.assertEqual(spec["fps"], 30)
        self.assertEqual(spec["duration_frames"], 150)
        self.assertEqual(spec["cards"]["count"], 5)
        self.assertEqual(spec["cards"]["centers_x"], [360, 660, 960, 1260, 1560])

        nakkash_scene = json.loads((BENCH_DIR / "nakkash" / "reference.json").read_text(encoding="utf-8"))
        self.assertEqual(nakkash_scene["size"], "1920x1080")
        self.assertEqual(nakkash_scene["fps"], 30)
        self.assertEqual(nakkash_scene["dur"], "5s")
        self.assertEqual(nakkash_scene["bg"], spec["background"])
        cards = [layer for layer in nakkash_scene["layers"] if layer["id"].startswith("card")]
        self.assertEqual(len(cards), 5)
        for idx, card in enumerate(cards):
            self.assertEqual(card["at"], f"{spec['cards']['centers_x'][idx]} {spec['cards']['center_y']}")
            self.assertEqual(card["offset"], f"{15 + idx * 6}f")

        remotion_scene = (BENCH_DIR / "remotion" / "src" / "Scene.tsx").read_text(encoding="utf-8")
        self.assertIn("CARD_COUNT = 5", remotion_scene)
        self.assertIn("CARD_WIDTH = 260", remotion_scene)
        self.assertIn("CARD_HEIGHT = 380", remotion_scene)
        self.assertIn("Easing.bezier(0, 0, 0.58, 1)", remotion_scene)

        hyperframes_html = (BENCH_DIR / "hyperframes" / "index.html").read_text(encoding="utf-8")
        self.assertIn('data-width="1920"', hyperframes_html)
        self.assertIn('data-height="1080"', hyperframes_html)
        self.assertIn('data-duration="5"', hyperframes_html)
        for idx, cx in enumerate(spec["cards"]["centers_x"], start=1):
            left = cx - spec["cards"]["width"] // 2
            self.assertIn(f"#card{idx} {{ left: {left}px; }}", hyperframes_html)

    def test_tokens_only_cli_writes_json_and_summary(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            out_dir = Path(tmp) / "out"
            rc = run_mod.main(["--tokens-only", "--out", str(out_dir)])
            self.assertEqual(rc, 0)
            payload = json.loads((out_dir / "results.json").read_text(encoding="utf-8"))
            self.assertEqual([r["engine"] for r in payload["results"]], ["nakkash", "remotion", "hyperframes"])
            summary = (out_dir / "summary.md").read_text(encoding="utf-8")
            self.assertIn("| Nakkash |", summary)
            self.assertIn("| Remotion |", summary)
            self.assertIn("| HyperFrames |", summary)

    def test_require_all_fails_when_binary_missing(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            with mock.patch.object(run_mod, "resolve_nakkash_bin", return_value=None):
                rc = run_mod.main(["--engines", "nakkash", "--require-all", "--out", tmp])
                self.assertEqual(rc, 1)

    def test_resolve_nakkash_bin_returns_absolute_path(self) -> None:
        resolved = run_mod.resolve_nakkash_bin("bench/compare/run.py")
        self.assertIsNotNone(resolved)
        assert resolved is not None
        self.assertTrue(resolved.is_absolute())

    def test_run_trampoline_captures_output_and_rss(self) -> None:
        import os

        with tempfile.TemporaryDirectory() as tmp:
            res = run_mod._run_trampoline(
                [sys.executable, "-c", "print('ok')"],
                Path(tmp),
                dict(os.environ),
                timeout_s=10.0,
            )
            self.assertEqual(res["exit"], 0)
            self.assertEqual(res["stdout"].strip(), "ok")
            self.assertGreater(res["peak_rss_mib"], 0.0)
            self.assertGreaterEqual(res["elapsed"], 0.0)

    def test_edit_diffs_apply_cleanly(self) -> None:
        import shutil
        import subprocess

        for engine in ("remotion", "hyperframes"):
            with tempfile.TemporaryDirectory() as tmp:
                dst = Path(tmp) / engine
                shutil.copytree(BENCH_DIR / engine, dst)
                proc = subprocess.run(
                    ["patch", "-p1", "--dry-run", "--fuzz=0", "-i", str(dst / "edit.diff")],
                    cwd=dst,
                    stdout=subprocess.PIPE,
                    stderr=subprocess.PIPE,
                    text=True,
                    check=False,
                )
                self.assertEqual(proc.returncode, 0, f"{engine} diff failed: {proc.stdout} {proc.stderr}")
                self.assertNotIn("offset", proc.stdout.lower(), f"{engine} diff had offset: {proc.stdout}")

    def test_d18_and_path_hygiene_in_compare_suite(self) -> None:
        banned_terms = ("after effects", "adobe", "cycore", "/users/")
        for path in sorted(BENCH_DIR.rglob("*")):
            if not path.is_file() or path.name == "test_run.py" or "__pycache__" in path.parts:
                continue
            text = path.read_text(encoding="utf-8").lower()
            for term in banned_terms:
                self.assertNotIn(term, text, f"found disallowed string {term!r} in {path}")


if __name__ == "__main__":
    unittest.main()
