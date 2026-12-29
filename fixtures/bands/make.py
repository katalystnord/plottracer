"""Lines with bands around them, and where their edges are, in pixels: python3 make.py"""
import json, os
import matplotlib
matplotlib.use("Agg")
import matplotlib.pyplot as plt
import numpy as np

here = os.path.dirname(os.path.abspath(__file__))
x = np.linspace(0, 10, 41)
said = {}


def keep(name, fig, ax, series, ext="png"):
    """series: name -> (color, line, [(low, high), ...])"""
    fig.canvas.draw()
    fig.savefig(os.path.join(here, f"{name}.{ext}"), dpi=110, **({"pil_kwargs": {"quality": 80}} if ext == "jpg" else {}))
    if ext == "jpg":  # kept as the picture it decodes to, with its compression's noise
        from PIL import Image
        jpg = os.path.join(here, f"{name}.jpg")
        Image.open(jpg).save(os.path.join(here, f"{name}.png")); os.remove(jpg); ext = "png"
    h = fig.get_figheight() * 110
    def px(ys, xs=x):
        return [[round(float(a), 2), round(float(h - b), 2)] for a, b in ax.transData.transform(np.column_stack([xs, ys]))]
    (x0, x1), (y0, y1) = ax.get_xlim(), ax.get_ylim()
    x0, x1, y0, y1 = 0, 10, round(y0) if y0 > 0 else 0, round(y1)
    a, b = (dict(zip(("px", "py"), p)) for p in px([y0, y1], [x0, x1]))
    said[name] = {"imageWidth": 704, "imageHeight": 484, "calibration": {"anchors": {
        "x1": {**a, "value": x0}, "x2": {"px": b["px"], "py": a["py"], "value": x1},
        "y1": {**a, "value": y0}, "y2": {"px": a["px"], "py": b["py"], "value": y1}}}, "series": {
        n: {"color": [round(255 * c) for c in matplotlib.colors.to_rgb(col)], "line": px(y), "bands": [[px(lo), px(hi)] for lo, hi in bands]}
        for n, (col, y, bands) in series.items()}}
    plt.close(fig)


def new():
    fig, ax = plt.subplots(figsize=(6.4, 4.4), dpi=110)
    ax.set_xlim(-0.4, 10.4); ax.set_ylim(0, 60)
    return fig, ax


y1, w1 = 20 + 2.5 * x + 4 * np.sin(x), 4 + 0.4 * x
y2, w2 = 42 - 2.2 * x + 3 * np.cos(x), 5 + 0.2 * x

fig, a = new(); a.grid(True)
a.plot(x, y1, color="tab:blue"); a.fill_between(x, y1 - w1, y1 + 1.4 * w1, color="tab:blue", alpha=0.2)
keep("one", fig, a, {"A": ("tab:blue", y1, [(y1 - w1, y1 + 1.4 * w1)])})

fig, a = new()
for y, w, c in ((y1, w1, "tab:orange"), (y2, w2, "tab:green")):
    a.plot(x, y, color=c); a.fill_between(x, y - w, y + w, color=c, alpha=0.3, lw=0)
keep("two", fig, a, {"A": ("tab:orange", y1, [(y1 - w1, y1 + w1)]), "B": ("tab:green", y2, [(y2 - w2, y2 + w2)])})

# three over each other along the whole way: hardly a point where one lies alone
fig, a = new(); a.grid(True); of = {}
for n, y, w, c in (("A", 26 + 1.2 * x + 3 * np.sin(x), 9 + 0.3 * x, "tab:blue"), ("B", 34 + 0.3 * x + 2 * np.cos(x), 12 - 0.2 * x, "tab:orange"), ("C", 30 + 2 * np.sin(0.7 * x + 2), 10 + 0.2 * x, "tab:green")):
    a.fill_between(x, y - w, y + 1.2 * w, color=c, alpha=0.3, lw=0); a.plot(x, y, color=c)
    of[n] = (c, y, [(y - w, y + 1.2 * w)])
keep("three", fig, a, of)

fig, a = new(); a.set_facecolor("#ebebeb"); a.grid(True, color="white"); a.set_axisbelow(True)
for s in a.spines.values():
    s.set_visible(False)
a.fill_between(x, y1 - w1, y1 + w1, color="#999999", alpha=0.4, lw=0); a.plot(x, y1, color="#3366ff", lw=2)
keep("gray", fig, a, {"A": ("#3366ff", y1, [(y1 - w1, y1 + w1)])})

fig, a = new(); xm = x[::4]; ym = y1[::4]; wm = w1[::4] + 3
a.fill_between(xm, ym - wm, ym + wm, color="tab:red", alpha=0.15, lw=0)
for e in (ym - wm, ym + wm):
    a.plot(xm, e, color="tab:red", lw=1)
a.plot(xm, ym, "o-", color="tab:red")
fig.canvas.draw(); keep_x, x = x, xm
keep("outlined", fig, a, {"A": ("tab:red", ym, [(ym - wm, ym + wm)])}); x = keep_x

fig, a = new(); a.grid(True)
a.fill_between(x, y1 - w1, y1 + w1, color="tab:purple", alpha=0.25, lw=0); a.plot(x, y1, color="tab:purple")
keep("soft", fig, a, {"A": ("tab:purple", y1, [(y1 - w1, y1 + w1)])}, "jpg")

fig, a = new()
a.fill_between(x, y1 - 2 * w1, y1 + 2 * w1, color="tab:blue", alpha=0.2, lw=0); a.fill_between(x, y1 - w1, y1 + w1, color="tab:blue", alpha=0.3, lw=0)
a.plot(x, y1, color="tab:blue")
keep("nested", fig, a, {"A": ("tab:blue", y1, [(y1 - w1, y1 + w1), (y1 - 2 * w1, y1 + 2 * w1)])})

fig, a = new(); a.set_ylim(18, 50)
a.fill_between(x, y1 - w1, y1 + w1, color="tab:blue", alpha=0.2, lw=0); a.plot(x, y1, color="tab:blue")
keep("cut", fig, a, {"A": ("tab:blue", y1, [(y1 - w1, y1 + w1)])})

# none of these is a band around its line
fig, a = new()
a.fill_between(x, 0, y1, color="tab:blue", alpha=0.3, lw=0); a.plot(x, y1, color="tab:blue")
keep("area", fig, a, {"A": ("tab:blue", y1, [])})

fig, a = new()
a.bar(x[::4], y1[::4] + 8, width=0.7, color="0.8"); a.plot(x[::4], y1[::4], "o-", color="tab:red")
fig.canvas.draw(); x = xm
keep("bars", fig, a, {"A": ("tab:red", ym, [])}); x = keep_x

fig, a = new()
a.axvspan(3, 7, color="tab:orange", alpha=0.2, lw=0); a.plot(x, y1, color="tab:blue")
keep("part", fig, a, {"A": ("tab:blue", y1, [])})

fig, a = new()
a.fill_between(x, y2 - w2, y2 + w2, color="tab:green", alpha=0.3, lw=0); a.plot(x, y2, color="tab:green"); a.plot(x, y1, color="0.1")
keep("crossing", fig, a, {"A": ("0.1", y1, []), "B": ("tab:green", y2, [(y2 - w2, y2 + w2)])})

json.dump(said, open(os.path.join(here, "bands.json"), "w"))
