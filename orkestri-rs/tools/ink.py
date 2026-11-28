# The ink box of a region in both captures (pixels that differ from the region's corner colour), and its weighted centre.
# python ink.py ours.png ref.png x y w h  -> one line per image: left top right bottom cx cy, and the offset ours-ref.
import os, sys
PAPER = tuple(int(os.environ.get('PAPER', '1a1a1c')[i:i + 2], 16) for i in (0, 2, 4)) + (255,)  # window paper: f6f6f6 for light scenes
from PIL import Image
paper = lambda im: Image.alpha_composite(Image.new('RGBA', im.size, PAPER), im.convert('RGBA')).convert('RGB')
x, y, w, h = map(int, sys.argv[3:7])
res = []
for p in sys.argv[1:3]:
    im = paper(Image.open(p)).crop((x, y, x + w, y + h)); bg = im.getpixel((0, 0)); px = im.load()
    pts = [(i, j, sum(abs(a - b) for a, b in zip(px[i, j], bg))) for i in range(w) for j in range(h)]
    pts = [(i, j, v) for i, j, v in pts if v > 30]
    if not pts: res.append(None); print(p[-20:], 'no ink'); continue
    tot = sum(v for _, _, v in pts)
    box = (min(i for i, _, _ in pts) + x, min(j for _, j, _ in pts) + y, max(i for i, _, _ in pts) + x, max(j for _, j, _ in pts) + y)
    c = (sum(i * v for i, _, v in pts) / tot + x, sum(j * v for _, j, v in pts) / tot + y)
    res.append((box, c, tot)); print(p[-24:], box, f'centre {c[0]:.2f},{c[1]:.2f} ink {tot}')
if all(res): print(f'offset ours-ref: dx {res[0][1][0]-res[1][1][0]:+.2f} dy {res[0][1][1]-res[1][1][1]:+.2f} ink ratio {res[0][2]/res[1][2]:.2f}')
