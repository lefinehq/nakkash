#!/usr/bin/env python3
"""Grainy gradient backgrounds with nakkash: original designs, edited end to end into seamless loops.

A design is drawn from a seed by design.py (a dark bowl ringed by spun luminous bands, broad sweeping arcs, or a
folded two-lobed bowl, over a ramp background and a lens-warped light, with glow, drifting clouds and fine grain). Ten picked
seeds are the named looks "01".."10"; "d<seed>" draws any other. rays.py draws a second style, light rays bursting
from a vanishing point: "r01".."r10" are picked, "rd<seed>" draws any other. edge.py draws a third, light seeping
in from the frame's edges over near-black: "e01".."e10", or "ed<seed>". This tool turns a look into an ordinary nakkash
scene, which can be edited further by hand or by an agent:

    python3 gradbg.py describe 03                        # what a look is made of: comps, layers, colour slots
    python3 gradbg.py make recipe.json -o out.json       # a recipe = look + edits (keys below)
    python3 gradbg.py make --look d812 --palette ember --size 1080x1920 --dur 12 -o out.json
    python3 gradbg.py random 6 --seed 40 --out-dir out/  # new combinations, each with its recipe

Recipe keys (all optional):
  look     "01".."10" (picked designs), "d<seed>" (any design); `family` (bowl, sweep, fold) and `key` (bright,
           moody) steer a "d" design; "r01".."r10" / "rd<seed>" light rays, with `family` (burst, fan, dawn)
           and `key` (dark, light); "e01".."e10" / "ed<seed>" edge glows, with `family` (horizon,
           eclipse, corner, side) and `key` (night, dusk)
  size, fps, dur, seed
  palette  a name from PALETTES (moves each colour slot's hue, keeps the design's lightness and chroma),
           {"hues": [dark_hue, bright_hue], "chroma": 1.0} in OKLCH degrees, or {"<slot>": "#hex"} for exact slots
  motion   how far things travel (0 still, 1, 2 lively); flow: how much shapes bend (0-2, default 0.6);
           shimmer: a fast wiggle of the spin centres (0-1, default 0)
  spread   how open the middle is, for text (0-1, default 0.6); cloud: soft drifting cloud light (0-1, default 0.7)
  turn, focus, zoom, flip   framing: portrait sizes turn the design 90 deg by default
  grain    noise in % (default 2)
  borrow   ["05", ...]: add other looks' form layers on top (their slots come along, suffixed)
  forms    {"<layer id or form comp id>": {"rotate": d, "scale": s, "offset": [x, y], "opacity": o}}
Every movement is periodic in `dur`, so outputs loop seamlessly.
"""
import argparse
import copy
import json
import math
import os
import random
import re
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
SRC_W, SRC_H = 3840, 2160

# hue pairs in OKLCH degrees: dark slots take the first, bright slots the second
PALETTES = {
    "violet": {"hues": [305, 330]}, "aurora": {"hues": [255, 195]}, "ember": {"hues": [30, 55]},
    "rose": {"hues": [350, 15]}, "lime": {"hues": [140, 120]}, "glacier": {"hues": [245, 230], "chroma": 0.7},
    "solar": {"hues": [45, 80]}, "teal": {"hues": [200, 175]}, "ocean": {"hues": [265, 225]},
    "mono": {"hues": [260, 260], "chroma": 0.08}, "copper": {"hues": [40, 60], "chroma": 0.7},
    "dusk": {"hues": [285, 25]},
}

# the picked designs: seed and the palette they were picked in ("r" looks keep their own colours)
CURATED = {"01": (2, "violet"), "02": (3, "ocean"), "03": (5, "teal"), "04": (7, "dusk"), "05": (10, "violet"),
           "06": (12, "glacier"), "07": (15, "ocean"), "08": (16, "dusk"), "09": (18, "rose"), "10": (19, "violet")}
# the other styles' picked designs: look -> seed. Light rays (rays.py) and edge glows (edge.py).
RAYS = {f"r{i + 1:02d}": s for i, s in enumerate([22, 8, 3, 25, 13, 10, 41, 38, 15, 43])}
EDGES = {f"e{i + 1:02d}": s for i, s in enumerate([18, 4, 14, 10, 22, 40, 7, 50, 11, 5])}
# style module -> (picked looks, prefix of any seed)
STYLES = {"rays": (RAYS, "rd"), "edge": (EDGES, "ed")}


# --- looks ----------------------------------------------------------------------------------------------------
def style_of(look):
    """(style module name, seed) for a light-ray or edge-glow look, else None (a glow look)."""
    look = str(look)
    for name, (picked, prefix) in STYLES.items():
        if look in picked:
            return name, picked[look]
        if look.startswith(prefix) and look[len(prefix):].isdigit():
            return name, int(look[len(prefix):])
    return None


def style_module(look):
    st = style_of(look)
    return __import__(st[0]) if st else None


def load(look, family=None, key=None, spread=0.6, cloud=0.7, portrait=False):
    """A look as a scene: "01".."10", "r01".."r10" and "e01".."e10" are the picked designs; "d<seed>", "rd<seed>"
    and "ed<seed>" draw any glow, light-ray or edge-glow design."""
    look = str(look)
    if look.isdigit():
        look = f"{int(look):02d}"
    if style_of(look):
        name, seed = style_of(look)
        s = __import__(name).design(seed, family=family, key=key, spread=spread, portrait=portrait)
        s["_meta"] = s.pop("meta")  # family and key: marks a style drawn per orientation, dropped before writing
        return s
    import design
    if look not in CURATED and not (look.startswith("d") and look[1:].isdigit()):
        raise SystemExit(f"unknown look {look!r}: use 01..10, d<seed>, r01..r10, rd<seed>, e01..e10 or ed<seed>")
    seed = CURATED[look][0] if look in CURATED else int(look[1:])
    s = design.design(seed, family=family, key=key, spread=spread, cloud=cloud)
    pad_forms(s)
    return s


PAD = 600  # px at 4K around each form comp, so turning and breathing forms never show the comp's clip edge


def pad_forms(s):
    """Grow every form comp by PAD on each side (contents shifted in), keeping the layer that shows it in place.
    Forms run past the frame and would be clipped there; padded, they continue when they move."""
    cc = s["comps"][color_comp(s)]
    for l in cc["layers"]:
        c = s["comps"].get(l.get("comp"))
        if not c or c.get("padded"):
            continue
        w, h = map(int, c["size"].split("x"))
        c["size"], c["padded"] = f"{w + 2 * PAD}x{h + 2 * PAD}", PAD
        for inner in c["layers"]:
            p = inner.get("position", [w / 2, h / 2])
            inner["position"] = [p[0] + PAD, p[1] + PAD]
            for k in (inner.get("anim") or {}).get("position", []):
                v = k["v"] if isinstance(k, dict) else k[1]
                v[0] += PAD
                v[1] += PAD
        a = l.get("anchor", [w / 2, h / 2])
        l["anchor"] = [a[0] + PAD, a[1] + PAD]
        for f in l.get("fx", []):
            if isinstance(f.get("center"), list):
                f["center"] = [f["center"][0] + PAD, f["center"][1] + PAD]
            for k in (f.get("anim") or {}).get("center", []):
                v = k["v"] if isinstance(k, dict) else k[1]
                v[0] += PAD
                v[1] += PAD


def color_comp(scene):
    """The composition that holds a design's layers and is shown by the root layer."""
    return scene["layers"][0]["comp"]


def holders(scene):
    return [scene] + list(scene["comps"].values())


def all_slots(scene):
    out = {}
    for h in holders(scene):
        for k, v in (h.get("slots") or {}).items():
            out.setdefault(k, v)
    return out


def set_slot(scene, name, value):
    for h in holders(scene):
        if name in (h.get("slots") or {}):
            h["slots"][name].update(value)


def describe(look):
    s = load(look)
    cc = color_comp(s)
    print(f"look {look}: colour comp {cc}")
    for l in s["comps"][cc]["layers"]:
        fx = [next(iter(f)) for f in l.get("fx", [])]
        kind = "comp " + l["comp"] if l.get("comp") else "adjust" if l.get("adjust") else "shapes/rect"
        print(f"  {l['id']:<14} {kind:<22} fx={fx}")
    cols = {k: v for k, v in all_slots(s).items() if "color" in v and k != "background"}
    Ls = sorted(to_oklch(v["color"])[0] for v in cols.values())
    mid = Ls[len(Ls) // 2] if Ls else 0
    for k, v in all_slots(s).items():
        if "color" in v:
            role = "ground" if k == "background" else "bright" if to_oklch(v["color"])[0] >= mid else "dark"
            print(f"  slot {k:<16} {hexc(v['color'])}  {role:<6}  {v.get('label', '')}")
        else:
            print(f"  slot {k:<16} {v.get('number')}  {v.get('label', '')}")


# --- colour (OKLCH) ---------------------------------------------------------------------------------------------
def _to_linear(c):
    return c / 12.92 if c <= 0.04045 else ((c + 0.055) / 1.055) ** 2.4


def _to_gamma(c):
    c = max(0.0, min(1.0, c))
    return 12.92 * c if c <= 0.0031308 else 1.055 * c ** (1 / 2.4) - 0.055


def to_oklch(rgb):
    r, g, b = (_to_linear(c) for c in rgb[:3])
    l = (0.4122214708 * r + 0.5363325363 * g + 0.0514459929 * b) ** (1 / 3)
    m = (0.2119034982 * r + 0.6806995451 * g + 0.1073969566 * b) ** (1 / 3)
    s = (0.0883024619 * r + 0.2817188376 * g + 0.6299787005 * b) ** (1 / 3)
    L = 0.2104542553 * l + 0.7936177850 * m - 0.0040720468 * s
    A = 1.9779984951 * l - 2.4285922050 * m + 0.4505937099 * s
    B = 0.0259040371 * l + 0.7827717662 * m - 0.8086757660 * s
    return L, math.hypot(A, B), math.degrees(math.atan2(B, A)) % 360


def from_oklch(L, C, H):
    A, B = C * math.cos(math.radians(H)), C * math.sin(math.radians(H))
    l = (L + 0.3963377774 * A + 0.2158037573 * B) ** 3
    m = (L - 0.1055613458 * A - 0.0638541728 * B) ** 3
    s = (L - 0.0894841775 * A - 1.2914855480 * B) ** 3
    r = 4.0767416621 * l - 3.3077115913 * m + 0.2309699292 * s
    g = -1.2684380046 * l + 2.6097574011 * m - 0.3413193965 * s
    b = -0.0041960863 * l - 0.7034186147 * m + 1.7076147010 * s
    return [round(_to_gamma(x), 6) for x in (r, g, b)] + [1]


def fit(L, C, H):
    """Lower chroma until the colour is inside sRGB, so hues never clip into a different colour."""
    for _ in range(30):
        A, B = C * math.cos(math.radians(H)), C * math.sin(math.radians(H))
        l, m, s = ((L + 0.3963377774 * A + 0.2158037573 * B) ** 3, (L - 0.1055613458 * A - 0.0638541728 * B) ** 3,
                   (L - 0.0894841775 * A - 1.2914855480 * B) ** 3)
        rgb = (4.0767416621 * l - 3.3077115913 * m + 0.2309699292 * s,
               -1.2684380046 * l + 2.6097574011 * m - 0.3413193965 * s,
               -0.0041960863 * l - 0.7034186147 * m + 1.7076147010 * s)
        if all(-1e-4 <= x <= 1.0001 for x in rgb):
            break
        C *= 0.92
    return from_oklch(L, C, H)


def hexc(c):
    return "#" + "".join(f"{round(max(0, min(1, x)) * 255):02X}" for x in c[:3])


def rgba(hx):
    hx = hx.lstrip("#")
    return [round(int(hx[i:i + 2], 16) / 255, 6) for i in (0, 2, 4)] + [1]


def apply_palette(scene, palette):
    if isinstance(palette, str) and palette.startswith("#"):
        return apply_brand(scene, palette)
    if isinstance(palette, str):
        if palette not in PALETTES:
            raise SystemExit(f"unknown palette {palette!r}: use one of {' '.join(PALETTES)}, a #hex brand colour, "
                             "or a JSON object")
        palette = PALETTES[palette]
    if "hues" not in palette:  # exact slots
        for k, v in palette.items():
            set_slot(scene, k, {"color": rgba(v)})
        return
    h0, h1 = palette["hues"]
    cs = palette.get("chroma", 1.0)
    slots = {k: v for k, v in all_slots(scene).items() if "color" in v and k != "background"}
    Ls = [to_oklch(v["color"])[0] for v in slots.values()]
    lo, hi = min(Ls), max(Ls)
    for k, v in slots.items():
        L, C, _ = to_oklch(v["color"])
        u = 0 if hi - lo < 1e-6 else (L - lo) / (hi - lo)
        H = h0 + (((h1 - h0 + 180) % 360) - 180) * u
        # near-black and grey slots stay neutral; coloured slots keep their chroma (a grey design gets a tint)
        C2 = (C if C > 0.03 else 0.10 * min(1, L / 0.3)) * cs
        set_slot(scene, k, {"color": fit(L, C2, H)})


def apply_brand(scene, hx):
    """One brand colour: the brightest colour slots (the top third) take it exactly; every other colour slot takes
    the brand's hue at its own lightness, with the brand's chroma scaled by how colourful the slot was."""
    bL, bC, bH = to_oklch(rgba(hx))
    slots = {k: v for k, v in all_slots(scene).items() if "color" in v and k != "background"}
    order = sorted(slots, key=lambda k: to_oklch(slots[k]["color"])[0], reverse=True)
    top = set(order[:max(1, len(order) // 3)])
    for k, v in slots.items():
        if k in top:
            set_slot(scene, k, {"color": rgba(hx)})
            continue
        L, C, _ = to_oklch(v["color"])
        set_slot(scene, k, {"color": fit(L, max(C, 0.04) / 0.2 * bC if C > 0.03 else 0.25 * bC, bH)})


# --- time and motion --------------------------------------------------------------------------------------------
def loop_noise(frames, rate_hz, fps, amp, rng, step=2):
    """A smooth wander with period `frames`: three harmonics near `rate_hz`, each a whole number of cycles.
    Amplitude matches a classic `.aep` wiggle of the same size (its std is about amp/2.2)."""
    base = max(1, round(rate_hz * frames / fps))
    parts = [(base, 0.6), (max(1, base // 2 + 1), 0.3), (base * 2 + 1, 0.1)]
    ph = [rng.uniform(0, math.tau) for _ in parts]
    return [(t, amp * sum(w * math.sin(math.tau * n * t / frames + p) for (n, w), p in zip(parts, ph)))
            for t in range(0, frames + 1, step)]


def first(keys):
    return keys[0]["v"] if isinstance(keys[0], dict) else keys[0][1]


def cycles(dur, period):
    """Whole cycles in the loop closest to a wanted period (s), at least one: keeps every motion periodic."""
    return max(1, round(dur / period))


def orbit(frames, n, rx, ry, ph, sign, step=2, tempo=0.0, tempo_ph=0.0):
    """Offsets on an ellipse, n turns per loop. `tempo` (0-0.9) makes the speed ebb and surge once per loop
    (speed x (1 - tempo .. 1 + tempo)) without ever stopping or reversing; layers that share `tempo_ph` surge
    together, like one breath."""
    out = []
    for t in range(0, frames + 1, step):
        u = t / frames
        a = sign * (math.tau * n * u + tempo * n * math.sin(math.tau * u + tempo_ph)) + ph
        out.append((t, rx * math.cos(a), ry * math.sin(a)))
    return out


def warp(layer, frames, dur, motion, rng, size, amount, sign, at=0, complexity=1.0):
    """Turbulent Displace on the layer, its noise field carried round a circle once per loop: the shape bends
    and undulates like liquid and comes back exactly. Size and amount are px at 4K."""
    if amount <= 0 or not motion:
        return
    r = size * 0.9
    path = orbit(frames, cycles(dur, 14), r, r, rng.uniform(0, math.tau), sign, step=2)
    fx = {"turbulent-displace": round(amount * motion, 1), "size": size, "complexity": complexity,
          "displacement": "turbulent-smoother", "pinning": "none", "seed": rng.randint(1, 999),
          "anim": {"offset": [[t, [round(SRC_W / 2 + x, 2), round(SRC_H / 2 + y, 2)], "linear"] for t, x, y in path]}}
    layer.setdefault("fx", []).insert(at, fx)


def retime(scene, dur, fps, motion, rng, shimmer=0.0):
    """Set the duration everywhere and animate the spin centres and glow radii.

    A fast random wiggle of the spin centre reads as a nervous shimmer: most of its motion energy is above
    0.5 Hz and it flips direction every few frames. Here the spin centre travels a slow ellipse (one turn per
    ~12 s, 260 px at 4K, so the band's light sweeps round smoothly) and the glow breathes once per ~8 s.
    `shimmer` (0-1) adds a fast loopable wiggle on top if that texture is wanted."""
    frames = int(round(dur * fps))
    scene["fps"] = fps
    for c in scene["comps"].values():
        c["dur"] = f"{dur}s"
        for l in c["layers"]:
            for f in l.get("fx", []):
                an = f.get("anim") or {}
                if "center" in an:
                    c0 = first(an["center"])
                    r = 260 * motion
                    path = orbit(frames, cycles(dur, 12), r, r * rng.uniform(0.6, 0.9), rng.uniform(0, math.tau),
                                 rng.choice([-1, 1]))
                    if shimmer:
                        xs, ys = (loop_noise(frames, 1.2, fps, 70 * shimmer, rng) for _ in range(2))
                        path = [(t, x + xs[k][1], y + ys[k][1]) for k, (t, x, y) in enumerate(path)]
                    an["center"] = [[t, [round(c0[0] + x, 2), round(c0[1] + y, 2)], "linear"] for t, x, y in path]
                if "radius" in an:
                    r0, n, ph = first(an["radius"]), cycles(dur, 8), rng.uniform(0, math.tau)
                    an["radius"] = [[t, round(r0 + 30 * motion * math.sin(math.tau * n * t / frames + ph), 2), "linear"]
                                    for t in range(0, frames + 1, 3)]
    return frames


def _point(scene, v):
    """A point value, or the value of the slot it names."""
    if isinstance(v, str) and v.startswith("$"):
        v = all_slots(scene).get(v[1:], {}).get("point") or all_slots(scene).get(v[1:], {}).get("value")
    return v if isinstance(v, list) and len(v) == 2 and all(isinstance(x, (int, float)) for x in v) else None


def liquid(scene, layer, frames, dur, motion, rng, sign):
    """Flow inside a layer, not just of it: the lens centre travels a slow ellipse, so the bowl bends like
    liquid, and the ramp's two ends circle in opposite phase, so the colour slides across the light."""
    for f in layer.get("fx", []):
        an = None
        if "lens" in f and _point(scene, f.get("center")):
            c0, r = _point(scene, f["center"]), 240 * motion
            path = orbit(frames, cycles(dur, 14), r, r * 0.55, rng.uniform(0, math.tau), sign)
            an = f.setdefault("anim", {})
            an["center"] = [[t, [round(c0[0] + x, 2), round(c0[1] + y, 2)], "linear"] for t, x, y in path]
        if "ramp" in f and _point(scene, f.get("start")) and _point(scene, f.get("end")):
            a, b, r, ph = _point(scene, f["start"]), _point(scene, f["end"]), 420 * motion, rng.uniform(0, math.tau)
            n = cycles(dur, 18)
            an = f.setdefault("anim", {})
            for key, p, d in (("start", a, 0), ("end", b, math.pi)):
                an[key] = [[t, [round(p[0] + x, 2), round(p[1] + y, 2)], "linear"]
                           for t, x, y in orbit(frames, n, r, r * 0.6, ph + d, sign)]


def drift(scene, frames, motion, rng, flow=1.0, cloud=0.0):
    """Slow, continuous flow, read as one current: every form comp orbits its place in the same direction at its
    own speed and size (depth), turns a little and breathes; all speeds ebb and surge together once per loop
    (tempo); the bowl drifts against the current, slower. On top, `flow` bends the shapes themselves: Turbulent
    Displace on each form (before its spin blur, so the luminous rim undulates) and on the bowl. Nothing stops or
    reverses; everything is periodic in the loop."""
    if not motion:
        return
    dur = frames / scene["fps"]
    sign, tph = rng.choice([-1, 1]), rng.uniform(0, math.tau)
    forms = [l for l in scene["comps"][color_comp(scene)]["layers"] if l.get("comp")]
    for l in scene["comps"][color_comp(scene)]["layers"]:
        ph = rng.uniform(0, math.tau)
        an = l.setdefault("anim", {})
        p0 = l.get("position", [SRC_W / 2, SRC_H / 2])
        if l.get("comp"):
            depth = (forms.index(l) + 1) / len(forms)  # later forms sit nearer: larger, quicker orbits
            n = cycles(dur, 16 - 5 * depth)
            r = (130 + 110 * depth) * motion
            path = orbit(frames, n, r, r * 0.62, ph, sign, tempo=0.45, tempo_ph=tph + 0.4 * depth)
            an["position"] = [[t, [round(p0[0] + x, 2), round(p0[1] + y, 2)], "linear"] for t, x, y in path]
            turn, breath, r0, s0 = (2.5 + 2 * depth) * motion, 0.03 * motion, l.get("rotate", 0), l.get("scale") or [1, 1]
            an["rotate"] = [[t, round(r0 + turn * math.sin(math.tau * t / frames + ph), 3), "linear"]
                            for t in range(0, frames + 1, 2)]
            an["scale"] = [[t, [round(s0[0] * q, 5), round(s0[1] * q, 5)], "linear"] for t in range(0, frames + 1, 2)
                           for q in [1 + breath * math.sin(math.tau * t / frames + tph)]]
            # with cloud, finer octaves make the bands' edges billow instead of bending as one smooth curve
            warp(l, frames, dur, motion, rng, size=1000 - 300 * cloud, amount=35 * flow + 25 * cloud, sign=sign,
                 complexity=round(1 + 2.5 * cloud, 2))
        elif l["id"] == "element":
            path = orbit(frames, cycles(dur, 20), 110 * motion, 55 * motion, ph, -sign, tempo=0.45, tempo_ph=tph)
            an["position"] = [[t, [round(p0[0] + x, 2), round(p0[1] + y, 2)], "linear"] for t, x, y in path]
            liquid(scene, l, frames, dur, motion, rng, sign)
            warp(l, frames, dur, motion, rng, size=1000, amount=45 * flow, sign=-sign)
        if l["id"] in ("clouds", "cloud-light"):
            # the cloud field drifts on a circle, a whole turn per loop: clouds pass and come back exactly
            f = l["fx"][0]
            r = 520 * motion
            f.setdefault("anim", {})["offset"] = [
                [t, [round(f["offset"][0] + x, 2), round(f["offset"][1] + y, 2)], "linear"]
                for t, x, y in orbit(frames, cycles(dur, 24), r, r * 0.6, rng.uniform(0, math.tau), -sign)]
        if l["id"] == "background":
            liquid(scene, l, frames, dur, motion, rng, -sign)
        if not an:
            l.pop("anim")


# --- composition edits ------------------------------------------------------------------------------------------
def _rename_slots(obj, names, tag):
    s = json.dumps(obj)
    for k in sorted(names, key=len, reverse=True):
        s = re.sub(r'"\$' + re.escape(k) + r'([ "])', lambda m: f'"${k}-{tag}{m.group(1)}', s)
    return json.loads(s)


def borrow(scene, other_look, tag):
    """Copy another look's form layers (their comps and colour slots too) on top of this look's forms."""
    o = load(other_look)
    occ = o["comps"][color_comp(o)]
    cc = scene["comps"][color_comp(scene)]
    names = set(all_slots(o)) - {"duration"}
    for k in names:
        scene.setdefault("slots", {})[f"{k}-{tag}"] = copy.deepcopy(all_slots(o)[k])
    at = next(i for i, x in enumerate(cc["layers"]) if x["id"] == "noise")
    for l in occ["layers"]:
        if not l.get("comp"):
            continue
        new = f"{l['comp']}-{tag}"
        scene["comps"][new] = _rename_slots(o["comps"][l["comp"]], names, tag)
        nl = _rename_slots(l, names, tag)
        nl["id"], nl["comp"] = f"{l['id']}-{tag}", new
        cc["layers"].insert(at, nl)
        at += 1


def edit_forms(scene, edits):
    for l in scene["comps"][color_comp(scene)]["layers"]:
        e = edits.get(l["id"]) or (edits.get(l["comp"]) if l.get("comp") else None)
        if not e:
            continue
        if "rotate" in e:
            l["rotate"] = l.get("rotate", 0) + e["rotate"]
        if "scale" in e:
            s = l.get("scale") or [1, 1]
            l["scale"] = [s[0] * e["scale"], s[1] * e["scale"]]
        if "offset" in e:
            p = l.get("position", [SRC_W / 2, SRC_H / 2])
            l["position"] = [p[0] + e["offset"][0], p[1] + e["offset"][1]]
        if "opacity" in e:
            l["opacity"] = e["opacity"]


def reframe(scene, W, H, focus, zoom, flip, turn):
    """Fit the 16:9 design to W x H: turned by `turn` degrees (90 makes it a 9:16 design), cover-scaled times
    zoom, the focus point (design fractions) in the middle, clamped so the design always covers the frame."""
    root = scene["layers"][0]
    sw, sh = map(int, scene["size"].split("x"))  # the design's own canvas: 3840x2160, or 2160x3840 for portrait rays
    dw, dh = (sh, sw) if turn % 180 else (sw, sh)
    s = max(W / dw, H / dh) * zoom
    ox, oy = (focus[0] - 0.5) * sw * (-1 if flip else 1), (focus[1] - 0.5) * sh
    a = math.radians(turn)
    rx, ry = ox * math.cos(a) - oy * math.sin(a), ox * math.sin(a) + oy * math.cos(a)
    hw, hh = dw * s / 2, dh * s / 2
    root["anchor"] = [sw / 2, sh / 2]
    root["position"] = [round(min(max(W / 2 - rx * s, W - hw), hw), 2), round(min(max(H / 2 - ry * s, H - hh), hh), 2)]
    root["scale"] = [round(-s if flip else s, 6), round(s, 6)]
    if turn:
        root["rotate"] = turn
    scene["size"] = f"{W}x{H}"


def make(recipe):
    r = {"look": "01", "size": "1920x1080", "fps": 30, "dur": 12, "seed": 1, "motion": 1.0, "focus": [0.5, 0.5],
         "zoom": 1.0, "flip": False, **recipe}
    rng = random.Random(r["seed"])
    W, H = map(int, r["size"].split("x"))
    scene = load(r["look"], r.get("family"), r.get("key"), r.get("spread", 0.6), r.get("cloud", 0.7),
                 portrait=H > W * 1.2)
    if not r.get("palette") and str(r["look"]) in CURATED:
        r["palette"] = CURATED[str(r["look"])][1]
    for i, other in enumerate(r.get("borrow") or []):
        borrow(scene, other, f"b{i}")
    if r.get("palette"):
        apply_palette(scene, r["palette"])
    if r.get("forms"):
        edit_forms(scene, r["forms"])
    if r.get("grain") is not None:
        set_slot(scene, "noise", {"number": r["grain"] / 100})
    frames = retime(scene, r["dur"], r["fps"], r["motion"], rng, r.get("shimmer", 0.0))
    if style_module(r["look"]):
        style_module(r["look"]).animate(scene, frames, r["motion"], rng, r.get("flow", 0.6), orbit, cycles)
    else:
        drift(scene, frames, r["motion"], rng, r.get("flow", 0.6), r.get("cloud", 0.7))
    W, H = map(int, r["size"].split("x"))
    if scene.pop("_meta", None):
        turn = r.get("turn", 0)  # ray and edge designs are drawn on a portrait canvas for portrait frames: never turned
    else:
        turn = r.get("turn", 90 if H > W * 1.2 else 0)  # portrait frames get the design turned, not a narrow crop
    reframe(scene, W, H, r["focus"], r["zoom"], r["flip"], turn)
    set_slot(scene, "duration", {"number": r["dur"]})
    scene["dur"] = f"{r['dur']}s"
    for c in scene["comps"].values():
        c.pop("padded", None)
    scene.pop("_meta", None)
    # a background bleeds past the frame on purpose: the check's offscreen and unsafe-area rules don't apply to it
    scene["layers"][0]["check"] = {"offscreen": "intended", "unsafe": "intended"}
    return scene


def random_recipe(seed, size):
    rng = random.Random(seed)
    look = rng.choice([*CURATED, f"d{rng.randint(100, 9999)}", f"d{rng.randint(100, 9999)}",
                       *RAYS, f"rd{rng.randint(100, 9999)}", f"rd{rng.randint(100, 9999)}",
                       *EDGES, f"ed{rng.randint(100, 9999)}", f"ed{rng.randint(100, 9999)}"])
    rec = {"name": f"look{look}-{seed}", "look": look, "seed": seed, "size": size,
           "palette": rng.choice([None, "violet", "aurora", "rose", "ocean", "teal", "dusk", "ember", "glacier", "solar"]),
           "motion": rng.choice([0.8, 1.0, 1.3]), "flip": rng.random() < 0.4, "grain": rng.choice([1.5, 2, 3])}
    if style_of(look):
        rec["palette"] = rng.choice([None, None, rec.get("palette")])
    elif rng.random() < 0.25:
        rec["borrow"] = [rng.choice(list(CURATED))]
    return {k: v for k, v in rec.items() if v is not None}


def parse_palette(p):
    """A palette as given on the command line: a name, a #hex brand colour, or a JSON object."""
    p = p.strip()
    return json.loads(p) if p.startswith("{") else p


def sheet(looks, cell, cols, out, extra):
    """Many looks in one scene, a grid of cells, each look still at frame 0; rendered with nakkash to one PNG."""
    import shutil
    import subprocess
    import tempfile
    cw, ch = map(int, cell.split("x"))
    rows = math.ceil(len(looks) / cols)
    sc = {"nakkash": 1, "size": f"{cw * cols}x{ch * rows}", "fps": 30, "dur": "1s", "bg": "#000000", "slots": {},
          "comps": {}, "layers": []}
    for i, look in enumerate(looks):
        one = make({**extra, "look": look, "size": cell, "motion": 0, "dur": 1})
        tag = f"c{i}"
        names = set(one.get("slots", {}))
        for c in one["comps"].values():
            names |= set(c.get("slots", {}))
        one = _rename_slots(one, names, tag)
        for k in names:
            v = one.get("slots", {}).get(k) or next(c["slots"][k] for c in one["comps"].values() if k in c.get("slots", {}))
            sc["slots"][f"{k}-{tag}"] = v
        ren = {n: f"{n}-{tag}" for n in one["comps"]}
        for c in one["comps"].values():
            c.pop("slots", None)
            for l in c["layers"]:
                if l.get("comp") in ren:
                    l["comp"] = ren[l["comp"]]
        for l in one["layers"]:
            l["comp"] = ren[l["comp"]]
        sc["comps"].update({ren[n]: c for n, c in one["comps"].items()})
        sc["comps"][f"cell-{tag}"] = {"size": cell, "dur": "1s", "layers": one["layers"]}
        sc["layers"].append({"id": f"cell-{tag}", "comp": f"cell-{tag}", "anchor": [0, 0],
                             "position": [(i % cols) * cw, (i // cols) * ch]})
        print(f"cell {i + 1}: row {i // cols + 1}, column {i % cols + 1}: {look}")
    nk = os.environ.get("NAKKASH", "nakkash")
    with tempfile.TemporaryDirectory() as tmp:
        scene = Path(tmp) / "sheet.json"
        scene.write_text(json.dumps(sc))
        subprocess.run([nk, "render", str(scene), "--frame", "0", "--out", tmp], check=True, stdout=subprocess.DEVNULL)
        Path(out).parent.mkdir(parents=True, exist_ok=True)
        shutil.move(str(Path(tmp) / "frame-00000.png"), out)
    print(out)


def main():
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    sub = ap.add_subparsers(dest="cmd", required=True)
    sub.add_parser("describe").add_argument("look")
    m = sub.add_parser("make")
    m.add_argument("recipe", nargs="?")
    m.add_argument("-o", "--out", required=True)
    for k in ("look", "palette", "size", "family", "key"):
        m.add_argument(f"--{k}")
    for k in ("dur", "motion", "flow", "spread", "cloud", "shimmer", "zoom", "grain"):
        m.add_argument(f"--{k}", type=float)
    m.add_argument("--seed", type=int)
    sh = sub.add_parser("sheet", help="render many looks, still, into one PNG grid")
    sh.add_argument("looks", nargs="+", help='looks, or a seed range like "d1-24" / "rd1-24"')
    sh.add_argument("--cell", default="480x270")
    sh.add_argument("--cols", type=int, default=6)
    sh.add_argument("--palette")
    sh.add_argument("--family")
    sh.add_argument("--key")
    sh.add_argument("-o", "--out", required=True)
    rd = sub.add_parser("random")
    rd.add_argument("n", type=int)
    rd.add_argument("--seed", type=int, default=0)
    rd.add_argument("--size", default="1920x1080")
    rd.add_argument("--out-dir", default=".")
    a = ap.parse_args()
    if a.cmd == "describe":
        describe(a.look)
    elif a.cmd == "sheet":
        looks = []
        for x in a.looks:
            m = re.fullmatch(r"(r?d|ed)(\d+)-(\d+)", x)
            looks += [f"{m.group(1)}{n}" for n in range(int(m.group(2)), int(m.group(3)) + 1)] if m else [x]
        extra = {k: getattr(a, k) for k in ("palette", "family", "key") if getattr(a, k)}
        if "palette" in extra:
            extra["palette"] = parse_palette(extra["palette"])
        sheet(looks, a.cell, a.cols, a.out, extra)
    elif a.cmd == "make":
        path = Path(a.recipe) if a.recipe else None
        if path and not path.exists() and (Path(__file__).resolve().parent / a.recipe).exists():
            path = Path(__file__).resolve().parent / a.recipe  # recipes/... resolves against the skill folder too
        rec = json.loads(path.read_text()) if path else {}
        keys = ("look", "palette", "size", "family", "key", "dur", "motion", "flow", "spread", "cloud", "shimmer", "zoom",
                "grain", "seed")
        rec.update({k: getattr(a, k) for k in keys if getattr(a, k) is not None})
        if isinstance(rec.get("palette"), str):
            rec["palette"] = parse_palette(rec["palette"])
        Path(a.out).parent.mkdir(parents=True, exist_ok=True)
        Path(a.out).write_text(json.dumps(make(rec)))
        print(a.out)
    else:
        out = Path(a.out_dir)
        out.mkdir(parents=True, exist_ok=True)
        for i in range(a.n):
            rec = random_recipe(a.seed + i, a.size)
            (out / f"{rec['name']}.recipe.json").write_text(json.dumps(rec, indent=1))
            (out / f"{rec['name']}.json").write_text(json.dumps(make(rec)))
            print(out / f"{rec['name']}.json")


if __name__ == "__main__":
    main()
