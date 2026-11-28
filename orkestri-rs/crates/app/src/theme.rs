// The colours of ui/styles/tokens.css, dark and light. Change a value there and here.
use eframe::egui::{self, Color32, Galley, Shape, epaint::{self, ColorMode}};
use std::{collections::HashMap, sync::Arc};

const fn hex(v: u32) -> Color32 {
    Color32::from_rgba_unmultiplied_const((v >> 24) as u8, (v >> 16) as u8, (v >> 8) as u8, v as u8)
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Theme {
    pub dark: bool,
    pub background: Color32,
    pub canvas_bg: Color32,
    pub grid_line: Color32,
    pub bg: Color32,
    pub bg_elevated: Color32,
    pub bg_hover: Color32,
    pub bg_active: Color32,
    pub fg: Color32,
    pub fg_muted: Color32,
    pub fg_subtle: Color32,
    pub border: Color32,
    pub border_strong: Color32,
    pub accent: Color32,
    pub accent_soft: Color32,
    /// Own (owner request 2026-11-20, BUGS #123): text in the accent on paper (a sheet's actions, links), for a theme
    /// whose accent is too deep to read as text on its paper; None follows `accent` (`accent_text()`).
    pub accent_text: Option<Color32>,
    pub destructive: Color32,
    pub warning: Color32,
    pub success: Color32,
    pub sidebar_bg: Color32,
    pub sidebar_fg: Color32,
    pub sidebar_hover: Color32,
    pub sidebar_active: Color32,
    pub sidebar_border: Color32,
    pub rope: Color32,
    /// Own (owner request 2026-11-20, BUGS #107): a link while a message goes through it; None follows `accent`
    /// (`link_active()`).
    pub link_active: Option<Color32>,
    pub terminal_paper: Color32,
    /// Own (owner request 2026-11-20, BUGS #123): the thin rim around every card on the canvas (`--shadow-node`'s ring).
    pub card_rim: Color32,
    pub note_paper: Color32,
    pub note_ink: Color32,
    pub glass_rgb: [u8; 3],
    pub glass_highlight: Color32,
    pub icon: Color32,
    pub icon_soft: Color32,
    pub icon_softer: Color32,
    /// The solid window when there is no material behind it (desktop/window-material.cjs PAPER).
    pub paper: Color32,
}

pub const DARK: Theme = Theme {
    dark: true,
    background: hex(0x1a1a1cff),
    canvas_bg: hex(0x1e1e1eff),
    grid_line: hex(0x303030ff),
    bg: hex(0x2c2c2eff),
    bg_elevated: hex(0x3a3a3cff),
    bg_hover: hex(0xffffff0f),
    bg_active: hex(0xffffff1a),
    fg: hex(0xf5f5f7ff),
    fg_muted: hex(0xebebf599),
    fg_subtle: hex(0xebebf54d),
    border: hex(0x54545880),
    border_strong: hex(0xffffff24),
    accent: hex(0x0a84ffff),
    accent_soft: hex(0x0a84ff33),
    accent_text: None,
    destructive: hex(0xff453aff),
    warning: hex(0xff9f0aff),
    success: hex(0x30d158ff),
    sidebar_bg: hex(0x2c2c2e8c),
    sidebar_fg: hex(0xf5f5f7ff),
    sidebar_hover: hex(0xffffff0f),
    sidebar_active: hex(0xffffff1c),
    sidebar_border: hex(0xffffff1a),
    rope: hex(0xffffff54),
    link_active: None,
    terminal_paper: hex(0x1a1a1eff),
    card_rim: hex(0xffffff14),
    note_paper: hex(0xfff9c4ff),
    note_ink: hex(0x5d4037ff),
    glass_rgb: [44, 44, 46],
    glass_highlight: hex(0xffffff24),
    icon: hex(0xf5f5f7d9),
    icon_soft: hex(0xf5f5f7cc),
    icon_softer: hex(0xf5f5f7b3),
    paper: hex(0x1a1a1cff),
};

pub const LIGHT: Theme = Theme {
    dark: false,
    background: hex(0xf6f6f6ff),
    canvas_bg: hex(0xffffffff),
    grid_line: hex(0x00000014),
    bg: hex(0xffffffff),
    bg_elevated: hex(0xf6f6f6ff),
    bg_hover: hex(0x0000000d),
    bg_active: hex(0x00000014),
    fg: hex(0x1d1d1fff),
    fg_muted: hex(0x3c3c4399),
    fg_subtle: hex(0x3c3c434d),
    border: hex(0x0000001f),
    border_strong: hex(0x0000002e),
    accent: hex(0x007affff),
    accent_soft: hex(0x007aff1f),
    accent_text: None,
    destructive: hex(0xff3b30ff),
    warning: hex(0xff9500ff),
    success: hex(0x34c759ff),
    sidebar_bg: hex(0xe9e9eb9e),
    sidebar_fg: hex(0x1d1d1fff),
    sidebar_hover: hex(0x0000000d),
    sidebar_active: hex(0x00000014),
    sidebar_border: hex(0x0000001a),
    rope: hex(0x00000044),
    link_active: None,
    terminal_paper: hex(0xffffffff),
    card_rim: hex(0x00000014),
    note_paper: hex(0xfff9c4ff),
    note_ink: hex(0x5d4037ff),
    glass_rgb: [255, 255, 255],
    glass_highlight: hex(0xffffffb3),
    icon: hex(0x1d1d1fd9),
    icon_soft: hex(0x1d1d1fcc),
    icon_softer: hex(0x1d1d1fb3),
    paper: hex(0xf6f6f6ff),
};

/// A colour of the logo (brand.rs) at alpha `a`.
const fn tint(c: Color32, a: u8) -> Color32 {
    Color32::from_rgba_unmultiplied_const(c.r(), c.g(), c.b(), a)
}

/// Own (owner request 2026-11-20, BUGS #123, #132): the default theme, the introduction's look over the whole app
/// (brand.rs): near-black plum grounds (the window and the canvas on the intro's GROUND, the sidebar darker, menus,
/// boxes and cards a shade above it), the intro's still lights behind the canvas (the backdrop template "glow", given
/// in themes.rs), violet for rims, crimson as the second colour (the accent: buttons, the chosen row, selections; warm
/// card rims; the link in use a hot crimson-magenta), text white and lavender. Every text reads at 4.5:1 or better on
/// every paper it is painted on (the test below).
pub const ORKESTRI: Theme = {
    use crate::brand::{CRIMSON, GROUND, LAVENDER, VIOLET};
    const INK: Color32 = hex(0xf7f5ffff);
    const PAPER: Color32 = hex(0x1b0b1dff);
    Theme {
        dark: true,
        background: GROUND,
        canvas_bg: GROUND,
        grid_line: tint(VIOLET, 0x40),
        bg: PAPER,
        bg_elevated: hex(0x271229ff),
        bg_hover: tint(LAVENDER, 0x12),
        bg_active: tint(LAVENDER, 0x1c),
        fg: INK,
        fg_muted: LAVENDER,
        fg_subtle: tint(LAVENDER, 0xbf),
        border: tint(VIOLET, 0x59),
        border_strong: tint(VIOLET, 0x8c),
        accent: CRIMSON,
        accent_soft: tint(CRIMSON, 0x33),
        accent_text: Some(hex(0xff5c96ff)),
        destructive: hex(0xff7043ff),
        warning: hex(0xffb02eff),
        success: hex(0x3ddc84ff),
        sidebar_bg: hex(0x0c010df0),
        sidebar_fg: INK,
        sidebar_hover: tint(LAVENDER, 0x10),
        sidebar_active: tint(CRIMSON, 0x4d),
        sidebar_border: tint(VIOLET, 0x40),
        rope: hex(0xb98affcc),
        link_active: Some(hex(0xff2e88ff)),
        terminal_paper: hex(0x100310ff),
        card_rim: hex(0xe3207f99),
        note_paper: hex(0xfff9c4ff),
        note_ink: hex(0x5d4037ff),
        glass_rgb: [PAPER.r(), PAPER.g(), PAPER.b()],
        glass_highlight: tint(VIOLET, 0x59),
        icon: tint(INK, 0xd9),
        icon_soft: tint(INK, 0xcc),
        icon_softer: tint(INK, 0xb3),
        paper: GROUND,
    }
};

// Own (owner request 2026-11-19, BUGS #71): a theme's colours by token name (ork_ext::THEME_TOKENS, DESIGN.md
// "Colours"), for the theme center: read, set, made from a manifest's `contributes.themes` entry and written back.
impl Theme {
    fn field(&mut self, name: &str) -> Option<&mut Color32> {
        Some(match name {
            "background" => &mut self.background,
            "canvas_bg" => &mut self.canvas_bg,
            "grid_line" => &mut self.grid_line,
            "bg" => &mut self.bg,
            "bg_elevated" => &mut self.bg_elevated,
            "bg_hover" => &mut self.bg_hover,
            "bg_active" => &mut self.bg_active,
            "fg" => &mut self.fg,
            "fg_muted" => &mut self.fg_muted,
            "fg_subtle" => &mut self.fg_subtle,
            "border" => &mut self.border,
            "border_strong" => &mut self.border_strong,
            "accent" => &mut self.accent,
            "accent_soft" => &mut self.accent_soft,
            "destructive" => &mut self.destructive,
            "warning" => &mut self.warning,
            "success" => &mut self.success,
            "sidebar_bg" => &mut self.sidebar_bg,
            "sidebar_fg" => &mut self.sidebar_fg,
            "sidebar_hover" => &mut self.sidebar_hover,
            "sidebar_active" => &mut self.sidebar_active,
            "sidebar_border" => &mut self.sidebar_border,
            "rope" => &mut self.rope,
            "terminal_paper" => &mut self.terminal_paper,
            "card_rim" => &mut self.card_rim,
            "note_paper" => &mut self.note_paper,
            "note_ink" => &mut self.note_ink,
            "glass_highlight" => &mut self.glass_highlight,
            "icon" => &mut self.icon,
            "icon_soft" => &mut self.icon_soft,
            "icon_softer" => &mut self.icon_softer,
            "paper" => &mut self.paper,
            _ => return None,
        })
    }

    /// The colour of a link in use: the theme's own, else its accent (the mark of a selected card).
    pub fn link_active(&self) -> Color32 {
        self.link_active.unwrap_or(self.accent)
    }

    /// Text in the accent on paper: the theme's own, else its accent.
    pub fn accent_text(&self) -> Color32 {
        self.accent_text.unwrap_or(self.accent)
    }

    /// Token `name` (`glass_rgb` is opaque).
    pub fn token(&self, name: &str) -> Option<Color32> {
        let (mut t, [r, g, b]) = (*self, self.glass_rgb);
        match name {
            "glass_rgb" => Some(Color32::from_rgb(r, g, b)),
            "link_active" => Some(self.link_active()),
            "accent_text" => Some(self.accent_text()),
            _ => t.field(name).copied(),
        }
    }

    /// Sets token `name`; false for a name it does not know.
    pub fn set_token(&mut self, name: &str, c: Color32) -> bool {
        match name {
            "glass_rgb" => self.glass_rgb = [c.r(), c.g(), c.b()],
            "link_active" => self.link_active = Some(c),
            "accent_text" => self.accent_text = Some(c),
            _ => return self.field(name).map(|f| *f = c).is_some(),
        }
        true
    }

    /// The theme of a `contributes.themes` entry: its base with its colours over it (an unknown token is skipped).
    pub fn from_entry(entry: &serde_json::Value) -> Theme {
        let mut t = if entry["base"] == "dark" { DARK } else { LIGHT };
        for (name, value) in entry["colors"].as_object().into_iter().flatten() {
            if let Some(c) = value.as_str().and_then(crate::draw::css_color) {
                t.set_token(name, c);
            }
        }
        t
    }

    /// Every token as `to_hex`; `link_active` and `accent_text` only when set, so that they keep following the accent.
    pub fn colors(&self) -> serde_json::Value {
        let set = |n: &str| match n { "link_active" => self.link_active.is_some(), "accent_text" => self.accent_text.is_some(), _ => true };
        ork_ext::THEME_TOKENS.iter().filter(|n| set(n))
            .filter_map(|n| Some((n.to_string(), self.token(n).map(to_hex)?.into()))).collect::<serde_json::Map<_, _>>().into()
    }
}

/// A colour as `#rrggbb`, or `#rrggbbaa` when it is see-through.
pub fn to_hex(c: Color32) -> String {
    let [r, g, b, a] = c.to_srgba_unmultiplied();
    if a == 255 { format!("#{r:02x}{g:02x}{b:02x}") } else { format!("#{r:02x}{g:02x}{b:02x}{a:02x}") }
}

/// Own (owner request 2026-11-20, BUGS #133): what egui paints by itself (the hover hints of `on_hover_text`) in the
/// theme, as the menus are (menu.rs): their paper, rim and text, corners of 6, a soft shadow, instead of egui's own grey
/// boxes (Visuals::dark) in every theme. (Their olive text was the colour management: `Managed::colour`.)
pub fn popups(t: &Theme, v: &mut egui::Visuals) {
    v.window_fill = t.bg;
    v.window_stroke = egui::Stroke::new(1.0, t.border);
    v.widgets.noninteractive.fg_stroke.color = t.fg;
    v.menu_corner_radius = egui::CornerRadius::same(6);
    v.popup_shadow = egui::epaint::Shadow { offset: [0, 4], blur: 8, spread: 0, color: Color32::from_black_alpha(if t.dark { 0x52 } else { 0x24 }) };
}

/// Each frame, once the theme is known: `popups` into egui's styles when the theme changed them.
pub fn follow(ctx: &egui::Context, t: &Theme) {
    let mut v = ctx.global_style().visuals.clone();
    popups(t, &mut v);
    if v != ctx.global_style().visuals {
        ctx.all_styles_mut(|s| popups(t, &mut s.visuals));
    }
}

pub const SIDEBAR_MIN: f32 = 260.0;
pub const TITLEBAR_HEIGHT: f32 = 38.0;

// ---- colour management ----
// Chromium on Windows draws into the display's colour space, built from the display's ICC profile keeping only its
// primaries (rXYZ, gXYZ, bXYZ) with the sRGB transfer curve: the reference PNGs carry that space as their embedded
// profile (Skia's, its primaries equal to 5 decimals to this machine's default display profile, "Calibração- Husky34 -
// Luz Artificial.icm"), and every stored colour is the sRGB one through it: #007aff -> (50,120,255), #0a84ff ->
// (56,130,255), #3279ff -> (68,120,255), #fff9c4 -> (254,249,194), #5d4037 -> (89,65,54), greys unchanged (counted in
// the references: 38131, 38147, 7080, 2111717 and 11766 px). The full profile (its gamma 2.2 curve, through LittleCMS)
// does not reproduce them: (53,119,255) and greys moved by up to 6. egui does no colour management, so `Managed`
// converts every colour of the frame's shapes and every image as it is uploaded, before egui tessellates them.

/// skcms's sRGB to XYZ (D50) matrix.
const SRGB_D50: [[f32; 3]; 3] = [[0.436_074_7, 0.385_064_9, 0.143_080_4], [0.222_504_5, 0.716_878_6, 0.060_616_9], [0.013_932_2, 0.097_104_5, 0.714_173_3]];

/// The matrix from linear sRGB to the display's linear RGB, given the display's primaries (XYZ D50; rows X, Y, Z of the
/// columns r, g, b).
pub fn display_matrix(p: [[f32; 3]; 3]) -> [[f32; 3]; 3] {
    let det = p[0][0] * (p[1][1] * p[2][2] - p[1][2] * p[2][1]) - p[0][1] * (p[1][0] * p[2][2] - p[1][2] * p[2][0]) + p[0][2] * (p[1][0] * p[2][1] - p[1][1] * p[2][0]);
    // inverse(p)[r][c]: the cofactor of (c, r) over the determinant.
    let inv = |r: usize, c: usize| {
        let (c1, c2, r1, r2) = ((r + 1) % 3, (r + 2) % 3, (c + 1) % 3, (c + 2) % 3);
        (p[r1][c1] * p[r2][c2] - p[r1][c2] * p[r2][c1]) / det
    };
    let mut m = [[0.0; 3]; 3];
    for (i, row) in m.iter_mut().enumerate() {
        for (j, v) in row.iter_mut().enumerate() {
            *v = (0..3).map(|k| inv(i, k) * SRGB_D50[k][j]).sum();
        }
    }
    m
}

/// The primaries of an ICC profile (its rXYZ, gXYZ, bXYZ tags), as rows X, Y, Z.
pub fn icc_primaries(icc: &[u8]) -> Option<[[f32; 3]; 3]> {
    let u32_at = |at: usize| Some(u32::from_be_bytes(icc.get(at..at + 4)?.try_into().ok()?));
    let tag = |sig: &[u8; 4]| (0..u32_at(128)? as usize).find_map(|i| (icc.get(132 + 12 * i..136 + 12 * i)? == sig).then(|| u32_at(136 + 12 * i)).flatten());
    let mut p = [[0.0; 3]; 3];
    for (c, sig) in [b"rXYZ", b"gXYZ", b"bXYZ"].into_iter().enumerate() {
        let at = tag(sig)? as usize;
        for (r, row) in p.iter_mut().enumerate() {
            row[c] = u32_at(at + 8 + 4 * r)? as i32 as f32 / 65536.0;
        }
    }
    Some(p)
}

/// The default colour profile of the primary display (GetICMProfileW on the screen's DC), read from disk.
/// ponytail: the primary display only, read once; follow the window's monitor (MonitorFromWindow, WM_DISPLAYCHANGE)
/// when the app should match Chromium on a second screen with another profile.
// Own (BUGS #353): Linux: no display profile read (colours as sRGB).
#[cfg(unix)]
fn display_profile() -> Option<Vec<u8>> {
    None
}

#[cfg(windows)]
fn display_profile() -> Option<Vec<u8>> {
    #[link(name = "user32")]
    unsafe extern "system" {
        fn GetDC(hwnd: *mut core::ffi::c_void) -> *mut core::ffi::c_void;
        fn ReleaseDC(hwnd: *mut core::ffi::c_void, hdc: *mut core::ffi::c_void) -> i32;
    }
    #[link(name = "gdi32")]
    unsafe extern "system" {
        fn GetICMProfileW(hdc: *mut core::ffi::c_void, size: *mut u32, name: *mut u16) -> i32;
    }
    let mut name = [0u16; 520];
    let mut size = name.len() as u32;
    let ok = unsafe {
        let dc = GetDC(std::ptr::null_mut());
        let ok = GetICMProfileW(dc, &mut size, name.as_mut_ptr());
        ReleaseDC(std::ptr::null_mut(), dc);
        ok != 0
    };
    let end = name.iter().position(|c| *c == 0)?;
    if ok { std::fs::read(String::from_utf16_lossy(&name[..end])).ok() } else { None }
}

fn grey(c: Color32) -> bool {
    c.r() == c.g() && c.g() == c.b()
}

/// One sRGB colour (premultiplied, as egui keeps it) in the display's space: decoded, through `m`, encoded, rounded.
pub fn convert(m: &[[f32; 3]; 3], c: Color32) -> Color32 {
    // The matrix keeps greys: its rows sum to 1 within 3e-4, no grey moves a level.
    if grey(c) || c.a() == 0 {
        return c;
    }
    let [r, g, b, a] = c.to_srgba_unmultiplied();
    let lin = |v: u8| {
        let v = v as f32 / 255.0;
        if v <= 0.04045 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) }
    };
    let enc = |v: f32| {
        let v = v.clamp(0.0, 1.0);
        ((if v <= 0.003_130_8 { v * 12.92 } else { 1.055 * v.powf(1.0 / 2.4) - 0.055 }) * 255.0).round() as u8
    };
    let rgb = [lin(r), lin(g), lin(b)];
    let out = |i: usize| enc(m[i][0] * rgb[0] + m[i][1] * rgb[1] + m[i][2] * rgb[2]);
    Color32::from_rgba_unmultiplied(out(0), out(1), out(2), a)
}

type Galleys = HashMap<usize, (Arc<Galley>, Arc<Galley>)>;

/// The egui plugin that colour-manages each frame's output: `convert` on every colour of every shape, and on every
/// image as it is uploaded (glyph and font images are white: untouched).
/// It also gives text Chromium's weight (`light_ink`).
pub struct Managed {
    /// None when the display has no profile or an sRGB one: nothing to convert.
    m: Option<[[f32; 3]; 3]>,
    memo: HashMap<Color32, Color32>,
    /// Converted galleys by the address of egui's cached one (kept alive beside it), for the frames that reuse it.
    galleys: Galleys,
    /// The copy of egui's font atlas with `LIGHT_INK` applied, and the atlas's size.
    light_atlas: Option<egui::TextureId>,
    atlas_size: [usize; 2],
}

// ---- text weight ----
// Chromium (DirectWrite + Skia on Windows) weights text by the luminance of its colour: measured on 917 Geist texts of
// the reference scenes (ink = sum of |pixel - background|, against our coverage composited as egui does), dark ink
// (dark text on a light ground, both themes) matches with the plain coverage as alpha: ink ratio 1.015 (egui's dark
// default 2c - c², set by Visuals::dark for every theme, gave 1.29); light ink needs coverage^0.40: 1.004 (2c - c² gave
// 0.92, the plain coverage 0.69). The ink-weighted profile of pixel intensities moved closer too (L1 0.75 -> 0.35 dark
// ink, 0.58 -> 0.30 light ink); what is left is ClearType's colour fringes. egui keeps one atlas, so the atlas holds
// the plain coverage (transfer Off) and light-ink text is drawn from a copy of it with the curve.
const LIGHT_INK: f32 = 0.40;

/// Whether a text colour is light ink (Skia picks its contrast curve by the text colour's luminance).
pub fn light_ink(c: Color32) -> bool {
    let [r, g, b, _] = c.to_srgba_unmultiplied();
    0.2126 * r as f32 + 0.7152 * g as f32 + 0.0722 * b as f32 > 127.5
}

impl Managed {
    /// Converts with the primary display's profile (nothing when it has none or it is sRGB).
    pub fn of_display() -> Self {
        let m = display_profile().and_then(|icc| icc_primaries(&icc)).map(display_matrix);
        let identity = |m: &[[f32; 3]; 3]| (0..3).all(|i| (0..3).all(|j| (m[i][j] - if i == j { 1.0 } else { 0.0 }).abs() < 2e-3));
        Managed { m: m.filter(|m| !identity(m)), memo: HashMap::new(), galleys: HashMap::new(), light_atlas: None, atlas_size: [0, 0] }
    }

    fn colour(&mut self, c: &mut Color32) {
        let Some(m) = self.m else { return };
        // Own (BUGS #133): egui's widget text (the hover hints) holds PLACEHOLDER until it is painted in its colour;
        // converted, it was no longer recognised and its half-green showed as olive text.
        if grey(*c) || *c == Color32::PLACEHOLDER {
            return;
        }
        if self.memo.len() > 4096 {
            self.memo.clear();
        }
        *c = *self.memo.entry(*c).or_insert_with(|| convert(&m, *c));
    }

    fn mode(&mut self, mode: &mut ColorMode) {
        match mode {
            ColorMode::Solid(c) => self.colour(c),
            ColorMode::UV(f) => {
                let Some(m) = self.m else { return };
                let f = f.clone();
                *mode = ColorMode::UV(Arc::new(move |r, p| convert(&m, f(r, p))));
            }
        }
    }

    /// Whether converting changes any of these vertices.
    fn changes(&mut self, vertices: &[epaint::Vertex]) -> bool {
        vertices.iter().any(|v| {
            let mut c = v.color;
            self.colour(&mut c);
            c != v.color
        })
    }

    fn galley(&mut self, g: &Arc<Galley>, next: &mut Galleys) -> Arc<Galley> {
        let key = Arc::as_ptr(g) as usize;
        let known = next.get(&key).or(self.galleys.get(&key)).filter(|(o, _)| Arc::ptr_eq(o, g)).cloned();
        let entry = known.unwrap_or_else(|| {
            let mut out = g.clone();
            for i in 0..g.rows.len() {
                if self.changes(&g.rows[i].visuals.mesh.vertices) {
                    let row = Arc::make_mut(&mut Arc::make_mut(&mut out).rows[i].row);
                    for v in &mut row.visuals.mesh.vertices {
                        self.colour(&mut v.color);
                    }
                }
            }
            (g.clone(), out)
        });
        let converted = entry.1.clone();
        next.insert(key, entry);
        converted
    }

    /// Light-ink text as the mesh egui would make of it (its tessellate_text), drawn from the light-ink atlas.
    fn light_text(&self, t: &epaint::TextShape, ppp: f32) -> Option<egui::Mesh> {
        let atlas = self.light_atlas?;
        let [w, h] = self.atlas_size.map(|v| v as f32);
        let first = t.galley.rows.iter().find_map(|r| r.visuals.mesh.vertices.get(r.visuals.glyph_vertex_range.start))?.color;
        let ink = t.override_text_color.unwrap_or(if first == Color32::PLACEHOLDER { t.fallback_color } else { first });
        // Turned text, underlines and colour glyphs (emoji) stay with egui.
        if !light_ink(ink) || t.angle != 0.0 || t.underline.width > 0.0 || w == 0.0 || t.galley.rows.iter().any(|r| r.glyphs.iter().any(|g| g.is_color)) {
            return None;
        }
        let pos = egui::emath::GuiRounding::round_to_pixels(t.pos, ppp);
        let mut mesh = egui::Mesh::with_texture(atlas);
        for row in &t.galley.rows {
            let at = pos + row.pos.to_vec2();
            let base = mesh.vertices.len() as u32;
            mesh.indices.extend(row.visuals.mesh.indices.iter().map(|i| i + base));
            for (i, v) in row.visuals.mesh.vertices.iter().enumerate() {
                let mut color = v.color;
                if let Some(o) = t.override_text_color {
                    if row.visuals.glyph_vertex_range.contains(&i) {
                        color = o;
                    }
                } else if color == Color32::PLACEHOLDER {
                    color = t.fallback_color;
                }
                if t.opacity_factor < 1.0 {
                    color = color.gamma_multiply(t.opacity_factor);
                }
                mesh.vertices.push(epaint::Vertex { pos: at + v.pos.to_vec2(), uv: egui::pos2(v.uv.x / w, v.uv.y / h), color });
            }
        }
        Some(mesh)
    }

    fn shape(&mut self, shape: &mut Shape, next: &mut Galleys, ppp: f32) {
        match shape {
            Shape::Vec(shapes) => shapes.iter_mut().for_each(|s| self.shape(s, next, ppp)),
            Shape::Circle(s) => (self.colour(&mut s.fill), self.colour(&mut s.stroke.color)).1,
            Shape::Ellipse(s) => (self.colour(&mut s.fill), self.colour(&mut s.stroke.color)).1,
            Shape::LineSegment { stroke, .. } => self.colour(&mut stroke.color),
            Shape::Path(s) => (self.colour(&mut s.fill), self.mode(&mut s.stroke.color)).1,
            Shape::Band(s) => (self.colour(&mut s.fill), self.colour(&mut s.stroke.color)).1,
            Shape::Rect(s) => (self.colour(&mut s.fill), self.colour(&mut s.stroke.color)).1,
            Shape::Text(s) => {
                self.colour(&mut s.fallback_color);
                self.colour(&mut s.underline.color);
                if let Some(c) = &mut s.override_text_color {
                    self.colour(c);
                }
                s.galley = self.galley(&s.galley, next);
                if let Some(mesh) = self.light_text(s, ppp) {
                    *shape = Shape::Mesh(Arc::new(mesh));
                }
            }
            Shape::Mesh(mesh) => {
                if self.changes(&mesh.vertices) {
                    for v in &mut Arc::make_mut(mesh).vertices {
                        self.colour(&mut v.color);
                    }
                }
            }
            Shape::QuadraticBezier(s) => (self.colour(&mut s.fill), self.mode(&mut s.stroke.color)).1,
            Shape::CubicBezier(s) => (self.colour(&mut s.fill), self.mode(&mut s.stroke.color)).1,
            Shape::Noop | Shape::Callback(_) => {}
        }
    }
}

impl egui::Plugin for Managed {
    fn debug_name(&self) -> &'static str {
        "colour management"
    }

    fn setup(&mut self, ctx: &egui::Context) {
        let image = egui::ColorImage::filled([1, 1], Color32::TRANSPARENT);
        self.light_atlas = Some(ctx.tex_manager().write().alloc("light ink".into(), image.into(), Default::default()));
    }

    fn on_begin_pass(&mut self, ui: &mut egui::Ui) {
        // The atlas holds the plain coverage, whatever visuals the app sets (Visuals::dark() brings 2c - c²).
        if ui.ctx().global_style().visuals.text_options.color_transfer_function != epaint::FontColorTransferFunction::Off {
            ui.ctx().global_style_mut(|s| s.visuals.text_options.color_transfer_function = epaint::FontColorTransferFunction::Off);
        }
    }

    fn output_hook(&mut self, ctx: &egui::Context, output: &mut egui::FullOutput) {
        // The font atlas's changes, copied into the light-ink atlas with the curve (white coverage; colour glyphs as they are).
        if let (Some(id), Some(deltas)) = (self.light_atlas, output.textures_delta.set.get(&egui::TextureId::default()).cloned()) {
            let lut: Vec<u8> = (0..=255).map(|a| ((a as f32 / 255.0).powf(LIGHT_INK) * 255.0).round() as u8).collect();
            for mut delta in deltas {
                let egui::ImageData::Color(image) = &mut delta.image;
                if delta.pos.is_none() {
                    self.atlas_size = image.size;
                }
                for c in &mut Arc::make_mut(image).pixels {
                    if grey(*c) && c.r() == c.a() {
                        let a = lut[c.a() as usize];
                        *c = Color32::from_rgba_premultiplied(a, a, a, a);
                    }
                }
                output.textures_delta.set.entry(id).or_default().push(delta);
            }
        }
        let mut next = Galleys::new();
        let ppp = output.pixels_per_point;
        for clipped in &mut output.shapes {
            self.shape(&mut clipped.shape, &mut next, ppp);
        }
        self.galleys = next;
        // Own (BUGS #118): a backdrop's frames (a video's, 30 a second) are uploaded as they are.
        let backdrop = |id: egui::TextureId| ctx.tex_manager().read().meta(id).is_some_and(|m| m.name == "backdrop");
        for delta in output.textures_delta.set.iter_mut().filter(|(id, _)| !backdrop(**id)).flat_map(|(_, d)| d) {
            let egui::ImageData::Color(image) = &mut delta.image;
            if !image.pixels.iter().all(|c| grey(*c)) {
                for c in &mut Arc::make_mut(image).pixels {
                    self.colour(c);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    /// rXYZ, gXYZ, bXYZ of this machine's display profile (and of the references' embedded profile), rows X, Y, Z.
    const HUSKY: [[f32; 3]; 3] = [[0.51149, 0.31367, 0.13904], [0.24081, 0.70038, 0.05881], [0.02742, 0.10338, 0.69411]];

    #[test]
    fn reproduces_the_reference_colours() {
        let m = display_matrix(HUSKY);
        let c = |v: u32| convert(&m, Color32::from_rgb((v >> 16) as u8, (v >> 8) as u8, v as u8)).to_srgba_unmultiplied();
        assert_eq!(c(0x007aff), [50, 120, 255, 255]);
        assert_eq!(c(0x0a84ff), [56, 130, 255, 255]);
        assert_eq!(c(0x3279ff), [68, 120, 255, 255]);
        assert_eq!(c(0xfff9c4), [254, 249, 194, 255]);
        assert_eq!(c(0x5d4037), [89, 65, 54, 255]);
        assert_eq!(c(0xf6f6f6), [246, 246, 246, 255]);
        assert_eq!(c(0xf5f5f7), [245, 245, 247, 255]);
        assert_eq!(c(0x1a1a1e), [26, 26, 30, 255]);
        // sRGB primaries convert to nothing.
        let srgb = [[0.436_07, 0.385_15, 0.143_07], [0.222_49, 0.716_87, 0.060_61], [0.013_92, 0.097_08, 0.714_10]];
        assert_eq!(convert(&display_matrix(srgb), Color32::from_rgb(0, 122, 255)), Color32::from_rgb(0, 122, 255));
        // A premultiplied colour keeps its alpha.
        assert_eq!(convert(&m, Color32::from_rgba_unmultiplied(0, 122, 255, 0x1f)).a(), 0x1f);
    }

    #[test]
    fn the_placeholder_of_egui_text_is_left_for_egui() {
        let mut m = Managed { m: Some(display_matrix(HUSKY)), memo: HashMap::new(), galleys: HashMap::new(), light_atlas: None, atlas_size: [0, 0] };
        let (mut placeholder, mut blue) = (Color32::PLACEHOLDER, Color32::from_rgb(0, 122, 255));
        m.colour(&mut placeholder);
        m.colour(&mut blue);
        assert_eq!((placeholder, blue), (Color32::PLACEHOLDER, Color32::from_rgb(50, 120, 255)));
    }

    #[test]
    fn picks_the_ink_curve_by_the_text_colour() {
        // Light ink: the dark theme's text and white on the accent; dark ink: the light theme's text, notes, the accent.
        assert!(light_ink(DARK.fg) && light_ink(DARK.fg_muted) && light_ink(Color32::WHITE));
        assert!(!light_ink(LIGHT.fg) && !light_ink(LIGHT.fg_muted) && !light_ink(DARK.note_ink) && !light_ink(LIGHT.accent));
    }

    fn contrast(a: Color32, b: Color32) -> f32 {
        let lum = |c: Color32| {
            let lin = |v: u8| {
                let v = v as f32 / 255.0;
                if v <= 0.04045 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) }
            };
            0.2126 * lin(c.r()) + 0.7152 * lin(c.g()) + 0.0722 * lin(c.b())
        };
        let (la, lb) = (lum(a), lum(b));
        (la.max(lb) + 0.05) / (la.min(lb) + 0.05)
    }

    /// A see-through colour laid over an opaque one.
    fn over(c: Color32, under: Color32) -> Color32 {
        let [r, g, b, a] = c.to_srgba_unmultiplied();
        let mix = |top: u8, low: u8| (top as f32 * a as f32 / 255.0 + low as f32 * (1.0 - a as f32 / 255.0)).round() as u8;
        Color32::from_rgb(mix(r, under.r()), mix(g, under.g()), mix(b, under.b()))
    }

    // BUGS #123, #132: every ink the app paints text in, on every paper of the Orkestri theme (the see-through ones over
    // the window), also under the pointer or a press, at AA (4.5:1); white on the accent (primary buttons, the lit menu
    // row) too; the ropes and the link in use 3:1 on the canvas, as any mark that is not text.
    #[test]
    fn the_orkestri_theme_reads_on_every_paper() {
        let t = ORKESTRI;
        let sidebar = over(t.sidebar_bg, t.paper);
        let mut papers = vec![t.background, over(t.canvas_bg, t.paper), sidebar, over(t.sidebar_hover, sidebar), over(t.sidebar_active, sidebar), over(t.accent_soft, t.bg)];
        for p in [t.bg, t.bg_elevated, t.terminal_paper] {
            papers.extend([p, over(t.bg_hover, p), over(t.bg_active, p)]);
        }
        for ink in [t.fg, t.fg_muted, t.fg_subtle, t.accent_text(), t.destructive, t.warning, t.success, t.sidebar_fg, t.icon_softer] {
            for &p in &papers {
                assert!(contrast(over(ink, p), p) >= 4.5, "{} on {}", to_hex(ink), to_hex(p));
            }
        }
        assert!(contrast(Color32::WHITE, t.accent) >= 4.5);
        // The ropes and the link in use on the canvas, also where its lights (template "glow") are brightest.
        let canvas = over(t.canvas_bg, t.paper);
        for ground in [canvas, over(crate::brand::CRIMSON.gamma_multiply(0.42), canvas), over(crate::brand::VIOLET.gamma_multiply(0.4), canvas)] {
            assert!(contrast(over(t.rope, ground), ground) >= 3.0 && contrast(t.link_active(), ground) >= 3.0, "{}", to_hex(ground));
        }
        // The built-in dark theme is still the one it was.
        assert_eq!((DARK.accent, DARK.accent_text(), DARK.background), (hex(0x0a84ffff), hex(0x0a84ffff), hex(0x1a1a1cff)));
    }

    // BUGS #133: the hover hints are the theme's: the menus' paper, rim and text, in every built-in theme (no egui grey).
    #[test]
    fn hover_hints_take_the_theme() {
        for t in [ORKESTRI, DARK, LIGHT] {
            let mut v = egui::Visuals::dark();
            popups(&t, &mut v);
            assert_eq!((v.window_fill(), v.window_stroke().color, v.text_color()), (t.bg, t.border, t.fg));
            assert!(contrast(t.fg, t.bg) >= 4.5);
        }
    }

    #[test]
    fn reads_primaries_from_an_icc_profile() {
        // A profile of the three tags only: header, tag count, tag table, three XYZ tags of 20 bytes.
        let mut icc = vec![0u8; 128];
        icc.extend(3u32.to_be_bytes());
        for (i, sig) in [b"rXYZ", b"gXYZ", b"bXYZ"].iter().enumerate() {
            icc.extend(*sig);
            icc.extend((132 + 36 + 20 * i as u32).to_be_bytes());
            icc.extend(20u32.to_be_bytes());
        }
        for c in 0..3 {
            icc.extend(b"XYZ \0\0\0\0");
            for row in HUSKY {
                icc.extend(((row[c] * 65536.0).round() as i32).to_be_bytes());
            }
        }
        let p = icc_primaries(&icc).unwrap();
        assert!((0..3).all(|r| (0..3).all(|c| (p[r][c] - HUSKY[r][c]).abs() < 1e-4)));
        assert!(icc_primaries(&icc[..150]).is_none());
    }
}
