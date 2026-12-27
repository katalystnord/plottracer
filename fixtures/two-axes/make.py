"""Figures with an axis at the right, and what their axes say, in pixels: python3 make.py"""
import json, os
import matplotlib
matplotlib.use("Agg")
import matplotlib.pyplot as plt
import numpy as np

here = os.path.dirname(os.path.abspath(__file__))
x = np.linspace(0, 10, 41)
said = {}


def keep(name, fig, left, right, pdf=False):
    for ext in ["png"] + (["pdf"] if pdf else []):
        fig.savefig(os.path.join(here, f"{name}.{ext}"), dpi=110)
    h = fig.get_figheight() * fig.dpi
    def ends(ax):
        if ax is None:
            return None
        lo, hi = ax.get_ylim()
        return [[h - ax.transData.transform((ax.get_xlim()[0], v))[1], v] for v in (lo, hi)]
    said[name] = {"left": ends(left), "right": ends(right)}
    plt.close(fig)


def new(size=(7, 4.6)):
    fig, ax = plt.subplots(figsize=size, dpi=110)
    return fig, ax


fig, a = new()
a.plot(x, 20 + 3 * x, color="tab:blue"); a.set_xlabel("Time (h)"); a.set_ylabel("Temperature (C)"); a.set_ylim(0, 60)
b = a.twinx(); b.plot(x, 1.2 - 0.08 * x, color="tab:red"); b.set_ylabel("Pressure (bar)"); b.set_ylim(0, 1.4)
fig.tight_layout(); keep("lines", fig, a, b, pdf=True)

fig, a = new((6, 4))
a.bar(["Jan", "Feb", "Mar", "Apr", "May"], [30, 45, 60, 38, 52], color="0.7"); a.set_ylabel("Rain (mm)"); a.set_ylim(0, 80)
b = a.twinx(); b.plot(range(5), [2, 4, 9, 14, 19], "o-", color="tab:red"); b.set_ylabel("Temperature (C)"); b.set_ylim(0, 25)
fig.tight_layout(); keep("bars", fig, a, b)

fig, a = new((6.4, 4.4))
a.plot(x, 5 * np.sin(x), color="k"); a.set_xlabel("Dose"); a.set_ylabel("Response"); a.set_ylim(-8, 8)
b = a.twinx(); b.semilogy(x, 10 ** (x / 3), color="tab:green"); b.set_ylabel("Counts"); b.set_ylim(1, 1e4)
fig.tight_layout(); keep("log", fig, a, b)

fig, a = new((6.4, 4.4))
s = a.scatter(x, np.cos(x), c=x * 7, cmap="viridis"); a.set_xlabel("x"); a.set_ylabel("y"); a.set_ylim(-1.5, 1.5)
fig.colorbar(s); fig.tight_layout(); keep("color-key", fig, a, None, pdf=True)

fig, a = new((5, 4))
a.plot(x, x ** 2, color="tab:purple"); a.set_xlabel("Distance (m)"); a.set_ylim(0, 120)
a.yaxis.tick_right(); a.yaxis.set_label_position("right"); a.set_ylabel("Height (m)")
fig.tight_layout(); keep("right-only", fig, None, a)

with open(os.path.join(here, "axes.json"), "w") as f:
    json.dump(said, f, indent=1)
