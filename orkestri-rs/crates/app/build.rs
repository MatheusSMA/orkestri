// The glyphs of third-party/lucide/glyphs.txt (the Electron app's icons.jsx table), embedded: one (name, svg) pair each.
use std::{env, fs, path::Path};

include!("icon_res.rs");

fn main() {
    // Own (BUGS #353): the manifest and the icon resource are Windows' own (MSVC linker arguments).
    let windows = env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows");
    // Own (owner request 2026-11-25, BUGS #264): Orkestri's own Google OAuth client ("Desktop app", whose secret Google
    // does not count as a secret), from a file outside every repository, built in so "Entrar com Google" only opens the
    // browser. A build without the file keeps the paste-your-own-client box.
    let google = std::env::var_os("USERPROFILE").or_else(|| std::env::var_os("HOME")).map(|h| std::path::Path::new(&h).join(".orkestri").join("google-oauth.json"));
    if let Some(file) = &google {
        println!("cargo:rerun-if-changed={}", file.display());
        // A tiny JSON read by hand (build.rs has no serde): the two values after their keys.
        let text = std::fs::read_to_string(file).unwrap_or_default();
        let value = |key: &str| text.split(&format!("\"{key}\"")).nth(1).and_then(|r| r.split('"').nth(1)).map(str::to_owned);
        if let (Some(id), Some(secret)) = (value("client_id"), value("client_secret")) {
            println!("cargo:rustc-env=ORK_GOOGLE_CLIENT_ID={id}");
            println!("cargo:rustc-env=ORK_GOOGLE_CLIENT_SECRET={secret}");
        }
    }
    // The quit question (TaskDialogIndirect, with its "don't ask again" box) lives in the common controls 6 only: the
    // executable asks for them in its manifest, as Electron's does.
    if windows { println!("cargo:rustc-link-arg=/MANIFEST:EMBED"); }
    if windows { println!("cargo:rustc-link-arg=/MANIFESTDEPENDENCY:type='win32' name='Microsoft.Windows.Common-Controls' version='6.0.0.0' processorArchitecture='*' publicKeyToken='6595b64144ccf1df' language='*'"); }
    // The Orkestri icon package.cjs gives the Electron exe (a copy in assets/), as the executable's icon resource.
    let ico = Path::new(env!("CARGO_MANIFEST_DIR")).join("assets/orkestri.ico");
    println!("cargo:rerun-if-changed={}", ico.display());
    let res = Path::new(&env::var("OUT_DIR").unwrap()).join("orkestri.res");
    fs::write(&res, icon_res(&fs::read(&ico).unwrap())).unwrap();
    if windows { println!("cargo:rustc-link-arg={}", res.display()); }
    let lucide = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../third-party/lucide");
    let table = fs::read_to_string(lucide.join("glyphs.txt")).unwrap();
    println!("cargo:rerun-if-changed={}", lucide.join("glyphs.txt").display());
    let mut out = String::from("pub static GLYPHS: &[(&str, &str)] = &[\n");
    for (name, file) in table.lines().filter(|l| !l.starts_with('#')).filter_map(|l| l.split_once(' ')) {
        let path = lucide.join("icons").join(file);
        out += &format!("    (\"{name}\", include_str!(r\"{}\")),\n", path.canonicalize().unwrap().display());
    }
    // Own (owner request 2026-11-18): Lucide 0.468 glyphs the page's table lacks, for the text block's bar.
    for (name, inner) in [
        ("underline", r#"<path d="M6 4v6a6 6 0 0 0 12 0V4" /><line x1="4" x2="20" y1="20" y2="20" />"#),
        ("remove-formatting", r#"<path d="M4 7V4h16v3" /><path d="M5 20h6" /><path d="M13 4 8 20" /><path d="m15 15 5 5" /><path d="m20 15-5 5" />"#),
        // The composer's `@` menu (owner, 2026-11-18): Novo Portal de Dispositivo, Notificações, Usar computador.
        ("smartphone", r#"<rect width="14" height="20" x="5" y="2" rx="2" ry="2" /><path d="M12 18h.01" />"#),
        ("bell-dot", r#"<path d="M10.268 21a2 2 0 0 0 3.464 0" /><path d="M13.916 2.314A6 6 0 0 0 6 8c0 4.499-1.411 5.956-2.74 7.327A1 1 0 0 0 4 17h16a1 1 0 0 0 .74-1.673 9 9 0 0 1-.585-.665" /><circle cx="18" cy="8" r="3" />"#),
        ("mouse-pointer-click", r#"<path d="M14 4.1 12 6" /><path d="m5.1 8-2.9-.8" /><path d="m6 12-1.9 2" /><path d="M7.2 2.2 8 5.1" /><path d="M9.037 9.69a.498.498 0 0 1 .653-.653l11 4.5a.5.5 0 0 1-.074.949l-4.349 1.041a1 1 0 0 0-.74.739l-1.04 4.35a.5.5 0 0 1-.95.074z" />"#),
        // Settings > Terminal and the settings tabs (owner, 2026-11-18, BUGS #45).
        ("bot", r#"<path d="M12 8V4H8" /><rect width="16" height="12" x="4" y="8" rx="2" /><path d="M2 14h2" /><path d="M20 14h2" /><path d="M15 13v2" /><path d="M9 13v2" />"#),
        ("keyboard", r#"<path d="M10 8h.01" /><path d="M12 12h.01" /><path d="M14 8h.01" /><path d="M16 12h.01" /><path d="M18 8h.01" /><path d="M6 8h.01" /><path d="M7 16h10" /><path d="M8 12h.01" /><rect width="20" height="16" x="2" y="4" rx="2" />"#),
        ("waypoints", r#"<circle cx="12" cy="4.5" r="2.5" /><path d="m10.2 6.3-3.9 3.9" /><circle cx="4.5" cy="12" r="2.5" /><path d="M7 12h10" /><circle cx="19.5" cy="12" r="2.5" /><path d="m13.8 17.7 3.9-3.9" /><circle cx="12" cy="19.5" r="2.5" />"#),
        ("chevron-up", r#"<path d="m18 15-6-6-6 6" />"#),
        // The text size of the Jupyter cells (owner, 2026-11-20, BUGS #114), beside the table's a-arrow-up.
        ("a-arrow-down", r#"<path d="M3.5 13h6" /><path d="m2 16 4.5-9 4.5 9" /><path d="M18 7v9" /><path d="m14 12 4 4 4-4" />"#),
        ("rotate-ccw", r#"<path d="M3 12a9 9 0 1 0 9-9 9.75 9.75 0 0 0-6.74 2.74L3 8" /><path d="M3 3v5h5" />"#),
        ("circle-check", r#"<circle cx="12" cy="12" r="10" /><path d="m9 12 2 2 4-4" />"#),
        // A picture card the agents put their new pictures in (owner, 2026-12-08, BUGS #525).
        // The person's rows of the chat view's Terminal look (owner, 2026-12-16, BUGS #563).
        ("user", r#"<path d="M19 21v-2a4 4 0 0 0-4-4H9a4 4 0 0 0-4 4v2" /><circle cx="12" cy="7" r="4" />"#),
        ("pin", r#"<path d="M12 17v5" /><path d="M9 10.76a2 2 0 0 1-1.11 1.79l-1.78.9A2 2 0 0 0 5 15.24V16a1 1 0 0 0 1 1h12a1 1 0 0 0 1-1v-.76a2 2 0 0 0-1.11-1.79l-1.78-.9A2 2 0 0 1 15 10.76V7a1 1 0 0 1 1-1 2 2 0 0 0 0-4H8a2 2 0 0 0 0 4 1 1 0 0 1 1 1z" />"#),
        // Modules (owner, 2026-11-19, BUGS #60).
        ("blocks", r#"<rect width="7" height="7" x="14" y="3" rx="1" /><path d="M10 21V8a1 1 0 0 0-1-1H4a1 1 0 0 0-1 1v12a1 1 0 0 0 1 1h12a1 1 0 0 0 1-1v-5a1 1 0 0 0-1-1H3" />"#),
        // The store's sidebar row (owner, 2026-11-19, BUGS #62).
        ("store", r#"<path d="M15 21v-5a1 1 0 0 0-1-1h-4a1 1 0 0 0-1 1v5" /><path d="M17.774 10.31a1.12 1.12 0 0 0-1.549 0 2.5 2.5 0 0 1-3.451 0 1.12 1.12 0 0 0-1.548 0 2.5 2.5 0 0 1-3.452 0 1.12 1.12 0 0 0-1.549 0 2.5 2.5 0 0 1-3.77-3.248l2.889-4.184A2 2 0 0 1 7 2h10a2 2 0 0 1 1.653.873l2.895 4.192a2.5 2.5 0 0 1-3.774 3.244" /><path d="M4 10.95V19a2 2 0 0 0 2 2h12a2 2 0 0 0 2-2v-8.05" />"#),
        // Notebook cells (owner, 2026-11-19, BUGS #75): Run, Run pipeline, Import notebook.
        ("play", r#"<polygon points="6 3 20 12 6 21 6 3" />"#),
        ("fast-forward", r#"<polygon points="13 19 22 12 13 5 13 19" /><polygon points="2 19 11 12 2 5 2 19" />"#),
        ("file-input", r#"<path d="M4 22h14a2 2 0 0 0 2-2V7l-5-5H6a2 2 0 0 0-2 2v4" /><path d="M14 2v4a2 2 0 0 0 2 2h4" /><path d="M2 15h10" /><path d="m9 18 3-3-3-3" />"#),
        // The `@` tool of an extension's terminal card (owner, 2026-11-20, BUGS #105).
        ("at-sign", r#"<circle cx="12" cy="12" r="4" /><path d="M16 8v5a3 3 0 0 0 6 0v-1a10 10 0 1 0-4 8" />"#),
        // The Git card's Commit (owner, 2026-11-25, BUGS #245) and the API client's auth (BUGS #244).
        ("git-commit-horizontal", r#"<circle cx="12" cy="12" r="3" /><line x1="3" x2="9" y1="12" y2="12" /><line x1="15" x2="21" y1="12" y2="12" />"#),
        ("key-round", r#"<path d="M2.586 17.414A2 2 0 0 0 2 18.828V21a1 1 0 0 0 1 1h3a1 1 0 0 0 1-1v-1a1 1 0 0 1 1-1h1a1 1 0 0 0 1-1v-1a1 1 0 0 1 1-1h.172a2 2 0 0 0 1.414-.586l.814-.814a6.5 6.5 0 1 0-4-4z" /><circle cx="16.5" cy="7.5" r=".5" fill="currentColor" />"#),
        // Own (owner request 2026-11-30): the Esboço card (a native Excalidraw): its glyph and tools.
        ("shapes", r#"<path d="M8.3 10a.7.7 0 0 1-.626-1.079L11.4 3a.7.7 0 0 1 1.198-.043L16.3 8.9a.7.7 0 0 1-.572 1.1Z" /><rect x="3" y="14" width="7" height="7" rx="1" /><circle cx="17.5" cy="17.5" r="3.5" />"#),
        ("diamond", r#"<path d="M2.7 10.3a2.41 2.41 0 0 0 0 3.41l7.59 7.59a2.41 2.41 0 0 0 3.41 0l7.59-7.59a2.41 2.41 0 0 0 0-3.41l-7.59-7.59a2.41 2.41 0 0 0-3.41 0Z" />"#),
        ("eraser", r#"<path d="m7 21-4.3-4.3c-1-1-1-2.5 0-3.4l9.6-9.6c1-1 2.5-1 3.4 0l5.6 5.6c1 1 1 2.5 0 3.4L13 21" /><path d="M22 21H7" /><path d="m5 11 9 9" />"#),
        // The blocks of a note (owner, 2026-12-22, BUGS #629).
        ("heading-1", r#"<path d="M4 12h8" /><path d="M4 18V6" /><path d="M12 18V6" /><path d="m17 12 3-2v8" />"#),
        ("heading-3", r#"<path d="M4 12h8" /><path d="M4 18V6" /><path d="M12 18V6" /><path d="M17.5 10.5c1.7-1 3.5 0 3.5 1.5a2 2 0 0 1-2 2" /><path d="M17 17.5c2 1.5 4 .3 4-1.5a2 2 0 0 0-2-2" />"#),
        ("list-ordered", r#"<path d="M10 12h11" /><path d="M10 18h11" /><path d="M10 6h11" /><path d="M4 10h2" /><path d="M4 6h1v4" /><path d="M6 18H4c0-1 2-2 2-3s-1-1.5-2-1" />"#),
        ("text-quote", r#"<path d="M17 6H3" /><path d="M21 12H8" /><path d="M21 18H8" /><path d="M3 12v6" />"#),
        ("grip-vertical", r#"<circle cx="9" cy="12" r="1" /><circle cx="9" cy="5" r="1" /><circle cx="9" cy="19" r="1" /><circle cx="15" cy="12" r="1" /><circle cx="15" cy="5" r="1" /><circle cx="15" cy="19" r="1" />"#),
        ("paint-bucket", r#"<path d="m19 11-8-8-8.6 8.6a2 2 0 0 0 0 2.8l5.2 5.2c.8.8 2 .8 2.8 0L19 11Z" /><path d="m5 2 5 5" /><path d="M2 13h15" /><path d="M22 20a2 2 0 1 1-4 0c0-1.6 1.7-2.4 2-4 .3 1.6 2 2.4 2 4Z" />"#),
        ("undo-2", r#"<path d="M9 14 4 9l5-5" /><path d="M4 9h10.5a5.5 5.5 0 0 1 5.5 5.5a5.5 5.5 0 0 1-5.5 5.5H11" />"#),
    ] {
        out += &format!("    (\"{name}\", r##\"<svg viewBox=\"0 0 24 24\" fill=\"none\" stroke=\"currentColor\">{inner}</svg>\"##),\n");
    }
    // Own (owner request 2026-11-27, BUGS #342, #355): the agents' own logos (lobehub/icons, MIT; the marks are their makers';
    // Claude Code as its pixel mascot),
    // filled, tinted with the terminal's colour where they are painted.
    for (name, d) in [
        ("agent-claude", "M4 5h16v10H4zM6 7h2v3H6zM16 7h2v3h-2zM0 9h4v3H0zM20 9h4v3h-4zM5 15h2v4H5zM9 15h2v4H9zM13 15h2v4h-2zM17 15h2v4h-2z"),
        ("agent-codex", "M8.086.457a6.105 6.105 0 013.046-.415c1.333.153 2.521.72 3.564 1.7a.117.117 0 00.107.029c1.408-.346 2.762-.224 4.061.366l.063.03.154.076c1.357.703 2.33 1.77 2.918 3.198.278.679.418 1.388.421 2.126a5.655 5.655 0 01-.18 1.631.167.167 0 00.04.155 5.982 5.982 0 011.578 2.891c.385 1.901-.01 3.615-1.183 5.14l-.182.22a6.063 6.063 0 01-2.934 1.851.162.162 0 00-.108.102c-.255.736-.511 1.364-.987 1.992-1.199 1.582-2.962 2.462-4.948 2.451-1.583-.008-2.986-.587-4.21-1.736a.145.145 0 00-.14-.032c-.518.167-1.04.191-1.604.185a5.924 5.924 0 01-2.595-.622 6.058 6.058 0 01-2.146-1.781c-.203-.269-.404-.522-.551-.821a7.74 7.74 0 01-.495-1.283 6.11 6.11 0 01-.017-3.064.166.166 0 00.008-.074.115.115 0 00-.037-.064 5.958 5.958 0 01-1.38-2.202 5.196 5.196 0 01-.333-1.589 6.915 6.915 0 01.188-2.132c.45-1.484 1.309-2.648 2.577-3.493.282-.188.55-.334.802-.438.286-.12.573-.22.861-.304a.129.129 0 00.087-.087A6.016 6.016 0 015.635 2.31C6.315 1.464 7.132.846 8.086.457zm-.804 7.85a.848.848 0 00-1.473.842l1.694 2.965-1.688 2.848a.849.849 0 001.46.864l1.94-3.272a.849.849 0 00.007-.854l-1.94-3.393zm5.446 6.24a.849.849 0 000 1.695h4.848a.849.849 0 000-1.696h-4.848z"),
        ("agent-antigravity", "M21.751 22.607c1.34 1.005 3.35.335 1.508-1.508C17.73 15.74 18.904 1 12.037 1 5.17 1 6.342 15.74.815 21.1c-2.01 2.009.167 2.511 1.507 1.506 5.192-3.517 4.857-9.714 9.715-9.714 4.857 0 4.522 6.197 9.714 9.715z"),
    ] {
        out += &format!("    (\"{name}\", r##\"<svg viewBox=\"0 0 24 24\" fill=\"currentColor\" stroke=\"none\"><path fill-rule=\"evenodd\" d=\"{d}\" /></svg>\"##),\n");
    }
    out += "];\n";
    fs::write(Path::new(&env::var("OUT_DIR").unwrap()).join("glyphs.rs"), out).unwrap();
}
