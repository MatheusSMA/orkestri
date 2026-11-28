//! Own (owner request 2026-11-19, BUGS #75): notebook cells on the canvas, cards of kind `notebookCell`
//! `{ name, code, outputs, executionCount }` (outputs in nbformat 4's shape). Linked cells (`cellConnections`, A runs
//! before B) make a pipeline: the cells of one connected chain share one kernel and run in link order. Here: those
//! chains, what an agent reads of a cell, the outputs a card keeps, `.ipynb` both ways and the messages' signature.
//! The kernels themselves run in the app (crates/app notebook.rs); the facade answers `orkestri cell`.
use serde_json::{Value, json};
use std::collections::HashSet;

pub const KIND: &str = "notebookCell";
pub const LINKS: &str = "cellConnections";
/// JSON characters of outputs a card keeps: a card's content is refused over 262 144.
pub const KEPT: usize = 200_000;
/// Characters of one output's text a card keeps.
pub const TEXT_KEPT: usize = 20_000;

/// A cell's fields, in the stored shape (`content.notebookCell._0`) or the page's (`content.kind` + `content.notebookCell`).
pub fn fields(node: &Value) -> Option<&Value> {
    of(node, KIND)
}

fn of<'a>(node: &'a Value, kind: &str) -> Option<&'a Value> {
    node.pointer(&format!("/content/{kind}/_0")).filter(|v| v.is_object())
        .or_else(|| (node["content"]["kind"] == kind).then(|| &node["content"][kind]).filter(|v| v.is_object()))
}

/// Own (owner request 2026-11-20, BUGS #110): a block of an extension's service (an n8n node), linked to other blocks as
/// cells are (`cellConnections`): a chain of blocks is one workflow of the service.
pub const BLOCK: &str = "serviceBlock";

pub fn block(node: &Value) -> Option<&Value> {
    of(node, BLOCK)
}

/// Every chain of blocks of `w`, in run order, as `chains` orders cells.
pub fn block_chains(w: &Value) -> Vec<Vec<String>> {
    chains_by(w, |n| block(n).is_some())
}

/// The chain holding block `id` (empty when it is not a block of `w`).
pub fn block_chain_of(w: &Value, id: &str) -> Vec<String> {
    block_chains(w).into_iter().find(|c| c.iter().any(|x| x == id)).unwrap_or_default()
}

fn position(node: &Value) -> (f64, f64) {
    let (f, n) = (&node["frame"], |v: &Value| v.as_f64().unwrap_or(0.0));
    if f.is_array() { (n(&f[0][0]), n(&f[0][1])) } else { (n(&f["x"]), n(&f["y"])) }
}

/// Every pipeline of workspace `w` (a lone cell is one too): its cells in run order, each after every cell linked into
/// it; cells with no order between them go top to bottom, then left to right, and a loop is broken the same way.
pub fn chains(w: &Value) -> Vec<Vec<String>> {
    chains_by(w, |n| fields(n).is_some())
}

fn chains_by(w: &Value, member: fn(&Value) -> bool) -> Vec<Vec<String>> {
    let mut cells: Vec<(&str, (f64, f64))> = w["nodes"].as_array().into_iter().flatten().filter(|n| member(n))
        .map(|n| (n["id"].as_str().unwrap_or(""), position(n))).collect();
    cells.sort_by(|a, b| a.1.1.total_cmp(&b.1.1).then(a.1.0.total_cmp(&b.1.0)));
    let ids: Vec<&str> = cells.iter().map(|c| c.0).collect();
    let edges: Vec<(&str, &str)> = w[LINKS].as_array().into_iter().flatten()
        .filter_map(|l| Some((l["cellNodeIdA"].as_str()?, l["cellNodeIdB"].as_str()?)))
        .filter(|(a, b)| a != b && ids.contains(a) && ids.contains(b)).collect();
    let mut seen: HashSet<&str> = HashSet::new();
    let mut out = vec![];
    for start in &ids {
        if !seen.insert(start) { continue; }
        let mut chain = vec![*start];
        let mut i = 0;
        while i < chain.len() {
            for (a, b) in &edges {
                let other = if *a == chain[i] { b } else if *b == chain[i] { a } else { continue };
                if seen.insert(other) { chain.push(other); }
            }
            i += 1;
        }
        chain.sort_by_key(|c| ids.iter().position(|x| x == c));
        let mut order = vec![];
        while !chain.is_empty() {
            let free = chain.iter().position(|c| !edges.iter().any(|(a, b)| b == c && chain.contains(a))).unwrap_or(0);
            order.push(chain.remove(free).to_string());
        }
        out.push(order);
    }
    out
}

/// The pipeline holding cell `id` (empty when it is not a cell of `w`).
pub fn chain_of(w: &Value, id: &str) -> Vec<String> {
    chains(w).into_iter().find(|c| c.iter().any(|x| x == id)).unwrap_or_default()
}

/// A card's frame (x, y, width, height), in either shape.
fn rect(node: &Value) -> (f64, f64, f64, f64) {
    let (f, n) = (&node["frame"], |v: &Value| v.as_f64().unwrap_or(0.0));
    if f.is_array() { (n(&f[0][0]), n(&f[0][1]), n(&f[1][0]), n(&f[1][1])) } else { (n(&f["x"]), n(&f["y"]), n(&f["width"]), n(&f["height"])) }
}

/// Space between a cell and the one added under it.
pub const GAP: f64 = 40.0;

/// Own (owner request 2026-11-19, BUGS #90): what adding a cell after cell `after` does. `frame`: the new cell, under
/// `after` and as wide, `height` tall; `moved`: the cells after it in its pipeline that are under it, moved down to make
/// room (id, their new frame); `rewired`: the links that started at `after` (their ids), which now start at the new
/// cell, so a cell added in the middle of a pipeline goes between `after` and the cells it fed. `after` then feeds it.
pub struct Insert {
    pub frame: (f64, f64, f64, f64),
    pub moved: Vec<(String, (f64, f64, f64, f64))>,
    pub rewired: Vec<String>,
}

pub fn insert_after(w: &Value, after: &str, height: f64) -> Option<Insert> {
    let nodes = w["nodes"].as_array()?;
    let (x, y, width, h) = rect(nodes.iter().find(|n| n["id"] == after && fields(n).is_some())?);
    let chain = chain_of(w, after);
    let later = &chain[chain.iter().position(|c| c == after).map_or(chain.len(), |i| i + 1)..];
    let moved = later.iter().filter_map(|c| nodes.iter().find(|n| n["id"] == c.as_str()).map(|n| (c.clone(), rect(n))))
        .filter(|(_, r)| r.1 >= y + h).map(|(c, r)| (c, (r.0, r.1 + height + GAP, r.2, r.3))).collect();
    let rewired = w[LINKS].as_array().into_iter().flatten().filter(|l| l["cellNodeIdA"] == after).filter_map(|l| l["id"].as_str().map(str::to_owned)).collect();
    Some(Insert { frame: (x, y + h + GAP, width, height), moved, rewired })
}

/// The cells of `w` by id with the names the agents use: its own (`Cell N` without one), made distinct.
pub fn names(w: &Value) -> Vec<(String, String)> {
    let cells: Vec<&Value> = w["nodes"].as_array().into_iter().flatten().filter(|n| fields(n).is_some()).collect();
    let given: Vec<String> = cells.iter().enumerate().map(|(i, n)| match fields(n).and_then(|f| f["name"].as_str()).map(str::trim) {
        Some(name) if !name.is_empty() => name.to_string(),
        _ => format!("Cell {}", i + 1),
    }).collect();
    cells.iter().zip(crate::host::facade::distinct(&given)).map(|(n, name)| (n["id"].as_str().unwrap_or("").to_string(), name)).collect()
}

/// A text without its terminal colours (`\x1b[...m`, as tracebacks come).
pub fn plain(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut chars = s.chars().peekable();
    while let Some(c) = chars.next() {
        if c != '\x1b' { out.push(c); continue; }
        if chars.peek() == Some(&'[') {
            chars.next();
            for d in chars.by_ref() { if d.is_ascii_alphabetic() { break; } }
        }
    }
    out
}

/// nbformat's multiline string: a string, or a list of strings joined.
pub fn joined(v: &Value) -> String {
    match v {
        Value::Array(parts) => parts.iter().filter_map(Value::as_str).collect(),
        _ => v.as_str().unwrap_or("").to_string(),
    }
}

/// At most `max` characters of `text`: its end, which is where a result or an error is, after a line saying how much went.
pub fn clip(text: &str, max: usize) -> String {
    let n = text.chars().count();
    if n <= max { return text.to_string(); }
    let tail: String = text.chars().skip(n - max).collect();
    format!("… ({} characters above)\n{tail}", n - max)
}

/// The text of outputs as an agent reads them: streams, results, errors with their traceback; a picture as the path of
/// a PNG written for it (`image_dir`, None: only `[image/png]`).
pub fn outputs_text(outputs: &[Value], image_dir: Option<(&std::path::Path, &str)>) -> String {
    let mut out: Vec<String> = vec![];
    for (k, o) in outputs.iter().enumerate() {
        match o["output_type"].as_str().unwrap_or("") {
            "stream" => out.push(joined(&o["text"]).trim_end_matches('\n').to_string()),
            "error" => {
                let trace: Vec<String> = o["traceback"].as_array().into_iter().flatten().filter_map(Value::as_str).map(plain).collect();
                let trace = trace.join("\n");
                let lines: Vec<&str> = trace.lines().collect();
                let tail = lines[lines.len().saturating_sub(20)..].join("\n");
                out.push(if tail.trim().is_empty() { format!("{}: {}", joined(&o["ename"]), joined(&o["evalue"])) } else { tail });
            }
            _ => {
                let data = &o["data"];
                if let Some(png) = data["image/png"].as_str() {
                    let shown = image_dir.and_then(|(dir, cell)| {
                        let path = dir.join(format!("cell-{cell}-{k}.png"));
                        std::fs::create_dir_all(dir).ok()?;
                        std::fs::write(&path, crate::b64_decode(&png.replace(['\n', '\r'], ""))).ok()?;
                        Some(format!("[image/png: {}]", path.display()))
                    });
                    out.push(shown.unwrap_or_else(|| "[image/png]".into()));
                } else if !data["text/plain"].is_null() {
                    out.push(joined(&data["text/plain"]));
                }
            }
        }
    }
    out.retain(|l| !l.is_empty());
    out.join("\n")
}

/// What an agent reads of a cell (`see`, `cell read`, `cell run`): its name, execution count and place in its pipeline,
/// its code and its outputs, short.
pub fn describe(name: &str, f: &Value, place: Option<(usize, usize)>, image_dir: Option<(&std::path::Path, &str)>) -> String {
    let count = f["executionCount"].as_i64().map_or(" ".into(), |n| n.to_string());
    let mut out = format!("cell {} [{count}]", json!(name));
    if let Some((i, n)) = place.filter(|p| p.1 > 1) { out += &format!(", {i} of {n} in its pipeline"); }
    let code: Vec<&str> = f["code"].as_str().unwrap_or("").lines().collect();
    out += "\ncode:\n";
    out += &code.iter().take(60).map(|l| format!("  {l}")).collect::<Vec<_>>().join("\n");
    if code.len() > 60 { out += &format!("\n  … {} more lines", code.len() - 60); }
    let text = outputs_text(f["outputs"].as_array().map_or(&[], Vec::as_slice), image_dir);
    if text.is_empty() { out += "\noutputs: none"; } else { out += &format!("\noutputs:\n{}", clip(&text, 4000)); }
    out
}

/// The outputs a card keeps: each text at most TEXT_KEPT characters, then pictures dropped (the largest first) and
/// then the last outputs until the whole fits in KEPT.
pub fn kept(outputs: &[Value]) -> Vec<Value> {
    let mut out: Vec<Value> = outputs.iter().map(|o| {
        let mut o = o.clone();
        for key in ["text", "evalue"] { if o.get(key).is_some() { o[key] = json!(clip(&joined(&o[key]), TEXT_KEPT)); } }
        if o["data"]["text/plain"].is_string() || o["data"]["text/plain"].is_array() { o["data"]["text/plain"] = json!(clip(&joined(&o["data"]["text/plain"]), TEXT_KEPT)); }
        if let Some(trace) = o["traceback"].as_array() { o["traceback"] = json!([clip(&trace.iter().filter_map(Value::as_str).collect::<Vec<_>>().join("\n"), TEXT_KEPT)]); }
        o
    }).collect();
    let size = |v: &[Value]| serde_json::to_string(v).map_or(0, |s| s.len());
    while size(&out) > KEPT {
        let Some(big) = (0..out.len()).filter(|i| out[*i]["data"]["image/png"].is_string()).max_by_key(|i| out[*i]["data"]["image/png"].as_str().map_or(0, str::len)) else { break };
        out[big]["data"] = json!({ "text/plain": "[image not kept: too large]" });
    }
    while size(&out) > KEPT && !out.is_empty() { out.pop(); }
    out
}

/// One pipeline as an nbformat 4.5 notebook: a code cell per (id, fields), in that order, with its outputs.
pub fn to_ipynb(cells: &[(&str, &Value)]) -> Value {
    let cells: Vec<Value> = cells.iter().map(|(id, f)| json!({ "cell_type": "code", "id": id, "metadata": { "orkestri": { "name": f["name"] } },
        "execution_count": f["executionCount"], "source": f["code"].as_str().unwrap_or(""), "outputs": f["outputs"].as_array().cloned().unwrap_or_default() })).collect();
    json!({ "nbformat": 4, "nbformat_minor": 5, "cells": cells,
        "metadata": { "kernelspec": { "name": "python3", "display_name": "Python 3", "language": "python" }, "language_info": { "name": "python" } } })
}

/// The code cells of an nbformat 4 notebook as cell fields `{ name, code, outputs, executionCount }` (multiline strings
/// joined); its markdown and raw cells are left out.
pub fn from_ipynb(nb: &Value) -> Result<Vec<Value>, String> {
    if nb["nbformat"].as_i64() != Some(4) { return Err("not an nbformat 4 notebook".into()); }
    let cells = nb["cells"].as_array().ok_or("a notebook without cells")?;
    Ok(cells.iter().filter(|c| c["cell_type"] == "code").map(|c| {
        let outputs: Vec<Value> = c["outputs"].as_array().into_iter().flatten().map(|o| {
            let mut o = o.clone();
            if o.get("text").is_some() { o["text"] = json!(joined(&o["text"])); }
            if let Some(data) = o["data"].as_object() {
                o["data"] = Value::Object(data.iter().filter(|(k, _)| matches!(k.as_str(), "text/plain" | "image/png")).map(|(k, v)| (k.clone(), json!(joined(v)))).collect());
            }
            o
        }).collect();
        json!({ "name": c["metadata"]["orkestri"]["name"].as_str().unwrap_or(""), "code": joined(&c["source"]), "outputs": kept(&outputs), "executionCount": c["execution_count"] })
    }).collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cell(id: &str, x: i64, y: i64, name: &str) -> Value {
        json!({ "id": id, "frame": [[x, y], [500, 300]], "content": { KIND: { "_0": { "name": name, "code": "" } } } })
    }
    fn link(a: &str, b: &str) -> Value { json!({ "id": format!("{a}{b}"), "cellNodeIdA": a, "cellNodeIdB": b }) }

    #[test]
    fn linked_cells_run_in_link_order_and_lone_ones_alone() {
        // C was linked before A, A before B: C, A, B, whatever their places; D stands alone; the note is no cell.
        let w = json!({ "nodes": [cell("A", 0, 0, "a"), cell("B", 0, 400, "b"), cell("C", 600, 900, "c"), cell("D", 0, 2000, "d"),
            { "id": "N", "frame": [[0, 0], [10, 10]], "content": { "stickyNote": { "_0": {} } } }],
            "cellConnections": [link("A", "B"), link("C", "A")] });
        assert_eq!(chains(&w), [vec!["C", "A", "B"], vec!["D"]]);
        assert_eq!(chain_of(&w, "B"), ["C", "A", "B"]);
        assert!(chain_of(&w, "N").is_empty());
    }

    // BUGS #90: a cell added after another goes under it; in the middle of a pipeline, between it and the next one,
    // the cells after it that are under it moving down.
    #[test]
    fn a_cell_added_after_another_goes_under_it_and_between_it_and_the_next() {
        let w = json!({ "nodes": [cell("A", 0, 0, ""), cell("B", 0, 340, ""), cell("C", 0, 680, ""), cell("X", 900, 0, "")],
            "cellConnections": [link("A", "B"), link("B", "C")] });
        let i = insert_after(&w, "A", 320.0).unwrap();
        assert_eq!(i.frame, (0.0, 340.0, 500.0, 320.0));
        assert_eq!(i.moved, [("B".to_string(), (0.0, 700.0, 500.0, 300.0)), ("C".to_string(), (0.0, 1040.0, 500.0, 300.0))]);
        assert_eq!(i.rewired, ["AB"]);
        let last = insert_after(&w, "C", 320.0).unwrap();
        assert!(last.frame == (0.0, 1020.0, 500.0, 320.0) && last.moved.is_empty() && last.rewired.is_empty(), "the end of the pipeline");
        assert!(insert_after(&w, "nobody", 320.0).is_none());
    }

    #[test]
    fn cells_with_no_order_between_them_and_loops_go_by_place() {
        // A branch (A before B and C): B above C; a loop X → Y → X starts at the top one.
        let w = json!({ "nodes": [cell("A", 0, 0, ""), cell("C", 0, 800, ""), cell("B", 900, 400, ""), cell("Y", 0, 3000, ""), cell("X", 0, 2000, "")],
            "cellConnections": [link("A", "B"), link("A", "C"), link("X", "Y"), link("Y", "X"), link("A", "gone")] });
        assert_eq!(chains(&w), [vec!["A", "B", "C"], vec!["X", "Y"]]);
        // The page's shape of a card reads the same.
        let page = json!({ "nodes": [{ "id": "P", "frame": { "x": 0, "y": 0, "width": 9, "height": 9 }, "content": { "kind": KIND, KIND: { "name": "p" } } }] });
        assert_eq!(chains(&page), [vec!["P"]]);
    }

    #[test]
    fn names_are_distinct_and_a_cell_without_one_is_numbered() {
        let w = json!({ "nodes": [cell("A", 0, 0, "Load"), cell("B", 0, 0, "load"), cell("C", 0, 0, " ")] });
        assert_eq!(names(&w), [("A".into(), "Load".into()), ("B".into(), "load (2)".into()), ("C".into(), "Cell 3".into())]);
    }

    #[test]
    fn an_agent_reads_code_and_outputs_short_with_the_traceback_uncoloured() {
        let f = json!({ "code": "x = 1\nprint(x)", "executionCount": 3, "outputs": [
            { "output_type": "stream", "name": "stdout", "text": ["1\n", "2\n"] },
            { "output_type": "execute_result", "execution_count": 3, "data": { "text/plain": "42", "image/png": null } },
            { "output_type": "error", "ename": "ZeroDivisionError", "evalue": "division by zero", "traceback": ["\u{1b}[0;31mZeroDivisionError\u{1b}[0m: division by zero"] }] });
        assert_eq!(describe("Calc", &f, Some((2, 3)), None),
            "cell \"Calc\" [3], 2 of 3 in its pipeline\ncode:\n  x = 1\n  print(x)\noutputs:\n1\n2\n42\nZeroDivisionError: division by zero");
        assert_eq!(describe("Solo", &json!({ "code": "" }), Some((1, 1)), None), "cell \"Solo\" [ ]\ncode:\n\noutputs: none");
        let dir = crate::temp_dir("cells");
        let png = json!([{ "output_type": "display_data", "data": { "image/png": crate::b64_encode(b"\x89PNG"), "text/plain": "<Figure>" } }]);
        let text = outputs_text(png.as_array().unwrap(), Some((&dir, "A")));
        assert!(text.starts_with("[image/png: ") && std::fs::read(dir.join("cell-A-0.png")).unwrap() == b"\x89PNG", "{text}");
        assert_eq!(clip("abcdef", 2), "… (4 characters above)\nef");
    }

    #[test]
    fn a_card_keeps_its_texts_clipped_and_drops_pictures_before_results() {
        let long = "x".repeat(TEXT_KEPT + 10);
        let picture = "A".repeat(KEPT);
        let kept = kept(&[json!({ "output_type": "stream", "name": "stdout", "text": long }),
            json!({ "output_type": "display_data", "data": { "image/png": picture, "text/plain": "<Figure>" } }),
            json!({ "output_type": "execute_result", "data": { "text/plain": "ok" } })]);
        assert_eq!(kept.len(), 3);
        assert!(kept[0]["text"].as_str().unwrap().ends_with(&"x".repeat(TEXT_KEPT)) && kept[0]["text"].as_str().unwrap().starts_with("… (10 characters above)"));
        assert_eq!(kept[1]["data"], json!({ "text/plain": "[image not kept: too large]" }));
        assert_eq!(kept[2]["data"]["text/plain"], "ok");
        assert!(serde_json::to_string(&kept).unwrap().len() <= KEPT);
        let small = json!({ "output_type": "display_data", "data": { "image/png": "iVBOR" } });
        assert_eq!(super::kept(std::slice::from_ref(&small)), [small], "a picture that fits stays");
    }

    #[test]
    fn a_pipeline_goes_to_ipynb_and_back() {
        let a = json!({ "name": "Load", "code": "x = 2", "executionCount": 1, "outputs": [] });
        let b = json!({ "name": "Show", "code": "x * 3", "executionCount": 2, "outputs": [{ "output_type": "execute_result", "execution_count": 2, "data": { "text/plain": "6" }, "metadata": {} }] });
        let nb = to_ipynb(&[("a", &a), ("b", &b)]);
        assert_eq!((nb["nbformat"].clone(), nb["cells"][1]["source"].clone(), nb["cells"][1]["id"].clone()), (json!(4), json!("x * 3"), json!("b")));
        assert_eq!(from_ipynb(&nb).unwrap(), [a, b]);
        // A notebook of Jupyter: lists of lines, a markdown cell, data other than text and PNG.
        let theirs = json!({ "nbformat": 4, "nbformat_minor": 4, "metadata": {}, "cells": [
            { "cell_type": "markdown", "metadata": {}, "source": ["# Title"] },
            { "cell_type": "code", "metadata": {}, "execution_count": null, "source": ["import os\n", "os.getcwd()"],
              "outputs": [{ "output_type": "execute_result", "execution_count": 5, "metadata": {}, "data": { "text/plain": ["'C:\\\\'"], "text/html": ["<b>x</b>"] } }] }] });
        let cells = from_ipynb(&theirs).unwrap();
        assert_eq!(cells, [json!({ "name": "", "code": "import os\nos.getcwd()", "executionCount": null, "outputs": [{ "output_type": "execute_result", "execution_count": 5, "metadata": {}, "data": { "text/plain": "'C:\\\\'" } }] })]);
        assert!(from_ipynb(&json!({ "nbformat": 3 })).is_err());
    }
}
