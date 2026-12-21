"""Times one render command: wall clock, and the peak of the summed RSS of its whole process tree (sampled every 50 ms)."""
import json, subprocess, sys, time

def tree_rss(root):
    out = subprocess.run(["ps", "-axo", "pid=,ppid=,rss="], capture_output=True, text=True).stdout
    kids, rss = {}, {}
    for line in out.splitlines():
        p, pp, r = (int(x) for x in line.split())
        kids.setdefault(pp, []).append(p); rss[p] = r
    total, stack = 0, [root]
    while stack:
        p = stack.pop(); total += rss.get(p, 0); stack += kids.get(p, [])
    return total  # KiB

def run(label, cwd, cmd, log):
    load = subprocess.run(["sysctl", "-n", "vm.loadavg"], capture_output=True, text=True).stdout.split()[1]
    t0 = time.monotonic()
    proc = subprocess.Popen(cmd, cwd=cwd, stdout=log, stderr=subprocess.STDOUT)
    peak = 0
    while proc.poll() is None:
        peak = max(peak, tree_rss(proc.pid)); time.sleep(0.05)
    wall = time.monotonic() - t0
    return {"tool": label, "exit": proc.returncode, "wall_s": round(wall, 3), "peak_rss_mib": round(peak / 1024, 1), "load1": float(load)}

if __name__ == "__main__":
    plan = json.load(open(sys.argv[1]))
    rounds = int(sys.argv[2])
    results = []
    with open(sys.argv[3], "a") as log:
        for i in range(rounds):
            order = plan[i % len(plan):] + plan[:i % len(plan)]  # rotate who goes first each round
            for t in order:
                r = run(t["tool"], t["cwd"], t["cmd"], log); r["round"] = i + 1
                print(json.dumps(r), flush=True); results.append(r)
    json.dump(results, open(sys.argv[4], "w"), indent=1)
