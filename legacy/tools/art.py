"""Bakes every bitmap VOISIFY uses from brand/logo-original.jpg.
Run from the project root:  python3 tools/art.py   (needs pillow, numpy, scipy)
"""
from pathlib import Path
import numpy as np
from PIL import Image, ImageFilter
from scipy import ndimage as nd

ROOT = Path(__file__).resolve().parent.parent
UI, ICO, INST = ROOT/'ui/assets', ROOT/'src-tauri/icons', ROOT/'src-tauri/installer'


# ---------- logo ----------
def cut_logo():
    S = 3
    src = Image.open(ROOT/'brand/logo-original.jpg').convert('RGB')
    a = np.asarray(src.resize((src.width*S, src.height*S), Image.BICUBIC)).astype(np.float32)
    bg = nd.gaussian_filter(a.max(2), 1.5) <= 26
    # "outside" is background a disc can roll into from the border, so the V's narrow
    # inner channels stay black like the original on any taskbar colour
    R = 13*S
    core, _ = nd.label(nd.distance_transform_edt(bg) > R)
    rim = np.unique(np.concatenate([core[0], core[-1], core[:, 0], core[:, -1]]))
    core = np.isin(core, rim[rim > 0])
    out = bg & (nd.distance_transform_edt(~core) <= R + 4*S)
    lab, n = nd.label(~out)
    fg = lab == 1 + int(np.argmax(nd.sum(~out, lab, range(1, n+1))))
    soft = nd.gaussian_filter(fg.astype(np.float32), 3.3)
    alpha = np.clip((soft - .5)*2.2 + .45, 0, 1)
    idx = nd.distance_transform_edt(~(nd.gaussian_filter(fg.astype(np.float32), 1) > .98),
                                    return_distances=False, return_indices=True)
    im = Image.fromarray(np.dstack([a[idx[0], idx[1]], alpha*255]).clip(0, 255).astype(np.uint8), 'RGBA')
    im = im.crop(Image.fromarray((alpha > .05).astype(np.uint8)*255).getbbox())
    side = int(max(im.size)*1.02)
    sq = Image.new('RGBA', (side, side))
    sq.paste(im, ((side-im.width)//2, (side-im.height)//2))
    return sq.resize((1024, 1024), Image.LANCZOS)


def small(logo, px):
    """Downscale with premultiplied alpha; tiny sizes get extra contrast so the V, hat and snow stay apart."""
    a = np.asarray(logo).astype(np.float32)/255
    a[..., :3] *= a[..., 3:]
    chans = [np.asarray(Image.fromarray(a[..., i]).resize((px, px), Image.LANCZOS)) for i in range(4)]
    al = np.clip(chans[3], 0, 1)
    rgb = np.clip(np.dstack(chans[:3])/np.maximum(al, .08)[..., None], 0, 1)
    if px <= 48:
        k = {16: .9, 20: .8, 24: .7, 32: .55}.get(px, .35)
        blur = nd.gaussian_filter(rgb, (.8, .8, 0))
        rgb = rgb + (rgb - blur)*k
        rgb = np.clip(rgb*1.06, 0, 1)
        al = np.clip(al*1.25, 0, 1)
        if px <= 32:                                          # dark rim: the white stroke must survive a light taskbar
            rim = np.clip(nd.maximum_filter(al, 3)*.62 + nd.gaussian_filter(al, .7)*.3, 0, .85)
            out = al + rim*(1-al)
            rgb = (rgb*al[..., None] + np.array([.13, .05, .27])*(rim*(1-al))[..., None])/np.maximum(out, 1e-3)[..., None]
            al = out
    return Image.fromarray((np.dstack([rgb, al]).clip(0, 1)*255).round().astype(np.uint8), 'RGBA')


# ---------- noise ----------
def fbm(h, w, cell, octaves, seed, gain=.5):
    r = np.random.default_rng(seed); out = np.zeros((h, w), np.float32); amp = 1.0; tot = 0
    for _ in range(octaves):
        gh, gw = int(h/cell)+4, int(w/cell)+4
        z = nd.zoom(r.standard_normal((gh, gw)).astype(np.float32), cell, order=3)
        oy, ox = int(cell*1.5), int(cell*1.5)
        out += amp*z[oy:oy+h, ox:ox+w]; tot += amp*amp; amp *= gain; cell = max(2, cell/2)
    return out/np.sqrt(tot)


def warped(h, w, cell, seed, strength):
    y, x = np.mgrid[0:h, 0:w].astype(np.float32)
    dx, dy = fbm(h, w, cell*1.2, 3, seed+1), fbm(h, w, cell*1.2, 3, seed+2)
    f = fbm(h, w, cell, 7, seed, .60)
    return nd.map_coordinates(f, [y+dy*strength*.55, x+dx*strength], order=1, mode='reflect')


def ss(a, b, x):
    t = np.clip((x-a)/(b-a), 0, 1); return t*t*(3-2*t)


def save_la(name, lum, alpha, q=60):
    r = np.random.default_rng(7)
    al = np.clip(alpha*255 + r.uniform(-.5, .5, alpha.shape), 0, 255).round().astype(np.uint8)  # dither: no banding
    l = np.clip(lum*255, 0, 255).astype(np.uint8)
    Image.fromarray(np.dstack([l, l, l, al]), 'RGBA').save(UI/name, quality=q, alpha_quality=88, method=6)


def lit(d, reach=60):
    """Cheap volumetric look: density shadows whatever sits below-left of it."""
    acc = np.zeros_like(d); step = 6
    for i in range(1, reach//step):
        acc += np.roll(np.roll(d, i*step, 0), -i*step//2, 1)
    return np.exp(-acc*step/reach*1.5)


def fog():
    h, w = 640, 960
    y, x = np.mgrid[0:h, 0:w].astype(np.float32); u, v = x/w, 1-y/h      # u from the corner, v up
    for name, seed, flip in (('fog-left', 11, False), ('fog-right', 47, True)):
        n = nd.gaussian_filter(warped(h, w, 210, seed, 26), 1.6)
        body = ss(-1.7, 1.9, n)
        env = np.exp(-((u/.50)**2.0 + (v/.50)**1.9))
        d = np.clip(env*(.18 + 1.05*body) - .035, 0, 1)
        d *= ss(1, .80, u)*ss(1, .82, v)
        lum = .42 + .62*lit(d)
        save_la(name+'.webp', *( (lum[:, ::-1], d[:, ::-1]) if flip else (lum, d) ))


# ---------- camouflage ----------
def camo(h, w, cell, seed):
    f = nd.gaussian_filter(fbm(h, w, cell, 2, seed, .35), 1.2)
    pal = np.array([[58, 20, 112], [76, 29, 149], [104, 48, 196]], np.float32)
    lo, hi = np.percentile(f, 36), np.percentile(f, 71)
    k1, k2 = ss(lo-.015, lo+.015, f)[..., None], ss(hi-.015, hi+.015, f)[..., None]
    return pal[0]*(1-k1) + pal[1]*(k1-k2) + pal[2]*k2


def installer(logo):
    def bg(w, h, seed):
        S = 2; W, H = w*S, h*S
        y, x = np.mgrid[0:H, 0:W].astype(np.float32); u, v = x/W, 1-y/H
        n = ss(-1, 1.9, warped(H, W, max(W, H)/3.2, seed, 40))
        d = np.clip(np.exp(-(v/.42)**1.8)*(.25+n)*(.35+.65*np.abs(u-.5)*2), 0, 1)[..., None]
        return Image.fromarray((np.array([7, 6, 11])*(1-d*.8) + np.array([110, 62, 205])*d*.8).clip(0, 255).astype(np.uint8)), S
    im, S = bg(164, 314, 5); im = im.convert('RGBA'); s = small(logo, 132*S)
    im.alpha_composite(s, ((im.width-s.width)//2, 58*S)); im.convert('RGB').resize((164, 314), Image.LANCZOS).save(INST/'sidebar.bmp')
    im, S = bg(150, 57, 9); im = im.convert('RGBA'); s = small(logo, 48*S)
    im.alpha_composite(s, (im.width-s.width-6*S, 4*S)); im.convert('RGB').resize((150, 57), Image.LANCZOS).save(INST/'header.bmp')


def save_ico(ims):
    """Small sizes as plain bitmaps (what the taskbar and tray load best), 128 and 256 as PNG."""
    import io, struct
    parts = []
    for s, im in ims.items():
        b = io.BytesIO(); im.save(b, 'ICO', sizes=[(s, s)], bitmap_format='png' if s >= 128 else 'bmp')
        raw = b.getvalue(); body = raw[22:]
        if s < 128:                               # Pillow leaves wrong size hints and no transparency mask; Windows expects the mask
            body = body[:20] + bytes(12) + body[32:] + bytes(s * ((s + 31)//32*4))
        parts.append((raw[6:14] + struct.pack('<I', len(body)), body))
    at, head, data = 6 + 16*len(parts), struct.pack('<3H', 0, 1, len(parts)), b''
    for entry, body in parts:
        head += entry + struct.pack('<I', at + len(data)); data += body
    (ICO/'icon.ico').write_bytes(head + data)


def icons(logo):
    logo.save(ROOT/'brand/logo-transparent.png')
    small(logo, 512).save(UI/'logo.webp', quality=88, alpha_quality=95, method=6)
    small(logo, 96).save(UI/'logo-96.webp', quality=92, alpha_quality=95, method=6)
    sizes = [16, 20, 24, 32, 40, 48, 64, 128, 256]
    ims = {s: small(logo, s) for s in sizes}
    save_ico(ims)
    for s, n in ((32, '32x32'), (128, '128x128'), (256, '128x128@2x')): ims[s].save(ICO/f'{n}.png')
    small(logo, 512).save(ICO/'icon.png'); ims[32].save(ICO/'tray.png')
    Image.fromarray(camo(480, 480, 130, 17).clip(0, 255).astype(np.uint8)).save(UI/'camo.webp', quality=60, method=6)


if __name__ == '__main__':
    from concurrent.futures import ProcessPoolExecutor
    logo = cut_logo()
    with ProcessPoolExecutor() as ex:
        for f in [ex.submit(fog), ex.submit(installer, logo), ex.submit(icons, logo)]: f.result()
    for p in sorted([*UI.glob('*'), *ICO.glob('*'), *INST.glob('*')]): print(f'{p.stat().st_size/1024:7.1f} KB  {p.relative_to(ROOT)}')
