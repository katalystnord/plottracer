"""Pies whose shares are known: `python3 fixtures/pies/make.py`, truth in pies.json."""
import json, os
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
json.dump(truth, open(os.path.join(HERE, "pies.json"), "w"), indent=1)
