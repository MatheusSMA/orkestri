// Own (owner report 51/52, 2026-11-19): what an agent does with the page of a portal linked to its terminal
// (`orkestri portal <op> "Portal" ...`), as the original app's portal commands do: read it (info, text, html, a snapshot of its
// controls with refs e1, e2, ...), act on it (navigate, back, forward, reload, click, hover, fill, type, key, select,
// check, uncheck, focus, clear, drag, scroll), wait for it, take its picture, evaluate a script, read its console. `run` runs on the core host's thread; every
// touch of the page is one `Step` served on the window's thread (`serve`), where the pages live. Answers are short:
// each costs the agent tokens. Own (BUGS #131): the window's thread never waits for a page; a step the page leaves
// unanswered ends the action with NOT_RESPONDING, and a page waiting on a dialog refuses every action but `dialog`.
use crate::webview;
use serde_json::{Value, json};
use std::time::{Duration, Instant};

/// What an agent is told while the portal's card has no page.
pub const GONE: &str = "the portal's page is not open (it opens while its card is on the canvas on screen)";
/// Own (owner report 2026-12-08, BUGS #521): the portal an agent drives whose page is not open (its card off screen, as
/// `portal create` places it beside the terminal): the canvas brings the card on screen, and the page opens.
pub static REVEAL: std::sync::Mutex<Option<String>> = std::sync::Mutex::new(None);

pub enum Step {
    Eval(String),
    Cdp(&'static str, Value),
    Act(webview::Act),
    Shot(std::path::PathBuf),
    /// The console lines the page kept (`true`: and forget them).
    Logs(bool),
    /// Own (BUGS #131): the dialog the page waits on (null when none), or its answer (accept, the text a prompt gets).
    Dialog(Option<(bool, String)>),
}

/// On the window's thread: one step on the page of portal card `node`, answered to `done` when the page answers (at once
/// for what does not ask the page). Own (BUGS #131): never waited for here; the caller bounds the wait (`NOT_RESPONDING`).
pub fn serve(node: &str, step: Step, done: impl FnOnce(Result<Value, String>) + 'static) {
    // Own (BUGS #537): a Servo portal's page answers through its program.
    if crate::servo_view::is(node) {
        return crate::servo_view::serve(node, step, done);
    }
    let gone = || GONE.to_string();
    match step {
        Step::Act(a) => done(webview::act(node, a).then_some(Value::Null).ok_or_else(gone)),
        Step::Logs(clear) => done(webview::logs(node, clear).map(|l| json!(l)).ok_or_else(gone)),
        Step::Dialog(None) => done(Ok(match webview::asked(node) {
            Some(webview::Asked::Dialog { kind, text, default }) => json!({ "kind": kind, "text": text, "default": default }),
            Some(webview::Asked::Stopped { .. }) => json!({ "stopped": true }),
            _ => Value::Null,
        })),
        Step::Dialog(Some((yes, text))) => done(match webview::asked(node) {
            Some(webview::Asked::Dialog { .. }) => {
                webview::answer(node, yes, text, String::new());
                Ok(Value::Null)
            }
            _ => Err("the page shows no dialog".into()),
        }),
        Step::Shot(path) => match webview::contents_id(node) {
            None => done(Err(gone())),
            Some(id) => webview::capture(id, None, move |shot| {
                done(shot.and_then(|(png, w, h)| {
                    std::fs::write(&path, png).map_err(|e| e.to_string())?;
                    Ok(json!([w, h]))
                }))
            }),
        },
        Step::Cdp(method, params) => webview::call(node, method, params, done),
        // Own (BUGS #456): replMode, as the DevTools console: a script of several calls may `await` each at its top level
        // (the manuals of drawDB and the others say so); without it Chromium refused the file.
        Step::Eval(js) => webview::call(node, "Runtime.evaluate", json!({ "expression": js, "returnByValue": true, "awaitPromise": true, "replMode": true }), move |r| {
            done(r.and_then(|r| {
                if let Some(e) = r.get("exceptionDetails") {
                    let text = e["exception"]["description"].as_str().or(e["text"].as_str()).unwrap_or("script error");
                    return Err(text.lines().next().unwrap_or("").trim_start_matches("Error: ").to_string());
                }
                Ok(r["result"]["value"].clone())
            }))
        }),
    }
}

/// Own (BUGS #131): what an agent is told when the page leaves a step unanswered (a script that never ends, a frozen
/// page): the step may have run, so it is said, not retried.
pub const NOT_RESPONDING: &str = "the page is not responding; the command may have run, check before repeating it (its card offers Recarregar)";

// The page's side: element refs (`data-ork-ref`), names as a screen reader would say them, the actions.
const LIB: &str = r##"const O={};
O.vis=e=>{const r=e.getBoundingClientRect(),s=getComputedStyle(e);return r.width>0&&r.height>0&&s.visibility!=='hidden'&&s.display!=='none'};
O.name=e=>((e.getAttribute('aria-label')||(e.labels&&e.labels[0]&&e.labels[0].innerText)||e.getAttribute('placeholder')||e.getAttribute('title')||e.getAttribute('alt')||(['INPUT','SELECT','TEXTAREA'].includes(e.tagName)?'':e.innerText)||e.getAttribute('name')||e.getAttribute('value')||'')+'').trim().replace(/\s+/g,' ').slice(0,80);
O.role=e=>{const t=e.tagName.toLowerCase(),y=(e.getAttribute('type')||'').toLowerCase(),r=e.getAttribute('role');if(r)return r;if(t==='a')return 'link';if(t==='button'||t==='summary'||['submit','button','reset','image'].includes(y))return 'button';if(t==='select')return 'combobox';if(t==='input')return y==='checkbox'?'checkbox':y==='radio'?'radio':y==='file'?'file':'textbox';if(t==='textarea'||e.isContentEditable)return 'textbox';return t};
O.items=()=>[...document.querySelectorAll('a[href],button,input:not([type=hidden]),select,textarea,summary,[role=button],[role=link],[role=checkbox],[role=radio],[role=tab],[role=menuitem],[role=option],[contenteditable=""],[contenteditable=true],[onclick]')].filter(O.vis);
O.el=t=>{if(/^e\d+$/.test(t)){const e=document.querySelector('[data-ork-ref="'+t+'"]');if(e)return e;throw new Error('no element '+t+' (run snapshot again)')}try{const e=document.querySelector(t);if(e)return e}catch(_){}const l=t.toLowerCase(),it=O.items(),e=it.find(e=>O.name(e).toLowerCase()===l)||it.find(e=>O.name(e).toLowerCase().includes(l));if(e)return e;throw new Error('no element matches '+JSON.stringify(t))};
O.snap=()=>{let n=0;const out=[document.title+' | '+location.href];for(const e of document.querySelectorAll('[data-ork-ref]'))e.removeAttribute('data-ork-ref');for(const h of document.querySelectorAll('h1,h2,h3'))if(O.vis(h))out.push(h.tagName.toLowerCase()+' '+JSON.stringify(h.innerText.trim().slice(0,80)));for(const e of O.items().slice(0,300)){const ref='e'+(++n);e.setAttribute('data-ork-ref',ref);const r=O.role(e);let s=ref+' '+r+' '+JSON.stringify(O.name(e));if(r==='link')s+=' -> '+e.getAttribute('href');if(r==='textbox'||r==='combobox')s+=' = '+JSON.stringify(String(e.value??e.innerText??'').slice(0,60));if(r==='checkbox'||r==='radio')s+=e.checked?' [x]':' [ ]';if(e.disabled)s+=' (disabled)';out.push(s)}return out.join('\n')};
O.text=t=>{const s=(t?O.el(t):document.body).innerText.replace(/\n{3,}/g,'\n\n').trim();return s.length>8000?s.slice(0,8000)+'\n... ('+(s.length-8000)+' more characters: text "Portal" <selector>)':s};
O.at=t=>{const r=O.el(t).getBoundingClientRect();return [r.left+r.width/2,r.top+r.height/2]};
O.point=t=>{O.el(t).scrollIntoView({block:'center',inline:'center'});return O.at(t)};
O.fire=e=>{e.dispatchEvent(new Event('input',{bubbles:true}));e.dispatchEvent(new Event('change',{bubbles:true}))};
O.fill=(t,v)=>{const e=O.el(t);e.focus();if(e.isContentEditable)e.innerText=v;else{const d=Object.getOwnPropertyDescriptor(Object.getPrototypeOf(e),'value');d&&d.set?d.set.call(e,v):e.value=v}O.fire(e);return 'filled'};
O.select=(t,v)=>{const e=O.el(t),os=[...(e.options||[])],o=os.find(o=>o.value===v||o.text.trim()===v)||os.find(o=>o.text.toLowerCase().includes(v.toLowerCase()));if(!o)throw new Error('no option '+JSON.stringify(v));e.value=o.value;O.fire(e);return 'selected '+JSON.stringify(o.text.trim())};
O.check=(t,on)=>{const e=O.el(t);if(e.checked!==on)e.click();return e.checked?'checked':'unchecked'};
"##;

fn js_str(s: &str) -> String { serde_json::to_string(s).unwrap() }
fn as_text(v: &Value) -> String { v.as_str().map(str::to_string).unwrap_or_else(|| v.to_string()) }

/// (key, code, Windows virtual key, text) of a key name as `key` takes it.
fn key_of(name: &str) -> Option<(String, String, i64, String)> {
    let named = [("Enter", 13, "\r"), ("Tab", 9, "\t"), ("Escape", 27, ""), ("Backspace", 8, ""), ("Delete", 46, ""), ("ArrowUp", 38, ""), ("ArrowDown", 40, ""),
        ("ArrowLeft", 37, ""), ("ArrowRight", 39, ""), ("Home", 36, ""), ("End", 35, ""), ("PageUp", 33, ""), ("PageDown", 34, ""), ("Space", 32, " ")];
    if let Some((k, vk, text)) = named.iter().find(|(k, _, _)| k.eq_ignore_ascii_case(name)) {
        let key = if *k == "Space" { " " } else { k };
        return Some((key.into(), k.to_string(), *vk, text.to_string()));
    }
    let mut chars = name.chars();
    let (Some(c), None) = (chars.next(), chars.next()) else { return None };
    let upper = c.to_ascii_uppercase();
    let code = if upper.is_ascii_alphabetic() { format!("Key{upper}") } else if c.is_ascii_digit() { format!("Digit{c}") } else { String::new() };
    Some((c.to_string(), code, if c.is_ascii_alphanumeric() { upper as i64 } else { 0 }, c.to_string()))
}

/// One action of an agent on the page; its short answer, or why it was refused.
pub fn run(op: &str, args: &[Value], step: &dyn Fn(Step) -> Result<Value, String>) -> Result<String, String> {
    let a: Vec<String> = args.iter().map(as_text).collect();
    let need = |n: usize, usage: &str| if a.len() < n { Err(format!("Usage: orkestri portal {op} \"Portal\" {usage}")) } else { Ok(()) };
    // Own (BUGS #131): a page that waits on a dialog runs nothing until it is answered: said at once, with how; a page
    // known not to respond is said so at once too, but may still be sent elsewhere or loaded again.
    let dialog = step(Step::Dialog(None))?;
    if op != "dialog" && dialog["kind"].is_string() {
        return Err(format!("the page waits on a dialog ({} {}): answer it with: orkestri portal dialog \"Portal\" accept|dismiss [\"text\"] (or on its card)", as_text(&dialog["kind"]), json!(dialog["text"])));
    }
    let stopped = dialog["stopped"] == true;
    if stopped && !["navigate", "back", "forward", "reload", "logs", "dialog"].contains(&op) {
        return Err(NOT_RESPONDING.into());
    }
    // Own (owner report 2026-12-08, BUGS #523): awaited at the top: in replMode (BUGS #456) the page answered the
    // function's promise itself, `{}`, so info, snapshot, text and every action read nothing.
    let js = |body: &str| step(Step::Eval(format!("await (async()=>{{{LIB}\n{body}}})()")));
    let here = || js("return document.title+' | '+location.href").map(|v| as_text(&v));
    // After something that may load a page: wait for the new one (15 s at most) and say where the page is.
    let settled = |before: Option<String>| -> Result<String, String> {
        let end = Instant::now() + Duration::from_secs(15);
        std::thread::sleep(Duration::from_millis(150));
        loop {
            // While a page loads its script context may be gone for a moment: that is "not yet"; a page that does not
            // answer is said at once.
            let state = match js("return document.readyState+' '+location.href") {
                Err(e) if e == NOT_RESPONDING => return Err(e),
                state => state.map(|v| as_text(&v)).unwrap_or_default(),
            };
            let (ready, url) = state.split_once(' ').unwrap_or(("", ""));
            if ready == "complete" && before.as_deref().is_none_or(|b| b != url || Instant::now() + Duration::from_secs(14) > end) { return here(); }
            if Instant::now() >= end { return Ok(format!("still loading: {}", here().unwrap_or_default())); }
            std::thread::sleep(Duration::from_millis(100));
        }
    };
    // A move with the left button `down` or not; a press or release of it.
    let mouse = |kind: &'static str, x: f64, y: f64, down: bool| {
        let button = if down || kind != "mouseMoved" { "left" } else { "none" };
        step(Step::Cdp("Input.dispatchMouseEvent", json!({ "type": kind, "x": x, "y": y, "button": button, "buttons": i32::from(down), "clickCount": 1 })))
    };
    // Where an element is on screen (`scroll`: brought into view first), or "x,y" as given.
    let place = |t: &str, scroll: bool| -> Result<(f64, f64), String> {
        if let Some((x, y)) = t.split_once(',').and_then(|(x, y)| Some((x.trim().parse().ok()?, y.trim().parse().ok()?))) { return Ok((x, y)); }
        let p = js(&format!("return O.{}({})", if scroll { "point" } else { "at" }, js_str(t)))?;
        Ok((p[0].as_f64().unwrap_or(0.0), p[1].as_f64().unwrap_or(0.0)))
    };
    let point = |t: &str| place(t, true);
    let url_now = || js("return location.href").map(|v| as_text(&v)).ok();
    match op {
        "see" => {
            let info = here()?;
            let text = as_text(&js("return O.text(null)")?);
            Ok(format!("{info}\n{}", if text.len() > 3000 { format!("{}\n... (portal text \"Portal\" for all of it)", &text[..text.floor_char_boundary(3000)]) } else { text }))
        }
        "info" => js("return location.href+'\\n'+document.title+'\\n'+innerWidth+'x'+innerHeight").map(|v| as_text(&v)),
        "text" => js(&format!("return O.text({})", a.first().map_or("null".into(), |t| js_str(t)))).map(|v| as_text(&v)),
        "html" => js(&format!("const s=({}).outerHTML;return s.length>20000?s.slice(0,20000)+'\\n... ('+(s.length-20000)+' more characters)':s", a.first().map_or("document.documentElement".into(), |t| format!("O.el({})", js_str(t))))).map(|v| as_text(&v)),
        "snapshot" => js("return O.snap()").map(|v| as_text(&v)),
        "navigate" => {
            need(1, "URL")?;
            let url = if a[0].contains("://") { a[0].clone() } else { format!("https://{}", a[0]) };
            if !ork_desktop::portal::allowed_url(&json!(url)) { return Err("Only http and https addresses open in a portal".into()); }
            let before = if stopped { None } else { url_now() };
            step(Step::Act(webview::Act::Load(url)))?;
            settled(before)
        }
        "back" | "forward" | "reload" => {
            let before = if op == "reload" || stopped { None } else { url_now() };
            step(Step::Act(match op { "back" => webview::Act::Back, "forward" => webview::Act::Forward, _ => webview::Act::Reload }))?;
            settled(before)
        }
        "click" | "hover" => {
            need(1, "<ref|selector|text|x,y>")?;
            let before = url_now();
            let (x, y) = point(&a[0])?;
            mouse("mouseMoved", x, y, false)?;
            if op == "hover" { return Ok("hovered".into()); }
            mouse("mousePressed", x, y, true)?;
            mouse("mouseReleased", x, y, false)?;
            // A click that opens another page answers where it went.
            std::thread::sleep(Duration::from_millis(250));
            if url_now() != before { return settled(None).map(|at| format!("clicked -> {at}")); }
            Ok("clicked".into())
        }
        // Own (owner item 57, 2026-11-19): a real press, a move in steps (past any drag threshold) and a release, as a
        // hand does; the target is found once the source is in view, without scrolling it away.
        "drag" => {
            need(2, "<from> <to> (each a ref, selector, text or x,y)")?;
            let before = url_now();
            let (x0, y0) = point(&a[0])?;
            let (x1, y1) = place(&a[1], false)?;
            mouse("mouseMoved", x0, y0, false)?;
            mouse("mousePressed", x0, y0, true)?;
            for i in 1..=10 {
                let f = i as f64 / 10.0;
                mouse("mouseMoved", x0 + (x1 - x0) * f, y0 + (y1 - y0) * f, true)?;
            }
            mouse("mouseReleased", x1, y1, false)?;
            std::thread::sleep(Duration::from_millis(250));
            if url_now() != before { return settled(None).map(|at| format!("dragged -> {at}")); }
            Ok("dragged".into())
        }
        "focus" => { need(1, "<ref|selector|label>")?; js(&format!("const e=O.el({});e.focus();if(document.activeElement!==e)throw new Error('that element takes no focus');return 'focused'", js_str(&a[0]))).map(|v| as_text(&v)) }
        "clear" => { need(1, "<ref|selector|label>")?; js(&format!("O.fill({},'');return 'cleared'", js_str(&a[0]))).map(|v| as_text(&v)) }
        // Own (owner item 54, 2026-11-19): what the page wrote to its console and the errors it threw, kept since it opened.
        "logs" => {
            if a.iter().any(|x| x != "--clear") { return Err("Usage: orkestri portal logs \"Portal\" [--clear]".into()); }
            let lines = step(Step::Logs(!a.is_empty()))?;
            let lines: Vec<String> = lines.as_array().map(|l| l.iter().map(as_text).collect()).unwrap_or_default();
            Ok(if lines.is_empty() { "(no console messages)".into() } else { lines.join("\n") })
        }
        "fill" => { need(2, "<ref|selector|label> \"value\"")?; js(&format!("return O.fill({},{})", js_str(&a[0]), js_str(&a[1]))).map(|v| as_text(&v)) }
        "type" => {
            need(1, "[<ref|selector|label>] \"text\"")?;
            let text = a.last().unwrap();
            if a.len() > 1 { js(&format!("O.el({}).focus()", js_str(&a[0])))?; }
            step(Step::Cdp("Input.insertText", json!({ "text": text })))?;
            Ok("typed".into())
        }
        "key" => {
            need(1, "Enter|Tab|Escape|ArrowDown|ctrl+a|...")?;
            let mut parts: Vec<&str> = a[0].split('+').collect();
            let name = parts.pop().unwrap_or("");
            let modifiers = parts.iter().map(|m| match m.to_ascii_lowercase().as_str() { "alt" => 1, "ctrl" | "control" => 2, "meta" | "cmd" => 4, "shift" => 8, _ => 0 }).sum::<i64>();
            let (key, code, vk, text) = key_of(name).ok_or_else(|| format!("Unknown key {}", json!(name)))?;
            let before = url_now();
            let text = if modifiers & 6 != 0 { String::new() } else { text };
            step(Step::Cdp("Input.dispatchKeyEvent", json!({ "type": if text.is_empty() { "rawKeyDown" } else { "keyDown" }, "key": key, "code": code, "windowsVirtualKeyCode": vk, "text": text, "modifiers": modifiers })))?;
            step(Step::Cdp("Input.dispatchKeyEvent", json!({ "type": "keyUp", "key": key, "code": code, "windowsVirtualKeyCode": vk, "modifiers": modifiers })))?;
            std::thread::sleep(Duration::from_millis(250));
            if url_now() != before { return settled(None).map(|at| format!("pressed -> {at}")); }
            Ok("pressed".into())
        }
        "select" => { need(2, "<ref|selector|label> \"option\"")?; js(&format!("return O.select({},{})", js_str(&a[0]), js_str(&a[1]))).map(|v| as_text(&v)) }
        "check" | "uncheck" => { need(1, "<ref|selector|label>")?; js(&format!("return O.check({},{})", js_str(&a[0]), op == "check")).map(|v| as_text(&v)) }
        "scroll" => {
            let dir = a.first().map_or("down", String::as_str);
            let px: f64 = a.get(1).and_then(|p| p.parse().ok()).unwrap_or(600.0);
            let (dx, dy) = match dir { "up" => (0.0, -px), "left" => (-px, 0.0), "right" => (px, 0.0), "down" => (0.0, px), other => return Err(format!("Unknown direction {}", json!(other))) };
            js(&format!("scrollBy({dx},{dy});return 'at '+Math.round(scrollX)+','+Math.round(scrollY)+' of '+document.documentElement.scrollWidth+'x'+document.documentElement.scrollHeight")).map(|v| as_text(&v))
        }
        "wait" => {
            // A number waits that many milliseconds; anything else waits (15 s at most) for an element or a text to show.
            if let Some(ms) = a.first().and_then(|m| m.parse::<u64>().ok()) { std::thread::sleep(Duration::from_millis(ms.min(30000))); return Ok("waited".into()); }
            let Some(what) = a.first() else { return settled(None) };
            let end = Instant::now() + Duration::from_secs(15);
            loop {
                let found = match js(&format!("try{{return O.vis(O.el({0}))}}catch(_){{return document.body.innerText.includes({0})}}", js_str(what))) {
                    Err(e) if e == NOT_RESPONDING => return Err(e),
                    found => found.unwrap_or(Value::Bool(false)),
                };
                if found == true { return Ok("found".into()); }
                if Instant::now() >= end { return Err(format!("{} did not show in 15 s", json!(what))); }
                std::thread::sleep(Duration::from_millis(150));
            }
        }
        "screenshot" => {
            let dir = std::env::temp_dir().join("orkestri-shots");
            std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
            let path = dir.join(format!("portal-{}.png", ork_core::now_ms() as u64));
            let size = step(Step::Shot(path.clone()))?;
            let px = |v: &Value| v.as_f64().unwrap_or(0.0) as u64;
            Ok(format!("{} ({}x{})", path.display(), px(&size[0]), px(&size[1])))
        }
        // Own (owner request 2026-11-25, BUGS #276): files of this computer put in a file field, as a person picking them
        // would (DOM.setFileInputFiles): the field named, or the one inside or beside what is named, or the page's only one.
        "upload" => {
            need(2, "<ref|selector|label> file [file...]")?;
            let files: Vec<String> = a[1..].iter().map(|f| std::path::absolute(f).map_or(f.clone(), |p| p.display().to_string())).collect();
            if let Some(missing) = files.iter().find(|f| !std::path::Path::new(f).is_file()) { return Err(format!("No file {}", json!(missing))); }
            js(&format!("let e=null;try{{e=O.el({})}}catch(_){{}}const ok=x=>x&&x.matches&&x.matches('input[type=file]');let f=ok(e)?e:e&&(e.querySelector('input[type=file]')||e.closest('form,label,div')?.querySelector('input[type=file]'));if(!ok(f)){{const all=document.querySelectorAll('input[type=file]');if(all.length===1)f=all[0]}}if(!ok(f))throw new Error('no file field there');document.querySelectorAll('[data-ork-upload]').forEach(x=>x.removeAttribute('data-ork-upload'));f.setAttribute('data-ork-upload','1');return 'ok'", js_str(&a[0])))?;
            let root = step(Step::Cdp("DOM.getDocument", json!({ "depth": 0 })))?;
            let found = step(Step::Cdp("DOM.querySelector", json!({ "nodeId": root["root"]["nodeId"], "selector": "[data-ork-upload]" })))?;
            step(Step::Cdp("DOM.setFileInputFiles", json!({ "files": files, "nodeId": found["nodeId"] })))?;
            let _ = js("document.querySelectorAll('[data-ork-upload]').forEach(x=>x.removeAttribute('data-ork-upload'));return 'ok'");
            Ok(format!("uploaded {} file{}", files.len(), if files.len() == 1 { "" } else { "s" }))
        }
        "eval" => { need(1, "\"script\"")?; step(Step::Eval(a[0].clone())).map(|v| as_text(&v)) }
        // Own (owner request 2026-11-27, BUGS #370): a music player's controls and what plays.
        "music" => {
            need(1, "play|pause|next|prev|now")?;
            match a[0].as_str() {
                "now" => step(Step::Eval(crate::music::STATE_JS.into())).map(|v| {
                    let s: Value = serde_json::from_str(&as_text(&v)).unwrap_or(Value::Null);
                    format!("{} {} - {}", if s["p"] == true { "playing" } else { "paused" }, as_text(&s["t"]), as_text(&s["a"]))
                }),
                act @ ("play" | "pause" | "next" | "prev") => step(Step::Eval(crate::music::control_js(act))).map(|v| if v == true { act.to_owned() } else { format!("no {act} control on this page") }),
                other => Err(format!("unknown music action {other}: play|pause|next|prev|now")),
            }
        }
        // Own (BUGS #131): the dialog the page waits on, and its answer.
        "dialog" => match a.first().map(String::as_str) {
            None if !dialog["kind"].is_string() => Ok("no dialog".into()),
            None => Ok(format!("{}: {}{}", as_text(&dialog["kind"]), as_text(&dialog["text"]), if dialog["kind"] == "prompt" { format!(" (default {})", json!(dialog["default"])) } else { String::new() })),
            Some(answer @ ("accept" | "dismiss")) => {
                step(Step::Dialog(Some((answer == "accept", a.get(1).cloned().unwrap_or_default()))))?;
                Ok(if answer == "accept" { "accepted" } else { "dismissed" }.into())
            }
            Some(_) => Err("Usage: orkestri portal dialog \"Portal\" [accept|dismiss] [\"text\"]".into()),
        },
        other => Err(format!("Unknown portal action {}", json!(other))),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Mutex;

    // A page that answers each script by what it asks; every step is recorded.
    fn page(answer: impl Fn(&str) -> Value + Send + Sync + 'static) -> (impl Fn(Step) -> Result<Value, String>, std::sync::Arc<Mutex<Vec<String>>>) {
        let log = std::sync::Arc::new(Mutex::new(Vec::new()));
        let l = log.clone();
        (move |s: Step| {
            let (said, value) = match s {
                Step::Dialog(_) => return Ok(Value::Null),
                Step::Eval(js) => { let body = js.rsplit('\n').next().unwrap_or("").trim_end_matches("})()").to_string(); let v = answer(&body); (format!("eval {body}"), v) }
                Step::Cdp(m, p) => (format!("cdp {m} {}", p["type"].as_str().unwrap_or(p["text"].as_str().unwrap_or(""))), Value::Null),
                Step::Act(_) => ("act".into(), Value::Null),
                Step::Shot(_) => ("shot".into(), json!([800, 600])),
                Step::Logs(clear) => (format!("logs {clear}"), json!(["log: hi", "error: Uncaught Error: x (http://a/:3)"])),
            };
            l.lock().unwrap().push(said);
            Ok(value)
        }, log)
    }

    #[test]
    fn a_click_is_a_real_mouse_press_at_the_element_and_says_where_a_new_page_went() {
        let at = std::sync::Arc::new(Mutex::new("http://a/"));
        let a2 = at.clone();
        let (step, log) = page(move |body| {
            if body.starts_with("return O.point") { *a2.lock().unwrap() = "http://a/two"; return json!([10, 20]); }
            if body == "return location.href" { return json!(*a2.lock().unwrap()); }
            if body.starts_with("return document.readyState") { return json!(format!("complete {}", a2.lock().unwrap())); }
            json!("Two | http://a/two")
        });
        assert_eq!(run("click", &[json!("e2")], &step).unwrap(), "clicked -> Two | http://a/two");
        let cdp: Vec<String> = log.lock().unwrap().iter().filter(|s| s.starts_with("cdp")).cloned().collect();
        assert_eq!(cdp, ["cdp Input.dispatchMouseEvent mouseMoved", "cdp Input.dispatchMouseEvent mousePressed", "cdp Input.dispatchMouseEvent mouseReleased"]);
    }

    // Item 57 (owner, 2026-11-19): a drag is a press at the source, moves with the button down and a release at the target.
    #[test]
    fn a_drag_presses_moves_and_releases_with_the_button_down_between() {
        let (step, log) = page(|body| {
            if body.starts_with("return O.point") { return json!([10, 10]); }
            if body.starts_with("return O.at") { return json!([110, 60]); }
            json!("http://a/")
        });
        assert_eq!(run("drag", &[json!("e1"), json!("#bin")], &step).unwrap(), "dragged");
        let cdp: Vec<String> = log.lock().unwrap().iter().filter(|s| s.starts_with("cdp")).map(|s| s.trim_start_matches("cdp Input.dispatchMouseEvent ").to_string()).collect();
        assert_eq!(cdp.len(), 13);
        assert_eq!([&cdp[0], &cdp[1], &cdp[11], &cdp[12]], ["mouseMoved", "mousePressed", "mouseMoved", "mouseReleased"]);
        assert!(log.lock().unwrap().iter().any(|s| s.contains("O.at(\"#bin\")")), "the target is not scrolled to");
    }

    // Items 54/57 (owner, 2026-11-19): the console comes back one line each; focus and clear touch only the page's script.
    #[test]
    fn logs_focus_and_clear() {
        let (step, log) = page(|body| if body.contains("'cleared'") { json!("cleared") } else { json!("focused") });
        assert_eq!(run("logs", &[], &step).unwrap(), "log: hi\nerror: Uncaught Error: x (http://a/:3)");
        run("logs", &[json!("--clear")], &step).unwrap();
        assert_eq!(log.lock().unwrap()[..2], ["logs false", "logs true"]);
        assert!(run("logs", &[json!("all")], &step).unwrap_err().starts_with("Usage: "));
        assert_eq!(run("focus", &[json!("e3")], &step).unwrap(), "focused");
        assert_eq!(run("clear", &[json!("#q")], &step).unwrap(), "cleared");
        assert!(log.lock().unwrap().last().unwrap().contains("O.fill(\"#q\",'')"));
    }

    #[test]
    fn arguments_are_checked_and_only_web_addresses_are_opened() {
        let (step, log) = page(|_| Value::Null);
        assert!(run("fill", &[json!("e1")], &step).unwrap_err().starts_with("Usage: orkestri portal fill"));
        assert_eq!(run("navigate", &[json!("file:///C:/Windows/win.ini")], &step).unwrap_err(), "Only http and https addresses open in a portal");
        assert_eq!(run("key", &[json!("Hyper")], &step).unwrap_err(), "Unknown key \"Hyper\"");
        assert!(run("nonsense", &[], &step).is_err());
        assert!(log.lock().unwrap().is_empty(), "nothing touched the page");
        assert_eq!(key_of("enter"), Some(("Enter".into(), "Enter".into(), 13, "\r".into())));
        assert_eq!(key_of("a"), Some(("a".into(), "KeyA".into(), 65, "a".into())));
    }

    // BUGS #131: a page waiting on a dialog runs nothing: every action says so at once and `dialog` answers it.
    #[test]
    fn a_page_waiting_on_a_dialog_refuses_every_action_until_it_is_answered() {
        let answered = std::sync::Arc::new(Mutex::new(Vec::new()));
        let a = answered.clone();
        let step = move |s: Step| match s {
            Step::Dialog(None) => Ok(json!({ "kind": "confirm", "text": "Sair?", "default": "" })),
            Step::Dialog(Some(answer)) => { a.lock().unwrap().push(answer); Ok(Value::Null) }
            _ => panic!("the page was touched"),
        };
        assert_eq!(run("snapshot", &[], &step).unwrap_err(), "the page waits on a dialog (confirm \"Sair?\"): answer it with: orkestri portal dialog \"Portal\" accept|dismiss [\"text\"] (or on its card)");
        assert_eq!(run("dialog", &[], &step).unwrap(), "confirm: Sair?");
        assert_eq!(run("dialog", &[json!("accept"), json!("sim")], &step).unwrap(), "accepted");
        assert_eq!(run("dialog", &[json!("dismiss")], &step).unwrap(), "dismissed");
        assert!(run("dialog", &[json!("maybe")], &step).is_err());
        assert_eq!(*answered.lock().unwrap(), [(true, "sim".to_string()), (false, String::new())]);
    }

    // BUGS #131: a page that leaves a step unanswered ends the action with NOT_RESPONDING at once: no wait loop goes on
    // asking it (each ask would wait its whole limit again).
    #[test]
    fn a_page_that_does_not_answer_ends_the_action_at_once() {
        let asked = std::sync::Arc::new(Mutex::new(0));
        let n = asked.clone();
        let step = move |s: Step| match s {
            Step::Dialog(None) => Ok(Value::Null),
            Step::Act(_) => Ok(Value::Null),
            _ => { *n.lock().unwrap() += 1; Err(NOT_RESPONDING.to_string()) }
        };
        let started = Instant::now();
        assert_eq!(run("reload", &[], &step).unwrap_err(), NOT_RESPONDING);
        assert_eq!(run("wait", &[json!("#done")], &step).unwrap_err(), NOT_RESPONDING);
        assert_eq!(run("info", &[], &step).unwrap_err(), NOT_RESPONDING);
        assert_eq!(*asked.lock().unwrap(), 3);
        assert!(started.elapsed() < Duration::from_secs(2));
    }

    // BUGS #131: a page known not to respond says so at once (no wait); it may still be sent elsewhere or loaded again,
    // without asking it where it is first.
    #[test]
    fn a_page_known_not_to_respond_refuses_at_once_but_can_be_sent_elsewhere() {
        let (step, log) = page(|body| if body.starts_with("return document.readyState") { json!("complete http://b/") } else { json!("B | http://b/") });
        let stopped = move |s: Step| match s { Step::Dialog(None) => Ok(json!({ "stopped": true })), other => step(other) };
        assert_eq!(run("snapshot", &[], &stopped).unwrap_err(), NOT_RESPONDING);
        assert_eq!(run("click", &[json!("e1")], &stopped).unwrap_err(), NOT_RESPONDING);
        assert!(log.lock().unwrap().is_empty(), "the page was asked");
        assert_eq!(run("navigate", &[json!("http://b/")], &stopped).unwrap(), "B | http://b/");
        assert_eq!(log.lock().unwrap()[0], "act", "the page was asked where it is before it was sent");
    }

    #[test]
    fn typed_text_goes_to_the_focused_element_as_text_input() {
        let (step, log) = page(|_| Value::Null);
        assert_eq!(run("type", &[json!("#q"), json!("olá")], &step).unwrap(), "typed");
        assert_eq!(log.lock().unwrap().last().unwrap(), "cdp Input.insertText olá");
        assert!(log.lock().unwrap()[0].contains("O.el(\"#q\").focus()"));
    }
}
