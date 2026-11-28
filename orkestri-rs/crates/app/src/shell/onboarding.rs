// ui/src/shell/Onboarding.jsx: the introduction, shown until it is completed once. A layer over the whole window with four
// slides: a picture, a title, two lines and its button; a pager of four dots. Continuar only goes on; Começar, on the
// last slide, ends it. Each slide has its own background (cross-faded in 1000 ms, a dotted pattern drifting over it); a
// new slide's content fades in (500 ms).
// Own (owner request 2026-11-20, BUGS #109): in the colours of the logo (the mascot artwork), whatever the theme: a
// plum-black ground with neon glows, the scenes in dark glass with neon rims, white and lavender text, a neon button.
// The block is centred in the window; on a short one the picture shrinks so that everything fits.
use crate::App;
use crate::dialog;
use crate::draw::{self, Font, mono, sans};
use eframe::egui::{self, Align2, Color32, CornerRadius, Id, Order, Pos2, Rect, Sense, Stroke, TextureHandle, Vec2, emath::TSTransform};
use resvg::tiny_skia;

const SLIDES: [[(&str, [&str; 2]); 4]; 2] = [
    [
        ("Boas-vindas ao Orkestri", ["Um canvas onde agentes de código trabalham em harmonia.", "O primeiro espaço de trabalho para humanos e agentes de IA, lado a lado."]),
        ("Invoque terminais. Faça anotações. Esboce ideias.", ["Um canvas infinito onde cada agente, arquivo e pensamento tem seu lugar.", "Organize como você preferir."]),
        ("Agentes que conversam entre si.", ["Conecte terminais e notas compartilhadas. Agentes colaboram,", "trocam dados e escrevem resultados — tudo em tempo real."]),
        ("Libere a orquestra completa.", ["Espaços de trabalho ilimitados", "para organizar seus projetos do seu jeito."]),
    ],
    [
        ("Welcome to Orkestri", ["A canvas where coding agents work in harmony.", "The first workspace for humans and AI agents, side by side."]),
        ("Summon terminals. Take notes. Sketch ideas.", ["An infinite canvas where every agent, file and thought has its place.", "Arrange it the way you like."]),
        ("Agents that talk to each other.", ["Connect terminals and shared notes. Agents collaborate,", "exchange data and write results — all in real time."]),
        ("Unlock the full orchestra.", ["Unlimited workspaces", "to organise your projects your way."]),
    ],
];
const NOTE: [&str; 2] = [
    "Orkestri assume que seus CLIs de agentes estão instalados e configurados com uma assinatura ativa ou chave de API.",
    "Orkestri assumes your agent CLIs are installed and set up with an active subscription or API key.",
];
const BEGIN: [&str; 2] = ["Começar", "Get Started"];

// The brand palette (brand.rs, measured from orkestri-artwork.png).
use crate::brand::{CRIMSON, GROUND, LAVENDER, MAGENTA, PILL_END, PINK, PLUM, RIM, SHELL, VIOLET, falloff};

/// The glows of each slide: where (from the picture's centre, in window widths and heights), how wide (in window
/// widths), the colour and its strength at the centre. The first slide's pink glow sits behind the mascot.
type Glow = ((f32, f32), f32, Color32, f32);
const GLOWS: [[Glow; 3]; 4] = [
    [((0.0, 0.0), 0.24, PINK, 0.42), ((-0.42, 0.55), 0.42, CRIMSON, 0.42), ((0.40, -0.35), 0.40, VIOLET, 0.40)],
    [((0.0, 0.05), 0.48, VIOLET, 0.36), ((-0.45, -0.40), 0.34, CRIMSON, 0.40), ((0.45, 0.60), 0.36, MAGENTA, 0.28)],
    [((0.45, 0.05), 0.40, CRIMSON, 0.38), ((-0.40, 0.55), 0.44, VIOLET, 0.40), ((0.0, -0.45), 0.34, MAGENTA, 0.26)],
    [((-0.40, -0.30), 0.42, VIOLET, 0.42), ((0.10, 0.65), 0.40, MAGENTA, 0.26), ((0.48, -0.10), 0.34, CRIMSON, 0.36)],
];
/// The scene's rim on slides 2 to 4, as the three windows of the logo.
const SCENE_RIM: [Color32; 3] = [CRIMSON, VIOLET, RIM];

#[derive(Default)]
pub struct Intro {
    index: usize,
    /// The slide shown before, and when the change began (for the fades).
    from: usize,
    since: f64,
    art: Option<TextureHandle>,
    glow: Option<TextureHandle>,
    pill: Option<TextureHandle>,
}

fn mix(a: Color32, b: Color32, t: f32) -> Color32 {
    a.lerp_to_gamma(b, t.clamp(0.0, 1.0))
}

/// The scale of the picture (1, or less on a short window) and where it stands: the block (picture, texts, button, dots)
/// centred in the window.
fn layout(window: Rect) -> (f32, Rect) {
    let p = ((window.height() - 280.0) / 400.0).clamp(0.55, 1.0);
    let block = 400.0 * p + 255.55;
    let top = window.top() + ((window.height() - block) / 2.0).max(12.0);
    (p, Rect::from_min_size(Pos2::new(window.center().x - 320.0 * p, top), Vec2::new(640.0, 400.0) * p))
}

/// The glows of slide `index` in `window`: centre, radius, colour, strength.
fn glows(index: usize, window: Rect, pic: Rect) -> [(Pos2, f32, Color32, f32); 3] {
    GLOWS[index].map(|((dx, dy), r, c, s)| (pic.center() + Vec2::new(dx * window.width(), dy * window.height()), r * window.width(), c, s))
}

/// A texture made once by `pixel` (premultiplied) over a `size` grid.
fn texture(slot: &mut Option<TextureHandle>, ui: &egui::Ui, name: &str, size: [usize; 2], pixel: impl Fn(usize, usize) -> Color32) -> TextureHandle {
    slot.get_or_insert_with(|| {
        let pixels = (0..size[1]).flat_map(|y| (0..size[0]).map(move |x| (x, y))).map(|(x, y)| pixel(x, y)).collect();
        ui.ctx().load_texture(name, egui::ColorImage::new(size, pixels), egui::TextureOptions::LINEAR)
    }).clone()
}

fn lines_of(ui: &egui::Ui, rect: Rect, lines: &[&str], top: f32, font: Font, line: f32, color: Color32) {
    for (i, text) in lines.iter().enumerate() {
        draw::text(ui, rect.left(), top + i as f32 * line, line, text, font, color, Align2::LEFT_TOP, Some(rect.width()));
    }
}

/// A shadow of `blur` around `rect` (`dy` down) in `color`: black for depth, a neon colour for a glow.
fn halo(ui: &egui::Ui, rect: Rect, radius: f32, dy: i8, blur: u8, color: Color32) {
    ui.painter().add(egui::epaint::Shadow { offset: [0, dy], blur, spread: 0, color }.as_shape(rect, draw::radius_of(radius)));
}

/// A small terminal window like the logo's: the indigo shell with a rim of its colour, three dots in the head, the
/// plum-black screen with lines of code, an optional foot.
fn term(ui: &egui::Ui, rect: Rect, rim: Color32, title: &str, lines: &[(&str, bool)], typed: Option<f32>, foot: Option<&str>, alpha: f32) {
    halo(ui, rect, 9.0, 6, 18, Color32::from_black_alpha((0x66 as f32 * alpha) as u8));
    draw::rounded(ui, rect, 9.0, SHELL.gamma_multiply(alpha), Stroke::new(1.0, rim.gamma_multiply(0.9 * alpha)));
    let head = Rect::from_min_size(rect.min, Vec2::new(rect.width(), 22.0));
    for d in 0..3 {
        ui.painter().circle_filled(Pos2::new(head.left() + 11.0 + d as f32 * 10.0, head.center().y), 3.0, rim.gamma_multiply(alpha));
    }
    draw::text(ui, head.left() + 45.0, head.center().y - 7.0, 14.0, title, sans(10.0, 500.0), LAVENDER.gamma_multiply(alpha), Align2::LEFT_TOP, None);
    let foot_h = if foot.is_some() { 18.0 } else { 0.0 };
    let screen = Rect::from_min_max(Pos2::new(rect.left() + 1.0, head.bottom()), Pos2::new(rect.right() - 1.0, rect.bottom() - 1.0 - foot_h));
    let radius = if foot.is_some() { CornerRadius::ZERO } else { CornerRadius { sw: 8, se: 8, ..Default::default() } };
    ui.painter().rect_filled(screen, radius, GROUND.gamma_multiply(alpha));
    let mut y = screen.top() + 9.0;
    for (text, dim) in lines {
        let color = if *dim { LAVENDER.gamma_multiply(0.75) } else { Color32::WHITE };
        // A typed line shows `typed` of its 15 characters, with the caret after them.
        let shown: String = match typed { Some(k) if !dim => text.chars().take((k * 15.0) as usize).collect(), _ => (*text).to_owned() };
        let w = draw::text(ui, rect.left() + 10.0, y, 14.7, &shown, mono(10.5), color.gamma_multiply(alpha), Align2::LEFT_TOP, Some(rect.width() - 20.0));
        if typed.is_some() && !dim {
            ui.painter().vline(rect.left() + 10.0 + w + 0.75, y..=y + 14.7, Stroke::new(1.5, MAGENTA.gamma_multiply(alpha)));
        }
        y += 14.7 + 3.0;
    }
    if let Some(foot) = foot {
        draw::text(ui, rect.left() + 10.0, rect.bottom() - foot_h + 1.0, 14.0, foot, mono(9.0), LAVENDER.gamma_multiply(0.6 * alpha), Align2::LEFT_TOP, None);
    }
}

/// A note in the logo's family: plum paper with a magenta edge and a soft magenta glow, white text.
fn note(ui: &egui::Ui, rect: Rect, lines: &[&str], alpha: f32) {
    // The size given is inside the padding of 10 12.
    let rect = Rect::from_min_size(rect.min, rect.size() + Vec2::new(24.0, 20.0));
    halo(ui, rect, 8.0, 0, 18, MAGENTA.gamma_multiply(0.22 * alpha));
    draw::rounded(ui, rect, 8.0, PLUM.gamma_multiply(alpha), Stroke::new(1.0, MAGENTA.gamma_multiply(0.8 * alpha)));
    lines_of(ui, rect.shrink2(Vec2::new(12.0, 10.0)), lines, rect.top() + 10.0, sans(11.0, 400.0), 15.4 + 4.0, Color32::WHITE.gamma_multiply(alpha));
}

/// The artwork of the first slide, made small once with a good filter (the file is 1278 x 1230).
fn artwork(intro: &mut Intro, ui: &egui::Ui) -> Option<TextureHandle> {
    if intro.art.is_none() {
        let mut image = tiny_skia::Pixmap::decode_png(include_bytes!("../../assets/orkestri-artwork.png")).ok()?;
        let ppp = ui.ctx().pixels_per_point();
        let (w, h) = ((264.0 * ppp).round() as u32, (254.0 * ppp).round() as u32);
        while image.width() > 2 * w {
            let mut half = tiny_skia::Pixmap::new(image.width() / 2, image.height() / 2)?;
            let paint = tiny_skia::PixmapPaint { quality: tiny_skia::FilterQuality::Bilinear, ..Default::default() };
            half.draw_pixmap(0, 0, image.as_ref(), &paint, tiny_skia::Transform::from_scale(0.5, 0.5), None);
            image = half;
        }
        let mut out = tiny_skia::Pixmap::new(w, h)?;
        let paint = tiny_skia::PixmapPaint { quality: tiny_skia::FilterQuality::Bicubic, ..Default::default() };
        out.draw_pixmap(0, 0, image.as_ref(), &paint, tiny_skia::Transform::from_scale(w as f32 / image.width() as f32, h as f32 / image.height() as f32), None);
        let color = egui::ColorImage::from_rgba_premultiplied([w as usize, h as usize], out.data());
        intro.art = Some(ui.ctx().load_texture("orkestri-artwork", color, egui::TextureOptions::LINEAR));
    }
    intro.art.clone()
}

/// The picture of slide `index` in `box_` (640 x 400).
fn picture(app: &mut App, ui: &egui::Ui, box_: Rect, index: usize, time: f32, alpha: f32) {
    if index == 0 {
        if let Some(art) = artwork(&mut app.shell.intro, ui) {
            let r = Rect::from_center_size(box_.center(), Vec2::new(264.0, 254.0));
            ui.painter().image(art.id(), r, Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)), Color32::WHITE.gamma_multiply(alpha));
        }
        return;
    }
    // The scene: dark glass (the indigo shell, the glows showing through) with a neon rim and its glow.
    let rim = SCENE_RIM[index - 1];
    halo(ui, box_, 16.0, 10, 40, Color32::from_black_alpha((0x66 as f32 * alpha) as u8));
    halo(ui, box_, 16.0, 0, 32, rim.gamma_multiply(0.3 * alpha));
    draw::rounded(ui, box_, 16.0, SHELL.gamma_multiply(0.72 * alpha), Stroke::new(1.0, rim.gamma_multiply(alpha)));
    let at = |x: f32, y: f32, w: f32, h: f32| Rect::from_min_size(box_.min + Vec2::new(x, y), Vec2::new(w, h));
    match index {
        1 => {
            // `.ork-ob-scene > strong`: left 22, top 18, 13 px, line 13 x 1.4 (the 🚀 in colour, emoji.rs).
            draw::text(ui, box_.left() + 22.0, box_.top() + 18.0, 18.2, "🚀 My Dream Project", sans(13.0, 600.0), Color32::WHITE.gamma_multiply(alpha), Align2::LEFT_TOP, None);
            // The typed line: 15 steps over 2.4 s after 400 ms.
            let typed = ((time - 0.4) / 2.4).clamp(0.0, 1.0);
            term(ui, at(60.0, 78.0, 300.0, 190.0), CRIMSON, "coding agent", &[("$ npm run build", false)], Some((typed * 15.0).floor() / 15.0), Some("~/projects"), alpha);
            note(ui, at(400.0, 150.0, 170.0, 110.0), &["Review PR #42", "Deploy staging"], alpha);
        }
        2 => {
            // .ork-ob-links: three dashed curves in neon magenta over a soft glow of it, flowing.
            let paths = [[(250.0, 130.0), (320.0, 130.0), (320.0, 110.0), (390.0, 110.0)], [(200.0, 190.0), (200.0, 260.0), (260.0, 300.0), (330.0, 300.0)], [(470.0, 170.0), (470.0, 240.0), (440.0, 290.0), (410.0, 300.0)]];
            for p in paths {
                let pts = p.map(|(x, y)| box_.min + Vec2::new(x, y));
                let curve: Vec<Pos2> = (0..=40).map(|i| {
                    let s = i as f32 / 40.0;
                    let u = 1.0 - s;
                    (pts[0].to_vec2() * u * u * u + pts[1].to_vec2() * 3.0 * u * u * s + pts[2].to_vec2() * 3.0 * u * s * s + pts[3].to_vec2() * s * s * s).to_pos2()
                }).collect();
                ui.painter().add(egui::Shape::line(curve.clone(), Stroke::new(7.0, MAGENTA.gamma_multiply(0.14 * alpha))));
                let offset = (time / 1.2).fract() * 14.0;
                ui.painter().extend(egui::Shape::dashed_line_with_offset(&curve, Stroke::new(2.0, MAGENTA.gamma_multiply(alpha)), &[8.0], &[6.0], 14.0 - offset));
            }
            term(ui, at(50.0, 60.0, 200.0, 130.0), CRIMSON, "agent-1", &[("$ claude", false), ("reading notes…", true)], None, None, alpha);
            term(ui, at(390.0, 40.0, 200.0, 130.0), VIOLET, "agent-2", &[("$ codex", false), ("writing results…", true)], None, None, alpha);
            note(ui, at(330.0, 260.0, 150.0, 80.0), &["Click to edit..."], alpha);
        }
        _ => {
            // .ork-ob-app: a sidebar of six workspaces in darker glass (the first lit after 400 ms), two terminals fading in.
            let aside = at(0.0, 0.0, 190.0, 400.0);
            ui.painter().rect_filled(aside.shrink(1.0), CornerRadius { nw: 15, sw: 15, ne: 0, se: 0 }, GROUND.gamma_multiply(0.55 * alpha));
            ui.painter().vline(aside.right() - 0.5, aside.shrink(1.0).y_range(), Stroke::new(1.0, RIM.gamma_multiply(0.45 * alpha)));
            draw::text(ui, aside.left() + 16.0, aside.top() + 16.0, 14.0, "WORKSPACES", sans(10.0, 600.0).spacing(0.25), LAVENDER.gamma_multiply(0.75 * alpha), Align2::LEFT_TOP, None);
            let rows = [("📦", "Backend API", 5), ("🌐", "Website", 3), ("📱", "Mobile App", 4), ("🧪", "Experiments", 2), ("⚙️", "Infrastructure", 3), ("🎨", "Design System", 2)];
            let mut y = aside.top() + 16.0 + 14.0 + 8.0 + 3.0;
            for (i, (glyph, name, count)) in rows.iter().enumerate() {
                let row = Rect::from_min_size(Pos2::new(aside.left() + 10.0, y), Vec2::new(170.0, 26.0));
                if i == 0 {
                    let lit = ((time - 0.4) / 0.85).clamp(0.0, 1.0) * alpha;
                    draw::rounded(ui, row, 6.0, MAGENTA.gamma_multiply(0.18 * lit), Stroke::new(1.0, MAGENTA.gamma_multiply(0.5 * lit)));
                }
                let mid = row.center().y - 7.7;
                draw::text(ui, row.left() + 7.0, mid, 15.4, glyph, sans(11.0, 400.0), Color32::WHITE.gamma_multiply(alpha), Align2::LEFT_TOP, None);
                draw::text(ui, row.left() + 7.0 + 15.0 + 7.0, mid, 15.4, name, sans(11.0, 400.0), Color32::WHITE.gamma_multiply(0.92 * alpha), Align2::LEFT_TOP, None);
                draw::text(ui, row.right() - 7.0, mid, 15.4, &count.to_string(), sans(11.0, 400.0), LAVENDER.gamma_multiply(0.7 * alpha), Align2::RIGHT_TOP, None);
                y += 26.0 + 3.0;
            }
            let d = ((time - 0.5) / 0.4).clamp(0.0, 1.0);
            let e = ((time - 0.7) / 0.4).clamp(0.0, 1.0);
            term(ui, at(220.0, 50.0, 250.0, 140.0), VIOLET, "agent-1", &[("$ npm run dev", false), ("Listening on :3000", true)], None, None, alpha * d);
            term(ui, at(350.0, 220.0, 250.0, 140.0), CRIMSON, "agent-2", &[("$ cargo test", false), ("test result: ok. 12 passed", true)], None, None, alpha * e);
        }
    }
}

pub fn show(app: &mut App, ui: &egui::Ui) {
    let en = app.texts.english as usize;
    let now = ui.input(|i| i.time);
    let intro = &app.shell.intro;
    let (index, from, since) = (intro.index, intro.from, intro.since);
    let time = (now - since) as f32;
    let mut go = None;
    let mut done = false;
    let window = ui.ctx().content_rect();
    let (p, pic) = layout(window);
    // Own (owner request 2026-11-20, BUGS #124): the window still moves, and its buttons show and work, over the slides.
    dialog::shown(ui, Id::unique("ork-onboarding"), Order::Tooltip, window.width(), GROUND, Some(crate::theme::ORKESTRI.fg), |ui, _| {
        // The glows: the slide before fades out as the new one fades in (1000 ms, ease-in-out).
        let glow = texture(&mut app.shell.intro.glow, ui, "ork-intro-glow", [128, 128], |x, y| {
            let d = Vec2::new(x as f32 - 63.5, y as f32 - 63.5).length() / 64.0;
            Color32::from_white_alpha((falloff(d) * 255.0).round() as u8)
        });
        let k = super::bezier(0.42, 0.0, 0.58, 1.0, time.min(1.0));
        let shown = if from == index { vec![(index, 1.0)] } else { vec![(from, 1.0 - k), (index, k)] };
        for (slide, fade) in shown {
            for (at, r, colour, strength) in glows(slide, window, pic) {
                ui.painter().image(glow.id(), Rect::from_center_size(at, Vec2::splat(2.0 * r)), Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)), colour.gamma_multiply(strength * fade));
            }
        }
        // The dots, 18 apart, drifting 180 x 90 in 40 s, faded out from 30% to 85% of the height.
        let drift = ((now / 40.0).fract() as f32) * Vec2::new(180.0, 90.0);
        let mut y = window.top() + drift.y % 18.0 - 18.0;
        while y < window.bottom() {
            let f = (y - window.top()) / window.height();
            let mask = 1.0 - ((f - 0.3) / 0.55).clamp(0.0, 1.0);
            if mask > 0.0 {
                let mut x = window.left() + drift.x % 18.0 - 18.0;
                while x < window.right() {
                    ui.painter().circle_filled(Pos2::new(x, y), 1.3, LAVENDER.gamma_multiply(0.09 * mask));
                    x += 18.0;
                }
            }
            y += 18.0;
        }
        // The slide: its content fades in (500 ms). The picture is laid out at 640 x 400 and shrunk with the window.
        let alpha = super::bezier(0.42, 0.0, 0.58, 1.0, (time / 0.5).min(1.0));
        let centre = window.center().x;
        let base = Rect::from_min_size(Pos2::new(centre - 320.0, pic.top()), Vec2::new(640.0, 400.0));
        if p < 1.0 {
            let anchor = Vec2::new(centre, pic.top());
            ui.with_visual_transform(TSTransform::new(anchor * (1.0 - p), p), |ui| picture(app, ui, base, index, time, alpha));
        } else {
            picture(app, ui, base, index, time, alpha);
        }
        let (title, lines) = SLIDES[en][index];
        let mut y = pic.bottom() + 24.0;
        draw::text(ui, centre, y, 31.85, title, sans(22.75, 600.0), Color32::WHITE.gamma_multiply(alpha), Align2::CENTER_TOP, None);
        y += 31.85 + 14.0;
        for line in lines {
            draw::text(ui, centre, y, 19.5, line, sans(15.0, 400.0), LAVENDER.gamma_multiply(alpha), Align2::CENTER_TOP, None);
            y += 19.5;
        }
        if index == 2 {
            // .ork-onboarding-note: 14 under the lines, an info glyph of 12 and the line, in a thin box.
            let text = NOTE[en];
            let w = 10.0 + 12.0 + 6.0 + draw::width(ui, text, sans(11.0, 400.0)) + 10.0 + 2.0;
            let r = Rect::from_min_size(Pos2::new(centre - w / 2.0, y + 14.0), Vec2::new(w, 15.4 + 12.0));
            draw::rounded(ui, r, 8.0, GROUND.gamma_multiply(0.5 * alpha), Stroke::new(1.0, RIM.gamma_multiply(0.5 * alpha)));
            app.glyphs.paint(ui, "info", Pos2::new(r.left() + 11.0, r.center().y - 6.0), 12.0, 2.0, LAVENDER.gamma_multiply(alpha));
            draw::text(ui, r.left() + 11.0 + 12.0 + 6.0, r.top() + 6.0, 15.4, text, sans(11.0, 400.0), LAVENDER.gamma_multiply(alpha), Align2::LEFT_TOP, None);
        }
        // The button: a neon pill, crimson to magenta, white 11.5/500, glowing more under the pointer; the dots under it.
        let label = if index == 3 { BEGIN[en] } else { app.texts.get("continue") };
        let font = sans(11.5, 500.0);
        let w = draw::width(ui, label, font) + 52.0;
        let button = Rect::from_min_size(Pos2::new(centre - w / 2.0, pic.bottom() + 174.25), Vec2::new(w, 32.5));
        let r = ui.interact(button, Id::unique("ork-onboarding-go"), Sense::click());
        let hover = ui.ctx().animate_bool_with_time(r.id, r.hovered(), 0.15);
        halo(ui, button, 16.25, 0, (14.0 + 14.0 * hover) as u8, MAGENTA.gamma_multiply((0.3 + 0.35 * hover) * alpha));
        let pill = texture(&mut app.shell.intro.pill, ui, "ork-intro-pill", [64, 1], |x, _| mix(CRIMSON, PILL_END, x as f32 / 63.0));
        let shape = egui::epaint::RectShape::filled(button, draw::radius_of(16.25), Color32::WHITE.gamma_multiply(alpha)).with_texture(pill.id(), Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)));
        ui.painter().add(shape);
        draw::text(ui, centre, button.top() + 8.2, 16.1, label, font, Color32::WHITE.gamma_multiply(alpha), Align2::CENTER_TOP, None);
        if r.clicked() {
            if index == 3 { done = true } else { go = Some(index + 1) }
        }
        for dot in 0..4 {
            let cell = Rect::from_min_size(Pos2::new(centre - 2.0 * 22.8 + dot as f32 * 22.8, button.bottom() + 12.0), Vec2::splat(22.8));
            if ui.interact(cell, Id::unique(("ork-onboarding-dot", dot)), Sense::click()).clicked() {
                go = Some(dot);
            }
            let lit = ui.ctx().animate_bool_with_time(Id::unique(("ork-onboarding-lit", dot)), dot == index, 0.3);
            ui.painter().circle_filled(cell.center(), 3.5, mix(LAVENDER.gamma_multiply(0.4), MAGENTA, lit));
        }
        ui.ctx().request_repaint();
        window.height()
    });
    if let Some(next) = go.filter(|n| *n != index) {
        let intro = &mut app.shell.intro;
        intro.from = intro.index;
        intro.index = next;
        intro.since = now;
    }
    if done {
        let _ = app.store.complete_onboarding(true);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn luminance(c: Color32) -> f32 {
        let lin = |v: u8| {
            let v = v as f32 / 255.0;
            if v <= 0.04045 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) }
        };
        0.2126 * lin(c.r()) + 0.7152 * lin(c.g()) + 0.0722 * lin(c.b())
    }

    fn contrast(a: Color32, b: Color32) -> f32 {
        let (la, lb) = (luminance(a), luminance(b));
        (la.max(lb) + 0.05) / (la.min(lb) + 0.05)
    }

    #[test]
    fn the_text_reads_on_every_slide_and_window() {
        // The ground under the title and the lines (the glows laid over it as they are painted), at 4.5:1 or better for
        // the lavender lines and 7:1 for the white title, on a small, the usual and a big window.
        for size in [Vec2::new(900.0, 600.0), Vec2::new(1280.0, 800.0), Vec2::new(1920.0, 1080.0)] {
            let window = Rect::from_min_size(Pos2::ZERO, size);
            let (_, pic) = layout(window);
            for slide in 0..4 {
                for row in 0..12 {
                    for col in 0..=34 {
                        let at = Pos2::new(window.center().x - 340.0 + col as f32 * 20.0, pic.bottom() + 24.0 + row as f32 * 9.0);
                        let ground = glows(slide, window, pic).iter().fold(GROUND, |c, (centre, r, colour, s)| c.lerp_to_gamma(*colour, s * falloff(centre.distance(at) / r)));
                        assert!(contrast(LAVENDER, ground) >= 4.5, "{size:?} slide {slide} at {at:?}: {ground:?}");
                        assert!(contrast(Color32::WHITE, ground) >= 7.0, "{size:?} slide {slide} at {at:?}");
                    }
                }
            }
        }
        // The button's white label along its gradient.
        for x in 0..=10 {
            assert!(contrast(Color32::WHITE, mix(CRIMSON, PILL_END, x as f32 / 10.0)) >= 4.5);
        }
    }

    #[test]
    fn the_block_fits_any_window() {
        // The picture keeps its size down to 680 high (a maximised window on 1080p at 150%), then shrinks; the dots'
        // foot stays inside the window.
        for h in [600.0, 650.0, 680.0, 688.0, 800.0, 1080.0, 1440.0] {
            let window = Rect::from_min_size(Pos2::ZERO, Vec2::new(1280.0, h));
            let (p, pic) = layout(window);
            assert_eq!(p == 1.0, h >= 680.0, "{h}");
            let dots = pic.bottom() + 174.25 + 32.5 + 12.0 + 22.8;
            assert!(pic.top() >= 12.0 && dots <= h - 12.0, "{h}: {pic:?} {dots}");
            // Centred: as much room above the picture as under the dots (but for the 14 the dots keep from the foot).
            assert!((pic.top() - (h - dots - 14.0)).abs() < 1.0 || pic.top() == 12.0, "{h}");
        }
    }
}
