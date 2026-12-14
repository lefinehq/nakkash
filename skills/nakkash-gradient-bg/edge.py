"""Edge-glow designs: light seeping in from the frame's edges over a near-black ground, the calm SaaS-hero look.

Each design is drawn from a seed at 3840x2160, or 2160x3840 for portrait frames:
- a near-black ground with a trace of the design's hue;
- one or two glows, each a stack of three blurred ellipses centred outside the frame: a wide coloured halo, a
  smaller, lighter mid tone nearer the frame, and a near-white core nearer still, so the light reads as a bright
  rim fading into colour and then into the dark;
- fine grain on top.

Families say where the light comes from:
- horizon: one glow below the bottom edge, a crescent of light along it;
- eclipse: one glow below and one above, offset from each other;
- corner: one glow in a corner, sometimes a weaker one in the opposite corner;
- side: one glow beyond the left or right edge, sometimes a weaker one beyond the other.
"""
import math
import random

W, H = 3840, 2160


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


def sources(rng, family, w, h):
    """Glow sources: (centre outside the frame, unit vector into the frame, strength 0-1)."""
    def edge(side, t):
        return {"bottom": ([w * t, h], (0, -1)), "top": ([w * t, 0], (0, 1)),
                "left": ([0, h * t], (1, 0)), "right": ([w, h * t], (-1, 0))}[side]
    if family == "horizon":
        p, n = edge("bottom", rng.uniform(0.35, 0.65))
        return [(p, n, 1.0)]
    if family == "eclipse":
        t = rng.uniform(0.25, 0.4)
        (p1, n1), (p2, n2) = edge("bottom", t if rng.random() < 0.5 else 1 - t), edge("top", rng.uniform(0.35, 0.65))
        return [(p1, n1, 1.0), (p2, n2, rng.uniform(0.6, 0.9))]
    if family == "corner":
        cx, cy = rng.choice([(0, 0), (1, 0), (0, 1), (1, 1)])
        p, n = [w * cx, h * cy], ((1 - 2 * cx) * 0.7071, (1 - 2 * cy) * 0.7071)
        out = [(p, n, 1.0)]
        if rng.random() < 0.5:
            out.append(([w * (1 - cx), h * (1 - cy)], (-n[0], -n[1]), rng.uniform(0.45, 0.75)))
        return out
    side = rng.choice(["left", "right"])
    p, n = edge(side, rng.uniform(0.35, 0.65))
    out = [(p, n, 1.0)]
    if rng.random() < 0.5:
        q, m = edge("right" if side == "left" else "left", rng.uniform(0.3, 0.7))
        out.append((q, m, rng.uniform(0.4, 0.7)))
    return out


def design(seed, hues=None, key=None, family=None, spread=0.6, portrait=False):
    rng = random.Random(seed * 6151 + 29)
    w, h = (H, W) if portrait else (W, H)
    family = family or rng.choice(["horizon", "horizon", "eclipse", "corner", "corner", "side"])
    key = key or ("dusk" if rng.random() < 0.3 else "night")
    base = hues[0] if hues else rng.uniform(0, 360)
    second = hues[1] if hues else base + rng.choice([-1, 1]) * rng.uniform(10, 45)
    ground = oklch(0.11 if key == "night" else 0.17, rng.uniform(0.012, 0.035), base)
    slots = {
        "background": {"color": ground, "label": "Ground"},
        "halo": {"color": oklch(rng.uniform(0.5, 0.6), rng.uniform(0.17, 0.24), base), "label": "Halo (outer glow)"},
        "glow": {"color": oklch(rng.uniform(0.7, 0.78), rng.uniform(0.12, 0.17), second), "label": "Glow (mid tone)"},
        "core": {"color": oklch(rng.uniform(0.95, 0.985), rng.uniform(0.015, 0.04), second), "label": "Core (rim light)"},
        "noise": {"number": 0.02, "label": "Grain"},
    }
    layers = [{"id": "ground", "rect": f"{w + 40}x{h + 40}", "fill": "$background",
               "anchor": [(w + 40) / 2, (h + 40) / 2], "position": [w / 2, h / 2]}]
    size = min(w, h)
    reach = rng.uniform(0.85, 1.15) * (1 - 0.25 * spread)  # how far the light comes in; `spread` keeps the middle calm
    for k, (p, n, strength) in enumerate(sources(rng, family, w, h)):
        along = math.degrees(math.atan2(n[1], n[0])) + 90  # the ellipses lie along the edge
        stretch = rng.uniform(1.6, 2.2)
        # each tier: (diameter across the edge, blur, slot, how far its unblurred edge comes into the frame, opacity),
        # all in units of the frame's short side. The core is a large disc that only just breaks the edge, so after
        # its blur it reads as a bright rim; the halo is wide and soft and carries the colour far in.
        for tier, (d, blur, slot, entry, op) in enumerate([
                (1.1, 0.6, "halo", 0.28, 1.0),
                (1.0, 0.22, "glow", 0.14, 0.9),
                (0.95, 0.17, "core", 0.07, 1.0)]):
            dd = d * size
            off = entry * size * reach - dd / 2
            c = [round(p[0] + n[0] * off, 1), round(p[1] + n[1] * off, 1)]
            layers.append({
                "id": f"glow-{k + 1}-{slot}",
                "shapes": [{"group": [{"ellipse": [round(dd * stretch), round(dd)]}, {"fill": f"${slot}"}]}],
                "anchor": [0, 0], "position": c, "rotate": round(along, 2),
                "opacity": round(op * strength, 3),
                "fx": [{"gaussian-blur": round(blur * size)}]})
    layers.append({"id": "noise", "rect": f"{w}x{h}", "fill": [1, 1, 1, 1], "anchor": [w / 2, h / 2],
                   "position": [w / 2, h / 2], "fx": [{"add-noise": "$noise", "color": "off"}], "adjust": True})
    return {"nakkash": 1, "size": f"{w}x{h}", "fps": 30, "dur": "10s", "bg": "#0B0B0E",
            "slots": {**slots, "duration": {"number": 10, "label": "Duration in seconds"}},
            "comps": {"backdrop": {"size": f"{w}x{h}", "dur": "10s", "layers": layers}},
            "layers": [{"id": "backdrop", "comp": "backdrop", "anchor": [w / 2, h / 2], "position": [w / 2, h / 2]}],
            "meta": {"family": family, "key": key}}


def animate(scene, frames, motion, rng, flow, orbit, cycles):
    """Each glow slides to and fro along its edge on a long, flat ellipse (one turn per ~20 s) and breathes.

    A glow's three tiers ride one pivot, so the check counts each glow as one moving thing (its `crowd` rule allows
    four at once); only the halo adds a small motion of its own, trailing the pivot by a phase set by `flow`, so
    the light seems to flow rather than move as one block."""
    if not motion:
        return
    dur = frames / scene["fps"]
    layers = scene["comps"]["backdrop"]["layers"]
    stacks = {}
    for l in layers:
        if l["id"].startswith("glow-"):
            stacks.setdefault(l["id"].split("-")[1], []).append(l)
    for k, tiers in stacks.items():
        ph, sign = rng.uniform(0, math.tau), rng.choice([-1, 1])
        n, nb = cycles(dur, 20), cycles(dur, 9)
        a = math.radians(tiers[0]["rotate"])  # the edge direction
        p0 = tiers[0]["position"]  # the halo's centre carries the stack
        pivot = {"id": f"glow-{k}", "pivot": True, "position": p0, "anim": {}}
        path = orbit(frames, n, 520 * motion, 90 * motion, ph, sign, tempo=0.3)
        pivot["anim"]["position"] = [[t, [round(p0[0] + x * math.cos(a) - y * math.sin(a), 2),
                                          round(p0[1] + x * math.sin(a) + y * math.cos(a), 2)], "linear"]
                                     for t, x, y in path]
        pivot["anim"]["scale"] = [[t, [round(1 + q, 5), round(1 + q, 5)], "linear"] for t in range(0, frames + 1, 2)
                                  for q in [0.05 * motion * math.sin(math.tau * nb * t / frames + ph)]]
        for l in tiers:
            l["parent"] = pivot["id"]
            l["position"] = [round(l["position"][0] - p0[0], 1), round(l["position"][1] - p0[1], 1)]
        # the halo trails: the difference between the pivot's path and the same path a phase later
        lag = 0.5 * (0.5 + flow)
        lagged = orbit(frames, n, 520 * motion, 90 * motion, ph - lag, sign, tempo=0.3)
        h0 = tiers[0]["position"]
        tiers[0]["anim"] = {"position": [
            [t, [round(h0[0] + (x2 - x1) * math.cos(a) - (y2 - y1) * math.sin(a), 2),
                 round(h0[1] + (x2 - x1) * math.sin(a) + (y2 - y1) * math.cos(a), 2)], "linear"]
            for (t, x1, y1), (_, x2, y2) in zip(path, lagged)]}
        layers.insert(layers.index(tiers[0]), pivot)
