//! Own (owner request 2026-11-20, BUGS #119): the look of the setup and update window, the introduction's
//! (crates/app/src/shell/onboarding.rs) drawn pixel by pixel at the window's scale, as crisp at 200% as at 100%: the
//! plum-black ground with soft neon glows, the mascot, Geist text (the repository's font files, loaded into this process
//! only and drawn by GDI), a neon pill and a slim progress bar. Shapes are anti-aliased by their distance to each pixel.
//! Everything is laid out in logical units (96 dpi is 1).
use std::sync::{Mutex, OnceLock};
use windows_sys::Win32::{Foundation::SIZE, Graphics::Gdi::*};

// The brand palette of crates/app/src/brand.rs (measured from orkestri-artwork.png): the same values, without egui.
pub const GROUND: u32 = 0x130013;
pub const PLUM: u32 = 0x340121;
const SHELL: u32 = 0x18162c;
const RIM: u32 = 0x766cc4;
const CRIMSON: u32 = 0xc9024f;
const VIOLET: u32 = 0x8109ca;
const MAGENTA: u32 = 0xf83abd;
const PINK: u32 = 0xf753ef;
pub const LAVENDER: u32 = 0xc4bdea;
const PILL_END: u32 = 0xc8249e;
const WHITE: u32 = 0xffffff;
/// The pill pressed: its two ends darkened.
const PRESSED: (u32, u32) = (0xa8023f, 0xa61e84);

/// A window's logical size, the height of its mascot and the size of its title.
#[derive(Clone, Copy)]
pub struct View {
    pub w: f32,
    pub h: f32,
    art: f32,
    title: f32,
}
pub const SETUP: View = View { w: 540.0, h: 400.0, art: 104.0, title: 21.0 };
pub const UPDATE: View = View { w: 440.0, h: 236.0, art: 60.0, title: 17.0 };

/// What a screen shows, top to bottom; what it does not have is left out of the layout.
#[derive(Clone, Default)]
pub struct Screen {
    pub title: String,
    /// Lavender text under the title, wrapped.
    pub text: String,
    /// A folder, in a glass box (shortened in the middle when it is too long).
    pub path: Option<String>,
    /// A check box row.
    pub check: Option<String>,
    /// A link: its label and the address it opens.
    pub link: Option<(String, String)>,
    /// The bar, from 0 to 1, or below 0 while the length of the work is not known (a moving bar).
    pub progress: Option<f32>,
    /// What is being done, under the bar.
    pub step: String,
    /// (answer, label): the first is the neon pill; the last also answers Esc and the close box.
    pub buttons: Vec<(i32, String)>,
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Control {
    Check,
    Link,
    Button(usize),
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Rect {
    pub l: f32,
    pub t: f32,
    pub r: f32,
    pub b: f32,
}

impl Rect {
    fn new(l: f32, t: f32, w: f32, h: f32) -> Rect {
        Rect { l, t, r: l + w, b: t + h }
    }
    fn w(&self) -> f32 {
        self.r - self.l
    }
    fn h(&self) -> f32 {
        self.b - self.t
    }
    fn grow(&self, by: f32) -> Rect {
        Rect { l: self.l - by, t: self.t - by, r: self.r + by, b: self.b + by }
    }
    pub fn holds(&self, x: f32, y: f32) -> bool {
        x >= self.l && x < self.r && y >= self.t && y < self.b
    }
}

/// Where everything of a screen goes, in logical units, at the scale it was measured for.
pub struct Layout {
    art: Rect,
    title: Vec<(String, f32)>,
    text: Vec<(String, f32)>,
    path: Option<(Rect, String)>,
    bar: Option<Rect>,
    /// What answers the pointer and the keyboard, in focus order.
    pub controls: Vec<(Rect, Control)>,
}

/// What changes without a new screen: the pointer, the keyboard focus (shown only once Tab is used), the box, the bar.
#[derive(Default)]
pub struct State {
    pub hover: Option<usize>,
    pub pressed: Option<usize>,
    pub focus: Option<usize>,
    pub checked: bool,
    /// The bar as shown, easing towards the screen's progress.
    pub shown: f32,
    /// Where the moving bar is, in turns.
    pub phase: f32,
}

const MARGIN: f32 = 48.0;
const BODY: f32 = 13.5;
const LINE: f32 = 19.5;
const SMALL: f32 = 12.5;
const BUTTON: f32 = 13.0;
const BUTTON_H: f32 = 36.0;
const BOTTOM: f32 = 26.0;
const BAR_H: f32 = 6.0;

// ---- text: Geist 400 and 600 through GDI ----

/// Geist at `px` pixels, loaded once into this process only (AddFontMemResourceEx), each size made once.
fn font(px: i32, bold: bool) -> HFONT {
    static LOADED: OnceLock<()> = OnceLock::new();
    static MADE: Mutex<Vec<(i32, bool, usize)>> = Mutex::new(Vec::new());
    LOADED.get_or_init(|| {
        for data in [&include_bytes!("../../app/assets/geist-400.ttf")[..], include_bytes!("../../app/assets/geist-600.ttf")] {
            let mut count = 0;
            unsafe { AddFontMemResourceEx(data.as_ptr() as _, data.len() as u32, std::ptr::null(), &mut count) };
        }
    });
    let mut made = MADE.lock().unwrap();
    if let Some(f) = made.iter().find(|f| f.0 == px && f.1 == bold) {
        return f.2 as HFONT;
    }
    let face: Vec<u16> = "Geist".encode_utf16().chain([0]).collect();
    let quality = ANTIALIASED_QUALITY as u32; // grey, as the app's text
    let font = unsafe { CreateFontW(-px, 0, 0, 0, if bold { 600 } else { 400 }, 0, 0, 0, DEFAULT_CHARSET as u32, OUT_TT_ONLY_PRECIS as u32, 0, quality, 0, face.as_ptr()) };
    made.push((px, bold, font as usize));
    font
}

fn px_of(size: f32, scale: f32) -> i32 {
    (size * scale).round() as i32
}

/// `s` in Geist at `px`: the room it takes, how much GDI covers each pixel of it (0 to 255, rows of `w`) and the
/// pixels left of the pen it may start at (`pad`).
fn glyphs(s: &str, px: i32, bold: bool, draw: bool) -> (usize, usize, Vec<u8>, i32) {
    let text: Vec<u16> = s.encode_utf16().collect();
    let pad = px / 4 + 1;
    unsafe {
        let dc = CreateCompatibleDC(std::ptr::null_mut());
        let old_font = SelectObject(dc, font(px, bold));
        let mut size = SIZE { cx: 0, cy: 0 };
        GetTextExtentPoint32W(dc, text.as_ptr(), text.len() as i32, &mut size);
        let (w, h) = ((size.cx + 2 * pad).max(1) as usize, size.cy.max(1) as usize);
        let mut cover = Vec::new();
        if draw {
            let mut info: BITMAPINFO = std::mem::zeroed();
            info.bmiHeader = BITMAPINFOHEADER { biSize: size_of::<BITMAPINFOHEADER>() as u32, biWidth: w as i32, biHeight: -(h as i32), biPlanes: 1, biBitCount: 32, biCompression: BI_RGB, ..std::mem::zeroed() };
            let mut bits = std::ptr::null_mut();
            let dib = CreateDIBSection(dc, &info, DIB_RGB_COLORS, &mut bits, std::ptr::null_mut(), 0);
            if !bits.is_null() {
                std::ptr::write_bytes(bits as *mut u32, 0, w * h);
                let old = SelectObject(dc, dib);
                SetTextColor(dc, 0xffffff);
                SetBkMode(dc, TRANSPARENT as i32);
                TextOutW(dc, pad, 0, text.as_ptr(), text.len() as i32);
                GdiFlush();
                cover = std::slice::from_raw_parts(bits as *const u32, w * h).iter().map(|p| (p >> 8) as u8).collect();
                SelectObject(dc, old);
            }
            DeleteObject(dib);
        }
        SelectObject(dc, old_font);
        DeleteDC(dc);
        (w - 2 * pad as usize, h, cover, pad)
    }
}

/// How wide `s` is at `size`, in logical units, as drawn at `scale`.
pub fn width(s: &str, size: f32, bold: bool, scale: f32) -> f32 {
    glyphs(s, px_of(size, scale), bold, false).0 as f32 / scale
}

/// `text` cut at the end to fit `max`, with "…".
fn cut_end(text: &str, size: f32, bold: bool, max: f32, scale: f32) -> String {
    let mut chars: Vec<char> = text.chars().collect();
    loop {
        let s: String = chars.iter().chain(['…'].iter()).collect();
        if chars.is_empty() || width(&s, size, bold, scale) <= max {
            return s;
        }
        chars.pop();
    }
}

/// `text` in lines no wider than `max`: at each '\n', at spaces, and inside a word too long for a line. Past `most`
/// lines, the last one kept ends in "…".
pub fn wrap(text: &str, size: f32, bold: bool, max: f32, most: usize, scale: f32) -> Vec<String> {
    let fits = |s: &str| width(s, size, bold, scale) <= max;
    let mut lines = Vec::new();
    for para in text.split('\n') {
        let mut line = String::new();
        for word in para.split(' ') {
            let mut word = word.to_string();
            loop {
                let joined = if line.is_empty() { word.clone() } else { format!("{line} {word}") };
                if fits(&joined) {
                    line = joined;
                    break;
                }
                if !line.is_empty() {
                    lines.push(std::mem::take(&mut line));
                    continue;
                }
                let ends: Vec<usize> = word.char_indices().skip(1).map(|(i, _)| i).chain([word.len()]).collect();
                let cut = ends.iter().copied().take_while(|&i| fits(&word[..i])).last().unwrap_or(ends[0]);
                lines.push(word[..cut].to_string());
                word = word[cut..].to_string();
                if word.is_empty() {
                    break;
                }
            }
        }
        lines.push(line);
    }
    if lines.len() > most {
        lines.truncate(most.max(1));
        let last = lines.pop().unwrap();
        lines.push(cut_end(&last, size, bold, max, scale));
    }
    lines
}

/// `text` shortened in the middle with "…" to fit `max` (a folder keeps its drive and its last names).
pub fn middle(text: &str, size: f32, bold: bool, max: f32, scale: f32) -> String {
    let chars: Vec<char> = text.chars().collect();
    let (mut head, mut tail) = (chars.len() / 2, chars.len() - chars.len() / 2);
    let mut s = text.to_string();
    while width(&s, size, bold, scale) > max && head + tail > 0 {
        if head > tail { head -= 1 } else { tail -= 1 }
        s = chars[..head].iter().chain(['…'].iter()).chain(&chars[chars.len() - tail..]).collect();
    }
    s
}

// ---- pixels ----

/// The window's pixels as GDI takes them (0x00RRGGBB, top row first), at `scale`.
pub struct Canvas {
    pub w: usize,
    pub h: usize,
    pub px: Vec<u32>,
    scale: f32,
}

fn mix(px: &mut u32, c: u32, a: f32) {
    if a <= 0.0 {
        return;
    }
    let a = a.min(1.0);
    let channel = |shift: u32| {
        let (d, s) = ((*px >> shift & 0xff) as f32, (c >> shift & 0xff) as f32);
        ((d + (s - d) * a).round() as u32) << shift
    };
    *px = channel(16) | channel(8) | channel(0);
}

fn lerp(a: u32, b: u32, t: f32) -> u32 {
    let mut c = a;
    mix(&mut c, b, t.clamp(0.0, 1.0));
    c
}

/// How far (logical) a point is outside the rounded rectangle `r` (below 0 inside).
fn distance(x: f32, y: f32, r: Rect, radius: f32) -> f32 {
    let (qx, qy) = ((x - (r.l + r.r) / 2.0).abs() - (r.w() / 2.0 - radius), (y - (r.t + r.b) / 2.0).abs() - (r.h() / 2.0 - radius));
    qx.max(0.0).hypot(qy.max(0.0)) + qx.max(qy).min(0.0) - radius
}

/// How far (logical) a point is from the segment a-b.
fn to_segment(x: f32, y: f32, a: (f32, f32), b: (f32, f32)) -> f32 {
    let (dx, dy) = (b.0 - a.0, b.1 - a.1);
    let t = (((x - a.0) * dx + (y - a.1) * dy) / (dx * dx + dy * dy)).clamp(0.0, 1.0);
    (x - a.0 - t * dx).hypot(y - a.1 - t * dy)
}

/// A glow's strength at `d` of its radius (onboarding.rs falloff): a gaussian brought to nothing at the edge.
fn falloff(d: f32) -> f32 {
    if d >= 1.0 { 0.0 } else { (-4.5 * d * d).exp() * (1.0 - d * d) }
}

impl Canvas {
    /// Paints over the pixels of `area` (logical): `paint` answers the colour and its strength at each pixel's centre.
    fn each(&mut self, area: Rect, paint: impl Fn(f32, f32) -> (u32, f32)) {
        let s = self.scale;
        let (x0, x1) = ((area.l * s).floor().max(0.0) as usize, ((area.r * s).ceil().max(0.0) as usize).min(self.w));
        let (y0, y1) = ((area.t * s).floor().max(0.0) as usize, ((area.b * s).ceil().max(0.0) as usize).min(self.h));
        for y in y0..y1 {
            for x in x0..x1 {
                let (c, a) = paint((x as f32 + 0.5) / s, (y as f32 + 0.5) / s);
                mix(&mut self.px[y * self.w + x], c, a);
            }
        }
    }

    /// The rounded rectangle `r` filled with `colour` (by logical x), or only its rim `line` wide.
    fn shape(&mut self, r: Rect, radius: f32, line: f32, alpha: f32, colour: impl Fn(f32) -> u32) {
        let (radius, edge) = (radius.min(r.w() / 2.0).min(r.h() / 2.0), 1.0 / self.scale);
        let cover = |d: f32| (0.5 - d / edge).clamp(0.0, 1.0);
        self.each(r.grow(edge), |x, y| {
            let d = distance(x, y, r, radius);
            let inside = if line > 0.0 { cover(d) * cover(-d - line) } else { cover(d) };
            (colour(x), alpha * inside)
        });
    }

    fn fill(&mut self, r: Rect, radius: f32, c: u32, alpha: f32) {
        self.shape(r, radius, 0.0, alpha, |_| c)
    }

    /// A horizontal gradient from `a` at the left of `span` to `b` at its right, in `r`.
    fn gradient(&mut self, r: Rect, radius: f32, span: Rect, (a, b): (u32, u32)) {
        self.shape(r, radius, 0.0, 1.0, |x| lerp(a, b, (x - span.l) / span.w()))
    }

    /// A soft light of `c` around the rounded rectangle `r`, fading over `blur` (a neon glow).
    fn halo(&mut self, r: Rect, radius: f32, blur: f32, c: u32, alpha: f32) {
        self.each(r.grow(2.0 * blur), |x, y| (c, alpha * (-2.0 * (distance(x, y, r, radius).max(0.0) / blur).powi(2)).exp()))
    }

    fn text(&mut self, s: &str, x: f32, top: f32, size: f32, bold: bool, c: u32, alpha: f32) {
        let (_, h, cover, pad) = glyphs(s, px_of(size, self.scale), bold, true);
        let w = cover.len() / h.max(1);
        let x0 = (x * self.scale).round() as i64 - pad as i64;
        let y0 = (top * self.scale + (size * 1.3 * self.scale - h as f32) / 2.0).round() as i64;
        for (i, &k) in cover.iter().enumerate().filter(|p| *p.1 > 0) {
            let (x, y) = (x0 + (i % w) as i64, y0 + (i / w) as i64);
            if (0..self.w as i64).contains(&x) && (0..self.h as i64).contains(&y) {
                mix(&mut self.px[y as usize * self.w + x as usize], c, alpha * k as f32 / 255.0);
            }
        }
    }

    fn centred(&mut self, s: &str, centre: f32, top: f32, size: f32, bold: bool, c: u32) {
        let w = width(s, size, bold, self.scale);
        self.text(s, centre - w / 2.0, top, size, bold, c, 1.0)
    }

    /// The mascot in `r`, from the copy build.rs made small: each pixel the average of the source under it (at least a
    /// source pixel wide, so a bigger one blends its neighbours), laid over what is there.
    fn art(&mut self, r: Rect) {
        static RAW: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/art.rgba"));
        let size = |i: usize| u32::from_le_bytes(RAW[i..i + 4].try_into().unwrap()) as usize;
        let (sw, sh, src) = (size(0), size(4), &RAW[8..]);
        let (x0, y0) = ((r.l * self.scale).round() as usize, (r.t * self.scale).round() as usize);
        let (w, h) = ((r.w() * self.scale).round() as usize, (r.h() * self.scale).round() as usize);
        let taps = |i: usize, n: usize, m: usize| -> Vec<(usize, f32)> {
            let ratio = m as f32 / n as f32;
            let (lo, hi) = ((i as f32 + 0.5) * ratio - ratio.max(1.0) / 2.0, (i as f32 + 0.5) * ratio + ratio.max(1.0) / 2.0);
            let taps: Vec<(usize, f32)> = (lo.floor().max(0.0) as usize..(hi.ceil() as usize).min(m)).map(|j| (j, hi.min(j as f32 + 1.0) - lo.max(j as f32))).filter(|t| t.1 > 0.0).collect();
            let sum: f32 = taps.iter().map(|t| t.1).sum();
            taps.into_iter().map(|(j, k)| (j, k / sum)).collect()
        };
        let columns: Vec<Vec<(usize, f32)>> = (0..w).map(|x| taps(x, w, sw)).collect();
        for y in 0..h.min(self.h.saturating_sub(y0)) {
            let rows = taps(y, h, sh);
            for x in 0..w.min(self.w.saturating_sub(x0)) {
                let mut p = [0f32; 4];
                for &(sy, ky) in &rows {
                    for &(sx, kx) in &columns[x] {
                        let at = (sy * sw + sx) * 4;
                        for (c, v) in p.iter_mut().zip(&src[at..at + 4]) {
                            *c += *v as f32 * ky * kx;
                        }
                    }
                }
                // Premultiplied over: the source plus what shows through it.
                let px = &mut self.px[(y0 + y) * self.w + x0 + x];
                let keep = 1.0 - p[3] / 255.0;
                let channel = |shift: u32, v: f32| (((*px >> shift & 0xff) as f32 * keep + v).round().min(255.0) as u32) << shift;
                *px = channel(16, p[0]) | channel(8, p[1]) | channel(0, p[2]);
            }
        }
    }
}

/// The glows (centre, radius, colour, strength), as on the introduction's first slide: pink behind the mascot, crimson
/// low on the left, violet high on the right.
fn glows(view: View, art: Rect) -> [((f32, f32), f32, u32, f32); 3] {
    let mascot = ((art.l + art.r) / 2.0, (art.t + art.b) / 2.0);
    [(mascot, 0.30 * view.w, PINK, 0.42), ((0.04 * view.w, 1.06 * view.h), 0.62 * view.w, CRIMSON, 0.40), ((0.97 * view.w, -0.06 * view.h), 0.56 * view.w, VIOLET, 0.40)]
}

/// The ground at (x, y), logical: GROUND under the glows.
fn ground(glows: &[((f32, f32), f32, u32, f32); 3], x: f32, y: f32) -> u32 {
    glows.iter().fold(GROUND, |c, ((cx, cy), r, colour, strength)| lerp(c, *colour, strength * falloff((x - cx).hypot(y - cy) / r)))
}

// ---- layout and drawing ----

pub fn layout(view: View, s: &Screen, scale: f32) -> Layout {
    let width = |text: &str, size, bold| width(text, size, bold, scale);
    let content = view.w - 2.0 * MARGIN;
    let title_line = view.title * 1.3;
    let title = wrap(&s.title, view.title, true, content, 2, scale);
    let mut block = view.art + 16.0 + title.len() as f32 * title_line;
    block += if s.path.is_some() { 16.0 + 34.0 } else { 0.0 };
    block += if s.check.is_some() { 18.0 + 20.0 } else { 0.0 };
    block += if s.link.is_some() { 10.0 + LINE } else { 0.0 };
    block += if s.progress.is_some() { 22.0 + BAR_H + 8.0 + SMALL * 1.3 } else { 0.0 };
    let foot = if s.buttons.is_empty() { 0.0 } else { BOTTOM + BUTTON_H + 14.0 };
    // The text gets the lines left between the rest and the buttons (a long error message ends in "…").
    let room = ((view.h - foot - 32.0 - block - 8.0) / LINE).floor().clamp(1.0, 6.0) as usize;
    let text = if s.text.is_empty() { vec![] } else { wrap(&s.text, BODY, false, content, room, scale) };
    block += if text.is_empty() { 0.0 } else { 8.0 + text.len() as f32 * LINE };
    let mut y = ((view.h - foot - block) / 2.0).max(16.0);
    let centre = view.w / 2.0;

    let art_w = view.art * 1278.0 / 1230.0; // orkestri-artwork.png's shape
    let art = Rect::new(centre - art_w / 2.0, y, art_w, view.art);
    y += view.art + 16.0;
    let title = title.into_iter().enumerate().map(|(i, l)| (l, y + i as f32 * title_line)).collect::<Vec<_>>();
    y += title.len() as f32 * title_line;
    if !text.is_empty() {
        y += 8.0;
    }
    let text = text.into_iter().enumerate().map(|(i, l)| (l, y + i as f32 * LINE)).collect::<Vec<_>>();
    y += text.len() as f32 * LINE;
    let mut controls = Vec::new();
    let path = s.path.as_ref().map(|p| {
        y += 16.0;
        let r = Rect::new(MARGIN, y, content, 34.0);
        y += 34.0;
        (r, middle(p, SMALL, false, content - 28.0, scale))
    });
    if let Some(label) = &s.check {
        y += 18.0;
        let w = 18.0 + 10.0 + width(label, BUTTON, false);
        controls.push((Rect::new(centre - w / 2.0, y, w, 20.0), Control::Check));
        y += 20.0;
    }
    if let Some((label, _)) = &s.link {
        y += 10.0;
        let w = width(label, BUTTON, false);
        controls.push((Rect::new(centre - w / 2.0, y, w, LINE), Control::Link));
        y += LINE;
    }
    let bar = s.progress.map(|_| {
        let w = content.min(380.0);
        Rect::new(centre - w / 2.0, y + 22.0, w, BAR_H)
    });
    let widths: Vec<f32> = s.buttons.iter().map(|(_, label)| (width(label, BUTTON, true) + 56.0).max(124.0)).collect();
    let mut x = centre - (widths.iter().sum::<f32>() + 12.0 * widths.len().saturating_sub(1) as f32) / 2.0;
    for (i, w) in widths.iter().enumerate() {
        controls.push((Rect::new(x, view.h - BOTTOM - BUTTON_H, *w, BUTTON_H), Control::Button(i)));
        x += w + 12.0;
    }
    Layout { art, title, text, path, bar, controls }
}

/// What does not move: the ground and its glows, the dots, the mascot, the title, the text and the folder.
pub fn base(view: View, l: &Layout, scale: f32) -> Canvas {
    let (w, h) = ((view.w * scale).round() as usize, (view.h * scale).round() as usize);
    let glows = glows(view, l.art);
    let px = (0..w * h).map(|i| ground(&glows, ((i % w) as f32 + 0.5) / scale, ((i / w) as f32 + 0.5) / scale)).collect();
    let mut c = Canvas { w, h, px, scale };
    // The introduction's dots, 18 apart, faded out from 30% to 85% of the height.
    let mut y = 9.0;
    while y < view.h {
        let mask = 1.0 - ((y / view.h - 0.3) / 0.55).clamp(0.0, 1.0);
        let mut x = 9.0;
        while x < view.w && mask > 0.0 {
            c.fill(Rect::new(x - 1.3, y - 1.3, 2.6, 2.6), 1.3, LAVENDER, 0.08 * mask);
            x += 18.0;
        }
        y += 18.0;
    }
    c.art(l.art);
    for (line, top) in &l.title {
        c.centred(line, view.w / 2.0, *top, view.title, true, WHITE);
    }
    for (line, top) in &l.text {
        c.centred(line, view.w / 2.0, *top, BODY, false, LAVENDER);
    }
    if let Some((r, path)) = &l.path {
        // Dark glass with a neon rim, as the introduction's scenes.
        c.fill(*r, 8.0, SHELL, 0.72);
        c.shape(*r, 8.0, 1.0, 0.9, |_| RIM);
        c.text(path, r.l + 14.0, r.t + (r.h() - SMALL * 1.3) / 2.0, SMALL, false, WHITE, 1.0);
    }
    c
}

/// The moving bar: the part of the track it covers at `phase`.
pub fn moving(phase: f32) -> (f32, f32) {
    let start = phase.rem_euclid(1.0) * 1.35 - 0.35;
    (start.max(0.0), (start + 0.35).min(1.0))
}

/// The bar as shown after one more frame: towards `target` (it never overshoots), at once when it went back.
pub fn ease(shown: f32, target: f32) -> f32 {
    if target <= shown || target - shown < 0.002 { target } else { shown + (target - shown) * 0.22 }
}

/// A frame: the screen's `base` with the bar, the step and the controls in their state.
pub fn frame(base: &Canvas, s: &Screen, l: &Layout, st: &State) -> Canvas {
    let mut c = Canvas { px: base.px.clone(), ..*base };
    if let (Some(bar), Some(p)) = (l.bar, s.progress) {
        c.fill(bar, BAR_H / 2.0, RIM, 0.25);
        let (from, to) = if p < 0.0 { moving(st.phase) } else { (0.0, st.shown.clamp(0.0, 1.0)) };
        if (to - from) * bar.w() * c.scale > 0.5 {
            let lit = Rect::new(bar.l + from * bar.w(), bar.t, (to - from) * bar.w(), BAR_H);
            c.halo(lit, BAR_H / 2.0, 6.0, MAGENTA, 0.35);
            c.gradient(lit, BAR_H / 2.0, bar, (CRIMSON, MAGENTA));
        }
        let top = bar.b + 8.0;
        c.text(&s.step, bar.l, top, SMALL, false, LAVENDER, 1.0);
        if p >= 0.0 {
            let percent = format!("{}%", (st.shown.clamp(0.0, 1.0) * 100.0).round());
            let w = width(&percent, SMALL, false, c.scale);
            c.text(&percent, bar.r - w, top, SMALL, false, WHITE, 0.9);
        }
    }
    for (i, &(r, control)) in l.controls.iter().enumerate() {
        let (hover, pressed) = (st.hover == Some(i), st.pressed == Some(i));
        let label_top = r.t + (r.h() - BUTTON * 1.3) / 2.0;
        let radius = match control {
            Control::Button(0) => {
                // The neon pill: crimson to magenta, white text, glowing more under the pointer.
                c.halo(r, r.h() / 2.0, 12.0, MAGENTA, if hover { 0.5 } else { 0.3 });
                c.gradient(r, r.h() / 2.0, r, if pressed { PRESSED } else { (CRIMSON, PILL_END) });
                c.centred(&s.buttons[0].1, (r.l + r.r) / 2.0, label_top, BUTTON, true, WHITE);
                r.h() / 2.0
            }
            Control::Button(b) => {
                // The other buttons: dark glass with a rim, lit under the pointer.
                c.fill(r, r.h() / 2.0, SHELL, if pressed { 0.95 } else if hover { 0.85 } else { 0.6 });
                c.shape(r, r.h() / 2.0, 1.0, if hover { 0.9 } else { 0.7 }, |_| if hover { LAVENDER } else { RIM });
                c.centred(&s.buttons[b].1, (r.l + r.r) / 2.0, label_top, BUTTON, true, if hover { WHITE } else { LAVENDER });
                r.h() / 2.0
            }
            Control::Check => {
                let box_ = Rect::new(r.l, r.t + 1.0, 18.0, 18.0);
                if st.checked {
                    c.halo(box_, 5.0, 6.0, MAGENTA, 0.3);
                    c.gradient(box_, 5.0, box_, (CRIMSON, PILL_END));
                    let (a, m, e) = ((box_.l + 4.5, box_.t + 9.5), (box_.l + 7.8, box_.t + 12.8), (box_.l + 13.5, box_.t + 5.8));
                    let edge = 1.0 / c.scale;
                    c.each(box_, |x, y| (WHITE, (0.5 - (to_segment(x, y, a, m).min(to_segment(x, y, m, e)) - 1.0) / edge).clamp(0.0, 1.0)));
                } else {
                    c.fill(box_, 5.0, SHELL, 0.8);
                    c.shape(box_, 5.0, 1.0, 1.0, |_| if hover { LAVENDER } else { RIM });
                }
                c.text(s.check.as_deref().unwrap_or_default(), r.l + 28.0, label_top, BUTTON, false, WHITE, 1.0);
                5.0
            }
            Control::Link => {
                let colour = if hover { PINK } else { MAGENTA };
                c.text(s.link.as_ref().map_or("", |l| l.0.as_str()), r.l, label_top, BUTTON, false, colour, 1.0);
                let under = ((label_top + BUTTON * 1.15) * c.scale).round() / c.scale;
                c.fill(Rect::new(r.l, under, r.w(), c.scale.round() / c.scale), 0.0, colour, 0.7); // whole pixels
                4.0
            }
        };
        if st.focus == Some(i) {
            c.shape(r.grow(4.0), radius + 4.0, 1.5, 0.9, |_| WHITE);
        }
    }
    c
}

#[cfg(test)]
mod tests {
    use super::*;

    fn luminance(c: u32) -> f32 {
        let lin = |v: u32| {
            let v = (v & 0xff) as f32 / 255.0;
            if v <= 0.04045 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) }
        };
        0.2126 * lin(c >> 16) + 0.7152 * lin(c >> 8) + 0.0722 * lin(c)
    }

    fn contrast(a: u32, b: u32) -> f32 {
        let (la, lb) = (luminance(a), luminance(b));
        (la.max(lb) + 0.05) / (la.min(lb) + 0.05)
    }

    fn screens() -> Vec<(View, Screen)> {
        let buttons = vec![(1, "Instalar".to_string()), (3, "Alterar pasta…".to_string()), (2, "Cancelar".to_string())];
        let long = "Os portais precisam do Microsoft Edge WebView2 Runtime, que não está neste computador.".to_string();
        vec![
            (SETUP, Screen { title: "Instalar o Orkestri 0.1.11".into(), text: long.clone(), path: Some(r"C:\Users\someone\AppData\Local\Programs\Orkestri\orkestri-next".into()), buttons: buttons.clone(), ..Default::default() }),
            (SETUP, Screen { title: "Desinstalar o Orkestri?".into(), text: long.repeat(3), check: Some("Apagar também os meus dados".into()), link: Some(("Baixar".into(), "https://x".into())), buttons, ..Default::default() }),
            (SETUP, Screen { title: "Instalando o Orkestri 0.1.11".into(), progress: Some(0.4), step: "Copiando os arquivos…".into(), ..Default::default() }),
            (UPDATE, Screen { title: "Atualizando o Orkestri".into(), progress: Some(-1.0), step: "Instalando a versão 0.1.12…".into(), ..Default::default() }),
        ]
    }

    #[test]
    fn every_screen_fits_its_window_and_nothing_overlaps() {
        for scale in [1.0, 1.5, 2.0] {
            for (view, s) in screens() {
                let l = layout(view, &s, scale);
                let inside = |r: Rect| r.l >= 0.0 && r.t >= 0.0 && r.r <= view.w && r.b <= view.h;
                assert!(inside(l.art) && l.controls.iter().all(|(r, _)| inside(*r)), "{}", s.title);
                // Top to bottom: each part starts under the one before.
                let mut tops = vec![l.art.b];
                tops.extend(l.title.iter().chain(&l.text).map(|(_, top)| *top));
                tops.extend(l.path.as_ref().map(|p| p.0.t));
                tops.extend(l.controls.iter().map(|(r, _)| r.t));
                tops.extend(l.bar.map(|b| b.t));
                assert!(tops.windows(2).all(|w| w[0] <= w[1] + 0.01), "{}: {tops:?}", s.title);
                // Nothing runs into the buttons, however long the text.
                let flow = l.controls.iter().filter(|(_, c)| !matches!(c, Control::Button(_))).map(|(r, _)| r.b)
                    .chain(l.text.last().map(|(_, top)| top + LINE)).fold(0.0, f32::max);
                assert!(l.controls.iter().all(|(r, c)| !matches!(c, Control::Button(_)) || r.t >= flow + 8.0), "{}", s.title);
                let content = view.w - 2.0 * MARGIN;
                assert!(l.title.iter().all(|(line, _)| width(line, view.title, true, scale) <= content));
                assert!(l.text.iter().all(|(line, _)| width(line, BODY, false, scale) <= content));
                if let Some(bar) = l.bar {
                    assert!(bar.b + 8.0 + SMALL * 1.3 <= view.h, "{}", s.title);
                }
            }
        }
    }

    #[test]
    fn the_text_reads_over_the_glows() {
        // Lavender at 4.5:1 or better and white at 7:1 wherever a line of text can stand, on both windows.
        for (view, s) in screens() {
            let l = layout(view, &s, 1.0);
            let glows = glows(view, l.art);
            let mut y = l.art.b + 8.0;
            while y < view.h - 8.0 {
                let mut x = MARGIN;
                while x <= view.w - MARGIN {
                    let under = ground(&glows, x, y);
                    assert!(contrast(LAVENDER, under) >= 4.5, "{} at {x} {y}: {under:06x}", s.title);
                    assert!(contrast(WHITE, under) >= 7.0, "{} at {x} {y}", s.title);
                    x += 8.0;
                }
                y += 6.0;
            }
        }
        for c in [CRIMSON, PILL_END, PRESSED.0, PRESSED.1] {
            assert!(contrast(WHITE, c) >= 4.5, "pill {c:06x}");
        }
    }

    #[test]
    fn geist_is_measured_at_the_scale_it_is_drawn_and_its_600_is_heavier() {
        let (one, two) = (width("Instalar o Orkestri", BODY, false, 1.0), width("Instalar o Orkestri", BODY, false, 2.0));
        assert!(one > 90.0 && (one - two).abs() < 3.0, "{one} {two}");
        let ink = |bold| glyphs("Orkestri", 26, bold, true).2.iter().map(|&k| k as u32).sum::<u32>();
        assert!(ink(true) as f32 > ink(false) as f32 * 1.15, "{} {}", ink(true), ink(false));
    }

    #[test]
    fn wrap_breaks_at_spaces_cuts_long_words_and_ends_in_an_ellipsis() {
        let text = "Remove o app, os atalhos e a entrada em Aplicativos instalados.";
        let lines = wrap(text, BODY, false, 200.0, 9, 1.0);
        assert!(lines.len() > 1 && lines.iter().all(|l| width(l, BODY, false, 1.0) <= 200.0), "{lines:?}");
        assert_eq!(lines.join(" "), text);
        let word = "C:\\".to_string() + &"pasta\\".repeat(30);
        let cut = wrap(&word, BODY, false, 150.0, 99, 1.5);
        assert!(cut.len() > 1 && cut.iter().all(|l| width(l, BODY, false, 1.5) <= 150.0), "{cut:?}");
        assert_eq!(cut.concat(), word);
        let few = wrap(&text.repeat(4), BODY, false, 200.0, 2, 1.0);
        assert_eq!(few.len(), 2);
        assert!(few[1].ends_with('…') && width(&few[1], BODY, false, 1.0) <= 200.0);
        assert_eq!(wrap("um\ndois", BODY, false, 400.0, 9, 1.0), ["um", "dois"]);
        assert_eq!(wrap("", BODY, false, 400.0, 9, 1.0), [""]);
    }

    #[test]
    fn a_long_folder_keeps_its_ends() {
        let path = r"C:\Users\someone-with-a-long-name\AppData\Local\Programs\Orkestri\orkestri-next";
        assert_eq!(middle(path, SMALL, false, 900.0, 1.0), path);
        let short = middle(path, SMALL, false, 260.0, 1.25);
        assert!(width(&short, SMALL, false, 1.25) <= 260.0 && short.starts_with(r"C:\") && short.ends_with("next") && short.contains('…'), "{short}");
    }

    #[test]
    fn the_bar_moves_inside_its_track_and_eases_to_its_value() {
        for i in 0..200 {
            let (from, to) = moving(i as f32 * 0.013);
            assert!((0.0..=1.0).contains(&from) && from <= to && to <= 1.0);
        }
        let mut shown = 0.0;
        let mut frames = 0;
        while shown < 0.9 {
            let next = ease(shown, 0.9);
            assert!(next > shown && next <= 0.9);
            shown = next;
            frames += 1;
        }
        assert!(frames < 40, "{frames} frames to fill");
        assert_eq!(ease(0.9, 0.1), 0.1, "a new bar starts where it says");
    }

    #[test]
    fn a_shape_is_solid_inside_soft_on_its_edge_and_untouched_outside() {
        let mut c = Canvas { w: 40, h: 40, px: vec![0; 1600], scale: 2.0 };
        c.fill(Rect::new(5.0, 5.0, 10.0, 10.0), 5.0, WHITE, 1.0);
        assert_eq!(c.px[20 * 40 + 20], WHITE, "the centre");
        assert_eq!(c.px[2 * 40 + 2], 0, "outside");
        let edge = c.px[20 * 40 + 10] & 0xff; // x 5.25 logical: on the rim of the circle
        assert!(edge > 0 && edge < 255, "{edge}");
    }

    #[test]
    fn a_frame_is_drawn_at_the_window_scale() {
        for scale in [1.0, 1.5, 2.0] {
            for (view, s) in screens() {
                let l = layout(view, &s, scale);
                let c = frame(&base(view, &l, scale), &s, &l, &State { focus: Some(0), checked: true, shown: 0.4, ..Default::default() });
                assert_eq!((c.w, c.h), ((view.w * scale).round() as usize, (view.h * scale).round() as usize));
                // The mascot is there: its neon is in its box.
                let (x0, y0, w, h) = ((l.art.l * scale) as usize, (l.art.t * scale) as usize, (l.art.w() * scale) as usize, (l.art.h() * scale) as usize);
                let lit = (0..w * h).filter(|i| c.px[(y0 + i / w) * c.w + x0 + i % w] >> 16 > 200).count();
                assert!(lit > w * h / 50, "{scale} {}: {lit}", s.title);
            }
        }
    }
}
