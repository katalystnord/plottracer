import json, random, sys, time, os, numpy as np, torch, torch.nn.functional as F
from PIL import Image
from net import *
out, epochs = sys.argv[1], int(sys.argv[2]); S = 192
class D(torch.utils.data.Dataset):
    def __init__(s, d): s.d = d; s.t = [dict(t, file=q + '/' + t['file']) for q in d.split(',') for t in json.load(open(q + '/truth.json'))]
    def __len__(s): return len(s.t)
    def __getitem__(s, i):
        t = s.t[i]; im = np.asarray(Image.open(t['file']).convert('RGB')); P = np.array(t['p'], np.float32).reshape(-1, 7).copy()
        if random.random() < .1: im = 255 - im[..., ::-1]; im = 255 - im
        h, w = im.shape[:2]
        if len(P) and random.random() < .8: q = P[random.randrange(len(P))]; cx, cy = q[0] + random.randint(-90, 90), q[1] + random.randint(-90, 90)
        else: cx, cy = random.random() * w, random.random() * h
        x0, y0 = int(np.clip(cx - S / 2, 0, max(0, w - S))), int(np.clip(cy - S / 2, 0, max(0, h - S)))
        C = np.full((S, S, 3), 255, np.uint8); c = im[y0:y0 + S, x0:x0 + S]; C[:c.shape[0], :c.shape[1]] = c; P[:, 0] -= x0; P[:, 1] -= y0
        H = np.zeros((S // 2, S // 2), np.float32); I = np.ones_like(H); T = np.zeros((6, 160), np.float32); n = 0; yy, xx = np.mgrid[:S // 2, :S // 2]
        for x, y, z, fam, fill, leg, hid in P:
            X, Y = x / 2, y / 2; ix, iy = int(X), int(Y)
            if not (0 <= x < S and 0 <= y < S): continue
            if hid: I[max(0, iy - 2):iy + 3, max(0, ix - 2):ix + 3] = 0; continue
            sg = max(.7, z / 14); H = np.maximum(H, np.exp(-((xx - ix) ** 2 + (yy - iy) ** 2) / (2 * sg * sg)))
            if n < 160: T[:, n] = ix, iy, X - ix, Y - iy, np.log(max(z, 1)), fam * 3 + fill; n += 1
        I[H == 1] = 1
        return torch.from_numpy(C).permute(2, 0, 1), H, I, T, n
def loss(o, H, I, T, n):
    o = o.float(); p = o[:, 0].sigmoid().clamp(1e-5, 1 - 1e-5); pos = H.eq(1)
    l = -(torch.where(pos, (1 - p) ** 2 * p.log(), (1 - H) ** 4 * p ** 2 * (1 - p).log()) * I).sum() / max(1, pos.sum())
    m = torch.arange(160, device=o.device)[None] < n[:, None]; b, k = torch.where(m); t = T[b, :, k]; v = o[b, :, t[:, 1].long(), t[:, 0].long()]; c = t[:, 5].long()
    if len(b): l = l + F.l1_loss(v[:, 1:3], t[:, 2:4]) + .3 * F.l1_loss(v[:, 3], t[:, 4]) + .4 * F.cross_entropy(v[:, 4:4 + FAM], c // 3) + .3 * F.cross_entropy(v[:, 4 + FAM:], c % 3)
    return l
if __name__ == '__main__':
    N = Markers().cuda(); print(sum(p.numel() for p in N.parameters()) / 1e6, 'M'); B = int(os.environ.get('B', 24))
    if len(sys.argv) > 3: N.load_state_dict(torch.load(sys.argv[3]))
    L = torch.utils.data.DataLoader(D(os.environ.get('DATA', 'train')), B, True, num_workers=5, drop_last=True, persistent_workers=True)
    opt = torch.optim.AdamW(N.parameters(), 2e-3, weight_decay=1e-4); sch = torch.optim.lr_scheduler.OneCycleLR(opt, 2.5e-3, epochs * len(L)); sc = torch.amp.GradScaler(enabled=bool(os.environ.get('AMP')))
    for e in range(epochs):
        t0 = time.time(); tot = 0; N.train()
        for x, *y in L:
            x = x.cuda().float() / 255; y = [v.cuda() for v in y]
            with torch.autocast('cuda', torch.float16, enabled=bool(os.environ.get('AMP'))): o = N(x)
            l = loss(o, *y); opt.zero_grad(); sc.scale(l).backward(); sc.unscale_(opt); torch.nn.utils.clip_grad_norm_(N.parameters(), 5); sc.step(opt); sc.update(); sch.step(); tot += l.item()
        print(e, round(tot / len(L), 3), round(time.time() - t0), 's', flush=True); torch.save(N.state_dict(), out)
