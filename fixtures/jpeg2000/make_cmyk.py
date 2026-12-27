"""A figure in printing inks whose colors are named by a profile: paper, a line in cyan and one in black."""
import struct
from io import BytesIO
from PIL import Image

im = Image.new("CMYK", (40, 32), (0, 0, 0, 0))
for x in range(5, 35):
    for y, ink in ((16, (255, 0, 0, 0)), (24, (0, 0, 0, 255))):
        for d in (-1, 0, 1):
            im.putpixel((x, y + d), ink)
out = BytesIO()
im.save(out, "JPEG2000", irreversible=False, mct=0)
b = out.getvalue()

# the head of a profile is all that says "CMYK"
profile = bytearray(132)
profile[0:4] = struct.pack(">I", 132)
profile[8:12] = b"\x02\x40\x00\x00"
profile[12:24] = b"prtrCMYKLab "
profile[36:40] = b"acsp"
colr = struct.pack(">I4sBBB", 11 + len(profile), b"colr", 2, 0, 0) + bytes(profile)
head = b.index(b"jp2h") - 4
size = struct.unpack(">I", b[head : head + 4])[0]
old = b.index(b"colr") - 4
old_size = struct.unpack(">I", b[old : old + 4])[0]
inside = b[head + 8 : old] + colr + b[old + old_size : head + size]
open("cmyk-profile.jp2", "wb").write(b[:head] + struct.pack(">I", 8 + len(inside)) + b"jp2h" + inside + b[head + size :])
