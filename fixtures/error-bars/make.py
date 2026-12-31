"""Bar charts with and without error bars: `python3 fixtures/error-bars/make.py`, truth in error-bars.json."""
import json, os
import matplotlib
matplotlib.use("Agg")
import matplotlib.pyplot as plt
import numpy as np

HERE = os.path.dirname(os.path.abspath(__file__))
names = ["Control", "Low", "Middle", "High"]
A, B = np.array([22.0, 31.0, 44.0, 52.0]), np.array([18.0, 35.0, 39.0, 61.0])
up, down = np.array([4.0, 3.0, 6.0, 5.0]), np.array([3.0, 5.0, 4.0, 6.0])
truth = {}


def figure(name, series, errors, **bar):
    fig, ax = plt.subplots(figsize=(6.4, 4.4), dpi=100)
    n = len(series)
    for k, (label, y, color) in enumerate(series):
        x = np.arange(4) + (k - (n - 1) / 2) * 0.36
        ax.bar(x, y, 0.36, color=color, label=label, **bar)
        if errors:
            ax.errorbar(x, y, yerr=[down, up], fmt="none", ecolor="black", elinewidth=1.2, capsize=4)
    ax.set_xticks(range(4), names)
    ax.set(ylim=(0, 80), ylabel="Yield (%)")
    if n > 1:
        ax.legend(loc="upper left")
    fig.tight_layout()
    fig.savefig(os.path.join(HERE, f"{name}.png"), metadata={"Software": None})
    plt.close(fig)
    truth[name] = {l: {"values": y.tolist(), "upper": (y + up).tolist() if errors else None, "lower": (y - down).tolist() if errors else None} for l, y, _ in series}


one, two = [("Series 1", A, "#4c78a8")], [("Batch A", A, "#4c78a8"), ("Batch B", B, "#e8a33d")]
figure("bars", one, True)
figure("bars-grouped", two, True)
# the edges of outlined bars beside each other are lines too, and no error bars
figure("bars-outlined", two, False, edgecolor="black", linewidth=1.2)
json.dump(truth, open(os.path.join(HERE, "error-bars.json"), "w"), indent=1)
