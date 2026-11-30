//! Port of desktop/drawings.cjs: the drawings of a workspace. This is the trust boundary: the contract only bounds
//! the size of the argument, every field is checked here.
use crate::*;

pub const SHAPES: [&str; 16] = ["rectangle", "ellipse", "triangle", "diamond", "hexagon", "oval", "parallelogram", "star", "cloud", "heart", "xBox", "checkBox",
    "blockArrowLeft", "blockArrowUp", "blockArrowDown", "blockArrowRight"];
const LINES: [&str; 2] = ["line", "arrow"];
const MAX_POINTS: usize = 5000;
const MAX_COORD: f64 = 1e7;
const REQUIRED: [&str; 12] = ["tool", "color", "lineWidth", "opacity", "origin", "size", "originalSize", "points", "rotation", "strokePattern", "textFontSize", "isLocked"];
// Own (BUGS #428): `roughness`, Excalidraw's hand-drawn look of a shape or a line (0 smooth, up to 3).
const CREATABLE: [&str; 18] = ["roughness", "tool", "color", "lineWidth", "opacity", "origin", "size", "originalSize", "points", "rotation", "strokePattern", "textFontSize", "isLocked",
    "fillStyle", "cornerRadius", "sourceConnection", "targetConnection", "textContent"];
// What a change may touch. The tool and the original size are fixed when it is made (a line may become an arrow).
const PATCHABLE: [&str; 18] = ["roughness", "tool", "sourceConnection", "targetConnection", "color", "lineWidth", "opacity", "origin", "size", "points", "rotation", "strokePattern", "isLocked",
    "fillStyle", "cornerRadius", "zIndex", "textContent", "textFontSize"];

fn tool(v: &Value) -> bool {
    // Own (BUGS #428): "text", a box of text with no line of its own.
    v.as_str().is_some_and(|s| ["pen", "brush", "arrow", "highlighter", "line", "text"].contains(&s) || SHAPES.contains(&s))
}
fn two_point(t: &str) -> bool {
    LINES.contains(&t) || SHAPES.contains(&t) || t == "text"
}
fn finite(v: &Value, min: f64, max: f64) -> bool {
    v.as_f64().is_some_and(|x| x >= min && x <= max)
}
fn pair(v: &Value, min: f64, max: f64) -> bool {
    v.as_array().is_some_and(|a| a.len() == 2 && finite(&a[0], min, max) && finite(&a[1], min, max))
}
// An end of an arrow bound to a shape, a card or a group, with `at` along the edge when it is not its middle.
fn connection(v: &Value) -> bool {
    const IDS: [&str; 3] = ["drawingId", "nodeId", "groupId"];
    let Some(m) = v.as_object() else { return v.is_null() };
    m.keys().all(|k| IDS.contains(&k.as_str()) || k == "edge" || k == "at")
        && IDS.iter().filter(|k| m.contains_key(**k)).count() == 1
        && IDS.iter().all(|k| m.get(*k).is_none_or(|x| x.as_str().is_some_and(|s| !s.is_empty() && utf16(s) <= 100)))
        && m.get("edge").and_then(Value::as_str).is_some_and(|e| ["left", "top", "right", "bottom"].contains(&e))
        && m.get("at").is_none_or(|a| finite(a, 0.0, 1.0))
}
fn field_ok(key: &str, v: &Value) -> bool {
    let one_of = |all: &[&str]| v.as_str().is_some_and(|s| all.contains(&s));
    match key {
        "tool" => tool(v),
        "color" => bands::hex_color(v),
        "lineWidth" => finite(v, 0.5, 1000.0),
        "opacity" => finite(v, 0.0, 1.0),
        "origin" => pair(v, -MAX_COORD, MAX_COORD),
        "size" | "originalSize" => pair(v, 1.0, MAX_COORD),
        "points" => v.as_array().is_some_and(|a| a.len() >= 2 && a.len() <= MAX_POINTS && a.iter().all(|p| pair(p, -MAX_COORD, MAX_COORD))),
        "rotation" => finite(v, -360000.0, 360000.0),
        "strokePattern" => one_of(&["solid", "dashed", "dotted"]),
        "textFontSize" => finite(v, 1.0, 1000.0),
        "textContent" => v.as_str().is_some_and(|s| utf16(s) <= 10000),
        "isLocked" => v.is_boolean(),
        "fillStyle" => one_of(&["noFill", "hachure", "crossHatch", "tint", "solidOpaque"]),
        "cornerRadius" => finite(v, 0.0, 1000.0),
        "roughness" => finite(v, 0.0, 3.0),
        "zIndex" => v.as_f64().is_some_and(|x| x.fract() == 0.0 && x.abs() <= 1e9),
        "sourceConnection" | "targetConnection" => connection(v),
        _ => false,
    }
}
fn check_fields(value: &Value, allowed: &[&str], at: &str) -> R<()> {
    let m = value.as_object().ok_or_else(|| store("invalid-drawing", at))?;
    for (key, v) in m {
        if !allowed.contains(&key.as_str()) {
            return Err(store("unknown-drawing-field", format!("{at}.{key}")));
        }
        if !field_ok(key, v) {
            return Err(store("invalid-drawing-field", format!("{at}.{key}")));
        }
    }
    Ok(())
}
fn check_shape(item: &Value, at: &str) -> R<()> {
    let t = st(&item["tool"]);
    if two_point(t) && item["points"].as_array().map_or(0, Vec::len) != 2 {
        return Err(store("invalid-drawing-field", format!("{at}.points")));
    }
    for key in ["fillStyle", "cornerRadius", "textContent"] {
        if item.get(key).is_some() && !SHAPES.contains(&t) && !(t == "text" && key == "textContent") {
            return Err(store("invalid-drawing-field", format!("{at}.{key}")));
        }
    }
    for key in ["sourceConnection", "targetConnection"] {
        if item.get(key).is_some_and(|v| !v.is_null()) && t != "arrow" {
            return Err(store("invalid-drawing-field", format!("{at}.{key}")));
        }
    }
    Ok(())
}

impl Inner {
    /// A new item on top of every card and drawing. Its id and zIndex are made here, never taken from the page.
    pub(crate) fn drawing_create(&mut self, g: &str, id: &str, item: &Value) -> R<Value> {
        self.change(g, id, |d, t| {
            check_fields(item, &CREATABLE, "drawing")?;
            if let Some(key) = REQUIRED.iter().find(|k| item.get(**k).is_none()) {
                return Err(store("missing-drawing-field", format!("drawing.{key}")));
            }
            check_shape(item, "drawing")?;
            let top = top_z(nodes(d)).max(top_z(list(d, "drawings")));
            let mut stored = item.clone();
            stored["id"] = t.id().into();
            stored["zIndex"] = num(top + 1.0);
            list(d, "drawings").push(stored);
            Ok(())
        })
    }

    /// Known fields of one item the list holds.
    pub(crate) fn drawing_patch(&mut self, g: &str, id: &str, drawing_id: &str, patch: &Value) -> R<Value> {
        self.change(g, id, |d, _| {
            let items = list(d, "drawings");
            let i = items.iter().position(|x| x["id"] == drawing_id).ok_or_else(|| store("unknown-drawing", drawing_id))?;
            check_fields(patch, &PATCHABLE, "patch")?;
            let old = st(&items[i]["tool"]);
            if let Some(next) = patch.get("tool").and_then(Value::as_str)
                && next != old && !(LINES.contains(&old) && LINES.contains(&next)) {
                    return Err(store("invalid-drawing-field", "patch.tool"));
                }
            let mut next = items[i].clone();
            next.as_object_mut().unwrap().extend(patch.as_object().unwrap().clone());
            check_shape(&next, "patch")?;
            items[i] = next;
            Ok(())
        })
    }

    /// Every id must be one the list holds: an unknown id refuses the whole call, nothing is removed.
    pub(crate) fn drawing_delete(&mut self, g: &str, id: &str, drawing_ids: &[String]) -> R<Value> {
        self.change(g, id, |d, _| {
            let items = list(d, "drawings");
            if let Some(x) = drawing_ids.iter().find(|x| !items.iter().any(|item| item["id"] == x.as_str())) {
                return Err(store("unknown-drawing", x));
            }
            items.retain(|item| !drawing_ids.iter().any(|x| item["id"] == x.as_str()));
            Ok(())
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testutil::*;

    fn pen() -> Value {
        json!({ "tool": "pen", "color": "#FF3B30", "lineWidth": 3, "opacity": 1, "origin": [9570, 9630], "size": [200, 40], "originalSize": [200, 40],
            "points": [[0, 20], [7, 17], [200, 20]], "rotation": 0, "strokePattern": "solid", "textFontSize": 20, "isLocked": false })
    }
    fn rectangle() -> Value {
        with(pen(), json!({ "tool": "rectangle", "points": [[0, 0], [180, 40]], "size": [180, 40], "originalSize": [180, 40], "fillStyle": "noFill" }))
    }
    fn with(mut a: Value, b: Value) -> Value {
        a.as_object_mut().unwrap().extend(obj(b));
        a
    }
    fn world(drawings: Value) -> (Tmp, Inner, String) {
        let tmp = Tmp::new("ork-drawings-");
        let mut n = 0;
        let mut o = options("NOW");
        o.new_id = Box::new(move || { n += 1; format!("d{n}") });
        let (mut i, _) = open(&tmp, o);
        let w = create_workspace(&mut i, "");
        seed(&mut i, &w, |d| {
            d["nodes"] = json!([{ "id": "n1", "zIndex": 5, "frame": [[0, 0], [60, 41]], "content": { "textBlock": { "_0": { "fontSize": 24, "isMonospaced": true, "text": "a" } } } }]);
            d["drawings"] = drawings;
        });
        (tmp, i, w)
    }
    fn drawings(i: &Inner, w: &str) -> Value {
        file(i, w)["drawings"].clone()
    }
    fn err<E: std::fmt::Display>(r: Result<Value, E>) -> String {
        r.err().unwrap().to_string()
    }

    #[test]
    fn create_stores_the_item_with_a_host_id_and_a_z_index_above_every_card_and_drawing_and_answers_the_public_workspace() {
        let (_t, mut i, w) = world(json!([with(pen(), json!({ "id": "old", "zIndex": 7 }))]));
        let g = generation(&mut i, &w);
        let shown = i.call("drawing.create", vec![json!(w), pen()], Some(g.clone())).unwrap();
        assert_ne!(shown["generation"], json!(g));
        assert_eq!(shown["nodes"][0]["frame"], json!({ "x": 0, "y": 0, "width": 60, "height": 41 }));
        let made = &drawings(&i, &w)[1];
        assert_eq!([&made["id"], &made["zIndex"], &made["points"]], [&json!("d1"), &json!(8), &pen()["points"]]);
    }

    #[test]
    fn create_refuses_an_id_from_the_page_unknown_fields_and_tools_bad_colours_numbers_and_points() {
        let many: Vec<Value> = (0..5001).map(|x| json!([x, 0])).collect();
        let mut no_rotation = pen();
        no_rotation.as_object_mut().unwrap().shift_remove("rotation");
        let bad = [with(pen(), json!({ "id": "mine" })), with(pen(), json!({ "zIndex": 3 })), with(pen(), json!({ "extra": 1 })), with(pen(), json!({ "tool": "spray" })), with(pen(), json!({ "color": "red" })),
            with(pen(), json!({ "color": "#FF3B3" })), with(pen(), json!({ "lineWidth": 1e300 })), with(pen(), json!({ "opacity": 2 })), with(pen(), json!({ "origin": [1] })), with(pen(), json!({ "points": [[0, 0]] })),
            with(pen(), json!({ "points": [[0, 0], [1, "x"]] })), with(pen(), json!({ "points": many })), with(pen(), json!({ "strokePattern": "wavy" })), with(pen(), json!({ "cornerRadius": 4 })),
            with(rectangle(), json!({ "fillStyle": "gradient" })), with(rectangle(), json!({ "cornerRadius": -1 })), with(pen(), json!({ "fillStyle": "noFill" })),
            with(rectangle(), json!({ "points": [[0, 0], [1, 1], [2, 2]] })), no_rotation];
        for item in bad {
            let (_t, mut i, w) = world(json!([]));
            let e = err(call(&mut i, "drawing.create", json!([w, item])));
            assert!(e.contains("drawing"), "{item}: {e}");
            assert_eq!(drawings(&i, &w), json!([]));
        }
        let (_t, mut i, w) = world(json!([]));
        assert_eq!(ok(&mut i, "drawing.create", json!([w, rectangle()]))["drawings"][0]["fillStyle"], "noFill");
    }

    #[test]
    fn a_stale_generation_changes_nothing() {
        let (_t, mut i, w) = world(json!([]));
        assert!(err(i.call("drawing.create", vec![json!(w), pen()], Some("W@0".into()))).contains("stale"));
        assert_eq!(drawings(&i, &w), json!([]));
    }

    #[test]
    fn patch_moves_an_item_takes_known_fields_only_and_refuses_an_id_the_list_does_not_hold() {
        let (_t, mut i, w) = world(json!([with(pen(), json!({ "id": "a", "zIndex": 6 }))]));
        ok(&mut i, "drawing.patch", json!([w, "a", { "origin": [9607, 9653] }]));
        assert_eq!(drawings(&i, &w)[0]["origin"], json!([9607, 9653]));
        assert!(err(call(&mut i, "drawing.patch", json!([w, "a", { "tool": "line" }]))).contains("invalid-drawing-field"), "a pen is never made a line");
        assert!(err(call(&mut i, "drawing.patch", json!([w, "a", { "id": "b" }]))).contains("unknown-drawing-field"));
        assert!(err(call(&mut i, "drawing.patch", json!([w, "a", { "color": "#12" }]))).contains("invalid-drawing-field"));
        assert!(err(call(&mut i, "drawing.patch", json!([w, "zz", { "origin": [0, 0] }]))).contains("unknown-drawing"));
        assert_eq!(drawings(&i, &w)[0]["tool"], "pen");
    }

    #[test]
    fn delete_many_removes_the_listed_items_an_unknown_id_refuses_the_whole_call() {
        let (_t, mut i, w) = world(json!([with(pen(), json!({ "id": "a", "zIndex": 6 })), with(pen(), json!({ "id": "b", "zIndex": 7 }))]));
        assert!(err(call(&mut i, "drawing.deleteMany", json!([w, ["a", "nope"]]))).contains("unknown-drawing"));
        assert_eq!(drawings(&i, &w).as_array().unwrap().len(), 2);
        ok(&mut i, "drawing.deleteMany", json!([w, ["a"]]));
        assert_eq!(drawings(&i, &w).as_array().unwrap().iter().map(|x| x["id"].clone()).collect::<Vec<_>>(), [json!("b")]);
    }

    #[test]
    fn a_workspace_without_a_drawings_list_gets_one() {
        let (_t, mut i, w) = world(json!([]));
        seed(&mut i, &w, |d| { d.as_object_mut().unwrap().shift_remove("drawings"); });
        ok(&mut i, "drawing.create", json!([w, pen()]));
        assert_eq!(drawings(&i, &w).as_array().unwrap().len(), 1);
    }

    #[test]
    fn observed_patterns_fills_and_a_changed_corner_radius_are_stored_z_index_is_patchable_for_front_and_back() {
        let (_t, mut i, w) = world(json!([]));
        ok(&mut i, "drawing.create", json!([w, with(pen(), json!({ "strokePattern": "dotted" }))]));
        ok(&mut i, "drawing.create", json!([w, with(rectangle(), json!({ "fillStyle": "tint", "cornerRadius": 5 }))]));
        let d = drawings(&i, &w);
        let rows: Vec<Value> = d.as_array().unwrap().iter().map(|x| json!([x["strokePattern"], x["fillStyle"], x["cornerRadius"]])).collect();
        assert_eq!(rows, [json!(["dotted", null, null]), json!(["solid", "tint", 5])]);
        ok(&mut i, "drawing.patch", json!([w, "d2", { "zIndex": -1, "fillStyle": "crossHatch", "cornerRadius": 0 }]));
        let x = &drawings(&i, &w)[1];
        assert_eq!([&x["zIndex"], &x["fillStyle"], &x["cornerRadius"]], [&json!(-1), &json!("crossHatch"), &json!(0)]);
        assert!(err(call(&mut i, "drawing.patch", json!([w, "d1", { "fillStyle": "tint" }]))).contains("invalid-drawing-field"));
        assert!(err(call(&mut i, "drawing.patch", json!([w, "d2", { "zIndex": 1.5 }]))).contains("invalid-drawing-field"));
    }

    #[test]
    fn an_end_point_of_a_line_moves_through_points_only_keeping_two_points() {
        let line = with(pen(), json!({ "tool": "line", "points": [[0, 0], [200, 50]], "size": [200, 50], "originalSize": [200, 50], "id": "l", "zIndex": 6 }));
        let (_t, mut i, w) = world(json!([line]));
        ok(&mut i, "drawing.patch", json!([w, "l", { "points": [[0, 0], [240, -10]] }]));
        assert_eq!(drawings(&i, &w)[0]["points"], json!([[0, 0], [240, -10]]));
        assert!(err(call(&mut i, "drawing.patch", json!([w, "l", { "points": [[0, 0], [1, 1], [2, 2]] }]))).contains("invalid-drawing-field"));
    }

    #[test]
    fn the_sixteen_shapes_are_stored_with_two_points_fill_and_radius() {
        // The list of the page (ui/src/drawing/shapes.js) is read by the JS test; here it is the table above.
        let (_t, mut i, w) = world(json!([]));
        ok(&mut i, "drawing.create", json!([w, with(rectangle(), json!({ "tool": "blockArrowUp", "fillStyle": "crossHatch", "cornerRadius": 3 }))]));
        assert_eq!([drawings(&i, &w)[0]["tool"].clone(), drawings(&i, &w)[0]["fillStyle"].clone()], [json!("blockArrowUp"), json!("crossHatch")]);
        assert!(err(call(&mut i, "drawing.create", json!([w, with(rectangle(), json!({ "tool": "star", "points": [[0, 0], [1, 1], [2, 2]] }))]))).contains("invalid-drawing-field"));
        assert!(err(call(&mut i, "drawing.create", json!([w, with(rectangle(), json!({ "tool": "spiral" }))]))).contains("invalid-drawing-field"));
    }

    // BUGS #428: Excalidraw's hand-drawn look and its text box.
    #[test]
    fn a_rough_shape_and_a_text_box_are_stored() {
        let (_t, mut i, w) = world(json!([]));
        ok(&mut i, "drawing.create", json!([w, with(rectangle(), json!({ "tool": "diamond", "roughness": 1 }))]));
        ok(&mut i, "drawing.create", json!([w, with(pen(), json!({ "tool": "text", "points": [[0, 0], [180, 40]], "size": [180, 40], "originalSize": [180, 40], "textContent": "Olá" }))]));
        assert_eq!([drawings(&i, &w)[0]["roughness"].clone(), drawings(&i, &w)[1]["textContent"].clone()], [json!(1), json!("Olá")]);
        assert!(err(call(&mut i, "drawing.create", json!([w, with(rectangle(), json!({ "roughness": 9 }))]))).contains("invalid-drawing-field"));
        assert!(err(call(&mut i, "drawing.create", json!([w, with(rectangle(), json!({ "tool": "text", "fillStyle": "tint" }))]))).contains("invalid-drawing-field"));
    }

    #[test]
    fn a_line_may_become_an_arrow_and_back_nothing_else_changes_its_tool() {
        let (_t, mut i, w) = world(json!([with(pen(), json!({ "tool": "line", "points": [[0, 0], [200, 0]], "id": "l", "zIndex": 2 }))]));
        ok(&mut i, "drawing.patch", json!([w, "l", { "tool": "arrow", "points": [[200, 0], [0, 0]] }]));
        assert_eq!(drawings(&i, &w)[0]["tool"], "arrow");
        assert!(err(call(&mut i, "drawing.patch", json!([w, "l", { "tool": "rectangle" }]))).contains("invalid-drawing-field"));
    }

    #[test]
    fn an_arrow_stores_the_ends_it_is_bound_to_other_tools_and_malformed_bindings_are_refused() {
        let (_t, mut i, w) = world(json!([]));
        ok(&mut i, "drawing.create", json!([w, with(pen(), json!({ "tool": "arrow", "points": [[0, 0], [200, 0]], "targetConnection": { "drawingId": "r", "edge": "left" } }))]));
        let id = drawings(&i, &w)[0]["id"].clone();
        assert_eq!(drawings(&i, &w)[0]["targetConnection"], json!({ "drawingId": "r", "edge": "left" }));
        ok(&mut i, "drawing.patch", json!([w, id, { "sourceConnection": { "nodeId": "n", "edge": "top", "at": 0.25 }, "targetConnection": null }]));
        assert_eq!(drawings(&i, &w)[0]["sourceConnection"], json!({ "nodeId": "n", "edge": "top", "at": 0.25 }));
        for bad in [json!({ "drawingId": "r", "edge": "middle" }), json!({ "drawingId": "r", "nodeId": "n", "edge": "left" }), json!({ "edge": "left" }), json!({ "drawingId": "r", "edge": "left", "at": 2 }), json!({ "drawingId": "r", "edge": "left", "x": 1 })] {
            assert!(err(call(&mut i, "drawing.patch", json!([w, id, { "targetConnection": bad }]))).contains("invalid-drawing-field"));
        }
        assert!(err(call(&mut i, "drawing.create", json!([w, with(pen(), json!({ "targetConnection": { "drawingId": "r", "edge": "left" } }))]))).contains("invalid-drawing-field"));
    }

    #[test]
    fn a_shape_holds_the_text_written_inside_it_and_its_size_no_other_drawing_does() {
        let (_t, mut i, w) = world(json!([]));
        ok(&mut i, "drawing.create", json!([w, with(rectangle(), json!({ "textContent": "dentro" }))]));
        ok(&mut i, "drawing.create", json!([w, pen()]));
        ok(&mut i, "drawing.patch", json!([w, "d1", { "textContent": "duas\nlinhas", "textFontSize": 140 }]));
        assert_eq!([drawings(&i, &w)[0]["textContent"].clone(), drawings(&i, &w)[0]["textFontSize"].clone()], [json!("duas\nlinhas"), json!(140)]);
        for (id, patch) in [("d2", json!({ "textContent": "x" })), ("d1", json!({ "textContent": 7 })), ("d1", json!({ "textFontSize": 0 }))] {
            assert!(err(call(&mut i, "drawing.patch", json!([w, id, patch]))).contains("invalid-drawing-field"));
        }
        assert!(err(call(&mut i, "drawing.create", json!([w, with(pen(), json!({ "textContent": "x" }))]))).contains("invalid-drawing-field"));
    }
}
