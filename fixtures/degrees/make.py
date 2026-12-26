"""Two figures with degrees on their axes: a section along a parallel, and a small map in degrees and minutes."""
import matplotlib
matplotlib.use("Agg")
import matplotlib.pyplot as plt

fig, ax = plt.subplots(figsize=(7, 4.6), dpi=130)
ax.plot([-30, -20, -10, 0, 10], [4, 9, 6, 11, 8], "o-")
ax.set_xticks([-30, -20, -10, 0, 10], ["30°W", "20°W", "10°W", "0°", "10°E"])
ax.set_xlabel("Longitude")
ax.set_ylabel("Temperature (°C)")
fig.savefig("longitude.png")

fig, ax = plt.subplots(figsize=(7, 5.4), dpi=130)
ax.plot([18.0, 18.25, 18.5, 18.75], [59.25, 59.5, 59.35, 59.6], "s")
ax.set_xticks([18, 18.25, 18.5, 18.75], ["18°00'E", "18°15'E", "18°30'E", "18°45'E"])
ax.set_yticks([59.25, 59.5, 59.75], ["59°15'N", "59°30'N", "59°45'N"])
ax.set_ylim(59.15, 59.8)
fig.savefig("map.png")
print([tuple(ax.transData.transform((x, y))) for x, y in ((18, 59.25), (18.75, 59.6))], fig.bbox.height)
