//! Own (owner request 2026-12-29, BUGS #673: "mandar pra esse pc, e aí ele fica com o mod ou a responsa pra usar"): the
//! responsibilities and their panels between the owner's computers: sent, brought and kept (`ork_coop::roles`). What
//! waits for the network runs on a thread; the window reads what came.
use super::{Side, get};
use ork_coop::guest::{Guest, Seat};
use ork_coop::roles;
use serde_json::{Value, json};
use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// What another computer has, as it said last: None before it answered, or when its version does not.
#[derive(Default)]
struct Heard { asked: Option<Instant>, busy: bool, refused: bool, roles: Option<Arc<Vec<Value>>> }
static HEARD: Mutex<Option<HashMap<String, Heard>>> = Mutex::new(None);
/// One change of this computer's list at a time.
static KEEPING: Mutex<()> = Mutex::new(());

/// Something that was already there with other contents: written over only when the person says so.
#[derive(Clone, PartialEq)]
pub struct Differs { pub computer: String, pub role: Value, pub panel: Option<String>, pub brought: bool }
static DIFFERS: Mutex<Option<Differs>> = Mutex::new(None);
pub fn differs() -> Option<Differs> { DIFFERS.lock().unwrap().clone() }
pub fn settle() { *DIFFERS.lock().unwrap() = None; }

/// The guest that reaches computer `computer`, connected and with full control of it.
fn reach(computer: &str) -> Option<Arc<Guest>> { get()?.guests().into_iter().find(|g| g.is_whole() && g.known().computer() == computer) }

/// The computers a responsibility can go to or come from now: which one, and its name (`called`).
pub fn computers(names: &Value, all: &[Value]) -> Vec<(String, String)> {
    let mut out: Vec<(String, String)> = vec![];
    for g in get().map(super::Coop::guests).unwrap_or_default().iter().filter(|g| g.is_whole()) {
        let id = g.known().computer();
        if !out.iter().any(|o| o.0 == id) { out.push((id.clone(), super::called(names, all, &id))); }
    }
    out
}

/// The responsibilities of `computer`, asked for again 10 s after the last time.
pub fn listed(computer: &str) -> Option<Arc<Vec<Value>>> {
    let mut all = HEARD.lock().unwrap();
    let h = all.get_or_insert_default().entry(computer.to_owned()).or_default();
    if !h.busy && h.asked.is_none_or(|at| at.elapsed() >= Duration::from_secs(10)) && let Some(guest) = reach(computer) {
        (h.busy, h.asked) = (true, Some(Instant::now()));
        let computer = computer.to_owned();
        std::thread::spawn(move || {
            let answer = guest.ask_it(json!({ "roles": true }));
            if let Some(h) = HEARD.lock().unwrap().as_mut().and_then(|a| a.get_mut(&computer)) {
                h.busy = false;
                h.refused = answer.as_ref().is_err_and(|e| !e.starts_with("coop: "));
                if let Ok(Value::Array(list)) = answer { h.roles = Some(Arc::new(list)); }
            }
            if let Some(c) = get() { c.side.wake(); }
        });
    }
    h.roles.clone()
}
/// Whether `computer` does not know what is asked: an older Orkestri.
pub fn too_old(computer: &str) -> bool { HEARD.lock().unwrap().as_ref().and_then(|a| a.get(computer)).is_some_and(|h| h.refused) }
fn again(computer: &str) { if let Some(h) = HEARD.lock().unwrap().as_mut().and_then(|a| a.get_mut(computer)) { h.asked = None; } }

impl Side {
    fn presets(&self) -> Vec<Value> { ork_coop::host::Desk::roles(self) }
    /// What another computer sent, or was brought from it, kept here.
    pub(super) fn take_role(&self, sent: &Value) -> Result<Value, String> {
        let _one = KEEPING.lock().unwrap();
        let (list, answer) = roles::take(&self.presets(), sent)?;
        if let Some(list) = list { self.keep_roles(list)?; }
        Ok(answer)
    }
    pub(super) fn choose_mod(&self, id: &Value, name: &Value) -> Result<Value, String> {
        let _one = KEEPING.lock().unwrap();
        self.keep_roles(roles::choose(&self.presets(), id, name).ok_or("not-here")?)?;
        Ok(json!(true))
    }
    fn keep_roles(&self, list: Vec<Value>) -> Result<(), String> {
        ork_core::host::Desktop::set_preferences(&*self.w, json!({ "rolePresets": list }));
        // It says nothing when the file could not be written.
        if self.presets() == list { Ok(()) } else { Err("not-kept".into()) }
    }
}

fn tell(text: String) { if let Some(c) = get() { Seat::notice(&*c.side, "said", &text); } }
/// `role` with only its panel `panel`, when one is named.
fn part(role: &Value, panel: Option<&str>) -> Value {
    let mut role = role.clone();
    if let Some(name) = panel {
        role["mods"] = role["mods"].as_array().into_iter().flatten().filter(|m| m["name"] == name).cloned().collect();
        role["mod"] = json!(name);
    }
    role
}

/// `role` (or only its panel `panel`) of this computer goes to `computer`, or, `brought`, of that one comes here. `named`
/// is what the person calls that computer. Told when it is done.
pub fn carry(what: Differs, named: String, replace: bool, english: bool) {
    settle();
    let (Some(c), Some(guest)) = (get(), reach(&what.computer)) else { return tell(if english { format!("{named} is offline.") } else { format!("{named} está fora do ar.") }) };
    let side = c.side.clone();
    std::thread::spawn(move || {
        let sent = json!({ "it": part(&what.role, what.panel.as_deref()), "mod": what.panel.is_some(), "replace": replace });
        let answer = if what.brought { side.take_role(&guest.outward(sent)) } else { guest.ask_it(json!({ "role": sent })) };
        let name = what.panel.clone().unwrap_or_else(|| what.role["name"].as_str().unwrap_or_default().to_owned());
        let at = match (what.brought, english) { (true, true) => "on this computer".to_owned(), (true, false) => "neste PC".into(), (false, true) => format!("on {named}"), (false, false) => format!("em {named}") };
        match answer {
            Ok(a) if a["state"] == "differs" => *DIFFERS.lock().unwrap() = Some(what.clone()),
            Ok(a) if a["state"] == "same" => tell(if english { format!("“{name}” is the same {at}.") } else { format!("“{name}” já está igual {at}.") }),
            Ok(_) => tell(if english { format!("“{name}” is ready {at}.") } else { format!("“{name}”: pronto para usar {at}.") }),
            Err(e) => tell(refused(&e, &named, english)),
        }
        again(&what.computer);
        side.wake();
    });
}
fn refused(error: &str, named: &str, english: bool) -> String {
    match (error, english) {
        ("coop: offline", true) => format!("{named} is offline."),
        ("coop: offline", false) => format!("{named} está fora do ar."),
        ("not-allowed", true) => format!("{named} needs Orkestri 0.1.198 or newer for this."),
        ("not-allowed", false) => format!("{named} precisa do Orkestri 0.1.198 ou mais novo para isso."),
        (e, true) => format!("Not done on {named}: {e}"),
        (e, false) => format!("Não deu certo em {named}: {e}"),
    }
}

/// The terminals of responsibility `id` of `computer` show its panel `name` from now on, or none.
pub fn choose(computer: &str, named: String, id: &str, name: Option<&str>, english: bool) {
    let Some(guest) = reach(computer) else { return };
    let what = guest.outward(json!({ "mod": [id, name] }));
    if let Some(h) = HEARD.lock().unwrap().as_mut().and_then(|a| a.get_mut(computer)) && let Some(list) = &h.roles {
        h.roles = Some(Arc::new(list.iter().cloned().map(|mut r| { if r["id"] == id { r["mod"] = json!(name); } r }).collect()));
    }
    let computer = computer.to_owned();
    std::thread::spawn(move || {
        if let Err(e) = guest.ask_it(what) { tell(refused(&e, &named, english)); }
        again(&computer);
    });
}

/// The responsibilities a terminal of `workspace` may have, each with no panels: those of its computer (`at`: that
/// computer's name), and then the ones of this one that are not there, which go there when one is chosen (`give`).
pub fn offered(workspace: &Value, presets: &Value) -> Vec<Value> {
    let theirs = super::computer(workspace).and_then(listed);
    choices(workspace, theirs.as_deref().map(Vec::as_slice), presets.as_array().map(Vec::as_slice).unwrap_or_default())
}
fn choices(workspace: &Value, theirs: Option<&[Value]>, mine: &[Value]) -> Vec<Value> {
    let bare = |r: &Value, at: Option<&str>| { let mut r = r.clone(); if let Some(o) = r.as_object_mut() { o.remove("mods"); if let Some(at) = at { o.insert("at".into(), json!(at)); } } r };
    let id = workspace["id"].as_str().unwrap_or_default();
    let of = |r: &&Value| r["workspaceId"].is_null() || r["workspaceId"].as_str().is_some_and(|w| !w.is_empty() && (id == w || (super::remote(workspace).is_some() && id.ends_with(w))));
    let Some(host) = super::remote(workspace) else { return mine.iter().filter(of).map(|r| bare(r, None)).collect() };
    // Not known yet, or never told: at least those its terminals have.
    let there: Vec<Value> = theirs.or(workspace["roles"].as_array().map(Vec::as_slice)).unwrap_or_default().iter().filter(of).map(|r| bare(r, Some(host))).collect();
    let whole = workspace["coop"]["caps"]["total"] == true;
    let mine = mine.iter().filter(|_| whole).filter(of).filter(|m| !there.iter().any(|t| {
        let same = |k: &str| t[k].as_str().zip(m[k].as_str()).is_some_and(|(t, m)| t.trim().to_lowercase() == m.trim().to_lowercase());
        same("name") || same("id") || t["id"].as_str().zip(m["id"].as_str()).is_some_and(|(t, m)| !m.is_empty() && t.to_lowercase().ends_with(&m.to_lowercase()))
    })).map(|r| bare(r, None)).collect::<Vec<_>>();
    there.into_iter().chain(mine).collect()
}

/// Terminal `terminal` of another computer gets responsibility `role`, one of this computer that is not there: it goes
/// there first. False: it is not that case, and the assignment is an ordinary one.
pub fn give(terminal: &str, role: &Value, presets: &Value, workspace: &Value, english: bool) -> bool {
    let Some(guest) = super::of(terminal) else { return false };
    let Some(mine) = presets.as_array().into_iter().flatten().find(|r| r["id"] == *role && role.is_string()).cloned() else { return false };
    if !offered(workspace, presets).iter().any(|r| r["id"] == *role && r["at"].is_null()) { return false; }
    let terminal = terminal.to_owned();
    std::thread::spawn(move || {
        // One of the same name with other instructions there is used as it is there.
        let given = guest.ask_it(json!({ "role": { "it": mine } })).and_then(|a| guest.call("agent.assignRole", vec![json!(terminal), a["id"].clone()], true));
        if let Err(e) = given { let known = guest.known(); tell(refused(&e, &known.host, english)); }
        again(&guest.known().computer());
    });
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_terminal_elsewhere_is_offered_what_is_there_and_then_what_is_only_here() {
        let mine = [json!({ "id": "a", "name": "Review", "mods": [1] }), json!({ "id": "b", "name": "Dev" }), json!({ "id": "c", "name": "Só daqui", "workspaceId": "w1" }), json!({ "id": "0123456789abcdef", "name": "Outra" })];
        let theirs = [json!({ "id": "z", "name": "review", "mods": [1] }), json!({ "id": "y", "name": "De lá", "workspaceId": "w9" }), json!({ "id": "coop-1-0123456789ABCDEF", "name": "Mudou de nome" })];
        let names = |v: Vec<Value>| v.iter().map(|r| format!("{}{}", r["name"].as_str().unwrap(), r["at"].as_str().map(|a| format!("@{a}")).unwrap_or_default())).collect::<Vec<_>>();
        let local = json!({ "id": "w1" });
        assert_eq!(names(choices(&local, None, &mine)), ["Review", "Dev", "Só daqui", "Outra"]);
        let there = |total: bool| json!({ "id": "coop-1-w9", "coop": { "host": "PC", "computer": "1", "caps": { "total": total } }, "roles": [{ "id": "z", "name": "review" }] });
        assert_eq!(names(choices(&there(true), Some(&theirs), &mine)), ["review@PC", "De lá@PC", "Mudou de nome@PC", "Dev"]);
        assert_eq!(names(choices(&there(false), None, &mine)), ["review@PC"], "without full control nothing goes there");
        assert!(choices(&there(true), Some(&theirs), &mine).iter().all(|r| r["mods"].is_null()));
    }

    #[test]
    fn one_panel_goes_without_the_others() {
        let role = json!({ "id": "a", "mod": "A", "mods": [{ "name": "A" }, { "name": "B" }] });
        assert_eq!(part(&role, Some("B")), json!({ "id": "a", "mod": "B", "mods": [{ "name": "B" }] }));
        assert_eq!(part(&role, None), role);
    }
}
