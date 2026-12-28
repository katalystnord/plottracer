"""Many box plots in random styles, with every mark in pixels: python3 many.py FOLDER [COUNT]"""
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
    r = random.Random(k); g = np.random.default_rng(k)
    look = r.choice(["default", "default", "ggplot", "bmh", "seaborn-v0_8-whitegrid", "seaborn-v0_8-darkgrid", "classic"])
    dpi = r.choice([80, 100, 150, 200]); lying = r.random() < 0.4; cats = r.randint(2, 8); groups = r.choice([1, 1, 1, 2, 3])
    fill = r.choice(["none", "white", "color", "color", "pale"]); lw = r.choice([0.8, 1, 1.5, 2]); wls = r.choice(["-", "-", "--", ":"])
    caps = r.random() < 0.8; mean = r.choice([None, None, "o", "*", "D"]); notch = r.random() < 0.12; fly = r.choice(["o", "+", "x", ".", "*"])
    quality = r.choice([None, None, 90, 75]); inked = r.random() < 0.5
    with plt.style.context(look):
        size = (r.uniform(4, 8), r.uniform(3, 5)); fig, ax = plt.subplots(figsize=size[::-1] if lying else size, dpi=dpi)
        if r.random() < 0.3:
            ax.grid(True)
        colors = r.sample(["tab:blue", "tab:orange", "tab:green", "tab:red", "tab:purple", "0.6", "#e377c2", "teal"], groups)
        width = r.uniform(0.35, 0.8) / groups; drawn = []
        for i in range(groups):
            data = [g.normal(r.uniform(-5, 5), r.uniform(0.5, 3), r.choice([12, 40, 150])) for _ in range(cats)]
            at = [c + 1 + (i - (groups - 1) / 2) * width * 1.15 for c in range(cats)]
            c = colors[i]; line = c if inked and fill in ("none", "white") else "k"
            face = {"none": "none", "white": "white", "color": c, "pale": matplotlib.colors.to_rgba(c, 0.35)}[fill]
            b = ax.boxplot(data, positions=at, widths=width, orientation="horizontal" if lying else "vertical", patch_artist=True, notch=notch, showmeans=bool(mean), showcaps=caps,
                           manage_ticks=False, boxprops=dict(facecolor=face, edgecolor=line, lw=lw), whiskerprops=dict(color=line, lw=lw, ls=wls), capprops=dict(color=line, lw=lw),
                           medianprops=dict(color=r.choice(["k", "tab:orange", "red"]) if fill != "color" else "k", lw=lw * r.choice([1, 2])),
                           flierprops=dict(marker=fly, markersize=r.choice([3, 5, 7])), meanprops=dict(marker=mean, markersize=5))
            for s, x in zip(matplotlib.cbook.boxplot_stats(data), at):
                drawn.append((x, width, [s["whislo"], s["q1"], s["med"], s["q3"], s["whishi"]], list(s["fliers"])))
        (ax.set_yticks if lying else ax.set_xticks)(range(1, cats + 1), [f"C{c}" for c in range(cats)])
        fig.canvas.draw(); buf = io.BytesIO(); fig.savefig(buf, dpi=dpi); a = Image.open(buf).convert("RGB")
        if quality:
            q = io.BytesIO(); a.save(q, "JPEG", quality=quality); a = Image.open(q).convert("RGB")
        a.save(os.path.join(out, f"{k}.png")); h = a.size[1]
        def px(x, v):
            u, w = ax.transData.transform((v, x) if lying else (x, v)); return (float(u), float(h - w))
        boxes = []
        for x, w, m, far in drawn:
            across, along = (1, 0) if lying else (0, 1)
            marks = [px(x, v)[along] for v in m]
            boxes.append({"x": px(x, m[2])[across], "w": abs(px(x + w, m[2])[across] - px(x, m[2])[across]), "marks": marks, "outliers": [px(x, v)[along] for v in far]})
        p = ax.get_window_extent()
        said[str(k)] = {"plot": {"x0": p.x0, "y0": h - p.y1, "width": p.width, "height": p.height}, "lying": lying, "boxes": boxes,
                        "style": f"{look} dpi {dpi} cats {cats} groups {groups} fill {fill} lw {lw} wls {wls} caps {caps} mean {mean} notch {notch} fly {fly} q {quality} lying {lying}"}
        plt.close(fig)
json.dump(said, open(os.path.join(out, "boxes.json"), "w"))
