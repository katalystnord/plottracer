"""PDFs whose minus signs are drawn, as matplotlib does with its usual fonts, and not among the text: python3 make.py"""
import os
import matplotlib
matplotlib.use("Agg")
import matplotlib.pyplot as plt
import numpy as np

here = os.path.dirname(os.path.abspath(__file__))
x = np.linspace(-60, -10, 40)
fig, a = plt.subplots(figsize=(6, 4))
a.plot(x, x / 100 - 0.05)
a.set_xlabel("Temperature (C)"); a.set_ylabel("Rate (1/s)")
fig.tight_layout(); fig.savefig(os.path.join(here, "all-negative.pdf"), metadata={"CreationDate": None}); plt.close(fig)

fig, a = plt.subplots(figsize=(6, 4))
a.plot(x + 35, np.sin(x / 8))
a.yaxis.tick_right()
fig.tight_layout(); fig.savefig(os.path.join(here, "both-signs-right.pdf"), metadata={"CreationDate": None}); plt.close(fig)
