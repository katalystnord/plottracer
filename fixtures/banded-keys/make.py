"""Heatmaps whose color key is drawn in bands, and what their cells and edges are: python3 make.py"""
import json, os
import matplotlib
matplotlib.use("Agg")
import matplotlib.pyplot as plt
from matplotlib.colors import BoundaryNorm
import numpy as np

here = os.path.dirname(os.path.abspath(__file__))
said = {}


def one(name, edges, cmap, ext="png", horizontal=False, extra=None, frame=True):
    n = len(edges) - 1
    band = (np.arange(6)[None, :] + 2 * np.arange(4)[:, None]) % n
    z = np.array(edges)[band] + 0.5 * np.diff(edges)[band]
    fig, ax = plt.subplots(figsize=(6.6, 4.6), dpi=110)
    m = ax.pcolormesh(np.arange(7), np.arange(5) * 10, z, norm=BoundaryNorm(edges, plt.get_cmap(cmap).N), cmap=cmap)
    ax.set_xlabel("Distance (km)"); ax.set_ylabel("Depth (m)")
    bar = fig.colorbar(m, ticks=edges, orientation="horizontal" if horizontal else "vertical", drawedges=bool(extra))
    fig.tight_layout()
    fig.canvas.draw()
    h = fig.get_figheight() * fig.dpi
    fig.savefig(os.path.join(here, f"{name}.{ext}"), dpi=110, **({"pil_kwargs": {"quality": 80}} if ext == "jpg" else {}))
    b = bar.ax.get_window_extent()
    a = ax.get_window_extent()
    said[name] = {
        "file": f"{name}.{ext}", "edges": edges, "band": band.tolist(),
        "axes": [a.x0, h - a.y1, a.x1, h - a.y0], "key": [b.x0, h - b.y1, b.x1, h - b.y0],
    }
    plt.close(fig)


one("even", [0, 10, 20, 30, 40, 50], "viridis")
one("soft", [-2, -1, 0, 1, 2], "RdBu_r", ext="jpg")
one("unequal", [0, 1, 5, 20, 100], "YlOrRd")
one("steps", [0, 10, 20, 50, 100], "viridis")
one("across", [0, 25, 50, 75, 100, 125, 150, 175, 200], "Greys", horizontal=True)
one("lines", [5, 10, 15, 20], "plasma", extra=True)
with open(os.path.join(here, "keys.json"), "w") as f:
    json.dump(said, f)
