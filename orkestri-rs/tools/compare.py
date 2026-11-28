# Diffs a capture of the Rust app against a reference capture of the Electron app (same size, scale 1).
# python compare.py ours.png reference.png out-diff.png [x y w h]
# Prints the share of pixels that differ by more than 16 in any channel, and writes a diff picture:
# reference dimmed, differing pixels in red.
import os, sys
PAPER = tuple(int(os.environ.get('PAPER', '1a1a1c')[i:i + 2], 16) for i in (0, 2, 4)) + (255,)  # window paper: f6f6f6 for light scenes
from PIL import Image, ImageChops
# Both are laid over the window paper (#1a1a1c) first: a reference captured with the material on has a translucent sidebar.
paper = lambda im: Image.alpha_composite(Image.new('RGBA', im.size, PAPER), im.convert('RGBA'))
ours, ref = (paper(Image.open(p)) for p in sys.argv[1:3])
if len(sys.argv) > 4:
    x, y, w, h = map(int, sys.argv[4:8]); box = (x, y, x + w, y + h); ours, ref = ours.crop(box), ref.crop(box)
if ours.size != ref.size: sys.exit(f'size {ours.size} != {ref.size}')
diff = ImageChops.difference(ours, ref)
mask = diff.convert('RGBA').split()
bad = Image.eval(ImageChops.lighter(ImageChops.lighter(mask[0], mask[1]), ImageChops.lighter(mask[2], mask[3])), lambda v: 255 if v > 16 else 0)
share = sum(1 for v in bad.getdata() if v) / (bad.size[0] * bad.size[1])
out = Image.blend(ref.convert('RGB'), Image.new('RGB', ref.size), 0.6)
out.paste((255, 0, 0), mask=bad)
out.save(sys.argv[3])
print(f'{share:.2%} differ')
