"""Runs a series of render commands and measures each run (method in site/proof/compare-tools.md, "Benchmark").

For every run: the wall clock (monotonic, from start to exit) and the 1-minute load average when it started. Memory, from
the process tree (the command and every process it starts, found with libproc's proc_listchildpids every 20 ms):

- `fp_sum`: the peak of the summed physical footprint (phys_footprint, proc_pid_rusage; what Activity Monitor calls
  Memory). It counts memory that several processes share once in each of them, so for a tree of processes it is an
  upper bound; for one process it is exact.
- `fp_dedup` (with --dedup only): the peak of what macOS' `footprint` tool reports for the whole tree at once (its
  "total footprint", in which memory shared between the processes is counted once), sampled back to back. One
  `footprint` call takes about a second and several cores, so it runs only in the memory series, never in a timed one.
- `rss_sum`: the summed resident size, as the first benchmark measured it, for comparison.

Before a series it waits (at most --quiet-wait seconds) until the 1-minute load is under --quiet-load and records the
load and the busiest processes at the start.
"""
import argparse, ctypes, json, os, shutil, struct, subprocess, sys, tempfile, threading, time

lib = ctypes.CDLL("/usr/lib/libSystem.B.dylib")
_buf = ctypes.create_string_buffer(512)
_kids = (ctypes.c_int * 4096)()


def rusage(pid):
    # rusage_info_v4: uuid[16], then u64s; resident_size is field 6, phys_footprint field 7 (sys/resource.h)
    if lib.proc_pid_rusage(pid, 4, _buf) != 0:
        return None
    f = struct.unpack_from("<8Q", _buf.raw, 16)
    return f[6], f[7]


def tree(root):
    out, stack = [], [root]
    while stack:
        p = stack.pop(); out.append(p)
        n = lib.proc_listchildpids(p, _kids, ctypes.sizeof(_kids))
        stack += [_kids[i] for i in range(max(n, 0)) if _kids[i] > 0]
    return out


def loadavg():
    return [float(x) for x in subprocess.run(["sysctl", "-n", "vm.loadavg"], capture_output=True, text=True).stdout.split()[1:4]]


def dedup_sampler(root, state):
    fd, tmp = tempfile.mkstemp(suffix=".json"); os.close(fd)
    while not state["done"]:
        pids = tree(root)
        args = ["footprint", "-j", tmp]
        for p in pids:
            args += ["-p", str(p)]
        subprocess.run(args, capture_output=True, text=True)
        try:
            d = json.load(open(tmp))
        except Exception:
            continue
        got = {p.get("pid") for p in d.get("processes", [])}
        # the same pids' summed phys_footprint right after, to see how much the tree shares
        s = sum((rusage(p) or (0, 0))[1] for p in got)
        state["samples"].append({"asked": len(pids), "got": len(got), "total": d["total footprint"], "sum": s, "errors": len(d.get("errors") or [])})
        # a sample counts only when every process of the tree was read (one that exits mid-call drops out of it)
        if not state["done"] and set(pids) <= got:
            state["dedup"] = max(state["dedup"], d["total footprint"]); state["dedup_n"] += 1
    os.unlink(tmp)


def run(t, log, dedup):
    for d in t.get("clear", []):
        shutil.rmtree(d, ignore_errors=True) if os.path.isdir(d) else (os.path.exists(d) and os.unlink(d))
    load1 = loadavg()[0]
    t0 = time.monotonic()
    proc = subprocess.Popen(t["cmd"], cwd=t["cwd"], stdout=log, stderr=subprocess.STDOUT, stdin=subprocess.DEVNULL)
    state = {"done": False, "dedup": 0, "dedup_n": 0, "samples": []}
    th = None
    if dedup:
        th = threading.Thread(target=dedup_sampler, args=(proc.pid, state)); th.start()
    peak_fp = peak_rss = 0; nproc = 0
    while proc.poll() is None:
        s_fp = s_rss = 0; pids = tree(proc.pid)
        for p in pids:
            r = rusage(p)
            if r:
                s_rss += r[0]; s_fp += r[1]
        peak_fp = max(peak_fp, s_fp); peak_rss = max(peak_rss, s_rss); nproc = max(nproc, len(pids))
        time.sleep(0.02)
    wall = time.monotonic() - t0
    state["done"] = True
    if th:
        th.join()
    r = {"tool": t["tool"], "exit": proc.returncode, "wall_s": round(wall, 3), "load1": load1, "procs": nproc,
         "fp_sum_mib": round(peak_fp / 2**20, 1), "rss_sum_mib": round(peak_rss / 2**20, 1)}
    if dedup:
        r["fp_dedup_mib"] = round(state["dedup"] / 2**20, 1); r["fp_dedup_samples"] = state["dedup_n"]; r["fp_dedup_trace"] = state["samples"]
    for src, dst in t.get("keep", []):  # keep this run's output under a per-round name (determinism)
        if os.path.exists(src):
            os.replace(src, dst.format(round=t["_round"]))
    return r


def wait_quiet(limit, wait_s):
    t0 = time.monotonic()
    while True:
        la = loadavg()
        if la[0] < limit or time.monotonic() - t0 > wait_s:
            break
        time.sleep(15)
    top = subprocess.run(["ps", "-Ao", "pcpu=,comm="], capture_output=True, text=True).stdout.splitlines()
    top = sorted((l.strip().split(None, 1) for l in top if l.strip()), key=lambda x: -float(x[0]))[:5]
    return {"load": la, "waited_s": round(time.monotonic() - t0), "quiet": la[0] < limit,
            "top": [f"{c} {os.path.basename(n)[:48]}" for c, n in top]}


if __name__ == "__main__":
    a = argparse.ArgumentParser()
    a.add_argument("plan"); a.add_argument("out"); a.add_argument("--rounds", type=int, default=6)
    a.add_argument("--dedup", action="store_true"); a.add_argument("--quiet-load", type=float, default=3.0)
    a.add_argument("--quiet-wait", type=int, default=1200); a.add_argument("--log", default="/tmp/cmp-bench2/bench2.log")
    o = a.parse_args()
    plan = json.load(open(o.plan))
    q = wait_quiet(o.quiet_load, o.quiet_wait)
    print(json.dumps({"series": os.path.basename(o.plan), "start": time.strftime("%Y-%m-%d %H:%M:%S"), **q}), flush=True)
    results = {"series": os.path.basename(o.plan), "quiet": q, "start": time.strftime("%Y-%m-%d %H:%M:%S"), "runs": []}
    with open(o.log, "a") as log:
        for i in range(o.rounds):
            order = plan[i % len(plan):] + plan[:i % len(plan)]  # rotate who goes first each round
            for t in order:
                t = dict(t, _round=i + 1)
                r = run(t, log, o.dedup); r["round"] = i + 1
                print(json.dumps(r), flush=True); results["runs"].append(r)
    results["end_load"] = loadavg()
    json.dump(results, open(o.out, "w"), indent=1)
