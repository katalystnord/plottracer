import json, numpy as np, pandas as pd, matplotlib
matplotlib.use('Agg')
import matplotlib.pyplot as plt, seaborn as sns
rng = np.random.default_rng(7)
days = ['Thur', 'Fri', 'Sat', 'Sun']
df = pd.DataFrame([(d, v) for d, m in zip(days, [17.7, 17.2, 20.5, 21.4]) for v in rng.normal(m, 6, 40)], columns=['day', 'total_bill'])
fig, ax = plt.subplots(figsize=(6, 4.5), dpi=100)
sns.barplot(df, x='day', y='total_bill', errorbar='sd', ax=ax)
fig.canvas.draw()
H = fig.canvas.get_width_height()[1]
out = []
for line, patch in zip(ax.lines, ax.patches):
    (x0, x1), (y0, y1) = line.get_xdata(), line.get_ydata()
    top = patch.get_y() + patch.get_height()
    cx = patch.get_x() + patch.get_width() / 2
    to_px = lambda x, y: [float(v) for v in ax.transData.transform((x, y))]
    px = lambda x, y: (lambda p: [p[0] + 0.0, H - p[1]])(to_px(x, y))
    out.append({'top': px(cx, top), 'corner': px(patch.get_x(), 0), 'opposite': px(patch.get_x() + patch.get_width(), top), 'lo': px(cx, min(y0, y1)), 'hi': px(cx, max(y0, y1)), 'loV': float(min(y0, y1)), 'hiV': float(max(y0, y1)), 'topV': float(top)})
fig.savefig('sns-bar-sd.png', dpi=100)
cal = {'zero': [float(v) for v in ax.transData.transform((0, 0))], 'twenty': [float(v) for v in ax.transData.transform((0, 20))]}
cal = {k: [v[0], H - v[1]] for k, v in cal.items()}
json.dump({'bars': out, 'cal': cal}, open('sns-bar-sd.json', 'w'), indent=1)
print(json.dumps(out[0]), cal)
