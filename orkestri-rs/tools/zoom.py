# Side by side, magnified: ours | reference | diff, of one region. python zoom.py ours.png ref.png out.png x y w h [scale]
import os, sys
PAPER = tuple(int(os.environ.get('PAPER', '1a1a1c')[i:i + 2], 16) for i in (0, 2, 4)) + (255,)  # window paper: f6f6f6 for light scenes
from PIL import Image, ImageChops
paper = lambda im: Image.alpha_composite(Image.new('RGBA', im.size, PAPER), im.convert('RGBA')).convert('RGB')
x, y, w, h = map(int, sys.argv[4:8]); k = int(sys.argv[8]) if len(sys.argv) > 8 else 8
a, b = (paper(Image.open(p)).crop((x, y, x + w, y + h)) for p in sys.argv[1:3])
d = Image.eval(ImageChops.difference(a, b), lambda v: min(255, v * 4))
out = Image.new('RGB', (w * 3 + 4, h), (255, 0, 255))
for i, im in enumerate((a, b, d)): out.paste(im, (i * (w + 2), 0))
out.resize((out.width * k, out.height * k), Image.NEAREST).save(sys.argv[3])
