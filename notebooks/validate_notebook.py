#!/usr/bin/env python3
"""Validate notebooks/nakkash_colab.ipynb (static/unit tests and optional live CLI run)."""
from __future__ import annotations

import argparse
import ast
import contextlib
import hashlib
import io
import json
import os
import re
import sys
import tempfile
import unittest
from pathlib import Path
from typing import Any

HERE = Path(__file__).resolve().parent
REPO = HERE.parent
NOTEBOOK_PATH = HERE / "nakkash_colab.ipynb"
README_PATH = HERE / "README.md"
COLAB_BADGE_URL = (
    "https://colab.research.google.com/github/lefinehq/nakkash/blob/main/notebooks/nakkash_colab.ipynb"
)


def load_notebook(path: Path = NOTEBOOK_PATH) -> dict[str, Any]:
    """Load and parse the notebook JSON."""
    return json.loads(path.read_text(encoding="utf-8"))


def cell_source(cell: dict[str, Any]) -> str:
    """Join a notebook cell's `source` list or string into plain text."""
    raw = cell.get("source", [])
    return "".join(raw) if isinstance(raw, list) else str(raw)


def load_helper_namespace(path: Path = NOTEBOOK_PATH) -> dict[str, Any]:
    """Execute the `setup-helpers` cell in an isolated dict and return its symbols."""
    nb = load_notebook(path)
    helper_cells = [c for c in nb["cells"] if c.get("id") == "setup-helpers"]
    if len(helper_cells) != 1:
        raise AssertionError("Expected exactly one `setup-helpers` cell")
    code = cell_source(helper_cells[0])
    namespace: dict[str, Any] = {"__name__": "nakkash_colab_helpers"}
    buf = io.StringIO()
    with contextlib.redirect_stdout(buf):
        exec(compile(code, "setup-helpers", "exec"), namespace)
    return namespace


class NotebookStaticAndHelperTests(unittest.TestCase):
    """Static schema, syntax, D18 hygiene, and helper unit tests for the Colab notebook."""

    @classmethod
    def setUpClass(cls) -> None:
        cls.nb = load_notebook()
        cls.helpers = load_helper_namespace()

    def test_nbformat_schema_and_clean_outputs(self) -> None:
        self.assertEqual(self.nb.get("nbformat"), 4)
        self.assertGreaterEqual(int(self.nb.get("nbformat_minor", 0)), 5)
        metadata = self.nb.get("metadata", {})
        self.assertIn("colab", metadata)
        self.assertIn("kernelspec", metadata)

        cells = self.nb.get("cells", [])
        self.assertGreaterEqual(len(cells), 10)
        seen_ids: set[str] = set()
        for idx, cell in enumerate(cells):
            cell_id = cell.get("id")
            self.assertIsInstance(cell_id, str, f"Cell {idx} missing string id")
            self.assertTrue(cell_id.strip(), f"Cell {idx} has empty id")
            self.assertNotIn(cell_id, seen_ids, f"Duplicate cell id: {cell_id}")
            seen_ids.add(cell_id)
            if cell.get("cell_type") == "code":
                self.assertEqual(cell.get("outputs"), [], f"Code cell {cell_id} has non-empty outputs")
                self.assertIsNone(
                    cell.get("execution_count"),
                    f"Code cell {cell_id} has non-null execution_count",
                )

        intro_text = cell_source(cells[0])
        self.assertIn(COLAB_BADGE_URL, intro_text)
        self.assertIn("https://colab.research.google.com/assets/colab-badge.svg", intro_text)

    def test_all_code_cells_parse_as_valid_python(self) -> None:
        for cell in self.nb["cells"]:
            if cell.get("cell_type") != "code":
                continue
            cell_id = cell["id"]
            lines = [
                line
                for line in cell_source(cell).splitlines()
                if not line.lstrip().startswith(("!", "%"))
            ]
            ast.parse("\n".join(lines), filename=f"{NOTEBOOK_PATH.name}:{cell_id}")

    def test_d18_and_path_hygiene(self) -> None:
        forbidden_re = re.compile(
            "|".join(
                (
                    "ad" + "obe",
                    "after" + r"\s*" + "effects",
                    "pre" + "miere",
                    "/" + "Users/",
                    "/" + "home/",
                )
            ),
            re.IGNORECASE,
        )
        readme_text = README_PATH.read_text(encoding="utf-8")
        self.assertIsNone(
            forbidden_re.search(readme_text),
            f"Forbidden D18/path string in {README_PATH}",
        )

        # D18: comparison tool names appear only in factual benchmark sections/cells.
        benchmark_cells = {"bench-md", "bench-compare"}
        tool_re = re.compile(r"\b(remotion|hyperframes)\b", re.IGNORECASE)
        for cell in self.nb["cells"]:
            cell_id = cell["id"]
            src = cell_source(cell)
            match = forbidden_re.search(src)
            self.assertIsNone(match, f"Forbidden D18/path string in cell {cell_id}: {match}")
            if cell_id not in benchmark_cells:
                tool_match = tool_re.search(src)
                self.assertIsNone(
                    tool_match,
                    f"Comparison tool name `{tool_match}` outside benchmark cells in {cell_id}",
                )

    def test_referenced_repo_scenes_exist(self) -> None:
        found: set[str] = set()
        pattern = re.compile(r"examples/[A-Za-z0-9_./-]+\.json")
        for cell in self.nb["cells"]:
            found.update(pattern.findall(cell_source(cell)))
        self.assertGreaterEqual(len(found), 12)
        for rel_path in sorted(found):
            self.assertTrue(
                (REPO / rel_path).is_file(),
                f"Referenced example scene missing from repository: {rel_path}",
            )

    def test_select_release_asset_matches_linux_and_macos_and_checksum(self) -> None:
        select = self.helpers["select_release_asset"]
        release = {
            "tag_name": "v1.0.0",
            "assets": [
                {
                    "name": "nakkash-v1.0.0-x86_64-unknown-linux-gnu.tar.gz.sha256",
                    "browser_download_url": "https://example.invalid/linux-x86_64.tar.gz.sha256",
                },
                {
                    "name": "nakkash-v1.0.0-x86_64-unknown-linux-gnu.tar.gz",
                    "browser_download_url": "https://example.invalid/linux-x86_64.tar.gz",
                },
                {
                    "name": "nakkash-v1.0.0-aarch64-unknown-linux-gnu.tar.xz",
                    "browser_download_url": "https://example.invalid/linux-aarch64.tar.xz",
                },
                {
                    "name": "nakkash-v1.0.0-aarch64-apple-darwin.tar.gz",
                    "browser_download_url": "https://example.invalid/darwin-arm64.tar.gz",
                },
                {
                    "name": "SHA256SUMS",
                    "browser_download_url": "https://example.invalid/SHA256SUMS",
                },
            ],
        }

        linux_x64 = select(release, "Linux", "x86_64")
        self.assertIsNotNone(linux_x64)
        self.assertEqual(linux_x64["name"], "nakkash-v1.0.0-x86_64-unknown-linux-gnu.tar.gz")
        self.assertEqual(
            linux_x64["sha256_url"],
            "https://example.invalid/linux-x86_64.tar.gz.sha256",
        )

        linux_arm = select(release, "Linux", "aarch64")
        self.assertIsNotNone(linux_arm)
        self.assertEqual(linux_arm["name"], "nakkash-v1.0.0-aarch64-unknown-linux-gnu.tar.xz")
        self.assertEqual(linux_arm["sha256_url"], "https://example.invalid/SHA256SUMS")

        mac_arm = select(release, "Darwin", "arm64")
        self.assertIsNotNone(mac_arm)
        self.assertEqual(mac_arm["name"], "nakkash-v1.0.0-aarch64-apple-darwin.tar.gz")

        self.assertIsNone(select({"tag_name": "v1.0.0", "assets": []}, "Linux", "x86_64"))
        self.assertIsNone(select(release, "Windows", "AMD64"))

    def test_verify_sha256_and_parse_sha256_text(self) -> None:
        parse_sha = self.helpers["parse_sha256_text"]
        verify_sha = self.helpers["verify_sha256"]
        payload = b"nakkash release archive test payload\n"
        digest = hashlib.sha256(payload).hexdigest()

        sums = (
            f"{'0' * 64}  other-file.tar.gz\n"
            f"{digest} *nakkash-linux-x86_64.tar.gz\n"
        )
        self.assertEqual(parse_sha(sums, "nakkash-linux-x86_64.tar.gz"), digest)
        self.assertEqual(parse_sha(digest.upper() + "\n", "anything.tar.gz"), digest)
        self.assertIsNone(parse_sha(sums, "missing.tar.gz"))

        with tempfile.TemporaryDirectory() as tmp_dir:
            sample = Path(tmp_dir) / "sample.bin"
            sample.write_bytes(payload)
            self.assertTrue(verify_sha(sample, digest))
            self.assertFalse(verify_sha(sample, "f" * 64))

    def test_quote_edit_value(self) -> None:
        quote_edit = self.helpers["quote_edit_value"]
        self.assertEqual(quote_edit("Motion As Data"), '"Motion As Data"')
        self.assertEqual(quote_edit('Say "hi"'), '"Say \\"hi\\""')
        self.assertEqual(quote_edit("a\\b\nc\td"), '"a\\\\b\\nc\\td"')

    def test_parse_timings(self) -> None:
        parse_timings = self.helpers["parse_timings"]
        stderr = (
            "note: info line\n"
            "timings read=0.43ms parse=0.40ms compile=0.10ms render=149.62ms encode=439.91ms\n"
        )
        parsed = parse_timings(stderr)
        self.assertEqual(
            parsed,
            {
                "read": 0.0004,
                "parse": 0.0004,
                "compile": 0.0001,
                "render": 0.1496,
                "encode": 0.4399,
            },
        )
        self.assertEqual(parse_timings("no timings here"), {})

    def test_parse_proc_memory_kib(self) -> None:
        parse_mem = self.helpers["parse_proc_memory_kib"]
        status = "Name:\tnakkash\nVmHWM:\t  327680 kB\nVmRSS:\t  262144 kB\n"
        smaps = "Rss:              262144 kB\nPss:              204800 kB\n"
        rss_mib, pss_mib = parse_mem(status, smaps)
        self.assertEqual(rss_mib, 320.0)
        self.assertEqual(pss_mib, 200.0)

        rss_only, pss_none = parse_mem("VmRSS:\t102400 kB\n", "")
        self.assertEqual(rss_only, 100.0)
        self.assertIsNone(pss_none)

    def test_nakkash_user_cache(self) -> None:
        user_cache = self.helpers["nakkash_user_cache"]
        home = Path("/tmp/fake-home")
        self.assertEqual(
            user_cache({"NAKKASH_CACHE": "/tmp/custom-cache"}, "Linux", home),
            Path("/tmp/custom-cache"),
        )
        self.assertEqual(
            user_cache({}, "Darwin", home),
            home / "Library" / "Caches" / "nakkash",
        )
        self.assertEqual(
            user_cache({"XDG_CACHE_HOME": "/tmp/xdg"}, "Linux", home),
            Path("/tmp/xdg/nakkash"),
        )
        self.assertEqual(
            user_cache({}, "Linux", home),
            home / ".cache" / "nakkash",
        )

    def test_find_compare_suite(self) -> None:
        find_suite = self.helpers["find_compare_suite"]
        with tempfile.TemporaryDirectory() as tmp_dir:
            root = Path(tmp_dir)
            self.assertIsNone(find_suite(root))
            compare = root / "bench" / "compare"
            compare.mkdir(parents=True)
            (compare / "run.py").write_text("print('ok')\n")
            self.assertIsNone(find_suite(root))
            (compare / "install.sh").write_text("#!/usr/bin/env bash\n")
            self.assertEqual(find_suite(root), compare)


def run_live_smoke(nakkash_bin: Path, out_dir: Path, repeat: int) -> int:
    """Execute notebook workflows headlessly against a real `nakkash` binary."""
    if not nakkash_bin.is_file() or not os.access(nakkash_bin, os.X_OK):
        raise FileNotFoundError(f"Executable nakkash binary not found: {nakkash_bin}")

    helpers = load_helper_namespace()
    out_dir.mkdir(parents=True, exist_ok=True)
    hw = helpers["detect_hardware"]()

    # 1. Version & codecs check.
    version = helpers["run_nakkash"](nakkash_bin, ["--version"]).stdout.strip()
    codec_info = helpers["ensure_h264_codec"](nakkash_bin, fetch=False)

    # 2. Interactive scene playground (and frame 60 PNG for visual inspection).
    play = helpers["run_playground_demo"](
        nakkash_bin,
        REPO,
        out_dir,
        headline="Motion As Data",
        subtitle="Edit with one command, check with numbers",
        accent_color="#E9C46A",
        card_color="#1D3557",
        bg_color="#F4F1EA",
        quality="web",
        use_gpu=False,
    )
    if play["check_exit"] != 0:
        raise AssertionError(f"Playground check failed: {play['check_out']}")
    if play["video"].stat().st_size <= 10_240:
        raise AssertionError(f"Playground video unexpectedly small: {play['video']}")

    frames_dir = out_dir / "frames"
    helpers["run_nakkash"](
        nakkash_bin,
        ["render", str(play["scene"]), "--frame", "60", "--out", str(frames_dir)],
        check=True,
    )
    frame_png = frames_dir / "frame-00060.png"
    if not frame_png.is_file() or frame_png.stat().st_size <= 10_240:
        raise AssertionError(f"Expected rendered inspection frame missing or empty: {frame_png}")

    # 3. Defect-check loop.
    defect = helpers["run_defect_loop_demo"](nakkash_bin, REPO, out_dir)
    if defect["broken_exit"] != 1 or "offscreen" not in defect["broken_out"]:
        raise AssertionError(f"Defect check failed to catch offscreen card: {defect}")
    if defect["fixed_exit"] != 0 or not defect["fixed_out"].startswith("OK"):
        raise AssertionError(f"Defect fix failed verification: {defect}")

    # 4. Programmable templates & 4-format batch.
    variants = helpers["run_variants_demo"](nakkash_bin, REPO, out_dir)
    if variants["lock_exit"] != 2:
        raise AssertionError(f"Expected lock edit exit 2, got {variants['lock_exit']}")
    for label, video_path in variants["outputs"]:
        if video_path.stat().st_size <= 10_240:
            raise AssertionError(f"Variant output `{label}` unexpectedly small: {video_path}")

    # 5. Gallery preview slice (`--frames 0-29`).
    preview_mp4 = out_dir / "camera-depth-preview.mp4"
    preview_metrics = helpers["sample_command_metrics"](
        [
            str(nakkash_bin),
            "render",
            str(REPO / "examples" / "advanced" / "camera-depth.json"),
            "--frames",
            "0-29",
            "--out",
            str(preview_mp4),
            "--video-quality",
            "draft",
            "--timings",
        ]
    )
    if preview_metrics["exit"] != 0 or preview_mp4.stat().st_size <= 10_240:
        raise AssertionError(f"Gallery preview render failed: {preview_metrics['stderr']}")

    # 6. Scene benchmark (CPU + optional GPU).
    bench_scenes = [
        "examples/launch.json",
        "examples/title-card.json",
        "examples/lower-third.json",
    ]
    bench_dir = out_dir / "bench-nakkash"
    bench = helpers["benchmark_scenes"](
        nakkash_bin,
        REPO,
        bench_scenes,
        bench_dir,
        repeat=repeat,
        video_quality="web",
        compare_gpu=False,
    )
    rows = bench["payload"]["rows"]
    for row in rows:
        if row["cold_s"] <= 0 or row["warm_median_s"] <= 0 or row["output_kib"] <= 0:
            raise AssertionError(f"Invalid benchmark row metrics: {row}")
        if not row["render_step_s"] or not row["encode_step_s"]:
            raise AssertionError(f"Missing render/encode timings in row: {row}")

    compare_suite = helpers["find_compare_suite"](REPO)
    report = {
        "status": "ok",
        "version": version,
        "hardware": hw,
        "default_codec": codec_info["default_codec"],
        "playground": {
            "check": play["check_out"],
            "wall_s": play["render"]["wall_s"],
            "timings": play["render"]["timings"],
            "video_kib": round(play["video"].stat().st_size / 1024.0, 1),
            "frame_png": str(frame_png),
        },
        "defect_loop": {
            "broken_exit": defect["broken_exit"],
            "fixed_exit": defect["fixed_exit"],
            "fixed_out": defect["fixed_out"],
        },
        "variants_batch": {
            "lock_exit": variants["lock_exit"],
            "batch_wall_s": variants["batch_wall_s"],
            "outputs": [
                {"label": label, "kib": round(path.stat().st_size / 1024.0, 1)}
                for label, path in variants["outputs"]
            ],
        },
        "gallery_preview": {
            "wall_s": preview_metrics["wall_s"],
            "timings": preview_metrics["timings"],
            "video_kib": round(preview_mp4.stat().st_size / 1024.0, 1),
        },
        "benchmark_rows": rows,
        "compare_suite_present": compare_suite is not None,
    }
    (out_dir / "validate-run.json").write_text(json.dumps(report, indent=2) + "\n")
    print(json.dumps(report, indent=2))
    return 0


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument(
        "--run",
        action="store_true",
        help="Run the live headless workflow verification against `--nakkash`.",
    )
    parser.add_argument(
        "--nakkash",
        default=str(REPO / "target" / "release" / "nakkash"),
        help="Path to the nakkash executable for `--run`.",
    )
    parser.add_argument(
        "--out",
        default="",
        help="Output folder for `--run` artifacts (uses a temp dir when omitted).",
    )
    parser.add_argument(
        "--repeat",
        type=int,
        default=2,
        help="Warm benchmark repeats per scene for `--run` (2).",
    )
    args, unknown = parser.parse_known_args()

    if not args.run:
        unittest.main(argv=[sys.argv[0], *unknown])
        return

    if args.out:
        raise_code = run_live_smoke(Path(args.nakkash).expanduser().resolve(), Path(args.out).resolve(), args.repeat)
        sys.exit(raise_code)

    with tempfile.TemporaryDirectory() as tmp_dir:
        raise_code = run_live_smoke(Path(args.nakkash).expanduser().resolve(), Path(tmp_dir), args.repeat)
        sys.exit(raise_code)


if __name__ == "__main__":
    main()
