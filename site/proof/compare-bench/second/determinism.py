"""Hashes every decoded frame of each kept render (ffmpeg framemd5) and compares the runs of each tool."""
import glob, hashlib, json, os, re, subprocess, sys
K = "/tmp/cmp-bench2/out/keep/"
def frames_mp4(p):
    out = subprocess.run(["ffmpeg", "-v", "error", "-i", p, "-map", "0:v", "-f", "framemd5", "-"], capture_output=True, text=True).stdout
    return [l.split(",")[-1].strip() for l in out.splitlines() if l and not l.startswith("#")]
def frames_png(d):
    fs = sorted(glob.glob(d + "/*.png"), key=lambda f: int(re.findall(r"(\d+)", os.path.basename(f))[-1]))
    hs = []
    for f in fs:
        raw = subprocess.run(["ffmpeg", "-v", "error", "-i", f, "-f", "rawvideo", "-pix_fmt", "rgb24", "-"], capture_output=True).stdout
        hs.append(hashlib.md5(raw).hexdigest())
    return hs
res = {}
for name in ["nk10", "hf10", "rm10", "nkseq", "hfseq", "rmseq", "hfseqsw"]:
    runs = sorted(glob.glob(K + name + "-r*"))
    if not runs: continue
    hs = {os.path.basename(r): (frames_mp4(r) if r.endswith(".mp4") else frames_png(r)) for r in runs}
    ref = next(iter(hs.values()))
    diff = {k: sum(a != b for a, b in zip(ref, v)) + abs(len(ref) - len(v)) for k, v in hs.items()}
    res[name] = {"runs": list(hs), "frames": len(ref), "frames_differing_from_first_run": diff,
                 "identical": all(v == ref for v in hs.values()),
                 "file_bytes_identical": len({hashlib.sha256(open(r, "rb").read()).hexdigest() for r in runs}) == 1 if runs[0].endswith(".mp4") else None}
    print(name, json.dumps(res[name]), flush=True)
json.dump(res, open("/tmp/cmp-bench2/res/determinism.json", "w"), indent=1)
