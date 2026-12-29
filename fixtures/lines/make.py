"""Line charts whose curves are known: `python3 fixtures/lines/make.py`, truth in lines.json."""
import json, os
import matplotlib
matplotlib.use("Agg")
import matplotlib.pyplot as plt
import numpy as np

HERE = os.path.dirname(os.path.abspath(__file__))
truth = {}
x = np.linspace(0.5, 9.5, 200)


def figure(name, curves, grid=None, ext="png", width=1.6, legend=False, **save):
    fig, ax = plt.subplots(figsize=(6.4, 4.2), dpi=100)
    if grid:
        ax.grid(axis="y", **grid)
        ax.set_axisbelow(True)
    for label, y, color in curves:
        ax.plot(x, y, color=color, lw=width, label=label)
    ax.set(xlim=(0, 10), ylim=(0, 60), xlabel="Time (h)", ylabel="Yield (%)")
    if legend:
        ax.legend(loc="center left", bbox_to_anchor=(1.0, 0.5))
    fig.tight_layout()
    fig.savefig(os.path.join(HERE, f"{name}.{ext}"), **save)
    plt.close(fig)
    truth[name] = {l: [[round(float(a), 3), round(float(b), 3)] for a, b in zip(x[::20], y[::20])] for l, y, _ in curves}


rise, fall = 8 + 45 * (1 - np.exp(-x / 3)), 25 + 12 * np.sin(x / 1.6)
# a gray grid, and a series dark enough for the grid to pass for its edge
figure("grid", [("Patents", rise, "#a01010"), ("Journals", fall, "#1c3f6e")], grid=dict(color="#a8a8a8", lw=0.9), legend=True, metadata={"Software": None})
figure("grid-dotted", [("Series 1", rise, "black")], grid=dict(color="black", lw=0.8, ls=":"), metadata={"Software": None})
# a hairline in a compressed picture
figure("hairline", [("Series 1", fall, "black")], ext="jpg", width=0.45, pil_kwargs=dict(quality=60))
figure("faint", [("Series 1", rise, "#606060")], ext="jpg", width=0.35, pil_kwargs=dict(quality=70))
json.dump(truth, open(os.path.join(HERE, "lines.json"), "w"), indent=1)
