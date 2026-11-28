# Renders the Neon Sunset backdrop (extensions-samples/orkestri.neon-sunset/media/sunset.mp4): a seamless 8 s loop, 1280x720.
# python tools/neon-sunset.py | ffmpeg -f rawvideo -pix_fmt rgb24 -s 1280x720 -r 24 -i - -an -c:v libx264 -preset slow -crf 22 -pix_fmt yuv420p -movflags +faststart sunset.mp4
# python tools/neon-sunset.py still <frame> <out.png>: one frame.
import sys, math
import numpy as np
from PIL import Image, ImageDraw, ImageFilter

W, H, FPS, SECS = 1280, 720, 24, 8
N = FPS * SECS
HZ = int(H * 0.60)  # horizon
TAU = math.tau

def hexc(h):
    h = h.lstrip('#'); return np.array([int(h[i:i + 2], 16) for i in (0, 2, 4)], np.float32)

DEEP, PURPLE, MAGENTA, CORAL_PINK, CORAL, ORANGE, YELLOW = map(hexc, ['#3B146B', '#7B208F', '#C9349B', '#F36A78', '#F87572', '#FF9B55', '#FFB458'])
NIGHT = hexc('#12061f')

def ramp(stops, n):
    """stops: [(pos 0..1, colour)] -> n x 3"""
    xs = np.linspace(0, 1, n)
    out = np.zeros((n, 3), np.float32)
    for c in range(3):
        out[:, c] = np.interp(xs, [s[0] for s in stops], [s[1][c] for s in stops])
    return out

# ---- static layers ----
sky_col = ramp([(0, NIGHT), (0.22, DEEP), (0.48, PURPLE), (0.72, MAGENTA), (0.9, CORAL_PINK), (1.0, CORAL)], HZ)
sky = np.repeat(sky_col[:, None, :], W, axis=1)

rng = np.random.default_rng(7)
stars = [(rng.uniform(0, W), rng.uniform(0, HZ * 0.45), rng.uniform(0.6, 1.6), rng.integers(1, 4), rng.uniform(0, 1)) for _ in range(90)]

# sun
SR = int(H * 0.25)
SC = (W // 2, HZ - int(SR * 0.18))
yy, xx = np.mgrid[0:H, 0:W]
sun_mask = ((xx - SC[0]) ** 2 + (yy - SC[1]) ** 2) <= SR ** 2
sun_t = np.clip((yy - (SC[1] - SR)) / (2 * SR), 0, 1)

# skyline (right) and palms (left): drawn once on RGBA, palms re-drawn per frame for sway
def skyline():
    im = Image.new('RGBA', (W, H), (0, 0, 0, 0))
    d = ImageDraw.Draw(im)
    r = np.random.default_rng(3)
    x = int(W * 0.62)
    blds = []
    while x < W + 40:
        w = int(r.uniform(22, 58)); h = int(r.uniform(40, 190) * (1.25 if r.uniform() < 0.25 else 1))
        blds.append((x, HZ - h, x + w, HZ))
        x += w + int(r.uniform(2, 10))
    for b in blds:
        d.rectangle(b, fill=(40, 12, 70, 255))
        if b[3] - b[1] > 150:  # antenna
            cx = (b[0] + b[2]) // 2; d.line([(cx, b[1]), (cx, b[1] - 18)], fill=(40, 12, 70, 255), width=2)
    wins = []
    for b in blds:
        for wy in range(b[1] + 8, b[3] - 6, 9):
            for wx in range(b[0] + 5, b[2] - 5, 8):
                if r.uniform() < 0.32:
                    wins.append((wx, wy, r.choice([0, 1, 2]), r.uniform(0, 1), r.uniform() < 0.12))
    return im, wins

city, windows = skyline()
WIN_COL = [(255, 180, 88), (243, 106, 120), (255, 120, 210)]

def palm(d, base, height, lean, sway, scale):
    bx, by = base
    pts = []
    for i in range(21):
        t = i / 20
        x = bx + lean * height * t * t + sway * 6 * t * t
        y = by - height * t
        pts.append((x, y))
    for i in range(20):
        w = (11 - 6 * (i / 20)) * scale
        d.line([pts[i], pts[i + 1]], fill=(26, 8, 44, 255), width=int(max(2, w)))
    top = pts[-1]
    for k in range(9):
        a = -math.pi / 2 + (k - 4) * 0.42 + sway * 0.05 * math.sin(k)
        L = (95 + 25 * math.cos(k * 1.7)) * scale
        frond = []
        for j in range(13):
            t = j / 12
            ang = a + (0.9 * t * t) * (1 if math.cos(a) >= 0 else -1) + (0.9 * t * t if abs(math.cos(a)) < 0.25 else 0)
            frond.append((top[0] + math.cos(a) * L * t + sway * 4 * t, top[1] + math.sin(a) * L * t + 70 * scale * t * t))
        for j in range(12):
            wdt = (9 * math.sin(math.pi * (j + 0.5) / 12)) * scale
            p0, p1 = frond[j], frond[j + 1]
            d.line([p0, p1], fill=(26, 8, 44, 255), width=int(max(1, wdt)))
            # leaflets
            dx, dy = p1[0] - p0[0], p1[1] - p0[1]
            n = math.hypot(dx, dy) or 1
            nx, ny = -dy / n, dx / n
            ll = 16 * math.sin(math.pi * (j + 0.5) / 12) * scale
            for s in (-1, 1):
                d.line([p0, (p0[0] + nx * ll * s + dx * 0.6, p0[1] + ny * ll * s + dy * 0.6 + 6 * scale)], fill=(26, 8, 44, 255), width=max(1, int(2 * scale)))

PALMS = [((int(W * 0.07), HZ + 60), 330, 0.18, 1.0, 0.0), ((int(W * 0.17), HZ + 40), 250, -0.12, 0.8, 1.7), ((int(W * 0.25), HZ + 25), 190, 0.08, 0.62, 3.1),
         ((int(W * 0.95), HZ + 70), 300, -0.2, 0.95, 4.4)]

# clouds: a horizontal band tile that wraps (period W), drifted one width per loop
def cloud_tile():
    im = Image.new('L', (W, HZ), 0)
    d = ImageDraw.Draw(im)
    r = np.random.default_rng(11)
    for _ in range(26):
        cx = r.uniform(0, W); cy = r.uniform(HZ * 0.45, HZ * 0.9); rw = r.uniform(90, 260); rh = r.uniform(8, 22)
        for off in (-W, 0, W):
            d.ellipse((cx - rw + off, cy - rh, cx + rw + off, cy + rh), fill=int(r.uniform(60, 140)))
    return np.asarray(im.filter(ImageFilter.GaussianBlur(10)), np.float32) / 255

clouds = cloud_tile()

ground_col = ramp([(0, hexc('#2a0d45')), (1, NIGHT)], H - HZ)

def frame(i):
    p = i / N  # loop phase 0..1
    img = np.zeros((H, W, 3), np.float32)
    img[:HZ] = sky
    # sun with stripes moving down (one stripe spacing per loop... several for speed)
    sc = (1 - sun_t[..., None]) * YELLOW + sun_t[..., None] * CORAL_PINK
    sc = np.where((sun_t < 0.55)[..., None], (1 - sun_t[..., None] / 0.55) * YELLOW + (sun_t[..., None] / 0.55) * ORANGE, (1 - (sun_t[..., None] - 0.55) / 0.45) * ORANGE + ((sun_t[..., None] - 0.55) / 0.45) * CORAL_PINK)
    rel = (yy - SC[1]) / SR  # -1..1
    band = np.clip((rel + 0.55) / 0.75, 0, 1)
    ph = ((rel + 0.55) / 0.11 - p * 4) % 1.0
    gap = (rel > -0.55) & (ph < (0.06 + 0.5 * band))
    m = sun_mask & ~gap & (yy < HZ)
    img[m] = sc[m]
    # sun glow
    glow = np.exp(-(((xx - SC[0]) ** 2 + (yy - SC[1]) ** 2) / (SR * 1.9) ** 2))[..., None] * 0.35
    img[:HZ] += (glow[:HZ] * (ORANGE - img[:HZ]) * 0.6)
    # clouds drifting
    shift = int(p * W)
    cl = np.roll(clouds, shift, axis=1)[..., None]
    img[:HZ] = img[:HZ] * (1 - cl * 0.55) + cl * 0.55 * (CORAL * 0.85 + MAGENTA * 0.15)
    # stars
    for (sx, sy, sr, k, ph0) in stars:
        a = 0.35 + 0.65 * (0.5 + 0.5 * math.sin(TAU * (p * k + ph0)))
        x0, y0 = int(sx), int(sy)
        if 0 <= x0 < W and 0 <= y0 < HZ:
            img[y0, x0] = img[y0, x0] * (1 - a) + 255 * a
    # ground
    img[HZ:] = np.repeat(ground_col[:, None, :], W, axis=1)
    # the wet ground's lines coming at the viewer (perspective), faint magenta
    for j in range(16):
        dd = 1 + ((j - p * 4) % 16) * 0.6
        z = 1 / dd
        y = HZ + int((H - HZ) * z)
        if y < H:
            a = 0.10 + 0.22 * z
            img[y:y + 1 + int(2 * z)] = img[y:y + 1 + int(2 * z)] * (1 - a) + MAGENTA * a
    # reflections of the sun on the wet ground: shimmering bars under the sun
    for k in range(14):
        t = (k + 0.5) / 14
        y = HZ + int((H - HZ) * t ** 1.6)
        half = int(SR * (1.05 - 0.6 * t) * (0.75 + 0.25 * math.sin(TAU * (p * 2 + k * 0.37))))
        hgt = max(1, int(2 + 5 * t))
        col = (1 - t) * ORANGE + t * MAGENTA
        img[y:y + hgt, max(0, SC[0] - half):SC[0] + half] = img[y:y + hgt, max(0, SC[0] - half):SC[0] + half] * 0.45 + col * 0.55 * (1 - t * 0.6)
    out = Image.fromarray(np.clip(img, 0, 255).astype(np.uint8))
    # road and light trails on a glow layer
    road = Image.new('RGBA', (W, H), (0, 0, 0, 0))
    d = ImageDraw.Draw(road)
    vx = W // 2
    d.polygon([(vx - 4, HZ), (vx + 4, HZ), (vx + int(W * 0.42), H), (vx - int(W * 0.42), H)], fill=(30, 12, 48, 245))
    lights = Image.new('RGBA', (W, H), (0, 0, 0, 0))
    dl = ImageDraw.Draw(lights)
    def at(z, side):  # z in (0, 1]: 1 near; x on an edge line, perspective
        y = HZ + (H - HZ) * z
        return vx + side * (4 + (W * 0.42 - 4) * z), y
    # edge lines
    for side in (-1, 1):
        dl.line([at(0, side), at(1.05, side)], fill=(243, 106, 120, 200), width=3)
    # centre dashes coming at the viewer: depth d in [1, 9), y = HZ + k/d
    k = (H - HZ) * 1.0
    for j in range(12):
        dd = 1 + ((j - p * 4) % 12) * 0.75
        z0, z1 = 1 / dd, 1 / (dd + 0.35)
        if z0 > 1.2:
            continue
        y0, y1 = HZ + (H - HZ) * z0, HZ + (H - HZ) * z1
        w0, w1 = 2 + 10 * z0, 2 + 10 * z1
        dl.polygon([(vx - w0 / 2, y0), (vx + w0 / 2, y0), (vx + w1 / 2, y1), (vx - w1 / 2, y1)], fill=(255, 180, 88, 230))
    # light trails (pink and coral) streaking along both sides
    for side, col, n0 in ((-1, (255, 70, 170), 0.0), (1, (248, 117, 114), 0.5), (-1, (243, 106, 120), 0.25), (1, (201, 52, 155), 0.75)):
        for j in range(3):
            dd = 1 + ((j * 4 + n0 * 4 - p * 12) % 12)
            z0, z1 = min(1.1, 1.6 / dd), 1.6 / (dd + 2.5)
            inner = 0.82 if (j + int(n0 * 4)) % 2 else 0.9
            a0 = at(z0, side); a1 = at(z1, side)
            a0 = (vx + (a0[0] - vx) * inner, a0[1]); a1 = (vx + (a1[0] - vx) * inner, a1[1])
            dl.line([a1, a0], fill=col + (235,), width=max(2, int(9 * z0)))
    glowl = lights.filter(ImageFilter.GaussianBlur(9))
    out.paste(road, (0, 0), road)
    out = Image.alpha_composite(out.convert('RGBA'), glowl)
    out = Image.alpha_composite(out, glowl)
    out = Image.alpha_composite(out, lights)
    # skyline with blinking windows
    c = city.copy()
    dc = ImageDraw.Draw(c)
    for (wx, wy, ci, ph0, blink) in windows:
        on = (not blink) or (math.sin(TAU * (p * 2 + ph0)) > -0.2)
        if on:
            dc.rectangle((wx, wy, wx + 3, wy + 4), fill=WIN_COL[ci] + (230,))
    cg = c.filter(ImageFilter.GaussianBlur(3))
    out = Image.alpha_composite(out, cg)
    out = Image.alpha_composite(out, c)
    # palms swaying (period = loop)
    pl = Image.new('RGBA', (W, H), (0, 0, 0, 0))
    dp = ImageDraw.Draw(pl)
    for (base, h, lean, scale, ph0) in PALMS:
        palm(dp, base, h * scale / scale, lean, math.sin(TAU * p + ph0) * 1.2, scale)
    out = Image.alpha_composite(out, pl)
    return out.convert('RGB')

if __name__ == '__main__':
    if len(sys.argv) > 1 and sys.argv[1] == 'still':
        frame(int(sys.argv[2])).save(sys.argv[3]); sys.exit()
    o = sys.stdout.buffer
    for i in range(N):
        o.write(frame(i).tobytes())
