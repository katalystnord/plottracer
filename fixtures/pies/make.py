"""Pies whose shares are known: `python3 fixtures/pies/make.py`, truth in pies.json."""
import json, math, os
import matplotlib
matplotlib.use("Agg")
import matplotlib.pyplot as plt

HERE = os.path.dirname(os.path.abspath(__file__))
truth = {}
TAB = ["#1f77b4", "#ff7f0e", "#2ca02c", "#d62728", "#9467bd", "#8c564b", "#e377c2", "#7f7f7f", "#bcbd22", "#17becf"]


def pie(name, parts, start=90, clockwise=True, legend=False, percent=True, colors=TAB, size=(7, 5), dpi=110, **k):
    fig, ax = plt.subplots(figsize=size, dpi=dpi)
    labels = [p[0] for p in parts]
    got = ax.pie([p[1] for p in parts], labels=None if legend else labels, startangle=start, counterclock=not clockwise,
                 autopct="%1.0f%%" if percent else None, colors=colors, **k)
    if legend:
        ax.legend(got[0], labels, loc="center left", bbox_to_anchor=(1.0, 0.5), frameon=False)
    fig.savefig(os.path.join(HERE, name + ".png"), metadata={"Software": None})
    plt.close(fig)
    total = sum(p[1] for p in parts)
    truth[name] = {"start": start, "slices": [[n, 100 * v / total] for n, v in parts]}


SOURCES = [("Hydro", 41), ("Nuclear", 30), ("Wind", 20), ("Solar", 2), ("Biomass", 7)]
SOILS = [("Clay", 12), ("Silt", 33), ("Sand", 40), ("Gravel", 15)]
pie("plain", SOURCES)
pie("other-way", SOURCES, start=0, clockwise=False)
pie("legend", SOILS, legend=True, percent=False)
pie("donut", SOILS, wedgeprops=dict(width=0.35, edgecolor="white", linewidth=2), pctdistance=0.82)
pie("thin-donut", SOILS, legend=True, percent=False, wedgeprops=dict(width=0.18))
pie("outlined", SOILS, colors=["white"] * 4, wedgeprops=dict(edgecolor="black", linewidth=1.2), percent=False)
pie("grays", SOILS, colors=["#222222", "#666666", "#aaaaaa", "#e0e0e0"], wedgeprops=dict(edgecolor="black", linewidth=1))
pie("pulled-out", SOURCES, explode=[0, 0.12, 0, 0, 0])
pie("small", SOILS, size=(2.6, 2), dpi=100, percent=False, textprops=dict(fontsize=6))
pie("many", [(f"Site {c}", v) for c, v in zip("ABCDEFGHIJ", [18, 15, 13, 12, 10, 9, 8, 7, 5, 3])], percent=False)
pie("one-half", [("Yes", 50), ("No", 50)])
pie("all-pulled-out", SOILS, explode=[0.12] * 4)


def drawn(name, pies, size=(7, 5), dpi=110):
    """Pies drawn slice by slice: half ones, gauges, several, and tilted ones with a wall under their top, `high` times as
    high as wide, with the slices meeting `up` of the half height above the middle, as perspective has it."""
    fig = plt.figure(figsize=size, dpi=dpi)
    ax = fig.add_axes([0, 0, 1, 1])
    ax.set_xlim(0, size[0]), ax.set_ylim(0, size[1]), ax.axis("off")
    for p in pies:
        x, y, r, high, up = p["x"], p["y"], p["r"], p.get("high", 1), p.get("up", 0)
        total, sweep, hole = sum(v for _, v in p["parts"]), p.get("sweep", 360), p.get("hole", 0)

        def at(turn, out=1.0):
            u, v = out * math.cos(math.radians(turn)), out * math.sin(math.radians(turn))
            by = 1 + up * v
            return x + r * u * math.sqrt(1 - up * up) / by, y + r * high * (v + up) / by

        turn, edges = p.get("start", 90), []
        for n, v in p["parts"]:
            edges.append((turn, turn - sweep * v / total, n))
            turn = edges[-1][1]
        wall = p.get("wall", 0) * r
        for (a, b, n), c in zip(edges, p.get("colors", TAB)):
            rim = [at(a + (b - a) * k / 90) for k in range(91)]
            if wall:
                front = [q for q in rim if q[1] <= y]
                if front:
                    dark = [0.6 * int(c[k:k + 2], 16) / 255 for k in (1, 3, 5)]
                    ax.add_patch(plt.Polygon(front + [(q[0], q[1] - wall) for q in front[::-1]], facecolor=dark, linewidth=0, zorder=1))
            inner = [at(b + (a - b) * k / 90, hole) for k in range(91)] if hole else [at(0, 0)]
            ax.add_patch(plt.Polygon(rim + inner, facecolor=c, edgecolor=p.get("edge", "none"), linewidth=1, zorder=2))
            q = at((a + b) / 2, (1 + hole) / 2 if hole else 0.65)
            ax.text(*q, f"{100 * (a - b) / sweep:.0f}%", ha="center", va="center", fontsize=8, zorder=3)
    fig.savefig(os.path.join(HERE, name + ".png"), metadata={"Software": None})
    plt.close(fig)
    of = [[[n, 100 * v / sum(w for _, w in p["parts"])] for n, v in p["parts"]] for p in pies]
    truth[name] = {"sweep": pies[0].get("sweep", 360), "meets": 100 * pies[0].get("up", 0), "slices": of[0]} | ({"pies": of} if len(of) > 1 else {})


drawn("tilted", [dict(x=3.5, y=2.6, r=2.4, high=0.6, wall=0.18, parts=SOURCES)])
drawn("perspective", [dict(x=3.5, y=2.6, r=2.4, high=0.7, up=0.2, wall=0.15, parts=SOILS)])
drawn("half", [dict(x=3.5, y=1.2, r=2.6, sweep=180, start=180, parts=SOILS)])
drawn("gauge", [dict(x=3.5, y=2.2, r=1.9, sweep=240, start=210, hole=0.6, parts=SOILS, edge="white")])
drawn("several", [dict(x=1.8, y=2.5, r=1.4, parts=SOILS), dict(x=5.2, y=2.5, r=1.4, parts=SOURCES)])
json.dump(truth, open(os.path.join(HERE, "pies.json"), "w"), indent=1)
