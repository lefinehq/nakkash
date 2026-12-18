#!/usr/bin/env python3
"""Reproducible token, render-time, and memory benchmark across video engines.

Compares Nakkash, Remotion, and HyperFrames on the shared 5-second 1080p 30 fps
reference scene defined in ``bench/compare/spec.json``. All writes happen inside
the requested output directory so the repository stays clean.
"""

from __future__ import annotations

import argparse
from dataclasses import dataclass
import json
import os
from pathlib import Path
import platform
import resource
import shutil
import statistics
import subprocess
import sys
import tempfile
import time
from typing import Callable, Sequence


SCRIPT_DIR = Path(__file__).resolve().parent
REPO_ROOT = SCRIPT_DIR.parent.parent
SPEC_PATH = SCRIPT_DIR / "spec.json"
DEFAULT_ENGINES = ("nakkash", "remotion", "hyperframes")
TOKENIZER_NAME = "o200k_base"


@dataclass(frozen=True)
class EngineSpec:
    """Static layout and file definitions for one benchmarked engine."""

    name: str
    display_name: str
    source_dir: Path
    scene_files: tuple[str, ...]
    edit_file: str
    needs_npm: bool = False


ENGINES: dict[str, EngineSpec] = {
    "nakkash": EngineSpec(
        name="nakkash",
        display_name="Nakkash",
        source_dir=SCRIPT_DIR / "nakkash",
        scene_files=("reference.json",),
        edit_file="edit.txt",
        needs_npm=False,
    ),
    "remotion": EngineSpec(
        name="remotion",
        display_name="Remotion",
        source_dir=SCRIPT_DIR / "remotion",
        scene_files=("src/index.ts", "src/Root.tsx", "src/Scene.tsx"),
        edit_file="edit.diff",
        needs_npm=True,
    ),
    "hyperframes": EngineSpec(
        name="hyperframes",
        display_name="HyperFrames",
        source_dir=SCRIPT_DIR / "hyperframes",
        scene_files=("index.html",),
        edit_file="edit.diff",
        needs_npm=True,
    ),
}


def rss_to_mib(max_rss: int, system_name: str) -> float:
    """Convert ``ru_maxrss`` into MiB (Linux reports KiB; macOS reports bytes)."""
    if system_name == "Darwin":
        return max_rss / (1024.0 * 1024.0)
    return max_rss / 1024.0


def summarize_runs(durations_s: Sequence[float], peak_rss_mib: Sequence[float], frame_count: int) -> dict[str, object]:
    """Summarize cold (first) and warm (remaining) run timings and memory."""
    if not durations_s:
        raise ValueError("durations_s must be non-empty")
    cold_s = durations_s[0]
    warm_s = list(durations_s[1:]) if len(durations_s) > 1 else [cold_s]
    median_warm_s = statistics.median(warm_s)
    return {
        "cold_seconds": round(cold_s, 4),
        "warm_seconds": [round(v, 4) for v in warm_s],
        "warm_median_seconds": round(median_warm_s, 4),
        "warm_min_seconds": round(min(warm_s), 4),
        "warm_max_seconds": round(max(warm_s), 4),
        "warm_median_fps": round(frame_count / median_warm_s, 2) if median_warm_s > 0 else None,
        "cold_peak_rss_mib": round(peak_rss_mib[0], 2) if peak_rss_mib else None,
        "warm_peak_rss_mib": round(max(peak_rss_mib[1:] or peak_rss_mib), 2) if peak_rss_mib else None,
    }


def load_tokenizer(name: str = TOKENIZER_NAME) -> tuple[str, Callable[[str], int] | None]:
    """Return ``(tokenizer_label, count_fn)`` using ``tiktoken`` when available."""
    try:
        import tiktoken  # type: ignore[import-not-found]
    except ImportError:
        return ("unavailable", None)
    enc = tiktoken.get_encoding(name)
    return (name, lambda text: len(enc.encode(text)))


def count_engine_tokens(
    spec: EngineSpec,
    count_fn: Callable[[str], int] | None,
    check_text: str | None = None,
) -> dict[str, object]:
    """Count scene, edit, and optional check-report tokens for one engine."""
    scene_parts = [(spec.source_dir / rel).read_text(encoding="utf-8") for rel in spec.scene_files]
    scene_text = "\n".join(scene_parts)
    edit_text = (spec.source_dir / spec.edit_file).read_text(encoding="utf-8")
    return {
        "scene_bytes": len(scene_text.encode("utf-8")),
        "scene_tokens": count_fn(scene_text) if count_fn is not None else None,
        "edit_bytes": len(edit_text.encode("utf-8")),
        "edit_tokens": count_fn(edit_text) if count_fn is not None else None,
        "check_bytes": len(check_text.encode("utf-8")) if check_text is not None else None,
        "check_tokens": count_fn(check_text) if (count_fn is not None and check_text is not None) else None,
    }


def parse_engine_list(raw: str) -> list[str]:
    """Parse and validate a comma-separated engine list."""
    names = [item.strip().lower() for item in raw.split(",") if item.strip()]
    if not names:
        raise ValueError("at least one engine must be selected")
    unknown = [name for name in names if name not in ENGINES]
    if unknown:
        allowed = ", ".join(ENGINES)
        raise ValueError(f"unknown engine(s): {', '.join(unknown)}; expected one of: {allowed}")
    deduped: list[str] = []
    for name in names:
        if name not in deduped:
            deduped.append(name)
    return deduped


def _run_trampoline(cmd: Sequence[str], cwd: Path, env: dict[str, str], timeout_s: float) -> dict[str, object]:
    """Run ``cmd`` inside an isolated child process to measure per-run peak RSS."""
    helper = (
        "import json, os, resource, signal, subprocess, sys, time\n"
        "payload = json.loads(sys.argv[1])\n"
        "start = time.monotonic()\n"
        "proc = subprocess.Popen(payload['cmd'], cwd=payload['cwd'], env=os.environ, "
        "stdout=subprocess.PIPE, stderr=subprocess.PIPE, text=True, start_new_session=True)\n"
        "try:\n"
        "    stdout, stderr = proc.communicate(timeout=payload['timeout'])\n"
        "except subprocess.TimeoutExpired:\n"
        "    os.killpg(proc.pid, signal.SIGKILL)\n"
        "    proc.communicate()\n"
        "    raise\n"
        "elapsed = time.monotonic() - start\n"
        "rss = resource.getrusage(resource.RUSAGE_CHILDREN).ru_maxrss\n"
        "print(json.dumps({'exit': proc.returncode, 'elapsed': elapsed, 'max_rss': rss, "
        "'stdout': stdout, 'stderr': stderr}))\n"
    )
    payload = json.dumps({"cmd": list(cmd), "cwd": str(cwd), "timeout": timeout_s})
    result = subprocess.run(
        [sys.executable, "-c", helper, payload],
        env=env,
        stdout=subprocess.PIPE,
        stderr=subprocess.PIPE,
        text=True,
        check=False,
        timeout=timeout_s + 30.0,
    )
    if result.returncode != 0:
        raise RuntimeError(f"measurement trampoline failed ({result.returncode}): {result.stderr.strip()}")
    data = json.loads(result.stdout.strip().splitlines()[-1])
    data["peak_rss_mib"] = rss_to_mib(int(data["max_rss"]), platform.system())
    return data


def _read_first(path: Path) -> str | None:
    try:
        return path.read_text(encoding="utf-8")
    except OSError:
        return None


def _cmd_output(cmd: Sequence[str], cwd: Path | None = None) -> str | None:
    try:
        proc = subprocess.run(
            list(cmd),
            cwd=str(cwd) if cwd else None,
            stdout=subprocess.PIPE,
            stderr=subprocess.DEVNULL,
            text=True,
            check=False,
            timeout=10,
        )
        if proc.returncode == 0:
            text = proc.stdout.strip()
            return text or None
    except (OSError, subprocess.SubprocessError):
        pass
    return None


def detect_machine_info() -> dict[str, object]:
    """Collect OS, CPU, RAM, GPU, git commit, and toolchain metadata."""
    system_name = platform.system()
    cpu_model = platform.processor() or None
    ram_gib: float | None = None
    gpu_info: str | None = None

    if system_name == "Linux":
        cpuinfo = _read_first(Path("/proc/cpuinfo")) or ""
        for line in cpuinfo.splitlines():
            if line.lower().startswith("model name"):
                cpu_model = line.split(":", 1)[1].strip()
                break
        meminfo = _read_first(Path("/proc/meminfo")) or ""
        for line in meminfo.splitlines():
            if line.startswith("MemTotal:"):
                kib = int(line.split()[1])
                ram_gib = round(kib / (1024.0 * 1024.0), 2)
                break
        gpu_info = _cmd_output(["nvidia-smi", "--query-gpu=name,memory.total", "--format=csv,noheader"])
    elif system_name == "Darwin":
        cpu_model = _cmd_output(["sysctl", "-n", "machdep.cpu.brand_string"]) or cpu_model
        mem_raw = _cmd_output(["sysctl", "-n", "hw.memsize"])
        if mem_raw and mem_raw.isdigit():
            ram_gib = round(int(mem_raw) / (1024.0 ** 3), 2)
        gpu_info = _cmd_output(["system_profiler", "SPDisplaysDataType"])
        if gpu_info:
            for line in gpu_info.splitlines():
                if "Chipset Model:" in line:
                    gpu_info = line.split(":", 1)[1].strip()
                    break

    return {
        "os": system_name,
        "release": platform.release(),
        "arch": platform.machine(),
        "cpu_model": cpu_model,
        "cpu_count": os.cpu_count(),
        "ram_gib": ram_gib,
        "gpu": gpu_info,
        "git_commit": _cmd_output(["git", "rev-parse", "--short", "HEAD"], cwd=REPO_ROOT),
        "node_version": _cmd_output(["node", "--version"]),
        "python_version": platform.python_version(),
    }


def resolve_nakkash_bin(explicit: str | None) -> Path | None:
    """Locate the nakkash binary from an explicit flag, release build, or PATH."""
    if explicit:
        candidate = Path(explicit).expanduser()
        return candidate.resolve() if candidate.is_file() else None
    release_bin = REPO_ROOT / "target" / "release" / "nakkash"
    if release_bin.is_file():
        return release_bin.resolve()
    on_path = shutil.which("nakkash")
    return Path(on_path).resolve() if on_path else None


def read_npm_version(project_dir: Path, pkg_name: str) -> str | None:
    """Read installed package version from node_modules, falling back to package.json."""
    installed = project_dir / "node_modules" / pkg_name / "package.json"
    if installed.is_file():
        data = json.loads(installed.read_text(encoding="utf-8"))
        return str(data.get("version"))
    manifest = project_dir / "package.json"
    if manifest.is_file():
        data = json.loads(manifest.read_text(encoding="utf-8"))
        deps = data.get("dependencies", {})
        if pkg_name in deps:
            return str(deps[pkg_name])
    return None


def copy_project(src: Path, dst: Path) -> None:
    """Copy a benchmark fixture into a fresh work directory."""
    if dst.exists():
        shutil.rmtree(dst)
    shutil.copytree(src, dst)


def probe_video_frames(path: Path) -> dict[str, object] | None:
    """Return byte size and optional ffprobe stream summary for a rendered video."""
    if not path.is_file():
        return None
    info: dict[str, object] = {"bytes": path.stat().st_size}
    ffprobe = shutil.which("ffprobe")
    if ffprobe:
        out = _cmd_output(
            [
                ffprobe,
                "-v",
                "error",
                "-select_streams",
                "v:0",
                "-show_entries",
                "stream=codec_name,width,height,nb_frames,avg_frame_rate",
                "-of",
                "json",
                str(path),
            ]
        )
        if out:
            try:
                streams = json.loads(out).get("streams", [])
                if streams:
                    info.update(streams[0])
            except json.JSONDecodeError:
                pass
    return info


def run_nakkash_bench(
    nakkash_bin: Path,
    work_dir: Path,
    frame_count: int,
    warm_runs: int,
    codec: str,
    use_gpu: bool,
    count_fn: Callable[[str], int] | None,
    timeout_s: float,
) -> dict[str, object]:
    """Run check and cold/warm renders for Nakkash (CPU or optional GPU)."""
    label = "nakkash-gpu" if use_gpu else "nakkash"
    copy_project(ENGINES["nakkash"].source_dir, work_dir)
    env = dict(os.environ)
    scene_path = work_dir / "reference.json"

    check_proc = _run_trampoline([str(nakkash_bin), "check", str(scene_path)], work_dir, env, timeout_s)
    check_text = (str(check_proc["stdout"]) + str(check_proc["stderr"])).strip()
    tokens = count_engine_tokens(ENGINES["nakkash"], count_fn, check_text=check_text or None)

    version = _cmd_output([str(nakkash_bin), "--version"])
    durations: list[float] = []
    rss_values: list[float] = []
    last_output: Path | None = None
    total_runs = 1 + warm_runs

    for idx in range(total_runs):
        out_mp4 = work_dir / f"out-{idx}.mp4"
        cmd = [str(nakkash_bin), "render", str(scene_path), "--out", str(out_mp4), "--codec", codec]
        if use_gpu:
            cmd.append("--gpu")
        proc = _run_trampoline(cmd, work_dir, env, timeout_s)
        if proc["exit"] != 0:
            raise RuntimeError(
                f"{label} render run {idx} failed (exit {proc['exit']}): {proc['stderr'] or proc['stdout']}"
            )
        durations.append(float(proc["elapsed"]))
        rss_values.append(float(proc["peak_rss_mib"]))
        last_output = out_mp4

    # Validate the standard edit command applies cleanly on a scratch copy.
    edit_copy = work_dir / "reference-edited.json"
    shutil.copy2(scene_path, edit_copy)
    edit_lines = [line.strip() for line in (work_dir / "edit.txt").read_text(encoding="utf-8").splitlines() if line.strip()]
    edit_proc = _run_trampoline([str(nakkash_bin), "edit", str(edit_copy), *edit_lines], work_dir, env, timeout_s)

    return {
        "engine": label,
        "display_name": "Nakkash (GPU)" if use_gpu else "Nakkash (CPU)",
        "status": "ok",
        "version": version,
        "codec": codec,
        "check_exit": int(check_proc["exit"]),
        "edit_exit": int(edit_proc["exit"]),
        "tokens": tokens,
        "timing": summarize_runs(durations, rss_values, frame_count),
        "video": probe_video_frames(last_output) if last_output else None,
    }


def _ensure_npm_deps(project_dir: Path, setup: bool, env: dict[str, str], timeout_s: float) -> None:
    if (project_dir / "node_modules").is_dir():
        return
    if not setup:
        raise RuntimeError(f"missing node_modules in {project_dir}; pass --setup to install")
    proc = subprocess.run(
        ["npm", "install", "--no-audit", "--no-fund"],
        cwd=str(project_dir),
        env=env,
        stdout=subprocess.PIPE,
        stderr=subprocess.PIPE,
        text=True,
        check=False,
        timeout=timeout_s,
    )
    if proc.returncode != 0:
        raise RuntimeError(f"npm install failed in {project_dir}: {proc.stderr[-800:] or proc.stdout[-800:]}")


def run_remotion_bench(
    work_dir: Path,
    frame_count: int,
    warm_runs: int,
    codec: str,
    setup: bool,
    count_fn: Callable[[str], int] | None,
    timeout_s: float,
    chrome_bin: str | None,
) -> dict[str, object]:
    """Run cold/warm renders for Remotion in an isolated work directory."""
    spec = ENGINES["remotion"]
    copy_project(spec.source_dir, work_dir)
    env = dict(os.environ)
    _ensure_npm_deps(work_dir, setup=setup, env=env, timeout_s=max(timeout_s, 300.0))

    cli = work_dir / "node_modules" / ".bin" / "remotion"
    if not cli.is_file():
        return {"engine": "remotion", "display_name": "Remotion", "status": "unavailable", "reason": "remotion CLI missing"}

    tokens = count_engine_tokens(spec, count_fn, check_text=None)
    version = read_npm_version(work_dir, "remotion")
    durations: list[float] = []
    rss_values: list[float] = []
    last_output: Path | None = None

    for idx in range(1 + warm_runs):
        out_mp4 = work_dir / f"out-{idx}.mp4"
        cmd = [str(cli), "render", "src/index.ts", "LaunchWeek", str(out_mp4), "--codec", codec]
        if chrome_bin:
            cmd.extend(["--browser-executable", chrome_bin])
        proc = _run_trampoline(cmd, work_dir, env, timeout_s)
        if proc["exit"] != 0:
            raise RuntimeError(
                f"remotion render run {idx} failed (exit {proc['exit']}): {str(proc['stderr'])[-800:] or str(proc['stdout'])[-800:]}"
            )
        durations.append(float(proc["elapsed"]))
        rss_values.append(float(proc["peak_rss_mib"]))
        last_output = out_mp4

    return {
        "engine": "remotion",
        "display_name": "Remotion",
        "status": "ok",
        "version": version,
        "codec": codec,
        "tokens": tokens,
        "timing": summarize_runs(durations, rss_values, frame_count),
        "video": probe_video_frames(last_output) if last_output else None,
    }


def run_hyperframes_bench(
    work_dir: Path,
    frame_count: int,
    warm_runs: int,
    setup: bool,
    count_fn: Callable[[str], int] | None,
    timeout_s: float,
) -> dict[str, object]:
    """Run check and cold/warm renders for HyperFrames in an isolated work directory."""
    spec = ENGINES["hyperframes"]
    copy_project(spec.source_dir, work_dir)
    env = dict(os.environ)
    env["HYPERFRAMES_TELEMETRY"] = "0"
    _ensure_npm_deps(work_dir, setup=setup, env=env, timeout_s=max(timeout_s, 300.0))

    cli = work_dir / "node_modules" / ".bin" / "hyperframes"
    if not cli.is_file():
        return {
            "engine": "hyperframes",
            "display_name": "HyperFrames",
            "status": "unavailable",
            "reason": "hyperframes CLI missing",
        }

    check_proc = _run_trampoline([str(cli), "check"], work_dir, env, timeout_s)
    check_text = (str(check_proc["stdout"]) + str(check_proc["stderr"])).strip()
    tokens = count_engine_tokens(spec, count_fn, check_text=check_text or None)
    version = read_npm_version(work_dir, "hyperframes")
    durations: list[float] = []
    rss_values: list[float] = []
    last_output: Path | None = None

    for idx in range(1 + warm_runs):
        out_mp4 = work_dir / f"out-{idx}.mp4"
        cmd = [str(cli), "render", "-o", str(out_mp4)]
        proc = _run_trampoline(cmd, work_dir, env, timeout_s)
        if proc["exit"] != 0:
            raise RuntimeError(
                f"hyperframes render run {idx} failed (exit {proc['exit']}): {str(proc['stderr'])[-800:] or str(proc['stdout'])[-800:]}"
            )
        durations.append(float(proc["elapsed"]))
        rss_values.append(float(proc["peak_rss_mib"]))
        last_output = out_mp4

    return {
        "engine": "hyperframes",
        "display_name": "HyperFrames",
        "status": "ok",
        "version": version,
        "codec": "h264",
        "check_exit": int(check_proc["exit"]),
        "tokens": tokens,
        "timing": summarize_runs(durations, rss_values, frame_count),
        "video": probe_video_frames(last_output) if last_output else None,
    }


def _fmt_num(val: object, suffix: str = "") -> str:
    if val is None:
        return "—"
    return f"{val}{suffix}"


def format_markdown_summary(report: dict[str, object]) -> str:
    """Render a concise factual Markdown comparison table from ``report``."""
    machine = report["machine"]
    spec = report["spec"]
    gpu_suffix = f" · {machine.get('gpu')}" if machine.get("gpu") else ""
    lines = [
        "# Benchmark Summary",
        "",
        f"- **Scene:** `{spec['name']}` ({spec['width']}x{spec['height']}, {spec['fps']} fps, {spec['duration_frames']} frames / {spec['duration_seconds']} s)",
        f"- **Machine:** {machine.get('os')} {machine.get('arch')} · {machine.get('cpu_model') or 'unknown CPU'} ({machine.get('cpu_count')} cores, {machine.get('ram_gib')} GiB RAM){gpu_suffix}",
        f"- **Commit:** `{machine.get('git_commit') or 'unknown'}` · **Tokenizer:** `{report['tokenizer']}`",
        "",
        "| Engine | Version | Scene tokens | Edit tokens | Check tokens | Cold (s) | Warm median (s) | Warm FPS | Peak RSS (MiB) | Video bytes |",
        "| --- | --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |",
    ]
    for entry in report["results"]:
        if entry.get("status") != "ok":
            lines.append(
                f"| {entry.get('display_name', entry['engine'])} | — | — | — | — | — | — | — | — | skipped ({entry.get('reason', 'unavailable')}) |"
            )
            continue
        tok = entry.get("tokens", {})
        timing = entry.get("timing") or {}
        video = entry.get("video") or {}
        lines.append(
            "| "
            + " | ".join(
                [
                    str(entry.get("display_name", entry["engine"])),
                    str(entry.get("version") or "—"),
                    _fmt_num(tok.get("scene_tokens")),
                    _fmt_num(tok.get("edit_tokens")),
                    _fmt_num(tok.get("check_tokens")),
                    _fmt_num(timing.get("cold_seconds")),
                    _fmt_num(timing.get("warm_median_seconds")),
                    _fmt_num(timing.get("warm_median_fps")),
                    _fmt_num(timing.get("warm_peak_rss_mib")),
                    _fmt_num(video.get("bytes")),
                ]
            )
            + " |"
        )
    lines.append("")
    return "\n".join(lines)


def build_arg_parser() -> argparse.ArgumentParser:
    parser = argparse.ArgumentParser(description="Run Nakkash vs Remotion vs HyperFrames benchmark suite.")
    parser.add_argument(
        "--engines",
        default=",".join(DEFAULT_ENGINES),
        help="Comma-separated list of engines (default: nakkash,remotion,hyperframes).",
    )
    parser.add_argument("--nakkash-bin", default=None, help="Path to nakkash binary (auto-detected if omitted).")
    parser.add_argument("--nakkash-gpu", action="store_true", help="Also benchmark `nakkash render --gpu`.")
    parser.add_argument("--codec", default="h264", choices=("h264", "av1"), help="Video codec for Nakkash and Remotion.")
    parser.add_argument("--warm-runs", type=int, default=3, help="Number of warm repeats after the cold run.")
    parser.add_argument("--timeout", type=float, default=300.0, help="Per-command timeout in seconds.")
    parser.add_argument("--out", default=None, help="Output directory for results.json, summary.md, and work files.")
    parser.add_argument("--setup", action="store_true", help="Run `npm install` inside the isolated work copy.")
    parser.add_argument("--tokens-only", action="store_true", help="Measure token counts only without rendering.")
    parser.add_argument("--require-all", action="store_true", help="Fail if any requested engine is unavailable.")
    parser.add_argument("--chrome", default=None, help="Optional browser executable path for Remotion.")
    return parser


def main(argv: Sequence[str] | None = None) -> int:
    args = build_arg_parser().parse_args(argv)
    if args.warm_runs < 1:
        print("error: --warm-runs must be >= 1", file=sys.stderr)
        return 2
    try:
        selected = parse_engine_list(args.engines)
    except ValueError as exc:
        print(f"error: {exc}", file=sys.stderr)
        return 2

    spec = json.loads(SPEC_PATH.read_text(encoding="utf-8"))
    frame_count = int(spec["duration_frames"])
    tokenizer_label, count_fn = load_tokenizer()
    machine = detect_machine_info()

    temp_ctx: tempfile.TemporaryDirectory[str] | None = None
    if args.out:
        out_dir = Path(args.out).resolve()
        out_dir.mkdir(parents=True, exist_ok=True)
    else:
        temp_ctx = tempfile.TemporaryDirectory(prefix="nakkash-bench-")
        out_dir = Path(temp_ctx.name)

    work_root = out_dir / "work"
    work_root.mkdir(parents=True, exist_ok=True)
    results: list[dict[str, object]] = []
    chrome_bin = args.chrome or shutil.which("google-chrome") or shutil.which("chromium") or shutil.which("chromium-browser")

    try:
        for name in selected:
            if args.tokens_only:
                engine_spec = ENGINES[name]
                results.append(
                    {
                        "engine": name,
                        "display_name": engine_spec.display_name,
                        "status": "ok",
                        "version": None,
                        "tokens": count_engine_tokens(engine_spec, count_fn),
                        "timing": None,
                        "video": None,
                    }
                )
                continue

            if name == "nakkash":
                nakkash_bin = resolve_nakkash_bin(args.nakkash_bin)
                if nakkash_bin is None:
                    results.append(
                        {
                            "engine": "nakkash",
                            "display_name": "Nakkash (CPU)",
                            "status": "unavailable",
                            "reason": "nakkash binary not found",
                        }
                    )
                    continue
                results.append(
                    run_nakkash_bench(
                        nakkash_bin=nakkash_bin,
                        work_dir=work_root / "nakkash-cpu",
                        frame_count=frame_count,
                        warm_runs=args.warm_runs,
                        codec=args.codec,
                        use_gpu=False,
                        count_fn=count_fn,
                        timeout_s=args.timeout,
                    )
                )
                if args.nakkash_gpu:
                    results.append(
                        run_nakkash_bench(
                            nakkash_bin=nakkash_bin,
                            work_dir=work_root / "nakkash-gpu",
                            frame_count=frame_count,
                            warm_runs=args.warm_runs,
                            codec=args.codec,
                            use_gpu=True,
                            count_fn=count_fn,
                            timeout_s=args.timeout,
                        )
                    )
            elif name == "remotion":
                if shutil.which("node") is None or shutil.which("npm") is None:
                    results.append(
                        {
                            "engine": "remotion",
                            "display_name": "Remotion",
                            "status": "unavailable",
                            "reason": "node/npm not found",
                        }
                    )
                    continue
                results.append(
                    run_remotion_bench(
                        work_dir=work_root / "remotion",
                        frame_count=frame_count,
                        warm_runs=args.warm_runs,
                        codec=args.codec,
                        setup=args.setup,
                        count_fn=count_fn,
                        timeout_s=args.timeout,
                        chrome_bin=chrome_bin,
                    )
                )
            elif name == "hyperframes":
                if shutil.which("node") is None or shutil.which("npm") is None:
                    results.append(
                        {
                            "engine": "hyperframes",
                            "display_name": "HyperFrames",
                            "status": "unavailable",
                            "reason": "node/npm not found",
                        }
                    )
                    continue
                results.append(
                    run_hyperframes_bench(
                        work_dir=work_root / "hyperframes",
                        frame_count=frame_count,
                        warm_runs=args.warm_runs,
                        setup=args.setup,
                        count_fn=count_fn,
                        timeout_s=args.timeout,
                    )
                )

        if args.require_all and any(entry.get("status") != "ok" for entry in results):
            missing = [str(e["engine"]) for e in results if e.get("status") != "ok"]
            print(f"error: unavailable engine(s): {', '.join(missing)}", file=sys.stderr)
            return 1

        report: dict[str, object] = {
            "timestamp_utc": time.strftime("%Y-%m-%dT%H:%M:%SZ", time.gmtime()),
            "tokenizer": tokenizer_label,
            "spec": spec,
            "machine": machine,
            "results": results,
        }
        summary = format_markdown_summary(report)
        if args.out:
            (out_dir / "results.json").write_text(json.dumps(report, indent=2) + "\n", encoding="utf-8")
            (out_dir / "summary.md").write_text(summary, encoding="utf-8")
        print(summary)
        return 0
    finally:
        if temp_ctx is not None:
            temp_ctx.cleanup()


if __name__ == "__main__":
    raise SystemExit(main())
