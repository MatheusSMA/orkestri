//! `ext-pack <extensions folder> <out folder> <key file>`: packs every extension of the folder into
//! `<out>/packages/<id>-<version>.zip` and writes `<out>/index.json` with each package's sha256 and its signature by the
//! publisher's key (the key file holds the 32-byte ed25519 secret in base64; a missing file gets a new key). What the
//! registry's CI and a publisher run; also the local index of the tests. Nothing is uploaded.
use base64::Engine as _;
use serde_json::json;
use std::path::Path;

fn main() -> Result<(), String> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let [src, out, key_file] = args.as_slice() else { return Err("usage: ext-pack <extensions folder> <out folder> <key file>".into()) };
    let b64 = base64::engine::general_purpose::STANDARD;
    let secret: [u8; 32] = match std::fs::read_to_string(key_file) {
        Ok(text) => b64.decode(text.trim()).ok().and_then(|k| k.try_into().ok()).ok_or("the key file must hold 32 bytes in base64")?,
        Err(_) => {
            // ponytail: 232 random bits from two v4 uuids (getrandom underneath); a key generator of its own if keys are made here for real.
            let secret: [u8; 32] = *uuid::Uuid::new_v4().as_bytes().iter().chain(uuid::Uuid::new_v4().as_bytes()).copied().collect::<Vec<_>>().first_chunk().unwrap();
            std::fs::write(key_file, b64.encode(secret)).map_err(|e| e.to_string())?;
            secret
        }
    };
    let mut entries = vec![];
    let mut dirs: Vec<_> = std::fs::read_dir(src).map_err(|e| e.to_string())?.flatten().map(|e| e.path()).filter(|p| p.join(ork_ext::MANIFEST).is_file()).collect();
    dirs.sort();
    for dir in dirs {
        // Packing checks the rules, not whether some app is new enough (`minAppVersion` is for the app installing it).
        let (zip, m) = ork_ext::pack(&dir, &Path::new(out).join("packages"), "999.0.0").map_err(|e| format!("{}: {e}", dir.display()))?;
        let bytes = std::fs::read(&zip).map_err(|e| e.to_string())?;
        entries.push(json!({ "id": m["id"], "name": m["name"], "version": m["version"], "publisher": m["publisher"], "author": m["author"], "authorUrl": m["authorUrl"], "description": m["description"],
            "kinds": m["kinds"], "permissions": m["permissions"], "package": format!("packages/{}", zip.file_name().unwrap().to_string_lossy()),
            "size": bytes.len(), "sha256": ork_ext::sha256_hex(&bytes), "signature": ork_ext::sign(&secret, &bytes), "icon": ork_ext::index_icon(&dir, &m) }));
        println!("{}", zip.display());
    }
    let publishers: serde_json::Map<_, _> = entries.iter().map(|e| (e["publisher"].as_str().unwrap().to_owned(), json!({ "key": ork_ext::public_key(&secret) }))).collect();
    let index = json!({ "version": 1, "publishers": publishers, "extensions": entries });
    std::fs::write(Path::new(out).join("index.json"), serde_json::to_string_pretty(&index).unwrap()).map_err(|e| e.to_string())
}
