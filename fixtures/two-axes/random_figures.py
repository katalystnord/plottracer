"""random_figures.py FOLDER SEED N: figures with a value axis on either side, and the truth of every series.
How the figure says which series is whose is one of: both (numbers and titles in color), titles, right (only that axis in
color, the left series black), none (only words say it).
same-numbers.png, across.png, one-row.png and compressed.png beside this file are t008, t045, t023 and t003 of `random_figures.py FOLDER 1 60`."""
import json, os, random, sys
import matplotlib
matplotlib.use("Agg")
import matplotlib.pyplot as plt
import numpy as np

out = sys.argv[1]; os.makedirs(out, exist_ok=True); random.seed(int(sys.argv[2])); truth = {}
inks = ["tab:blue", "tab:red", "tab:green", "tab:orange", "tab:purple", "#1b7a5a", "#b4472e", "#1f3a68", "#c2185b"]
for i in range(int(sys.argv[3])):
    says = random.choice(["both", "both", "titles", "right", "none"])
    colors = random.sample(inks, 2)
    if says == "right":
        colors[0] = "black"
    fig, a = plt.subplots(figsize=random.choice([(6, 4), (7, 4.6), (9, 7)]), dpi=random.choice([75, 100, 150]))
    b = a.twinx(); n = random.choice([8, 13, 40]); x = np.linspace(0, random.choice([10, 24, 100]), n)
    series = {}; handles = []
    for ax, c, name in zip((a, b), colors, ("Yield", "Purity")):
        top = random.choice([1, 5, 12, 60, 100, 800]); f = random.choice([0.5, 1, 1.5]); p = random.random() * 6
        y = top * (0.5 + 0.35 * np.sin(f * 6 * x / x[-1] + p))
        handles += ax.plot(x, y, random.choice(["-", "-", "o-", "s-", "--"]), color=c, lw=random.choice([1.2, 2]), ms=5, label=name)
        ax.set_ylim(0, top); ax.set_ylabel(name + random.choice([" (%)", " (g/L)", " (a.u.)"]), color=c if says in ("both", "titles", "right") else "black")
        if says in ("both", "right"):
            ax.tick_params(axis="y", colors=c)
        series[name] = {"top": top, "points": [[float(u), float(v)] for u, v in zip(x, y)]}
    a.set_xlabel("Time (h)"); a.set_xlim(0, x[-1])
    where = random.choice(["in", "above", "none"])
    if where == "in": a.legend(handles=handles, loc="best", fontsize=9)
    if where == "above": a.legend(handles=handles, loc="lower center", bbox_to_anchor=(0.5, 1.0), ncol=2, fontsize=9)
    fig.tight_layout(); f = f"t{i:03}." + random.choice(["png", "png", "jpg"]); fig.savefig(os.path.join(out, f)); plt.close(fig)
    truth[f] = {"says": says, "legend": where, "series": series}
json.dump(truth, open(os.path.join(out, "truth.json"), "w"))
