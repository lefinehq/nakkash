#!/usr/bin/env python3
"""Zero-network unit tests for `bench/compare/run.py` and checked-in suite briefs."""

from __future__ import annotations

import json
import sys
import tempfile
import unittest
from pathlib import Path

HERE = Path(__file__).resolve().parent
if str(HERE) not in sys.path:
    sys.path.insert(0, str(HERE))

import run  # noqa: E402


EXPECTED_BRIEFS = [
    ("01-title-card", 1920, 1080, 30.0, 5.0),
    ("02-kinetic-type", 1920, 1080, 30.0, 6.0),
    ("03-lower-third", 1920, 1080, 30.0, 5.0),
    ("04-chart-build", 1920, 1080, 30.0, 6.0),
    ("05-logo-sting", 1920, 1080, 30.0, 4.0),
    ("06-product-promo", 1920, 1080, 30.0, 10.0),
]


class TestBriefsAndReferences(unittest.TestCase):
    def test_all_six_briefs_and_references_exist(self) -> None:
        loaded = run.briefs()
        self.assertEqual(
            [(b["id"], b["width"], b["height"], b["fps"], b["seconds"]) for b in loaded],
            EXPECTED_BRIEFS,
        )
        with tempfile.TemporaryDirectory() as tmp:
            chosen = run.tools(run.TOOLS, Path(tmp), None, Path("nakkash"))
            for brief in loaded:
                for tool in chosen:
                    for src in tool.sources(brief["id"]):
                        self.assertTrue(src.is_file(), f"missing source {src}")
                for tool in chosen:
                    for shared in tool.shared():
                        self.assertTrue(shared.is_file(), f"missing shared source {shared}")

    def test_nakkash_reference_scenes_match_briefs_and_assets(self) -> None:
        for brief_id, width, height, fps, seconds in EXPECTED_BRIEFS:
            scene_path = HERE / "nakkash" / f"{brief_id}.json"
            data = json.loads(scene_path.read_text())
            self.assertEqual(data["nakkash"], 1)
            self.assertEqual(data["size"], f"{width}x{height}")
            self.assertEqual(data["fps"], fps)
            self.assertEqual(data["dur"], f"{seconds:g}s")
            for layer in data["layers"]:
                image = layer.get("image")
                if image:
                    asset = (HERE / "nakkash" / image).resolve()
                    self.assertTrue(asset.is_file(), f"missing asset {image} referenced by {scene_path}")

    def test_briefs_filter_selects_subset_and_rejects_unknown(self) -> None:
        subset = run.briefs(["03-lower-third", "01-title-card"])
        self.assertEqual([b["id"] for b in subset], ["01-title-card", "03-lower-third"])
        with self.assertRaises(SystemExit):
            run.briefs(["99-missing"])


class TestHelpers(unittest.TestCase):
    def test_nakkash_user_cache_matches_platform_rules(self) -> None:
        home = Path("/home/tester")
        self.assertEqual(
            run.nakkash_user_cache({"NAKKASH_CACHE": "/tmp/custom"}, "darwin", home),
            Path("/tmp/custom"),
        )
        self.assertEqual(
            run.nakkash_user_cache({}, "darwin", home),
            home / "Library" / "Caches" / "nakkash",
        )
        self.assertEqual(
            run.nakkash_user_cache({"XDG_CACHE_HOME": "/var/cache/xdg"}, "linux", home),
            Path("/var/cache/xdg/nakkash"),
        )
        self.assertEqual(
            run.nakkash_user_cache({"XDG_CACHE_HOME": ""}, "linux", home),
            home / ".cache" / "nakkash",
        )

    def test_nakkash_phases_parses_timings_line(self) -> None:
        tool = run.Nakkash(Path("/tmp/work"), None, Path("nakkash"))
        log = "info: opening\ntimings read=0.43ms render=149.62ms encode=439.91ms\n"
        self.assertEqual(tool.phases(log), {"read": 0.0, "render": 0.15, "encode": 0.44})
        self.assertEqual(tool.phases("no timings printed\n"), {})

    def test_stats_rotate_and_thumb_diff(self) -> None:
        self.assertEqual(run.rotate(["a", "b", "c"], 1), ["b", "c", "a"])
        self.assertEqual(run.rotate(["a", "b", "c"], 4), ["b", "c", "a"])
        s = run.stats([1.0, 2.0, 4.0])
        self.assertEqual(s, {"median": 2.0, "min": 1.0, "max": 4.0, "spread": 1.5, "n": 3})
        self.assertIsNone(run.stats([None]))

        a = [[10] * (64 * 36)]
        b = [[12] * (64 * 36)]
        self.assertEqual(run.thumb_diff(a, b), 2.0)
        self.assertIsNone(run.thumb_diff([], b))


class TestSummarizeAndMarkdown(unittest.TestCase):
    def _sample_result(self, os_name: str, codecs_lines: list[str] | None) -> dict:
        runs = [
            {
                "tool": "nakkash",
                "brief": "01-title-card",
                "mode": "prime",
                "i": 0,
                "wall_s": 99.0,
                "cpu_s": 99.0,
                "peak_rss_mib": 999.0,
                "peak_footprint_mib": 999.0,
                "peak_pss_mib": 999.0,
                "bytes": 999999,
                "phases_s": {"render": 0.2, "encode": 0.5},
                "thumb_diff_vs_nakkash": 0.0,
                "check": {"ok": True, "codec": "h264"},
            },
            {
                "tool": "nakkash",
                "brief": "01-title-card",
                "mode": "cold",
                "i": 0,
                "wall_s": 1.2,
                "cpu_s": 2.4,
                "peak_rss_mib": 200.0,
                "peak_footprint_mib": 190.0,
                "peak_pss_mib": 185.0,
                "bytes": 204800,
                "phases_s": {"render": 0.2, "encode": 1.0},
                "thumb_diff_vs_nakkash": 0.0,
                "check": {"ok": True, "codec": "h264"},
            },
            {
                "tool": "nakkash",
                "brief": "01-title-card",
                "mode": "warm",
                "i": 0,
                "wall_s": 1.1,
                "cpu_s": 2.2,
                "peak_rss_mib": 195.0,
                "peak_footprint_mib": 180.0,
                "peak_pss_mib": 175.0,
                "bytes": 204800,
                "phases_s": {"render": 0.2, "encode": 0.9},
                "thumb_diff_vs_nakkash": 0.0,
                "check": {"ok": True, "codec": "h264"},
            },
            {
                "tool": "remotion",
                "brief": "01-title-card",
                "mode": "warm",
                "i": 0,
                "wall_s": 4.0,
                "cpu_s": 7.5,
                "peak_rss_mib": 2800.0,
                "peak_footprint_mib": 2000.0,
                "peak_pss_mib": 1900.0,
                "bytes": 102400,
                "phases_s": None,
                "thumb_diff_vs_nakkash": 1.4,
                "check": {"ok": True, "codec": "h264"},
            },
        ]
        result = {
            "label": "test-run",
            "repeat": 1,
            "modes": ["cold", "warm"],
            "sample_interval_s": 0.05,
            "environment": {
                "os": os_name,
                "os_name": "macOS 26.3" if os_name == "Darwin" else "Ubuntu 24.04.5 LTS",
                "arch": "arm64" if os_name == "Darwin" else "x86_64",
                "cpu": "Test CPU",
                "cores_physical": 8,
                "cores_logical": 8,
                "memory_gib": 36.0,
                "date_utc": "2026-12-17T00:00:00Z",
                "load_1m": 1.0,
                "load_1m_end": 1.1,
                "nice": 0,
                "jobs": None,
                "versions": {
                    "nakkash": {"commit": "abcdef123456", "codecs": codecs_lines},
                    "remotion": {"remotion": "4.0.550"},
                    "node": "v24.24.0",
                    "ffmpeg": "ffmpeg version 7.0",
                },
            },
            "tokens": {
                "encoding": "o200k_base",
                "briefs": {"01-title-card": {"nakkash": {"tokens": 299}, "remotion": {"tokens": 471}}},
                "shared": {"nakkash": {"tokens": 0}, "remotion": {"tokens": 756}},
            },
            "briefs": {"01-title-card": {"id": "01-title-card"}},
            "runs": runs,
        }
        result["summary"] = run.summarize(result)
        return result

    def test_summarize_skips_prime_and_records_codec(self) -> None:
        result = self._sample_result("Darwin", ["default codec h264"])
        warm = result["summary"]["nakkash"]["01-title-card"]["warm"]
        self.assertEqual(warm["wall_s"]["median"], 1.1)
        self.assertEqual(warm["wall_s"]["n"], 1)
        self.assertEqual(warm["codec"], "h264")
        self.assertEqual(warm["valid"], "1/1")

    def test_markdown_includes_codec_column_and_platform_caveat(self) -> None:
        mac_md = run.markdown(self._sample_result("Darwin", ["default codec h264"]))
        self.assertIn("| Footprint | CPU time | Output | Codec | Valid |", mac_md)
        self.assertIn("| 200 KiB | h264 | 1/1 |", mac_md)
        self.assertIn("VideoToolbox", mac_md)

        linux_md = run.markdown(
            self._sample_result("Linux", ["h264 library 2.6.0 kept: ~/.cache/nakkash/codecs/files/abc", "default codec h264"])
        )
        self.assertIn("| PSS | CPU time | Output | Codec | Valid |", linux_md)
        self.assertIn("software OpenH264", linux_md)

        linux_av1_md = run.markdown(
            self._sample_result("Linux", ["h264 library not kept: `nakkash codecs fetch`", "default codec av1"])
        )
        self.assertIn("built-in software AV1", linux_av1_md)
        self.assertNotIn("software OpenH264", linux_av1_md)


if __name__ == "__main__":
    unittest.main()
