// The setup's manifest and icon as the app's (crates/app/build.rs), the version of version.json, the mascot of
// its window, and the packed app it installs: every file under ORK_SETUP_PAYLOAD (tools/pack.ps1 sets it to
// dist/orkestri) as include_bytes!.
// Without it the setup builds empty (cargo test) and refuses to install.
use std::{env, fs, path::Path};

include!("../app/icon_res.rs");

fn files(dir: &Path, out: &mut Vec<std::path::PathBuf>) {
    for entry in fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() { files(&path, out) } else { out.push(path) }
    }
}

fn main() {
    // Own (BUGS #353): the manifest and the icon resource are Windows' own (MSVC linker arguments).
    let windows = env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows");
    if windows { println!("cargo:rustc-link-arg=/MANIFEST:EMBED"); }
    if windows { println!("cargo:rustc-link-arg=/MANIFESTDEPENDENCY:type='win32' name='Microsoft.Windows.Common-Controls' version='6.0.0.0' processorArchitecture='*' publicKeyToken='6595b64144ccf1df' language='*'"); }
    let rs = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let out = Path::new(&env::var("OUT_DIR").unwrap()).to_path_buf();
    let ico = Path::new(env!("CARGO_MANIFEST_DIR")).join("../app/assets/orkestri.ico");
    let package = rs.join("version.json");
    println!("cargo:rerun-if-changed={}", ico.display());
    println!("cargo:rerun-if-changed={}", package.display());
    fs::write(out.join("setup.res"), icon_res(&fs::read(&ico).unwrap())).unwrap();
    if windows { println!("cargo:rustc-link-arg={}", out.join("setup.res").display()); }
    let package = fs::read_to_string(package).unwrap();
    let version = package.split("\"version\"").nth(1).unwrap().split('"').nth(1).unwrap();
    println!("cargo:rustc-env=ORK_VERSION={version}");

    // The window's mascot (paint.rs): orkestri-artwork.png made 216 wide once (it is drawn at most 104 x 2 px high), each
    // pixel the average of those under it, premultiplied RGBA after its width and height (u32 each).
    let art = rs.join("crates/app/assets/orkestri-artwork.png");
    println!("cargo:rerun-if-changed={}", art.display());
    let mut png = png::Decoder::new(std::io::BufReader::new(fs::File::open(&art).unwrap())).read_info().unwrap();
    let mut rgba = vec![0; png.output_buffer_size().unwrap()];
    let info = png.next_frame(&mut rgba).unwrap();
    assert_eq!((info.color_type, info.bit_depth), (png::ColorType::Rgba, png::BitDepth::Eight));
    let (sw, sh) = (info.width as usize, info.height as usize);
    let (w, h) = (216, 216 * sh / sw);
    let mut small = [w as u32, h as u32].map(u32::to_le_bytes).concat();
    for y in 0..h {
        for x in 0..w {
            let mut sum = [0f64; 4];
            let (ys, xs) = (y * sh / h..(y + 1) * sh / h, x * sw / w..(x + 1) * sw / w);
            for sy in ys.clone() {
                for sx in xs.clone() {
                    let p = &rgba[(sy * sw + sx) * 4..][..4];
                    let a = p[3] as f64 / 255.0;
                    sum = [sum[0] + p[0] as f64 * a, sum[1] + p[1] as f64 * a, sum[2] + p[2] as f64 * a, sum[3] + p[3] as f64];
                }
            }
            let n = (ys.len() * xs.len()) as f64;
            small.extend(sum.map(|v| (v / n).round() as u8));
        }
    }
    fs::write(out.join("art.rgba"), small).unwrap();

    println!("cargo:rerun-if-env-changed=ORK_SETUP_PAYLOAD");
    let mut list = String::from("pub static FILES: &[(&str, &[u8])] = &[\n");
    if let Some(dir) = env::var_os("ORK_SETUP_PAYLOAD") {
        let dir = Path::new(&dir).canonicalize().unwrap();
        println!("cargo:rerun-if-changed={}", dir.display());
        let mut all = vec![];
        files(&dir, &mut all);
        for file in all {
            let name = file.strip_prefix(&dir).unwrap().display().to_string();
            list += &format!("    (r\"{name}\", include_bytes!(r\"{}\")),\n", file.display());
        }
    }
    fs::write(out.join("payload.rs"), list + "];\n").unwrap();
}
