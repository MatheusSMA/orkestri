//! Port of desktop/routines.cjs: at its time a routine sends its command to a terminal, or reminds the person, and each
//! time is kept in a history, as the current app keeps it:
//!   data/routines.json         { type: 'routines', schemaVersion: 1, payload: [routine] }
//!   data/routine_history.json  { type: 'fireHistory', schemaVersion: 1, payload: [{ id, routineId, routineName, prompt, firedAt, outcome, terminalName }] }
//! "Pular se ocupado" sends only to a terminal known to be idle (`activity_of`); `unknown` is never read as free.
use crate::*;
use chrono::{Datelike, Local, TimeZone};
use ork_store::owned_path;

const HISTORY_KEPT: usize = 500;

fn fail(code: &str, detail: impl AsRef<str>) -> StoreError {
    refuse("Orkestri routine", code, detail)
}
fn whole(v: &Value, min: i64, max: i64) -> bool {
    v.as_f64().is_some_and(|x| x.fract() == 0.0 && x >= min as f64 && x <= max as f64)
}
fn date(v: &Value) -> Option<i64> {
    v.as_str().and_then(date_parse)
}

/// The schedule of a routine, checked field by field. Answers a clean copy.
pub fn schedule_of(s: &Value) -> R<Value> {
    let (h, m) = (whole(&s["hour"], 0, 23), whole(&s["minute"], 0, 59));
    match st(&s["kind"]) {
        "interval" if whole(&s["seconds"], 1, 366 * 86400) => {
            let mut out = json!({ "kind": "interval", "seconds": s["seconds"] });
            if date(&s["startDate"]).is_some() {
                out["startDate"] = s["startDate"].clone();
            }
            Ok(out)
        }
        "daily" if h && m => Ok(json!({ "kind": "daily", "hour": s["hour"], "minute": s["minute"] })),
        "once" if date(&s["at"]).is_some() => Ok(json!({ "kind": "once", "at": s["at"] })),
        "weekly" => {
            let days = s["weekdays"].as_array().filter(|d| (1..=7).contains(&d.len()) && d.iter().all(|x| whole(x, 1, 7)));
            let mut sorted: Vec<i64> = days.map(|d| d.iter().map(|x| f(x) as i64).collect()).unwrap_or_default();
            sorted.sort();
            let unique = sorted.windows(2).all(|w| w[0] != w[1]);
            if days.is_some() && unique && h && m { Ok(json!({ "kind": "weekly", "weekdays": sorted, "hour": s["hour"], "minute": s["minute"] })) } else { Err(fail("invalid-schedule", "")) }
        }
        _ => Err(fail("invalid-schedule", "")),
    }
}
pub fn end_of(e: &Value) -> R<Value> {
    match if e.is_null() { "never" } else { st(&e["kind"]) } {
        "never" => Ok(json!({ "kind": "never" })),
        "afterCount" if whole(&e["count"], 1, 100000) => Ok(json!({ "kind": "afterCount", "count": e["count"] })),
        "onDate" if date(&e["date"]).is_some() => Ok(json!({ "kind": "onDate", "date": e["date"] })),
        _ => Err(fail("invalid-end", "")),
    }
}

/// When a routine is next due, in milliseconds, or None when it never is again. Days and hours are this machine's.
pub fn next_due(routine: &Value) -> Option<i64> {
    let s = &routine["schedule"];
    let last = routine["lastFiredAt"].as_str().and_then(date_parse);
    let made = date(&routine["createdAt"]);
    match st(&s["kind"]) {
        "interval" => match last {
            None => date(&s["startDate"]).or(made),
            Some(l) => Some(l + f(&s["seconds"]) as i64 * 1000),
        },
        "once" => if last.is_none() { date(&s["at"]) } else { None },
        kind => {
            let from = last.or(made)?.max(0);
            let mut day = Local.timestamp_millis_opt(from).single()?.date_naive();
            let (h, m) = (f(&s["hour"]) as u32, f(&s["minute"]) as u32);
            for _ in 0..9 {
                if let Some(at) = day.and_hms_opt(h, m, 0).and_then(|t| Local.from_local_datetime(&t).earliest()) {
                    let weekday = at.weekday().num_days_from_sunday() as i64 + 1;
                    if at.timestamp_millis() > from && (kind == "daily" || s["weekdays"].as_array().is_some_and(|d| d.contains(&json!(weekday)))) {
                        return Some(at.timestamp_millis());
                    }
                }
                day = day.succ_opt()?;
            }
            None
        }
    }
}
// A routine that has nothing more to do: its count is reached, its last day is past, or it was for one time and fired.
fn spent(r: &Value, now: i64) -> bool {
    let count = f(&r["fireCount"]);
    (r["endRepeat"]["kind"] == "afterCount" && count >= f(&r["endRepeat"]["count"]))
        || (r["endRepeat"]["kind"] == "onDate" && date(&r["endRepeat"]["date"]).is_some_and(|d| now > d))
        || (r["schedule"]["kind"] == "once" && count >= 1.0)
}

impl Inner {
    fn routine_file(&self, name: &str) -> R<PathBuf> {
        owned_path(&self.root.root, &[name])
    }
    fn load(&self, name: &str, kind: &str) -> R<Vec<Value>> {
        match std::fs::read(self.routine_file(name)?) {
            Ok(b) => Ok(serde_json::from_slice::<Value>(&b).ok().filter(|v| v["type"] == kind && v["schemaVersion"] == 1).and_then(|v| v["payload"].as_array().cloned()).unwrap_or_default()),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Vec::new()),
            Err(e) => Err(e.into()),
        }
    }
    fn save(&mut self, name: &str, kind: &str, payload: Vec<Value>) -> R<()> {
        let (file, id) = (self.routine_file(name)?, self.t.id());
        save_json(&file, &json!({ "type": kind, "schemaVersion": 1, "payload": payload }), &id)
    }
    fn routines(&self) -> R<Vec<Value>> {
        self.load("routines.json", "routines")
    }
    fn history(&self) -> R<Vec<Value>> {
        self.load("routine_history.json", "fireHistory")
    }
    fn keep(&mut self, list: Vec<Value>) -> R<()> {
        self.save("routines.json", "routines", list)?;
        self.emit("routine.onChanged", json!({}));
        Ok(())
    }
    // The workspace and the terminal a routine names, as the stores hold them now (on any floor).
    fn target_of(&mut self, workspace_id: &Value, terminal_id: &Value) -> (Option<Value>, Option<Value>) {
        let Some(workspace) = workspace_id.as_str().and_then(|id| self.ws.get(id).ok()).map(|w| w["workspace"].clone()) else { return (None, None) };
        let raw = self.ws.raw(st(workspace_id)).map(|r| r["workspace"].clone()).unwrap_or_else(|_| workspace.clone());
        let all: Vec<Value> = std::iter::once(&raw).chain(raw["floors"].as_array().into_iter().flatten()).flat_map(|fl| nodes(fl).to_vec()).collect();
        let terminal = terminal_id.as_str().and_then(|t| all.iter().map(|n| &n["content"]["terminal"]["_0"]).find(|x| x["id"] == t).cloned());
        (Some(workspace), terminal)
    }

    /// One fire of a routine: what it does and what is written down. Answers the outcome.
    pub(crate) fn routine_fire(&mut self, id: &str, manual: bool) -> R<String> {
        let routine = self.routines()?.into_iter().find(|r| r["id"] == id).ok_or_else(|| fail("unknown-routine", id))?;
        let (workspace, terminal) = self.target_of(&routine["workspaceId"], &routine["terminalId"]);
        let now = (self.t.clock)();
        let name = |t: &Option<Value>| t.as_ref().map(|t| crate::ipc::js_text(&t["name"]));
        let mut activity = None;
        let (outcome, body) = if routine["terminalId"].is_null() {
            ("reminder", crate::ipc::js_text(&routine["prompt"]))
        } else if !terminal.as_ref().is_some_and(|t| (self.o.is_running)(st(&t["id"]))) {
            ("terminalNotRunning", format!("'{}' is not running", name(&terminal).unwrap_or("?".into())))
        } else {
            let t = terminal.as_ref().unwrap();
            let awaits = self.chat_awaits(st(&t["id"]));
            let state = if !manual && routine["skipIfBusy"] == true { Some((self.o.activity_of)(st(&t["id"]), awaits)) } else { None };
            match state.filter(|a| a != "idle") {
                Some(a) => {
                    let body = format!("'{}' is {}", name(&terminal).unwrap(), if a == "working" { "busy" } else { "in an unknown state" });
                    activity = Some(a);
                    ("skippedWhileBusy", body)
                }
                None => match (self.o.deliver)(st(&t["id"]), st(&routine["prompt"])) {
                    Ok(()) => ("sentToTerminal", format!("Sent to {}", name(&terminal).unwrap())),
                    Err(_) => ("terminalNotRunning", format!("'{}' is not running", name(&terminal).unwrap())),
                },
            }
        };
        // The routine is read again: it may have been changed or removed while the prompt was on its way.
        let mut list = self.routines()?;
        if let Some(at) = list.iter().position(|r| r["id"] == id) {
            list[at]["fireCount"] = num(list[at]["fireCount"].as_f64().unwrap_or(0.0) + 1.0);
            list[at]["lastFiredAt"] = iso(now).into();
            if spent(&list[at], now) {
                list.remove(at); // spent: removed, as observed; its history stays
            }
            self.keep(list)?;
        }
        let mut row = json!({ "id": self.t.id(), "routineId": routine["id"], "routineName": routine["name"], "prompt": routine["prompt"], "firedAt": iso(now), "outcome": outcome, "terminalName": name(&terminal) });
        if let Some(a) = activity {
            row["activity"] = a.into(); // own field: what was known of the terminal when the fire was skipped
        }
        let mut history = self.history()?;
        history.push(row);
        let skip = history.len().saturating_sub(HISTORY_KEPT);
        self.save("routine_history.json", "fireHistory", history.split_off(skip))?;
        self.emit("routine.onChanged", json!({}));
        if routine["notifyOnFire"] == true && outcome != "skippedWhileBusy" {
            let title = if outcome == "sentToTerminal" || outcome == "reminder" { crate::ipc::js_text(&routine["name"]) } else { format!("{} · Skipped", crate::ipc::js_text(&routine["name"])) };
            let subtitle = workspace.as_ref().map_or(String::new(), |w| crate::ipc::js_text(&w["name"]));
            if let Err(e) = (self.o.notify)(&json!({ "title": title, "subtitle": subtitle, "body": body })) {
                eprintln!("routine not notified: {e}");
            }
        }
        Ok(outcome.into())
    }

    /// Every enabled routine that is due is fired once. Answers [id, outcome] of each fire.
    pub fn routines_tick(&mut self) -> R<Vec<(String, String)>> {
        let now = (self.t.clock)();
        let mut fired = Vec::new();
        for r in self.routines()? {
            let id = st(&r["id"]).to_string();
            if r["isEnabled"] != true || self.firing.contains(&id) || next_due(&r).is_none_or(|due| due > now) {
                continue;
            }
            self.firing.insert(id.clone());
            let outcome = self.routine_fire(&id, false);
            self.firing.remove(&id);
            fired.push((id, outcome?));
        }
        Ok(fired)
    }

    /// At the start of the app: a routine whose terminal or workspace is gone is switched off (it would only fail).
    pub fn routines_start(&mut self) {
        let Ok(mut list) = self.routines() else { return };
        let mut changed = false;
        for r in list.iter_mut() {
            let (workspace, terminal) = self.target_of(&r["workspaceId"], &r["terminalId"]);
            if r["isEnabled"] == true && (workspace.is_none() || (!r["terminalId"].is_null() && terminal.is_none())) {
                r["isEnabled"] = false.into();
                changed = true;
            }
        }
        if changed
            && let Err(e) = self.save("routines.json", "routines", list) {
                eprintln!("routines not switched off: {e}");
            }
    }

    pub(crate) fn routine_list(&self) -> R<Value> {
        let mut history = self.history()?;
        history.reverse();
        Ok(json!({ "routines": self.routines()?, "history": history }))
    }

    /// Nova Rotina and Editar Rotina: with an id the routine is changed and keeps its count and its dates.
    pub(crate) fn routine_save(&mut self, input: &Value) -> R<Value> {
        if !input["name"].as_str().is_some_and(|n| !n.trim().is_empty() && utf16(n) <= 200) {
            return Err(fail("invalid-name", ""));
        }
        if !input["prompt"].as_str().is_some_and(|p| utf16(p) <= 20000) {
            return Err(fail("invalid-prompt", ""));
        }
        if !input["workspaceId"].as_str().is_some_and(|w| !w.is_empty()) {
            return Err(fail("invalid-workspace", ""));
        }
        let terminal_id = input["terminalId"].clone();
        if !terminal_id.is_null() && !terminal_id.is_string() {
            return Err(fail("invalid-terminal", ""));
        }
        let (workspace, terminal) = self.target_of(&input["workspaceId"], &terminal_id);
        if workspace.is_none() {
            return Err(fail("unknown-workspace", st(&input["workspaceId"])));
        }
        if !terminal_id.is_null() && terminal.is_none() {
            return Err(fail("unknown-terminal", st(&terminal_id)));
        }
        let mut list = self.routines()?;
        let old = match input.get("id") {
            None => None,
            Some(id) => Some(list.iter().find(|r| r["id"] == *id).cloned().ok_or_else(|| fail("unknown-routine", crate::ipc::js_text(id)))?),
        };
        let mut routine = match &old {
            Some(o) => o.clone(),
            None => json!({ "id": self.t.id(), "fireCount": 0, "lastFiredAt": null, "createdAt": iso((self.t.clock)()), "isEnabled": true }),
        };
        let skip = match input.get("skipIfBusy") {
            None => old.as_ref().is_some_and(|o| o["skipIfBusy"] == true),
            Some(v) => *v == true,
        };
        for (k, v) in [("name", json!(st(&input["name"]).trim())), ("prompt", input["prompt"].clone()), ("workspaceId", input["workspaceId"].clone()), ("terminalId", terminal_id),
            ("schedule", schedule_of(&input["schedule"])?), ("endRepeat", end_of(&input["endRepeat"])?), ("notifyOnFire", json!(input["notifyOnFire"] != false)), ("skipIfBusy", json!(skip))] {
            routine[k] = v;
        }
        match &old {
            Some(_) => list.iter_mut().filter(|r| r["id"] == routine["id"]).for_each(|r| *r = routine.clone()),
            None => list.push(routine.clone()),
        }
        self.keep(list)?;
        Ok(routine)
    }

    pub(crate) fn routine_set_enabled(&mut self, id: &str, enabled: bool) -> R<Value> {
        let mut list = self.routines()?;
        let now = (self.t.clock)();
        let r = list.iter_mut().find(|r| r["id"] == id).ok_or_else(|| fail("unknown-routine", id))?;
        r["isEnabled"] = enabled.into();
        // Switched on again, it does not make up for the time it was off.
        if enabled && !r["lastFiredAt"].is_null() && next_due(r).unwrap_or(0) < now {
            r["lastFiredAt"] = iso(now).into();
        }
        self.keep(list)?;
        Ok(json!(true))
    }

    pub(crate) fn routine_delete(&mut self, id: &str) -> R<Value> {
        let list = self.routines()?;
        if !list.iter().any(|r| r["id"] == id) {
            return Err(fail("unknown-routine", id));
        }
        self.keep(list.into_iter().filter(|r| r["id"] != id).collect())?;
        Ok(json!(true))
    }

    pub(crate) fn routine_clear_history(&mut self) -> R<Value> {
        self.save("routine_history.json", "fireHistory", Vec::new())?;
        self.emit("routine.onChanged", json!({}));
        Ok(json!(true))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testutil::*;
    use std::collections::HashMap;
    use std::sync::atomic::{AtomicBool, AtomicI64, Ordering::SeqCst};
    use std::sync::{Arc, Mutex};

    const T0: i64 = 1_794_916_800_000; // 2026-11-17T12:00:00.000Z

    #[derive(Default)]
    struct State {
        now: AtomicI64,
        fail: AtomicBool,
        running: Mutex<Vec<String>>,
        activity: Mutex<HashMap<String, String>>,
        sent: Mutex<Vec<(String, String, i64)>>,
        notes: Mutex<Vec<Value>>,
    }
    fn world(files: &[(&str, &str)]) -> (Tmp, Inner, Arc<State>, std::sync::mpsc::Receiver<(String, Value)>) {
        let tmp = Tmp::new("ork-routines-");
        for (name, text) in files {
            write(tmp.join("data").join(name), text);
        }
        let state = Arc::new(State::default());
        state.now.store(T0, SeqCst);
        state.running.lock().unwrap().push("T".into());
        let mut n = 0;
        let mut o = options("NOW");
        o.new_id = Box::new(move || { n += 1; format!("R{n}") });
        let (s1, s2, s3, s4, s5) = (state.clone(), state.clone(), state.clone(), state.clone(), state.clone());
        o.clock = Box::new(move || s1.now.load(SeqCst));
        o.is_running = Box::new(move |id| s2.running.lock().unwrap().iter().any(|x| x == id));
        o.activity_of = Box::new(move |id, _| s3.activity.lock().unwrap().get(id).cloned().unwrap_or("idle".into()));
        o.deliver = Box::new(move |id, prompt| {
            if s4.fail.load(SeqCst) { return Err("not delivered".into()) }
            s4.sent.lock().unwrap().push((id.into(), prompt.into(), s4.now.load(SeqCst) - T0));
            Ok(())
        });
        o.notify = Box::new(move |note| { s5.notes.lock().unwrap().push(note.clone()); Ok(()) });
        let (mut i, rx) = open(&tmp, o);
        i.ws.new_id = Box::new(|| "W".into());
        create_workspace(&mut i, "");
        seed(&mut i, "W", |d| {
            d["name"] = "Rotinas UAT".into();
            d["nodes"] = json!([{ "content": { "terminal": { "_0": { "id": "T", "name": "UAT" } } } }, { "content": { "terminal": { "_0": { "id": "T2", "name": "Outro" } } } }]);
        });
        (tmp, i, state, rx)
    }
    fn every20() -> Value {
        json!({ "name": "Rotina UAT", "prompt": "eco rotina UAT", "workspaceId": "W", "terminalId": "T", "schedule": { "kind": "interval", "seconds": 20 }, "endRepeat": { "kind": "afterCount", "count": 2 } })
    }
    fn with(mut a: Value, b: Value) -> Value {
        a.as_object_mut().unwrap().extend(obj(b));
        a
    }
    fn stored(tmp: &Tmp, name: &str) -> Value {
        json_of(tmp.join("data").join(name))
    }
    fn tick(i: &mut Inner) -> Vec<(String, String)> {
        i.routines_tick().unwrap()
    }
    fn pair(id: &Value, outcome: &str) -> (String, String) {
        (st(id).into(), outcome.into())
    }

    #[test]
    fn the_measured_run_every_20_s_twice_then_the_routine_is_gone_and_its_history_stays() {
        let (tmp, mut i, s, _) = world(&[]);
        let made = ok(&mut i, "routine.save", json!([every20()]));
        assert_eq!(stored(&tmp, "routines.json"), json!({ "type": "routines", "schemaVersion": 1, "payload": [{ "id": made["id"], "fireCount": 0, "lastFiredAt": null, "createdAt": "2026-11-17T12:00:00.000Z", "isEnabled": true, "name": "Rotina UAT", "prompt": "eco rotina UAT",
            "workspaceId": "W", "terminalId": "T", "schedule": { "kind": "interval", "seconds": 20 }, "endRepeat": { "kind": "afterCount", "count": 2 }, "notifyOnFire": true, "skipIfBusy": false }] }));
        assert_eq!(tick(&mut i), [pair(&made["id"], "sentToTerminal")]);
        let r = &stored(&tmp, "routines.json")["payload"][0];
        assert_eq!([&r["fireCount"], &r["lastFiredAt"]], [&json!(1), &json!("2026-11-17T12:00:00.000Z")]);
        for later in [1000, 10000, 19999] {
            s.now.store(T0 + later, SeqCst);
            assert!(tick(&mut i).is_empty(), "nothing at {later} ms");
        }
        s.now.store(T0 + 20000, SeqCst);
        assert_eq!(tick(&mut i), [pair(&made["id"], "sentToTerminal")]);
        assert_eq!(*s.sent.lock().unwrap(), [("T".into(), "eco rotina UAT".into(), 0), ("T".into(), "eco rotina UAT".into(), 20000)]);
        assert_eq!(stored(&tmp, "routines.json")["payload"], json!([]), "spent after its count");
        let h = stored(&tmp, "routine_history.json");
        assert_eq!([&h["type"], &h["schemaVersion"]], [&json!("fireHistory"), &json!(1)]);
        assert_eq!(h["payload"].as_array().unwrap().iter().map(|r| json!([r["routineId"], r["routineName"], r["prompt"], r["firedAt"], r["outcome"], r["terminalName"]])).collect::<Vec<_>>(),
            [json!([made["id"], "Rotina UAT", "eco rotina UAT", "2026-11-17T12:00:00.000Z", "sentToTerminal", "UAT"]), json!([made["id"], "Rotina UAT", "eco rotina UAT", "2026-11-17T12:00:20.000Z", "sentToTerminal", "UAT"])]);
        assert_eq!(*s.notes.lock().unwrap(), [json!({ "title": "Rotina UAT", "subtitle": "Rotinas UAT", "body": "Sent to UAT" }), json!({ "title": "Rotina UAT", "subtitle": "Rotinas UAT", "body": "Sent to UAT" })]);
        s.now.store(T0 + 60000, SeqCst);
        assert!(tick(&mut i).is_empty(), "nothing fires for a routine that is gone");
        assert_eq!(ok(&mut i, "routine.list", json!([]))["history"][0]["firedAt"], "2026-11-17T12:00:20.000Z", "the list shows the newest fire first");
    }

    #[test]
    fn a_switched_off_routine_never_fires_and_loses_nothing_switched_on_again_it_does_not_make_up_for_the_time_it_was_off() {
        let (tmp, mut i, s, _) = world(&[]);
        let id = ok(&mut i, "routine.save", json!([with(every20(), json!({ "endRepeat": { "kind": "never" } }))]))["id"].clone();
        tick(&mut i);
        ok(&mut i, "routine.setEnabled", json!([id, false]));
        s.now.store(T0 + 100000, SeqCst);
        assert!(tick(&mut i).is_empty());
        let r = &stored(&tmp, "routines.json")["payload"][0];
        assert_eq!([&r["isEnabled"], &r["fireCount"]], [&json!(false), &json!(1)]);
        ok(&mut i, "routine.setEnabled", json!([id, true]));
        assert!(tick(&mut i).is_empty(), "no fire for the 100 s it was off");
        s.now.fetch_add(20000, SeqCst);
        assert_eq!(tick(&mut i).len(), 1);
        assert_eq!(s.sent.lock().unwrap().len(), 2);
    }

    #[test]
    fn executar_fires_now_and_the_routine_stays_a_deleted_routine_fires_no_more() {
        let (tmp, mut i, s, _) = world(&[]);
        let id = ok(&mut i, "routine.save", json!([with(every20(), json!({ "schedule": { "kind": "daily", "hour": 9, "minute": 0 }, "endRepeat": { "kind": "never" } }))]))["id"].clone();
        assert!(tick(&mut i).is_empty(), "a daily routine made at noon is not due");
        assert_eq!(ok(&mut i, "routine.run", json!([id])), json!("sentToTerminal"));
        let p = &stored(&tmp, "routines.json")["payload"];
        assert_eq!([json!(p.as_array().unwrap().len()), p[0]["fireCount"].clone(), json!(s.sent.lock().unwrap().len())], [json!(1), json!(1), json!(1)]);
        assert_eq!(ok(&mut i, "routine.delete", json!([id])), json!(true));
        assert_eq!(refused(call(&mut i, "routine.run", json!([id]))), "unknown-routine");
        assert_eq!(refused(call(&mut i, "routine.delete", json!([id]))), "unknown-routine");
        assert_eq!(s.sent.lock().unwrap().len(), 1);
    }

    #[test]
    fn nothing_is_sent_to_a_terminal_that_is_not_running_or_is_busy_and_a_reminder_sends_nothing_each_is_written_down_as_what_it_was() {
        let (tmp, mut i, s, _) = world(&[]);
        let forever = with(every20(), json!({ "endRepeat": { "kind": "never" } }));
        let stopped = ok(&mut i, "routine.save", json!([with(forever.clone(), json!({ "name": "Parado", "terminalId": "T2" }))]));
        let busy = ok(&mut i, "routine.save", json!([with(forever.clone(), json!({ "name": "Ocupado" }))]));
        let reminder = ok(&mut i, "routine.save", json!([with(forever.clone(), json!({ "name": "Lembrete", "terminalId": null, "prompt": "beber água" }))]));
        let mut written = stored(&tmp, "routines.json");
        written["payload"].as_array_mut().unwrap().iter_mut().find(|r| r["id"] == busy["id"]).unwrap()["skipIfBusy"] = true.into();
        write(tmp.join("data/routines.json"), written.to_string());
        s.activity.lock().unwrap().insert("T".into(), "working".into());
        assert_eq!(tick(&mut i), [pair(&stopped["id"], "terminalNotRunning"), pair(&busy["id"], "skippedWhileBusy"), pair(&reminder["id"], "reminder")]);
        assert!(s.sent.lock().unwrap().is_empty());
        assert_eq!(s.notes.lock().unwrap().iter().map(|n| json!([n["title"], n["body"]])).collect::<Vec<_>>(), [json!(["Parado · Skipped", "'Outro' is not running"]), json!(["Lembrete", "beber água"])]);
        assert_eq!(stored(&tmp, "routine_history.json")["payload"].as_array().unwrap().iter().find(|r| r["routineId"] == busy["id"]).unwrap()["outcome"], "skippedWhileBusy");
        assert_eq!(ok(&mut i, "routine.run", json!([busy["id"]])), json!("sentToTerminal"));
        s.fail.store(true, SeqCst);
        assert_eq!(ok(&mut i, "routine.run", json!([busy["id"]])), json!("terminalNotRunning"));
        let quiet = ok(&mut i, "routine.save", json!([with(forever, json!({ "name": "Sem aviso", "terminalId": null, "prompt": "x", "notifyOnFire": false }))]));
        let before = s.notes.lock().unwrap().len();
        ok(&mut i, "routine.run", json!([quiet["id"]]));
        assert_eq!([json!(s.notes.lock().unwrap().len()), stored(&tmp, "routine_history.json")["payload"].as_array().unwrap().last().unwrap()["routineName"].clone()], [json!(before), json!("Sem aviso")]);
    }

    #[test]
    fn when_each_kind_is_next_due_an_interval_one_time_every_day_chosen_days_of_the_week_a_last_day_ends_it() {
        let local = |y, m, d, h, min| Local.with_ymd_and_hms(y, m, d, h, min, 0).unwrap().timestamp_millis();
        let made = local(2026, 11, 17, 12, 0); // a Tuesday
        let of = |schedule: Value, extra: Value| with(json!({ "schedule": schedule, "endRepeat": { "kind": "never" }, "fireCount": 0, "lastFiredAt": null, "createdAt": iso(made) }), extra);
        assert_eq!(next_due(&of(json!({ "kind": "interval", "seconds": 30 }), json!({}))), Some(made));
        assert_eq!(next_due(&of(json!({ "kind": "interval", "seconds": 30, "startDate": iso(local(2026, 11, 17, 13, 0)) }), json!({}))), Some(local(2026, 11, 17, 13, 0)));
        assert_eq!(next_due(&of(json!({ "kind": "interval", "seconds": 30 }), json!({ "lastFiredAt": iso(made) }))), Some(made + 30000));
        assert_eq!(next_due(&of(json!({ "kind": "once", "at": iso(local(2026, 11, 20, 8, 30)) }), json!({}))), Some(local(2026, 11, 20, 8, 30)));
        assert_eq!(next_due(&of(json!({ "kind": "once", "at": iso(local(2026, 11, 20, 8, 30)) }), json!({ "lastFiredAt": iso(made) }))), None);
        assert_eq!(next_due(&of(json!({ "kind": "daily", "hour": 9, "minute": 0 }), json!({}))), Some(local(2026, 11, 18, 9, 0)), "nine has passed today: tomorrow");
        assert_eq!(next_due(&of(json!({ "kind": "daily", "hour": 15, "minute": 30 }), json!({}))), Some(local(2026, 11, 17, 15, 30)), "later today");
        assert_eq!(next_due(&of(json!({ "kind": "weekly", "weekdays": [2, 6], "hour": 9, "minute": 0 }), json!({}))), Some(local(2026, 11, 20, 9, 0)), "the Friday of that week");
        assert_eq!(next_due(&of(json!({ "kind": "weekly", "weekdays": [3], "hour": 9, "minute": 0 }), json!({}))), Some(local(2026, 11, 24, 9, 0)), "the next Tuesday");
    }

    #[test]
    fn a_routine_is_checked_before_it_is_kept_an_edited_one_keeps_its_count_and_its_dates() {
        let (tmp, mut i, _, _) = world(&[]);
        for (bad, c) in [(json!({ "name": " " }), "invalid-name"), (json!({ "prompt": 7 }), "invalid-prompt"), (json!({ "workspaceId": "X" }), "unknown-workspace"), (json!({ "terminalId": "nope" }), "unknown-terminal"),
            (json!({ "schedule": { "kind": "interval", "seconds": 0 } }), "invalid-schedule"), (json!({ "schedule": { "kind": "daily", "hour": 24, "minute": 0 } }), "invalid-schedule"), (json!({ "schedule": { "kind": "weekly", "weekdays": [], "hour": 9, "minute": 0 } }), "invalid-schedule"),
            (json!({ "schedule": { "kind": "cron", "text": "* * * * *" } }), "invalid-schedule"), (json!({ "endRepeat": { "kind": "afterCount", "count": 0 } }), "invalid-end"), (json!({ "endRepeat": { "kind": "onDate", "date": "amanhã" } }), "invalid-end"), (json!({ "id": "nope" }), "unknown-routine")] {
            assert_eq!(refused(call(&mut i, "routine.save", json!([with(every20(), bad.clone())]))), c, "{bad}");
        }
        assert!(!tmp.join("data/routines.json").exists());
        let made = ok(&mut i, "routine.save", json!([every20()]));
        let edited = ok(&mut i, "routine.save", json!([with(every20(), json!({ "id": made["id"], "name": "Outro nome", "schedule": { "kind": "weekly", "weekdays": [5, 1], "hour": 8, "minute": 15 }, "endRepeat": { "kind": "never" } }))]));
        assert_eq!([&edited["id"], &edited["createdAt"], &edited["fireCount"], &edited["name"], &edited["schedule"]], [&made["id"], &made["createdAt"], &json!(0), &json!("Outro nome"), &json!({ "kind": "weekly", "weekdays": [1, 5], "hour": 8, "minute": 15 })]);
        assert_eq!(stored(&tmp, "routines.json")["payload"].as_array().unwrap().len(), 1);
    }

    #[test]
    fn the_option_is_the_persons_a_new_routine_holds_what_the_box_says_off_when_it_says_nothing_an_edit_changes_it_only_when_it_says_so() {
        let (tmp, mut i, _, _) = world(&[]);
        assert_eq!(ok(&mut i, "routine.save", json!([every20()]))["skipIfBusy"], false);
        let on = ok(&mut i, "routine.save", json!([with(every20(), json!({ "name": "Com a opção", "skipIfBusy": true }))]));
        assert_eq!(on["skipIfBusy"], true);
        assert_eq!(ok(&mut i, "routine.save", json!([with(every20(), json!({ "id": on["id"], "name": "Editada sem falar da opção" }))]))["skipIfBusy"], true);
        assert_eq!(ok(&mut i, "routine.save", json!([with(every20(), json!({ "id": on["id"], "name": "Desligada", "skipIfBusy": false }))]))["skipIfBusy"], false);
        assert_eq!(stored(&tmp, "routines.json")["payload"].as_array().unwrap().iter().find(|r| r["id"] == on["id"]).unwrap()["skipIfBusy"], false);
    }

    #[test]
    fn with_the_option_a_routine_is_sent_only_to_a_terminal_known_to_be_idle() {
        let (tmp, mut i, s, _) = world(&[]);
        let forever = with(every20(), json!({ "endRepeat": { "kind": "never" } }));
        let careful = ok(&mut i, "routine.save", json!([with(forever.clone(), json!({ "name": "Cuidadosa", "skipIfBusy": true }))]));
        let plain = ok(&mut i, "routine.save", json!([with(forever, json!({ "name": "Simples" }))]));
        let round = |i: &mut Inner, activity: &str| {
            s.activity.lock().unwrap().insert("T".into(), activity.into());
            s.now.fetch_add(20000, SeqCst);
            let mut r = tick(i);
            r.sort();
            r
        };
        let expect = |a: &str, b: &str| { let mut v = vec![pair(&careful["id"], a), pair(&plain["id"], b)]; v.sort(); v };
        assert_eq!(round(&mut i, "working"), expect("skippedWhileBusy", "sentToTerminal"));
        assert_eq!(round(&mut i, "unknown"), expect("skippedWhileBusy", "sentToTerminal"));
        assert_eq!(round(&mut i, "idle"), expect("sentToTerminal", "sentToTerminal"));
        let rows: Vec<Value> = stored(&tmp, "routine_history.json")["payload"].as_array().unwrap().iter().filter(|r| r["routineId"] == careful["id"]).map(|r| json!([r["outcome"], r["activity"]])).collect();
        assert_eq!(rows, [json!(["skippedWhileBusy", "working"]), json!(["skippedWhileBusy", "unknown"]), json!(["sentToTerminal", null])]);
        assert_eq!(s.sent.lock().unwrap().iter().map(|x| x.2 / 1000).collect::<Vec<_>>(), [20, 40, 60, 60]);
        assert_eq!(stored(&tmp, "routines.json")["payload"].as_array().unwrap().iter().find(|r| r["id"] == careful["id"]).unwrap()["fireCount"], 3);
        assert_eq!(s.notes.lock().unwrap().iter().filter(|n| st(&n["title"]).starts_with("Cuidadosa")).map(|n| n["title"].clone()).collect::<Vec<_>>(), [json!("Cuidadosa")]);
    }

    #[test]
    fn with_no_activity_signal_at_all_the_state_is_unknown_and_unknown_is_never_read_as_free() {
        let (_tmp, mut i, s, _) = world(&[]);
        i.o.activity_of = Options::default().activity_of;
        let made = ok(&mut i, "routine.save", json!([with(every20(), json!({ "endRepeat": { "kind": "never" }, "skipIfBusy": true }))]));
        assert_eq!(tick(&mut i), [pair(&made["id"], "skippedWhileBusy")]);
        assert!(s.sent.lock().unwrap().is_empty());
    }

    #[test]
    fn a_chat_message_still_waiting_for_its_answer_is_told_to_the_activity_check() {
        let (_tmp, mut i, s, _) = world(&[]);
        i.o.activity_of = Box::new(|_, awaits| if awaits { "working" } else { "idle" }.into());
        let made = ok(&mut i, "routine.save", json!([with(every20(), json!({ "endRepeat": { "kind": "never" }, "skipIfBusy": true }))]));
        ok(&mut i, "chat.send", json!(["W", "T", "oi"]));
        s.now.fetch_add(20000, SeqCst);
        assert_eq!(tick(&mut i), [pair(&made["id"], "skippedWhileBusy")]);
    }

    #[test]
    fn at_the_start_a_routine_whose_terminal_is_gone_is_switched_off_and_one_that_came_due_while_the_app_was_closed_fires_once_then_goes_on_at_its_period() {
        let b = json!({ "prompt": "p", "workspaceId": "W", "endRepeat": { "kind": "never" }, "isEnabled": true, "notifyOnFire": true, "skipIfBusy": true, "fireCount": 3, "createdAt": "2026-11-10T12:00:00.000Z" });
        let routines = json!({ "type": "routines", "schemaVersion": 1, "payload": [
            with(b.clone(), json!({ "id": "gone", "name": "Sem terminal", "terminalId": "apagado", "schedule": { "kind": "interval", "seconds": 60 }, "lastFiredAt": "2026-11-17T11:59:30.000Z" })),
            with(b.clone(), json!({ "id": "late", "name": "Atrasada", "terminalId": "T", "schedule": { "kind": "interval", "seconds": 60 }, "lastFiredAt": "2026-11-17T09:00:00.000Z" })),
            with(b.clone(), json!({ "id": "other", "name": "Outro espaço", "workspaceId": "X", "terminalId": null, "schedule": { "kind": "interval", "seconds": 60 }, "lastFiredAt": "2026-11-17T09:00:00.000Z" })),
            with(b, json!({ "id": "kept", "name": "Com script", "terminalId": "T", "schedule": { "kind": "daily", "hour": 9, "minute": 0 }, "lastFiredAt": "2026-11-17T12:00:00.000Z", "preRunScript": "exit 0", "isEnabled": false }))] }).to_string();
        let (tmp, mut i, s, _) = world(&[("routines.json", &routines)]);
        i.routines_start();
        let now = stored(&tmp, "routines.json")["payload"].clone();
        assert_eq!(now.as_array().unwrap().iter().map(|r| json!([r["id"], r["isEnabled"]])).collect::<Vec<_>>(), [json!(["gone", false]), json!(["late", true]), json!(["other", false]), json!(["kept", false])]);
        assert_eq!(now[3]["preRunScript"], "exit 0", "a field this app does not use is kept as it was");
        assert_eq!(tick(&mut i), [("late".into(), "sentToTerminal".into())], "three hours late: one fire for the whole time");
        s.now.store(T0 + 59999, SeqCst);
        assert!(tick(&mut i).is_empty(), "and not once for each minute that was missed");
        s.now.store(T0 + 60000, SeqCst);
        assert_eq!(tick(&mut i), [("late".into(), "sentToTerminal".into())], "it goes on at its period");
    }

    #[test]
    fn the_history_is_cleared_without_touching_the_routines_files_of_another_form_read_as_empty() {
        let (_tmp, mut i, _, rx) = world(&[("routine_history.json", "{ half"), ("routines.json", r#"{"type":"other","schemaVersion":1,"payload":[{"id":"x"}]}"#)]);
        assert_eq!(ok(&mut i, "routine.list", json!([])), json!({ "routines": [], "history": [] }));
        let id = ok(&mut i, "routine.save", json!([with(every20(), json!({ "endRepeat": { "kind": "never" } }))]))["id"].clone();
        ok(&mut i, "routine.run", json!([id]));
        assert_eq!(ok(&mut i, "routine.list", json!([]))["history"].as_array().unwrap().len(), 1);
        assert_eq!(ok(&mut i, "routine.clearHistory", json!([])), json!(true));
        let l = ok(&mut i, "routine.list", json!([]));
        assert_eq!([l["history"].clone(), json!(l["routines"].as_array().unwrap().len())], [json!([]), json!(1)]);
        assert!(rx.try_iter().any(|(name, _)| name == "routine.onChanged"));
    }
}
