"""score.py BEFORE AFTER: per figure that differs, the truth's line points under their own name (on the line drawn through the series), and points read that lie on no true line"""
import sys, os, json, glob, difflib, zlib, numpy as np
a, b = sys.argv[1:3]; sys.argv = ['x', 'none']
exec(open(os.path.expanduser('~/code/plottracer/benchmark/score_series.py')).read().split("if sys.argv[1]")[0])
GT = glob.glob(os.path.expanduser('~/code/plottracer-benchmarks/work/ICPR2022*/final_full_GT'))[0]
rd = lambda f: {os.path.basename(d['file'])[:-4]: d for d in map(json.loads, open(f))}
A, B = rd(a), rd(b); nm = lambda q: ''.join(c for c in q.lower() if c.isalnum())
def to_line(P, p):
    if len(P) < 2: return np.hypot(*(P - p).T).min() if len(P) else 1e9
    s, d = P[:-1], P[1:] - P[:-1]; t = np.clip(((p - s) * d).sum(1) / np.maximum((d * d).sum(1), 1e-9), 0, 1); return np.hypot(*(s + d * t[:, None] - p).T).min()
def of(r, L, ds):
    ser = [x for x in r.get('series', []) if x['points']]; own = pt = 0
    for l, s in zip(L, ds):
        m = [(difflib.SequenceMatcher(None, nm(x['name']), nm(s['name'])).ratio(), k) for k, x in enumerate(ser)]
        if not m or max(m)[0] <= .6: continue
        P = np.array(ser[max(m)[1]]['points']); own += sum(to_line(P, np.array(p)) <= 6 for p in l); pt += sum(np.hypot(*(P - p).T).min() <= 6 for p in l)
    Q = [np.array(q) for x in ser for q in x['points']]; off = sum(min(to_line(np.array(l), q) for l in L if l) > 6 for q in Q); return np.array([pt, own, off, len(Q), len(ser)])
S = {'tune': np.zeros(11, int), 'test': np.zeros(11, int)}
for n, d in truth(GT):
    if n not in A or n not in B or A[n].get('series') == B[n].get('series'): continue
    L = [[(p['x'], p['y']) for p in l] for l in d['task6']['output']['visual elements']['lines']]; ds = d['task6']['output']['data series']
    if len(L) != len(ds): continue
    x, y = of(A[n], L, ds), of(B[n], L, ds); h = 'tune' if zlib.crc32(n.encode()) % 2 else 'test'; t = sum(map(len, L)); S[h] += np.array([t, *x, *y]); print(h, n, len(L), 'lines', t, 'points | at a point, own name', x[0], '->', y[0], '| on the line', x[1], '->', y[1], '| off', f'{x[2]}/{x[3]} -> {y[2]}/{y[3]}', '| series', x[4], '->', y[4])
for h, s in S.items(): print(h, 'ALL', s[0], 'points | at a point', s[1], '->', s[6], '| on the line', s[2], '->', s[7], '| off', f'{s[3]}/{s[4]} -> {s[8]}/{s[9]}')
