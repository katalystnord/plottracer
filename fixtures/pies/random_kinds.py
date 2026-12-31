"""Pies of the other kinds drawn at random: python3 random_kinds.py KIND FOLDER SEED HOW_MANY, KIND being tilted, part (half a pie or a gauge), apart (every slice pulled out) or several. The truth is in truth.json, as random_pies.py has it."""
import json, math, os, random, sys
import matplotlib; matplotlib.use("Agg"); import matplotlib.pyplot as plt
from matplotlib.patches import Polygon
KIND, O = sys.argv[1:3]; os.makedirs(O, exist_ok=True); random.seed(int(sys.argv[3])); truth = {}
W = "Clay Silt Sand Gravel Peat Loam Chalk Basalt Granite Shale Marl Quartz Mica Iron Copper Zinc Lead Tin Nickel Cobalt".split()
P = ["tab10", "Set2", "Pastel1", "viridis", "Blues", "Set3", "Dark2", "tab20c"]


def shares(n):
    v = [random.uniform(1, 10) for _ in range(n)]
    return [100 * x / sum(v) for x in v]


def colors(n):
    cm = plt.get_cmap(random.choice([p for p in P if plt.get_cmap(p).N >= n]))
    return cm.name, [cm(k) if cm.N < 30 else cm((k + .5) / n) for k in range(n)]


def arc(x, y, a, b, t0, t1, inner=0.0):
    m = max(2, int((t1 - t0) * 60))
    out = [(x + a * math.cos(t0 + (t1 - t0) * k / m), y + b * math.sin(t0 + (t1 - t0) * k / m)) for k in range(m + 1)]
    back = [(x + inner * a * math.cos(t1 - (t1 - t0) * k / m), y + inner * b * math.sin(t1 - (t1 - t0) * k / m)) for k in range(m + 1)] if inner else [(x, y)]
    return out + back


def one(ax, x, y, r, n, v, c, line, text):
    """Draws one pie; y runs up. The slices go round against the clock from a random start."""
    flat = random.uniform(.4, .85) if KIND == "tilted" else 1.0
    sweep = random.choice([180, 180, 180, 270, 240, 220]) if KIND == "part" else 360
    hole = random.uniform(.3, .75) if (KIND == "part" and random.random() < .7) or (KIND == "several" and random.random() < .3) else 0.0
    start = math.radians(random.uniform(0, 360))
    if KIND == "part": start = math.radians(-(sweep - 180) / 2)
    gap = random.uniform(.05, .2) if KIND == "apart" else 0.0
    kw = dict(edgecolor=line[0], linewidth=line[1]) if line else dict(linewidth=0)
    wall = r * random.uniform(.08, .25) if flat < 1 else 0
    t, edges = start, []
    for s in v:
        edges.append((t, t + math.radians(sweep) * s / 100)); t = edges[-1][1]
    if wall:
        for (t0, t1), col in zip(edges, c):
            m = 60
            for k in range(m):
                u0, u1 = t0 + (t1 - t0) * k / m, t0 + (t1 - t0) * (k + 1) / m
                if math.sin((u0 + u1) / 2) < 0:
                    pts = [(x + r * math.cos(u), y + r * flat * math.sin(u)) for u in (u0, u1)]
                    ax.add_patch(Polygon(pts + [(p[0], p[1] - wall) for p in pts[::-1]], facecolor=[.65 * q for q in col[:3]], edgecolor=[.65 * q for q in col[:3]], linewidth=.5))
    for (t0, t1), col, s in zip(edges, c, v):
        mid = (t0 + t1) / 2
        ax.add_patch(Polygon(arc(x + gap * r * math.cos(mid), y + gap * r * math.sin(mid) * flat, r, r * flat, t0, t1, hole), facecolor=col, **kw))
        if text:
            d = (1 + hole) / 2 if hole else .62
            ax.text(x + (d + gap) * r * math.cos(mid), y + (d + gap) * r * flat * math.sin(mid), f"{s:.1f}%", ha="center", va="center", fontsize=text)
    return dict(v=v, why=dict(n=n, flat=round(flat, 2), sweep=sweep, hole=round(hole, 2), gap=round(gap, 2), edge=line and line[0], lw=line and line[1]))


for i in range(int(sys.argv[4])):
    many = random.choice([2, 3, 4, 6]) if KIND == "several" else 1
    rows, cols = {1: (1, 1), 2: (1, 2), 3: (1, 3), 4: (2, 2), 6: (2, 3)}[many]
    dpi = random.choice([80, 100, 150, 200]); n = random.randint(2, 7)
    fig = plt.figure(figsize=(6, 4.5), dpi=dpi); ax = fig.add_axes([0, 0, 1, 1]); ax.set_xlim(0, 6); ax.set_ylim(0, 4.5); ax.axis("off")
    line = (random.choice(["white", "black"]), random.choice([.5, 1, 2])) if random.random() < .6 else None
    name, c = colors(n); text = random.choice([None, 6, 8]) if many == 1 else random.choice([None, 5]); pies = []
    r = {1: 1.5, 2: 1.2, 3: .8, 4: .85, 6: .8}[many] * random.uniform(.8, 1)
    for k in range(many):
        x, y = 6 * (k % cols + .5) / cols, 4.5 * (rows - k // cols - .5) / rows + (-.5 if KIND == "part" else 0)
        pies.append(one(ax, x, y, r, n, shares(n), c, line, text))
        if random.random() < .5: ax.text(x, y + 1.25 * r, random.choice(W), ha="center", fontsize=8)
    if many == 1 and random.random() < .5:
        for k in range(n): ax.text(5.1, 3.5 - .22 * k, random.choice(W), fontsize=8); ax.add_patch(Polygon([(4.9, 3.5 - .22 * k), (5.02, 3.5 - .22 * k), (5.02, 3.6 - .22 * k), (4.9, 3.6 - .22 * k)], facecolor=c[k], linewidth=0))
    ext = random.choice(["png", "jpg"]); fig.savefig(f"{O}/r{i:03}.{ext}"); plt.close(fig)
    for p in pies: p["why"].update(dpi=dpi, cm=name, ext=ext)
    truth[f"r{i:03}"] = pies[0] if many == 1 else dict(pies=[p["v"] for p in pies], why=pies[0]["why"] | dict(many=many))
json.dump(truth, open(O + "/truth.json", "w"))
