#!/usr/bin/env python3
"""Turns Lucide icons into Android's vector format: python3 icons.py <folder with the svg files> <res/drawable>"""
import re, sys, xml.etree.ElementTree as T
LINES = 'house search library heart shuffle repeat repeat-1 ellipsis-vertical chevron-down arrow-left settings plus list-plus list-music x check sliders-vertical mic-vocal disc-3 user external-link equal arrow-up-down log-out flame history sparkles trash-2 list-end refresh-cw copy'.split()
FULL = {'heart': 'heart_fill', 'play': 'play', 'pause': 'pause', 'skip-back': 'skip_back', 'skip-forward': 'skip_forward'}
n = lambda e, k, d=0: float(e.get(k, d))
def path(e):
    t = e.tag.split('}')[-1]
    if t == 'path': return e.get('d')
    if t in ('circle', 'ellipse'):
        x, y, a, b = n(e, 'cx'), n(e, 'cy'), n(e, 'rx', e.get('r', 0)), n(e, 'ry', e.get('r', 0)); return f'M{x-a} {y}a{a} {b} 0 1 0 {2*a} 0a{a} {b} 0 1 0 {-2*a} 0z'
    if t == 'line': return f"M{n(e,'x1')} {n(e,'y1')}L{n(e,'x2')} {n(e,'y2')}"
    if t in ('polyline', 'polygon'): return 'M' + 'L'.join(re.findall(r'[-\d.]+[ ,][-\d.]+', e.get('points'))).replace(',', ' ') + ('z' if t == 'polygon' else '')
    if t == 'rect':
        x, y, w, h, r = (n(e, k) for k in ('x', 'y', 'width', 'height', 'rx')); return f'M{x+r} {y}h{w-2*r}a{r} {r} 0 0 1 {r} {r}v{h-2*r}a{r} {r} 0 0 1 {-r} {r}h{2*r-w}a{r} {r} 0 0 1 {-r} {-r}v{2*r-h}a{r} {r} 0 0 1 {r} {-r}z'
    raise SystemExit(t)
for name, out, full in [(i, i.replace('-', '_'), False) for i in LINES] + [(i, o, True) for i, o in FULL.items()]:
    ps = [path(e) for e in T.parse(f'{sys.argv[1]}/{name}.svg').getroot() if isinstance(e.tag, str)]
    style = 'android:strokeColor="#FFF" android:strokeWidth="2" android:strokeLineCap="round" android:strokeLineJoin="round"' + (' android:fillColor="#FFF"' if full else '')
    body = '\n'.join(f'  <path android:pathData="{p}" {style}/>' for p in ps)
    open(f'{sys.argv[2]}/ic_{out}.xml', 'w').write(f'<vector xmlns:android="http://schemas.android.com/apk/res/android" android:width="24dp" android:height="24dp" android:viewportWidth="24" android:viewportHeight="24">\n{body}\n</vector>\n')
