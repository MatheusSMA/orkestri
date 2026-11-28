// ui/src/canvas/align.js: Alinhar and Organizar of a selection of cards. Pure: frames in, the frames that change out.
use super::{Frame, js_round};

pub const ORGANISE_GAP: f64 = 40.0;
const ROW_SLACK: f64 = 12.0; // cards whose tops are this close are read as one row

type Framed = (String, Frame);

fn moved_only(before: &[Framed], next: Vec<Framed>) -> Vec<Framed> {
    next.into_iter().filter(|(id, f)| before.iter().find(|(b, _)| b == id).is_some_and(|(_, b)| f.x != b.x || f.y != b.y)).collect()
}

/// `how` is one of left, centreX, right, top, centreY, bottom, spreadX, spreadY. Answers the cards that move.
pub fn aligned(how: &str, frames: &[Framed]) -> Vec<Framed> {
    if frames.len() < 2 {
        return vec![];
    }
    let fs = || frames.iter().map(|(_, f)| f);
    let left = fs().map(|f| f.x).fold(f64::INFINITY, f64::min);
    let right = fs().map(|f| f.x + f.width).fold(f64::NEG_INFINITY, f64::max);
    let top = fs().map(|f| f.y).fold(f64::INFINITY, f64::min);
    let bottom = fs().map(|f| f.y + f.height).fold(f64::NEG_INFINITY, f64::max);
    let place = |f: &Frame| -> Option<Frame> {
        let mut f = *f;
        match how {
            "left" => f.x = left,
            "right" => f.x = right - f.width,
            "centreX" => f.x = js_round((left + right) / 2.0 - f.width / 2.0),
            "top" => f.y = top,
            "bottom" => f.y = bottom - f.height,
            "centreY" => f.y = js_round((top + bottom) / 2.0 - f.height / 2.0),
            _ => return None,
        }
        Some(f)
    };
    let next: Vec<Framed> = if place(&frames[0].1).is_some() {
        frames.iter().map(|(id, f)| (id.clone(), place(f).unwrap())).collect()
    } else if how == "spreadX" || how == "spreadY" {
        if frames.len() < 3 {
            return vec![];
        }
        let x = how == "spreadX";
        let at = |f: &Frame| if x { f.x } else { f.y };
        let size = |f: &Frame| if x { f.width } else { f.height };
        let mut order = frames.to_vec();
        order.sort_by(|a, b| (at(&a.1) - at(&b.1)).total_cmp(&0.0).then((size(&a.1) - size(&b.1)).total_cmp(&0.0)));
        let (first, last) = (&order[0].1, &order[order.len() - 1].1);
        let span = at(last) + size(last) - at(first);
        let gap = (span - order.iter().map(|(_, f)| size(f)).sum::<f64>()) / (order.len() - 1) as f64;
        let mut cursor = at(first);
        order.into_iter().map(|(id, mut f)| {
            let s = size(&f);
            if x { f.x = js_round(cursor) } else { f.y = js_round(cursor) }
            cursor += s + gap;
            (id, f)
        }).collect()
    } else {
        return vec![];
    };
    moved_only(frames, next)
}

/// Organizar (own rule, align.js): the cards in reading order stood in a grid of equal cells, GAP apart, from the top left
/// of their box; the number of columns is the one closest in shape to the view (`aspect`), and `variant` walks the others.
pub fn organised(frames: &[Framed], aspect: f64, variant: i64) -> Vec<Framed> {
    if frames.len() < 2 {
        return vec![];
    }
    let mut by_top = frames.to_vec();
    by_top.sort_by(|a, b| a.1.y.total_cmp(&b.1.y).then(a.1.x.total_cmp(&b.1.x)));
    let mut rows: Vec<Vec<Framed>> = vec![];
    for entry in by_top {
        match rows.last_mut() {
            Some(row) if (entry.1.y - row[0].1.y).abs() <= ROW_SLACK => row.push(entry),
            _ => rows.push(vec![entry]),
        }
    }
    let order: Vec<Framed> = rows.into_iter().flat_map(|mut row| {
        row.sort_by(|a, b| a.1.x.total_cmp(&b.1.x));
        row
    }).collect();
    let n = order.len();
    let fs = || frames.iter().map(|(_, f)| f);
    let cell_w = fs().map(|f| f.width).fold(f64::NEG_INFINITY, f64::max);
    let cell_h = fs().map(|f| f.height).fold(f64::NEG_INFINITY, f64::max);
    let left = fs().map(|f| f.x).fold(f64::INFINITY, f64::min);
    let top = fs().map(|f| f.y).fold(f64::INFINITY, f64::min);
    let shape = |columns: usize| {
        let lines = n.div_ceil(columns) as f64;
        (columns as f64 * (cell_w + ORGANISE_GAP) - ORGANISE_GAP) / (lines * (cell_h + ORGANISE_GAP) - ORGANISE_GAP)
    };
    let off = |c: usize| (shape(c) / aspect).ln().abs();
    let best = (1..=n).reduce(|a, b| if off(b) < off(a) { b } else { a }).unwrap();
    // best, +1, -1, +2, -2, ... over the column counts that exist, each once.
    let mut walk = vec![best];
    let mut step = 1;
    while walk.len() < n {
        for columns in [best as i64 + step, best as i64 - step] {
            if columns >= 1 && columns <= n as i64 {
                walk.push(columns as usize);
            }
        }
        step += 1;
    }
    let columns = walk[variant.rem_euclid(walk.len() as i64) as usize];
    let next = order.into_iter().enumerate().map(|(i, (id, mut f))| {
        f.x = left + (i % columns) as f64 * (cell_w + ORGANISE_GAP);
        f.y = top + (i / columns) as f64 * (cell_h + ORGANISE_GAP);
        (id, f)
    }).collect();
    moved_only(frames, next)
}

#[cfg(test)]
mod tests {
    // align.test.cjs
    use super::*;
    use std::collections::BTreeMap;

    fn card(id: &str, x: f64, y: f64, width: f64, height: f64) -> Framed {
        (id.into(), Frame { x, y, width, height })
    }
    fn frames() -> Vec<Framed> {
        vec![card("a", 0.0, 0.0, 100.0, 50.0), card("b", 300.0, 80.0, 200.0, 100.0), card("c", 120.0, 400.0, 60.0, 60.0)]
    }
    fn moved(list: Vec<Framed>) -> BTreeMap<String, (f64, f64)> {
        list.into_iter().map(|(id, f)| (id, (f.x, f.y))).collect()
    }
    fn map(pairs: &[(&str, f64, f64)]) -> BTreeMap<String, (f64, f64)> {
        pairs.iter().map(|(id, x, y)| (id.to_string(), (*x, *y))).collect()
    }

    #[test]
    fn each_way_of_aligning_moves_only_the_cards_not_there_yet() {
        assert_eq!(moved(aligned("left", &frames())), map(&[("b", 0.0, 80.0), ("c", 0.0, 400.0)]));
        assert_eq!(moved(aligned("right", &frames())), map(&[("a", 400.0, 0.0), ("c", 440.0, 400.0)]));
        assert_eq!(moved(aligned("centreX", &frames())), map(&[("a", 200.0, 0.0), ("b", 150.0, 80.0), ("c", 220.0, 400.0)]));
        assert_eq!(moved(aligned("top", &frames())), map(&[("b", 300.0, 0.0), ("c", 120.0, 0.0)]));
        assert_eq!(moved(aligned("bottom", &frames())), map(&[("a", 0.0, 410.0), ("b", 300.0, 360.0)]));
        assert_eq!(moved(aligned("centreY", &frames())), map(&[("a", 0.0, 205.0), ("b", 300.0, 180.0), ("c", 120.0, 200.0)]));
        let before = frames();
        assert!(aligned("left", &before).iter().all(|(id, f)| before.iter().any(|(b, g)| b == id && g.width == f.width && g.height == f.height)));
    }

    #[test]
    fn distributing_leaves_the_outer_cards_and_needs_three() {
        assert_eq!(moved(aligned("spreadX", &frames())), map(&[("c", 170.0, 400.0)]));
        assert_eq!(moved(aligned("spreadY", &frames())), map(&[("b", 300.0, 175.0)]));
        assert!(aligned("spreadX", &frames()[..2]).is_empty());
        assert!(aligned("left", &frames()[..1]).is_empty());
        assert!(aligned("diagonal", &frames()).is_empty());
    }

    #[test]
    fn organizar_stands_the_cards_in_a_grid_shaped_like_the_view() {
        let scattered = vec![card("d", 900.0, 700.0, 200.0, 100.0), card("a", 100.0, 50.0, 200.0, 100.0), card("c", 130.0, 420.0, 160.0, 100.0), card("b", 640.0, 55.0, 200.0, 80.0)];
        let placed: BTreeMap<String, [f64; 4]> = organised(&scattered, 2.0, 0).into_iter().map(|(id, f)| (id, [f.x, f.y, f.width, f.height])).collect();
        let g = ORGANISE_GAP;
        let want: BTreeMap<String, [f64; 4]> = [("b", [340.0, 50.0, 200.0, 80.0]), ("c", [100.0, 150.0 + g, 160.0, 100.0]), ("d", [100.0 + 200.0 + g, 150.0 + g, 200.0, 100.0])]
            .into_iter().map(|(id, f)| (id.to_string(), f)).collect();
        assert_eq!(placed, want);
        let xy = |aspect| organised(&scattered, aspect, 0).into_iter().map(|(id, f)| (id, f.x, f.y)).collect::<Vec<_>>();
        assert_eq!(xy(0.3), [("b".into(), 100.0, 190.0), ("c".into(), 100.0, 330.0), ("d".into(), 100.0, 470.0)]);
        assert_eq!(xy(12.0), [("b".into(), 340.0, 50.0), ("c".into(), 580.0, 50.0), ("d".into(), 820.0, 50.0)]);
    }

    #[test]
    fn organizar_again_walks_through_the_shapes() {
        let cards: Vec<Framed> = ["a", "b", "c", "d"].iter().enumerate().map(|(i, id)| card(id, i as f64 * 300.0, i as f64 * 37.0, 200.0, 100.0)).collect();
        let columns_of = |variant| {
            let moved = organised(&cards, 2.0, variant);
            let mut xs: Vec<i64> = cards.iter().map(|(id, f)| moved.iter().find(|(m, _)| m == id).map_or(f.x, |(_, g)| g.x) as i64).collect();
            xs.sort();
            xs.dedup();
            xs.len()
        };
        assert_eq!((0..5).map(columns_of).collect::<Vec<_>>(), [2, 3, 1, 4, 2]);
        let tidy = organised(&cards, 2.0, 0);
        let after: Vec<Framed> = cards.iter().map(|(id, f)| (id.clone(), tidy.iter().find(|(m, _)| m == id).map_or(*f, |(_, g)| *g))).collect();
        assert!(organised(&after, 2.0, 0).is_empty());
        assert!(organised(&cards[..1], 4.0 / 3.0, 0).is_empty());
    }
}
