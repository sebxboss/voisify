#!/usr/bin/env python3
"""Draws the logo and every picture made from it: python3 brand/logo.py   (needs pillow and resvg-py)
The V is one folded line on a 60 degree grid, cut where it passes under itself. Small icons get a thicker line, the smallest ones filled arms."""
import io, math, pathlib
import resvg_py
from PIL import Image
root = pathlib.Path(__file__).resolve().parent.parent; T = math.tan(math.radians(60))
PALE, PURPLE, TILE = '#EEE9FB', '#9A45FF', '#1C1033'

def meet(p1, p2, p3, p4):
    (x1, y1), (x2, y2), (x3, y3), (x4, y4) = p1, p2, p3, p4; d = (x1 - x2) * (y3 - y4) - (y1 - y2) * (x3 - x4); a, b = x1 * y2 - y1 * x2, x3 * y4 - y3 * x4
    return (a * (x3 - x4) - (x1 - x2) * b) / d, (a * (y3 - y4) - (y1 - y2) * b) / d
def line(p, w, start, end):
    """The outline of a folded line; `start` and `end`: the directions its ends are cut in."""
    sides = []
    for s in (1, -1):
        e = [((x - (v - y) / (l := math.hypot(u - x, v - y)) * s * w / 2, y + (u - x) / l * s * w / 2), (u - (v - y) / l * s * w / 2, v + (u - x) / l * s * w / 2)) for (x, y), (u, v) in zip(p, p[1:])]
        cut = lambda at, d: (at, (at[0] + d[0], at[1] + d[1]))
        sides.append([meet(*e[0], *cut(p[0], start))] + [meet(*a, *b) for a, b in zip(e, e[1:])] + [meet(*e[-1], *cut(p[-1], end))])
    return sides[0] + sides[1][::-1]
def shape(w=62, band=208, gap=34, filled=False):
    """Left and right part. w: thickness, band: width of an arm, gap: the air at a crossing."""
    half = 452; down = lambda x, y, s: (x + s * y / T, y); low = half * T; side = low - band / 2 * T; inner = band / 2 - side / T
    if filled: return [(-half, 0), (-half + band, 0), (band / 2, side), (0, low)], [(half - band, 0), (half, 0), down(half, side - gap * 1.6, -1), down(half - band, (half - band - inner) * T / 2 - gap * 1.6, -1)]
    cut, under = side - w * .6 - gap, (half - band - inner) * T / 2 - (w / 2 + gap) * 1.35
    left = line([down(-half, cut, 1), (-half, 0), (inner, 0), (band / 2, side), (0, low), (-band / 2, side), (-band * .2, side - band * .3 * T)], w, (-1, T), (1, T))
    return left, line([down(half - band, under, -1), (half - band, 0), (half, 0), down(half, cut, -1)], w, (1, T), (1, T))
def svg(part, tile=None, corner=0., **k):
    """`part`: how much of the picture the V fills; `tile`: what it stands on."""
    both = shape(**k); xs, ys = zip(*both[0], *both[1]); side = max(max(xs) - min(xs), max(ys) - min(ys)) / part
    x, y = (min(xs) + max(xs) - side) / 2, (min(ys) + max(ys) - side) / 2 + (side * .02 if tile else 0) # its weight sits high
    d = ['M' + ' '.join(f'{a - x:.1f},{b - y:.1f}' for a, b in p) + 'Z' for p in both]
    ground = f'<rect width="{side:.1f}" height="{side:.1f}" rx="{side * corner:.1f}" fill="{tile}"/>' if tile else ''
    return f'<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 {side:.1f} {side:.1f}">{ground}<path fill="{PURPLE}" d="{d[1]}"/><path fill="{PALE}" d="{d[0]}"/></svg>'
def png(s, px): return Image.open(io.BytesIO(bytes(resvg_py.svg_to_bytes(svg_string=s, width=px, height=px)))).convert('RGBA')
def icon(px):
    k = dict(band=300, gap=52, filled=True) if px <= 24 else dict(w=104, band=262, gap=34) if px <= 40 else dict(w=80, band=230, gap=32) if px <= 64 else {}
    return png(svg(.8 if px <= 24 else .74, TILE, .22, **k), px)

if __name__ == '__main__':
    mark = svg(.98); (root / 'brand/logo.svg').write_text(mark); (root / 'brand/icon.svg').write_text(svg(.66, TILE))
    png(mark, 512).save(root / 'assets/logo.webp', lossless=True); png(mark, 480).save(root / 'android/res/drawable-xxhdpi/logo.webp', lossless=True)
    sizes = [16, 20, 24, 32, 40, 48, 64, 128, 256]; icon(256).save(root / 'assets/icon.ico', sizes=[(s, s) for s in sizes], append_images=[icon(s) for s in sizes[:-1]])
    icon(32).save(root / 'assets/tray.png', optimize=True)
    full = svg(.62, TILE); png(full, 1024).convert('RGB').save(root / 'ios/icon.png', optimize=True); png(full, 144).convert('RGB').save(root / 'android/res/mipmap-xxhdpi/icon.png', optimize=True)
    png(svg(.44), 324).save(root / 'android/res/mipmap-xxhdpi/icon_front.png', optimize=True) # Android cuts a circle out of the middle
    png(full, 1024).convert('RGB').save(root / 'brand/discord.png', optimize=True)
    # the installer: the V whole on its first page, small in the corner on the others
    a = Image.new('RGB', (656, 1256), TILE); v = png(mark, 540); a.paste(v, (58, 250), v); a.resize((164, 314), Image.LANCZOS).save(root / 'installer/sidebar.bmp')
    b = Image.new('RGB', (600, 228), TILE); v = png(mark, 168); b.paste(v, (404, 40), v); b.resize((150, 57), Image.LANCZOS).save(root / 'installer/header.bmp')
