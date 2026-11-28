//! Own (owner request 2026-11-19): the release side of updates.rs, for tools/release.ps1.
//!   ork-release keygen <private.key> <public.pem>   the Ed25519 pair, PEM as Node exports it (made once)
//!   ork-release pack <payload> <out> <version> <private.key> <notes.md> <notes.pt-BR.md>
//!                                                   orkestri-<version>.tgz and the signed latest.json the app checks
//!   ork-release pack-file <file> <out> <version> <private.key> <notes.md> <notes.pt-BR.md>
//!                                                   the signed latest-linux.json of the Linux AppImage (BUGS #353)
//! The private key is only read from its file, never printed.
use ork_desktop::updates;
use std::path::Path;

fn main() {
    if let Err(e) = run(&std::env::args().skip(1).collect::<Vec<_>>()) {
        eprintln!("ork-release: {e}");
        std::process::exit(1);
    }
}

fn run(args: &[String]) -> Result<(), String> {
    let read = |p: &str| std::fs::read_to_string(p).map_err(|e| format!("{p}: {e}"));
    match args.iter().map(String::as_str).collect::<Vec<_>>()[..] {
        ["keygen", private, public] => {
            if Path::new(private).exists() {
                return Err(format!("{private} exists: the release key is made once (the installed apps trust only it)"));
            }
            let mut secret = [0u8; 32];
            getrandom::fill(&mut secret).map_err(|e| e.to_string())?;
            let (public_pem, private_pem) = updates::pem_pair(secret);
            std::fs::write(private, private_pem).map_err(|e| format!("{private}: {e}"))?;
            std::fs::write(public, public_pem).map_err(|e| format!("{public}: {e}"))?;
            println!("private key: {private}\npublic key: {public}");
            Ok(())
        }
        ["pack", payload, out, version, key, notes, notes_pt] => {
            let manifest = updates::pack(Path::new(payload), Path::new(out), version, &read(key)?, &["."], &[], read(notes)?.trim(), read(notes_pt)?.trim()).map_err(|e| e.message)?;
            // A release the installed apps would refuse never leaves here: it must verify with the key built into them.
            let latest: serde_json::Value = serde_json::from_str(&read(&format!("{out}/latest.json"))?).map_err(|e| e.to_string())?;
            updates::read_manifest(&latest, &updates::PUBLIC_KEY.into()).map_err(|e| format!("{} (signed with a key the app does not carry)", e.message))?;
            println!("{manifest}");
            Ok(())
        }
        ["pack-file", file, out, version, key, notes, notes_pt] => {
            let manifest = updates::pack_file(Path::new(file), Path::new(out), version, &read(key)?, read(notes)?.trim(), read(notes_pt)?.trim()).map_err(|e| e.message)?;
            let latest: serde_json::Value = serde_json::from_str(&read(&format!("{out}/latest-linux.json"))?).map_err(|e| e.to_string())?;
            updates::read_manifest(&latest, &updates::PUBLIC_KEY.into()).map_err(|e| format!("{} (signed with a key the app does not carry)", e.message))?;
            println!("{manifest}");
            Ok(())
        }
        _ => Err("usage: ork-release keygen <private.key> <public.pem> | pack <payload> <out> <version> <private.key> <notes.md> <notes.pt-BR.md>".into()),
    }
}
