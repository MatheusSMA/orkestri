// Own (owner request 2026-11-20, BUGS #109/#123): the colours of the logo (the mascot artwork,
// crates/app/assets/orkestri-artwork.png), measured as the median of its pixels by hue and brightness: the plum-black
// ground behind the face, the plum around the glow, the indigo shell and the rim of the front window, the crimson and
// violet windows, the magenta of the face and its pink glow. Derived: LAVENDER (the rim lightened, for text) and
// PILL_END (the magenta deepened so that white text on it keeps 4.5:1). The introduction, the "O que há de novo" panel
// and the Orkestri theme (theme.rs ORKESTRI) paint with them; the installer (crates/setup/src/paint.rs, no egui) keeps
// the same values.
use eframe::egui::Color32;

const fn rgb(v: u32) -> Color32 {
    Color32::from_rgb((v >> 16) as u8, (v >> 8) as u8, v as u8)
}

pub const GROUND: Color32 = rgb(0x130013);
pub const PLUM: Color32 = rgb(0x340121);
pub const SHELL: Color32 = rgb(0x18162c);
pub const RIM: Color32 = rgb(0x766cc4);
pub const CRIMSON: Color32 = rgb(0xc9024f);
pub const VIOLET: Color32 = rgb(0x8109ca);
pub const MAGENTA: Color32 = rgb(0xf83abd);
pub const PINK: Color32 = rgb(0xf753ef);
pub const LAVENDER: Color32 = rgb(0xc4bdea);
pub const PILL_END: Color32 = rgb(0xc8249e);

/// A glow's strength at `d` of its radius: a gaussian brought to nothing at the edge (the introduction's lights and
/// the backdrop template "glow").
pub fn falloff(d: f32) -> f32 {
    if d >= 1.0 { 0.0 } else { (-4.5 * d * d).exp() * (1.0 - d * d) }
}
