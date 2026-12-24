#!/usr/bin/env python3
"""The comparison suite's harness: renders every brief's reference implementation in each tool,
cold and warm, N times, and records time, CPU time, peak memory of the whole process tree, output
size, a check that the output is the video the brief asks for, the tokens of each reference, and
the machine and versions it ran on. Python standard library only.

    run.py run [--tools nakkash,remotion,hyperframes] [--briefs 01-title-card,...] [--repeat 3]
               [--jobs N] [--modes cold,warm] [--nakkash BIN] [--work DIR] [--label NAME]
               [--out results.json]
    run.py summary results.json            # the markdown summary of a results file
    run.py measure --tool T DIR            # render what an agent wrote in DIR once; one JSON line
    run.py tokens                          # tokens of each reference implementation, as JSON

Install first with install.sh. The work folder is $NAKKASH_BENCH_WORK, else ~/.cache/nakkash-bench.
"""

from __future__ import annotations

import argparse
import ctypes
import datetime
import json
import os
import platform
import re
import shlex
import shutil
import signal
import statistics
import subprocess
import sys
import tempfile
import threading
import time
from pathlib import Path

HERE = Path(__file__).resolve().parent
REPO = HERE.parent.parent
BRIEFS = HERE / "briefs"
ASSETS = HERE / "assets"
FONT = REPO / "crates" / "nakkash-text" / "fonts" / "InterVariable.ttf"
TOOLS = ("nakkash", "remotion", "hyperframes")
SAMPLE_S = 0.05
MIB = 1024 * 1024


# ---------------------------------------------------------------- briefs


def brief_of(text: str, name: str) -> dict:
    """What a brief asks of the video, from its own lines: `- Size: 1920x1080`,
    `- Frame rate: 30 fps`, `- Length: 5 s`."""
    size = re.search(r"^- Size: (\d+)x(\d+)", text, re.M)
    fps = re.search(r"^- Frame rate: ([\d.]+) fps", text, re.M)
    length = re.search(r"^- Length: ([\d.]+) s", text, re.M)
    if not (size and fps and length):
        sys.exit(f"run.py: brief {name} lacks a Size, Frame rate or Length line")
    brief = {"id": name, "width": int(size[1]), "height": int(size[2]), "fps": float(fps[1]), "seconds": float(length[1])}
    brief["frames"] = round(brief["fps"] * brief["seconds"])
    return brief


def briefs(only: list[str] | None = None) -> list[dict]:
    """The suite's briefs, in name order, or those of `only`."""
    found = [brief_of(path.read_text(), path.stem) for path in sorted(BRIEFS.glob("*.md"))]
    if only:
        missing = set(only) - {b["id"] for b in found}
        if missing:
            sys.exit(f"run.py: no brief {', '.join(sorted(missing))}")
        found = [b for b in found if b["id"] in only]
    return found


# ---------------------------------------------------------------- tools


def home(path: Path | str) -> str:
    """A path as it may be written into a result: the home folder as `~`."""
    return str(path).replace(str(Path.home()), "~")


def glob1(root: Path, pattern: str) -> Path | None:
    hits = sorted(root.glob(pattern))
    return hits[-1] if hits else None


class Tool:
    """One renderer: how its reference sources reach the work folder, the command that renders a
    brief, what a cold run empties, and the files that make up a brief's reference."""

    name = ""

    def __init__(self, work: Path, jobs: int | None, nakkash: Path, agent: Path | None = None, extra: list[str] | None = None):
        """`agent`: an agent's own folder, holding one video in the tool's usual entry (see
        `measure`), in place of the references under the work folder. `extra`: arguments added to
        every render command, such as another codec or quality."""
        self.work, self.jobs, self.nakkash, self.agent = work, jobs, nakkash, agent
        self.extra = extra or []
        self.dir = work / self.name

    def env(self, state: Path) -> dict:
        """The environment of a render; `state` is the folder a cold run starts empty."""
        env = dict(os.environ)
        env["PATH"] = f"{self.work / 'node' / 'bin'}{os.pathsep}{env.get('PATH', '')}"
        env["TMPDIR"] = str(state / "tmp")
        env["DO_NOT_TRACK"] = "1"
        (state / "tmp").mkdir(parents=True, exist_ok=True)
        return env

    def sync(self, ids: list[str]) -> None: ...

    def command(self, brief: str, out: Path) -> list[str]: ...

    def cwd(self, brief: str) -> Path:
        return self.agent or self.dir

    def clear(self, brief: str) -> None:
        """What a cold run empties besides its state folder."""

    def sources(self, brief: str) -> list[Path]: ...

    def shared(self) -> list[Path]:
        return []

    def versions(self) -> dict: ...

    def phases(self, log: str) -> dict:
        """The time of each step of a render, in seconds, as the tool itself reports it."""
        return {}


def nakkash_user_cache(
    env: dict[str, str] | None = None,
    plat: str | None = None,
    home_dir: Path | None = None,
) -> Path:
    """User cache root matching `crates/nakkash-fonts/src/cache.rs::Cache::user`."""
    env = os.environ if env is None else env
    plat = sys.platform if plat is None else plat
    home_dir = Path.home() if home_dir is None else home_dir
    override = env.get("NAKKASH_CACHE")
    if override:
        return Path(override)
    if plat == "darwin":
        return home_dir / "Library" / "Caches" / "nakkash"
    xdg = env.get("XDG_CACHE_HOME")
    base = Path(xdg) if xdg else home_dir / ".cache"
    return base / "nakkash"


class Nakkash(Tool):
    name = "nakkash"

    def sync(self, ids):
        self.dir.mkdir(parents=True, exist_ok=True)
        for i in ids:
            shutil.copy2(HERE / "nakkash" / f"{i}.json", self.dir / f"{i}.json")
        (self.work / "assets").mkdir(exist_ok=True)
        shutil.copy2(ASSETS / "product.png", self.work / "assets" / "product.png")

    def env(self, state):
        env = super().env(state)
        env["NAKKASH_CACHE"] = str(state / "cache")
        # Codec libraries are installed, as the other tools' browsers are: `nakkash codecs fetch`
        # puts them in the user's cache at install time, and a cold run keeps them (D184).
        installed = nakkash_user_cache() / "codecs"
        kept = state / "cache" / "codecs"
        if installed.is_dir() and not kept.exists():
            kept.parent.mkdir(parents=True, exist_ok=True)
            kept.symlink_to(installed, target_is_directory=True)
        return env

    def command(self, brief, out):
        jobs = ["--threads", str(self.jobs)] if self.jobs else []
        scene = "scene.json" if self.agent else f"{brief}.json"
        return [str(self.nakkash), "render", scene, "--out", str(out), "--timings", *jobs, *self.extra]

    def phases(self, log):
        # `--timings` ends a render with `timings read=0.43ms … render=149.62ms encode=439.91ms`.
        line = next((l for l in reversed(log.splitlines()) if l.startswith("timings ")), "")
        return {k: round(float(v) / 1000, 3) for k, v in re.findall(r"(\w+)=([\d.]+)ms", line)}

    def sources(self, brief):
        return [HERE / "nakkash" / f"{brief}.json"]

    def versions(self):
        out = run_text([str(self.nakkash), "--version"]).strip()
        # A tree unpacked from an archive (a Colab job) has no git; its job names the commit.
        commit = run_text(["git", "-C", str(REPO), "rev-parse", "HEAD"]).strip() or os.environ.get("NAKKASH_SHA", "")
        dirty = bool(run_text(["git", "-C", str(REPO), "status", "--porcelain", "--", "crates"]).strip())
        codecs = [home(line) for line in run_text([str(self.nakkash), "codecs", "list"]).splitlines() if line.strip()]
        return {"nakkash": out.split()[-1] if out else None, "commit": commit, "crates_dirty": dirty, "codecs": codecs or None}


class Remotion(Tool):
    name = "remotion"

    def sync(self, ids):
        src = HERE / "remotion"
        for rel in ("src", "tsconfig.json"):
            target = self.dir / rel
            if target.is_dir():
                shutil.rmtree(target)
            (shutil.copytree if (src / rel).is_dir() else shutil.copy2)(src / rel, target)
        public = self.dir / "public"
        public.mkdir(exist_ok=True)
        shutil.copy2(ASSETS / "product.png", public / "product.png")
        shutil.copy2(FONT, public / "InterVariable.ttf")

    def browser(self) -> Path | None:
        return glob1(self.dir / "node_modules" / ".remotion", "chrome-headless-shell/*/*/*/chrome-headless-shell")

    def command(self, brief, out):
        jobs = ["--concurrency", str(self.jobs)] if self.jobs else []
        cli = self.dir / "node_modules" / ".bin" / "remotion"
        browser = self.browser()
        pinned = ["--browser-executable", str(browser)] if browser else []
        composition = "main" if self.agent else brief
        return [str(cli), "render", "src/index.ts", composition, str(out), "--log=error", *pinned, *jobs, *self.extra]

    def clear(self, brief):
        # The bundler's cache; the bundle itself goes to TMPDIR, which a cold run starts empty.
        shutil.rmtree(self.dir / "node_modules" / ".cache", ignore_errors=True)

    def sources(self, brief):
        return [HERE / "remotion" / "src" / "briefs" / f"{brief}.tsx"]

    def shared(self):
        return [HERE / "remotion" / "src" / n for n in ("index.ts", "Root.tsx", "anim.ts")]

    def versions(self):
        browser = self.browser()
        return {
            "remotion": package_version(self.dir, "remotion"),
            "react": package_version(self.dir, "react"),
            "browser": run_text([str(browser), "--version"]).strip() if browser else None,
        }


class HyperFrames(Tool):
    name = "hyperframes"

    def sync(self, ids):
        gsap = self.dir / "node_modules" / "gsap" / "dist" / "gsap.min.js"
        for i in ids:
            target = self.dir / i
            target.mkdir(parents=True, exist_ok=True)
            shutil.copy2(HERE / "hyperframes" / i / "index.html", target / "index.html")
            assets = target / "assets"
            assets.mkdir(exist_ok=True)
            for f in (ASSETS / "product.png", FONT, gsap):
                shutil.copy2(f, assets / f.name)

    def browser(self) -> Path | None:
        return glob1(self.work / "hyperframes-browser", "chrome/chrome-headless-shell/*/*/chrome-headless-shell")

    def env(self, state):
        env = super().env(state)
        env["HYPERFRAMES_NO_TELEMETRY"] = "1"
        env["HYPERFRAMES_CACHE_DIR"] = str(state / "cache")
        browser = self.browser()
        if browser:
            env["HYPERFRAMES_BROWSER_PATH"] = str(browser)
        return env

    def command(self, brief, out):
        jobs = ["--workers", str(self.jobs)] if self.jobs else []
        cli = self.dir / "node_modules" / ".bin" / "hyperframes"
        return [str(cli), "render", "." if self.agent else brief, "-o", str(out), "--quiet", *jobs, *self.extra]

    def clear(self, brief):
        # What a render leaves in the project: its history, proxies and render leftovers.
        for leftover in (".hyperframes", "renders"):
            shutil.rmtree(self.cwd(brief) / ("" if self.agent else brief) / leftover, ignore_errors=True)

    def sources(self, brief):
        return [HERE / "hyperframes" / brief / "index.html"]

    def versions(self):
        browser = self.browser()
        return {
            "hyperframes": package_version(self.dir, "hyperframes"),
            "gsap": package_version(self.dir, "gsap"),
            "browser": run_text([str(browser), "--version"]).strip() if browser else None,
        }


def tools(names, work, jobs, nakkash, agent: Path | None = None, extra: dict | None = None) -> list[Tool]:
    kinds = {"nakkash": Nakkash, "remotion": Remotion, "hyperframes": HyperFrames}
    return [kinds[n](work, jobs, nakkash, agent, (extra or {}).get(n)) for n in names]


def package_version(project: Path, name: str) -> str | None:
    path = project / "node_modules" / name / "package.json"
    return json.loads(path.read_text())["version"] if path.is_file() else None


def run_text(cmd, **kw) -> str:
    try:
        return subprocess.run(cmd, capture_output=True, text=True, timeout=60, **kw).stdout
    except (OSError, subprocess.SubprocessError):
        return ""


# ---------------------------------------------------------------- memory of a process tree


class Tree:
    """The processes under one root: their pids, and the resident and the platform's own measure
    of each one's memory (macOS: its physical footprint; Linux: its proportional set size, which
    shares pages two processes map between them)."""

    def __init__(self):
        self.mac = sys.platform == "darwin"
        if self.mac:
            self.lib = ctypes.CDLL("/usr/lib/libproc.dylib")
            self.pids = (ctypes.c_int * 4096)()
            # rusage_info_v0: a uuid, then ten 64-bit counters; room for later versions too.
            self.info = (ctypes.c_uint64 * 64)()

    def pids_under(self, root: int) -> list[int]:
        if self.mac:
            seen, todo = [], [root]
            while todo:
                pid = todo.pop()
                seen.append(pid)
                n = self.lib.proc_listchildpids(pid, self.pids, ctypes.sizeof(self.pids))
                todo.extend(self.pids[: max(0, n)])
            return seen
        # Linux: every process's parent from /proc, which also sees children a thread started.
        parent = {}
        for entry in os.scandir("/proc"):
            if entry.name.isdigit():
                try:
                    with open(f"/proc/{entry.name}/stat") as f:
                        parent[int(entry.name)] = int(f.read().rsplit(")", 1)[1].split()[1])
                except (OSError, IndexError, ValueError):
                    pass
        kids: dict[int, list[int]] = {}
        for pid, ppid in parent.items():
            kids.setdefault(ppid, []).append(pid)
        seen, todo = [], [root]
        while todo:
            pid = todo.pop()
            seen.append(pid)
            todo.extend(kids.get(pid, []))
        return seen

    def started(self, pid: int) -> int | None:
        """When the process started, in the kernel's own units: with the pid it names one process,
        never a later one that reuses the pid. None once it is gone."""
        if self.mac:
            if self.lib.proc_pid_rusage(pid, 0, self.info) != 0:
                return None
            return int(self.info[10])  # ri_proc_start_abstime
        try:
            with open(f"/proc/{pid}/stat") as f:
                return int(f.read().rsplit(")", 1)[1].split()[19])  # starttime, field 22
        except (OSError, IndexError, ValueError):
            return None

    def memory(self, pid: int) -> tuple[int, int]:
        """(resident bytes, footprint or PSS bytes) of one process; zeros once it is gone."""
        if self.mac:
            if self.lib.proc_pid_rusage(pid, 0, self.info) != 0:
                return 0, 0
            # After the 16-byte uuid (two slots): user, system, idle wakeups, interrupt wakeups,
            # pageins, wired, resident, footprint.
            return int(self.info[8]), int(self.info[9])
        rss = pss = 0
        try:
            with open(f"/proc/{pid}/smaps_rollup") as f:
                for line in f:
                    if line.startswith("Rss:"):
                        rss = int(line.split()[1]) * 1024
                    elif line.startswith("Pss:"):
                        pss = int(line.split()[1]) * 1024
        except OSError:
            pass
        return rss, pss


class Sampler(threading.Thread):
    """Samples a process tree every SAMPLE_S seconds until stopped; keeps the peaks of the summed
    resident memory, of the summed footprint (PSS on Linux), and the largest process count."""

    def __init__(self, root: int):
        super().__init__(daemon=True)
        self.root, self.tree = root, Tree()
        self.peak_rss = self.peak_own = self.peak_procs = self.samples = 0
        self.seen: dict[int, int | None] = {}  # pid -> its start, as first seen
        self.done = threading.Event()

    def run(self):
        while not self.done.is_set():
            pids = self.tree.pids_under(self.root)
            for pid in pids:
                if pid not in self.seen:
                    self.seen[pid] = self.tree.started(pid)
            rss = own = 0
            for pid in pids:
                r, o = self.tree.memory(pid)
                rss, own = rss + r, own + o
            self.peak_rss = max(self.peak_rss, rss)
            self.peak_own = max(self.peak_own, own)
            self.peak_procs = max(self.peak_procs, len(pids))
            self.samples += 1
            self.done.wait(SAMPLE_S)


# ---------------------------------------------------------------- one render


def kill(pid: int) -> None:
    try:
        os.kill(pid, signal.SIGKILL)
    except (ProcessLookupError, PermissionError):
        pass


def drop_os_cache() -> str:
    """Empties the OS file cache where this user may: Linux as root. Says what it did."""
    if sys.platform.startswith("linux") and os.geteuid() == 0:
        os.sync()
        try:
            Path("/proc/sys/vm/drop_caches").write_text("3\n")
            return "dropped"
        except OSError as e:
            return f"kept ({e.strerror})"
    if sys.platform == "darwin" and subprocess.run(["sudo", "-n", "purge"], capture_output=True).returncode == 0:
        return "dropped"
    return "kept"


def render(tool: Tool, brief: str, out: Path, state: Path, log: Path, timeout: float = 600) -> dict:
    """Runs one render as a fresh process in a session of its own and measures it; after `timeout`
    seconds every process under it is killed and the run recorded as timed out."""
    out.parent.mkdir(parents=True, exist_ok=True)
    out.unlink(missing_ok=True)
    env = tool.env(state)
    before = os.times()
    start = time.perf_counter()
    with open(log, "w") as err:
        child = subprocess.Popen(tool.command(brief, out), cwd=tool.cwd(brief), env=env, start_new_session=True,
                                 stdin=subprocess.DEVNULL, stdout=err, stderr=subprocess.STDOUT)
        sampler = Sampler(child.pid)
        sampler.start()
        timed_out = threading.Event()

        def stop():
            timed_out.set()
            for pid in reversed(sampler.tree.pids_under(child.pid)):
                kill(pid)

        timer = threading.Timer(timeout, stop)
        timer.start()
        _, status, usage = os.wait4(child.pid, 0)
        timer.cancel()
        wall = time.perf_counter() - start
        sampler.done.set()
        sampler.join()
    child.returncode = os.waitstatus_to_exitcode(status)
    after = os.times()
    # ru_maxrss of the largest process reaped under this one: bytes on macOS, KiB on Linux.
    unit = 1 if sys.platform == "darwin" else 1024
    # A browser a tool starts in a process group of its own can outlive the tool; nothing the render
    # started may run on into the next one. Only the very processes seen in its tree are stopped:
    # a pid whose start differs now names another process.
    for pid, began in sampler.seen.items():
        if pid != child.pid and began is not None and sampler.tree.started(pid) == began:
            kill(pid)
    return {
        "exit": child.returncode,
        "timed_out": timed_out.is_set(),
        "wall_s": round(wall, 3),
        "cpu_s": round((after.children_user - before.children_user) + (after.children_system - before.children_system), 3),
        "peak_rss_mib": round(sampler.peak_rss / MIB, 1),
        "peak_footprint_mib" if sys.platform == "darwin" else "peak_pss_mib": round(sampler.peak_own / MIB, 1),
        "largest_process_rss_mib": round(usage.ru_maxrss * unit / MIB, 1),
        "processes": sampler.peak_procs,
        "samples": sampler.samples,
        "bytes": out.stat().st_size if out.is_file() else None,
        "phases_s": tool.phases(log.read_text(errors="replace")) or None,
    }


# ---------------------------------------------------------------- is it the video the brief asks for


def probe(video: Path, brief: dict) -> dict:
    """Checks the output is a video of the brief's size, frame rate and length that decodes from
    end to end, and that it is not blank: three small grey frames at a quarter, a half and nine
    tenths of its length, each with some contrast. Keeps those frames to compare tools."""
    if not video.is_file():
        return {"ok": False, "problems": ["no output"]}
    p = subprocess.run(["ffprobe", "-v", "error", "-select_streams", "v:0", "-count_packets",
                        "-show_entries", "stream=codec_name,pix_fmt,width,height,avg_frame_rate,nb_read_packets:format=duration",
                        "-of", "json", str(video)], capture_output=True, text=True)
    if p.returncode != 0:
        return {"ok": False, "problems": [f"ffprobe: {p.stderr.strip()[:200]}"]}
    info = json.loads(p.stdout)
    s = (info.get("streams") or [{}])[0]
    num, _, den = (s.get("avg_frame_rate") or "0/1").partition("/")
    fps = float(num) / float(den or 1) if float(den or 1) else 0.0
    got = {
        "codec": s.get("codec_name"),
        "pix_fmt": s.get("pix_fmt"),
        "width": s.get("width"),
        "height": s.get("height"),
        "fps": round(fps, 3),
        "frames": int(s.get("nb_read_packets") or 0),
        "seconds": round(float(info.get("format", {}).get("duration") or 0), 3),
    }
    problems = []
    if (got["width"], got["height"]) != (brief["width"], brief["height"]):
        problems.append(f"size {got['width']}x{got['height']}, asked {brief['width']}x{brief['height']}")
    if abs(got["fps"] - brief["fps"]) > 0.01:
        problems.append(f"frame rate {got['fps']}, asked {brief['fps']}")
    if abs(got["frames"] - brief["frames"]) > 1:
        problems.append(f"{got['frames']} frames, asked {brief['frames']}")
    decode = subprocess.run(["ffmpeg", "-v", "error", "-i", str(video), "-f", "null", "-"], capture_output=True, text=True)
    if decode.returncode != 0 or decode.stderr.strip():
        problems.append(f"decode: {decode.stderr.strip()[:200]}")
    thumbs = []
    for share in (0.25, 0.5, 0.9):
        t = brief["seconds"] * share
        raw = subprocess.run(["ffmpeg", "-v", "error", "-ss", f"{t:.3f}", "-i", str(video), "-frames:v", "1",
                              "-vf", "scale=64:36,format=gray", "-f", "rawvideo", "-"], capture_output=True).stdout
        if len(raw) != 64 * 36:
            problems.append(f"no frame at {t:.2f} s")
            continue
        thumbs.append(list(raw))
        if statistics.pstdev(raw) < 2:
            problems.append(f"blank frame at {t:.2f} s")
    got.update(ok=not problems, problems=problems, thumbs=thumbs)
    return got


def thumb_diff(a: list, b: list) -> float | None:
    """Mean absolute difference, 0 to 255, between two sets of grey thumbnails."""
    if not a or len(a) != len(b):
        return None
    total = sum(abs(x - y) for ta, tb in zip(a, b) for x, y in zip(ta, tb))
    return round(total / (len(a) * 64 * 36), 2)


# ---------------------------------------------------------------- tokens


def tokens(work: Path, chosen: list[Tool], ids: list[str]) -> dict:
    """Tokens (o200k_base) and bytes of each brief's reference in each tool, and of the files a
    tool's project shares between briefs."""
    counter = work / "tokens" / "count.mjs"
    shutil.copy2(HERE / "tokens" / "count.mjs", counter)
    files = sorted({str(p) for t in chosen for i in ids for p in t.sources(i)} | {str(p) for t in chosen for p in t.shared()})
    node = work / "node" / "bin" / "node"
    p = subprocess.run([str(node), str(counter), *files], capture_output=True, text=True, cwd=work / "tokens")
    if p.returncode != 0:
        return {"error": p.stderr.strip()[:300]}
    counted = json.loads(p.stdout)
    table = {"encoding": counted["encoding"], "briefs": {}, "shared": {}}
    for t in chosen:
        for i in ids:
            n = [counted["files"][str(f)] for f in t.sources(i)]
            table["briefs"].setdefault(i, {})[t.name] = {"tokens": sum(x["tokens"] for x in n), "bytes": sum(x["bytes"] for x in n)}
        shared = [counted["files"][str(f)] for f in t.shared()]
        table["shared"][t.name] = {"tokens": sum(x["tokens"] for x in shared), "bytes": sum(x["bytes"] for x in shared),
                                   "files": [str(f.relative_to(HERE)) for f in t.shared()]}
    return table


# ---------------------------------------------------------------- the machine


def environment(work: Path, chosen: list[Tool], jobs: int | None) -> dict:
    mac = sys.platform == "darwin"
    env = {
        "date_utc": datetime.datetime.now(datetime.timezone.utc).strftime("%Y-%m-%dT%H:%M:%SZ"),
        "os": platform.system(),
        "os_release": platform.release(),
        "arch": platform.machine(),
        "python": platform.python_version(),
        "cores_logical": os.cpu_count(),
        "jobs": jobs,
        "nice": os.getpriority(os.PRIO_PROCESS, 0),
        "load_1m": round(os.getloadavg()[0], 2),
    }
    if mac:
        sysctl = lambda k: run_text(["sysctl", "-n", k]).strip()
        env.update(os_name=f"macOS {platform.mac_ver()[0]}", cpu=sysctl("machdep.cpu.brand_string"),
                   cores_physical=int(sysctl("hw.physicalcpu") or 0),
                   cores_performance=int(sysctl("hw.perflevel0.physicalcpu") or 0) or None,
                   memory_gib=round(int(sysctl("hw.memsize") or 0) / 2**30, 1),
                   power=(run_text(["pmset", "-g", "batt"]).splitlines() or [""])[0].split("'")[1:2])
        env["power"] = env["power"][0] if env["power"] else None
    else:
        release = dict(re.findall(r'^(\w+)="?([^"\n]*)"?', Path("/etc/os-release").read_text(), re.M)) if Path("/etc/os-release").is_file() else {}
        lscpu = dict(re.findall(r"^([^:\n]+):\s*(.+)$", run_text(["lscpu"]), re.M))
        cpuinfo = Path("/proc/cpuinfo").read_text() if Path("/proc/cpuinfo").is_file() else ""
        family = re.search(r"^cpu family\s*:\s*(\d+)", cpuinfo, re.M)
        model = re.search(r"^model\s*:\s*(\d+)", cpuinfo, re.M)
        mem = re.search(r"^MemTotal:\s*(\d+)", Path("/proc/meminfo").read_text(), re.M)
        sockets, per = lscpu.get("Socket(s)", "1"), lscpu.get("Core(s) per socket", "0")
        env.update(os_name=release.get("PRETTY_NAME"), cpu=lscpu.get("Model name"),
                   cpu_family_model=f"{family[1]}-{model[1]}" if family and model else None,
                   cores_physical=int(sockets) * int(per) if sockets.isdigit() and per.isdigit() else None,
                   memory_gib=round(int(mem[1]) / 2**20, 1) if mem else None,
                   gpu=run_text(["nvidia-smi", "--query-gpu=name", "--format=csv,noheader"]).strip() or None)
    versions = {
        "node": run_text([str(work / "node" / "bin" / "node"), "--version"]).strip() or None,
        "ffmpeg": (run_text(["ffmpeg", "-version"]).splitlines() or [""])[0].split(" Copyright")[0] or None,
    }
    for t in chosen:
        versions[t.name] = t.versions()
    env["versions"] = versions
    env["pinned"] = json.loads((HERE / "versions.json").read_text())
    return env


# ---------------------------------------------------------------- the suite


def stats(values: list[float]) -> dict | None:
    values = [v for v in values if v is not None]
    if not values:
        return None
    med = statistics.median(values)
    return {
        "median": round(med, 3),
        "min": round(min(values), 3),
        "max": round(max(values), 3),
        "spread": round((max(values) - min(values)) / med, 3) if med else None,
        "n": len(values),
    }


METRICS = ("wall_s", "cpu_s", "peak_rss_mib", "peak_footprint_mib", "peak_pss_mib", "largest_process_rss_mib", "bytes")


def suite(args) -> None:
    work = Path(args.work).expanduser().resolve()
    extra: dict[str, list[str]] = {}
    for given in args.args:
        name, _, words = given.partition("=")
        if name not in TOOLS:
            sys.exit(f"run.py: --args names no tool: {given}")
        extra.setdefault(name, []).extend(shlex.split(words))
    chosen = tools(args.tools.split(","), work, args.jobs, Path(args.nakkash).resolve(), extra=extra)
    plan = briefs(args.briefs.split(",") if args.briefs else None)
    ids = [b["id"] for b in plan]
    modes = args.modes.split(",")
    label = args.label or f"{platform.system().lower()}-{datetime.datetime.now():%Y%m%d-%H%M}"
    runs_dir = work / "runs" / label
    for t in chosen:
        t.sync(ids)
    result = {
        "suite": "nakkash comparison suite",
        "label": label,
        "repeat": args.repeat,
        "modes": modes,
        "sample_interval_s": SAMPLE_S,
        "environment": environment(work, chosen, args.jobs),
        "extra_args": extra,
        "tokens": tokens(work, chosen, ids),
        "briefs": {b["id"]: b for b in plan},
        "runs": [],
    }

    def one(t: Tool, b: dict, mode: str, i: int, state: Path) -> None:
        os_cache = None
        if mode == "cold":
            shutil.rmtree(state, ignore_errors=True)
            t.clear(b["id"])
            os_cache = drop_os_cache()
        state.mkdir(parents=True, exist_ok=True)
        out = runs_dir / t.name / b["id"] / f"{mode}-{i}.mp4"
        m = render(t, b["id"], out, state, out.with_suffix(".log"), args.render_timeout)
        if m["timed_out"]:
            check = {"ok": False, "problems": [f"timed out after {args.render_timeout:g} s"]}
        elif m["exit"] != 0:
            check = {"ok": False, "problems": [f"exit {m['exit']}: " + tail(out.with_suffix(".log"))]}
        else:
            check = probe(out, b)
        record = {"tool": t.name, "brief": b["id"], "mode": mode, "i": i, "os_cache": os_cache, **m, "check": check}
        result["runs"].append(record)
        thumbs = "" if check.get("ok") else f"  {'; '.join(check.get('problems', []))[:160]}"
        print(f"{t.name:12} {b['id']:18} {mode:5} {i}  {m['wall_s']:7.2f} s  cpu {m['cpu_s']:7.2f} s  "
              f"rss {m['peak_rss_mib']:7.1f} MiB  {'ok' if check.get('ok') else 'FAIL'}{thumbs}", flush=True)

    # A time box ends a run with SIGINT (or SIGTERM): what was measured until then is still written.
    signal.signal(signal.SIGTERM, signal.default_int_handler)
    try:
        # Cold runs, the tools taking turns brief by brief, each round in another tool order.
        if "cold" in modes:
            for i in range(args.repeat):
                for b in plan:
                    for t in rotate(chosen, i):
                        one(t, b, "cold", i, work / "state" / t.name / "cold")
        # Warm runs: one untimed run of each brief primes each tool's caches, then the timed ones.
        if "warm" in modes:
            for t in chosen:
                for b in plan:
                    one(t, b, "prime", 0, work / "state" / t.name / "warm")
            for i in range(args.repeat):
                for b in plan:
                    for t in rotate(chosen, i):
                        one(t, b, "warm", i, work / "state" / t.name / "warm")
    except KeyboardInterrupt:
        result["interrupted"] = True
        print("interrupted: writing what was measured", flush=True)

    # Cross-tool sameness: each output's thumbnails against nakkash's for the same brief and mode.
    reference = {(r["brief"], r["mode"], r["i"]): r["check"].get("thumbs") for r in result["runs"] if r["tool"] == "nakkash"}
    for r in result["runs"]:
        r["thumb_diff_vs_nakkash"] = thumb_diff(r["check"].get("thumbs"), reference.get((r["brief"], r["mode"], r["i"])))
    for r in result["runs"]:
        r["check"].pop("thumbs", None)
    result["summary"] = summarize(result)
    result["environment"]["load_1m_end"] = round(os.getloadavg()[0], 2)
    out = Path(args.out) if args.out else runs_dir / "results.json"
    out.parent.mkdir(parents=True, exist_ok=True)
    text = json.dumps(result, indent=1)
    out.write_text(text.replace(str(Path.home()), "~"))
    print(f"results: {home(out)}")


def rotate(items: list, k: int) -> list:
    k %= len(items)
    return items[k:] + items[:k]


def tail(log: Path, n: int = 300) -> str:
    try:
        return log.read_text(errors="replace").strip()[-n:].replace("\n", " | ")
    except OSError:
        return ""


def summarize(result: dict) -> dict:
    """Per tool, brief and mode: median, range and spread of every metric, and how many runs were
    valid videos."""
    groups: dict = {}
    for r in result["runs"]:
        if r["mode"] == "prime":
            continue
        groups.setdefault((r["tool"], r["brief"], r["mode"]), []).append(r)
    summary = {}
    for (tool, brief, mode), runs in sorted(groups.items()):
        entry = {m: stats([r.get(m) for r in runs]) for m in METRICS if any(m in r for r in runs)}
        entry["valid"] = f"{sum(1 for r in runs if r['check'].get('ok'))}/{len(runs)}"
        codecs = sorted({r["check"].get("codec") for r in runs if r["check"].get("ok") and r["check"].get("codec")})
        entry["codec"] = "/".join(codecs) if codecs else None
        entry["thumb_diff_vs_nakkash"] = stats([r.get("thumb_diff_vs_nakkash") for r in runs])
        steps = sorted({k for r in runs for k in (r.get("phases_s") or {})})
        if steps:
            entry["phases_s"] = {k: stats([(r.get("phases_s") or {}).get(k) for r in runs]) for k in steps}
        summary.setdefault(tool, {}).setdefault(brief, {})[mode] = entry
    return summary


# ---------------------------------------------------------------- markdown


def markdown(result: dict) -> str:
    env, summary = result["environment"], result["summary"]
    v = env["versions"]
    tool_names = [t for t in TOOLS if t in summary]
    own = "peak_footprint_mib" if env["os"] == "Darwin" else "peak_pss_mib"
    lines = [
        f"# Comparison suite: {result['label']}",
        "",
        f"- **Machine:** {env.get('cpu')}, {env.get('cores_physical')} physical / {env.get('cores_logical')} logical cores, "
        f"{env.get('memory_gib')} GiB, {env.get('os_name')} ({env['arch']}){', GPU ' + env['gpu'] if env.get('gpu') else ''}",
        f"- **When:** {env['date_utc']}; load {env['load_1m']} at start, {env.get('load_1m_end')} at end; nice {env['nice']}; "
        f"parallelism {env['jobs'] or 'each tool its default'}",
        f"- **Versions:** nakkash {v.get('nakkash', {}).get('commit', '?')[:10]}, "
        + ", ".join(f"{k} {v[k].get(k)}" for k in ("remotion", "hyperframes") if k in v)
        + f", node {v.get('node')}, {v.get('ffmpeg')}",
        *([f"- **Extra arguments:** " + "; ".join(f"{k} `{' '.join(v)}`" for k, v in result["extra_args"].items())] if result.get("extra_args") else []),
        f"- **Runs:** {result['repeat']} cold and {result['repeat']} warm per tool and brief; median (min–max). "
        f"Memory is the peak over the whole process tree, sampled every {int(result['sample_interval_s'] * 1000)} ms.",
        "",
    ]
    for mode in result["modes"]:
        lines += [f"## {mode.capitalize()} render", "", "| Brief | " + " | ".join(f"{t} time" for t in tool_names) + " | "
                  + " | ".join(f"{t} RSS" for t in tool_names) + " |", "|---|" + "---:|" * (2 * len(tool_names))]
        for brief in result["briefs"]:
            cells = []
            for metric, unit in (("wall_s", "s"), ("peak_rss_mib", "MiB")):
                for t in tool_names:
                    s = summary.get(t, {}).get(brief, {}).get(mode, {}).get(metric)
                    digits = 2 if unit == "s" else 0
                    cells.append(f"{s['median']:.{digits}f} ({s['min']:.{digits}f}–{s['max']:.{digits}f}) {unit}" if s else "–")
            lines.append(f"| {brief} | " + " | ".join(cells) + " |")
        lines.append("")
    lines += ["## Footprint, CPU time, size, checks (warm medians)", "",
              "| Brief | Tool | " + ("Footprint" if own == "peak_footprint_mib" else "PSS") + " | CPU time | Output | Codec | Valid | Frames vs nakkash | Steps the tool reports |",
              "|---|---|---:|---:|---:|---|---:|---:|---|"]
    mode = "warm" if "warm" in result["modes"] else result["modes"][0]
    for brief in result["briefs"]:
        for t in tool_names:
            e = summary.get(t, {}).get(brief, {}).get(mode, {})
            g = lambda k: (e.get(k) or {}).get("median")
            fmt = lambda x, f: f.format(x) if x is not None else "–"
            codec = e.get("codec") or "–"
            steps = ", ".join(f"{k} {v['median']:.2f} s" for k, v in (e.get("phases_s") or {}).items() if v and v["median"] >= 0.05)
            lines.append(f"| {brief} | {t} | {fmt(g(own), '{:.0f} MiB')} | {fmt(g('cpu_s'), '{:.2f} s')} | "
                         f"{fmt(g('bytes') and g('bytes') / 1024, '{:.0f} KiB')} | {codec} | {e.get('valid', '–')} | {fmt(g('thumb_diff_vs_nakkash'), '{:.1f}')} | {steps or '–'} |")
    tok = result.get("tokens", {})
    if tok.get("briefs"):
        lines += ["", f"## Tokens of each reference ({tok['encoding']})", "", "| Brief | " + " | ".join(tool_names) + " |",
                  "|---|" + "---:|" * len(tool_names)]
        for brief, per in tok["briefs"].items():
            lines.append(f"| {brief} | " + " | ".join(str(per.get(t, {}).get("tokens", "–")) for t in tool_names) + " |")
        lines.append("| shared files | " + " | ".join(str(tok["shared"].get(t, {}).get("tokens", 0)) for t in tool_names) + " |")
    lines += ["", "Frames vs nakkash: mean absolute grey difference (0–255) of 64x36 thumbnails at 25, 50 and 90 % of the length; "
              "a sanity check that the tools drew the same scene, not a quality score."]
    if env.get("os") == "Darwin":
        lines.append("Encoders: on macOS nakkash uses the system hardware H.264 encoder (VideoToolbox) by default (output codecs recorded in the table above); "
                     "the browser-based tools use ffmpeg software H.264.")
    else:
        codecs_lines = v.get("nakkash", {}).get("codecs") or []
        has_openh264 = any("kept:" in line and "not kept:" not in line for line in codecs_lines)
        nk_enc = "software OpenH264 (`nakkash codecs fetch`)" if has_openh264 else "built-in software AV1"
        lines.append(f"Encoders: on Linux nakkash uses {nk_enc} by default (output codecs recorded in the table above); "
                     "the browser-based tools use ffmpeg software H.264.")
    lines.append("")
    return "\n".join(lines)


# ---------------------------------------------------------------- agent mode


def measure(args) -> None:
    """Renders what an agent wrote in `dir` once, cold, checks it against the brief in the folder
    (`brief.md`), and prints one JSON line, for `nakkash bench --measure`. The entries are each
    tool's usual ones: nakkash `scene.json`; Remotion a project whose `src/index.ts` registers a
    composition `main`; HyperFrames `index.html`."""
    work = Path(args.work).expanduser().resolve()
    folder = Path(args.dir).resolve()
    tool = tools([args.tool], work, args.jobs, Path(args.nakkash).resolve(), agent=folder)[0]
    brief = brief_of((folder / "brief.md").read_text(), folder.name)
    out = folder / "video.mp4"
    with tempfile.TemporaryDirectory() as state:
        m = render(tool, folder.name, out, Path(state), folder / "render.log")
    check = probe(out, brief) if m["exit"] == 0 else {"ok": False, "problems": [f"exit {m['exit']}: " + tail(folder / "render.log")]}
    check.pop("thumbs", None)
    print(json.dumps({"render_seconds": m["wall_s"], "render_cpu_seconds": m["cpu_s"], "peak_rss_mib": m["peak_rss_mib"],
                      "video_seconds": check.get("seconds"), "valid": check.get("ok"), "problems": check.get("problems")}))


# ---------------------------------------------------------------- main


def main() -> None:
    default_work = os.environ.get("NAKKASH_BENCH_WORK", str(Path.home() / ".cache" / "nakkash-bench"))
    default_bin = os.environ.get("NAKKASH_BIN", str(REPO / "target" / "release" / "nakkash"))
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    sub = ap.add_subparsers(dest="cmd", required=True)
    r = sub.add_parser("run", help="run the suite")
    r.add_argument("--tools", default=",".join(TOOLS))
    r.add_argument("--briefs", default="")
    r.add_argument("--repeat", type=int, default=3)
    r.add_argument("--jobs", type=int, default=None, help="parallelism given to every tool (nakkash --threads, Remotion --concurrency, HyperFrames --workers); each tool's default when left out")
    r.add_argument("--modes", default="cold,warm")
    r.add_argument("--args", action="append", default=[], metavar="TOOL=ARGS",
                   help="arguments added to one tool's render command, e.g. nakkash='--video-quality draft'; repeatable")
    r.add_argument("--render-timeout", type=float, default=600, help="seconds one render may take before it is killed (600)")
    r.add_argument("--label", default="")
    r.add_argument("--out", default="")
    s = sub.add_parser("summary", help="the markdown summary of a results file")
    s.add_argument("results")
    m = sub.add_parser("measure", help="render what an agent wrote in a folder, once")
    m.add_argument("--tool", required=True, choices=TOOLS)
    m.add_argument("dir")
    m.add_argument("--jobs", type=int, default=None)
    t = sub.add_parser("tokens", help="tokens of each reference implementation")
    for p in (r, m, t):
        p.add_argument("--work", default=default_work)
        p.add_argument("--nakkash", default=default_bin)
    args = ap.parse_args()
    if args.cmd == "run":
        suite(args)
    elif args.cmd == "summary":
        print(markdown(json.loads(Path(args.results).read_text())))
    elif args.cmd == "measure":
        measure(args)
    else:
        work = Path(args.work).expanduser().resolve()
        chosen = tools(TOOLS, work, None, Path(args.nakkash))
        print(json.dumps(tokens(work, chosen, [b["id"] for b in briefs()]), indent=1))


if __name__ == "__main__":
    main()
