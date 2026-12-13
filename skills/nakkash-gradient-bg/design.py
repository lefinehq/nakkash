"""Original grainy gradient-background designs, drawn from a seed.

The design language:
  background  a full-frame rect, vertical ramp from black to a deep colour, softened by a long directional blur
  element     the light: a U-shaped band hugging the left, right and bottom edges, horizontal ramp, box and
              directional blur, and a very large ball-lens warp near the bottom centre that rounds it
  forms       1-3 comps, each one flat shape (a band around a centre, or a row of thin slivers), with glow and
              posterize; on the comp layer a spin radial blur about a centre slightly off the shape's own, which
              smears it into a soft luminous band
  haze        (with spread) a wide, very soft pool of light over the middle, where text goes
  noise       an adjustment layer of monochrome grain
Every shape is generated (Catmull-Rom curves through seeded points); every colour comes from a hue pair.
The scene keeps readable ids and slots, so gradbg.py's edits and motion, and hand edits, work on it.
"""
import math
import random

W, H = 3840, 2160


# --- curves -----------------------------------------------------------------------------------------------------
def _catmull(points, closed=True, tension=1.0):
    """Cubic Bezier path through the points (Catmull-Rom), as an SVG-like path string."""
    n = len(points)
    seq = points if closed else [points[0]] + points + [points[-1]]
    segs = n if closed else n - 1
    out = [f"M{points[0][0]:.2f},{points[0][1]:.2f}"]
    for i in range(segs):
        if closed:
            p0, p1, p2, p3 = (seq[(i - 1) % n], seq[i], seq[(i + 1) % n], seq[(i + 2) % n])
        else:
            p0, p1, p2, p3 = seq[i], seq[i + 1], seq[i + 2], seq[i + 3]
        c1 = (p1[0] + (p2[0] - p0[0]) / 6 * tension, p1[1] + (p2[1] - p0[1]) / 6 * tension)
        c2 = (p2[0] - (p3[0] - p1[0]) / 6 * tension, p2[1] - (p3[1] - p1[1]) / 6 * tension)
        out.append(f"C{c1[0]:.2f},{c1[1]:.2f} {c2[0]:.2f},{c2[1]:.2f} {p2[0]:.2f},{p2[1]:.2f}")
    return " ".join(out) + (" Z" if closed else "")


def bowl_path(rng):
    """The element: a U-shaped band hugging the frame's left, right and bottom edges (layer origin = frame
    centre). Its walls rise to or past the top, its floor lies near the bottom edge; the dark middle is the bowl,
    which the lens then rounds into an oval. Walls may stop lower on one side for a shallower, tilted bowl."""
    xl, xr = -rng.uniform(1650, 1900), rng.uniform(1650, 1900)
    tl = rng.choice([rng.uniform(-1250, -1050), rng.uniform(-700, 150)])
    tr = rng.choice([rng.uniform(-1250, -1050), rng.uniform(-700, 150)]) if tl < -1000 else rng.uniform(-1250, -1050)
    f1, f2, f3 = rng.uniform(520, 900), rng.uniform(640, 980), rng.uniform(520, 900)
    pts = [(-2000, 1150), (-2000, tl - 60), (xl, tl), (xl + rng.uniform(80, 220), (tl + f1) / 2),
           (xl + rng.uniform(450, 800), f1), (rng.uniform(-500, 500), f2), (xr - rng.uniform(450, 800), f3),
           (xr - rng.uniform(80, 220), (tr + f3) / 2), (xr, tr), (2000, tr - 60), (2000, 1150)]
    top = _catmull(pts[1:-1], closed=False, tension=1.0)
    return f"M-2000.00,1150.00 L{top[1:]} L2000.00,1150.00 Z"


def blob_path(rng, kind):
    """One organic form, about 1000-1400 units across before scaling."""
    if kind == "sliver":  # a thin crescent: points out along one arc and back along a flatter one
        a0, span, r = rng.uniform(0, math.tau), rng.uniform(1.6, 2.6), rng.uniform(520, 760)
        thick = rng.uniform(0.10, 0.22)
        outer = [(r * math.cos(a0 + span * t), r * math.sin(a0 + span * t)) for t in (0, .25, .5, .75, 1)]
        inner = [(r * (1 - thick * math.sin(math.pi * t)) * 0.98 * math.cos(a0 + span * t),
                  r * (1 - thick * math.sin(math.pi * t)) * 0.98 * math.sin(a0 + span * t)) for t in (.8, .5, .2)]
        return _catmull(outer + inner, tension=0.9)
    n = rng.randint(5, 8)
    base = rng.uniform(420, 620)
    pts = []
    for i in range(n):
        a = math.tau * i / n + rng.uniform(-0.25, 0.25)
        r = base * (rng.uniform(0.35, 1.0) if kind == "blob" else rng.uniform(0.75, 1.0))
        pts.append((r * math.cos(a), r * math.sin(a) * (0.55 if kind == "petal" else 1)))
    return _catmull(pts, tension=rng.uniform(0.9, 1.15))


# --- colour -----------------------------------------------------------------------------------------------------
def colours(rng, hues, key):
    """Slot colours from a hue pair, in a deep, low-light range. key 'bright': a lit bowl (one in
    five), 'moody': deep tones whose rims only just glow."""
    from gradbg import fit  # OKLCH -> sRGB with gamut fitting
    h1, h2 = hues
    mid = lambda u: h1 + (((h2 - h1 + 180) % 360) - 180) * u
    if key == "bright":
        el = (fit(0.66, 0.13, mid(0.8)), fit(0.52, 0.16, mid(0.2)))
        acc = [fit(rng.uniform(0.46, 0.56), rng.uniform(0.12, 0.16), mid(rng.uniform(0, 1))) for _ in range(3)]
        glow_threshold = 0.42
    else:
        el = (fit(rng.uniform(0.20, 0.28), 0.07, mid(0.0)), fit(rng.uniform(0.38, 0.48), rng.uniform(0.13, 0.17), mid(0.7)))
        acc = [fit(rng.uniform(0.36, 0.50), rng.uniform(0.12, 0.17), mid(rng.uniform(0, 1))) for _ in range(3)]
        glow_threshold = rng.choice([0.85, 1.0])
    bg = (fit(0.0, 0.0, 0), fit(rng.uniform(0.20, 0.30), rng.uniform(0.07, 0.11), mid(0.1)))
    return bg, el, acc, glow_threshold


# --- the scene --------------------------------------------------------------------------------------------------
def ring_path(rng, c, r_in, span, a0, thick, ox=1.25):
    """A band around centre c: a gently uneven inner edge at about r_in (the rim of the dark bowl, stretched
    ox times wider than tall), `thick` px deep, over `span` radians from a0. Spun about c it becomes a soft,
    luminous section of an oval ring; where the band ends or thins, the background shows through as gradient."""
    n = max(5, int(span / 0.4))
    ph, ph2 = rng.uniform(0, math.tau), rng.uniform(0, math.tau)
    inner, outer = [], []
    for k in range(n + 1):
        a = a0 + span * k / n
        r = r_in * (1 + 0.06 * math.sin(2 * a + ph))
        t = thick * (0.55 + 0.45 * math.sin(math.pi * k / n)) * (1 + 0.25 * math.sin(3 * a + ph2))
        inner.append((c[0] + ox * r * math.cos(a), c[1] + r * math.sin(a)))
        outer.append((c[0] + ox * (r + t) * math.cos(a), c[1] + (r + t) * math.sin(a)))
    return _catmull(inner + outer[::-1], tension=0.9)


def _sliver(rng):
    corner = [rng.choice([rng.uniform(-200, 600), rng.uniform(3200, 4000)]), rng.choice([rng.uniform(-200, 400), rng.uniform(1700, 2300)])]
    d, a = rng.uniform(900, 1600), math.atan2(H / 2 - corner[1], W / 2 - corner[0]) + rng.uniform(-0.8, 0.8)
    return {"kind": "sliver", "pos": corner, "scale": round(rng.uniform(2.2, 3.4), 2),
            "rotate": round(rng.uniform(-180, 180), 1), "path": blob_path(rng, "sliver"), "echoes": rng.choice([1, 3, 4]),
            "centre": [round(corner[0] + d * math.cos(a), 1), round(corner[1] + d * math.sin(a), 1)]}


def _ring(rng, c, r_in, span, start, thick, ox=1.25, jitter=150):
    cc = [c[0] + rng.uniform(-jitter, jitter), c[1] + rng.uniform(-jitter * 0.7, jitter * 0.7)]
    return {"kind": "ring", "path": ring_path(rng, cc, r_in, span, start, thick=thick, ox=ox),
            # off the band's own centre, so the spin smears its edges too, not only along them
            "centre": [round(cc[0] + rng.choice([-1, 1]) * rng.uniform(110, 240), 1),
                       round(cc[1] + rng.choice([-1, 1]) * rng.uniform(80, 180), 1)]}


def plan_forms(rng, n, family, spread=0.0):
    """The forms of one design, by family:
      bowl   a large dark oval ringed by 1-2 bands around a centre in the upper middle (+ maybe sliver echoes)
      sweep  2-4 parallel arcs around a centre far off the frame: broad waves crossing it diagonally
      fold   two ovals side by side, one band each, overlapping: a folded, two-lobed bowl
    `spread` (0-1) opens a design up for text in the middle: the bowl centres and widens towards the frame edges,
    bands get thicker, sweeps space out, folds move apart. It only rescales drawn values, so a seed keeps its
    shapes."""
    out = []
    if family == "sweep":
        ang = rng.uniform(0, math.tau)
        dist = rng.uniform(2600, 3600)
        c = [W / 2 + dist * math.cos(ang), H / 2 + dist * math.sin(ang)]
        r0 = dist - rng.uniform(900, 1400)
        k_n = max(2, min(3, n + 1))
        gap = rng.uniform(620, 900) * (1 + 0.5 * spread)
        towards = math.atan2(H / 2 - c[1], W / 2 - c[0])
        for k in range(k_n):
            span = rng.uniform(0.9, 1.4)
            out.append(_ring(rng, c, r0 + k * gap, span, towards - span / 2 + rng.uniform(-0.15, 0.15),
                             thick=rng.uniform(380, 650) * (1 + 0.4 * spread), ox=1.0, jitter=60))
        return out
    if family == "fold":
        y = rng.uniform(700, 1150)
        for k, x in enumerate((rng.uniform(900, 1500), rng.uniform(2300, 2950))):
            span = rng.uniform(3.0, 4.2)
            start = math.pi / 2 - span / 2 + (rng.uniform(0.3, 0.9) if k else -rng.uniform(0.3, 0.9))
            x = W / 2 + (x - W / 2) * (1 + 0.35 * spread)
            out.append(_ring(rng, [x, y + rng.uniform(-200, 200)], rng.uniform(650, 900) * (1 + 0.2 * spread), span, start,
                             thick=rng.uniform(600, 1100), ox=1.15))
        if n > 2:
            out.append(_sliver(rng))
        return out
    c = [rng.uniform(1500, 2350), rng.uniform(650, 1100)]
    c = [W / 2 + (c[0] - W / 2) * (1 - 0.7 * spread), H / 2 + (c[1] - H / 2) * (1 - 0.7 * spread)]
    r_in = rng.uniform(950, 1250) * (1 + 0.35 * spread)
    a0 = rng.uniform(-0.6, 0.6) + math.pi / 2
    rings = 1 if n == 1 else 2
    for k in range(rings):
        span = rng.uniform(2.2, 3.4) if rings == 2 else rng.uniform(3.4, 4.6)
        start = a0 - span / 2 + (k - (rings - 1) / 2) * rng.uniform(1.6, 2.6)
        out.append(_ring(rng, c, r_in * rng.uniform(0.92, 1.08), span, start,
                         thick=rng.uniform(700, 1500) * (1 + 0.5 * spread), ox=1.25 + 0.3 * spread))
    if n > rings:
        out.append(_sliver(rng))
    return out


def design(seed, hues=(250, 200), key=None, forms=None, family=None, spread=0.6, cloud=0.7):
    rng = random.Random(seed)
    family = family or rng.choice(["bowl", "bowl", "sweep", "fold"])
    key = key or rng.choice(["bright", "moody", "moody", "moody", "moody"])
    bg, el, acc, glow_threshold = colours(rng, hues, key)
    n_forms = forms or rng.choice([1, 2, 2, 3])
    blur_len = rng.choice([450, 800, 950])
    cc_id = "backdrop"
    slots = {
        "color-04": {"color": bg[0], "label": "Background top"},
        "color-05": {"color": bg[1], "label": "Background bottom"},
        "color-01": {"color": el[0], "label": "Bowl left"},
        "color-02": {"color": el[1], "label": "Bowl right"},
        "blur-radius": {"number": 45, "label": "Light blur radius"},
        "blur-length": {"number": blur_len, "label": "Light blur length"},
        "amount": {"number": round(42 * (1 + 0.6 * spread), 1), "label": "Band spin (deg)"},
        "noise": {"number": 0.02, "label": "Grain"},
        "glow-threshold": {"number": glow_threshold, "label": "Form glow threshold"},
    }
    layers = [
        # an opaque floor in the page colour: the blurred background fades out at the frame edge, and the
        # cloud layers blend with what is under them, so a transparent corner would take their grey
        {"id": "floor", "rect": f"{W}x{H}", "fill": [0.055, 0.055, 0.055, 1], "anchor": [W / 2, H / 2],
         "position": [W / 2, H / 2]},
        {"id": "background", "rect": f"{W + 40}x{H + 40}", "fill": [1, 1, 1, 1],
         "anchor": [(W + 40) / 2, (H + 40) / 2], "position": [W / 2, H / 2],
         "fx": [{"ramp": 0, "start-color": "$color-04", "end-color": "$color-05", "start": [W / 2 + 20, 20],
                 "end": [W / 2 + 20, H + 20]}, {"directional-blur": 900, "direction": 225}]},
        {"id": "element", "shapes": [{"group": [{"path": bowl_path(rng)}, {"fill": [1, 1, 1, 1]}]}],
         "anchor": [0, 0], "position": [W / 2, H / 2],
         "fx": [{"ramp": 0, "start": [-2300, 0], "start-color": "$color-01", "end": [2300, 0], "end-color": "$color-02"},
                {"box-blur": "$blur-radius"},
                {"directional-blur": "$blur-length", "direction": 40},
                {"lens": 9000, "center": [round(rng.uniform(-250, 250), 1), round(rng.uniform(650, 800), 1)]}]},
    ]
    comps = {}
    if spread:
        # haze: a wide, very soft pool of the first form colour over the middle, so light reaches where text goes
        slots["haze"] = {"color": acc[0], "label": "Haze"}
        layers.append({"id": "haze", "shapes": [{"group": [{"ellipse": [3000, 1500]}, {"fill": "$haze"}]}],
                       "anchor": [0, 0], "position": [W / 2, H * 0.55], "opacity": round(0.32 * spread, 3),
                       "fx": [{"box-blur": 380}]})
    for i, f in enumerate(plan_forms(rng, n_forms, family, spread)):
        fid = slot = f"form-{i + 1}"
        slots[slot] = {"color": acc[i % len(acc)], "label": f"Form {i + 1}"}
        glow = {"glow": 140, "threshold": "$glow-threshold", "anim": {"radius": [{"t": "0s", "v": 140}]}}
        if f["kind"] == "ring":
            inner = [{"id": "shape-1", "shapes": [{"group": [{"path": f["path"]}, {"fill": f"${slot}"}]}],
                      "anchor": [0, 0], "position": [0, 0], "fx": [glow, {"box-blur": round(25 + 90 * spread)}]}]
        else:
            step = [rng.uniform(300, 520) * rng.choice([-1, 1]), rng.uniform(280, 520)]
            inner = [{"id": f"shape-{e + 1}", "shapes": [{"group": [{"path": f["path"]}, {"fill": f"${slot}"}]}],
                      "anchor": [0, 0], "position": [round(f["pos"][0] + step[0] * e, 1), round(f["pos"][1] + step[1] * e, 1)],
                      "scale": [f["scale"], f["scale"]], "rotate": f["rotate"], "fx": [dict(glow)]}
                     for e in range(f["echoes"])]
        comps[fid] = {"size": f"{W}x{H}", "dur": "10s", "layers": inner}
        layers.append({"id": fid, "comp": fid, "anchor": [W / 2, H / 2], "position": [W / 2, H / 2],
                       "fx": [{"radial-blur": "$amount", "type": "spin", "stretch": "across",
                               "anim": {"center": [{"t": "0s", "v": f["centre"]}]}}]})
    if cloud:
        # clouds: large, soft fractal noise laid over everything by overlay, so the light billows like cloud
        # instead of reading as flat bands. Overlay keeps dark areas dark (soft light lifts black towards grey:
        # a black corner went from 17 to 73). Its field drifts in gradbg's motion.
        # Both cloud layers reach 400 px past the frame, so their blur never darkens its edge.
        big = f"{W + 800}x{H + 800}"
        layers.append({"id": "clouds", "rect": big, "fill": [0.5, 0.5, 0.5, 1], "anchor": [W / 2 + 400, H / 2 + 400],
                       "position": [W / 2, H / 2], "blend": "overlay", "opacity": round(0.75 * cloud, 3),
                       "fx": [{"fractal-noise": 0, "fractal": "basic", "complexity": 3, "scale": 14,
                               "contrast": 1.8, "sub-influence": 0.5, "sub-scaling": 0.5,
                               "offset": [W / 2 + 400, H / 2 + 400], "mode": "replace"},
                              {"box-blur": 44}]})
        # cloud light: the same kind of field, darker so only its peaks show, coloured by the first form and
        # screened in, so soft cloud light drifts through the dark bowl too
        layers.append({"id": "cloud-light", "rect": big, "fill": "$form-1", "anchor": [W / 2 + 400, H / 2 + 400],
                       "position": [W / 2, H / 2], "blend": "screen", "opacity": round(0.6 * cloud, 3),
                       "fx": [{"fractal-noise": 0, "fractal": "basic", "complexity": 3, "scale": 18,
                               "contrast": 2.0, "brightness": -0.35, "sub-influence": 0.55, "sub-scaling": 0.55,
                               "seed": 7, "offset": [W / 2 + 900, H / 2 + 300], "mode": "multiply"},
                              {"box-blur": 60}]})
    layers.append({"id": "noise", "rect": f"{W}x{H}", "fill": [1, 1, 1, 1], "anchor": [W / 2, H / 2],
                   "position": [W / 2, H / 2], "fx": [{"add-noise": "$noise", "color": "off"}],
                   "adjust": True})
    comps[cc_id] = {"size": f"{W}x{H}", "dur": "10s", "layers": layers}
    return {"nakkash": 1, "size": f"{W}x{H}", "fps": 30, "dur": "10s", "bg": [0.055, 0.055, 0.055, 1],
            "slots": {**slots, "duration": {"number": 10, "label": "Duration in seconds"}},
            "comps": comps,
            "layers": [{"id": "backdrop", "comp": cc_id, "anchor": [W / 2, H / 2],
                        "position": [W / 2, H / 2]}]}
