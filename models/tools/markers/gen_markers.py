"""Line and scatter charts whose series are told apart by marker, with every marker's middle, shape, fill and size known
from the renderer. usage: gen_markers.py OUT N [FIRST]"""
import io, json, os, random, sys
from multiprocessing import Pool
import matplotlib
matplotlib.use('Agg')
import matplotlib.pyplot as plt
import numpy as np
from PIL import Image, ImageFilter
SHAPES = ['o', 's', '^', 'v', 'D', '<', '>', '+', 'x', '*', 'p', 'h', 'd', '8']   # stored by number
FAMILY = {'o': 0, '8': 0, 'h': 0, 'p': 0, 's': 1, '^': 2, 'v': 3, 'D': 4, 'd': 4, '<': 5, '>': 6, '+': 7, 'x': 8, '*': 9, 'a': 10}
FONTS = ['DejaVu Sans', 'Liberation Sans', 'Liberation Serif', 'DejaVu Serif', 'Liberation Sans Narrow', 'Ubuntu']

def curve(r, x):
    k = r.random(); t = (x - x.min()) / (np.ptp(x) + 1e-9)
    a, b, c = r.uniform(.1, 1), r.uniform(-1, 1), r.uniform(0, .8)
    if k < .3: y = a * (1 - np.exp(-t * r.uniform(1, 6)))
    elif k < .5: y = a * t ** r.uniform(.4, 2.5) * (1 if b > 0 else -1)
    elif k < .7: y = a * np.exp(-(t - r.random()) ** 2 / r.uniform(.02, .3))
    elif k < .85: y = a * np.sin(t * r.uniform(2, 9) + b * 3) * .5
    else: y = b * t
    return y + c + np.random.randn(len(x)) * r.choice([0, .01, .03, .08])

def style(r, i, ink, lines):
    m = SHAPES
    face = r.choice(['full', 'full', 'open', 'white', 'grey', 'half'])
    s = r.uniform(3, 9)
    kw = dict(marker=m[i], markersize=s, color=ink, markeredgewidth=r.uniform(.5, 1.6))
    if m[i] in '+x': fill = 1; kw['markersize'] = s * 1.2
    elif face == 'full': fill = 0
    elif face == 'open': fill = 1; kw['markerfacecolor'] = 'none'
    elif face == 'white': fill = 1; kw['markerfacecolor'] = 'white'
    elif face == 'grey': fill = 2; kw['markerfacecolor'] = str(r.uniform(.5, .85))
    else: fill = 2; kw.update(fillstyle=r.choice(['left', 'right', 'top', 'bottom']), markerfacecoloralt='white')
    if lines: kw.update(linestyle=r.choice(['-', '-', '-', '--', ':', '-.']), linewidth=r.uniform(.5, 2.2))
    else: kw['linestyle'] = 'none'
    return kw, fill

def one(a):
    out, seed = a
    if seed >= 2000000 and seed % 5 != 0: return plain(out, seed)
    r = random.Random(f'm{seed}'); np.random.seed(r.randrange(2 ** 31))
    plt.rcdefaults(); plt.rcParams.update({'font.family': r.choice(FONTS), 'font.size': r.uniform(6, 13), 'axes.linewidth': r.uniform(.5, 1.8),
        'xtick.direction': r.choice(['in', 'out']), 'ytick.direction': r.choice(['in', 'out']), 'lines.antialiased': True})
    dpi = r.choice([72, 90, 100, 120, 150]); fig, ax = plt.subplots(figsize=(r.uniform(2.8, 7), r.uniform(2.4, 5.5)), dpi=dpi)
    n = r.randint(1, 7); ink = r.choice(['black'] * 6 + ['grey', 'own', 'own', 'own']); pal = r.choice(['tab10', 'Set1', 'Dark2'])
    kinds = r.sample(range(len(SHAPES)), n) if r.random() < .5 else r.sample(range(9), min(n, 9))
    lines = r.random() < .85; same_x = r.random() < .75; npts = r.randint(3, 25); bare = r.random() < .08
    x0 = np.sort(np.random.rand(npts)) if r.random() < .3 else np.linspace(0, 1, npts); x0 = x0 * r.choice([1, 10, 48, 1000])
    drawn = []; spread = r.choice([.05, .2, .5, 1])
    for k, i in enumerate(kinds):
        x = x0 if same_x else np.sort(np.random.rand(r.randint(3, 25))) * x0.max(); y = curve(r, x) * r.choice([1, 1, .4]) + k * spread * r.random()
        c = {'black': 'black', 'grey': str(r.uniform(0, .45))}.get(ink) or matplotlib.colormaps[pal](k % 8)
        kw, fill = style(r, i, c, lines)
        if bare: kw['marker'] = None
        if r.random() < .15 and lines: kw['marker'] = None
        if r.random() < .3 and k == 0: errs = True
        elif k == 0: errs = False
        if errs:
            e = np.abs(np.random.randn(len(x))) * .06 + .01
            ax.errorbar(x, y, yerr=e, fmt='none', ecolor=c, elinewidth=r.uniform(.4, 1.3), capsize=r.uniform(0, 5), capthick=r.uniform(.4, 1.3), zorder=1.9)
        l, = ax.plot(x, y, label=r.choice(['Control', 'Group A', 'pH 7', 'Exp', 'T = 25', 'x = 0.5', 'Model', 'o-ring', 'WT', 'KO', '10 mM']) + r.choice(['', ' %d' % k]), zorder=2 + k * .01, **kw)
        if kw['marker']: drawn.append((l, FAMILY[SHAPES[i]], fill))
    if r.random() < .3: ax.grid(True, linewidth=r.uniform(.3, .9), linestyle=r.choice(['-', '--', ':']), color=str(r.uniform(.6, .9)))
    ax.set_xlabel(r.choice(['Time (h)', 'Dose', 'Concentration (mM)', 'Distance x', 'Temperature'])); ax.set_ylabel(r.choice(['Response', 'Strength', 'OD', 'Yield (%)', 'pH']))
    if r.random() < .2: ax.set_title('Growth over time')
    for _ in range(r.choice([0, 0, 0, 1, 3, 6])): ax.text(r.random() * x0.max(), r.uniform(*ax.get_ylim()), r.choice(['*', '**', 'a', 'b', 'x', 'o', 'ns', '+', 'p < 0.05', '(a)']))
    if r.random() < .3: ax.spines[['top', 'right']].set_visible(False)
    leg = ax.legend(frameon=r.random() < .5, fontsize=r.uniform(5, 11), numpoints=r.choice([1, 1, 1, 2]), loc='best' if r.random() < .3 else r.choice(['upper left', 'upper right', 'lower right', 'center left'])) if r.random() < .85 else None
    try: fig.tight_layout()
    except Exception: pass
    fig.canvas.draw(); H = fig.bbox.height; pts = []
    def add(l, fam, fill, legend):
        P = l.get_transform().transform(np.column_stack(l.get_data())); e = l.get_markevery()
        if e is not None: P = P[e]
        size = l.get_markersize() * dpi / 72
        for px, py in P: pts.append([px, H - py, size, fam, fill, legend])
    for l, fam, fill in drawn: add(l, fam, fill, 0)
    if leg:
        at = {id(l): (fam, fill) for l, fam, fill in drawn}
        own = [l for l in ax.lines if not l.get_label().startswith('_')]
        for h, l in zip(leg.legend_handles, own):
            if id(l) in at: add(h, *at[id(l)], 1)
    buf = io.BytesIO(); fig.savefig(buf, format='png'); plt.close(fig)
    im = Image.open(buf).convert('RGB'); s = r.choice([1, 1, r.uniform(.5, 1), r.uniform(.5, 1), r.uniform(1, 1.6)])
    if r.random() < .3: im = im.filter(ImageFilter.GaussianBlur(r.uniform(.2, .9)))
    im = im.resize((round(im.width * s), round(im.height * s)), r.choice([Image.LANCZOS, Image.BILINEAR, Image.BICUBIC]))
    if r.random() < .5: im = im.convert('L').convert('RGB')
    # one drawn wholly under a later one cannot be seen: it is neither right nor wrong
    P = np.array(pts, float).reshape(-1, 6); P[:, :3] *= s; hidden = np.zeros(len(P))
    for i in range(len(P)):
        d = np.hypot(P[i + 1:, 0] - P[i, 0], P[i + 1:, 1] - P[i, 1]); hidden[i] = (d < .35 * P[i + 1:, 2]).any()
    P = np.column_stack([P, hidden])
    f = f'{out}/{seed}.jpg'; im.save(f, quality=r.randint(45, 97), subsampling=r.choice([0, 2]))
    return {'file': f'{seed}.jpg', 'p': np.round(P, 1).tolist()}

def plain(out, seed):
    """what is no marker: noisy, thick, stepped and dashed lines, gray paper with a white grid, colored squares in the legend"""
    r = random.Random(f'p{seed}'); np.random.seed(r.randrange(2 ** 31)); plt.rcdefaults()
    look = r.choice(['default', 'default', 'ggplot', 'seaborn-v0_8-darkgrid', 'bmh', 'seaborn-v0_8-whitegrid', 'classic'])
    with plt.style.context(look):
        plt.rcParams.update({'font.family': r.choice(FONTS), 'font.size': r.uniform(6, 14), 'xtick.direction': r.choice(['in', 'out'])})
        fig, ax = plt.subplots(figsize=(r.uniform(2.8, 7), r.uniform(2.4, 5.5)), dpi=r.choice([72, 90, 100, 120, 150])); n = r.randint(1, 6); kind = r.choice(['noise', 'noise', 'smooth', 'corner', 'corner', 'step', 'bar'])
        pal = matplotlib.colormaps[r.choice(['tab10', 'Set1', 'Dark2'])]; black = r.random() < .4; hs = []; pts = []; m = r.choice([60, 200, 600]) if kind != 'corner' else r.randint(3, 14); x = np.linspace(0, r.choice([1, 10, 1000]), m)
        for k in range(n):
            c = 'black' if black else pal(k); lw = r.uniform(.5, 4.5); ls = r.choice(['-', '-', '-', '--', ':', '-.']) if black or r.random() < .3 else '-'
            y = curve(r, x) + k * r.choice([0, .1, .4])
            if kind == 'noise': w = np.random.randn(m + 40); y = y * r.random() + np.convolve(w, np.ones(r.randint(2, 30)), 'same')[20:20 + m] * r.uniform(.02, .3)
            if kind == 'step':
                y = np.cumsum((np.random.rand(m) < 12 / m) * -np.random.rand(m)); ax.step(x, y, color=c, lw=lw, ls=ls, label=f'Arm {k}'); at = np.random.choice(m, r.randint(0, 8))
                ax.vlines(x[at], y[at], y[at] + np.ptp(y) * .03, color=c, lw=lw)
            elif kind == 'bar': ax.bar(np.arange(5) + k * .8 / n, np.random.rand(5) + .1, .8 / n, color=c if not black else str(k / 7), edgecolor='black' if r.random() < .5 else None, label=f'Set {k}', yerr=np.random.rand(5) * .1 if r.random() < .5 else None, capsize=r.uniform(0, 5))
            else:
                ax.plot(x, y, color=c, lw=lw, ls=ls, label=f'field {k}')
                if r.random() < .2: ax.fill_between(x, y - .05, y + .05, color=c, alpha=.25)
                if kind == 'corner' and r.random() < .3: ax.errorbar(x, y, np.random.rand(m) * .1, fmt='none', ecolor=c, capsize=r.uniform(0, 5), elinewidth=r.uniform(.5, 2))
            hs.append(matplotlib.patches.Patch(color=c, label=f'Ore {k}'))
        if r.random() < .3: ax.axvline(x[m // 2], color='black', ls=r.choice(['-', '--']), lw=r.uniform(.5, 4))
        if r.random() < .3: ax.axhline(float(np.mean(ax.get_ylim())), color='grey', ls=r.choice(['-', '--', ':']), lw=r.uniform(.5, 2))
        if r.random() < .3: ax.minorticks_on()
        if r.random() < .3 and look == 'default': ax.grid(True, ls=r.choice(['-', '--', ':']))
        for _ in range(r.choice([0, 0, 2, 5])): ax.text(x[r.randrange(m)], r.uniform(*ax.get_ylim()), r.choice(['*', '**', 'a', 'x', 'o', '0', '8', '+', 'p = 0.026', '%']))
        ax.set_xlabel(r.choice(['Time (months)', 'log [compound] (uM)', 'range'])); ax.set_ylabel(r.choice(['% viability', '# of faults', 'Potential (uV)']))
        if r.random() < .85: ax.legend(**({'handles': hs, 'handlelength': r.choice([.7, 1, 2])} if r.random() < .4 and kind != 'bar' else {}), frameon=r.random() < .5)
        buf = io.BytesIO(); fig.savefig(buf, format='png'); plt.close(fig)
    im = Image.open(buf).convert('RGB'); s = r.choice([1, 1, r.uniform(.5, 1), r.uniform(1, 1.6)]); im = im.resize((round(im.width * s), round(im.height * s)), Image.BICUBIC)
    if r.random() < .3: im = im.filter(ImageFilter.GaussianBlur(r.uniform(.2, .9)))
    im.save(f'{out}/{seed}.jpg', quality=r.randint(45, 97)); return {'file': f'{seed}.jpg', 'p': []}

def safe(a):
    try: return one(a)
    except Exception as e: return repr(e)

if __name__ == '__main__':
    out, n, first = sys.argv[1], int(sys.argv[2]), int(sys.argv[3]) if len(sys.argv) > 3 else 0
    os.makedirs(out, exist_ok=True)
    with Pool(int(os.environ.get('W', 5))) as p: R = list(p.imap_unordered(safe, [(out, first + i) for i in range(n)], chunksize=8))
    bad = [x for x in R if isinstance(x, str)]; json.dump([x for x in R if not isinstance(x, str)], open(out + '/truth.json', 'w')); print(len(R) - len(bad), 'made', len(bad), 'failed', bad[:2])
