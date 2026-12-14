"""Light-ray designs: soft blobs pulled into rays by a zoom blur about a vanishing point.

Each design is drawn from a seed at 3840x2160, or 2160x3840 for portrait frames:
- a flat ground (dark or light);
- one to four smooth blobs, each filled with one colour and rimmed with another;
- Turbulent Displace bulges each blob into lobes, so the rays come out uneven, like light through cloud;
- a short zoom blur about a point beside each blob fans it out;
- a long zoom blur about the design's vanishing point pulls everything into rays;
- fine grain on top.

Families say where the vanishing point sits:
- burst: near the middle, rays in every direction;
- fan: off to one side or a corner, rays fanning across the frame;
- dawn: below or above the frame, rays rising like light over a horizon.
"""
import math
import random

W, H = 3840, 2160

# colour pairs (fill, rim) in OKLCH: lightness, chroma, hue offset from the design's base hue
DARK_GROUND = [0.055, 0.055, 0.06, 1]
LIGHT_GROUND = [0.975, 0.975, 0.98, 1]


def oklch(L, C, Hh):
    A, B = C * math.cos(math.radians(Hh)), C * math.sin(math.radians(Hh))
    l = (L + 0.3963377774 * A + 0.2158037573 * B) ** 3
    m = (L - 0.1055613458 * A - 0.0638541728 * B) ** 3
    s = (L - 0.0894841775 * A - 1.2914855480 * B) ** 3
    rgb = (4.0767416621 * l - 3.3077115913 * m + 0.2309699292 * s,
           -1.2684380046 * l + 2.6097574011 * m - 0.3413193965 * s,
           -0.0041960863 * l - 0.7034186147 * m + 1.7076147010 * s)
    if not all(-1e-4 <= x <= 1.0001 for x in rgb):
        return oklch(L, C * 0.92, Hh)

    def g(c):
        c = max(0.0, min(1.0, c))
        return 12.92 * c if c <= 0.0031308 else 1.055 * c ** (1 / 2.4) - 0.055
    return [round(g(x), 6) for x in rgb] + [1]


def blob_path(rng, cx, cy, rx, ry, tilt):
    """A smooth closed blob: 5-7 points round an ellipse, radii jittered, joined by Catmull-Rom cubics."""
    n = rng.randint(5, 7)
    a0 = rng.uniform(0, math.tau)
    pts = []
    for i in range(n):
        a = a0 + math.tau * i / n + rng.uniform(-0.25, 0.25)
        k = rng.uniform(0.7, 1.15)
        x, y = rx * k * math.cos(a), ry * k * math.sin(a)
        ct, st = math.cos(tilt), math.sin(tilt)
        pts.append((cx + x * ct - y * st, cy + x * st + y * ct))
    d = f"M{pts[0][0]:.1f},{pts[0][1]:.1f}"
    for i in range(n):
        p0, p1, p2, p3 = pts[i - 1], pts[i], pts[(i + 1) % n], pts[(i + 2) % n]
        c1 = (p1[0] + (p2[0] - p0[0]) / 6, p1[1] + (p2[1] - p0[1]) / 6)
        c2 = (p2[0] - (p3[0] - p1[0]) / 6, p2[1] - (p3[1] - p1[1]) / 6)
        d += f" C{c1[0]:.1f},{c1[1]:.1f} {c2[0]:.1f},{c2[1]:.1f} {p2[0]:.1f},{p2[1]:.1f}"
    return d + " Z"


def vanishing_point(rng, family, w, h):
    if family == "burst":
        return [w * rng.uniform(0.38, 0.62), h * rng.uniform(0.38, 0.62)]
    if family == "fan":
        side = rng.choice(["left", "right", "top-left", "top-right", "bottom-left", "bottom-right"])
        x = {"left": 0.08, "right": 0.92}.get(side.split("-")[-1], 0.5)
        if "left" in side:
            x = rng.uniform(0.02, 0.18)
        if "right" in side:
            x = rng.uniform(0.82, 0.98)
        y = rng.uniform(0.3, 0.7) if side in ("left", "right") else (rng.uniform(0.0, 0.15) if "top" in side
                                                                     else rng.uniform(0.85, 1.0))
        return [w * x, h * y]
    # dawn: just past the bottom (or, less often, the top) edge
    return [w * rng.uniform(0.3, 0.7), h * (rng.uniform(1.02, 1.18) if rng.random() < 0.75 else rng.uniform(-0.18, -0.02))]


def design(seed, hues=None, key=None, family=None, spread=0.6, portrait=False):
    """A design on a 3840x2160 canvas, or 2160x3840 with `portrait`: the same seed, laid out for the tall frame."""
    w, h = (H, W) if portrait else (W, H)
    rng = random.Random(seed * 7919 + 13)
    family = family or rng.choice(["burst", "burst", "fan", "dawn"])
    key = key or ("light" if rng.random() < 0.35 else "dark")
    base = hues[0] if hues else rng.uniform(0, 360)
    second = hues[1] if hues else base + rng.choice([-1, 1]) * rng.uniform(25, 140)
    vp = vanishing_point(rng, family, w, h)
    n = rng.choice([1, 2, 2, 3, 3])
    wild = rng.random() < 0.7  # lobed, torn blobs; else gently bulged ones
    ray = rng.uniform(95, 170) if family != "dawn" else rng.uniform(130, 190)
    slots = {
        "background": {"color": DARK_GROUND if key == "dark" else LIGHT_GROUND, "label": "Ground"},
        "ray-length": {"number": round(ray, 1), "label": "Ray length (zoom blur amount)"},
        "noise": {"number": 0.02, "label": "Grain"},
    }
    layers = [{"id": "ground", "rect": f"{w + 40}x{h + 40}", "fill": "$background",
               "anchor": [(w + 40) / 2, (h + 40) / 2], "position": [w / 2, h / 2]}]
    for i in range(n):
        u = i / max(1, n - 1)
        hue = base + (second - base) * u + rng.uniform(-12, 12)
        if key == "dark":
            fill = oklch(rng.uniform(0.55, 0.72), rng.uniform(0.2, 0.3), hue)
            rim = oklch(rng.uniform(0.66, 0.82), rng.uniform(0.16, 0.24), hue + rng.uniform(-40, 40))
        else:
            # on a light ground the blur mixes every ray with white, so light designs start darker and stronger
            fill = oklch(rng.uniform(0.45, 0.6), rng.uniform(0.24, 0.32), hue)
            rim = oklch(rng.uniform(0.36, 0.5), rng.uniform(0.2, 0.28), hue + rng.uniform(-40, 40))
        slots[f"blob-{i + 1}"] = {"color": fill, "label": f"Blob {i + 1} fill"}
        slots[f"rim-{i + 1}"] = {"color": rim, "label": f"Blob {i + 1} rim"}
        # blobs sit between the vanishing point and the frame, pushed outwards by `spread` to keep a calm middle
        if family == "burst":
            a = rng.uniform(0, math.tau)
            d = rng.uniform(250, 700) + 500 * spread
            cx, cy = vp[0] + d * math.cos(a), vp[1] + d * 0.6 * math.sin(a)
        else:
            t = rng.uniform(0.25, 0.6) + 0.2 * spread
            tx, ty = w * rng.uniform(0.2, 0.8), h * rng.uniform(0.2, 0.8)
            cx, cy = vp[0] + (tx - vp[0]) * t, vp[1] + (ty - vp[1]) * t
        # light designs need bigger blobs: their rays thin out towards white, dark ones towards the ground
        rx = rng.uniform(380, 820) * (1.35 if key == "light" else 1.0)
        ry = rx * rng.uniform(0.25, 0.5)
        tilt = math.atan2(cy - vp[1], cx - vp[0]) + math.pi / 2 + rng.uniform(-0.5, 0.5)
        fan = [round(cx + rng.uniform(-220, 220), 1), round(cy + rng.uniform(-220, 220), 1)]
        layers.append({
            "id": f"blob-{i + 1}",
            # the path is in frame px and the anchor sits on it, so effect points (in layer px) are frame px
            "shapes": [{"group": [{"path": blob_path(rng, cx, cy, rx, ry, tilt)},
                                  {"stroke": f"$rim-{i + 1}", "width": round(rng.uniform(60, 120))},
                                  {"fill": f"$blob-{i + 1}"}]}],
            "anchor": [round(cx, 1), round(cy, 1)], "position": [round(cx, 1), round(cy, 1)],
            "fx": [{"turbulent-displace": round(rng.uniform(850, 1300) if wild else rng.uniform(70, 170), 1),
                    "displacement": "bulge", "size": round(rng.uniform(360, 520)), "offset": [w / 2, h / 2],
                    "seed": rng.randint(1, 999)},
                   {"radial-blur": round(rng.uniform(18, 40), 1), "type": "zoom", "center": fan},
                   {"radial-blur": "$ray-length", "type": "zoom", "center": [round(vp[0], 1), round(vp[1], 1)],
                    "edges": "repeat"}]})
    if spread > 0:
        layers.append({"id": "haze", "shapes": [{"group": [{"ellipse": [round(0.68 * w), round(0.6 * h)]}, {"fill": "$background"}]}],
                       "anchor": [0, 0], "position": [w / 2, h / 2], "opacity": round(0.45 * spread, 3),
                       "fx": [{"box-blur": 260, "iterations": 3}]})
    layers.append({"id": "noise", "rect": f"{w}x{h}", "fill": [1, 1, 1, 1], "anchor": [w / 2, h / 2],
                   "position": [w / 2, h / 2], "fx": [{"add-noise": "$noise", "color": "off"}], "adjust": True})
    return {"nakkash": 1, "size": f"{w}x{h}", "fps": 30, "dur": "10s",
            "bg": "#0E0E0F" if key == "dark" else "#F9F9FA",
            "slots": {**slots, "duration": {"number": 10, "label": "Duration in seconds"}},
            "comps": {"backdrop": {"size": f"{w}x{h}", "dur": "10s", "layers": layers}},
            "layers": [{"id": "backdrop", "comp": "backdrop", "anchor": [w / 2, h / 2], "position": [w / 2, h / 2]}],
            "meta": {"family": family, "key": key, "vp": vp}}


def animate(scene, frames, motion, rng, flow, orbit, cycles):
    """Everything loops: each blob drifts on a small ellipse, its bulge field circles once per loop (the
    lobes churn and come back), and the vanishing point itself travels a slow ellipse, so the rays sweep."""
    if not motion:
        return
    dur = frames / scene["fps"]
    sign = rng.choice([-1, 1])
    vp_path = orbit(frames, cycles(dur, 16), 160 * motion, 110 * motion, rng.uniform(0, math.tau), sign)
    for l in scene["comps"]["backdrop"]["layers"]:
        if not l["id"].startswith("blob-"):
            continue
        p0, ph = l["position"], rng.uniform(0, math.tau)
        an = l.setdefault("anim", {})
        path = orbit(frames, cycles(dur, 13), 140 * motion, 90 * motion, ph, sign, tempo=0.4)
        an["position"] = [[t, [round(p0[0] + x, 2), round(p0[1] + y, 2)], "linear"] for t, x, y in path]
        td, fan, main = l["fx"]
        r = td["size"] * 0.9 * (0.5 + flow)
        o = td["offset"]
        td["anim"] = {"offset": [[t, [round(o[0] + x, 2), round(o[1] + y, 2)], "linear"]
                                 for t, x, y in orbit(frames, cycles(dur, 14), r, r, rng.uniform(0, math.tau), -sign)]}
        f0 = fan["center"]
        fan["anim"] = {"center": [[t, [round(f0[0] + x, 2), round(f0[1] + y, 2)], "linear"]
                                  for t, x, y in orbit(frames, cycles(dur, 11), 120 * motion, 120 * motion, ph, sign)]}
        c0 = main["center"]
        main["anim"] = {"center": [[t, [round(c0[0] + x, 2), round(c0[1] + y, 2)], "linear"] for t, x, y in vp_path]}
