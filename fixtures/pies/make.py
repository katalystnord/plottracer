"""Pies whose shares are known: `python3 fixtures/pies/make.py`, truth in pies.json."""
import json, math, os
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


def drawn(name, pies, size=(7, 5), dpi=110):
    """Pies drawn slice by slice: half ones, gauges, several, and tilted ones with a wall under their top, `high` times as
    high as wide, with the slices meeting `up` of the half height above the middle, as perspective has it."""
    fig = plt.figure(figsize=size, dpi=dpi)
    ax = fig.add_axes([0, 0, 1, 1])
    ax.set_xlim(0, size[0]), ax.set_ylim(0, size[1]), ax.axis("off")
    for p in pies:
        x, y, r, high, up = p["x"], p["y"], p["r"], p.get("high", 1), p.get("up", 0)
        total, sweep, hole = sum(v for _, v in p["parts"]), p.get("sweep", 360), p.get("hole", 0)

        def at(turn, out=1.0):
            u, v = out * math.cos(math.radians(turn)), out * math.sin(math.radians(turn))
            by = 1 + up * v
            return x + r * u * math.sqrt(1 - up * up) / by, y + r * high * (v + up) / by

        turn, edges = p.get("start", 90), []
        for n, v in p["parts"]:
            edges.append((turn, turn - sweep * v / total, n))
            turn = edges[-1][1]
        wall = p.get("wall", 0) * r
        for (a, b, n), c in zip(edges, p.get("colors", TAB)):
            rim = [at(a + (b - a) * k / 90) for k in range(91)]
            if wall:
                front = [q for q in rim if q[1] <= y]
                if front:
                    dark = [0.6 * int(c[k:k + 2], 16) / 255 for k in (1, 3, 5)]
                    ax.add_patch(plt.Polygon(front + [(q[0], q[1] - wall) for q in front[::-1]], facecolor=dark, linewidth=0, zorder=1))
            inner = [at(b + (a - b) * k / 90, hole) for k in range(91)] if hole else [at(0, 0)]
            ax.add_patch(plt.Polygon(rim + inner, facecolor=c, edgecolor=p.get("edge", "none"), linewidth=1, zorder=2))
            q = at((a + b) / 2, (1 + hole) / 2 if hole else 0.65)
            ax.text(*q, f"{100 * (a - b) / sweep:.0f}%", ha="center", va="center", fontsize=8, zorder=3)
    fig.savefig(os.path.join(HERE, name + ".png"), metadata={"Software": None})
    plt.close(fig)
    of = [[[n, 100 * v / sum(w for _, w in p["parts"])] for n, v in p["parts"]] for p in pies]
    truth[name] = {"sweep": pies[0].get("sweep", 360), "meets": 100 * pies[0].get("up", 0), "slices": of[0]} | ({"pies": of} if len(of) > 1 else {})


drawn("tilted", [dict(x=3.5, y=2.6, r=2.4, high=0.6, wall=0.18, parts=SOURCES)])
drawn("perspective", [dict(x=3.5, y=2.6, r=2.4, high=0.7, up=0.2, wall=0.15, parts=SOILS)])
drawn("half", [dict(x=3.5, y=1.2, r=2.6, sweep=180, start=180, parts=SOILS)])
drawn("gauge", [dict(x=3.5, y=2.2, r=1.9, sweep=240, start=210, hole=0.6, parts=SOILS, edge="white")])
drawn("several", [dict(x=1.8, y=2.5, r=1.4, parts=SOILS), dict(x=5.2, y=2.5, r=1.4, parts=SOURCES)])
def printed(name, parts, words, title=None, legend=None, bar=None, middle=None, clear=False, out=None, size=(8, 6), dpi=110):
    """A pie with its own words on the slices, which need not be what is drawn: `words` one for each slice, `legend` its
    names in rows beside each other under the pie, `bar` a bar beside it with numbers of its own, `middle` print over the
    middle of the pie."""
    fig = plt.figure(figsize=size, dpi=dpi)
    ax = fig.add_axes([0, 0, 1, 1])
    ax.set_xlim(0, size[0]), ax.set_ylim(0, size[1]), ax.axis("off")
    x, y, r, turn, total = 3.0, 3.1, 2.0, 90.0, sum(v for _, v in parts)
    for k, ((n, v), w) in enumerate(zip(parts, words)):
        end, c = turn - 360 * v / total, TAB[k]
        mid = math.radians((turn + end) / 2)
        far = 0.35 * r if out == k else 0
        cx, cy = x + far * math.cos(mid), y + far * math.sin(mid)
        ax.add_patch(plt.matplotlib.patches.Wedge((cx, cy), r, end, turn, facecolor=c, edgecolor="none"))
        ax.text(cx + 0.62 * r * math.cos(mid), cy + 0.62 * r * math.sin(mid), w, ha="center", va="center", fontsize=11, color="white" if not clear else "black")
        turn = end
    if title:
        ax.text(x, 5.6, title, ha="center", va="center", fontsize=18)
    if middle:
        ax.text(x, y, middle, ha="center", va="center", fontsize=11, weight="bold")
    for k, (n, row, at) in enumerate(legend or []):
        ax.add_patch(plt.Rectangle((at, 0.72 - 0.42 * row), 0.17, 0.17, facecolor=TAB[k], edgecolor="black", linewidth=1))
        ax.text(at + 0.28, 0.8 - 0.42 * row, n, ha="left", va="center", fontsize=16)
    at = y - 1.2
    for (n, v), c in zip(bar or [], ["#6aa84f", "#4472c4", "#ffc000"]):
        ax.add_patch(plt.Rectangle((6.4, at), 1.1, 2.4 * v / sum(b for _, b in bar), facecolor=c))
        ax.text(6.95, at + 1.2 * v / sum(b for _, b in bar), f"{n}, {v}%", ha="center", va="center", fontsize=9, color="white")
        at += 2.4 * v / sum(b for _, b in bar)
    fig.savefig(os.path.join(HERE, name + ".png"), metadata={"Software": None}, transparent=clear)
    plt.close(fig)
    truth[name] = {"start": 90, "slices": [[n, 100 * v / total] for n, v in parts]}


DAY = [("school", 25), ("sleeping", 34), ("music", 25), ("playing", 8), ("tv", 8)]
printed("legend-in-rows", DAY, [f"{v}%" for _, v in DAY], title="Activities", clear=True,
        legend=[("school", 0, 2.4), ("sleeping", 0, 0.5), ("music", 1, 3.0), ("playing", 0, 4.0), ("tv", 1, 1.6)])
printed("drawn-wrong", [("Singing", 17.1), ("Painting", 37.7), ("Dancing", 6.2), ("Reading Books", 13.9), ("Others", 25.1)],
        ["Singing\n16%", "Painting\n30%", "Dancing\n10%", "Reading\nBooks\n20%", "Others\n24%"], title="Number of Students")
printed("bar-of-pie", [("Certificate", 12), ("Non-First-Time Graduates", 26), ("Bachelor's Degree", 41), ("Associate Degree", 21)],
        ["Certificate,\n12%", "Non-First-Time\nGraduates, 26%", "Bachelor's\nDegree, 41%", "Associate\nDegree, 21%"], title="Graduate Profile", out=1,
        middle="First-Time\nGraduates, 74%", bar=[("Certificate", 6), ("AA", 5), ("BA", 15)])
printed("counts", [("Oak", 48), ("Pine", 30), ("Birch", 24), ("Ash", 18)], ["Oak\n48", "Pine\n30", "Birch\n24", "Ash\n18"], title="Trees")
printed("one-wrong", SOILS, ["Clay\n12%", "Silt\n33%", "Sand\n45%", "Gravel\n15%"], title="Soil")
printed("sum-is-104", [("Clay", 12.2), ("Silt", 33.0), ("Sand", 39.6), ("Gravel", 15.2)], ["Clay\n13%", "Silt\n34%", "Sand\n41%", "Gravel\n16%"], title="Soil")
def one_color(name, parts, apart=0.09, high=0.7, wall=0.3, size=(8.4, 4), dpi=110):
    """One pie drawn twice in a single color: tilted with its slices standing apart, so that their side walls are seen
    between them, and flat with only thin white lines."""
    fig = plt.figure(figsize=size, dpi=dpi)
    ax = fig.add_axes([0, 0, 1, 1])
    ax.set_xlim(0, size[0]), ax.set_ylim(0, size[1]), ax.axis("off")
    x, y, r, turn, total, tops = 2.1, 2.1, 1.6, 90.0, sum(v for _, v in parts), []
    for n, v in parts:
        end = turn - 360 * v / total
        mid = math.radians((turn + end) / 2)
        c = (apart * math.cos(mid), apart * math.sin(mid))
        flat = [c] + [(c[0] + math.cos(math.radians(turn + (end - turn) * k / 90)), c[1] + math.sin(math.radians(turn + (end - turn) * k / 90))) for k in range(91)]
        tops.append(([(x + r * u, y + r * high * w) for u, w in flat], mid, n, v))
        turn = end
    # the farthest first: each hides what is behind it
    for top, mid, n, v in sorted(tops, key=lambda t: -math.sin(t[1])):
        for a, b in zip(top, top[1:] + top[:1]):
            ax.add_patch(plt.Polygon([a, b, (b[0], b[1] - wall), (a[0], a[1] - wall)], facecolor="#0c2c4c", linewidth=0.5, edgecolor="#0c2c4c"))
        ax.add_patch(plt.Polygon(top, facecolor="#1e6ebf", linewidth=0))
        ax.text(x + r * (0.62 + apart) * math.cos(mid), y + r * high * (0.62 + apart) * math.sin(mid), f"{n}\n{v}%", ha="center", va="center", fontsize=8, color="white")
    turn, x = 90.0, 6.3
    for n, v in parts:
        end = turn - 360 * v / total
        mid = math.radians((turn + end) / 2)
        ax.add_patch(plt.matplotlib.patches.Wedge((x, y), r, end, turn, facecolor="#1e6ebf", edgecolor="white", linewidth=0.8))
        ax.text(x + 0.62 * r * math.cos(mid), y + 0.62 * r * math.sin(mid), f"{n}\n{v}%", ha="center", va="center", fontsize=9, color="white")
        turn = end
    fig.savefig(os.path.join(HERE, name + ".png"), metadata={"Software": None})
    plt.close(fig)
    of = [[n, 100 * v / total] for n, v in parts]
    truth[name] = {"slices": of, "pies": [of, of]}


one_color("one-color", [("Northeast", 25), ("Southeast", 22), ("Midwest", 20), ("Northwest", 17), ("Southwest", 16)])
printed("numbers-in-legend", DAY, [""] * 5, title="Activities", legend=[(f"{n} ({v}%)", k // 3, 0.4 + 2.6 * (k % 3)) for k, (n, v) in enumerate(DAY)])


def venn(name):
    """A pie, and beside it two whole circles that cross: only one of the two drawings is a pie."""
    fig = plt.figure(figsize=(14.5, 6.8), dpi=110)
    ax = fig.add_axes([0.02, 0.1, 0.42, 0.7])
    ax.pie([57, 43], colors=["#1f66d0", "#0f9384"], startangle=90, counterclock=False, wedgeprops={"edgecolor": "white"})
    ax = fig.add_axes([0.5, 0.1, 0.48, 0.7])
    for x, c in ((-0.55, "#1f66d0"), (0.55, "#0f9384")):
        ax.add_patch(plt.Circle((x, 0), 1, facecolor=c, edgecolor=c, alpha=0.22, linewidth=2))
    for x, s in ((-1, "40"), (0, "20"), (1, "25")):
        ax.text(x, 0, s, ha="center", fontsize=18, weight="bold")
    ax.set_xlim(-2.2, 2.2), ax.set_ylim(-1.4, 1.4), ax.set_aspect("equal"), ax.set_xticks([]), ax.set_yticks([])
    fig.savefig(os.path.join(HERE, name + ".png"), metadata={"Software": None})
    plt.close(fig)


venn("venn")


def title_in_its_color(name, parts):
    fig, ax = plt.subplots(figsize=(6, 5), dpi=110)
    ax.pie([v for _, v in parts], colors=["#1f66d0", "#86aef5", "#0f9384", "#62666c"], startangle=90, counterclock=False, wedgeprops={"edgecolor": "white"})
    # the color comes again above the last slice, as a line of a subtitle does
    ax.add_patch(plt.Rectangle((-1.0, 1.2), 1.4, 0.07, facecolor="#62666c", clip_on=False))
    fig.savefig(os.path.join(HERE, name + ".png"), metadata={"Software": None})
    plt.close(fig)
    truth[name] = {"slices": [list(p) for p in parts]}


title_in_its_color("title-in-its-color", [("Login", 50), ("Billing", 30), ("Access", 14), ("Other", 6)])
json.dump(truth, open(os.path.join(HERE, "pies.json"), "w"), indent=1)
