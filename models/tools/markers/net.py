import numpy as np
import torch, torch.nn as nn, torch.nn.functional as F
FAM, FILL = 11, 3
def block(a, b, s=1): return nn.Sequential(nn.Conv2d(a, b, 3, s, 1, bias=False), nn.BatchNorm2d(b), nn.ReLU(True), nn.Conv2d(b, b, 3, 1, 1, bias=False), nn.BatchNorm2d(b), nn.ReLU(True))
class Markers(nn.Module):
    """Of a figure of any size, at half its scale: is a marker's middle here, where exactly, how large, which shape and fill."""
    def __init__(s):
        super().__init__()
        s.b = block(12, 32); s.c = block(32, 64, 2); s.d = block(64, 96, 2); s.e = block(96, 128, 2)
        s.ud = block(224, 96); s.uc = block(160, 48); s.ub = block(80, 32)
        s.out = nn.Conv2d(32, 1 + 2 + 1 + FAM + FILL, 1); nn.init.constant_(s.out.bias[:1], -4)
    def forward(s, x):
        b = s.b(F.pixel_unshuffle(x, 2)); c = s.c(b); d = s.d(c); e = s.e(d)
        up = lambda t: F.interpolate(t, scale_factor=2.0, mode='nearest')
        d = s.ud(torch.cat([up(e), d], 1)); c = s.uc(torch.cat([up(d), c], 1)); b = s.ub(torch.cat([up(c), b], 1))
        return s.out(b)
def pick(o, at=.3):
    """[x, y, score, size, fam probs, fill probs] of each middle found in one output"""
    p = o[0].sigmoid(); top = (F.max_pool2d(p[None, None], 3, 1, 1)[0, 0] == p) & (p >= at); ys, xs = torch.where(top); v = o[:, ys, xs]
    r = torch.cat([(xs + v[1])[None] * 2, (ys + v[2])[None] * 2, p[ys, xs][None], v[3].exp()[None], v[4:4 + FAM].softmax(0), v[4 + FAM:].softmax(0)]).T
    r = r[r[:, 2].argsort(descending=True)][:800].numpy(); live = np.ones(len(r), bool); keep = []
    for i in range(len(r)):
        if live[i]: keep.append(i); live &= np.hypot(r[:, 0] - r[i, 0], r[:, 1] - r[i, 1]) > .3 * np.maximum(4, np.minimum(r[:, 3], r[i, 3]))
    return r[keep]
