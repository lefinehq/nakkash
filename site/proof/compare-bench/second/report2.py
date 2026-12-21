import json, statistics as st, sys
R = "/tmp/cmp-bench2/res/"
NAMES = {"nakkash": "nakkash", "hyperframes": "HyperFrames", "remotion": "Remotion", "hyperframes-sw": "HyperFrames --no-browser-gpu"}
def series(fn, title, key="wall_s", unit="s", fmt="{:.2f}", mem=None):
    d = json.load(open(R + fn)); q = d["quiet"]
    out = [title, f"  load at the start {q['load'][0]:.2f} {q['load'][1]:.2f} {q['load'][2]:.2f} (1, 5, 15 min); waited {q['waited_s']} s; busiest: " + "; ".join(q["top"][:3])]
    for t in NAMES:
        runs = [r for r in d["runs"] if r["tool"] == t and r["round"] > 1]
        if not runs: continue
        warm = [r for r in d["runs"] if r["tool"] == t and r["round"] == 1][0]
        bad = [r for r in runs if r["exit"] != 0]
        v = [r[key] for r in runs]
        line = f"  {NAMES[t]} median {fmt.format(st.median(v))} {unit} (min {fmt.format(min(v))}, max {fmt.format(max(v))}; runs " + ", ".join(fmt.format(x) for x in v) + f"; warm-up {fmt.format(warm[key])})"
        if mem:
            for k, lab in mem:
                mv = [r[k] for r in runs if r.get(k)]
                if mv: line += f"; {lab} median {st.median(mv):.0f} MiB (min {min(mv):.0f}, max {max(mv):.0f})"
        line += "; load " + ", ".join(f"{r['load1']:.1f}" for r in runs) + (f"; {len(bad)} FAILED" if bad else "")
        out.append(line)
    out.append(f"  load at the end {d['end_load'][0]:.2f}")
    return out
if __name__ == "__main__":
    for fn, title, kw in [("r10.json", "10 s 1080p", {"mem": [("fp_sum_mib", "summed footprint")]}),
                          ("rmem.json", "memory", {"mem": [("fp_dedup_mib", "footprint (shared once)"), ("fp_sum_mib", "summed footprint"), ("rss_sum_mib", "summed RSS")]}),
                          ("rstill.json", "still", {"fmt": "{:.3f}"}), ("r60.json", "60 s", {}), ("r4k.json", "4K", {}), ("rseq.json", "png seq", {})]:
        try: print("\n".join(series(fn, title, **kw)))
        except FileNotFoundError: pass
