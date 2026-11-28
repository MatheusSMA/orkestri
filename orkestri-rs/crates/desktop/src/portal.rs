//! Port of desktop/portal-host.cjs (the rules, without Electron) and desktop/portal-ask.cjs (Design of a portal: the
//! picture of a marked part of its page, and its delivery with a comment to the linked terminal).
use crate::*;

/// The storage every portal shares, and every portal stored before the choice existed.
pub const PARTITION: &str = "persist:portal-global";
pub const SCOPES: [&str; 3] = ["isolated", "workspace", "global"];
const LIMIT: f64 = 4000.0; // the longest side of a picture, in page pixels
const MAX_BYTES: usize = 30 * 1024 * 1024;

fn fail(code: &str, detail: impl AsRef<str>) -> StoreError {
    refuse("Orkestri portal", code, detail)
}

/// An address a portal may show: http or https, nothing else.
pub fn allowed_url(v: &Value) -> bool {
    v.as_str().filter(|s| s.len() <= 8192).and_then(|s| url::Url::parse(s).ok()).is_some_and(|u| u.scheme() == "http" || u.scheme() == "https")
}
/// A user agent a portal may send: plain printable text of one line.
pub fn valid_agent(v: &Value) -> bool {
    v.as_str().is_some_and(|s| !s.is_empty() && s.len() <= 512 && s.bytes().all(|b| (0x20..=0x7e).contains(&b)))
}
/// The stored fields of a portal card that this host acts on. False: the card must not be stored with them.
pub fn valid_portal(fields: &Value) -> bool {
    fields.get("storageScope").is_none_or(|s| s.as_str().is_some_and(|s| SCOPES.contains(&s)))
        && fields.get("customUserAgent").is_none_or(|a| a.is_null() || valid_agent(a))
}
fn plain_id(s: &str) -> bool {
    (1..=100).contains(&s.len()) && s.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
}
/// The partition to clear when a portal of its own (`portal`) or a workspace is deleted; None for any other name.
pub fn forget_name(portal: Option<&str>, workspace: Option<&str>) -> Option<String> {
    match (portal, workspace) {
        (Some(p), _) => (plain_id(p) && p != "global").then(|| format!("persist:portal-{p}")),
        (None, Some(w)) => plain_id(w).then(|| format!("persist:portal-ws-{w}")),
        _ => None,
    }
}
/// Which partitions the stored portal cards of a workspace stand for: (portal id, storage scope).
pub fn portals_of(workspace: &Value) -> Vec<(String, String)> {
    nodes(workspace).iter().filter(|n| truthy(&n["content"]["portal"]["_0"])).map(|n| (st(&n["id"]).to_string(), st(&n["content"]["portal"]["_0"]["storageScope"]).to_string())).collect()
}

impl Inner {
    fn portal_of(&mut self, workspace_id: &str, node_id: &str) -> R<(Value, Value)> {
        let workspace = self.ws.get(workspace_id)?["workspace"].clone();
        let portal = nodes(&workspace).iter().find(|n| n["id"] == node_id).map(|n| n["content"]["portal"]["_0"].clone()).filter(truthy).ok_or_else(|| fail("not-a-portal", node_id))?;
        Ok((workspace, portal))
    }

    /// The picture of the marked part of the page, for the box to show. Nothing is written.
    pub(crate) fn portal_capture(&mut self, workspace_id: &str, node_id: &str, contents_id: u64, rect: &Value) -> R<Value> {
        self.portal_of(workspace_id, node_id)?;
        let area = json!({ "x": num(round(f(&rect["x"])).max(0.0)), "y": num(round(f(&rect["y"])).max(0.0)), "width": num(round(f(&rect["width"]))), "height": num(round(f(&rect["height"]))) });
        if !(1.0..=LIMIT).contains(&f(&area["width"])) || !(1.0..=LIMIT).contains(&f(&area["height"])) {
            return Err(fail("invalid-area", ""));
        }
        let (png, width, height) = (self.o.capture)(contents_id, Some(&area)).map_err(foreign)?;
        if png.is_empty() || png.len() > MAX_BYTES {
            return Err(fail("no-picture", ""));
        }
        let capture_id = self.t.id();
        use base64::Engine;
        let data_url = format!("data:image/png;base64,{}", base64::engine::general_purpose::STANDARD.encode(&png));
        self.captures.insert(node_id.into(), (capture_id.clone(), png));
        Ok(json!({ "captureId": capture_id, "dataUrl": data_url, "width": num(width), "height": num(height) }))
    }

    /// Copiar Captura de Tela: the visible part of the page, as a picture, to the clipboard of the system.
    pub(crate) fn portal_copy(&mut self, workspace_id: &str, node_id: &str, contents_id: u64) -> R<Value> {
        if self.portal_of(workspace_id, node_id)?.1["isUnloaded"] == true {
            return Err(fail("portal-unloaded", node_id));
        }
        let (png, width, height) = (self.o.capture)(contents_id, None).map_err(foreign)?;
        if png.is_empty() || png.len() > MAX_BYTES {
            return Err(fail("no-picture", ""));
        }
        (self.o.clipboard_image)(&png).map_err(foreign)?;
        Ok(json!({ "width": num(width), "height": num(height) }))
    }

    /// The picture is kept in the files of the workspace and the prompt is delivered to the linked terminal, once.
    pub(crate) fn portal_ask(&mut self, workspace_id: &str, node_id: &str, terminal_id: &str, capture_id: &str, comment: &str) -> R<Value> {
        let (workspace, portal) = self.portal_of(workspace_id, node_id)?;
        let png = match self.captures.get(node_id) {
            Some((id, png)) if id == capture_id => png.clone(),
            _ => return Err(fail("unknown-capture", capture_id)),
        };
        if !workspace["portalConnections"].as_array().is_some_and(|l| l.iter().any(|x| x["portalNodeId"] == node_id && x["terminalId"] == terminal_id)) {
            return Err(fail("not-linked", terminal_id));
        }
        let folder = self.media_dir(workspace_id)?;
        let file = folder.join(format!("selecao-{capture_id}.png"));
        std::fs::create_dir_all(&folder)?;
        std::io::Write::write_all(&mut std::fs::OpenOptions::new().write(true).create_new(true).open(&file)?, &png)?;
        let (name, address) = (crate::ipc::js_text(&portal["name"]), crate::ipc::js_text(&portal["url"]));
        let shown = if !name.is_empty() { name.clone() } else if !address.is_empty() { address.clone() } else { "Portal".into() };
        let about = format!("Seleção do portal \"{shown}\"{}: {}", if !name.is_empty() && !address.is_empty() { format!(" ({address})") } else { String::new() }, file.display());
        let words = if (self.o.bracketed)(terminal_id) {
            [comment.trim().to_string(), about].into_iter().filter(|s| !s.is_empty()).collect::<Vec<_>>().join("\n\n")
        } else {
            [crate::chat::one_line(comment.trim()), about].into_iter().filter(|s| !s.is_empty()).collect::<Vec<_>>().join(" ")
        };
        if let Err(e) = (self.o.deliver)(terminal_id, &words) {
            let _ = std::fs::remove_file(&file); // nothing was delivered: nothing is kept, as observed
            return Err(foreign(e));
        }
        self.captures.remove(node_id);
        Ok(json!(true))
    }

    /// "Abrir no Navegador": the browser of the system opens the address the portal has STORED, only a web address.
    pub(crate) fn portal_open(&mut self, workspace_id: &str, node_id: &str) -> R<Value> {
        let stored = self.portal_of(workspace_id, node_id)?.1["url"].clone();
        let url = stored.as_str().and_then(|s| url::Url::parse(s).ok()).filter(|u| u.scheme() == "http" || u.scheme() == "https").ok_or_else(|| fail("not-a-web-address", node_id))?;
        (self.o.open_url)(url.as_str()).map_err(foreign)?;
        Ok(json!(true))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testutil::*;
    use std::sync::{Arc, Mutex};

    const BAD: [&str; 13] = ["file:///C:/Windows/win.ini", "FILE:///etc/passwd", "data:text/html,x", "javascript:alert(1)", "orkestri://app/index.html", "about:blank",
        "chrome://gpu", "devtools://devtools", "ftp://127.0.0.1/", "blob:http://127.0.0.1/x", "view-source:http://127.0.0.1/", "http//no-colon", ""];

    #[test]
    fn only_http_and_https_addresses_are_allowed() {
        for url in ["http://127.0.0.1:8080/a?b#c", "https://example.com/", "HTTPS://EXAMPLE.COM"] {
            assert!(allowed_url(&json!(url)), "{url}");
        }
        for url in BAD {
            assert!(!allowed_url(&json!(url)), "{url}");
        }
        assert!(!allowed_url(&Value::Null) && !allowed_url(&json!(42)));
        assert!(!allowed_url(&json!(format!("http://x/{}", "a".repeat(9000)))));
    }




    #[test]
    fn the_stored_user_agent_of_a_portal_is_one_plain_line_and_its_scope_a_known_one() {
        let agent = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/130.0.0.0 Safari/537.36";
        for bad in [json!("a\r\nX-Injected: 1"), json!("a\nb"), json!("tab\there"), json!("nul\u{0}"), json!("é"), json!(""), json!(" ".repeat(513)), json!(7), Value::Null, json!({})] {
            if !bad.is_null() {
                assert!(!valid_portal(&json!({ "customUserAgent": bad })), "{bad}");
            }
        }
        assert!(valid_portal(&json!({ "storageScope": "isolated", "customUserAgent": agent })));
        for scope in SCOPES {
            assert!(valid_portal(&json!({ "storageScope": scope })));
        }
        assert!(valid_portal(&json!({})));
        assert!(valid_portal(&json!({ "customUserAgent": null })));
        for scope in [json!(""), json!("shared"), json!("persist:portal-P1"), json!(7), Value::Null] {
            assert!(!valid_portal(&json!({ "storageScope": scope })), "{scope}");
        }
    }

    #[test]
    fn the_storage_of_a_deleted_portal_or_workspace_is_cleared_and_never_the_shared_one_or_a_name_of_the_pages_making() {
        assert_eq!(forget_name(Some("P1"), None).as_deref(), Some("persist:portal-P1"));
        assert_eq!(forget_name(None, Some("W1")).as_deref(), Some("persist:portal-ws-W1"));
        for (p, w) in [(Some("global"), None), (Some("../x"), None), (Some(""), None), (None, Some("a b")), (None, None)] {
            assert_eq!(forget_name(p, w), None);
        }
    }

    #[test]
    fn deleting_a_portal_card_or_its_workspace_clears_the_storage_it_had_and_clear_global_clears_the_shared_one() {
        let tmp = Tmp::new("ork-portal-forget-");
        let (mut i, _) = open(&tmp, options("a"));
        let cleared: Arc<Mutex<Vec<String>>> = Default::default();
        let c = cleared.clone();
        i.o.portal_storage = Box::new(move |name| { c.lock().unwrap().push(name.into()); Ok(()) });
        let w = create_workspace(&mut i, "");
        seed(&mut i, &w, |d| d["nodes"] = json!([{ "id": "P1", "content": { "portal": { "_0": { "storageScope": "isolated" } } } }, { "id": "P2", "content": { "portal": { "_0": { "storageScope": "workspace" } } } }, { "id": "P3", "content": { "portal": { "_0": { "storageScope": "isolated" } } } }]));
        ok(&mut i, "node.deleteMany", json!([w, ["P1", "P2"]]));
        assert_eq!(*cleared.lock().unwrap(), ["persist:portal-P1"]);
        ok(&mut i, "workspace.delete", json!([w]));
        assert_eq!(*cleared.lock().unwrap(), ["persist:portal-P1".to_string(), "persist:portal-P3".into(), format!("persist:portal-ws-{w}")]);
        assert_eq!(ok(&mut i, "data.clearGlobalPortalStorage", json!([])), json!(true));
        assert_eq!(cleared.lock().unwrap().last().unwrap(), PARTITION);
    }

    // ---- portal-ask.test.cjs ----

    type Sent = Arc<Mutex<Vec<(String, String)>>>;
    struct Wd {
        tmp: Tmp,
        i: Inner,
        asked: Arc<Mutex<Vec<Value>>>,
        sent: Sent,
    }
    fn world(fail_delivery: Arc<Mutex<bool>>) -> Wd {
        let tmp = Tmp::new("ork-portal-ask-");
        let mut n = 0;
        let mut o = options("a");
        o.new_id = Box::new(move || { n += 1; format!("C{n}") });
        let asked: Arc<Mutex<Vec<Value>>> = Default::default();
        let a = asked.clone();
        // 7 is a webview of the app window; 8 is a window, 9 hosted elsewhere, 10 destroyed, 99 unknown.
        o.capture = Box::new(move |id, area| {
            if id != 7 { return Err(fail("not-a-portal-page", id.to_string()).to_string()) }
            a.lock().unwrap().push(area.cloned().unwrap_or(Value::Null));
            let area = area.cloned().unwrap_or(json!({ "width": 800, "height": 600 }));
            Ok((b"PNG-BYTES".to_vec(), f(&area["width"]), f(&area["height"])))
        });
        let sent: Sent = Default::default();
        let s = sent.clone();
        o.bracketed = Box::new(|_| true);
        o.deliver = Box::new(move |t, p| { if *fail_delivery.lock().unwrap() { return Err("Orkestri core: not-delivered (no agent)".into()) } s.lock().unwrap().push((t.into(), p.into())); Ok(()) });
        let (mut i, _) = open(&tmp, o);
        i.ws.new_id = Box::new(|| "W".into());
        create_workspace(&mut i, "");
        seed(&mut i, "W", |d| {
            d["nodes"] = json!([{ "id": "P", "content": { "portal": { "_0": { "name": "Docs", "url": "https://docs.invalid/" } } } }, { "id": "T", "content": { "terminal": { "_0": {} } } }, { "id": "P2", "content": { "portal": { "_0": { "name": "", "url": "https://b.invalid/" } } } },
                { "id": "U", "content": { "portal": { "_0": { "url": "https://docs.invalid/", "isUnloaded": true } } } }]);
            d["portalConnections"] = json!([{ "id": "L", "portalNodeId": "P", "terminalId": "T" }]);
        });
        Wd { tmp, i, asked, sent }
    }
    fn files(w: &Wd) -> PathBuf {
        w.tmp.join("data/workspaces/W/files")
    }

    #[test]
    fn the_marked_part_of_the_page_is_pictured_for_the_box_and_nothing_is_written() {
        let mut w = world(Default::default());
        use base64::Engine;
        let shot = ok(&mut w.i, "portal.capture", json!(["W", "P", 7, { "x": 10.4, "y": -3, "width": 200.6, "height": 80 }]));
        assert_eq!(shot, json!({ "captureId": "C1", "dataUrl": format!("data:image/png;base64,{}", base64::engine::general_purpose::STANDARD.encode("PNG-BYTES")), "width": 201, "height": 80 }));
        assert_eq!(*w.asked.lock().unwrap(), [json!({ "x": 10, "y": 0, "width": 201, "height": 80 })]);
        assert!(names(files(&w)).is_empty());
    }

    #[test]
    fn only_a_webview_of_the_app_window_a_portal_card_and_a_sane_area_are_pictured() {
        let mut w = world(Default::default());
        let area = json!({ "x": 0, "y": 0, "width": 10, "height": 10 });
        for id in [8, 9, 10, 99] {
            assert_eq!(refused(call(&mut w.i, "portal.capture", json!(["W", "P", id, area]))), "not-a-portal-page", "{id}");
        }
        assert_eq!(refused(call(&mut w.i, "portal.capture", json!(["W", "T", 7, area]))), "not-a-portal");
        assert_eq!(refused(call(&mut w.i, "portal.capture", json!(["W", "nope", 7, area]))), "not-a-portal");
        assert_eq!(refused(call(&mut w.i, "portal.capture", json!(["X", "P", 7, area]))), "unknown-workspace");
        for bad in [json!({ "x": 0, "y": 0, "width": 0, "height": 10 }), json!({ "x": 0, "y": 0, "width": 10, "height": 4001 })] {
            assert_eq!(refused(call(&mut w.i, "portal.capture", json!(["W", "P", 7, bad]))), "invalid-area");
        }
        assert!(w.asked.lock().unwrap().is_empty());
    }

    #[test]
    fn asking_keeps_the_picture_in_the_files_of_the_workspace_and_delivers_the_comment_with_it_to_the_linked_terminal_once() {
        let mut w = world(Default::default());
        let id = ok(&mut w.i, "portal.capture", json!(["W", "P", 7, { "x": 0, "y": 0, "width": 50, "height": 40 }]))["captureId"].clone();
        assert_eq!(ok(&mut w.i, "portal.ask", json!(["W", "P", "T", id, "  o que é isto?  "])), json!(true));
        let file = files(&w).join("selecao-C1.png");
        assert_eq!(read(&file), "PNG-BYTES");
        assert_eq!(*w.sent.lock().unwrap(), [("T".to_string(), format!("o que é isto?\n\nSeleção do portal \"Docs\" (https://docs.invalid/): {}", file.display()))]);
        assert_eq!(refused(call(&mut w.i, "portal.ask", json!(["W", "P", "T", id, "again"]))), "unknown-capture");
        assert_eq!(w.sent.lock().unwrap().len(), 1);
    }

    #[test]
    fn a_terminal_that_is_not_linked_with_the_portal_or_a_picture_that_is_not_the_last_one_gets_nothing() {
        let mut w = world(Default::default());
        let area = json!({ "x": 0, "y": 0, "width": 5, "height": 5 });
        let first = ok(&mut w.i, "portal.capture", json!(["W", "P", 7, area]))["captureId"].clone();
        let other = ok(&mut w.i, "portal.capture", json!(["W", "P2", 7, area]))["captureId"].clone();
        assert_eq!(refused(call(&mut w.i, "portal.ask", json!(["W", "P2", "T", other, "x"]))), "not-linked");
        assert_eq!(refused(call(&mut w.i, "portal.ask", json!(["W", "P", "P2", first, "x"]))), "not-linked");
        let second = ok(&mut w.i, "portal.capture", json!(["W", "P", 7, area]))["captureId"].clone();
        assert_eq!(refused(call(&mut w.i, "portal.ask", json!(["W", "P", "T", first, "x"]))), "unknown-capture");
        assert!(w.sent.lock().unwrap().is_empty());
        assert!(names(files(&w)).is_empty());
        assert_eq!(ok(&mut w.i, "portal.ask", json!(["W", "P", "T", second, ""])), json!(true));
    }

    #[test]
    fn a_delivery_that_fails_keeps_no_picture_and_the_same_picture_can_be_asked_about_again() {
        let fail_ = Arc::new(Mutex::new(true));
        let mut w = world(fail_.clone());
        let id = ok(&mut w.i, "portal.capture", json!(["W", "P", 7, { "x": 0, "y": 0, "width": 5, "height": 5 }]))["captureId"].clone();
        assert_eq!(refused(call(&mut w.i, "portal.ask", json!(["W", "P", "T", id, "x"]))), "not-delivered");
        assert!(names(files(&w)).is_empty());
        *fail_.lock().unwrap() = false;
        assert_eq!(ok(&mut w.i, "portal.ask", json!(["W", "P", "T", id, "x"])), json!(true));
        assert_eq!(names(files(&w)), ["selecao-C1.png"]);
    }

    #[test]
    fn a_terminal_that_takes_no_pasted_block_gets_the_comment_and_the_picture_on_one_line() {
        let mut w = world(Default::default());
        w.i.o.bracketed = Box::new(|_| false);
        let id = ok(&mut w.i, "portal.capture", json!(["W", "P", 7, { "x": 0, "y": 0, "width": 5, "height": 5 }]))["captureId"].clone();
        ok(&mut w.i, "portal.ask", json!(["W", "P", "T", id, "primeira linha\nsegunda"]));
        assert_eq!(w.sent.lock().unwrap()[0].1, format!("primeira linha segunda Seleção do portal \"Docs\" (https://docs.invalid/): {}", files(&w).join("selecao-C1.png").display()));
    }

    #[test]
    fn the_system_browser_is_handed_the_stored_address_of_a_portal_and_only_a_web_address() {
        let mut w = world(Default::default());
        let opened: Arc<Mutex<Vec<String>>> = Default::default();
        let o = opened.clone();
        w.i.o.open_url = Box::new(move |u| { o.lock().unwrap().push(u.into()); Ok(()) });
        seed(&mut w.i, "W", |d| d["nodes"] = json!([{ "id": "P", "content": { "portal": { "_0": { "url": "https://docs.invalid/a?b=1" } } } }, { "id": "F", "content": { "portal": { "_0": { "url": "file:///C:/Windows/System32/calc.exe" } } } },
            { "id": "J", "content": { "portal": { "_0": { "url": "javascript:alert(1)" } } } }, { "id": "X", "content": { "portal": { "_0": { "url": "not an address" } } } }, { "id": "T", "content": { "terminal": { "_0": {} } } }]));
        assert_eq!(ok(&mut w.i, "portal.openInBrowser", json!(["W", "P"])), json!(true));
        for id in ["F", "J", "X"] {
            assert_eq!(refused(call(&mut w.i, "portal.openInBrowser", json!(["W", id]))), "not-a-web-address");
        }
        assert_eq!(refused(call(&mut w.i, "portal.openInBrowser", json!(["W", "T"]))), "not-a-portal");
        assert_eq!(*opened.lock().unwrap(), ["https://docs.invalid/a?b=1"]);
    }

    #[test]
    fn the_visible_page_of_a_portal_is_copied_to_the_clipboard_as_a_picture() {
        let mut w = world(Default::default());
        let copied: Arc<Mutex<Vec<Vec<u8>>>> = Default::default();
        let c = copied.clone();
        w.i.o.clipboard_image = Box::new(move |png| { c.lock().unwrap().push(png.to_vec()); Ok(()) });
        assert_eq!(ok(&mut w.i, "portal.copyScreenshot", json!(["W", "P", 7])), json!({ "width": 800, "height": 600 }));
        assert_eq!(*w.asked.lock().unwrap(), [Value::Null], "the whole visible page: no area is named");
        for id in [8, 9, 99] {
            assert_eq!(refused(call(&mut w.i, "portal.copyScreenshot", json!(["W", "P", id]))), "not-a-portal-page");
        }
        assert_eq!(refused(call(&mut w.i, "portal.copyScreenshot", json!(["W", "T", 7]))), "not-a-portal");
        assert_eq!(refused(call(&mut w.i, "portal.copyScreenshot", json!(["W", "U", 7]))), "portal-unloaded");
        w.i.o.capture = Box::new(|_, _| Ok((Vec::new(), 1.0, 1.0)));
        assert_eq!(refused(call(&mut w.i, "portal.copyScreenshot", json!(["W", "P", 7]))), "no-picture");
        assert_eq!(copied.lock().unwrap().len(), 1);
    }
}
