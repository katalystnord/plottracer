"""score_scatter.py BEFORE AFTER: on scatter plots, the truth's points that have a read point within 6 px under their own name, and read points that have no true point there"""
import sys, os, json, glob, difflib, numpy as np
a, b = sys.argv[1:3]; sys.argv = ['x', 'none']
exec(open(os.path.expanduser('~/code/plottracer/benchmark/score_series.py')).read().split("if sys.argv[1]")[0])
GT = glob.glob(os.path.expanduser('~/code/plottracer-benchmarks/work/ICPR2022*/final_full_GT'))[0]
rd = lambda f: {os.path.basename(d['file'])[:-4]: d for d in map(json.loads, open(f))}
nm = lambda q: ''.join(c for c in q.lower() if c.isalnum())
def of(r, L, ds):
    ser = [x for x in r.get('series', []) if x['points']]; own = 0
    for l, s in zip(L, ds):
        m = [(1.0 if len(L) == 1 else difflib.SequenceMatcher(None, nm(x['name']), nm(s['name'])).ratio(), k) for k, x in enumerate(ser)]
        if not m or max(m)[0] <= .6: continue
        P = np.array(ser[max(m)[1]]['points']); own += sum(np.hypot(*(P - p).T).min() <= 6 for p in l)
    T = np.array([p for l in L for p in l]); Q = [q for x in ser for q in x['points']]
    return np.array([own, sum(np.hypot(*(T - q).T).min() > 6 for q in Q), len(Q)])
A, B = rd(a), rd(b); s = np.zeros(7, int); figures = differ = 0
for n, d in truth(GT, 'scatter'):
    if n not in A or n not in B or not d.get('task6'): continue
    out = d['task6']['output']; L = [[(p['x'], p['y']) for p in l] for l in out['visual elements'].get('scatter points', [])]; ds = out['data series']
    if len(L) != len(ds) or not sum(map(len, L)): continue
    figures += 1; x, y = of(A[n], L, ds), of(B[n], L, ds); s += np.array([sum(map(len, L)), *x, *y])
    if A[n].get('series') != B[n].get('series'): differ += 1; print(n, len(L), 'series', sum(map(len, L)), 'points | own name', x[0], '->', y[0], '| off', f'{x[1]}/{x[2]} -> {y[1]}/{y[2]}')
print('ALL', figures, 'figures,', differ, 'differ |', s[0], 'points | own name', s[1], '->', s[4], '| off', f'{s[2]}/{s[3]} -> {s[5]}/{s[6]}')
