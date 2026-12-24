"""Auto-extract on published line charts, through the Rust app: jobs from CHART-Info's ground truth, and the score.

    score_series.py jobs GT_DIR IMAGE_DIR > jobs.jsonl
    extract_figures jobs.jsonl > out.jsonl          (crates/plottracer-app/examples)
    score_series.py score GT_DIR out.jsonl

The plot box and the legend's place come from the ground truth, as a person marks them; everything else is the app's.
A drawn vertex is read when the nearest point of the series that reads its line is within the competition's tolerance
(5% of the smaller side of the image). A line may be given to one series only.
Markers: how many of those found stand on a drawn vertex (3 px), and how many vertices of a marked line have one.
"""
import glob, json, os, sys


def truth(gt):
    for f in sorted(glob.glob(gt + '/**/*.json', recursive=True)):
        d = json.load(open(f))
        if d['task1']['output']['chart_type'] == 'line':
            yield os.path.basename(f)[:-5], d


def jobs(gt, images):
    where = {os.path.basename(p)[:-4]: p for p in glob.glob(images + '/**/*.jpg', recursive=True)}
    for name, d in truth(gt):
        b = d['task4']['output']['_plot_bb']
        text = {t['id']: t['polygon'] for t in d['task2']['output']['text_blocks']}
        xs, ys = [], []
        for p in d['task5']['output']['legend_pairs']:
            s, q = p['bb'], text[p['id']]
            xs += [s['x0'], s['x0'] + s['width']] + [q[k] for k in ('x0', 'x1', 'x2', 'x3')]
            ys += [s['y0'], s['y0'] + s['height']] + [q[k] for k in ('y0', 'y1', 'y2', 'y3')]
        legend = [min(xs) - 3, min(ys) - 3, max(xs) + 3, max(ys) + 3] if xs else None
        box = [b['x0'], b['y0'], b['x0'] + b['width'], b['y0'] + b['height']]
        print(json.dumps({'file': where[name], 'config': 'xy', 'box': box, 'legend': legend}))


def near(p, points):
    return min((((p[0] - q[0]) ** 2 + (p[1] - q[1]) ** 2) ** 0.5 for q in points), default=1e9)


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
    jobs(*sys.argv[2:4])
else:
    score(*sys.argv[2:4])
