#!/usr/bin/env python3
"""
Objective Pixel Integrity & Neutral Physics Telemetry for Nakkash MP4 outputs.

Zero arbitrary color bans, font bans, or rigid taste scores!
Hard pass/fail checks ONLY objective technical invariants:
  1. dead_frame_ratio == 0.000 (no blank/flat uniform frames)
  2. frame0_alive == true
  3. wcag_flash_max_1s <= 3 (monotonic sweeps collapsed into 1 event)

Reports neutral tempo, camera, light, and cohesion telemetry for human/director
interpretation alongside mandatory 2-FPS playback inspection.
"""
import argparse, json, subprocess, sys
from pathlib import Path
import numpy as np


def probe_video(path: Path):
    cmd = [
        "ffprobe", "-v", "error", "-select_streams", "v:0",
        "-show_entries", "stream=width,height,r_frame_rate",
        "-of", "json", str(path),
    ]
    st = json.loads(subprocess.check_output(cmd, text=True))["streams"][0]
    w, h = int(st["width"]), int(st["height"])
    num, den = st["r_frame_rate"].split("/")
    return w, h, float(num) / float(den)


def decode_frames(path: Path, target_w=320):
    w, h, fps = probe_video(path)
    scale_h = max(2, int(round(h * (target_w / w) / 2)) * 2)
    raw = subprocess.check_output([
        "ffmpeg", "-v", "error", "-i", str(path),
        "-vf", f"scale={target_w}:{scale_h}:flags=area",
        "-f", "rawvideo", "-pix_fmt", "rgb24", "-",
    ])
    n = len(raw) // (target_w * scale_h * 3)
    rgb = np.frombuffer(raw[: n * target_w * scale_h * 3], dtype=np.uint8).reshape(n, scale_h, target_w, 3)
    gray = (0.299 * rgb[..., 0] + 0.587 * rgb[..., 1] + 0.114 * rgb[..., 2]).astype(np.float32) / 255.0
    return rgb, gray, w, h, fps


def inspect_video(path: Path):
    rgb, gray, orig_w, orig_h, fps = decode_frames(path)
    n = len(gray)
    dur_s = round(n / fps, 2)

    # 1. Objective dead-frame check (uniform solid frame std < 0.008)
    stds = gray.reshape(n, -1).std(axis=1)
    dead_frames = int(np.sum(stds < 0.008))
    dead_ratio = round(dead_frames / max(1, n), 4)
    frame0_alive = bool(stds[0] >= 0.010)

    # 2. Objective WCAG flash check (collapse monotonic multi-frame wipes)
    lumas = gray.mean(axis=(1, 2))
    luma_events = []
    prev_f, prev_sign = -99, 0
    for i in range(n - 1):
        delta = float(lumas[i + 1] - lumas[i])
        if abs(delta) >= 0.10:
            sign = 1 if delta > 0 else -1
            if not (i + 1 - prev_f <= 2 and sign == prev_sign):
                luma_events.append(i + 1)
            prev_f, prev_sign = i + 1, sign
    win_1s = max(1, int(round(fps)))
    wcag_flash_max_1s = 0
    for idx in range(len(luma_events)):
        cnt = sum(1 for j in luma_events if luma_events[idx] <= j < luma_events[idx] + win_1s)
        wcag_flash_max_1s = max(wcag_flash_max_1s, cnt)

    # 3. Neutral motion & tempo telemetry
    abs_diff = np.abs(np.diff(gray, axis=0))
    mad_seq = abs_diff.mean(axis=(1, 2))
    p985_seq = np.percentile(abs_diff.reshape(n - 1, -1), 98.5, axis=1)
    p50_seq = np.percentile(abs_diff.reshape(n - 1, -1), 50.0, axis=1)

    med_mad = float(np.median(mad_seq)) if len(mad_seq) else 0.0
    cut_thr = max(0.085, med_mad * 4.5)
    raw_cuts = [i + 1 for i, d in enumerate(mad_seq) if d >= cut_thr]
    cuts = []
    for c in raw_cuts:
        if not cuts or (c - cuts[-1]) >= max(4, int(round(fps * 0.20))):
            cuts.append(c)

    bounds = [0] + cuts + [n]
    shot_durs = [round((bounds[i + 1] - bounds[i]) / fps, 2) for i in range(len(bounds) - 1) if (bounds[i + 1] - bounds[i]) >= 4]
    cuts_per_min = round(len(cuts) * 60.0 / max(dur_s, 1.0), 1)
    shot_dur_med = round(float(np.median(shot_durs)), 2) if shot_durs else dur_s
    first_cut_s = round(cuts[0] / fps, 2) if cuts else dur_s

    first_motion_f = next((i for i, v in enumerate(p985_seq) if v >= 0.018), n - 1)
    first_motion_s = round(first_motion_f / fps, 3)

    # Static 0.5s windows (informative only — calm holds can be intentional!)
    win_half = max(2, int(round(fps * 0.5)))
    static_wins = sum(1 for i in range(max(1, len(p985_seq) - win_half + 1)) if float(np.max(p985_seq[i : i + win_half])) < 0.015)
    static_05s_pct = round(100.0 * static_wins / max(1, len(p985_seq) - win_half + 1), 1)
    continuous_cam_pct = round(100.0 * float(np.mean(p50_seq >= 0.005)), 1) if len(p50_seq) else 0.0

    # Color/shading richness entropy + cross-shot palette stability (RGB 3D hist correlation)
    entropies = []
    for i in range(0, n, max(1, int(fps // 4))):
        q = (rgb[i] // 16).astype(np.int32)
        codes = q[:, :, 0] * 256 + q[:, :, 1] * 16 + q[:, :, 2]
        _, cnts = np.unique(codes, return_counts=True)
        p = cnts / cnts.sum()
        entropies.append(float(-np.sum(p * np.log2(p + 1e-12))))
    color_entropy_med = round(float(np.median(entropies)), 2) if entropies else 0.0

    def rgb_hist(frame):
        q = (frame // 32).astype(np.int32)
        idx = q[:, :, 0] * 64 + q[:, :, 1] * 8 + q[:, :, 2]
        h = np.bincount(idx.ravel(), minlength=512).astype(np.float32)
        return h / max(float(h.sum()), 1.0)

    shot_hists = [rgb_hist(rgb[(bounds[i] + bounds[i + 1]) // 2]) for i in range(len(bounds) - 1) if (bounds[i + 1] - bounds[i]) >= 4]
    if len(shot_hists) >= 2:
        corrs = [float(np.corrcoef(shot_hists[i], shot_hists[i + 1])[0, 1]) for i in range(len(shot_hists) - 1)]
        palette_stability = round(float(np.nanmedian(corrs)), 3)
    else:
        palette_stability = 1.0

    # Hard objective gate (NO arbitrary taste flags!)
    blockers = []
    if dead_frames > 0:
        blockers.append(f"dead_frames={dead_frames}")
    if not frame0_alive:
        blockers.append("frame0_blank")
    if wcag_flash_max_1s > 3:
        blockers.append(f"wcag_flash_unsafe={wcag_flash_max_1s}/s")

    return {
        "file": path.name,
        "res": f"{orig_w}x{orig_h}@{round(fps, 2)}fps",
        "dur_s": dur_s,
        "pass_integrity": len(blockers) == 0,
        "blockers": blockers,
        "frame0_alive": frame0_alive,
        "dead_frames": dead_frames,
        "dead_frame_ratio": dead_ratio,
        "wcag_flash_max_1s": wcag_flash_max_1s,
        "telemetry": {
            "first_motion_s": first_motion_s,
            "first_cut_s": first_cut_s,
            "cuts": len(cuts),
            "cuts_per_min": cuts_per_min,
            "shot_dur_med_s": shot_dur_med,
            "shot_durs_s": shot_durs,
            "static_05s_pct": static_05s_pct,
            "continuous_cam_pct": continuous_cam_pct,
            "color_entropy_med": color_entropy_med,
            "palette_stability": palette_stability,
        },
    }


if __name__ == "__main__":
    ap = argparse.ArgumentParser()
    ap.add_argument("videos", nargs="+")
    ap.add_argument("--json", action="store_true")
    args = ap.parse_args()
    out = [inspect_video(Path(v)) for v in args.videos]
    if args.json:
        print(json.dumps(out, indent=2))
    else:
        for r in out:
            t = r["telemetry"]
            status = "PASS" if r["pass_integrity"] else f"FAIL({','.join(r['blockers'])})"
            print(
                f"{r['file']:26s} | {status:10s} | dead={r['dead_frames']} | flash={r['wcag_flash_max_1s']}/s "
                f"| fm={t['first_motion_s']:.2f}s | cuts={t['cuts']} ({t['cuts_per_min']}/m, med={t['shot_dur_med_s']}s) "
                f"| static0.5s={t['static_05s_pct']}% | cam={t['continuous_cam_pct']}% | ent={t['color_entropy_med']}"
            )
    sys.exit(0 if all(r["pass_integrity"] for r in out) else 1)
