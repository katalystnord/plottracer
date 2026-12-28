"""Bubble charts with names on an axis and color as a value, and what each bubble is. Run: python3 make.py"""
import json
import matplotlib
matplotlib.use("Agg")
import matplotlib.pyplot as plt
from matplotlib.colors import BoundaryNorm

ROWS = ["Lipid transport", "Cell adhesion", "DNA repair", "Ion binding", "Protein folding", "RNA splicing", "Autophagy", "Glycolysis"]
RATIO = [0.12, 0.18, 0.21, 0.27, 0.33, 0.38, 0.44, 0.52]
COUNT = [12, 30, 22, 45, 18, 60, 36, 50]
VALUE = [1.2, 2.0, 2.9, 3.7, 4.4, 5.3, 6.1, 6.8]


def finish(fig, ax, key, name, points, extra):
    fig.canvas.draw()
    w, h = fig.canvas.get_width_height()
    def box(a):
        b = a.get_window_extent()
        return [b.x0, h - b.y1, b.x1, h - b.y0]
    def at(x, y):
        p = ax.transData.transform((x, y))
        return [p[0], h - p[1]]
    for p in points:
        p["px"] = at(p.pop("ax"), p.pop("ay"))
    truth = {"area": box(ax), "points": points, "key": box(key.ax) if key else None, **extra(at, h)}
    fig.savefig(name + ".png", dpi=100)
    json.dump(truth, open(name + ".truth.json", "w"), indent=1)


def key_at(key, h):
    return [[key.ax.transAxes.transform((1, 0))[0], h - key.ax.transData.transform((0, v))[1], v] for v in (2, 6)]


def pathways(name, banded):
    fig, ax = plt.subplots(figsize=(8, 5.5), dpi=100)
    norm = BoundaryNorm([0, 2, 4, 6, 8], 256) if banded else plt.Normalize(0, 8)
    s = ax.scatter(RATIO, range(8), s=[c * 8 for c in COUNT], c=VALUE, cmap="viridis", norm=norm)
    ax.set_yticks(range(8), ROWS)
    ax.set_xlim(0, 0.6)
    ax.set_ylim(-0.7, 7.7)
    ax.set_xlabel("Gene ratio")
    key = fig.colorbar(s, label="-log10 p")
    fig.tight_layout()
    points = [{"ax": RATIO[i], "ay": i, "x": RATIO[i], "y": ROWS[i], "size": COUNT[i], "value": VALUE[i]} for i in range(8)]
    finish(fig, ax, key, name, points, lambda at, h: {"x": [at(0, -0.7) + [0], at(0.6, -0.7) + [0.6]], "y": [at(0, 0), at(0, 7)], "ticks": key_at(key, h)})


def grid(name):
    cols, rows = ["Kidney", "Liver", "Spleen", "Heart", "Lung"], ["Anna", "Bertil", "Cecilia", "David"]
    fig, ax = plt.subplots(figsize=(7, 5), dpi=100)
    points = []
    for i in range(5):
        for j in range(4):
            if (i + j) % 4 != 3:
                points.append({"ax": i, "ay": j, "x": cols[i], "y": rows[j], "size": 10 + 5 * i + 9 * j})
    ax.scatter([p["ax"] for p in points], [p["ay"] for p in points], s=[p["size"] * 12 for p in points], color="#3366cc")
    ax.set_xticks(range(5), cols)
    ax.set_yticks(range(4), rows)
    ax.set_xlim(-0.6, 4.6)
    ax.set_ylim(-0.6, 3.6)
    fig.tight_layout()
    finish(fig, ax, None, name, points, lambda at, h: {"x": [at(0, -0.6), at(4, -0.6)], "y": [at(-0.6, 0), at(-0.6, 3)]})


pathways("pathways", False)
pathways("pathways-bands", True)
grid("organs")
