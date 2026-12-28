"""Many figures of lines with bands in random styles, with their edges in pixels: python3 many.py FOLDER [COUNT]"""
import io, json, os, random, sys
import matplotlib
matplotlib.use("Agg")
import matplotlib.pyplot as plt
import numpy as np
from PIL import Image

out, count = sys.argv[1], int(sys.argv[2]) if len(sys.argv) > 2 else 200
os.makedirs(out, exist_ok=True)
said = {}
for k in range(count):
    r = random.Random(k)
    look = r.choice(["default", "default", "ggplot", "bmh", "seaborn-v0_8-whitegrid", "seaborn-v0_8-darkgrid", "classic"])
    dpi = r.choice([80, 100, 150, 200]); n = r.choice([1, 1, 2, 3]); m = r.choice([12, 30, 60])
    alpha = r.choice([0.12, 0.2, 0.3, 0.4, 0.5]); lw = r.choice([1, 1.5, 2, 3]); edge = r.choice(["none", "none", "line", "dashed"])
    ls = r.choice(["-", "-", "-", "--", "-."]); mark = r.choice(["", "", "o", "s"]) if m == 12 else ""
    gray = n == 1 and r.random() < 0.3; quality = r.choice([None, None, 90, 75])
    with plt.style.context(look):
        fig, ax = plt.subplots(figsize=(r.uniform(4, 7), r.uniform(3, 5)), dpi=dpi)
        if r.random() < 0.3:
            ax.grid(True)
        x = np.linspace(0, 10, m); drawn = []
        colors = r.sample(["tab:blue", "tab:orange", "tab:green", "tab:red", "tab:purple", "k", "#e377c2", "teal"], n)
        for i in range(n):
            c = colors[i]; f = r.uniform(0.3, 1.2); p = r.uniform(0, 6)
            y = r.uniform(-10, 10) + r.uniform(-3, 3) * x + 5 * np.sin(f * x + p)
            up = 2 + abs(r.gauss(0, 2)) + abs(np.sin(x * r.uniform(0.1, 0.5) + p)) * 3; down = up * r.choice([1, 1, 0.6, 1.5])
            shade = "0.5" if gray else c
            ax.fill_between(x, y - down, y + up, color=shade, alpha=alpha, lw=0)
            if edge != "none":
                for e in (y - down, y + up):
                    ax.plot(x, e, color=shade, lw=0.8, ls="-" if edge == "line" else "--")
            ax.plot(x, y, color=c, lw=lw, ls=ls, marker=mark)
            drawn.append((c, y, y - down, y + up))
        ax.margins(y=0.08); fig.canvas.draw()
        b = io.BytesIO(); fig.savefig(b, dpi=dpi); a = Image.open(b).convert("RGB")
        if quality:
            q = io.BytesIO(); a.save(q, "JPEG", quality=quality); a = Image.open(q).convert("RGB")
        a.save(os.path.join(out, f"{k}.png")); h = a.size[1]
        px = lambda ys: [[float(u), float(h - v)] for u, v in ax.transData.transform(np.column_stack([x, ys]))]
        said[str(k)] = {"style": f"{look} dpi {dpi} n {n} m {m} alpha {alpha} lw {lw} edge {edge} ls {ls} mark {mark} gray {gray} q {quality}", "series": {
            str(i): {"color": [round(255 * v) for v in matplotlib.colors.to_rgb(c)], "line": px(y), "bands": [[px(lo), px(hi)]]} for i, (c, y, lo, hi) in enumerate(drawn)}}
        plt.close(fig)
json.dump(said, open(os.path.join(out, "bands.json"), "w"))
