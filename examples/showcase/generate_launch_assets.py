#!/usr/bin/env python3
"""Data-driven generator for Wave 4 launch showcase scenes.

Generates:
  - examples/showcase/launch-film-4k.json
  - examples/showcase/comparison-race-4k.json
  - examples/showcase/comparison-split-vertical.json

Uses Python 3.9+ standard library only. Benchmark figures default to the
verified 2026-12-17 Wave 3 comparison runs (`f2646c077b`) and can be
refreshed directly from `bench/compare/run.py` `results.json` outputs via
`--mac-results` and `--linux-results`.
"""

from __future__ import annotations

import argparse
import copy
import json
import math
import pathlib
import re
import sys
import tempfile
import unittest
from typing import Any, Dict, List, Optional, Tuple


FPS = 30
RACE_START_FRAME = 24

# Exact emblem paths scaled cleanly from the repository precision mark
# (original unit bounds roughly [-75..75, -62..62]).
EMBLEM_TOP_UNIT = [
    (48.14, -61.26),
    (-39.37, -48.14),
    (-74.40, 17.52),
    (-52.51, 39.37),
    (-26.26, 13.11),
    (-26.26, -21.89),
    (8.74, -21.89),
]
EMBLEM_BOT_UNIT = [
    (74.40, -61.26),
    (61.26, 26.26),
    (-4.37, 61.26),
    (-26.26, 39.37),
    (0.00, 13.11),
    (35.00, 13.11),
    (35.00, -21.89),
]


def scale_svg_path(points: List[Tuple[float, float]], scale: float) -> str:
    """Return a closed SVG path string scaled around the origin."""
    parts = [f"M{points[0][0] * scale:.2f},{points[0][1] * scale:.2f}"]
    for x, y in points[1:]:
        parts.append(f"L{x * scale:.2f},{y * scale:.2f}")
    parts.append("Z")
    return " ".join(parts)


# Verified Wave 3 snapshot (`f2646c077b`, 2026-12-17) extracted from
# bench/mac-20261217-wave3/results.json and bench/colab-20261217-wave3/results.json.
DEFAULT_RESULTS_SNAPSHOT: Dict[str, Any] = {
    "mac": {
        "environment": {
            "date_utc": "2026-12-17T20:09:18Z",
            "os_name": "macOS 26.3",
            "cpu": "Apple M4 Max",
            "versions": {
                "nakkash": {"commit": "f2646c077bda58bcdbfe8f16189eea60766188ed"},
                "hyperframes": {"hyperframes": "0.10.46"},
                "remotion": {"remotion": "4.0.550"},
            },
        },
        "tokens": {
            "encoding": "o200k_base",
            "briefs": {
                "01-title-card": {
                    "nakkash": {"tokens": 299},
                    "hyperframes": {"tokens": 775},
                    "remotion": {"tokens": 471},
                },
                "06-product-promo": {
                    "nakkash": {"tokens": 710},
                    "hyperframes": {"tokens": 1291},
                    "remotion": {"tokens": 970},
                },
            },
            "shared": {
                "nakkash": {"tokens": 0},
                "hyperframes": {"tokens": 0},
                "remotion": {"tokens": 756},
            },
        },
        "summary": {
            "nakkash": {
                "01-title-card": {
                    "cold": {"wall_s": {"median": 0.465}, "peak_rss_mib": {"median": 317.3}, "codec": "h264", "thumb_diff_vs_nakkash": {"median": 0.0}},
                    "warm": {"wall_s": {"median": 0.463}, "peak_rss_mib": {"median": 328.0}, "codec": "h264", "thumb_diff_vs_nakkash": {"median": 0.0}},
                },
                "02-kinetic-type": {"cold": {"wall_s": {"median": 0.520}}, "warm": {"wall_s": {"median": 0.530}}},
                "03-lower-third": {"cold": {"wall_s": {"median": 0.460}}, "warm": {"wall_s": {"median": 0.460}}},
                "04-chart-build": {"cold": {"wall_s": {"median": 0.520}}, "warm": {"wall_s": {"median": 0.530}}},
                "05-logo-sting": {"cold": {"wall_s": {"median": 0.398}}, "warm": {"wall_s": {"median": 0.400}}},
                "06-product-promo": {
                    "cold": {"wall_s": {"median": 0.779}, "peak_rss_mib": {"median": 359.0}, "codec": "h264", "thumb_diff_vs_nakkash": {"median": 0.0}},
                    "warm": {"wall_s": {"median": 0.778}, "peak_rss_mib": {"median": 365.0}, "codec": "h264", "thumb_diff_vs_nakkash": {"median": 0.0}},
                },
            },
            "hyperframes": {
                "01-title-card": {
                    "cold": {"wall_s": {"median": 2.770}, "peak_rss_mib": {"median": 2842.0}, "codec": "h264", "thumb_diff_vs_nakkash": {"median": 1.2}},
                    "warm": {"wall_s": {"median": 2.680}, "peak_rss_mib": {"median": 2820.0}, "codec": "h264", "thumb_diff_vs_nakkash": {"median": 1.2}},
                },
                "02-kinetic-type": {"cold": {"wall_s": {"median": 2.990}}},
                "03-lower-third": {"cold": {"wall_s": {"median": 2.700}}},
                "04-chart-build": {"cold": {"wall_s": {"median": 3.000}}},
                "05-logo-sting": {"cold": {"wall_s": {"median": 2.560}}},
                "06-product-promo": {
                    "cold": {"wall_s": {"median": 3.760}, "peak_rss_mib": {"median": 4102.0}, "codec": "h264", "thumb_diff_vs_nakkash": {"median": 1.1}},
                    "warm": {"wall_s": {"median": 3.670}, "peak_rss_mib": {"median": 4000.0}, "codec": "h264", "thumb_diff_vs_nakkash": {"median": 1.1}},
                },
            },
            "remotion": {
                "01-title-card": {
                    "cold": {"wall_s": {"median": 5.590}, "peak_rss_mib": {"median": 3603.0}, "codec": "h264", "thumb_diff_vs_nakkash": {"median": 3.4}},
                    "warm": {"wall_s": {"median": 2.740}, "peak_rss_mib": {"median": 3182.0}, "codec": "h264", "thumb_diff_vs_nakkash": {"median": 3.4}},
                },
                "02-kinetic-type": {"cold": {"wall_s": {"median": 5.750}}},
                "03-lower-third": {"cold": {"wall_s": {"median": 5.640}}},
                "04-chart-build": {"cold": {"wall_s": {"median": 5.860}}},
                "05-logo-sting": {"cold": {"wall_s": {"median": 5.390}}},
                "06-product-promo": {
                    "cold": {"wall_s": {"median": 6.710}, "peak_rss_mib": {"median": 3790.0}, "codec": "h264", "thumb_diff_vs_nakkash": {"median": 3.1}},
                    "warm": {"wall_s": {"median": 3.660}, "peak_rss_mib": {"median": 3381.0}, "codec": "h264", "thumb_diff_vs_nakkash": {"median": 3.1}},
                },
            },
        },
    },
    "linux": {
        "environment": {
            "date_utc": "2026-12-17T19:46:56Z",
            "os_name": "Ubuntu 24.04.5 LTS",
            "cpu": "Intel(R) Xeon(R) CPU @ 2.20GHz",
            "versions": {
                "nakkash": {"commit": "f2646c077bda58bcdbfe8f16189eea60766188ed"},
                "hyperframes": {"hyperframes": "0.10.46"},
                "remotion": {"remotion": "4.0.550"},
            },
        },
        "tokens": {
            "encoding": "o200k_base",
            "briefs": {
                "01-title-card": {
                    "nakkash": {"tokens": 299},
                    "hyperframes": {"tokens": 775},
                    "remotion": {"tokens": 471},
                },
                "06-product-promo": {
                    "nakkash": {"tokens": 710},
                    "hyperframes": {"tokens": 1291},
                    "remotion": {"tokens": 970},
                },
            },
            "shared": {
                "nakkash": {"tokens": 0},
                "hyperframes": {"tokens": 0},
                "remotion": {"tokens": 756},
            },
        },
        "summary": {
            "nakkash": {
                "01-title-card": {
                    "cold": {"wall_s": {"median": 2.491}, "peak_rss_mib": {"median": 321.8}, "codec": "h264", "thumb_diff_vs_nakkash": {"median": 0.0}},
                    "warm": {"wall_s": {"median": 2.850}, "peak_rss_mib": {"median": 323.0}, "codec": "h264", "thumb_diff_vs_nakkash": {"median": 0.0}},
                },
                "02-kinetic-type": {"cold": {"wall_s": {"median": 3.030}}},
                "03-lower-third": {"cold": {"wall_s": {"median": 2.380}}},
                "04-chart-build": {"cold": {"wall_s": {"median": 2.990}}},
                "05-logo-sting": {"cold": {"wall_s": {"median": 2.030}}},
                "06-product-promo": {
                    "cold": {"wall_s": {"median": 6.080}, "peak_rss_mib": {"median": 355.0}, "codec": "h264", "thumb_diff_vs_nakkash": {"median": 0.0}},
                    "warm": {"wall_s": {"median": 6.520}, "peak_rss_mib": {"median": 348.0}, "codec": "h264", "thumb_diff_vs_nakkash": {"median": 0.0}},
                },
            },
            "hyperframes": {
                "01-title-card": {
                    "cold": {"wall_s": {"median": 7.080}, "peak_rss_mib": {"median": 3022.0}, "codec": "h264", "thumb_diff_vs_nakkash": {"median": 1.2}},
                    "warm": {"wall_s": {"median": 7.290}, "peak_rss_mib": {"median": 3030.0}, "codec": "h264", "thumb_diff_vs_nakkash": {"median": 1.2}},
                },
                "02-kinetic-type": {"cold": {"wall_s": {"median": 7.360}}},
                "03-lower-third": {"cold": {"wall_s": {"median": 7.060}}},
                "04-chart-build": {"cold": {"wall_s": {"median": 7.330}}},
                "05-logo-sting": {"cold": {"wall_s": {"median": 6.740}}},
                "06-product-promo": {
                    "cold": {"wall_s": {"median": 11.040}, "peak_rss_mib": {"median": 4178.0}, "codec": "h264", "thumb_diff_vs_nakkash": {"median": 1.7}},
                    "warm": {"wall_s": {"median": 11.300}, "peak_rss_mib": {"median": 4185.0}, "codec": "h264", "thumb_diff_vs_nakkash": {"median": 1.7}},
                },
            },
            "remotion": {
                "01-title-card": {
                    "cold": {"wall_s": {"median": 21.730}, "peak_rss_mib": {"median": 3544.0}, "codec": "h264", "thumb_diff_vs_nakkash": {"median": 1.2}},
                    "warm": {"wall_s": {"median": 9.030}, "peak_rss_mib": {"median": 2976.0}, "codec": "h264", "thumb_diff_vs_nakkash": {"median": 1.2}},
                },
                "02-kinetic-type": {"cold": {"wall_s": {"median": 21.450}}},
                "03-lower-third": {"cold": {"wall_s": {"median": 20.680}}},
                "04-chart-build": {"cold": {"wall_s": {"median": 21.460}}},
                "05-logo-sting": {"cold": {"wall_s": {"median": 20.020}}},
                "06-product-promo": {
                    "cold": {"wall_s": {"median": 25.340}, "peak_rss_mib": {"median": 3755.0}, "codec": "h264", "thumb_diff_vs_nakkash": {"median": 1.6}},
                    "warm": {"wall_s": {"median": 13.370}, "peak_rss_mib": {"median": 3102.0}, "codec": "h264", "thumb_diff_vs_nakkash": {"median": 1.6}},
                },
            },
        },
    },
}


def load_results_pair(
    mac_path: Optional[pathlib.Path],
    linux_path: Optional[pathlib.Path],
) -> Tuple[Dict[str, Any], Dict[str, Any]]:
    """Load macOS and Linux comparison results from disk or embedded snapshot."""
    mac = (
        json.loads(mac_path.read_text(encoding="utf-8"))
        if mac_path is not None
        else copy.deepcopy(DEFAULT_RESULTS_SNAPSHOT["mac"])
    )
    linux = (
        json.loads(linux_path.read_text(encoding="utf-8"))
        if linux_path is not None
        else copy.deepcopy(DEFAULT_RESULTS_SNAPSHOT["linux"])
    )
    return mac, linux


def extract_metrics(mac: Dict[str, Any], linux: Dict[str, Any]) -> Dict[str, Any]:
    """Extract normalized comparison metrics for scene generation."""
    def tool_brief(doc: Dict[str, Any], tool: str, brief: str) -> Dict[str, Any]:
        cold = doc["summary"][tool][brief]["cold"]
        warm = doc["summary"][tool][brief]["warm"]
        tok = doc["tokens"]["briefs"][brief][tool]["tokens"]
        shared = doc["tokens"]["shared"][tool]["tokens"]
        cold_s = float(cold["wall_s"]["median"])
        warm_s = float(warm["wall_s"]["median"])
        rss_mib = float(cold["peak_rss_mib"]["median"])
        warm_rss_mib = float(warm["peak_rss_mib"]["median"])
        diff = float(warm["thumb_diff_vs_nakkash"]["median"])
        return {
            "cold_s": cold_s,
            "warm_s": warm_s,
            "rss_mib": rss_mib,
            "warm_rss_mib": warm_rss_mib,
            "codec": str(cold.get("codec", "h264")),
            "diff": diff,
            "tokens": int(tok),
            "shared_tokens": int(shared),
            "total_tokens": int(tok) + int(shared),
        }

    def cold_range(doc: Dict[str, Any], tool: str) -> Tuple[float, float]:
        vals = [
            float(modes["cold"]["wall_s"]["median"])
            for modes in doc["summary"][tool].values()
            if "cold" in modes
        ]
        return min(vals), max(vals)

    def thumb_range(doc: Dict[str, Any]) -> Tuple[float, float]:
        vals: List[float] = []
        for tool in ("hyperframes", "remotion"):
            for modes in doc["summary"][tool].values():
                for mode in ("warm",):
                    if mode in modes and "thumb_diff_vs_nakkash" in modes[mode]:
                        vals.append(float(modes[mode]["thumb_diff_vs_nakkash"]["median"]))
        return (min(vals), max(vals)) if vals else (0.0, 0.0)

    mac_env = mac["environment"]
    linux_env = linux["environment"]
    mac_ver = mac_env["versions"]
    mac_date = str(mac_env.get("date_utc", "2026-12-17"))[:10]

    out: Dict[str, Any] = {
        "date": mac_date,
        "versions": {
            "nakkash": str(mac_ver["nakkash"]["commit"])[:10],
            "hyperframes": str(mac_ver["hyperframes"]["hyperframes"]),
            "remotion": str(mac_ver["remotion"]["remotion"]),
        },
        "mac_cpu": str(mac_env.get("cpu", "Apple M4 Max")),
        "mac_os": str(mac_env.get("os_name", "macOS 26.3")),
        "linux_os": str(linux_env.get("os_name", "Ubuntu 24.04.5 LTS")).split(" ")[0]
        + " "
        + str(linux_env.get("os_name", "Ubuntu 24.04.5 LTS")).split(" ")[1]
        if len(str(linux_env.get("os_name", "")).split(" ")) >= 2
        else "Ubuntu 24.04",
        "mac": {},
        "linux": {},
        "ranges": {
            "mac": {t: cold_range(mac, t) for t in ("nakkash", "hyperframes", "remotion")},
            "linux": {t: cold_range(linux, t) for t in ("nakkash", "hyperframes", "remotion")},
            "mac_diff": thumb_range(mac),
        },
    }
    for brief in ("01-title-card", "06-product-promo"):
        out["mac"][brief] = {t: tool_brief(mac, t, brief) for t in ("nakkash", "hyperframes", "remotion")}
        out["linux"][brief] = {t: tool_brief(linux, t, brief) for t in ("nakkash", "hyperframes", "remotion")}
    return out


def fmt_int(n: float) -> str:
    return f"{round(n):,}"


def fmt_speedup(other: float, base: float) -> str:
    return f"{other / base:.1f}x"


def styled_lines(
    items: List[Tuple[str, Optional[Dict[str, Any]]]]
) -> Tuple[str, List[Dict[str, Any]]]:
    """Join lines and build exact non-overlapping `[start, end]` `runs` entries."""
    text = "\n".join(line for line, _ in items)
    runs: List[Dict[str, Any]] = []
    pos = 0
    for idx, (line, style) in enumerate(items):
        end = pos + len(line)
        if style is not None:
            run = dict(style)
            run["range"] = [pos, end]
            runs.append(run)
        pos = end + (1 if idx < len(items) - 1 else 0)
    return text, runs


def build_title_card_comp() -> Dict[str, Any]:
    """Build the canonical 01-title-card composition (1920x1080, 5s) without fade-out.

    Matches `bench/compare/nakkash/01-title-card.json` visually so each
    viewport reveals identical finished output on completion.
    """
    return {
        "size": "1920x1080",
        "dur": "8s",
        "layers": [
            {"id": "paper", "rect": "1920x1080", "fill": "#F4F1EA", "at": "center center"},
            {
                "id": "card",
                "rect": "1240x600 r40",
                "fill": "#1D3557",
                "at": "center center",
                "in": "grow 18f out-cubic",
            },
            {
                "id": "title",
                "text": "The Quiet Season",
                "font": "Inter Variable 120 800",
                "fill": "#FFFFFF",
                "at": "center 500",
                "span": "9f-8s",
                "offset": "9f",
                "in": "fade-up 60px 18f out-cubic",
            },
            {
                "id": "rule",
                "rect": "240x8 r4",
                "fill": "#E9C46A",
                "at": "center 600",
                "anim": {"scale-x": "0 -> 1 @15f-27f out-cubic"},
            },
            {
                "id": "subtitle",
                "text": "A film in four chapters",
                "font": "Inter Variable 48 500",
                "fill": "#D8E2EC",
                "at": "center 680",
                "span": "16f-8s",
                "offset": "16f",
                "in": "fade 12f out-cubic",
            },
        ],
    }


def make_trim_bar(
    layer_id: str,
    x0: float,
    x1: float,
    y: float,
    width: float,
    color: str,
    start_f: int,
    end_f: int,
    curve: str = "linear",
    bg_color: Optional[str] = None,
    span: Optional[str] = None,
) -> List[Dict[str, Any]]:
    """Create a horizontal trim progress bar (with optional track behind it)."""
    layers: List[Dict[str, Any]] = []
    if bg_color is not None:
        track: Dict[str, Any] = {
            "id": f"{layer_id}-track",
            "anchor": [0, 0],
            "position": [0, 0],
            "shapes": [
                {"path": f"M{x0:.1f},{y:.1f} L{x1:.1f},{y:.1f}"},
                {"stroke": bg_color, "width": width, "cap": "round"},
            ],
        }
        if span:
            track["span"] = span
        layers.append(track)

    end_anim: Any = f"0 -> 1 @{start_f}f-{end_f}f" if curve == "linear" else f"0 -> 1 @{start_f}f-{end_f}f {curve}"
    bar: Dict[str, Any] = {
        "id": layer_id,
        "anchor": [0, 0],
        "position": [0, 0],
        "shapes": [
            {"path": f"M{x0:.1f},{y:.1f} L{x1:.1f},{y:.1f}"},
            {"stroke": color, "width": width, "cap": "round"},
            {"trim": 0, "start": 0, "anim": {"end": end_anim}},
        ],
    }
    if span:
        bar["span"] = span
    layers.append(bar)
    return layers


def build_launch_film_4k(metrics: Dict[str, Any]) -> Dict[str, Any]:
    """Build 4K launch film (`examples/showcase/launch-film-4k.json`).

    Strictly zero third-party product names (D18) and zero home-directory paths.
    """
    m01 = metrics["mac"]["01-title-card"]["nakkash"]
    cold_s = f"{m01['cold_s']:.2f} s"
    rss_str = f"{fmt_int(m01['rss_mib'])} MiB"
    tok_str = f"{m01['tokens']}"

    # Sub-comp: workflow pipeline card (1440x272)
    stage_card_comp = {
        "size": "1440x272",
        "dur": "132f",
        "slots": {
            "step": {"text": "01  WRITE"},
            "detail": {"text": "Compact JSON scene syntax"},
            "badge": {"text": "SCENE AST"},
            "tone": {"color": "#3B82F6"},
        },
        "layers": [
            {
                "id": "card",
                "at": "720 136",
                "shapes": [
                    {"rect": [1436, 268], "round": 32},
                    {"stroke": "#2A3045", "width": 3},
                    {"fill": "#12131A"},
                ],
            },
            {
                "id": "accent",
                "at": "36 136",
                "shapes": [{"rect": [10, 180], "round": 5}, {"fill": "$tone"}],
            },
            {
                "id": "step",
                "text": "$step",
                "font": "Inter Variable 46 800",
                "fill": "#FFFFFF",
                "anchor": [0, 0],
                "position": [84, 118],
                "style": {"tracking": 80},
            },
            {
                "id": "detail",
                "text": "$detail",
                "font": "Inter Variable 40 400",
                "fill": "#A1A1AA",
                "anchor": [0, 0],
                "position": [84, 196],
            },
            {
                "id": "badge-bg",
                "at": "1200 136",
                "shapes": [
                    {"rect": [340, 74], "round": 37},
                    {"stroke": "$tone", "width": 2},
                    {"fill": "#0D111C"},
                ],
            },
            {
                "id": "badge",
                "text": "$badge",
                "font": "Inter Variable 30 700",
                "fill": "$tone",
                "at": "1200 136",
                "style": {"align": "center", "tracking": 80},
            },
        ],
    }

    # Sub-comp: variant format frame (reused for 16:9, 1:1, 9:16 with overrides)
    def build_variant_comp(w: int, h: int, badge_label: str, accent: str) -> Dict[str, Any]:
        cx, cy = w / 2.0, h / 2.0
        pad = round(min(w, h) * 0.12)
        inner_w = w - 2 * pad
        return {
            "size": f"{w}x{h}",
            "dur": "120f",
            "layers": [
                {
                    "id": "frame",
                    "at": f"{cx:.0f} {cy:.0f}",
                    "shapes": [
                        {"rect": [w - 4, h - 4], "round": 28},
                        {"stroke": accent, "width": 4},
                        {"fill": "#12131A"},
                    ],
                },
                {
                    "id": "top-tag",
                    "text": badge_label,
                    "font": "Inter Variable 30 700",
                    "fill": accent,
                    "anchor": [0, 0],
                    "position": [pad, pad + 32],
                    "style": {"tracking": 80},
                },
                {
                    "id": "hero-block",
                    "at": f"{cx:.0f} {cy - h * 0.03:.0f}",
                    "shapes": [
                        {"rect": [inner_w, round(h * 0.24)], "round": 16},
                        {"fill": "#1D2234"},
                    ],
                },
                {
                    "id": "cta-pill",
                    "at": f"{pad + min(inner_w, 180) / 2:.0f} {h - pad - 34:.0f}",
                    "shapes": [
                        {"rect": [min(inner_w, 180), 42], "round": 21},
                        {"fill": accent},
                    ],
                },
            ],
        }

    # Sub-comp: horizontal/vertical 2-bar cross or single paths only (`M` once per path)
    # Act 1: Hook (0f-114f)
    hook_comp = {
        "size": "3840x2160",
        "dur": "114f",
        "layers": [
            {
                "id": "draft-grid",
                "at": "600 420",
                "opacity": 0.45,
                "shapes": [
                    {
                        "group": [
                            {"rect": [32, 2]},
                            {"rect": [2, 32]},
                            {"fill": "#2A3048"},
                        ]
                    },
                    {"repeater": 7, "position": [440, 0]},
                    {"repeater": 4, "position": [0, 440]},
                ],
            },
            {
                "id": "dial",
                "at": "1920 1080",
                "shapes": [
                    {
                        "group": [
                            {"ellipse": [1180, 1180]},
                            {"stroke": "#202740", "width": 4},
                            {"trim": 0, "anim": {"end": "0 -> 1 @0f-34f cubic(.16,1,.3,1)"}},
                        ]
                    },
                    {
                        "group": [
                            {
                                "group": [
                                    {"rect": [6, 26], "round": 3, "position": [0, -640]},
                                    {"fill": "#3B82F6"},
                                ]
                            },
                            {
                                "repeater": 24,
                                "position": [0, 0],
                                "anchor": [0, 0],
                                "rotate": 15,
                                "start-opacity": 0.75,
                                "end-opacity": 0.20,
                            },
                        ],
                        "anim": {"rotate": "0 -> 18 @0f-114f in-out-sine"},
                    },
                ],
            },
            {
                "id": "kicker",
                "text": "PROGRAMMABLE MOTION ENGINE",
                "inherits": "kicker-type",
                "at": "center 690",
                "style": {"align": "center", "tracking": 220},
                "offset": "-6f",
                "in": "fade 10f out-cubic",
            },
            {
                "id": "headline",
                "text": "Motion as data.",
                "font": "Inter Variable 240 800",
                "fill": "#FFFFFF",
                "at": "center 980",
                "style": {"align": "center", "tracking": -25},
                "offset": "-6f",
                "in": "rise 90px 16f cubic(.16,1,.3,1)",
            },
            {
                "id": "rule",
                "anchor": [0, 0],
                "position": [1680, 1125],
                "shapes": [
                    {"path": "M0,0 L480,0"},
                    {"stroke": "#3B82F6", "width": 8, "cap": "round"},
                    {"trim": 0, "anim": {"end": "0 -> 1 @10f-30f cubic(.16,1,.3,1)"}},
                ],
            },
            {
                "id": "subline",
                "text": "One scene file. Native 4K.",
                "font": "Inter Variable 88 500",
                "fill": "#D4D4DC",
                "at": "center 1265",
                "style": {"align": "center"},
                "span": "18f-114f",
                "offset": "18f",
                "in": "fade-up 40px 12f cubic(.16,1,.3,1)",
            },
        ],
    }

    # Act 2: Workflow (102f-228f -> local 0f-126f)
    workflow_comp = {
        "size": "3840x2160",
        "dur": "126f",
        "layers": [
            {
                "id": "wf-kicker",
                "text": "CLOSED AGENT LOOP",
                "inherits": "kicker-type",
                "anchor": [0, 0],
                "position": [280, 260],
                "offset": "12f",
                "in": "fade 10f out-cubic",
            },
            {
                "id": "wf-title",
                "text": "Write. Check. Render.",
                "font": "Inter Variable 120 800",
                "fill": "#FFFFFF",
                "anchor": [0, 0],
                "position": [280, 410],
                "style": {"tracking": -20},
                "offset": "12f",
                "in": "fade-up 40px 14f cubic(.16,1,.3,1)",
            },
            {
                "id": "code-panel",
                "at": "1060 1210",
                "shapes": [
                    {"rect": [1560, 1220], "round": 36},
                    {"stroke": "#2A3045", "width": 3},
                    {"fill": "#12131A"},
                ],
                "finish": [
                    {"shadow": 24, "direction": 180, "size": 56, "color": "#000000", "opacity": 0.45, "mode": "normal"}
                ],
            },
            {
                "id": "code-file",
                "text": "launch.json",
                "font": "Inter Variable 36 600",
                "fill": "#A1A1AA",
                "anchor": [0, 0],
                "position": [360, 690],
                "offset": "14f",
                "in": "fade 10f out-cubic",
            },
            {
                "id": "code-l1",
                "text": "{\"nakkash\": 1, \"size\": \"3840x2160\",",
                "font": "Inter Variable 52 500",
                "fill": "#60A5FA",
                "anchor": [0, 0],
                "position": [360, 845],
                "offset": "14f",
                "in": "fade-up 20px 10f out-cubic",
            },
            {
                "id": "code-l2",
                "text": " \"fps\": 30, \"bg\": \"#08080A\",",
                "font": "Inter Variable 52 500",
                "fill": "#D4D4DC",
                "anchor": [0, 0],
                "position": [360, 965],
                "offset": "16f",
                "in": "fade-up 20px 10f out-cubic",
            },
            {
                "id": "code-l3",
                "text": " \"layers\": [{\"id\": \"mark\", \"3d\": true,",
                "font": "Inter Variable 52 500",
                "fill": "#FFFFFF",
                "anchor": [0, 0],
                "position": [360, 1085],
                "offset": "18f",
                "in": "fade-up 20px 10f out-cubic",
            },
            {
                "id": "code-l4",
                "text": "   \"extrude\": 54, \"bevel\": 8,",
                "font": "Inter Variable 52 500",
                "fill": "#34D399",
                "anchor": [0, 0],
                "position": [360, 1205],
                "offset": "20f",
                "in": "fade-up 20px 10f out-cubic",
            },
            {
                "id": "code-l5",
                "text": "   \"mblur\": true}]}",
                "font": "Inter Variable 52 500",
                "fill": "#FBBF24",
                "anchor": [0, 0],
                "position": [360, 1325],
                "offset": "22f",
                "in": "fade-up 20px 10f out-cubic",
            },
            {
                "id": "code-ok",
                "text": "check -> OK (0 errors, 0 vision)",
                "font": "Inter Variable 38 700",
                "fill": "#34D399",
                "anchor": [0, 0],
                "position": [360, 1695],
                "span": "28f-126f",
                "offset": "28f",
                "in": "fade-up 18px 10f out-cubic",
            },
            {
                "id": "pipe-lines",
                "anchor": [0, 0],
                "position": [0, 0],
                "shapes": [
                    {
                        "group": [
                            {"path": "M2740,872 L2740,944"},
                            {"stroke": "#3B82F6", "width": 6, "cap": "round"},
                            {"trim": 0, "anim": {"end": "0 -> 1 @20f-36f cubic(.16,1,.3,1)"}},
                        ]
                    },
                    {
                        "group": [
                            {"path": "M2740,1216 L2740,1288"},
                            {"stroke": "#3B82F6", "width": 6, "cap": "round"},
                            {"trim": 0, "anim": {"end": "0 -> 1 @28f-44f cubic(.16,1,.3,1)"}},
                        ]
                    },
                ],
            },
            {
                "id": "stage-1",
                "comp": "stage_card",
                "at": "2740 736",
                "offset": "16f",
                "in": "fade-up 36px 12f cubic(.16,1,.3,1)",
                "overrides": {
                    "$step": "01  WRITE",
                    "$detail": "Compact JSON scene description",
                    "$badge": "SCENE DATA",
                    "$tone": "#60A5FA",
                },
            },
            {
                "id": "stage-2",
                "comp": "stage_card",
                "at": "2740 1080",
                "offset": "22f",
                "in": "fade-up 36px 12f cubic(.16,1,.3,1)",
                "overrides": {
                    "$step": "02  CHECK",
                    "$detail": "Bounds, contrast & flash gates",
                    "$badge": "OK · PASS",
                    "$tone": "#34D399",
                },
            },
            {
                "id": "stage-3",
                "comp": "stage_card",
                "at": "2740 1424",
                "offset": "28f",
                "in": "fade-up 36px 12f cubic(.16,1,.3,1)",
                "overrides": {
                    "$step": "03  RENDER",
                    "$detail": "Native frame pipeline & H.264",
                    "$badge": "NATIVE 4K",
                    "$tone": "#FBBF24",
                },
            },
        ],
    }

    eng_f1_txt, eng_f1_runs = styled_lines([
        ("3D EXTRUDED SOLIDS", None),
        ("Raycast bevels, side walls & lit spheres", {"font": "Inter Variable 38 400", "fill": "#A1A1AA"}),
    ])
    eng_f2_txt, eng_f2_runs = styled_lines([
        ("FLOAT COMPOSITING", None),
        ("Linear blend pipeline & true motion blur", {"font": "Inter Variable 38 400", "fill": "#A1A1AA"}),
    ])
    eng_f3_txt, eng_f3_runs = styled_lines([
        ("GPU + CPU PARITY", None),
        ("Hardware shaders matched within 1/255", {"font": "Inter Variable 38 400", "fill": "#A1A1AA"}),
    ])
    engine_comp = {
        "size": "3840x2160",
        "dur": "132f",
        "layers": [
            {
                "id": "cam",
                "camera": True,
                "position": [1920, 1080],
                "z": -2680,
                "zoom": 2680,
                "target": [1920, 1080],
                "anim": {
                    "x": "1960 -> 1880 @12f-120f in-out-sine",
                    "z": "-2680 -> -2520 @12f-120f in-out-sine",
                },
            },
            {
                "id": "key",
                "light": "directional",
                "color": "#FFF6E6",
                "intensity": 1.15,
                "position": [2200, 180],
                "z": -1800,
                "target": [2740, 1120],
                "target-z": 120,
            },
            {
                "id": "fill",
                "light": "ambient",
                "color": "#3B5BFF",
                "intensity": 0.45,
            },
            {
                "id": "rim",
                "light": "point",
                "color": "#93C5FD",
                "intensity": 2.2,
                "falloff": "inverse-square",
                "radius": 1400,
                "position": [3280, 740],
                "z": 280,
            },
            {
                "id": "halo-ring",
                "shapes": [{"ellipse": [900, 900]}, {"stroke": "#3B4D7A", "width": 8}],
                "3d": True,
                "anchor": [0, 0],
                "position": [2740, 1120],
                "z": 260,
                "rotate-x": 64,
                "rotate-y": -16,
                "anim": {"rotate": "0 -> 30 @12f-120f in-out-sine"},
            },
            {
                "id": "emblem-top",
                "shapes": [
                    {"path": scale_svg_path(EMBLEM_TOP_UNIT, 3.3)},
                    {"fill": "#F8FAFC"},
                ],
                "3d": True,
                "anchor": [0, 0],
                "position": [2740, 1120],
                "z": 120,
                "extrude": 54,
                "bevel": 8,
                "bevel-shape": "round",
                "side": "#2563EB",
                "specular": 0.6,
                "shininess": 44,
                "rim": 0.55,
                "anim": {
                    "rotate-y": "-24 -> 18 @12f-118f in-out-sine",
                    "rotate-x": "14 -> -8 @12f-118f in-out-sine",
                },
            },
            {
                "id": "emblem-bot",
                "shapes": [
                    {"path": scale_svg_path(EMBLEM_BOT_UNIT, 3.3)},
                    {"fill": "#60A5FA"},
                ],
                "3d": True,
                "anchor": [0, 0],
                "position": [2740, 1120],
                "z": 120,
                "extrude": 54,
                "bevel": 8,
                "bevel-shape": "round",
                "side": "#1D4ED8",
                "specular": 0.65,
                "shininess": 48,
                "rim": 0.55,
                "anim": {
                    "rotate-y": "-24 -> 18 @12f-118f in-out-sine",
                    "rotate-x": "14 -> -8 @12f-118f in-out-sine",
                },
            },
            {
                "id": "orb",
                "sphere": 64,
                "color": "#34D399",
                "at": "3140 760",
                "z": 60,
                "specular": 0.7,
                "shininess": 56,
                "rim": 0.65,
                "anim": {"y": "760 -> 820 @12f-118f in-out-sine"},
            },
            {
                "id": "eng-kicker",
                "text": "NATIVE RUST CORE",
                "inherits": "kicker-type",
                "anchor": [0, 0],
                "position": [280, 260],
                "offset": "12f",
                "in": "fade 10f out-cubic",
            },
            {
                "id": "eng-title",
                "text": "Real depth.\nFloat precision.",
                "font": "Inter Variable 120 800",
                "fill": "#FFFFFF",
                "anchor": [0, 0],
                "position": [280, 410],
                "style": {"leading": 144, "tracking": -20},
                "offset": "12f",
                "in": "fade-up 40px 14f cubic(.16,1,.3,1)",
            },
            {
                "id": "eng-panel",
                "at": "960 1290",
                "shapes": [
                    {"rect": [1360, 1020], "round": 36},
                    {"stroke": "#262938", "width": 3},
                    {"fill": "#12131A"},
                ],
            },
            {
                "id": "eng-f1",
                "text": eng_f1_txt,
                "font": "Inter Variable 40 700",
                "fill": "#FFFFFF",
                "anchor": [0, 0],
                "position": [360, 910],
                "style": {"leading": 64},
                "runs": eng_f1_runs,
                "offset": "18f",
                "in": "fade-up 24px 12f out-cubic",
            },
            {
                "id": "eng-f2",
                "text": eng_f2_txt,
                "font": "Inter Variable 40 700",
                "fill": "#FFFFFF",
                "anchor": [0, 0],
                "position": [360, 1210],
                "style": {"leading": 64},
                "runs": eng_f2_runs,
                "offset": "24f",
                "in": "fade-up 24px 12f out-cubic",
            },
            {
                "id": "eng-f3",
                "text": eng_f3_txt,
                "font": "Inter Variable 40 700",
                "fill": "#FFFFFF",
                "anchor": [0, 0],
                "position": [360, 1510],
                "style": {"leading": 64},
                "runs": eng_f3_runs,
                "offset": "30f",
                "in": "fade-up 24px 12f out-cubic",
            },
        ],
    }

    # Act 4: Programmable Variants (336f-456f -> local 0f-120f)
    variants_comp = {
        "size": "3840x2160",
        "dur": "120f",
        "layers": [
            {
                "id": "var-kicker",
                "text": "PROGRAMMABLE TEMPLATES",
                "inherits": "kicker-type",
                "anchor": [0, 0],
                "position": [280, 260],
                "offset": "12f",
                "in": "fade 10f out-cubic",
            },
            {
                "id": "var-title",
                "text": "One master. Every format.",
                "font": "Inter Variable 120 800",
                "fill": "#FFFFFF",
                "anchor": [0, 0],
                "position": [280, 410],
                "style": {"tracking": -20},
                "offset": "12f",
                "in": "fade-up 40px 14f cubic(.16,1,.3,1)",
            },
            {
                "id": "var-sub",
                "text": "Typed slots, brand locks & batch output.",
                "inherits": "body-type",
                "anchor": [0, 0],
                "position": [280, 505],
                "offset": "14f",
                "in": "fade 10f out-cubic",
            },
            {
                "id": "master-card",
                "at": "760 1240",
                "shapes": [
                    {"rect": [960, 740], "round": 36},
                    {"stroke": "#3B82F6", "width": 4},
                    {"fill": "#12131A"},
                ],
                "finish": [
                    {"shadow": 24, "direction": 180, "size": 52, "color": "#000000", "opacity": 0.45, "mode": "normal"}
                ],
            },
            {
                "id": "master-hdr",
                "text": "MASTER TEMPLATE",
                "font": "Inter Variable 40 700",
                "fill": "#60A5FA",
                "anchor": [0, 0],
                "position": [356, 1020],
                "offset": "12f",
                "in": "fade 10f out-cubic",
            },
            {
                "id": "master-slots",
                "text": "slots: title, accent, ratio",
                "font": "Inter Variable 42 400",
                "fill": "#D4D4DC",
                "anchor": [0, 0],
                "position": [356, 1140],
                "offset": "14f",
                "in": "fade 10f out-cubic",
            },
            {
                "id": "master-locks",
                "text": "locks: @mark, palette",
                "font": "Inter Variable 42 400",
                "fill": "#D4D4DC",
                "anchor": [0, 0],
                "position": [356, 1250],
                "offset": "16f",
                "in": "fade 10f out-cubic",
            },
            {
                "id": "master-batch",
                "text": "batch -> 3 formats",
                "font": "Inter Variable 42 600",
                "fill": "#34D399",
                "anchor": [0, 0],
                "position": [356, 1360],
                "offset": "18f",
                "in": "fade 10f out-cubic",
            },
            {
                "id": "branch-bus",
                "anchor": [0, 0],
                "position": [0, 0],
                "shapes": [
                    {
                        "group": [
                            {"path": "M1240,1240 L1410,1240 L1410,840 L3300,840"},
                            {"stroke": "#3B82F6", "width": 5, "cap": "round"},
                            {"trim": 0, "anim": {"end": "0 -> 1 @16f-32f cubic(.16,1,.3,1)"}},
                        ]
                    },
                    {
                        "group": [
                            {"path": "M1920,840 L1920,1026"},
                            {"stroke": "#60A5FA", "width": 5, "cap": "round"},
                            {"trim": 0, "anim": {"end": "0 -> 1 @20f-30f cubic(.16,1,.3,1)"}},
                        ]
                    },
                    {
                        "group": [
                            {"path": "M2680,840 L2680,1000"},
                            {"stroke": "#34D399", "width": 5, "cap": "round"},
                            {"trim": 0, "anim": {"end": "0 -> 1 @24f-34f cubic(.16,1,.3,1)"}},
                        ]
                    },
                    {
                        "group": [
                            {"path": "M3300,840 L3300,970"},
                            {"stroke": "#FBBF24", "width": 5, "cap": "round"},
                            {"trim": 0, "anim": {"end": "0 -> 1 @28f-38f cubic(.16,1,.3,1)"}},
                        ]
                    },
                ],
            },
            {
                "id": "var-16x9",
                "comp": "variant_16x9",
                "at": "1920 1240",
                "offset": "20f",
                "in": "pop 12f out-back(1)",
            },
            {
                "id": "var-1x1",
                "comp": "variant_1x1",
                "at": "2680 1240",
                "offset": "24f",
                "in": "pop 12f out-back(1)",
            },
            {
                "id": "var-9x16",
                "comp": "variant_9x16",
                "at": "3300 1240",
                "offset": "28f",
                "in": "pop 12f out-back(1)",
            },
            {
                "id": "var-cap-1",
                "text": "16:9 WIDE",
                "font": "Inter Variable 32 700",
                "fill": "#A1A1AA",
                "at": "1920 1720",
                "style": {"align": "center", "tracking": 60},
                "offset": "24f",
                "in": "fade 10f out-cubic",
            },
            {
                "id": "var-cap-2",
                "text": "1:1 SQUARE",
                "font": "Inter Variable 32 700",
                "fill": "#A1A1AA",
                "at": "2680 1720",
                "style": {"align": "center", "tracking": 60},
                "offset": "28f",
                "in": "fade 10f out-cubic",
            },
            {
                "id": "var-cap-3",
                "text": "9:16 VERTICAL",
                "font": "Inter Variable 32 700",
                "fill": "#A1A1AA",
                "at": "3300 1720",
                "style": {"align": "center", "tracking": 60},
                "offset": "32f",
                "in": "fade 10f out-cubic",
            },
        ],
    }

    kpi1_txt, kpi1_runs = styled_lines([
        (cold_s, None),
        ("Cold 1080p render", {"font": "Inter Variable 46 700", "fill": "#FFFFFF"}),
        (f"5 s brief · {metrics['mac_cpu']}", {"font": "Inter Variable 36 400", "fill": "#A1A1AA"}),
    ])
    kpi2_txt, kpi2_runs = styled_lines([
        (rss_str, None),
        ("Peak process RSS", {"font": "Inter Variable 46 700", "fill": "#FFFFFF"}),
        ("Single binary · zero browser", {"font": "Inter Variable 36 400", "fill": "#A1A1AA"}),
    ])
    kpi3_txt, kpi3_runs = styled_lines([
        (tok_str, None),
        ("Scene tokens", {"font": "Inter Variable 46 700", "fill": "#FFFFFF"}),
        ("Zero shared boilerplate", {"font": "Inter Variable 36 400", "fill": "#A1A1AA"}),
    ])
    kpi4_txt, kpi4_runs = styled_lines([
        ("0", None),
        ("Gate failures", {"font": "Inter Variable 46 700", "fill": "#FFFFFF"}),
        ("Bounds, contrast & flash", {"font": "Inter Variable 36 400", "fill": "#A1A1AA"}),
    ])

    # Act 5: Measured Proof (444f-582f -> local 0f-138f; ZERO competitor names!)
    proof_comp = {
        "size": "3840x2160",
        "dur": "138f",
        "layers": [
            {
                "id": "pf-kicker",
                "text": "MEASURED PERFORMANCE",
                "inherits": "kicker-type",
                "anchor": [0, 0],
                "position": [280, 240],
                "offset": "12f",
                "in": "fade 10f out-cubic",
            },
            {
                "id": "pf-title",
                "text": "Built for speed, memory & precision.",
                "font": "Inter Variable 112 800",
                "fill": "#FFFFFF",
                "anchor": [0, 0],
                "position": [280, 385],
                "style": {"tracking": -20},
                "offset": "12f",
                "in": "fade-up 40px 14f cubic(.16,1,.3,1)",
            },
            {
                "id": "kpi-grid",
                "anchor": [0, 0],
                "position": [0, 0],
                "shapes": [
                    {"group": [{"rect": [1580, 520], "round": 36, "position": [1090, 840]}, {"stroke": "#262938", "width": 3}, {"fill": "#12131A"}]},
                    {"group": [{"rect": [1580, 520], "round": 36, "position": [2750, 840]}, {"stroke": "#262938", "width": 3}, {"fill": "#12131A"}]},
                    {"group": [{"rect": [1580, 520], "round": 36, "position": [1090, 1440]}, {"stroke": "#262938", "width": 3}, {"fill": "#12131A"}]},
                    {"group": [{"rect": [1580, 520], "round": 36, "position": [2750, 1440]}, {"stroke": "#262938", "width": 3}, {"fill": "#12131A"}]},
                ],
            },
            {
                "id": "kpi-1",
                "text": kpi1_txt,
                "font": "Inter Variable 148 800",
                "fill": "#34D399",
                "anchor": [0, 0],
                "position": [390, 775],
                "style": {"leading": 84},
                "runs": kpi1_runs,
                "offset": "14f",
                "in": "fade-up 28px 12f cubic(.16,1,.3,1)",
            },
            {
                "id": "kpi-2",
                "text": kpi2_txt,
                "font": "Inter Variable 148 800",
                "fill": "#60A5FA",
                "anchor": [0, 0],
                "position": [2050, 775],
                "style": {"leading": 84},
                "runs": kpi2_runs,
                "offset": "18f",
                "in": "fade-up 28px 12f cubic(.16,1,.3,1)",
            },
            {
                "id": "kpi-3",
                "text": kpi3_txt,
                "font": "Inter Variable 148 800",
                "fill": "#FFFFFF",
                "anchor": [0, 0],
                "position": [390, 1375],
                "style": {"leading": 84},
                "runs": kpi3_runs,
                "offset": "22f",
                "in": "fade-up 28px 12f cubic(.16,1,.3,1)",
            },
            {
                "id": "kpi-4",
                "text": kpi4_txt,
                "font": "Inter Variable 148 800",
                "fill": "#FBBF24",
                "anchor": [0, 0],
                "position": [2050, 1375],
                "style": {"leading": 84},
                "runs": kpi4_runs,
                "offset": "26f",
                "in": "fade-up 28px 12f cubic(.16,1,.3,1)",
            },
            {
                "id": "pf-foot",
                "text": f"Measured {metrics['date']} · nakkash {metrics['versions']['nakkash']} · {metrics['mac_cpu']}",
                "font": "Inter Variable 34 500",
                "fill": "#A1A1AA",
                "at": "center 1880",
                "style": {"align": "center"},
                "offset": "26f",
                "in": "fade 10f out-cubic",
            },
        ],
    }

    # Act 6: Endcard (552f-660f -> local 0f-108f, settles by 44f, holds >2.1s)
    endcard_comp = {
        "size": "3840x2160",
        "dur": "108f",
        "layers": [
            {
                "id": "ring",
                "at": "1920 790",
                "shapes": [
                    {"ellipse": [640, 640]},
                    {"stroke": "#FFFFFF", "width": 10},
                    {"trim": 0, "anim": {"end": "0 -> 1 @14f-36f cubic(.16,1,.3,1)"}},
                ],
            },
            {
                "id": "ripple",
                "at": "1920 790",
                "span": "20f-72f",
                "offset": "20f",
                "shapes": [
                    {"ellipse": [460, 460]},
                    {
                        "expand": 0,
                        "join": "round",
                        "copies": 2,
                        "copy-offset": 0,
                        "anim": {
                            "amount": "0 -> 48 @0f-36f out-cubic",
                            "copy-offset": "0 -> 1 @0f-36f out-sine",
                        },
                    },
                    {"stroke": "#3B82F6", "width": 4, "anim": {"opacity": "0.85 -> 0 @8f-36f in-out-sine"}},
                ],
            },
            {
                "id": "emblem-lockup",
                "at": "1920 790",
                "shapes": [
                    {
                        "group": [
                            {"path": scale_svg_path(EMBLEM_TOP_UNIT, 2.0)},
                            {"fill": "#FFFFFF"},
                        ],
                        "anim": {
                            "position": "-40,40 -> 0,0 @16f-34f cubic(.16,1,.3,1)",
                            "opacity": "0 -> 1 @16f-26f out-quad",
                        },
                    },
                    {
                        "group": [
                            {"path": scale_svg_path(EMBLEM_BOT_UNIT, 2.0)},
                            {"fill": "#60A5FA"},
                        ],
                        "anim": {
                            "position": "40,-40 -> 0,0 @19f-37f cubic(.16,1,.3,1)",
                            "opacity": "0 -> 1 @19f-29f out-quad",
                        },
                    },
                ],
            },
            {
                "id": "wordmark",
                "text": "NAKKASH",
                "font": "Inter Variable 200 800",
                "fill": "#FFFFFF",
                "at": "center 1340",
                "style": {"align": "center", "tracking": 140},
                "offset": "22f",
                "in": "fade-up 44px 14f cubic(.16,1,.3,1)",
            },
            {
                "id": "tagline",
                "text": "Open-source programmable motion engine",
                "font": "Inter Variable 60 500",
                "fill": "#D4D4DC",
                "at": "center 1520",
                "style": {"align": "center"},
                "offset": "28f",
                "in": "fade-up 24px 12f out-cubic",
            },
            {
                "id": "repo",
                "text": "github.com/lefinehq/nakkash",
                "font": "Inter Variable 44 600",
                "fill": "#60A5FA",
                "at": "center 1640",
                "style": {"align": "center"},
                "offset": "32f",
                "in": "fade 12f out-cubic",
            },
        ],
    }

    return {
        "nakkash": 1,
        "size": "3840x2160",
        "fps": FPS,
        "dur": "678f",
        "bg": "#08080A",
        "shutter": "180 -90 8",
        "labels": {
            "hook": "0f",
            "workflow": "102f",
            "engine": "216f",
            "variants": "336f",
            "proof": "444f",
            "endcard": "570f",
        },
        "styles": {
            "kicker-type": {"font": "Inter Variable 38 600", "fill": "#60A5FA", "style": {"tracking": 180}},
            "body-type": {"font": "Inter Variable 44 400", "fill": "#A1A1AA"},
        },
        "comps": {
            "stage_card": stage_card_comp,
            "variant_16x9": build_variant_comp(760, 428, "16:9", "#60A5FA"),
            "variant_1x1": build_variant_comp(480, 480, "1:1", "#34D399"),
            "variant_9x16": build_variant_comp(304, 540, "9:16", "#FBBF24"),
            "hook": hook_comp,
            "workflow": workflow_comp,
            "engine": engine_comp,
            "variants": variants_comp,
            "proof": proof_comp,
            "endcard": endcard_comp,
        },
        "layers": [
            {
                "id": "backdrop",
                "rect": "3840x2160",
                "fill": "#08080A",
                "at": "center center",
                "fx": [
                    {
                        "ramp": 0,
                        "shape": "radial",
                        "start": [1920, 900],
                        "start-color": "#141A2E",
                        "end": [1920, 2200],
                        "end-color": "#08080A",
                    }
                ],
            },
            {
                "id": "corner-marks",
                "anchor": [0, 0],
                "position": [0, 0],
                "shapes": [
                    {"group": [{"path": "M220,180 L220,140 L260,140"}, {"stroke": "#262938", "width": 3, "cap": "square"}]},
                    {"group": [{"path": "M3580,140 L3620,140 L3620,180"}, {"stroke": "#262938", "width": 3, "cap": "square"}]},
                    {"group": [{"path": "M220,1980 L220,2020 L260,2020"}, {"stroke": "#262938", "width": 3, "cap": "square"}]},
                    {"group": [{"path": "M3580,2020 L3620,2020 L3620,1980"}, {"stroke": "#262938", "width": 3, "cap": "square"}]},
                ],
            },
            {"id": "hook", "comp": "hook", "span": "0f-workflow+12f", "out": "push-up 12f in-out-cubic", "mblur": True},
            {"id": "workflow", "comp": "workflow", "span": "workflow-engine+12f", "offset": "workflow", "in": "push-up 12f in-out-cubic", "out": "push-up 12f in-out-cubic", "mblur": True},
            {"id": "engine", "comp": "engine", "span": "engine-variants+12f", "offset": "engine", "in": "push-up 12f in-out-cubic", "out": "push-up 12f in-out-cubic", "mblur": True},
            {"id": "variants", "comp": "variants", "span": "variants-proof+12f", "offset": "variants", "in": "push-up 12f in-out-cubic", "out": "push-up 12f in-out-cubic", "mblur": True},
            {"id": "proof", "comp": "proof", "span": "proof-endcard+12f", "offset": "proof", "in": "push-up 12f in-out-cubic", "out": "push-up 12f in-out-cubic", "mblur": True},
            {"id": "endcard", "comp": "endcard", "span": "endcard-678f", "offset": "endcard", "in": "push-up 12f in-out-cubic", "mblur": True},
        ],
    }


def build_comparison_race_4k(metrics: Dict[str, Any]) -> Dict[str, Any]:
    """Build 4K side-by-side cold render race + cross-platform scorecard."""
    m01 = metrics["mac"]["01-title-card"]
    l01 = metrics["linux"]["01-title-card"]
    mac_ranges = metrics["ranges"]["mac"]
    linux_ranges = metrics["ranges"]["linux"]
    diff_lo, diff_hi = metrics["ranges"]["mac_diff"]

    tools = [
        ("nakkash", "nakkash", metrics["versions"]["nakkash"], "#34D399", "#0B2E24"),
        ("hyperframes", "HyperFrames", metrics["versions"]["hyperframes"], "#FBBF24", "#2E2106"),
        ("remotion", "Remotion", metrics["versions"]["remotion"], "#F87171", "#301012"),
    ]
    base_cold = m01["nakkash"]["cold_s"]
    col_centers = [780, 1920, 3060]
    race_end_f = 264  # act 1 ends at 264f (8.80 s)

    # Act 1: Real-time 1:1 cold render race
    race_layers: List[Dict[str, Any]] = [
        {
            "id": "race-kicker",
            "text": "1:1 WALL-CLOCK COLD RENDER RACE · 01-TITLE-CARD (5 S 1080P)",
            "font": "Inter Variable 34 600",
            "fill": "#60A5FA",
            "anchor": [0, 0],
            "position": [260, 180],
            "style": {"tracking": 140},
            "offset": "-6f",
            "in": "fade 8f out-cubic",
        },
        {
            "id": "race-title",
            "text": f"Cold render & RSS on {metrics['mac_cpu']}",
            "font": "Inter Variable 76 800",
            "fill": "#FFFFFF",
            "anchor": [0, 0],
            "position": [260, 276],
            "style": {"tracking": -12},
            "offset": "-6f",
            "in": "rise 24px 10f cubic(.16,1,.3,1)",
        },
        {
            "id": "race-meta",
            "text": "VideoToolbox H.264 vs ffmpeg H.264",
            "font": "Inter Variable 32 500",
            "fill": "#A1A1AA",
            "anchor": [0, 0],
            "position": [3580, 276],
            "style": {"align": "right"},
            "offset": "-6f",
            "in": "fade 8f out-cubic",
        },
    ]

    # Timeline geometry
    tl_x0, tl_x1 = 620.0, 3440.0
    tl_scale_s = 6.0  # 0s..6s across 2820 px
    tl_px_per_s = (tl_x1 - tl_x0) / tl_scale_s
    max_rss_mib = 4200.0

    # Static timeline card container + axis ticks
    race_layers.append(
        {
            "id": "timeline-card",
            "at": "1920 1760",
            "shapes": [
                {"rect": [3320, 420], "round": 32},
                {"stroke": "#262938", "width": 3},
                {"fill": "#12131A"},
            ],
        }
    )
    race_layers.append(
        {
            "id": "timeline-ticks",
            "anchor": [0, 0],
            "position": [0, 0],
            "shapes": [
                {
                    "group": [
                        {"path": f"M{tl_x0 + sec * tl_px_per_s:.1f},1600 L{tl_x0 + sec * tl_px_per_s:.1f},1915"},
                        {"stroke": "#222638", "width": 2},
                    ]
                }
                for sec in range(0, 7)
            ],
        }
    )
    for sec in range(0, 7):
        race_layers.append(
            {
                "id": f"tl-axis-{sec}",
                "text": f"{sec} s",
                "font": "Inter Variable 28 600",
                "fill": "#A1A1AA",
                "anchor": [0, 0],
                "position": [round(tl_x0 + sec * tl_px_per_s, 1), 1948],
                "style": {"align": "center"},
            }
        )

    for idx, (key, title, ver, accent, badge_bg) in enumerate(tools):
        cx = col_centers[idx]
        left_x = cx - 480
        right_x = cx + 480
        d = m01[key]
        cold_s = d["cold_s"]
        finish_f = RACE_START_FRAME + round(cold_s * FPS)
        tok_label = (
            f"{d['tokens']} tok"
            if d["shared_tokens"] == 0
            else f"{d['tokens']}+{d['shared_tokens']} tok"
        )

        # Column card
        race_layers.append(
            {
                "id": f"col-{key}-card",
                "at": f"{cx} 930",
                "shapes": [
                    {"rect": [1040, 1140], "round": 32},
                    {"stroke": "#262938", "width": 3},
                    {"fill": "#12131A"},
                ],
            }
        )
        race_layers.append(
            {
                "id": f"col-{key}-head",
                "text": title,
                "font": "Inter Variable 54 800",
                "fill": "#FFFFFF",
                "anchor": [0, 0],
                "position": [left_x, 465],
            }
        )
        race_layers.append(
            {
                "id": f"col-{key}-ver",
                "text": f"{ver} · {tok_label}",
                "font": "Inter Variable 30 500",
                "fill": "#A1A1AA",
                "anchor": [0, 0],
                "position": [right_x, 465],
                "style": {"align": "right"},
            }
        )

        # Viewport before finish_f: rendering buffer
        race_layers.append(
            {
                "id": f"vp-{key}-wait",
                "at": f"{cx} 790",
                "span": f"0f-{finish_f}f",
                "shapes": [
                    {"rect": [960, 540], "round": 18},
                    {"stroke": "#2B3044", "width": 3},
                    {"fill": "#0C0E14"},
                ],
            }
        )
        race_layers.append(
            {
                "id": f"vp-{key}-status",
                "text": "RENDERING",
                "font": "Inter Variable 36 700",
                "fill": "#A1A1AA",
                "at": f"{cx} 760",
                "style": {"align": "center", "tracking": 120},
                "span": f"0f-{finish_f}f",
            }
        )
        race_layers.extend(
            make_trim_bar(
                f"vp-{key}-prog",
                cx - 300,
                cx + 300,
                840,
                14,
                accent,
                RACE_START_FRAME,
                finish_f,
                curve="linear",
                bg_color="#1D2234",
                span=f"0f-{finish_f}f",
            )
        )

        # Viewport at/after finish_f: live 01-title-card playback scaled 0.5x
        race_layers.append(
            {
                "id": f"vp-{key}-live",
                "comp": "title_card_brief",
                "at": f"{cx} 790",
                "scale": 0.5,
                "span": f"{finish_f}f-{race_end_f}f",
                "offset": f"{finish_f}f",
            }
        )

        # Status badge below viewport
        status_label = (
            f"DONE · {cold_s:.2f} s"
            if key == "nakkash"
            else f"DONE · {cold_s:.2f} s · {fmt_speedup(cold_s, base_cold)}"
        )
        race_layers.append(
            {
                "id": f"badge-{key}-wait",
                "at": f"{left_x + 210} 1165",
                "span": f"0f-{finish_f}f",
                "shapes": [
                    {"rect": [420, 74], "round": 37},
                    {"stroke": "#2B3044", "width": 2},
                    {"fill": "#161822"},
                ],
            }
        )
        race_layers.append(
            {
                "id": f"badge-{key}-wait-txt",
                "text": "ACTIVE...",
                "font": "Inter Variable 32 700",
                "fill": "#A1A1AA",
                "at": f"{left_x + 210} 1165",
                "style": {"align": "center", "tracking": 80},
                "span": f"0f-{finish_f}f",
            }
        )
        race_layers.append(
            {
                "id": f"badge-{key}-done",
                "at": f"{left_x + 260} 1165",
                "span": f"{finish_f}f-{race_end_f}f",
                "offset": f"{finish_f}f",
                "in": "pop 8f out-back(1)",
                "shapes": [
                    {"rect": [520, 74], "round": 37},
                    {"stroke": accent, "width": 3},
                    {"fill": badge_bg},
                ],
            }
        )
        race_layers.append(
            {
                "id": f"badge-{key}-done-txt",
                "text": status_label,
                "font": "Inter Variable 32 700",
                "fill": accent,
                "at": f"{left_x + 260} 1165",
                "style": {"align": "center", "tracking": 40},
                "span": f"{finish_f}f-{race_end_f}f",
                "offset": f"{finish_f}f",
                "in": "pop 8f out-back(1)",
            }
        )

        # Peak RSS meter inside column
        rss_val = d["rss_mib"]
        rss_fill_x1 = left_x + 960.0 * (rss_val / max_rss_mib)
        race_layers.append(
            {
                "id": f"rss-{key}-lbl",
                "text": "PEAK RSS",
                "font": "Inter Variable 28 600",
                "fill": "#A1A1AA",
                "anchor": [0, 0],
                "position": [left_x, 1300],
            }
        )
        race_layers.append(
            {
                "id": f"rss-{key}-val",
                "text": f"{fmt_int(rss_val)} MiB",
                "font": "Inter Variable 40 800",
                "fill": "#FFFFFF",
                "anchor": [0, 0],
                "position": [right_x, 1300],
                "style": {"align": "right"},
            }
        )
        race_layers.extend(
            make_trim_bar(
                f"rss-{key}-bar",
                left_x,
                rss_fill_x1,
                1350,
                22,
                accent,
                10,
                min(finish_f + 10, 44),
                curve="cubic(.16,1,.3,1)",
                bg_color="#1D2030",
            )
        )

        # Bottom 1:1 timeline row
        row_y = 1650 + idx * 105
        race_layers.append(
            {
                "id": f"tl-{key}-lbl",
                "text": title,
                "font": "Inter Variable 34 700",
                "fill": accent,
                "anchor": [0, 0],
                "position": [330, row_y + 12],
            }
        )
        bar_end_x = tl_x0 + cold_s * tl_px_per_s
        race_layers.extend(
            make_trim_bar(
                f"tl-{key}-bar",
                tl_x0,
                bar_end_x,
                row_y,
                28,
                accent,
                RACE_START_FRAME,
                finish_f,
                curve="linear",
            )
        )
        race_layers.append(
            {
                "id": f"tl-{key}-time",
                "text": f"{cold_s:.2f} s",
                "font": "Inter Variable 32 700",
                "fill": "#FFFFFF",
                "anchor": [0, 0],
                "position": [bar_end_x + 26, row_y + 11],
                "span": f"{finish_f}f-{race_end_f}f",
                "offset": f"{finish_f}f",
                "in": "fade 6f out-cubic",
            }
        )

    # Act 2: Cross-Platform Scorecard (252f-450f -> local 0f-198f)
    score_layers: List[Dict[str, Any]] = [
        {
            "id": "sc-kicker",
            "text": "REPRODUCIBLE CROSS-PLATFORM SUMMARY",
            "font": "Inter Variable 34 600",
            "fill": "#60A5FA",
            "anchor": [0, 0],
            "position": [280, 190],
            "style": {"tracking": 140},
            "offset": "12f",
            "in": "fade 10f out-cubic",
        },
        {
            "id": "sc-title",
            "text": "macOS arm64 & Cloud Linux x86_64",
            "font": "Inter Variable 84 800",
            "fill": "#FFFFFF",
            "anchor": [0, 0],
            "position": [280, 295],
            "style": {"tracking": -16},
            "offset": "12f",
            "in": "fade-up 32px 12f cubic(.16,1,.3,1)",
        },
    ]

    def build_platform_panel(
        prefix: str,
        x0: float,
        title: str,
        subtitle: str,
        d_title: Dict[str, Dict[str, Any]],
        ranges: Dict[str, Tuple[float, float]],
        max_cold_s: float,
    ) -> None:
        cx = x0 + 780
        score_layers.append(
            {
                "id": f"{prefix}-panel",
                "at": f"{cx:.0f} 1120",
                "shapes": [
                    {"rect": [1560, 1360], "round": 36},
                    {"stroke": "#262938", "width": 3},
                    {"fill": "#12131A"},
                ],
            }
        )
        score_layers.append(
            {
                "id": f"{prefix}-hdr",
                "text": f"{title}\n{subtitle}",
                "font": "Inter Variable 52 800",
                "fill": "#FFFFFF",
                "anchor": [0, 0],
                "position": [x0 + 84, 540],
                "style": {"leading": 62},
                "runs": [{"range": [len(title) + 1, len(title) + 1 + len(subtitle)], "font": "Inter Variable 32 500", "fill": "#A1A1AA"}],
                "offset": "14f",
                "in": "fade 10f out-cubic",
            }
        )

        bx0 = x0 + 84
        bx_span = 1380.0
        for row_idx, (t_key, t_name, _, accent, _) in enumerate(tools):
            ry = 760 + row_idx * 250
            td = d_title[t_key]
            r_min, r_max = ranges[t_key]
            score_layers.append(
                {
                    "id": f"{prefix}-{t_key}-name",
                    "text": t_name,
                    "font": "Inter Variable 40 700",
                    "fill": accent,
                    "anchor": [0, 0],
                    "position": [bx0, ry],
                }
            )
            score_layers.append(
                {
                    "id": f"{prefix}-{t_key}-nums",
                    "text": f"Cold {td['cold_s']:.2f} s · Warm {td['warm_s']:.2f} s · RSS {fmt_int(td['rss_mib'])} MiB",
                    "font": "Inter Variable 34 600",
                    "fill": "#FFFFFF",
                    "anchor": [0, 0],
                    "position": [bx0 + bx_span, ry],
                    "style": {"align": "right"},
                }
            )
            fill_x1 = bx0 + max(32.0, bx_span * (td["cold_s"] / max_cold_s))
            score_layers.extend(
                make_trim_bar(
                    f"{prefix}-{t_key}-bar",
                    bx0,
                    fill_x1,
                    ry + 55,
                    26,
                    accent,
                    18 + row_idx * 4,
                    44 + row_idx * 4,
                    curve="cubic(.16,1,.3,1)",
                    bg_color="#1D2030",
                )
            )
            score_layers.append(
                {
                    "id": f"{prefix}-{t_key}-range",
                    "text": f"6-brief cold range: {r_min:.2f}–{r_max:.2f} s",
                    "font": "Inter Variable 30 400",
                    "fill": "#A1A1AA",
                    "anchor": [0, 0],
                    "position": [bx0, ry + 116],
                }
            )

        # Tokens + Parity block inside panel footer
        score_layers.append(
            {
                "id": f"{prefix}-summary",
                "text": (
                    f"Tokens (o200k): nakkash {m01['nakkash']['tokens']} (0 shared) · "
                    f"HyperFrames {m01['hyperframes']['tokens']} · Remotion {m01['remotion']['tokens']}+756"
                ),
                "font": "Inter Variable 30 500",
                "fill": "#D4D4DC",
                "anchor": [0, 0],
                "position": [bx0, 1590],
                "offset": "22f",
                "in": "fade 10f out-cubic",
            }
        )

    build_platform_panel(
        "mac",
        280,
        f"macOS ({metrics['mac_cpu']})",
        f"{metrics['mac_os']} · VideoToolbox vs ffmpeg H.264",
        m01,
        mac_ranges,
        6.0,
    )
    build_platform_panel(
        "lin",
        2000,
        f"Cloud Linux ({metrics['linux_os']})",
        "Xeon 6C/12T x86_64 · OpenH264 2.6.0 vs ffmpeg H.264",
        l01,
        linux_ranges,
        24.0,
    )

    score_layers.append(
        {
            "id": "sc-disclosure",
            "text": (
                f"Measured {metrics['date']} · nakkash {metrics['versions']['nakkash']} · "
                f"HyperFrames {metrics['versions']['hyperframes']} · Remotion {metrics['versions']['remotion']} · "
                f"Diff {diff_lo:.1f}–{diff_hi:.1f}/255"
            ),
            "font": "Inter Variable 32 500",
            "fill": "#A1A1AA",
            "at": "center 1920",
            "style": {"align": "center"},
            "offset": "20f",
            "in": "fade 10f out-cubic",
        }
    )

    return {
        "nakkash": 1,
        "size": "3840x2160",
        "fps": FPS,
        "dur": "450f",
        "bg": "#08080A",
        "shutter": "180 -90 8",
        "presets": {"grow": {"opacity": 0, "scale": 0.9}},
        "labels": {"race": "0f", "scorecard": "252f"},
        "comps": {
            "title_card_brief": build_title_card_comp(),
            "race": {"size": "3840x2160", "dur": f"{race_end_f}f", "layers": race_layers},
            "scorecard": {"size": "3840x2160", "dur": "198f", "layers": score_layers},
        },
        "layers": [
            {"id": "backdrop", "rect": "3840x2160", "fill": "#08080A", "at": "center center"},
            {"id": "race", "comp": "race", "span": "0f-scorecard+12f", "out": "push-up 12f in-out-cubic", "mblur": True},
            {"id": "scorecard", "comp": "scorecard", "span": "scorecard-450f", "offset": "scorecard", "in": "push-up 12f in-out-cubic", "mblur": True},
        ],
    }


def build_comparison_split_vertical(metrics: Dict[str, Any]) -> Dict[str, Any]:
    """Build 9:16 vertical comparison reel for 06-product-promo (10 s brief)."""
    m06 = metrics["mac"]["06-product-promo"]
    l06 = metrics["linux"]["06-product-promo"]
    base_mac = m06["nakkash"]["cold_s"]
    base_lin = l06["nakkash"]["cold_s"]
    diff_lo, diff_hi = metrics["ranges"]["mac_diff"]

    tools = [
        ("nakkash", "nakkash", metrics["versions"]["nakkash"], "#34D399", "#0B2E24"),
        ("hyperframes", "HyperFrames", metrics["versions"]["hyperframes"], "#FBBF24", "#2E2106"),
        ("remotion", "Remotion", metrics["versions"]["remotion"], "#F87171", "#301012"),
    ]
    race_end_f = 270

    # Act 1: 1:1 Cold Race on Apple M4 Max (0f-270f)
    race_layers: List[Dict[str, Any]] = [
        {
            "id": "v-kicker",
            "text": "10 S 1080P RENDER RACE",
            "font": "Inter Variable 26 700",
            "fill": "#60A5FA",
            "anchor": [0, 0],
            "position": [84, 150],
            "style": {"tracking": 140},
            "offset": "-6f",
            "in": "fade 8f out-cubic",
        },
        {
            "id": "v-title",
            "text": "06-product-promo\non Apple M4 Max",
            "font": "Inter Variable 74 800",
            "fill": "#FFFFFF",
            "anchor": [0, 0],
            "position": [84, 240],
            "style": {"leading": 86, "tracking": -15},
            "offset": "-6f",
            "in": "rise 32px 12f cubic(.16,1,.3,1)",
        },
        {
            "id": "v-sub",
            "text": "1:1 wall clock · cold render · VideoToolbox vs ffmpeg H.264",
            "font": "Inter Variable 26 400",
            "fill": "#A1A1AA",
            "anchor": [0, 0],
            "position": [84, 396],
            "offset": "-6f",
            "in": "fade 8f out-cubic",
        },
    ]

    bar_x0 = 132.0
    bar_x1 = 948.0
    bar_span = bar_x1 - bar_x0
    max_time_s = 7.0
    max_rss_mib = 4500.0

    for idx, (key, title, ver, accent, badge_bg) in enumerate(tools):
        cy = 670 + idx * 420
        top_y = cy - 175
        d = m06[key]
        cold_s = d["cold_s"]
        finish_f = RACE_START_FRAME + round(cold_s * FPS)
        tok_str = f"{d['tokens']} tok" if d["shared_tokens"] == 0 else f"{d['tokens']}+{d['shared_tokens']} tok"
        status = f"{cold_s:.2f} s · DONE" if key == "nakkash" else f"{cold_s:.2f} s · {fmt_speedup(cold_s, base_mac)}"

        race_layers.append(
            {
                "id": f"v-{key}-card",
                "at": f"540 {cy}",
                "shapes": [
                    {"rect": [912, 360], "round": 28},
                    {"stroke": "#262938", "width": 3},
                    {"fill": "#12131A"},
                ],
            }
        )
        race_layers.append(
            {
                "id": f"v-{key}-name",
                "text": title,
                "font": "Inter Variable 46 800",
                "fill": "#FFFFFF",
                "anchor": [0, 0],
                "position": [bar_x0, top_y + 72],
            }
        )
        race_layers.append(
            {
                "id": f"v-{key}-meta",
                "text": f"{ver} · {tok_str}",
                "font": "Inter Variable 24 500",
                "fill": "#A1A1AA",
                "anchor": [0, 0],
                "position": [bar_x0, top_y + 114],
            }
        )
        race_layers.append(
            {
                "id": f"v-{key}-wait",
                "text": "RENDERING",
                "font": "Inter Variable 28 700",
                "fill": "#A1A1AA",
                "anchor": [0, 0],
                "position": [bar_x1, top_y + 82],
                "style": {"align": "right", "tracking": 80},
                "span": f"0f-{finish_f}f",
            }
        )
        race_layers.append(
            {
                "id": f"v-{key}-done-pill",
                "at": f"820 {top_y + 74}",
                "span": f"{finish_f}f-{race_end_f}f",
                "offset": f"{finish_f}f",
                "in": "pop 8f out-back(1)",
                "shapes": [
                    {"rect": [256, 56], "round": 28},
                    {"stroke": accent, "width": 2},
                    {"fill": badge_bg},
                ],
            }
        )
        race_layers.append(
            {
                "id": f"v-{key}-done-txt",
                "text": status,
                "font": "Inter Variable 26 700",
                "fill": accent,
                "at": f"820 {top_y + 74}",
                "style": {"align": "center"},
                "span": f"{finish_f}f-{race_end_f}f",
                "offset": f"{finish_f}f",
                "in": "pop 8f out-back(1)",
            }
        )

        # 1:1 Cold render progress bar
        race_layers.extend(
            make_trim_bar(
                f"v-{key}-time-bar",
                bar_x0,
                bar_x0 + bar_span * (cold_s / max_time_s),
                top_y + 185,
                22,
                accent,
                RACE_START_FRAME,
                finish_f,
                curve="linear",
                bg_color="#1D2030",
            )
        )
        race_layers.append(
            {
                "id": f"v-{key}-rss-lbl",
                "text": f"Peak RSS: {fmt_int(d['rss_mib'])} MiB",
                "font": "Inter Variable 26 600",
                "fill": "#D4D4DC",
                "anchor": [0, 0],
                "position": [bar_x0, top_y + 260],
            }
        )
        race_layers.extend(
            make_trim_bar(
                f"v-{key}-rss-bar",
                bar_x0,
                bar_x0 + bar_span * (d["rss_mib"] / max_rss_mib),
                top_y + 300,
                16,
                accent,
                12 + idx * 4,
                36 + idx * 4,
                curve="cubic(.16,1,.3,1)",
                bg_color="#1D2030",
            )
        )

    for tick_id, text_val, pos_x, align in (
        ("0", "0.0 s", bar_x0, "left"),
        ("mid", "3.5 s", (bar_x0 + bar_x1) / 2.0, "center"),
        ("end", "7.0 s", bar_x1, "right"),
    ):
        race_layers.append(
            {
                "id": f"v-foot-{tick_id}",
                "text": text_val,
                "font": "Inter Variable 24 600",
                "fill": "#A1A1AA",
                "anchor": [0, 0],
                "position": [pos_x, 1765],
                "style": {"align": align},
            }
        )

    # Act 2: Cloud Linux x86_64 summary + disclosure (258f-420f -> local 0f-162f)
    linux_layers: List[Dict[str, Any]] = [
        {
            "id": "vl-kicker",
            "text": "CLOUD LINUX X86_64",
            "font": "Inter Variable 26 700",
            "fill": "#60A5FA",
            "anchor": [0, 0],
            "position": [84, 150],
            "style": {"tracking": 140},
            "offset": "12f",
            "in": "fade 10f out-cubic",
        },
        {
            "id": "vl-title",
            "text": "Same 10 s brief.\nUbuntu 24.04 Xeon.",
            "font": "Inter Variable 72 800",
            "fill": "#FFFFFF",
            "anchor": [0, 0],
            "position": [84, 240],
            "style": {"leading": 84, "tracking": -15},
            "offset": "12f",
            "in": "fade-up 28px 12f cubic(.16,1,.3,1)",
        },
    ]

    for idx, (key, title, _, accent, _) in enumerate(tools):
        cy = 600 + idx * 280
        top_y = cy - 110
        d = l06[key]
        speed_tag = "baseline" if key == "nakkash" else fmt_speedup(d["cold_s"], base_lin)
        linux_layers.append(
            {
                "id": f"vl-{key}-card",
                "at": f"540 {cy}",
                "shapes": [
                    {"rect": [912, 230], "round": 26},
                    {"stroke": "#262938", "width": 3},
                    {"fill": "#12131A"},
                ],
            }
        )
        linux_layers.append(
            {
                "id": f"vl-{key}-hdr",
                "text": title,
                "font": "Inter Variable 40 800",
                "fill": accent,
                "anchor": [0, 0],
                "position": [bar_x0, top_y + 68],
            }
        )
        linux_layers.append(
            {
                "id": f"vl-{key}-vals",
                "text": f"{d['cold_s']:.2f} s ({speed_tag}) · {fmt_int(d['rss_mib'])} MiB",
                "font": "Inter Variable 32 700",
                "fill": "#FFFFFF",
                "anchor": [0, 0],
                "position": [bar_x1, top_y + 68],
                "style": {"align": "right"},
            }
        )
        linux_layers.extend(
            make_trim_bar(
                f"vl-{key}-bar",
                bar_x0,
                bar_x0 + bar_span * (d["cold_s"] / 26.0),
                top_y + 145,
                24,
                accent,
                16 + idx * 4,
                40 + idx * 4,
                curve="cubic(.16,1,.3,1)",
                bg_color="#1D2030",
            )
        )

    linux_layers.append(
        {
            "id": "vl-parity",
            "at": "540 1440",
            "shapes": [
                {"rect": [912, 220], "round": 26},
                {"stroke": "#262938", "width": 3},
                {"fill": "#12131A"},
            ],
        }
    )
    linux_layers.append(
        {
            "id": "vl-parity-txt",
            "text": f"Parity {diff_lo:.1f}–{diff_hi:.1f}/255 · OpenH264 vs ffmpeg",
            "font": "Inter Variable 28 600",
            "fill": "#FFFFFF",
            "anchor": [0, 0],
            "position": [bar_x0, 1412],
            "offset": "16f",
            "in": "fade 8f out-cubic",
        }
    )
    linux_layers.append(
        {
            "id": "vl-measured-txt",
            "text": f"Measured {metrics['date']} · nakkash {metrics['versions']['nakkash']}",
            "font": "Inter Variable 26 400",
            "fill": "#A1A1AA",
            "anchor": [0, 0],
            "position": [bar_x0, 1476],
            "offset": "18f",
            "in": "fade 8f out-cubic",
        }
    )
    linux_layers.append(
        {
            "id": "vl-cta",
            "text": "NAKKASH\ngithub.com/lefinehq/nakkash",
            "font": "Inter Variable 56 800",
            "fill": "#FFFFFF",
            "at": "center 1675",
            "style": {"align": "center", "leading": 52, "tracking": 40},
            "runs": [{"range": [8, 35], "font": "Inter Variable 28 600", "fill": "#60A5FA"}],
            "offset": "24f",
            "in": "fade-up 20px 10f out-cubic",
        }
    )

    return {
        "nakkash": 1,
        "size": "1080x1920",
        "fps": FPS,
        "dur": "420f",
        "bg": "#08080A",
        "shutter": "180 -90 8",
        "labels": {"race": "0f", "linux": "258f"},
        "comps": {
            "race": {"size": "1080x1920", "dur": f"{race_end_f}f", "layers": race_layers},
            "linux": {"size": "1080x1920", "dur": "162f", "layers": linux_layers},
        },
        "layers": [
            {"id": "backdrop", "rect": "1080x1920", "fill": "#08080A", "at": "center center"},
            {"id": "race", "comp": "race", "span": "0f-linux+12f", "out": "push-up 12f in-out-cubic", "mblur": True},
            {"id": "linux", "comp": "linux", "span": "linux-420f", "offset": "linux", "in": "push-up 12f in-out-cubic", "mblur": True},
        ],
    }


def generate_all(
    mac_path: Optional[pathlib.Path] = None,
    linux_path: Optional[pathlib.Path] = None,
) -> Dict[str, str]:
    """Generate formatted JSON payloads for all three showcase scenes."""
    mac, linux = load_results_pair(mac_path, linux_path)
    metrics = extract_metrics(mac, linux)
    scenes = {
        "launch-film-4k.json": build_launch_film_4k(metrics),
        "comparison-race-4k.json": build_comparison_race_4k(metrics),
        "comparison-split-vertical.json": build_comparison_split_vertical(metrics),
    }
    return {
        name: json.dumps(payload, indent=2, ensure_ascii=False) + "\n"
        for name, payload in scenes.items()
    }


class GeneratorTests(unittest.TestCase):
    """Deterministic validation, schema, and D18 hygiene tests."""

    def test_snapshot_extraction_and_speedups(self) -> None:
        mac, linux = load_results_pair(None, None)
        m = extract_metrics(mac, linux)
        self.assertAlmostEqual(m["mac"]["01-title-card"]["nakkash"]["cold_s"], 0.465)
        self.assertAlmostEqual(m["mac"]["01-title-card"]["remotion"]["cold_s"], 5.590)
        self.assertAlmostEqual(m["linux"]["06-product-promo"]["nakkash"]["cold_s"], 6.080)
        self.assertEqual(m["mac"]["01-title-card"]["remotion"]["total_tokens"], 471 + 756)
        self.assertEqual(
            RACE_START_FRAME + round(m["mac"]["01-title-card"]["nakkash"]["cold_s"] * FPS),
            38,
        )

    def test_custom_results_file_parsing(self) -> None:
        mac, linux = load_results_pair(None, None)
        mac["summary"]["nakkash"]["01-title-card"]["cold"]["wall_s"]["median"] = 0.500
        with tempfile.TemporaryDirectory() as tmp:
            p_mac = pathlib.Path(tmp) / "mac.json"
            p_lin = pathlib.Path(tmp) / "lin.json"
            p_mac.write_text(json.dumps(mac), encoding="utf-8")
            p_lin.write_text(json.dumps(linux), encoding="utf-8")
            rendered = generate_all(p_mac, p_lin)
            self.assertIn("0.50 s", rendered["launch-film-4k.json"])
            self.assertIn("DONE · 0.50 s", rendered["comparison-race-4k.json"])

    def test_deterministic_generation_and_sizes(self) -> None:
        a = generate_all()
        b = generate_all()
        self.assertEqual(a, b)
        launch = json.loads(a["launch-film-4k.json"])
        race = json.loads(a["comparison-race-4k.json"])
        vert = json.loads(a["comparison-split-vertical.json"])
        self.assertEqual((launch["size"], launch["fps"]), ("3840x2160", 30))
        self.assertEqual((race["size"], race["fps"]), ("3840x2160", 30))
        self.assertEqual((vert["size"], vert["fps"]), ("1080x1920", 30))

    def test_d18_and_builtin_font_constraints(self) -> None:
        # Constructed without embedding banned literals in source.
        banned_terms = (
            "ad" + "obe",
            "after " + "effects",
            "after" + "effects",
            "prem" + "iere",
            "photo" + "shop",
            "/User" + "s/",
        )
        competitors = ("remo" + "tion", "hyper" + "frames", "ffm" + "peg", "chrom" + "ium")
        outputs = generate_all()
        for name, text in outputs.items():
            low = text.lower()
            for term in banned_terms:
                self.assertNotIn(term, low, f"{name} leaked D18/path term {term!r}")
            doc = json.loads(text)
            fonts = re.findall(r'"font"\s*:\s*"([^"]+)"', text)
            self.assertTrue(fonts, f"{name} should declare Inter Variable fonts")
            for f in fonts:
                self.assertTrue(f.startswith("Inter Variable"), f"unexpected font {f!r} in {name}")
            self.assertNotIn("image", json.dumps(doc))
            self.assertNotIn("video", json.dumps(doc))
        launch_low = outputs["launch-film-4k.json"].lower()
        for comp in competitors:
            self.assertNotIn(comp, launch_low, f"launch-film-4k.json must not name {comp!r}")


def main() -> int:
    parser = argparse.ArgumentParser(description="Generate Wave 4 launch showcase scenes.")
    parser.add_argument("--write", action="store_true", help="Write generated JSON files to --out-dir.")
    parser.add_argument("--check-sync", action="store_true", help="Verify checked-in JSON matches generator output.")
    parser.add_argument("--test", action="store_true", help="Run embedded unit tests.")
    parser.add_argument("--mac-results", type=pathlib.Path, default=None, help="Path to macOS results.json.")
    parser.add_argument("--linux-results", type=pathlib.Path, default=None, help="Path to Linux results.json.")
    parser.add_argument(
        "--out-dir",
        type=pathlib.Path,
        default=pathlib.Path(__file__).resolve().parent,
        help="Target showcase directory.",
    )
    args = parser.parse_args()

    if args.test:
        suite = unittest.defaultTestLoader.loadTestsFromTestCase(GeneratorTests)
        res = unittest.TextTestRunner(verbosity=2).run(suite)
        if not res.wasSuccessful():
            return 1

    if not (args.write or args.check_sync or args.test):
        parser.print_help()
        return 1

    generated = generate_all(args.mac_results, args.linux_results)

    if args.write:
        args.out_dir.mkdir(parents=True, exist_ok=True)
        for name, content in generated.items():
            (args.out_dir / name).write_text(content, encoding="utf-8")
            print(f"wrote {args.out_dir / name} ({len(content)} bytes)")

    if args.check_sync:
        mismatches: List[str] = []
        for name, expected in generated.items():
            target = args.out_dir / name
            if not target.is_file() or target.read_text(encoding="utf-8") != expected:
                mismatches.append(str(target))
        if mismatches:
            print(f"out of sync: {', '.join(mismatches)}", file=sys.stderr)
            return 1
        print(f"sync ok: {len(generated)} showcase files match generator output")

    return 0


if __name__ == "__main__":
    raise SystemExit(main())
