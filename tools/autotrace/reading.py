"""How PlotTracer read a figure, drawn on it: `reading.py NAME.reading.json PICTURE OUT.png`.

The record comes from `plottracer read PICTURE --record`. Three pictures side by side: what the axes and the legend were
read as, what was seen in the plot, and what was recorded. Below them, each decision in words."""
import json, sys
from PIL import Image, ImageDraw, ImageFont

COLORS = [(230, 25, 75), (0, 130, 200), (60, 160, 60), (245, 130, 48), (145, 30, 180), (0, 150, 150), (240, 50, 230), (128, 90, 0), (90, 90, 90), (170, 200, 0)]


def font(size):
    try:
        return ImageFont.truetype("DejaVuSans.ttf", size)
    except OSError:
        return ImageFont.load_default()


def steps(rec, name):
    return [s["what"] for s in rec["steps"] if s["step"] == name]


def picture(rec, path, wide=620):
    img = Image.open(path).convert("RGB")
    k = wide / img.width
    base = img.resize((wide, round(img.height * k)), Image.LANCZOS).convert("RGB")
    pale = Image.blend(base, Image.new("RGB", base.size, "white"), 0.55)
    out, small = [], font(12)
    at = lambda p: (p[0] * k, p[1] * k)
    rect = lambda b: [b["x0"] * k, b["y0"] * k, b["x1"] * k, b["y1"] * k]

    a = pale.copy()
    d = ImageDraw.Draw(a)
    for axes in steps(rec, "axes")[-1:]:
        for name, color in (("x", COLORS[1]), ("y", COLORS[2])):
            for p in axes[name]["pairs"]:
                d.rectangle(rect(p["label_box"]), outline=color, width=2)
                t = p["tick"]
                x, y = at((t["x"], t["y"]) if isinstance(t, dict) else t)
                d.ellipse([x - 3, y - 3, x + 3, y + 3], fill=color)
                b = rect(p["label_box"])
                d.text((b[0], b[1] - 13), f"{p['value']:g}", fill=color, font=small)
        area = axes.get("data_area")
        if area:
            d.rectangle([area["x"] * k, area["y"] * k, (area["x"] + area["width"]) * k, (area["y"] + area["height"]) * k], outline=COLORS[4])
    for s in steps(rec, "series to read")[-1:]:
        for i, e in enumerate(s["entries"]):
            c = COLORS[i % len(COLORS)]
            if e["sample box"]:
                d.rectangle(rect(e["sample box"]), outline=c, width=2)
            if s["legend"]:
                d.rectangle(rect(e["name box"]), outline=c, width=2)
    for g in steps(rec, "gridlines taken out")[-1:]:
        for y in g["level"]:
            d.line([0, y * k, wide, y * k], fill=(255, 170, 0))
        for x in g["upright"]:
            d.line([x * k, 0, x * k, a.height], fill=(255, 170, 0))
    out.append(("axes, legend, gridlines", a))

    a = pale.copy()
    d = ImageDraw.Draw(a)
    for parts in steps(rec, "parts of the figure")[-1:]:
        for p in parts:
            if p["cls"] == "bar":
                d.rectangle(rect(p["box"]), outline=COLORS[0], width=1)
    for seen in steps(rec, "markers seen")[-1:]:
        for x, y, w, score in seen or []:
            r = max(3, w * k / 2)
            d.ellipse([x * k - r, y * k - r, x * k + r, y * k + r], outline=COLORS[0] if score >= 0.3 else (190, 190, 190))
    off, n = [0, 0], 0
    for s in rec["steps"]:
        what = s["what"]
        put = lambda p: at((p[0] + off[0], p[1] + off[1]))
        if s["step"] == "lines looked for":
            off = what["from"]
        elif s["step"] == "pieces":
            for p in what["pieces"]:
                pts = [put(q) for q in p["points"]]
                if len(pts) > 1:
                    d.line(pts, fill=COLORS[n % len(COLORS)], width=3 if p["shared"] else 2)
                n += 1
    off = [0, 0]
    for s in rec["steps"]:
        what = s["what"]
        put = lambda p: at((p[0] + off[0], p[1] + off[1]))
        if s["step"] == "lines looked for":
            off = what["from"]
        elif s["step"] == "meeting":
            x, y = put(what["at"])
            d.ellipse([x - 6, y - 6, x + 6, y + 6], outline=(0, 120, 0) if what["said"] == "joined" else (220, 0, 0), width=2)
        elif s["step"] == "gap" and what["said"] == "joined":
            d.line([put(what["from"]), put(what["to"])], fill=(0, 0, 0), width=1)
    out.append(("seen in the plot: pieces, meetings (green joined, red unsure), markers, bars", a))

    a = pale.copy()
    d = ImageDraw.Draw(a)
    for rs in steps(rec, "recorded")[-1:]:
        for i, s in enumerate(rs):
            c = COLORS[i % len(COLORS)]
            for p in s["points"]:
                x, y = at(p)
                d.rectangle([x - 2, y - 2, x + 2, y + 2], fill=c)
            d.text((4, 2 + 13 * i), f"{s['name']} ({len(s['points'])})", fill=c, font=small)
    out.append(("recorded", a))
    sheet = Image.new("RGB", (wide * 3 + 20, base.height + 20), "white")
    d = ImageDraw.Draw(sheet)
    for i, (t, a) in enumerate(out):
        d.text((i * (wide + 10) + 4, 3), t, fill="black", font=small)
        sheet.paste(a, (i * (wide + 10), 20))
    return sheet


def words(rec):
    out = []
    if rec["refused"]:
        out.append(f"refused: {rec['refused']}")
    for axes in steps(rec, "axes")[-1:]:
        for n in "xy":
            o = axes[n]["outcome"]
            out.append(f"{n} axis: " + (f"NOT READ, {o['Err']}" if "Err" in o else "read") + "; used " + ", ".join(p["label"] for p in axes[n]["pairs"]) + (f"; {len(axes[n]['unused'])} not used" if axes[n]["unused"] else ""))
    for s in steps(rec, "series to read")[-1:]:
        out.append(("legend: " if s["legend"] else "no legend: ") + "; ".join(f"{e['name'] or '?'} {e['color'] and [round(c) for c in e['color']]} {e['sample']}" for e in s["entries"]))
    for i in steps(rec, "ink left out"):
        out.append(f"color {[round(c) for c in i['color']]} left out: {i['why']}")
    for p in steps(rec, "plan")[-1:]:
        out += ["plan: " + t[:200] for t in p]
    m = steps(rec, "meeting")
    if m:
        out.append(f"meetings: {sum(q['said'] == 'joined' for q in m)} joined, {sum(q['said'] != 'joined' for q in m)} unsure")
    g = steps(rec, "gap")
    if g:
        out.append(f"gaps joined: {sum(q['said'] == 'joined' for q in g)}")
    n = steps(rec, "line")
    if n:
        out.append(f"lines: {sum(q['said'] == 'kept' for q in n)} kept, {sum(q['said'] != 'kept' for q in n)} too small")
    for r in steps(rec, "read"):
        out += ["said: " + t[:220] for t in r["said"]]
    return out


if __name__ == "__main__":
    rec = json.load(open(sys.argv[1]))
    picture(rec, sys.argv[2]).save(sys.argv[3])
    print("\n".join(words(rec)))
