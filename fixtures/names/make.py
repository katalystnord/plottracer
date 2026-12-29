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


SOLVENTS = ["Acetone", "Ethyl acetate", "Tetrahydrofuran", "Methanol", "Dichloromethane", "Toluene", "Diethyl ether"]
lines("lines-crossing", SOLVENTS, {"Fresh": [22, 35, 61, 48, 40, 55, 30], "Aged": [58, 41, 33, 52, 63, 28, 44], "Washed": [12, 18, 25, 21, 30, 38, 52]})
bars("bars-slanted-names", SOLVENTS, {"Fresh": [22, 35, 61, 48, 40, 55, 30], "Aged": [58, 41, 33, 52, 63, 28, 44]})
json.dump(truth, open(os.path.join(HERE, "names.json"), "w"), indent=1)
