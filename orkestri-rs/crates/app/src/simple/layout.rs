// Own (owner request 2026-11-19, ROADMAP item 4): the layout of the simple view. One tab per card the canvas shows (a
// member of a band or a stack stays in its holder), and pages, each a tree of splits ending in panes that show one
// card each (or none: an empty pane offers the cards). Stored in the workspace document under `simpleView`
// (simple/mod.rs), with the mode the workspace is shown in.
// Own (owner request 2026-11-19, BUGS #68): pages, any split right or down, the dividers dragged (the ratio of each
// split is stored), a pane moved onto another pane's edge.
use eframe::egui::{Pos2, Rect, Vec2};
use serde_json::{Value, json};

/// Between two panes: the divider a person drags.
pub const GAP: f32 = 9.75;
/// The least a pane may be: its bar and a few lines of its card.
pub const MIN: Vec2 = Vec2::new(240.0, 160.0);

/// A page's panes: a pane shows a card ("" an empty pane), a split shares its room between two parts, `a` on the left
/// (`row`) or on top, `ratio` of the room going to `a`.
#[derive(Clone, Debug, PartialEq)]
pub enum Tree {
    Pane(String),
    Split { row: bool, ratio: f32, a: Box<Tree>, b: Box<Tree> },
}

/// The side of a pane where a split puts the new pane.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Side {
    Left,
    Right,
    Top,
    Bottom,
}

/// A divider between the two parts of a split: `split` its place in the tree (pre-order), `area` the split's room,
/// `rect` the gap a person drags, `min` the least room of each part along the split.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Divider {
    pub split: usize,
    pub row: bool,
    pub area: Rect,
    pub rect: Rect,
    pub min: (f32, f32),
}

impl Tree {
    fn of(v: &Value) -> Tree {
        match v {
            Value::Object(o) => Tree::Split {
                row: o.get("row").and_then(Value::as_bool).unwrap_or(true),
                ratio: o.get("ratio").and_then(Value::as_f64).map_or(0.5, |r| (r as f32).clamp(0.05, 0.95)),
                a: Box::new(Tree::of(&v["a"])),
                b: Box::new(Tree::of(&v["b"])),
            },
            v => Tree::Pane(v.as_str().unwrap_or_default().to_owned()),
        }
    }

    fn json(&self) -> Value {
        match self {
            Tree::Pane(id) => json!(id),
            Tree::Split { row, ratio, a, b } => json!({ "row": row, "ratio": ratio, "a": a.json(), "b": b.json() }),
        }
    }

    /// The cards of the panes, in order (left before right, top before bottom).
    pub fn panes(&self) -> Vec<String> {
        match self {
            Tree::Pane(id) => vec![id.clone()],
            Tree::Split { a, b, .. } => [a.panes(), b.panes()].concat(),
        }
    }

    fn count(&self) -> usize {
        match self {
            Tree::Pane(_) => 1,
            Tree::Split { a, b, .. } => a.count() + b.count(),
        }
    }

    /// Pane `i` itself.
    fn pane_mut(&mut self, i: usize) -> Option<&mut Tree> {
        match self {
            Tree::Pane(_) => (i == 0).then_some(self),
            Tree::Split { a, b, .. } => {
                let n = a.count();
                if i < n { a.pane_mut(i) } else { b.pane_mut(i - n) }
            }
        }
    }

    fn set(&mut self, i: usize, id: &str) {
        if let Some(pane) = self.pane_mut(i) {
            *pane = Tree::Pane(id.to_owned());
        }
    }

    /// Pane `i` cut in two, the new pane (showing `id`) on `side`.
    fn cut(&mut self, i: usize, side: Side, id: &str) {
        let Some(pane) = self.pane_mut(i) else { return };
        let old = std::mem::replace(pane, Tree::Pane(String::new()));
        let new = Tree::Pane(id.to_owned());
        let first = matches!(side, Side::Left | Side::Top);
        let (a, b) = if first { (new, old) } else { (old, new) };
        *pane = Tree::Split { row: matches!(side, Side::Left | Side::Right), ratio: 0.5, a: Box::new(a), b: Box::new(b) };
    }

    /// Pane `i` taken away: the other part of its split takes the split's room. A lone pane stays.
    fn remove(&mut self, i: usize) {
        let Tree::Split { a, b, .. } = self else { return };
        let n = a.count();
        let (here, other, j) = if i < n { (a, b, i) } else { (b, a, i - n) };
        if matches!(**here, Tree::Pane(_)) {
            let rest = std::mem::replace(&mut **other, Tree::Pane(String::new()));
            *self = rest;
        } else {
            here.remove(j);
        }
    }

    /// The least room of the tree: a pane's `MIN`, side by side the sum of the widths, stacked of the heights.
    pub fn min(&self) -> Vec2 {
        match self {
            Tree::Pane(_) => MIN,
            Tree::Split { row: true, a, b, .. } => Vec2::new(a.min().x + GAP + b.min().x, a.min().y.max(b.min().y)),
            Tree::Split { a, b, .. } => Vec2::new(a.min().x.max(b.min().x), a.min().y + GAP + b.min().y),
        }
    }

    /// The rects of the panes in `area`, in order, and the dividers of the splits.
    pub fn place(&self, area: Rect) -> (Vec<Rect>, Vec<Divider>) {
        let mut out = (vec![], vec![]);
        self.place_in(area, &mut 0, &mut out);
        out
    }

    fn place_in(&self, area: Rect, k: &mut usize, out: &mut (Vec<Rect>, Vec<Divider>)) {
        let Tree::Split { row, ratio, a, b } = self else {
            out.0.push(area);
            return;
        };
        let split = *k;
        *k += 1;
        let pick = |v: Vec2| if *row { v.x } else { v.y };
        let min = (pick(a.min()), pick(b.min()));
        let size = pick(area.size());
        let first = fit(*ratio, size, min) * (size - GAP).max(0.0);
        let (ra, gap, rb) = if *row {
            let x = area.left() + first;
            (Rect::from_min_max(area.min, Pos2::new(x, area.bottom())), Rect::from_min_max(Pos2::new(x, area.top()), Pos2::new(x + GAP, area.bottom())),
                Rect::from_min_max(Pos2::new(x + GAP, area.top()), area.max))
        } else {
            let y = area.top() + first;
            (Rect::from_min_max(area.min, Pos2::new(area.right(), y)), Rect::from_min_max(Pos2::new(area.left(), y), Pos2::new(area.right(), y + GAP)),
                Rect::from_min_max(Pos2::new(area.left(), y + GAP), area.max))
        };
        out.1.push(Divider { split, row: *row, area, rect: gap, min });
        a.place_in(ra, k, out);
        b.place_in(rb, k, out);
    }

    fn set_ratio(&mut self, k: &mut usize, split: usize, to: f32) -> bool {
        let Tree::Split { ratio, a, b, .. } = self else { return false };
        if *k == split {
            *ratio = to;
            return true;
        }
        *k += 1;
        a.set_ratio(k, split, to) || b.set_ratio(k, split, to)
    }
}

/// The share of a split's room its first part gets: `ratio`, kept so that each part has its least room (`min`) of
/// `size` (the split's width or height, the gap in it); when both cannot, each gets its share of the least.
pub fn fit(ratio: f32, size: f32, min: (f32, f32)) -> f32 {
    let room = size - GAP;
    let (low, high) = (min.0 / room, 1.0 - min.1 / room);
    if room <= 0.0 || low > high {
        return min.0 / (min.0 + min.1);
    }
    ratio.clamp(low, high)
}

/// The ratio of the divider `d` dragged to `p`.
pub fn drag(d: &Divider, p: Pos2) -> f32 {
    let (from, at, size) = if d.row { (d.area.left(), p.x, d.area.width()) } else { (d.area.top(), p.y, d.area.height()) };
    fit((at - from - GAP / 2.0) / (size - GAP), size, d.min)
}

/// Whether a pane of `size` can be cut in two along `side` with both halves at least `MIN`.
pub fn room_to_cut(size: Vec2, side: Side) -> bool {
    if matches!(side, Side::Left | Side::Right) { size.x >= 2.0 * MIN.x + GAP } else { size.y >= 2.0 * MIN.y + GAP }
}

/// A page: its name ("" for "Página N"), its tabs (each card is on one page), its panes and the one that has the
/// focus (its card is the selected one), and the tab groups folded in its row (by `Group::key`).
#[derive(Clone, Debug, PartialEq)]
pub struct Page {
    pub name: String,
    pub tabs: Vec<String>,
    pub tree: Tree,
    pub focus: usize,
    pub folded: Vec<String>,
}

impl Page {
    fn new(id: &str) -> Page {
        Page { name: String::new(), tabs: vec![], tree: Tree::Pane(id.to_owned()), focus: 0, folded: vec![] }
    }

    /// Takes card `id` off the page: its tab, and its pane (the page's last pane is left empty).
    fn drop_card(&mut self, id: &str) {
        self.tabs.retain(|t| t != id);
        while let Some(i) = self.tree.panes().iter().position(|p| p == id) {
            if self.tree.count() > 1 {
                self.tree.remove(i);
                if self.focus > i {
                    self.focus -= 1;
                }
            } else {
                self.tree.set(i, "");
            }
        }
        self.focus = self.focus.min(self.tree.count() - 1);
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Layout {
    /// The workspace is shown simple (else on the canvas).
    pub on: bool,
    pub pages: Vec<Page>,
    /// The page shown.
    pub page: usize,
}

impl Layout {
    pub fn of(v: &Value) -> Layout {
        let ids = |v: &Value| -> Vec<String> { v.as_array().into_iter().flatten().filter_map(|s| s.as_str().map(str::to_owned)).collect() };
        let index = |v: &Value| v.as_u64().unwrap_or(0) as usize;
        let mut pages: Vec<Page> = v["pages"].as_array().into_iter().flatten().map(|p| Page {
            name: p["name"].as_str().unwrap_or_default().to_owned(), tabs: ids(&p["tabs"]), tree: Tree::of(&p["tree"]), focus: index(&p["focus"]), folded: ids(&p["folded"]),
        }).collect();
        // Before pages: one to four panes, one, two side by side, one beside two stacked, or a grid.
        let old = ids(&v["panes"]);
        if pages.is_empty() && !old.is_empty() {
            let pane = |i: usize| Box::new(Tree::Pane(old[i].clone()));
            let split = |row, a, b| Box::new(Tree::Split { row, ratio: 0.5, a, b });
            let tree = match old.len() {
                1 => Tree::Pane(old[0].clone()),
                2 => *split(true, pane(0), pane(1)),
                3 => *split(true, pane(0), split(false, pane(1), pane(2))),
                _ => *split(true, split(false, pane(0), pane(3)), split(false, pane(1), pane(2))),
            };
            let focused = old.get(index(&v["focus"])).cloned().unwrap_or_default();
            let focus = tree.panes().iter().position(|p| *p == focused).unwrap_or(0);
            pages.push(Page { tree, focus, ..Page::new("") });
        }
        // Before a tab row per page (one row of every card): each page keeps the cards of its panes, the first page
        // the rest, in that row's order.
        if v["pages"].as_array().is_none_or(|p| p.iter().all(|p| p["tabs"].is_null())) {
            let all = ids(&v["tabs"]);
            let mut taken: Vec<String> = vec![];
            for page in &mut pages {
                let mine: Vec<String> = all.iter().filter(|t| page.tree.panes().contains(t) && !taken.contains(t)).cloned().collect();
                taken.extend(mine.iter().cloned());
                page.tabs = mine;
            }
            if let Some(first) = pages.first_mut() {
                first.tabs = all.iter().filter(|t| first.tabs.contains(t) || !taken.contains(t)).cloned().collect();
            }
        }
        Layout { on: v["mode"] == "simple", pages, page: index(&v["page"]) }
    }

    pub fn json(&self) -> Value {
        let pages: Vec<Value> = self.pages.iter().map(|p| json!({ "name": p.name, "tabs": p.tabs, "tree": p.tree.json(), "focus": p.focus, "folded": p.folded })).collect();
        json!({ "mode": if self.on { "simple" } else { "canvas" }, "pages": pages, "page": self.page })
    }

    /// Follows the cards of the workspace (`ids`, in its order): a card gone loses its tab and its pane (a page's last
    /// pane is left empty), a card on two pages stays on the first; a card on no page gets a tab at the end of the page
    /// shown (with no page yet, a first one shows the first card). Answers the new ids.
    pub fn sync(&mut self, ids: &[String]) -> Vec<String> {
        let fresh = self.pages.is_empty();
        let mut seen: Vec<String> = vec![];
        for page in &mut self.pages {
            let gone: Vec<String> = page.tabs.iter().chain(page.tree.panes().iter()).filter(|t| !t.is_empty())
                .filter(|t| !ids.contains(t) || seen.contains(t)).cloned().collect();
            for id in gone {
                page.drop_card(&id);
            }
            let mut mine: Vec<String> = vec![];
            page.tabs.retain(|t| if mine.contains(t) { false } else { mine.push(t.clone()); true });
            // A pane shows a card of its page only (a hand-made document, or the layout of before).
            let strays: Vec<String> = page.tree.panes().into_iter().filter(|p| !p.is_empty() && !page.tabs.contains(p)).collect();
            page.tabs.extend(strays);
            // A card shown twice in a page keeps its first pane.
            while let Some(i) = {
                let p = page.tree.panes();
                (1..p.len()).find(|&i| !p[i].is_empty() && p[..i].contains(&p[i]))
            } {
                page.tree.remove(i);
                if page.focus > i {
                    page.focus -= 1;
                }
            }
            page.focus = page.focus.min(page.tree.count() - 1);
            seen.extend(page.tabs.iter().cloned());
            page.folded.retain(|k| page.tabs.contains(k));
        }
        let new: Vec<String> = ids.iter().filter(|i| !seen.contains(i)).cloned().collect();
        let page = self.cur();
        page.tabs.extend(new.iter().cloned());
        if fresh && let Some(first) = page.tabs.first().cloned() {
            page.tree = Tree::Pane(first);
        }
        new
    }

    fn cur(&mut self) -> &mut Page {
        if self.pages.is_empty() {
            self.pages.push(Page::new(""));
        }
        self.page = self.page.min(self.pages.len() - 1);
        &mut self.pages[self.page]
    }

    /// The tabs of the page shown.
    pub fn tabs(&self) -> &[String] {
        self.pages.get(self.page).map_or(&[], |p| &p.tabs)
    }

    /// The cards of the panes of the page shown ("" for an empty pane).
    pub fn panes(&self) -> Vec<String> {
        self.pages.get(self.page).map_or(vec![], |p| p.tree.panes())
    }

    pub fn focus(&self) -> usize {
        self.pages.get(self.page).map_or(0, |p| p.focus)
    }

    pub fn set_focus(&mut self, i: usize) {
        let page = self.cur();
        page.focus = i.min(page.tree.count() - 1);
    }

    /// Card `id` on the page shown: taken from the page that had it, its tab at the end.
    fn bring(&mut self, id: &str) {
        if id.is_empty() || self.tabs().iter().any(|t| t == id) {
            return;
        }
        for page in &mut self.pages {
            page.drop_card(id);
        }
        self.cur().tabs.push(id.to_owned());
    }

    /// A press on a tab: the pane that shows its card takes the focus, or the focused pane shows it.
    pub fn show(&mut self, id: &str) {
        self.bring(id);
        let page = self.cur();
        match page.tree.panes().iter().position(|p| p == id) {
            Some(i) => page.focus = i,
            None => page.tree.set(page.focus, id),
        }
    }

    /// A card dropped in the middle of pane `i`: the pane shows it (a pane that showed it takes `i`'s card).
    pub fn put(&mut self, id: &str, i: usize) {
        self.bring(id);
        let page = self.cur();
        let panes = page.tree.panes();
        let Some(here) = panes.get(i).cloned() else { return };
        if let Some(j) = panes.iter().position(|p| p == id) {
            page.tree.set(j, &here);
        }
        page.tree.set(i, id);
        page.focus = i;
    }

    /// Pane `i` split, a new pane on `side` showing `id` ("" an empty pane; a card moves from the pane that showed it).
    pub fn split(&mut self, i: usize, side: Side, id: &str) {
        if i >= self.panes().len() {
            return;
        }
        let mut i = i;
        self.bring(id); // from another page: its pane there closes
        let page = self.cur();
        let panes = page.tree.panes();
        if let Some(j) = panes.iter().position(|p| p == id && !id.is_empty()) {
            if j == i {
                return;
            }
            page.tree.remove(j);
            if j < i {
                i -= 1;
            }
        }
        page.tree.cut(i, side, id);
        page.focus = if matches!(side, Side::Left | Side::Top) { i } else { i + 1 };
    }

    /// Closes pane `i`: the panes beside it take its room (its card keeps its tab). The last pane stays.
    pub fn close(&mut self, i: usize) {
        let page = self.cur();
        let n = page.tree.count();
        if n < 2 || i >= n {
            return;
        }
        page.tree.remove(i);
        if page.focus > i {
            page.focus -= 1;
        }
        page.focus = page.focus.min(n - 2);
    }

    /// The divider `split` of the page shown dragged to `ratio`.
    pub fn resize(&mut self, split: usize, ratio: f32) {
        self.cur().tree.set_ratio(&mut 0, split, ratio);
    }

    /// A new page, empty, shown.
    pub fn add_page(&mut self) {
        self.pages.push(Page::new(""));
        self.page = self.pages.len() - 1;
    }

    /// Closes page `i`; its tabs go to the page shown after it. The last page stays.
    pub fn close_page(&mut self, i: usize) {
        if self.pages.len() < 2 || i >= self.pages.len() {
            return;
        }
        let gone = self.pages.remove(i);
        if self.page > i || self.page == self.pages.len() {
            self.page -= 1;
        }
        self.cur().tabs.extend(gone.tabs);
    }

    /// The next (or previous) page, round the end.
    pub fn step_page(&mut self, forward: bool) {
        let n = self.pages.len().max(1);
        self.page = if forward { (self.page + 1) % n } else { (self.page + n - 1) % n };
    }

    /// Card `id` dragged onto page `to`'s tab: it leaves the page shown, gets a tab there (shown when the focused pane
    /// there is empty).
    pub fn to_page(&mut self, id: &str, to: usize) {
        if to == self.page || to >= self.pages.len() {
            return;
        }
        for page in &mut self.pages {
            page.drop_card(id);
        }
        let page = &mut self.pages[to];
        page.tabs.push(id.to_owned());
        if page.tree.panes().get(page.focus).is_some_and(String::is_empty) {
            page.tree.set(page.focus, id);
        }
    }

    /// A notification's card: the page that has its tab comes up, its pane takes the focus or the focused pane shows it.
    pub fn reveal(&mut self, id: &str) {
        if let Some(page) = self.pages.iter().position(|p| p.tabs.iter().any(|t| t == id)) {
            self.page = page;
        }
        self.show(id);
    }

    /// A tab dragged along the row: the page's tabs in `order` (as the row shows them), `id` moved to the gap `to` (0
    /// before the first, `order.len()` after the last).
    pub fn move_tab(&mut self, order: &[String], id: &str, to: usize) {
        let mut tabs = order.to_vec();
        let Some(from) = tabs.iter().position(|t| t == id) else { return };
        let tab = tabs.remove(from);
        let to = if from < to { to - 1 } else { to };
        tabs.insert(to.min(tabs.len()), tab);
        self.cur().tabs = tabs;
    }

    /// A tab group's label pressed: its tabs fold away, or come back.
    pub fn fold(&mut self, key: &str) {
        let folded = &mut self.cur().folded;
        match folded.iter().position(|k| k == key) {
            Some(i) => {
                folded.remove(i);
            }
            None => folded.push(key.to_owned()),
        }
    }
}

/// The tab groups of a row: the cards of `tabs` linked to each other (`links`, pairs of ids, directly or through others),
/// each group in the row's order, the groups by their first tab. A card alone is in none.
pub fn groups(tabs: &[String], links: &[(String, String)]) -> Vec<Vec<String>> {
    let mut of: Vec<usize> = (0..tabs.len()).collect();
    fn root(of: &mut [usize], i: usize) -> usize {
        if of[i] != i {
            of[i] = root(of, of[i]);
        }
        of[i]
    }
    for (a, b) in links {
        if let (Some(a), Some(b)) = (tabs.iter().position(|t| t == a), tabs.iter().position(|t| t == b)) {
            let (ra, rb) = (root(&mut of, a), root(&mut of, b));
            of[ra.max(rb)] = ra.min(rb);
        }
    }
    let mut out: Vec<Vec<String>> = vec![];
    let mut heads: Vec<usize> = vec![];
    for i in 0..tabs.len() {
        let r = root(&mut of, i);
        match heads.iter().position(|h| *h == r) {
            Some(g) => out[g].push(tabs[i].clone()),
            None => {
                heads.push(r);
                out.push(vec![tabs[i].clone()]);
            }
        }
    }
    out.retain(|g| g.len() > 1);
    out
}

/// The row as it shows: each group's tabs right after its first one, the others where they are.
pub fn gather(tabs: &[String], groups: &[Vec<String>]) -> Vec<String> {
    let mut out: Vec<String> = vec![];
    for t in tabs {
        if out.contains(t) {
            continue;
        }
        match groups.iter().find(|g| g.contains(t)) {
            Some(g) => out.extend(g.iter().cloned()),
            None => out.push(t.clone()),
        }
    }
    out
}

/// The tab after (or before) `current` in `order`, round the end (Ctrl+Tab, Ctrl+Shift+Tab).
pub fn next_tab(order: &[String], current: Option<&str>, forward: bool) -> Option<String> {
    let n = order.len();
    let at = current.and_then(|c| order.iter().position(|o| o == c));
    let i = match (at, forward) {
        _ if n == 0 => return None,
        (Some(i), true) => (i + 1) % n,
        (Some(i), false) => (i + n - 1) % n,
        (None, true) => 0,
        (None, false) => n - 1,
    };
    Some(order[i].clone())
}

/// Ctrl+1..8 the tab at that place, Ctrl+9 the last one, as a browser.
pub fn nth_tab(order: &[String], n: usize) -> Option<String> {
    if n == 9 { order.last().cloned() } else { order.get(n.checked_sub(1)?).cloned() }
}

/// Where a card dropped at `p` on pane `r` goes, and the part of the pane that shows it: within a quarter of an edge, a
/// new pane on that side; elsewhere (None) the pane itself.
pub fn zone(r: Rect, p: Pos2) -> (Option<Side>, Rect) {
    let (x, y) = ((p.x - r.left()) / r.width(), (p.y - r.top()) / r.height());
    let edges = [(x, Side::Left), (1.0 - x, Side::Right), (y, Side::Top), (1.0 - y, Side::Bottom)];
    let (d, side) = edges.into_iter().fold(edges[0], |a, b| if b.0 < a.0 { b } else { a });
    if d >= 0.25 {
        return (None, r);
    }
    let half = if matches!(side, Side::Left | Side::Right) { Vec2::new(r.width() / 2.0, r.height()) } else { Vec2::new(r.width(), r.height() / 2.0) };
    let at = if matches!(side, Side::Left | Side::Top) { r.min } else { r.max - half };
    (Some(side), Rect::from_min_size(at, half))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ids(list: &[&str]) -> Vec<String> {
        list.iter().map(|s| s.to_string()).collect()
    }
    fn one(tabs: &[&str], pane: &str) -> Layout {
        Layout { on: true, pages: vec![Page { tabs: ids(tabs), ..Page::new(pane) }], page: 0 }
    }
    fn pane(id: &str) -> Box<Tree> {
        Box::new(Tree::Pane(id.into()))
    }

    #[test]
    fn it_follows_the_cards_of_the_workspace() {
        let mut l = Layout::default();
        assert_eq!(l.sync(&ids(&["a", "b"])), ids(&["a", "b"]));
        assert_eq!((l.tabs().to_vec(), l.panes()), (ids(&["a", "b"]), ids(&["a"])));
        // A card gone: its pane closes, the page's last pane is left empty, the focus follows.
        let mut l = one(&["b", "a", "c"], "c");
        l.split(0, Side::Right, "a");
        l.split(1, Side::Bottom, "b");
        assert_eq!((l.panes(), l.focus()), (ids(&["c", "a", "b"]), 2));
        assert_eq!(l.sync(&ids(&["a", "b", "d"])), ids(&["d"]));
        assert_eq!((l.tabs().to_vec(), l.panes(), l.focus()), (ids(&["b", "a", "d"]), ids(&["a", "b"]), 1));
        l.sync(&ids(&["d"]));
        assert_eq!((l.panes(), l.focus()), (ids(&[""]), 0));
        // A card twice in a page keeps its first pane.
        let mut l = one(&["a", "b"], "a");
        l.pages[0].tree = Tree::Split { row: true, ratio: 0.5, a: pane("a"), b: pane("a") };
        l.sync(&ids(&["a", "b"]));
        assert_eq!(l.panes(), ids(&["a"]));
        // A card on two pages stays on the first; a pane showing a card of no tab gives it one; new cards go to the
        // page shown.
        let mut l = one(&["a", "b"], "a");
        l.pages.push(Page { tabs: ids(&["a"]), ..Page::new("c") });
        l.page = 1;
        assert_eq!(l.sync(&ids(&["a", "b", "c", "d"])), ids(&["d"]));
        assert_eq!((l.pages[0].tabs.clone(), l.pages[1].tabs.clone(), l.panes()), (ids(&["a", "b"]), ids(&["c", "d"]), ids(&["c"])));
    }

    #[test]
    fn a_tab_shows_its_card_in_the_focused_pane_or_focuses_the_pane_that_has_it() {
        let mut l = one(&["a", "b", "c"], "a");
        l.split(0, Side::Right, "b");
        l.set_focus(0);
        l.show("b");
        assert_eq!((l.panes(), l.focus()), (ids(&["a", "b"]), 1));
        l.show("c");
        assert_eq!((l.panes(), l.focus()), (ids(&["a", "c"]), 1));
    }

    #[test]
    fn a_card_dropped_on_a_pane_swaps_with_the_pane_that_had_it() {
        let mut l = one(&["a", "b", "c"], "a");
        l.split(0, Side::Right, "b");
        l.put("b", 0);
        assert_eq!((l.panes(), l.focus()), (ids(&["b", "a"]), 0));
        l.put("c", 1);
        assert_eq!((l.panes(), l.focus()), (ids(&["b", "c"]), 1));
        l.put("c", 1); // on itself: nothing moves
        assert_eq!(l.panes(), ids(&["b", "c"]));
    }

    #[test]
    fn a_pane_splits_on_any_side_and_a_shown_card_moves_to_the_new_pane() {
        let mut l = one(&["a", "b", "c", "d"], "a");
        l.split(0, Side::Right, "");
        assert_eq!((l.panes(), l.focus()), (ids(&["a", ""]), 1));
        l.split(1, Side::Bottom, "b");
        assert_eq!((l.panes(), l.focus()), (ids(&["a", "", "b"]), 2));
        l.split(0, Side::Top, "c");
        assert_eq!((l.panes(), l.focus()), (ids(&["c", "a", "", "b"]), 0));
        assert_eq!(l.pages[0].tree, Tree::Split { row: true, ratio: 0.5,
            a: Box::new(Tree::Split { row: false, ratio: 0.5, a: pane("c"), b: pane("a") }),
            b: Box::new(Tree::Split { row: false, ratio: 0.5, a: pane(""), b: pane("b") }) });
        // "b" dragged onto the left edge of "a": it leaves its pane (the empty one takes the room) for the new one.
        l.split(1, Side::Left, "b");
        assert_eq!((l.panes(), l.focus()), (ids(&["c", "b", "a", ""]), 1));
        // A pane onto its own edge: nothing.
        let before = l.clone();
        l.split(1, Side::Right, "b");
        assert_eq!(l, before);
    }

    #[test]
    fn a_pane_closes_its_neighbour_takes_the_room_and_the_last_one_stays() {
        let mut l = one(&["a", "b", "c"], "a");
        l.split(0, Side::Right, "b");
        l.split(1, Side::Bottom, "c");
        l.close(0);
        assert_eq!((l.panes(), l.focus()), (ids(&["b", "c"]), 1));
        assert!(matches!(l.pages[0].tree, Tree::Split { row: false, .. }));
        l.close(1);
        assert_eq!((l.panes(), l.focus()), (ids(&["b"]), 0));
        l.close(0);
        assert_eq!(l.panes(), ids(&["b"]));
        assert_eq!(l.tabs().len(), 3); // closing a pane keeps the card and its tab
    }

    #[test]
    fn pages_are_added_switched_and_closed_each_with_its_own_panes() {
        let mut l = one(&["a", "b", "c"], "a");
        l.add_page();
        assert_eq!((l.pages.len(), l.page, l.panes(), l.tabs().len()), (2, 1, ids(&[""]), 0));
        // A card shown on the new page leaves the first one, with its pane there.
        l.show("a");
        assert_eq!((l.panes(), l.tabs().to_vec(), l.pages[0].tabs.clone(), l.pages[0].tree.panes()), (ids(&["a"]), ids(&["a"]), ids(&["b", "c"]), ids(&[""])));
        l.split(0, Side::Right, "b");
        assert_eq!((l.panes(), l.pages[0].tabs.clone()), (ids(&["a", "b"]), ids(&["c"])));
        l.step_page(true);
        assert_eq!((l.page, l.panes()), (0, ids(&[""])));
        l.step_page(false);
        assert_eq!((l.page, l.panes()), (1, ids(&["a", "b"])));
        // Dragged onto the first page's tab: it shows there, its empty pane taking it.
        l.to_page("b", 0);
        assert_eq!((l.panes(), l.pages[0].tabs.clone(), l.pages[0].tree.panes()), (ids(&["a"]), ids(&["c", "b"]), ids(&["b"])));
        l.add_page();
        l.page = 1;
        // A page closed: its tabs go to the page shown after it.
        l.close_page(0);
        assert_eq!((l.pages.len(), l.page, l.panes(), l.tabs().to_vec()), (2, 0, ids(&["a"]), ids(&["a", "c", "b"])));
        l.close_page(0);
        l.close_page(0);
        assert_eq!((l.pages.len(), l.page, l.panes(), l.tabs().to_vec()), (1, 0, ids(&[""]), ids(&["a", "c", "b"])));
        // A notification's card: the page that has its tab comes up.
        let mut l = one(&["a", "b"], "a");
        l.add_page();
        l.show("b");
        l.page = 0;
        l.reveal("b");
        assert_eq!((l.page, l.focus(), l.panes()), (1, 0, ids(&["b"])));
        l.reveal("a");
        assert_eq!((l.page, l.panes()), (0, ids(&["a"])));
    }

    #[test]
    fn linked_tabs_gather_as_groups_and_fold() {
        let tabs = ids(&["a", "b", "c", "d", "e"]);
        let links = vec![("d".to_string(), "a".to_string()), ("e".to_string(), "b".to_string()), ("b".to_string(), "x".to_string())];
        let g = groups(&tabs, &links);
        assert_eq!(g, vec![ids(&["a", "d"]), ids(&["b", "e"])]);
        assert_eq!(gather(&tabs, &g), ids(&["a", "d", "b", "e", "c"]));
        // Through another tab: one group.
        let chain = vec![("a".to_string(), "c".to_string()), ("c".to_string(), "e".to_string())];
        assert_eq!(groups(&tabs, &chain), vec![ids(&["a", "c", "e"])]);
        assert!(groups(&tabs, &[]).is_empty());
        let mut l = one(&["a", "b"], "a");
        l.fold("a");
        assert_eq!(l.pages[0].folded, ids(&["a"]));
        l.fold("a");
        assert!(l.pages[0].folded.is_empty());
    }

    #[test]
    fn ctrl_tab_and_ctrl_numbers_walk_the_row() {
        let order = ids(&["a", "b", "c"]);
        assert_eq!(next_tab(&order, Some("c"), true).as_deref(), Some("a"));
        assert_eq!(next_tab(&order, Some("a"), false).as_deref(), Some("c"));
        assert_eq!(next_tab(&order, None, true).as_deref(), Some("a"));
        assert_eq!(next_tab(&[], None, true), None);
        assert_eq!((nth_tab(&order, 1).as_deref(), nth_tab(&order, 3).as_deref(), nth_tab(&order, 4), nth_tab(&order, 9).as_deref()), (Some("a"), Some("c"), None, Some("c")));
    }

    #[test]
    fn a_tab_moves_along_the_strip() {
        let mut l = one(&["a", "b", "c"], "a");
        let order = l.tabs().to_vec();
        l.move_tab(&order, "a", 3);
        assert_eq!(l.tabs(), ids(&["b", "c", "a"]));
        l.move_tab(&ids(&["b", "c", "a"]), "a", 0);
        assert_eq!(l.tabs(), ids(&["a", "b", "c"]));
        // The order as the row shows it (a group gathered) becomes the page's.
        l.move_tab(&ids(&["a", "c", "b"]), "b", 0);
        assert_eq!(l.tabs(), ids(&["b", "a", "c"]));
    }

    #[test]
    fn the_panes_share_the_room_by_the_ratios_and_never_go_under_their_least() {
        let area = Rect::from_min_size(Pos2::ZERO, Vec2::new(1009.75, 600.0));
        let mut l = one(&["a", "b", "c"], "a");
        l.split(0, Side::Right, "b");
        l.split(1, Side::Bottom, "c");
        let (panes, dividers) = l.pages[0].tree.place(area);
        assert_eq!(panes[0], Rect::from_min_size(Pos2::ZERO, Vec2::new(500.0, 600.0)));
        assert_eq!(panes[1], Rect::from_min_max(Pos2::new(509.75, 0.0), Pos2::new(1009.75, 295.125)));
        assert_eq!(dividers.len(), 2);
        assert_eq!(dividers[0].rect, Rect::from_min_max(Pos2::new(500.0, 0.0), Pos2::new(509.75, 600.0)));
        // Dragged far left: the left pane keeps its least width; the right keeps its own.
        l.resize(0, drag(&dividers[0], Pos2::new(10.0, 300.0)));
        assert_eq!(l.pages[0].tree.place(area).0[0].width(), MIN.x);
        l.resize(0, drag(&dividers[0], Pos2::new(1000.0, 300.0)));
        assert_eq!(l.pages[0].tree.place(area).0[1].width(), MIN.x);
        l.resize(1, drag(&dividers[1], Pos2::new(700.0, 100.0)));
        assert!((l.pages[0].tree.place(area).0[1].height() - MIN.y).abs() < 0.01);
        l.resize(1, drag(&dividers[1], Pos2::new(700.0, 400.0)));
        assert!((l.pages[0].tree.place(area).0[1].height() - (400.0 - GAP / 2.0)).abs() < 0.01);
        // A window too small for both: each part its share of the least.
        assert_eq!(fit(0.9, 300.0, (240.0, 240.0)), 0.5);
        assert_eq!(fit(0.5, 1009.75, (240.0, 490.0)), 0.5);
        assert!((fit(0.9, 1009.75, (240.0, 490.0)) - 0.51).abs() < 1e-6);
        // The least room counts nested splits.
        assert_eq!(l.pages[0].tree.min(), Vec2::new(2.0 * MIN.x + GAP, 2.0 * MIN.y + GAP));
        assert!(room_to_cut(Vec2::new(489.75, 100.0), Side::Right) && !room_to_cut(Vec2::new(489.0, 1000.0), Side::Left));
        assert!(!room_to_cut(Vec2::new(1000.0, 329.0), Side::Bottom));
    }

    #[test]
    fn the_edges_of_a_pane_split_it_and_its_middle_takes_the_card() {
        let r = Rect::from_min_size(Pos2::ZERO, Vec2::new(200.0, 100.0));
        assert_eq!(zone(r, Pos2::new(100.0, 50.0)).0, None);
        assert_eq!(zone(r, Pos2::new(190.0, 50.0)), (Some(Side::Right), Rect::from_min_size(Pos2::new(100.0, 0.0), Vec2::new(100.0, 100.0))));
        assert_eq!(zone(r, Pos2::new(100.0, 5.0)), (Some(Side::Top), Rect::from_min_size(Pos2::ZERO, Vec2::new(200.0, 50.0))));
        assert_eq!(zone(r, Pos2::new(10.0, 50.0)).0, Some(Side::Left));
        assert_eq!(zone(r, Pos2::new(100.0, 95.0)).0, Some(Side::Bottom));
    }

    #[test]
    fn the_layout_is_stored_and_read_back() {
        let mut l = one(&["a", "b"], "b");
        l.split(0, Side::Bottom, "a");
        l.resize(0, 0.3);
        l.add_page();
        l.pages[1].name = "Revisão".into();
        l.pages[1].folded = ids(&["b"]);
        assert_eq!(Layout::of(&l.json()), l);
        assert_eq!(l.json()["mode"], "simple");
        assert!(!Layout::of(&Value::Null).on);
        // The layout of before pages: the grid becomes two columns of two.
        let old = Layout::of(&json!({ "mode": "simple", "tabs": ["a", "b", "c", "d"], "panes": ["a", "b", "c", "d"], "focus": 3 }));
        assert_eq!((old.pages.len(), old.panes(), old.focus(), old.tabs().to_vec()), (1, ids(&["a", "d", "b", "c"]), 1, ids(&["a", "b", "c", "d"])));
        // The layout of before a tab row per page: each page keeps the cards of its panes, the first one the rest.
        let rows = Layout::of(&json!({ "mode": "simple", "tabs": ["a", "b", "c", "d"], "page": 1,
            "pages": [{ "name": "", "tree": "b", "focus": 0 }, { "name": "R", "tree": { "row": true, "ratio": 0.5, "a": "c", "b": "a" }, "focus": 1 }] }));
        assert_eq!((rows.pages[0].tabs.clone(), rows.pages[1].tabs.clone()), (ids(&["b", "d"]), ids(&["a", "c"])));
        let three = Layout::of(&json!({ "panes": ["a", "b", "c"], "focus": 0 }));
        assert!(matches!(&three.pages[0].tree, Tree::Split { row: true, b, .. } if matches!(**b, Tree::Split { row: false, .. })));
    }

    // BUGS #75 (owner, 2026-11-19): a pipeline of notebook cells is one tab group, with the terminal linked to a cell.
    #[test]
    fn a_pipeline_of_cells_and_its_terminal_make_one_group() {
        let ws = json!({
            "cellConnections": [{ "id": "c1", "cellNodeIdA": "load", "cellNodeIdB": "plot" }, { "id": "c2", "cellNodeIdA": "plot", "cellNodeIdB": "sum" }],
            "terminalLinks": [{ "id": "t1", "terminalId": "term", "targetId": "load" }],
        });
        let links: Vec<(String, String)> = crate::canvas::links_of(&ws).into_iter().map(|(_, a, b)| (a, b)).collect();
        let tabs = ids(&["note", "sum", "term", "load", "plot"]);
        assert_eq!(groups(&tabs, &links), vec![ids(&["sum", "term", "load", "plot"])]);
    }
}
