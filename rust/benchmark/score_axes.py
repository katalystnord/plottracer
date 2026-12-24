#!/usr/bin/env python3
"""Are the axes that were read the right ones? `score_axes.py ANNOTATIONS READ.jsonl [READ2.jsonl ...]`

ANNOTATIONS: a folder of CHART-Infographics annotations (ICPR 2022, UB-UNITEC PMC test set; not redistributable, so not
here). READ: what `cargo run --release -p plottracer-models --example read_figures` wrote.

Truth: the figure's own tick marks and their labels, fitted linear or logarithmic. An axis is right when it gives the
true value at both of its outermost ticks to within 1% (and, counted beside it, 2%) of the axis's span. Only the first
X and Y with numbers count. The rule is the research's of 2026-10 (calib_score.py), so the numbers compare.
"""
import glob, json, math, os, re, sys


def number(s):
    t = s.strip().replace('\u2212', '-').replace(' ', '')
    if re.fullmatch(r'[+-]?\d{1,3}(,\d{3})+(\.\d+)?', t):
        t = t.replace(',', '')
    try:
        return float(t)
    except ValueError:
        return None


def fit(pairs):
    def line(ps):
        n = len(ps); mx = sum(p for p, _ in ps) / n; my = sum(v for _, v in ps) / n
        sxx = sum((p - mx) ** 2 for p, _ in ps)
        if sxx == 0:
            return None
        a = sum((p - mx) * (v - my) for p, v in ps) / sxx; b = my - a * mx
        spread = max(v for _, v in ps) - min(v for _, v in ps) or 1
        return a, b, max(abs(a * p + b - v) for p, v in ps) / spread
    lin = line(pairs)
    log = line([(p, math.log10(v)) for p, v in pairs]) if all(v > 0 for _, v in pairs) else None
    if lin and lin[2] < 0.02 and not (log and log[2] < lin[2] / 3):
        return False, lin[0], lin[1]
    if log and log[2] < 0.02:
        return True, log[0], log[1]
    return None


def truth_of(path):
    g = json.load(open(path))
    try:
        text = {t['id']: t['text'] for t in g['task2']['output']['text_blocks']}
        axes = g['task4']['output']['axes']
    except (KeyError, TypeError):
        return {}
    out = {}
    for axis, name in (('x', 'x-axis'), ('y', 'y-axis')):
        ps = [(t['tick_pt'][axis], number(text.get(t['id'], ''))) for t in axes.get(name) or []]
        ps = [p for p in ps if p[1] is not None]
        if len(ps) >= 2 and (f := fit(ps)):
            out[axis] = f, min(p for p, _ in ps), max(p for p, _ in ps)
    return out


def error(truth, read, axis):
    """How far off, as a part of the span; None where the axis was refused."""
    if not read or not read.get('ok'):
        return None
    (log, a, b), lo, hi = truth
    k = 'xy'.index(axis)
    ps = sorted((tick[k], value) for value, tick in read['pairs'])
    (p1, v1), (p2, v2) = ps[0], ps[-1]
    if log != read['log'] or p1 == p2 or (log and min(v1, v2) <= 0):
        return math.inf
    f = math.log10 if log else float
    a_ = (f(v2) - f(v1)) / (p2 - p1); b_ = f(v1) - a_ * p1
    return max(abs(a_ * p + b_ - a * p - b) for p in (lo, hi)) / (abs(a * (hi - lo)) or 1)


def main(root, files):
    truth = {os.path.splitext(os.path.basename(p))[0]: truth_of(p) for p in glob.glob(f'{root}/**/*.json', recursive=True)}
    runs = []
    for f in files:
        errs = {}
        for r in map(json.loads, open(f)):
            fig = os.path.splitext(os.path.basename(r['file']))[0]
            for axis, t in truth.get(fig, {}).items():
                errs[fig, axis] = error(t, r['axes'].get(axis), axis)
        n = len(errs) or 1; got = [e for e in errs.values() if e is not None]
        one, two = sum(e <= .01 for e in got), sum(e <= .02 for e in got)
        print(f"{os.path.basename(f):28} {n} axes: within 1% {one} ({100*one/n:.1f}%), within 2% {two} ({100*two/n:.1f}%), wrong {len(got)-two} ({100*(len(got)-two)/n:.1f}%), refused {n-len(got)} ({100*(n-len(got))/n:.1f}%)")
        runs.append(errs)
    for f, errs in zip(files[1:], runs[1:]):
        ok = lambda e: e is not None and e <= .02
        both = errs.keys() & runs[0].keys()
        won = [k for k in both if ok(errs[k]) and not ok(runs[0][k])]; lost = [k for k in both if ok(runs[0][k]) and not ok(errs[k])]
        print(f"{os.path.basename(f)} against {os.path.basename(files[0])}: {len(won)} axes gained, {len(lost)} lost {lost[:6]}")


if __name__ == '__main__':
    main(sys.argv[1], sys.argv[2:])
