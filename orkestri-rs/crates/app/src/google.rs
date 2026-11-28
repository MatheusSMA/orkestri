// Own (owner request 2026-11-25, BUGS #242): "Entrar com Google" for the calendar card: OAuth 2.0 for installed apps
// (the browser signs in, Google answers on a loopback address of this computer), the read-only calendar scope, and the
// events read from the Calendar API (repeating ones expanded by Google). The OAuth client (a "Desktop app" client of the
// person's own Google Cloud project) is kept in the preferences `googleClientId` and `googleClientSecret` (sealed); the
// card keeps its refresh token sealed (`googleRefresh`). HTTP goes through the system's curl.exe, as the other cards.
use ork_os::NoWindow;
use serde_json::{Value, json};
use std::io::{BufRead, BufReader, Write};

// Own (BUGS #263): events read and written (an event made on the card goes to Google too).
const SCOPE: &str = "https://www.googleapis.com/auth/calendar.events";

/// `s` as a URL query value.
pub fn encode(s: &str) -> String {
    s.bytes().map(|b| match b {
        b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => (b as char).to_string(),
        _ => format!("%{b:02X}"),
    }).collect()
}

/// A query value as it was before `encode`.
fn decode(s: &str) -> String {
    let b = s.as_bytes();
    let mut out = vec![];
    let mut i = 0;
    while i < b.len() {
        match b[i] {
            b'%' if i + 2 < b.len() => {
                out.push(std::str::from_utf8(&b[i + 1..i + 3]).ok().and_then(|h| u8::from_str_radix(h, 16).ok()).unwrap_or(b'?'));
                i += 3;
            }
            b'+' => { out.push(b' '); i += 1; }
            c => { out.push(c); i += 1; }
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// A form POST (fields given on stdin, never on the command line) or a GET with a bearer token: the JSON answered.
fn http(url: &str, form: Option<&[(&str, &str)]>, bearer: Option<&str>) -> Result<Value, String> {
    http_body(url, form.map(|f| (f.iter().map(|(k, v)| format!("{k}={}", encode(v))).collect::<Vec<_>>().join("&"), "application/x-www-form-urlencoded")), bearer)
}

/// A POST of `body` (its text and content type) or a GET, with a bearer token or not: the JSON answered.
fn http_body(url: &str, body: Option<(String, &str)>, bearer: Option<&str>) -> Result<Value, String> {
    let exe = ork_os::system_tool("curl");
    let mut c = std::process::Command::new(exe);
    c.no_window().args(["-sS", "--max-time", "30"]);
    let (body, kind) = match body { Some((b, k)) => (Some(b), k), None => (None, "") };
    // The token goes in a config file curl reads (not on its command line, which other programs can see).
    let config = bearer.map(|t| {
        let path = std::env::temp_dir().join(format!("ork-google-{}.cfg", std::process::id()));
        let _ = std::fs::write(&path, format!("header = \"Authorization: Bearer {t}\"\n"));
        path
    });
    if let Some(path) = &config {
        c.arg("-K").arg(path);
    }
    if body.is_some() {
        c.args(["-X", "POST", "-H", &format!("Content-Type: {kind}"), "--data-binary", "@-"]);
    }
    c.arg("--").arg(url).stdin(std::process::Stdio::piped()).stdout(std::process::Stdio::piped()).stderr(std::process::Stdio::piped());
    let mut child = c.spawn().map_err(|e| format!("curl: {e}"))?;
    if let (Some(mut stdin), Some(b)) = (child.stdin.take(), &body) {
        let _ = stdin.write_all(b.as_bytes());
    }
    let out = child.wait_with_output().map_err(|e| e.to_string());
    if let Some(path) = config {
        let _ = std::fs::remove_file(path);
    }
    let out = out?;
    let v: Value = serde_json::from_slice(&out.stdout).map_err(|_| format!("Google: {}", String::from_utf8_lossy(&out.stderr).trim()))?;
    match v["error"].clone() {
        Value::Null => Ok(v),
        e => Err(format!("Google: {}", e["message"].as_str().or(v["error_description"].as_str()).or(e.as_str()).unwrap_or("erro"))),
    }
}

/// The browser signs in; answers the refresh token. Blocks (call it on a thread) until Google answers or 5 minutes pass.
pub fn sign_in(client: &str, secret: &str) -> Result<String, String> {
    let listener = std::net::TcpListener::bind("127.0.0.1:0").map_err(|e| e.to_string())?;
    let redirect = format!("http://127.0.0.1:{}", listener.local_addr().map_err(|e| e.to_string())?.port());
    let state = ork_core::random_uuid();
    let verifier = format!("{}{}", ork_core::random_uuid(), ork_core::random_uuid()).replace('-', "");
    let url = format!("https://accounts.google.com/o/oauth2/v2/auth?client_id={}&redirect_uri={}&response_type=code&scope={}&access_type=offline&prompt=consent&state={state}&code_challenge={verifier}&code_challenge_method=plain",
        encode(client), encode(&redirect), encode(SCOPE));
    crate::desktop_host::open_as_person(&url)?;
    listener.set_nonblocking(true).map_err(|e| e.to_string())?;
    let until = std::time::Instant::now() + std::time::Duration::from_secs(300);
    let code = loop {
        if std::time::Instant::now() > until {
            return Err("O login do Google não voltou em 5 minutos".into());
        }
        let Ok((stream, _)) = listener.accept() else {
            std::thread::sleep(std::time::Duration::from_millis(200));
            continue;
        };
        let _ = stream.set_nonblocking(false);
        let mut line = String::new();
        let _ = BufReader::new(&stream).read_line(&mut line);
        let query = line.split_whitespace().nth(1).and_then(|p| p.split_once('?')).map_or("", |(_, q)| q).to_owned();
        let get = |k: &str| query.split('&').filter_map(|p| p.split_once('=')).find(|(n, _)| *n == k).map(|(_, v)| v.to_owned());
        if query.is_empty() {
            continue; // the browser's favicon or a stray request
        }
        let ok = get("state").as_deref() == Some(state.as_str()) && get("code").is_some();
        let page = if ok { "Pronto! Pode fechar esta aba e voltar ao Orkestri." } else { "O Google não autorizou. Volte ao Orkestri e tente de novo." };
        let html = format!("<!doctype html><meta charset=utf-8><title>Orkestri</title><body style=\"font:16px system-ui;padding:40px\">{page}</body>");
        let _ = (&stream).write_all(format!("HTTP/1.1 200 OK\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{html}", html.len()).as_bytes());
        match (ok, get("code"), get("error")) {
            (true, Some(code), _) => break decode(&code),
            (_, _, Some(e)) => return Err(format!("Google: {e}")),
            _ => return Err("Resposta do Google inválida".into()),
        }
    };
    let v = http("https://oauth2.googleapis.com/token", Some(&[("code", &code), ("client_id", client), ("client_secret", secret), ("redirect_uri", &redirect),
        ("grant_type", "authorization_code"), ("code_verifier", &verifier)]), None)?;
    v["refresh_token"].as_str().map(str::to_owned).ok_or_else(|| "O Google não devolveu um refresh token".into())
}

/// The events of the primary calendar from `from` to `to` (YYYY-MM-DD) as the calendar card keeps them.
pub fn events(client: &str, secret: &str, refresh: &str, from: &str, to: &str) -> Result<Vec<Value>, String> {
    let token = http("https://oauth2.googleapis.com/token", Some(&[("client_id", client), ("client_secret", secret), ("refresh_token", refresh), ("grant_type", "refresh_token")]), None)?;
    let access = token["access_token"].as_str().ok_or("Sem access token")?;
    let url = format!("https://www.googleapis.com/calendar/v3/calendars/primary/events?singleEvents=true&orderBy=startTime&maxResults=500&timeMin={}&timeMax={}",
        encode(&format!("{from}T00:00:00Z")), encode(&format!("{to}T23:59:59Z")));
    let v = http(&url, None, Some(access))?;
    Ok(items(&v))
}

/// Own (BUGS #263): an event of the card (date, time or the whole day, title, notes) made in the primary calendar; its
/// Google id. `offset` is this computer's offset from UTC in minutes.
pub fn insert(client: &str, secret: &str, refresh: &str, event: &Value, offset: i64) -> Result<String, String> {
    let token = http("https://oauth2.googleapis.com/token", Some(&[("client_id", client), ("client_secret", secret), ("refresh_token", refresh), ("grant_type", "refresh_token")]), None)?;
    let access = token["access_token"].as_str().ok_or("Sem access token")?;
    let v = http_body("https://www.googleapis.com/calendar/v3/calendars/primary/events", Some((body_of(event, offset).to_string(), "application/json")), Some(access))?;
    v["id"].as_str().map(str::to_owned).ok_or_else(|| "O Google não devolveu o evento".into())
}

/// The Calendar API's body of a card event: a timed one lasts an hour, a whole-day one its day.
pub fn body_of(event: &Value, offset: i64) -> Value {
    let date = event["date"].as_str().unwrap_or_default();
    let zone = format!("{}{:02}:{:02}", if offset < 0 { '-' } else { '+' }, offset.abs() / 60, offset.abs() % 60);
    let (start, end) = match event["time"].as_str() {
        Some(t) => {
            let (h, m) = t.split_once(':').map_or((0, 0), |(h, m)| (h.parse::<i64>().unwrap_or(0), m.parse::<i64>().unwrap_or(0)));
            let (eh, ed) = ((h + 1) % 24, if h == 23 { 1 } else { 0 });
            let end_date = next_day(date, ed);
            (json!({ "dateTime": format!("{date}T{h:02}:{m:02}:00{zone}") }), json!({ "dateTime": format!("{end_date}T{eh:02}:{m:02}:00{zone}") }))
        }
        None => (json!({ "date": date }), json!({ "date": next_day(date, 1) })),
    };
    json!({ "summary": event["title"], "description": event["notes"].as_str().unwrap_or_default(), "start": start, "end": end })
}

/// `date` (YYYY-MM-DD) `days` later.
fn next_day(date: &str, days: i64) -> String {
    let n = |a: usize, b: usize| date.get(a..b).and_then(|d| d.parse::<i64>().ok()).unwrap_or(1);
    let (y, m, d) = crate::cards::terminal::civil_from_days(crate::cards::terminal::days_from_civil(n(0, 4), n(5, 7), n(8, 10)) + days);
    format!("{y:04}-{m:02}-{d:02}")
}

/// The Calendar API's items: { id, title, date, time | null, color, google: true } (the time as the event states it).
pub fn items(v: &Value) -> Vec<Value> {
    v["items"].as_array().into_iter().flatten().filter(|e| e["status"] != "cancelled").filter_map(|e| {
        let (date, time) = match (e["start"]["dateTime"].as_str(), e["start"]["date"].as_str()) {
            (Some(dt), _) => (dt.get(..10)?.to_owned(), dt.get(11..16).map(str::to_owned)),
            (None, Some(d)) => (d.to_owned(), None),
            _ => return None,
        };
        let end = e["end"]["dateTime"].as_str().and_then(|d| d.get(11..16)).map(str::to_owned);
        let meet = e["hangoutLink"].as_str().or(e["conferenceData"]["entryPoints"][0]["uri"].as_str());
        Some(json!({ "id": format!("g-{}", e["id"].as_str().unwrap_or_default()), "title": e["summary"].as_str().unwrap_or("(sem título)"), "date": date, "time": time, "color": "#7cbff0", "google": true,
            "end": end, "location": e["location"], "notes": e["description"], "link": e["htmlLink"], "meet": meet }))
    }).collect()
}

#[cfg(test)]
mod tests {
    // BUGS #242: the API's timed and whole-day events, a cancelled one left out; a query value encoded.
    #[test]
    fn calendar_items_become_the_cards_events() {
        let v = serde_json::json!({ "items": [
            { "id": "a", "summary": "Reunião", "start": { "dateTime": "2026-11-26T09:30:00-03:00" } },
            { "id": "b", "summary": "Feriado", "start": { "date": "2026-11-27" } },
            { "id": "c", "status": "cancelled", "start": { "date": "2026-11-28" } } ] });
        let e = super::items(&v);
        assert_eq!(e.len(), 2);
        assert_eq!((e[0]["date"].as_str(), e[0]["time"].as_str(), e[0]["title"].as_str()), (Some("2026-11-26"), Some("09:30"), Some("Reunião")));
        assert!(e[1]["time"].is_null() && e[1]["id"] == "g-b");
        assert_eq!(super::encode("http://127.0.0.1:5 a"), "http%3A%2F%2F127.0.0.1%3A5%20a");
        assert_eq!(super::decode("4%2F0AbC%3D"), "4/0AbC=");
        // BUGS #263: a card event as the API's body.
        let timed = super::body_of(&serde_json::json!({ "title": "Reunião", "date": "2026-12-31", "time": "23:30" }), -180);
        assert_eq!((timed["start"]["dateTime"].as_str(), timed["end"]["dateTime"].as_str()), (Some("2026-12-31T23:30:00-03:00"), Some("2027-01-01T00:30:00-03:00")));
        let day = super::body_of(&serde_json::json!({ "title": "Feriado", "date": "2026-11-30", "time": null }), 0);
        assert_eq!((day["start"]["date"].as_str(), day["end"]["date"].as_str()), (Some("2026-11-30"), Some("2026-12-01")));
    }
}
