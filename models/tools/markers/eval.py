"""eval.py WEIGHTS READ [AT]: the truth's line points found, and found under their own name, by the network and by the app.
Half the figures ('tune') are for choosing numbers, the other half ('test') for judging."""
import sys, os, json, glob, difflib, zlib, numpy as np, torch
from PIL import Image
from net import *
W, READ = sys.argv[1], sys.argv[2]; AT = float(sys.argv[3]) if len(sys.argv) > 3 else .3
sys.argv = ['score_series.py', 'none']
exec(open(os.path.expanduser('~/code/plottracer/benchmark/score_series.py')).read().split("if sys.argv[1]")[0])
GT = glob.glob(os.path.expanduser('~/code/plottracer-benchmarks/work/ICPR2022*/final_full_GT'))[0]
kinds = json.load(open(os.path.expanduser('~/.cache/pt-models/kinds.json')))
app = {os.path.basename(d['file'])[:-4]: d for d in map(json.loads, open(READ))}
N = Markers(); N.load_state_dict(torch.load(W, map_location='cpu')); N = N.cuda().eval()
def look(im, scale=1.0):
    if scale != 1: im = im.resize((round(im.width * scale), round(im.height * scale)), Image.BICUBIC)
    a = np.asarray(im.convert('RGB')); h, w = a.shape[:2]; C = np.full(((h + 31) // 32 * 32, (w + 31) // 32 * 32, 3), 255, np.uint8); C[:h, :w] = a
    with torch.no_grad(): o = N(torch.from_numpy(C).permute(2, 0, 1)[None].cuda().float() / 255)[0].float()
    r = pick(o.cpu(), .15); r[:, [0, 1, 3]] /= scale; return r
nm = lambda q: ''.join(ch for ch in q.lower() if ch.isalnum())
def like(names, n):
    m = [(difflib.SequenceMatcher(None, nm(x), nm(n)).ratio(), k) for k, x in enumerate(names)]; return max(m)[1] if m and max(m)[0] > .6 else None
def to_line(A, p):
    # to the line drawn through a series' points in the order it holds them
    if len(A) < 2: return np.hypot(*(A - p).T).min() if len(A) else 1e9
    a, b = A[:-1], A[1:]; d = b - a; t = np.clip(((p - a) * d).sum(1) / np.maximum((d * d).sum(1), 1e-9), 0, 1); return np.hypot(*(a + d * t[:, None] - p).T).min()
if __name__ == '__main__':
    tab = {}; rows = []
    for name, d in truth(GT):
        if name not in kinds or name not in app: continue
        t6, lp = d['task6']['output'], d['task5']['output']['legend_pairs']; L = [[(p['x'], p['y']) for p in l] for l in t6['visual elements']['lines']]; ds = t6['data series']
        if len(L) != len(ds) or len(lp) < 2: continue
        im = Image.open(app[name]['file']).convert('RGB'); a = np.asarray(im).astype(float); tb = {t['id']: t['text'] for t in d['task2']['output']['text_blocks']}; b = d['task4']['output']['_plot_bb']
        r = look(im); box = [(p['bb']['x0'], p['bb']['y0'], p['bb']['x0'] + p['bb']['width'], p['bb']['y0'] + p['bb']['height']) for p in lp]
        inside = lambda q, B, g=3: B[0] - g <= q[0] <= B[2] + g and B[1] - g <= q[1] <= B[3] + g
        ent = [max((q for q in r if inside(q, B)), key=lambda q: q[2], default=None) for B in box]
        P = [q for q in r if q[2] >= AT and inside(q, (b['x0'], b['y0'], b['x0'] + b['width'], b['y0'] + b['height']), 5) and not any(inside(q, B) for B in box)]
        ink = lambda q: (lambda c: c[np.argmax(np.abs(c - 255).max(1))])(a[max(0, int(q[1] - q[3] / 2)):int(q[1] + q[3] / 2) + 1, max(0, int(q[0] - q[3] / 2)):int(q[0] + q[3] / 2) + 1].reshape(-1, 3))
        ent = [e if e is not None and e[2] >= .5 else None for e in ent]; have = [k for k, e in enumerate(ent) if e is not None]; mine = []
        for q in P:
            if not have: mine.append(None); continue
            s = [np.log((q[4:15] * ent[k][4:15]).sum() + .02) + .7 * np.log((q[15:18] * ent[k][15:18]).sum() + .05) - np.linalg.norm(ink(q) - ink(ent[k])) / 60 - abs(np.log(q[3] / ent[k][3])) for k in have]
            mine.append(have[int(np.argmax(s))])
        names = [tb.get(p['id'], '') for p in lp]; XY = np.array([q[:2] for q in P]).reshape(-1, 2); AP = np.array([p for l in L for p in l]); ser = [x for x in app[name].get('series', []) if x['points']]
        v = np.zeros(11); 
        for l, s in zip(L, ds):
            e, k = like(names, s['name']), like([x['name'] for x in ser], s['name']); A = np.array(ser[k]['points']) if k is not None else np.zeros((0, 2))
            for p in l:
                v[0] += 1; n = np.hypot(*(XY - p).T) <= 6; v[1] += n.any(); v[2] += any(mine[i] == e and e is not None for i in np.where(n)[0]); v[5] += len(A) > 0 and np.hypot(*(A - p).T).min() <= 6; v[8] += to_line(A, np.array(p)) <= 6
        v[3] = len(P); v[4] = sum(np.hypot(*(AP - q).T).min() > 6 for q in XY); v[6] = len(have) >= 2; v[7] = 1
        half = 'tune' if zlib.crc32(name.encode()) % 2 else 'test'; K = kinds[name]
        g = (half, 'own inks' if K == 'own inks' else 'one ink', 'markers in legend' if len(have) >= 2 and len(have) >= .6 * len(box) else 'none'); tab[g] = tab.get(g, 0) + v; rows.append((name, app[name]['file'], *g, *v.astype(int)))
    for g in sorted(tab): v = tab[g]; print(f'{g[0]} {g[1]:9} {g[2]:18} {v[7]:.0f} figures {v[0]:.0f} points | network finds {100*v[1]/v[0]:.0f}%, own name {100*v[2]/v[0]:.0f}%, off any point {v[4]:.0f} of {v[3]:.0f} | app own name {100*v[5]/v[0]:.0f}%, by its line {100*v[8]/v[0]:.0f}%')
    for h in ('tune', 'test'):
        for K in ('one ink', 'own inks'):
            v = tab.get((h, K, 'markers in legend')); R = [x for x in rows if x[2:5] == (h, K, 'markers in legend')]
            print(h, K, 'figures where the network names more', sum(x[7] > x[13] for x in R), 'the app more', sum(x[7] < x[13] for x in R), 'of', len(R))
    json.dump(rows, open('rows.json', 'w'), default=int)
