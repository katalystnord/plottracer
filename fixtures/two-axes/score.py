"""score.py FOLDER READ [-v]: FOLDER from random_figures.py; READ holds `plottracer read FIGURE --to json --out READ/FIGURE.json`.
A series is right where what was read lies on it, in its own values, over most of its length."""
import collections, json, os, sys
import numpy as np
T = json.load(open(sys.argv[1] + "/truth.json")); tally = collections.defaultdict(collections.Counter)
for f, t in sorted(T.items()):
    p = f"{sys.argv[2]}/{f}.json"; graphs = []
    if os.path.exists(p):
        d = json.load(open(p)); graphs = [g["data"]["series"] for g in d["graphs"]] if "graphs" in d else [d["series"]]
    row = []
    for name, s in t["series"].items():
        P = np.array(s["points"]); best = "missing"
        everything = [np.array([[q["X"], q["Y"]] for q in r["points"] if q.get("X") is not None and q.get("Y") is not None]) for g in graphs for r in g]
        good = [q for q in everything if len(q) and np.mean(np.abs(q[:, 1] - np.interp(q[:, 0], P[:, 0], P[:, 1])) < 0.03 * s["top"]) > 0.85]
        if good:
            q = np.concatenate(good); at = np.linspace(P[0, 0], P[-1, 0], 30)
            best = "right" if np.mean([np.min(np.abs(q[:, 0] - u)) < 0.05 * P[-1, 0] for u in at]) > 0.8 else "part"
        row.append(best)
    key = "read" if graphs else "axes not read"
    tally[t["says"]][key + ": " + ("both right" if row == ["right"] * 2 else "left only" if row[0] == "right" else "right only" if row[1] == "right" else "neither")] += 1
    if "-v" in sys.argv and row != ["right"] * 2: print(f, t["says"], t["legend"], row, [len(g) for g in graphs])
for k, v in tally.items(): print(f"{k:7}", dict(v))
