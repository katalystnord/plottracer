"""The figures with names along an axis, and what is drawn on them: python3 fixtures/names/make.py"""
import json, os
import matplotlib
matplotlib.use("Agg")
import matplotlib.pyplot as plt

HERE = os.path.dirname(os.path.abspath(__file__))
COLORS = ["#1f77b4", "#d62728", "#2ca02c"]
truth = {}


def lines(name, names, series, **k):
    fig, ax = plt.subplots(figsize=(7.5, 5), dpi=100)
    for (label, values), c in zip(series.items(), COLORS):
        ax.plot(range(len(names)), values, color=c, lw=1.8, label=label, **k)
    ax.set_xticks(range(len(names)), names, rotation=40, ha="right")
    ax.set_ylabel("Yield (%)")
    ax.set_ylim(0, 100)
    ax.legend(loc="upper right")
    fig.tight_layout()
    fig.savefig(os.path.join(HERE, name + ".png"), metadata={"Software": None})
    plt.close(fig)
    truth[name] = {"names": names, "series": series}


def bars(name, names, series):
    fig, ax = plt.subplots(figsize=(7.5, 5), dpi=100)
    w = 0.8 / len(series)
    for i, ((label, values), c) in enumerate(zip(series.items(), COLORS)):
        ax.bar([k - 0.4 + w * (i + 0.5) for k in range(len(names))], values, w, color=c, label=label)
    ax.set_xticks(range(len(names)), names, rotation=40, ha="right")
    ax.set_ylim(0, 100)
    ax.legend(loc="upper right")
    fig.tight_layout()
    fig.savefig(os.path.join(HERE, name + ".png"), metadata={"Software": None})
    plt.close(fig)
    truth[name] = {"names": names, "series": series}


def scatter(name, points, trend=None):
    """Points with their names beside them, some underlined, an outline round a few, and no legend."""
    from matplotlib.patches import Ellipse
    fig, ax = plt.subplots(figsize=(7.5, 5), dpi=100)
    ax.plot([p[1] for p in points], [p[2] for p in points], "o", color="#1f77b4", ms=8)
    for k, (label, x, y) in enumerate(points):
        ax.annotate(label, (x, y), xytext=(9, -4), textcoords="offset points", fontsize=11)
        if k % 2:
            ax.plot([x + 0.35, x + 0.35 + 0.22 * len(label)], [y - 3.2] * 2, color="black", ls=(0, (4, 2)), lw=1)
    ax.add_patch(Ellipse((3.2, 30), 3.6, 34, angle=0, fill=False, ls="--", lw=1.2, color="#d62728"))
    if trend:
        ax.plot([0.5, 15.5], [trend[0] + trend[1] * 0.5, trend[0] + trend[1] * 15.5], color="#2ca02c", lw=1.6)
    ax.set(xlim=(0, 16), ylim=(0, 100), xlabel="Time (h)", ylabel="Yield (%)")
    fig.tight_layout()
    fig.savefig(os.path.join(HERE, name + ".png"), metadata={"Software": None})
    plt.close(fig)
    truth[name] = {"points": [[x, y] for _, x, y in points], "trend": trend}


ALLOYS = [("PbTe", 2.4, 22), ("ZnSb", 3.6, 36), ("Filled ones", 5.8, 48), ("Bi2Te3", 7.4, 31), ("AgPbSbTe", 9.1, 66), ("SiGe", 10.3, 44), ("Quantum dots", 11.6, 84), ("CoSb3", 12.9, 58)]
scatter("scatter-names", ALLOYS)
scatter("scatter-names-trend", ALLOYS, trend=(18, 4.2))
def own_colors(name, points):
    """Every point in a color of its own, its name in black beside it, no legend."""
    fig, ax = plt.subplots(figsize=(7.5, 5), dpi=100)
    for (label, x, y), c in zip(points, ["#00c000", "#0000e0", "#ff8c1a", "#e00000", "#c000c0", "#00b8b8", "#8c564b", "#d8c000"]):
        ax.plot([x], [y], "o", color=c, ms=8)
        ax.annotate(label, (x, y), xytext=(9, -4), textcoords="offset points", fontsize=11)
    ax.set(xlim=(0, 16), ylim=(0, 100), xlabel="Time (h)", ylabel="Yield (%)")
    fig.tight_layout()
    fig.savefig(os.path.join(HERE, name + ".png"), metadata={"Software": None})
    plt.close(fig)
    truth[name] = {"points": [[x, y] for _, x, y in points]}


def two_shades(name, points):
    """Markers with a rim in a grayer shade of their color."""
    fig, ax = plt.subplots(figsize=(7.5, 5), dpi=100)
    ax.plot([p[1] for p in points], [p[2] for p in points], "o", mfc="#4474fc", mec="#55689a", mew=1.8, ms=11)
    ax.set(xlim=(0, 16), ylim=(0, 100), xlabel="Time (h)", ylabel="Yield (%)")
    fig.tight_layout()
    fig.savefig(os.path.join(HERE, name + ".png"), metadata={"Software": None})
    plt.close(fig)
    truth[name] = {"points": [[x, y] for _, x, y in points]}


own_colors("scatter-own-colors", ALLOYS)
two_shades("scatter-two-shades", ALLOYS)
SOLVENTS = ["Acetone", "Ethyl acetate", "Tetrahydrofuran", "Methanol", "Dichloromethane", "Toluene", "Diethyl ether"]
lines("lines-crossing", SOLVENTS, {"Fresh": [22, 35, 61, 48, 40, 55, 30], "Aged": [58, 41, 33, 52, 63, 28, 44], "Washed": [12, 18, 25, 21, 30, 38, 52]})
bars("bars-slanted-names", SOLVENTS, {"Fresh": [22, 35, 61, 48, 40, 55, 30], "Aged": [58, 41, 33, 52, 63, 28, 44]})
json.dump(truth, open(os.path.join(HERE, "names.json"), "w"), indent=1)
