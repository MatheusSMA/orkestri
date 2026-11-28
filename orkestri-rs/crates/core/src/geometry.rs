//! Placement of a new card (geometry.cjs). Our policies, not native parity claims.
use crate::{num, reply};
use serde_json::{Value, json};

const LIMIT: usize = 1024;
type R<T> = Result<T, &'static str>;
const INVALID: &str = "invalid-geometry";

#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Frame { pub x: f64, pub y: f64, pub width: f64, pub height: f64 }
impl Frame { fn json(&self) -> Value { json!({ "x": num(self.x), "y": num(self.y), "width": num(self.width), "height": num(self.height) }) } }

fn number(v: Option<&Value>, positive: bool) -> R<f64> {
    let f = v.and_then(Value::as_f64).ok_or(INVALID)?;
    if f.abs() > 1e9 || (positive && f <= 0.0) { return Err(INVALID); }
    Ok(f)
}
fn frame(v: Option<&Value>) -> R<Frame> {
    let v = v.filter(|v| v.is_object() || v.is_array()).ok_or(INVALID)?;
    Ok(Frame { x: number(v.get("x"), false)?, y: number(v.get("y"), false)?, width: number(v.get("width"), true)?, height: number(v.get("height"), true)? })
}
fn checked(f: Frame) -> R<Frame> { frame(Some(&f.json())) }
fn list(v: Option<&Value>) -> R<&Vec<Value>> { v.and_then(Value::as_array).filter(|l| l.len() <= LIMIT).ok_or(INVALID) }
fn id(v: Option<&Value>) -> R<&str> { v.and_then(Value::as_str).filter(|s| !s.is_empty() && crate::utf16_len(s) <= 256).ok_or(INVALID) }
fn context(v: &Value) -> R<&Value> { if !v.is_object() { return Err(INVALID) } id(v.get("workspaceId"))?; Ok(v) }
pub fn intersects(a: &Frame, b: &Frame, gap: f64) -> bool {
    a.x < b.x + b.width + gap && a.x + a.width + gap > b.x && a.y < b.y + b.height + gap && a.y + a.height + gap > b.y
}

// Stack is a 24-unit cascade of connected siblings; free space picks the nearest clear vertical slot with a 20-unit gutter.
fn place_node(p: &Value) -> R<Value> {
    let p = context(p)?;
    if !["stack", "freeSpace"].contains(&p["placement"].as_str().unwrap_or("")) || !["left", "right"].contains(&p["direction"].as_str().unwrap_or("")) { return Err(INVALID); }
    let occupied: Vec<Frame> = list(p.get("occupiedFrames"))?.iter().map(|f| frame(Some(f))).collect::<R<_>>()?;
    let siblings: Vec<Frame> = list(p.get("connectedSiblingFrames"))?.iter().map(|f| frame(Some(f))).collect::<R<_>>()?;
    let anchor = if p.get("terminalFrame") == Some(&Value::Null) { None } else { Some(frame(p.get("terminalFrame"))?) };
    let fallback = frame(p.get("fallbackFrame"))?;
    let (width, height) = (number(p.pointer("/size/width"), true)?, number(p.pointer("/size/height"), true)?);
    let (dx, dy) = (number(p.pointer("/offset/x"), false)?, number(p.pointer("/offset/y"), false)?);
    let base = Frame { x: anchor.map_or(fallback.x, |a| a.x + dx), y: anchor.map_or(fallback.y, |a| a.y + dy), width, height };
    if p["placement"] == "stack" {
        let f = siblings.last().map_or(base, |last| Frame { x: last.x + 24.0, y: last.y + 24.0, ..base });
        return Ok(json!({ "frame": checked(f)?.json() }));
    }
    let mut ys = vec![base.y];
    for o in &occupied {
        for y in [o.y + o.height + 20.0, o.y - height - 20.0] { if !ys.contains(&y) { ys.push(y) } }
    }
    ys.sort_by(|a, b| (a - base.y).abs().total_cmp(&(b - base.y).abs()).then(a.total_cmp(b)));
    for y in ys {
        let candidate = Frame { y, ..base };
        if !occupied.iter().any(|o| intersects(&candidate, o, 20.0)) { return Ok(json!({ "frame": checked(candidate)?.json() })); }
    }
    Err("no-free-slot")
}

// Magnetic alignment: 10-screen-pixel acquisition, 16-pixel retained target radius; parallel or grid-separated adjacent edges.

// Shelf layouts keep every size and item order; the column count closest to the target aspect first, variants cycle.

pub fn handle_geometry(ty: &str, p: &Value) -> Value {
    let r = match ty { "placeNode" => place_node(p), _ => return reply(false, json!({ "error": "unsupported-geometry-route" })) };
    match r { Ok(v) => reply(true, v), Err(e) => reply(false, json!({ "error": if e == "no-free-slot" { e } else { INVALID } })) }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn rect(x: f64, y: f64) -> Value { json!({ "x": num(x), "y": num(y), "width": 100, "height": 100 }) }
    fn place() -> Value { json!({ "workspaceId": "w", "terminalFrame": rect(500.0, 500.0), "occupiedFrames": [], "connectedSiblingFrames": [], "size": { "width": 100, "height": 100 }, "offset": { "x": -120, "y": 0 }, "direction": "left", "fallbackFrame": rect(100.0, 100.0), "placement": "freeSpace" }) }

    #[test]
    fn placement_anchor_fallback_and_free_slot() {
        let mut p = place();
        assert_eq!(handle_geometry("placeNode", &p)["result"]["frame"], rect(380.0, 500.0));
        p["occupiedFrames"] = json!([rect(380.0, 500.0)]);
        let r = handle_geometry("placeNode", &p);
        assert_eq!(r["ok"], true);
        assert_eq!(r["result"]["frame"]["y"], 380);
        assert!(!intersects(&frame(Some(&r["result"]["frame"])).unwrap(), &frame(Some(&rect(380.0, 500.0))).unwrap(), 20.0));
        p["terminalFrame"] = Value::Null;
        assert_eq!(handle_geometry("placeNode", &p)["result"]["frame"], rect(100.0, 100.0));
    }

    #[test]
    fn stack_cascades_without_mutating_input() {
        let mut p = place();
        p["placement"] = json!("stack");
        p["connectedSiblingFrames"] = json!([rect(380.0, 500.0)]);
        let before = p.to_string();
        assert_eq!(handle_geometry("placeNode", &p)["result"]["frame"], rect(404.0, 524.0));
        assert_eq!(p.to_string(), before);
    }



    #[test]
    fn malformed_and_unknown_routes_reject() {
        let with = |mut v: Value, k: &str, x: Value| { v[k] = x; v };
        for (ty, p) in [("placeNode", with(place(), "placement", json!("other"))), ("placeNode", with(place(), "occupiedFrames", json!([{ "x": null, "y": 0, "width": 100, "height": 100 }]))),
            ("placeNode", Value::Null), ("constructor", json!({}))] {
            let r = handle_geometry(ty, &p);
            assert_eq!(r["ok"], false);
            assert_eq!(r["result"].as_object().unwrap().keys().collect::<Vec<_>>(), ["error"]);
        }
    }
}
