"""Render the PWA PNG icons (a flat-top hex with an ice-coloured rim and a crystal),
matching icons/icon.svg. Pure stdlib so it runs anywhere: python3 make-icons.py"""
import math, struct, zlib, pathlib

BG, TOP, RIM = (0x07, 0x09, 0x0D), (0x14, 0x1C, 0x27), (0x8F, 0xF3, 0xFF)

def hex_sdf(x, y, r):
    # Flat-top hexagon of circumradius r centred at the origin; < 0 inside.
    x, y = abs(x), abs(y)
    apo = r * math.sqrt(3) / 2
    return max(y - apo, (x * math.sqrt(3) / 2 + y / 2) - apo)

def render(size):
    rows = []
    for py in range(size):
        row = bytearray([0])
        for px in range(size):
            x = (px + 0.5) / size * 512 - 256
            y = (py + 0.5) / size * 512 - 256
            d = hex_sdf(x, y, 160)
            crystal = abs(x) / 44 + abs(y) / 86 <= 1
            if crystal:
                c = RIM
            elif abs(d) <= 7:
                c = RIM
            elif d < 0:
                c = TOP
            else:
                c = BG
            row += bytes(c)
        rows.append(bytes(row))
    raw = zlib.compress(b"".join(rows), 9)
    chunk = lambda t, d: struct.pack(">I", len(d)) + t + d + struct.pack(">I", zlib.crc32(t + d) & 0xFFFFFFFF)
    return b"\x89PNG\r\n\x1a\n" + chunk(b"IHDR", struct.pack(">IIBBBBB", size, size, 8, 2, 0, 0, 0)) + chunk(b"IDAT", raw) + chunk(b"IEND", b"")

out = pathlib.Path(__file__).parent / "icons"
for s in (192, 512):
    (out / f"icon-{s}.png").write_bytes(render(s))
    print("wrote", out / f"icon-{s}.png")
