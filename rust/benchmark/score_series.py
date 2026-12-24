"""Auto-extract on published line charts, through the Rust app: jobs from CHART-Info's ground truth, and the score.

    score_series.py jobs GT_DIR IMAGE_DIR [bar] > jobs.jsonl
    extract_figures jobs.jsonl > out.jsonl          (crates/plottracer-app/examples)
    score_series.py score GT_DIR out.jsonl [bar]

The plot box and the legend's place come from the ground truth, as a person marks them; everything else is the app's.
A drawn vertex is read when the nearest point of the series that reads its line is within the competition's tolerance
(5% of the smaller side of the image). A line may be given to one series only.
Markers: how many of those found stand on a drawn vertex (3 px), and how many vertices of a marked line have one.
"""
import glob, json, os, sys


def truth(gt, kind='line'):
    for f in sorted(glob.glob(gt + '/**/*.json', recursive=True)):
        d = json.load(open(f))
        if kind in d['task1']['output']['chart_type']:
            yield os.path.basename(f)[:-5], d


def categories(d):
    """A bar chart's first and last category, and how many: its ticks, under the bars or between them."""
    out = d['task4']['output']
    flat = 'horizontal' in d['task1']['output']['chart_type']
    k, size = ('y0', 'height') if flat else ('x0', 'width')
    # a horizontal chart's categories may be listed under either axis: they are the ticks that stand apart along it
    along = [sorted(t['tick_pt']['y' if flat else 'x'] for t in out['axes'][k]) for k in ('x-axis', 'y-axis')]
    at = max(along, key=lambda v: v[-1] - v[0] if v else 0)
    bars = d['task6']['output']['visual elements']['bars']
    under = sum(any(b[k] <= t <= b[k] + b[size] for b in bars) for t in at)
    if under <= len(at) / 2:
        at = [(a + b) / 2 for a, b in zip(at, at[1:])]
    return [at[0], at[-1], len(at)] if len(at) >= 2 else None


def jobs(gt, images, kind='line'):
    where = {os.path.basename(p)[:-4]: p for p in glob.glob(images + '/**/*.jpg', recursive=True)}
    for name, d in truth(gt, kind):
        b = d['task4']['output']['_plot_bb']
        text = {t['id']: t['polygon'] for t in d['task2']['output']['text_blocks']}
        xs, ys = [], []
        for p in d['task5']['output']['legend_pairs']:
            s, q = p['bb'], text[p['id']]
            xs += [s['x0'], s['x0'] + s['width']] + [q[k] for k in ('x0', 'x1', 'x2', 'x3')]
            ys += [s['y0'], s['y0'] + s['height']] + [q[k] for k in ('y0', 'y1', 'y2', 'y3')]
        legend = [min(xs) - 3, min(ys) - 3, max(xs) + 3, max(ys) + 3] if xs else None
        box = [b['x0'], b['y0'], b['x0'] + b['width'], b['y0'] + b['height']]
        print(json.dumps({'file': where[name], 'config': 'bar' if kind == 'bar' else 'xy', 'horizontal': 'horizontal' in d['task1']['output']['chart_type'],
                          'categories': categories(d) if kind == 'bar' else None, 'box': box, 'legend': legend}))


def near(p, points):
    return min((((p[0] - q[0]) ** 2 + (p[1] - q[1]) ** 2) ** 0.5 for q in points), default=1e9)


def iou(a, b):
    w, h = min(a[2], b[2]) - max(a[0], b[0]), min(a[3], b[3]) - max(a[1], b[1])
    if w <= 0 or h <= 0:
        return 0
    return w * h / ((a[2] - a[0]) * (a[3] - a[1]) + (b[2] - b[0]) * (b[3] - b[1]) - w * h)


def drawn_bars(d):
    """A bar chart's drawn boxes, each with its series' number in the legend, or None where that is not known.

    The ground truth lists the boxes category by category and the values series by series, so which box is whose comes
    from the order in which the boxes' lengths follow the values. A few figures have two names swapped in it."""
    import numpy as np
    text = {q['id']: q['text'] for q in d['task2']['output']['text_blocks']}
    names = [text[p['id']] for p in d['task5']['output']['legend_pairs']]
    ds = d['task6']['output']['data series']; bars = d['task6']['output']['visual elements']['bars']
    boxes = [(b['x0'], b['y0'], b['x0'] + b['width'], b['y0'] + b['height']) for b in bars]
    if len(names) < 2 or sum(len(s['data']) for s in ds) != len(bars) or any(s['name'] not in names for s in ds):
        return None
    size = np.array([b['width' if 'horizontal' in d['task1']['output']['chart_type'] else 'height'] for b in bars], float)
    n, m = range(len(ds)), range(max(len(s['data']) for s in ds))
    by_category = [[(i, k) for k in m for i in n if k < len(ds[i]['data'])], [(i, k) for k in m for i in reversed(n) if k < len(ds[i]['data'])],
                   [(i, k) for k in reversed(m) for i in n if k < len(ds[i]['data'])], [(i, k) for i in n for k in range(len(ds[i]['data']))]]
    best = (0, None)
    for order in by_category + [o[::-1] for o in by_category]:
        v = np.array([ds[i]['data'][k]['y'] if isinstance(ds[i]['data'][k].get('y'), (int, float)) else np.nan for i, k in order], float)
        if len(v) > 2 and not np.isnan(v).any() and v.std() > 0 and size.std() > 0:
            best = max(best, (np.corrcoef(np.abs(v), size)[0, 1], order), key=lambda q: q[0])
    return list(zip(boxes, (names.index(ds[i]['name']) for i, _ in best[1]))) if best[0] > 0.98 else None


def score_bars(gt, out):
    """The share of drawn bars read (half their box, at least) and read into their own series.

    A series is the legend entry its name stands at: the read names are the app's own reading, matched by likeness."""
    import difflib
    read = {os.path.basename(d['file'])[:-4]: d for d in map(json.loads, open(out))}
    drawn = seen = right = boxes = figures = whole = 0
    for name, d in truth(gt, 'bar'):
        r, bars = read.get(name), drawn_bars(d)
        if not r or bars is None:
            continue
        text = {q['id']: q['text'] for q in d['task2']['output']['text_blocks']}
        names = [text[p['id']] for p in d['task5']['output']['legend_pairs']]
        series = [s for s in r.get('series', []) if s['points']]
        like = sorted(((difflib.SequenceMatcher(None, s['name'].lower(), n.lower()).ratio(), i, j) for i, s in enumerate(series) for j, n in enumerate(names)), reverse=True)
        entry = {}
        for _, i, j in like:
            if i not in entry and j not in entry.values():
                entry[i] = j
        got = []
        for i, s in enumerate(series):
            for a, b in zip(s['points'][::2], s['points'][1::2]):
                got.append((min(a[0], b[0]), min(a[1], b[1]), max(a[0], b[0]), max(a[1], b[1]), entry.get(i)))
        used, ok = set(), 0
        for box, j in bars:
            c = [(iou(box, g), g[4] == j, k) for k, g in enumerate(got) if k not in used]
            c = [q for q in c if q[0] >= 0.5]
            if c:
                best = max(c, key=lambda q: (q[1], q[0])); used.add(best[2])
                seen += 1; ok += best[1]
        drawn += len(bars); right += ok; boxes += len(got); figures += 1; whole += ok == len(bars) == len(got)
        print('BY', name, len(bars), ok, len(got), len(names))
    print(f'{figures} figures, {drawn} bars: {100 * seen / drawn:.1f}% read, {100 * right / drawn:.1f}% into their own series; {boxes} read in all, {100 * right / max(1, boxes):.1f}% of them right; {whole} figures without a fault')


def score(gt, out):
    from PIL import Image
    read = {os.path.basename(d['file'])[:-4]: d for d in map(json.loads, open(out))}
    tally = {k: [0, 0] for k in ('all', 'with a legend', 'without')}
    on = [0, 0]; have = [0, 0]; refused = 0; marked = []
    for name, d in truth(gt):
        r = read.get(name)
        if not r:
            continue
        refused += bool(r.get('error') or r.get('refused'))
        w, h = Image.open(r['file']).size
        tol = 0.05 * min(w, h)
        lines = [[(p['x'], p['y']) for p in l] for l in d['task6']['output']['visual elements']['lines']]
        series = [s for s in r.get('series', []) if s['points']]
        # which series reads which line: the best pairs first
        table = sorted(((sum(near(p, s['points']) <= tol for p in l) / max(1, len(l)), i, j) for i, l in enumerate(lines) for j, s in enumerate(series)), reverse=True)
        got, used = {}, set()
        for share, i, j in table:
            if i not in got and j not in used:
                got[i] = (share, j); used.add(j)
        for i, l in enumerate(lines):
            n = round(got[i][0] * len(l)) if i in got else 0
            for k in ('all', 'with a legend' if d['task5']['output']['legend_pairs'] else 'without'):
                tally[k][0] += n; tally[k][1] += len(l)
        corners = [p for l in lines for p in l]
        for s in series:
            if s.get('markers'):
                hit = sum(near(m, corners) <= 3 for m in s['markers'])
                on[0] += hit; on[1] += len(s['markers'])
                marked.append((hit / len(s['markers']), len(s['markers']), name, s['name']))
        for i, (share, j) in got.items():
            if series[j].get('markers'):
                have[0] += sum(near(p, series[j]['markers']) <= 3 for p in lines[i]); have[1] += len(lines[i])
    for k, (a, b) in tally.items():
        print(f'{k:<16}{a:>7} of {b:<7}{100 * a / max(1, b):.1f}%')
    print(f'{len(read)} figures, {refused} refused')
    print(f'markers: {on[0]} of {on[1]} found stand on a drawn point ({100 * on[0] / max(1, on[1]):.1f}%); on {len(marked)} lines, {have[0]} of their {have[1]} drawn points have one ({100 * have[0] / max(1, have[1]):.1f}%)')
    for m in sorted(marked)[:25]:
        print('  worst %.2f of %d  %s  %s' % m)


if sys.argv[1] == 'jobs':
    jobs(*sys.argv[2:5])
elif sys.argv[4:] == ['bar']:
    score_bars(*sys.argv[2:4])
else:
    score(*sys.argv[2:4])
