// SPDX-License-Identifier: AGPL-3.0-only
//! Atermon View: other representations of the engine's authoritative screen state, computed in the
//! host so every client (CLI, SDK, MCP, browser) gets the same answer. No LLM, no vision model, no
//! per-application parsers. Every element says how it was found (`evidence`, see `p::Element`).
// SPDX-License-Identifier: AGPL-3.0-only

use atermon_protocol::{self as p, Element, Spans, Style};
use regex::Regex;
use std::collections::HashMap;
use std::fmt::Write as _;
use std::sync::LazyLock;

/// One visible cell. Wide characters are one cell of `width` 2; their spacer cells are omitted.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Cell {
    pub col: u16,
    pub width: u8,
    /// " " for a blank cell.
    pub text: String,
    pub style: Style,
    /// OSC 133 semantic content when the engine tracks it: "prompt" | "input".
    pub sem: Option<&'static str>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Row {
    pub cells: Vec<Cell>,
    /// Soft-wrapped into the next row.
    pub wrapped: bool,
    /// OSC 133 row state when the engine tracks it: "prompt" | "continuation".
    pub prompt: Option<&'static str>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Grid {
    pub cols: u16,
    pub rows: Vec<Row>,
    pub cursor_style: Option<&'static str>,
    /// Visible cursor (row, col); set by the session, not the engine.
    pub cursor: Option<(u16, u16)>,
}

impl Row {
    pub fn text(&self) -> String {
        let s: String = self.cells.iter().map(|c| c.text.as_str()).collect();
        s.trim_end().to_string()
    }

    /// Text of the cells starting in [col, col+width).
    pub fn span(&self, col: u16, width: u16) -> String {
        self.cells.iter().filter(|c| c.col >= col && c.col < col + width).map(|c| c.text.as_str()).collect()
    }

    fn at(&self, col: u16) -> Option<&Cell> {
        self.cells.iter().find(|c| c.col <= col && col < c.col + c.width.max(1) as u16)
    }

    /// Row text plus, for each byte offset of it, the column of the cell it came from.
    fn indexed(&self) -> (String, Vec<u16>) {
        let mut s = String::new();
        let mut cols = Vec::new();
        for c in &self.cells {
            s.push_str(&c.text);
            cols.extend(std::iter::repeat_n(c.col, c.text.len()));
        }
        cols.push(self.cells.last().map_or(0, |c| c.col + c.width as u16));
        (s, cols)
    }
}

/// The non-blank run of cells containing (row, col), if that cell is not blank.
pub fn word_at(g: &Grid, row: u16, col: u16) -> Option<String> {
    let cells = &g.rows.get(row as usize)?.cells;
    let i = cells.iter().position(|c| c.col <= col && col < c.col + c.width.max(1) as u16)?;
    let blank = |c: &Cell| c.text.trim().is_empty();
    if blank(&cells[i]) {
        return None;
    }
    let a = cells[..i].iter().rposition(blank).map_or(0, |j| j + 1);
    let b = cells[i..].iter().position(blank).map_or(cells.len(), |j| i + j);
    Some(cells[a..b].iter().map(|c| c.text.as_str()).collect())
}

/// Effective background: what a reader sees behind the text (inverse swaps fg into the background).
pub fn eff_bg(s: &Style) -> String {
    if s.inverse { format!("inv:{}", s.fg.as_deref().unwrap_or("fg")) } else { s.bg.clone().unwrap_or_default() }
}

pub fn spans(g: &Grid) -> Spans {
    let mut out = Spans { styles: vec![Style::default()], rows: Vec::new() };
    let mut ids: HashMap<Style, usize> = HashMap::from([(Style::default(), 0)]);
    for row in &g.rows {
        // runs up to the last cell that is not a default blank
        let end = row.cells.iter().rposition(|c| c.text != " " || c.style != Style::default()).map_or(0, |i| i + 1);
        let mut runs: Vec<(u16, usize, String)> = Vec::new();
        for c in &row.cells[..end] {
            let id = *ids.entry(c.style.clone()).or_insert_with(|| {
                out.styles.push(c.style.clone());
                out.styles.len() - 1
            });
            match runs.last_mut() {
                Some(r) if r.1 == id => r.2.push_str(&c.text),
                _ => runs.push((c.col, id, c.text.clone())),
            }
        }
        out.rows.push(runs);
    }
    out
}

fn el(kind: &str, row: usize, col: u16, width: u16, text: impl Into<String>, evidence: &str) -> Element {
    Element {
        kind: kind.into(),
        row: row as u16,
        col,
        width,
        text: text.into(),
        evidence: evidence.into(),
        ..Default::default()
    }
}

/// Everything recognised on the screen, in reading order, without refs (the connection assigns them).
pub fn elements(g: &Grid) -> Vec<Element> {
    let mut v = highlights(g);
    v.extend(boxes(g));
    v.extend(patterns(g));
    for (r, row) in g.rows.iter().enumerate() {
        if row.prompt == Some("prompt") {
            v.push(el("prompt", r, 0, g.cols, row.text(), "app"));
        }
        // OSC 8 links: consecutive cells with the same URI
        let mut i = 0;
        while i < row.cells.len() {
            if let Some(uri) = &row.cells[i].style.link {
                let j = row.cells[i..]
                    .iter()
                    .position(|c| c.style.link.as_ref() != Some(uri))
                    .map_or(row.cells.len(), |n| i + n);
                let (c0, c1) = (row.cells[i].col, row.cells[j - 1].col + row.cells[j - 1].width as u16);
                let mut e = el("link", r, c0, c1 - c0, row.span(c0, c1 - c0).trim().to_string(), "app");
                e.uri = Some(uri.clone());
                v.push(e);
                i = j;
            } else {
                i += 1;
            }
        }
    }
    v.sort_by_key(|e| (e.row, e.col));
    v
}

/// Runs whose effective background differs from the screen's dominant one. Runs of one background that
/// touch vertically over 3+ rows form a `region` (panel, dialog); a run sticking out of the column band
/// most of the region's rows share is a highlight on it (fzf's current line over its gutter); other
/// runs are `highlight`s, merged when only blanks separate them; a row with 4+ highlights of one
/// background is a `bar` (function-key bars, tab strips). The visible cursor's cell at the edge of a
/// highlight is counted in it (terminals draw the cursor there; nvim's visual selection leaves it out),
/// and such a highlight is marked `heuristic`.
fn highlights(g: &Grid) -> Vec<Element> {
    let mut count: HashMap<String, usize> = HashMap::new();
    for row in &g.rows {
        for c in &row.cells {
            *count.entry(eff_bg(&c.style)).or_default() += c.width.max(1) as usize;
        }
    }
    let dominant = count.into_iter().max_by_key(|(k, n)| (*n, k.is_empty())).map(|(k, _)| k).unwrap_or_default();
    // runs: (row, col0, col1, bg, includes the cursor cell)
    let mut runs: Vec<(usize, u16, u16, String, bool)> = Vec::new();
    for (r, row) in g.rows.iter().enumerate() {
        for (i, c) in row.cells.iter().enumerate() {
            let (mut bg, mut via) = (eff_bg(&c.style), false);
            if bg == dominant && g.cursor == Some((r as u16, c.col)) {
                let side = [i + 1, i.wrapping_sub(1)]
                    .into_iter()
                    .filter_map(|j| row.cells.get(j))
                    .map(|n| eff_bg(&n.style))
                    .find(|b| *b != dominant);
                if let Some(b) = side {
                    (bg, via) = (b, true);
                }
            }
            if bg == dominant {
                continue;
            }
            let end = c.col + c.width.max(1) as u16;
            match runs.last_mut() {
                Some(x) if x.0 == r && x.2 == c.col && x.3 == bg => {
                    x.2 = end;
                    x.4 |= via;
                }
                _ => runs.push((r, c.col, end, bg, via)),
            }
        }
    }
    // union runs of one background that overlap in adjacent rows
    let mut parent: Vec<usize> = (0..runs.len()).collect();
    fn root(p: &mut [usize], mut i: usize) -> usize {
        while p[i] != i {
            p[i] = p[p[i]];
            i = p[i];
        }
        i
    }
    for i in 0..runs.len() {
        for j in i + 1..runs.len() {
            if runs[j].0 > runs[i].0 + 1 {
                break;
            }
            if runs[j].0 == runs[i].0 + 1 && runs[j].3 == runs[i].3 && runs[j].1 < runs[i].2 && runs[i].1 < runs[j].2 {
                let (a, b) = (root(&mut parent, i), root(&mut parent, j));
                parent[a] = b;
            }
        }
    }
    let mut groups: HashMap<usize, Vec<usize>> = HashMap::new();
    for i in 0..runs.len() {
        groups.entry(root(&mut parent, i)).or_default().push(i);
    }
    let hl = |i: usize| {
        let (r, c0, c1, bg, via) = &runs[i];
        let text = g.rows[*r].span(*c0, c1 - c0).trim().to_string();
        let mut e = el("highlight", *r, *c0, c1 - c0, text, if *via { "heuristic" } else { "derived" });
        e.bg = Some(bg.clone());
        e
    };
    let mut out = Vec::new();
    let mut singles: Vec<Element> = Vec::new();
    for idx in groups.values() {
        let rows: Vec<usize> = idx.iter().map(|&i| runs[i].0).collect();
        let (top, bottom) = (*rows.iter().min().unwrap(), *rows.iter().max().unwrap());
        if bottom - top < 2 {
            singles.extend(idx.iter().map(|&i| hl(i)));
            continue;
        }
        let mut bands: HashMap<(u16, u16), usize> = HashMap::new();
        for &i in idx {
            *bands.entry((runs[i].1, runs[i].2)).or_default() += 1;
        }
        let (band, n) = bands.into_iter().max_by_key(|(b, n)| (*n, b.1 - b.0, b.0)).unwrap();
        let (c0, c1) = if n >= 2 {
            singles.extend(idx.iter().filter(|&&i| runs[i].1 < band.0 || runs[i].2 > band.1).map(|&i| hl(i)));
            band
        } else {
            (idx.iter().map(|&i| runs[i].1).min().unwrap(), idx.iter().map(|&i| runs[i].2).max().unwrap())
        };
        // holes: cells inside the region in the screen's dominant colour (dialog's selected item and focused
        // button show the blue screen through the white dialog)
        for (r, row) in g.rows.iter().enumerate().take(bottom + 1).skip(top) {
            for c in &row.cells {
                if c.col < c0 || c.col >= c1 || eff_bg(&c.style) != dominant {
                    continue;
                }
                match singles.last_mut() {
                    Some(h) if h.row as usize == r && h.col + h.width == c.col && h.bg.as_ref() == Some(&dominant) => {
                        h.width += c.width.max(1) as u16
                    }
                    _ => {
                        let mut h = el("highlight", r, c.col, c.width.max(1) as u16, "", "derived");
                        h.bg = Some(dominant.clone());
                        singles.push(h);
                    }
                }
            }
        }
        for h in singles.iter_mut().filter(|h| h.text.is_empty()) {
            h.text = g.rows[h.row as usize].span(h.col, h.width).trim().to_string();
        }
        let first = (top..=bottom).map(|r| g.rows[r].span(c0, c1 - c0).trim().to_string()).find(|t| !t.is_empty());
        let mut e = el("region", top, c0, c1 - c0, first.unwrap_or_default(), "derived");
        e.height = Some((bottom - top + 1) as u16);
        e.bg = Some(runs[idx[0]].3.clone());
        out.push(e);
    }
    // blank runs are decoration (colour blocks); same-background runs split only by blanks are one item
    singles.retain(|e| !e.text.is_empty());
    singles.sort_by_key(|e| (e.row, e.col));
    let mut merged: Vec<Element> = Vec::new();
    for e in singles {
        if let Some(last) = merged.last_mut() {
            let end = last.col + last.width;
            let row = &g.rows[e.row as usize];
            if last.row == e.row
                && last.bg == e.bg
                && e.col >= end
                && e.col - end <= 3
                && row.span(end, e.col - end).trim().is_empty()
            {
                last.width = e.col + e.width - last.col;
                last.text = row.span(last.col, last.width).trim().to_string();
                if e.evidence == "heuristic" {
                    last.evidence = e.evidence;
                }
                continue;
            }
        }
        merged.push(e);
    }
    let mut per_row: HashMap<(u16, String), usize> = HashMap::new();
    for e in &merged {
        *per_row.entry((e.row, e.bg.clone().unwrap_or_default())).or_default() += 1;
    }
    let mut barred = std::collections::HashSet::new();
    for e in merged {
        let key = (e.row, e.bg.clone().unwrap_or_default());
        if per_row[&key] >= 4 {
            if barred.insert(key) {
                let mut b =
                    el("bar", e.row as usize, 0, g.cols, g.rows[e.row as usize].text().trim().to_string(), "derived");
                b.bg = e.bg;
                out.push(b);
            }
        } else {
            out.push(e);
        }
    }
    out
}

const TL: &str = "┌╭╔┏╒╓";
const TR: &str = "┐╮╗┓╕╖";
const BL: &str = "└╰╚┗╘╙";
const BR: &str = "┘╯╝┛╛╜";
const HZ: &str = "─═━┄┈╌┅┉╍┬┴┼╤╥╦╧╨╩┯┷┳┻";
const VT: &str = "│║┃┆┊╎├┤╠╣╟╢┝┥┠┨╞╡";

/// Rectangles drawn with box glyphs; the title is the text interrupting the top border.
fn boxes(g: &Grid) -> Vec<Element> {
    let ch = |r: usize, c: u16| g.rows.get(r).and_then(|row| row.at(c)).map(|x| x.text.as_str()).unwrap_or("");
    let is = |set: &str, s: &str| !s.is_empty() && s != " " && set.contains(s);
    let mut out = Vec::new();
    for (r, row) in g.rows.iter().enumerate() {
        for cell in &row.cells {
            if !is(TL, &cell.text) {
                continue;
            }
            // top border: rule glyphs, interrupted by at most title text, up to a top-right corner
            let (mut c, mut rule, mut title) = (cell.col + 1, 0, String::new());
            let right = loop {
                let s = ch(r, c);
                if s.is_empty() {
                    break None;
                }
                if is(TR, s) {
                    break Some(c);
                }
                if is(HZ, s) {
                    rule += 1;
                } else if is(TL, s) || is(VT, s) || is(BL, s) || is(BR, s) {
                    break None;
                } else {
                    title.push_str(s);
                }
                c += 1;
            };
            let Some(right) = right.filter(|_| rule >= 2) else { continue };
            // left edge down to a bottom-left corner, with the matching bottom-right
            let mut b = r + 1;
            while is(VT, ch(b, cell.col)) {
                b += 1;
            }
            if !is(BL, ch(b, cell.col)) || !is(BR, ch(b, right)) {
                continue;
            }
            let mut e = el("box", r, cell.col, right - cell.col + 1, title.trim().to_string(), "derived");
            e.height = Some((b - r + 1) as u16);
            out.push(e);
        }
    }
    out
}

static KEYS: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(concat!(
        r"(?P<k>F(?:1[0-2]|[1-9]))(?P<l> ?[A-Z][a-z]+)", // no left boundary: htop packs "F3SearchF4Filter"
        r"|(?:^|[^\w])(?P<k2>\^[A-Z\]\\_])(?P<l2> [A-Z][\w']*(?: [A-Z][\w']*)?)",
        r"|(?:^|[^\w])(?P<k3>(?i:ctrl|alt|shift|cmd|meta)[+-][a-z0-9]+)(?P<l3> +[a-z][\w-]*)",
        r"|(?:^| {2,})(?P<k4>esc|enter|tab)(?P<l4> +[a-z][\w-]*)",
        r"|(?P<k5>[<\[](?:[a-z]|esc|enter|tab|space|ret|del|up|down|left|right|pgup|pgdn|[?/])[>\]])(?P<l5> ?[A-Za-z][\w-]*)",
    ))
    .unwrap()
});
static CHECK: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?P<b>\[[ xX✓✔*]\]|\([ *•oO]\)|[☐☑☒◯◉]) ?(?P<l>\S(?:\S| \S)*)").unwrap());

/// Key hints and checkbox/radio markers, recognised from text alone (`heuristic`).
fn patterns(g: &Grid) -> Vec<Element> {
    let mut out = Vec::new();
    for (r, row) in g.rows.iter().enumerate() {
        let (s, cols) = row.indexed();
        let boxes: Vec<_> = CHECK.find_iter(&s).map(|m| m.range()).collect();
        for m in KEYS.captures_iter(&s) {
            if boxes.iter().any(|b| b.contains(&m.get(0).unwrap().start())) {
                continue; // "[x] verbose" is a checkbox, not the key x
            }
            let (k, l) = (1..=5)
                .find_map(|i| {
                    let (kn, ln) = if i == 1 { ("k".into(), "l".into()) } else { (format!("k{i}"), format!("l{i}")) };
                    Some((m.name(&kn)?, m.name(&ln)?))
                })
                .unwrap();
            let (c0, c1) = (cols[k.start()], cols[l.end()]);
            let mut e = el("key", r, c0, c1 - c0, l.as_str().trim(), "heuristic");
            e.key = Some(k.as_str().trim_matches(|c| "<>[]".contains(c)).to_string());
            out.push(e);
        }
        for m in CHECK.captures_iter(&s) {
            let b = &m["b"];
            let radio = b.starts_with('(') || "◯◉".contains(b);
            let checked = !matches!(b, "[ ]" | "( )" | "☐" | "◯");
            let whole = m.get(0).unwrap();
            let (c0, c1) = (cols[whole.start()], cols[whole.end()]);
            let mut e = el(if radio { "radio" } else { "checkbox" }, r, c0, c1 - c0, &m["l"], "heuristic");
            e.checked = Some(checked);
            out.push(e);
        }
    }
    out
}

/// Text matches in reading order. Wide characters count as their cells.
pub fn find(g: &Grid, re: &Regex) -> Vec<Element> {
    let mut out = Vec::new();
    for (r, row) in g.rows.iter().enumerate() {
        let (s, cols) = row.indexed();
        for m in re.find_iter(&s) {
            if m.is_empty() {
                continue;
            }
            let (c0, c1) = (cols[m.start()], cols[m.end().min(cols.len() - 1)]);
            let mut e = el("match", r, c0, c1.max(c0 + 1) - c0, m.as_str(), "physical");
            e.bg = row.at(c0).map(|c| eff_bg(&c.style));
            out.push(e);
        }
    }
    out
}

/// Do the cells at row/col still read `text` (exactly `width` cells when given, else as a prefix), with
/// background `bg` when given?
pub fn check_span(g: &Grid, row: u16, col: u16, width: Option<u16>, text: &str, bg: Option<&str>) -> bool {
    let Some(r) = g.rows.get(row as usize) else { return false };
    let same = match width {
        Some(w) => r.span(col, w) == text,
        None => {
            let (s, cols) = r.indexed();
            cols.iter().position(|&c| c == col).is_some_and(|start| s[start..].starts_with(text))
        }
    };
    same && bg.is_none_or(|b| r.at(col).is_some_and(|c| eff_bg(&c.style) == b))
}

fn describe(e: &Element) -> String {
    let mut s = format!("{} {}", e.id, e.kind);
    match e.height {
        Some(h) if h > 1 => {
            let _ = write!(s, " r{}-{}", e.row, e.row + h - 1);
        }
        _ => {
            let _ = write!(s, " r{}", e.row);
        }
    }
    let _ = write!(s, " c{}", e.col);
    if e.width > 1 {
        let _ = write!(s, "-{}", e.col + e.width - 1);
    }
    if let Some(k) = &e.key {
        let _ = write!(s, " {k}");
    }
    if let Some(c) = e.checked {
        s.push_str(if c { " [x]" } else { " [ ]" });
    }
    if !e.text.is_empty() {
        let t: String = e.text.chars().take(60).collect();
        let _ = write!(s, " {:?}{}", t, if e.text.chars().count() > 60 { "…" } else { "" });
    }
    if let Some(b) = &e.bg {
        let _ = write!(s, " bg={}", if b.is_empty() { "default" } else { b });
    }
    if let Some(u) = &e.uri {
        let _ = write!(s, " <{u}>");
    }
    if e.evidence != "derived" {
        let _ = write!(s, " ({})", e.evidence);
    }
    s
}

/// Compact text for a language model: header, numbered rows, then elements.
/// Every set attribute of a style, compactly.
fn style_str(st: &Style) -> String {
    let mut v: Vec<String> = Vec::new();
    for (k, c) in [("fg", &st.fg), ("bg", &st.bg), ("underline", &st.underline), ("ul-color", &st.underline_color)] {
        if let Some(c) = c {
            v.push(format!("{k}={c}"));
        }
    }
    for (on, n) in [
        (st.bold, "bold"),
        (st.dim, "dim"),
        (st.italic, "italic"),
        (st.strike, "strike"),
        (st.overline, "overline"),
        (st.inverse, "inverse"),
        (st.invisible, "invisible"),
        (st.blink, "blink"),
    ] {
        if on {
            v.push(n.into());
        }
    }
    if let Some(l) = &st.link {
        v.push(format!("link=<{l}>"));
    }
    v.join(" ")
}

/// `detail`: brief | normal | full (None = auto). `region`: only rows `[top, bottom]`.
/// Visible lines of a panel, each with the highlight that covers it.
type Lines<'a> = Vec<(String, Option<&'a Element>)>;

/// A compact interface outline: panels (boxes) nested by containment with their visible lines, the focus
/// marked only as strongly as the evidence allows, text outside panels, and visible key hints. Long lists
/// are shortened around the focus. Built from the same elements as `render`; nothing is invented.
/// `cands`: focus candidates (highlights and pointer-marked rows); `focus_bg`: the style seen moving with
/// navigation keys in this session (`select`), if any.
pub fn outline(o: &p::Observation, cands: &[Element], focus_bg: Option<&str>) -> String {
    let rows = o.text.clone().unwrap_or_default();
    let mut s = format!("session {} · {}x{}", o.session, o.cols, o.rows);
    if !o.title.is_empty() {
        let t: String = o.title.chars().take(60).collect();
        let _ = write!(s, " · title {t:?}{}", if o.title.chars().count() > 60 { "…" } else { "" });
    }
    if o.modes.alt_screen {
        s.push_str(" · full-screen");
    }
    if o.exited {
        s.push_str(" · EXITED");
    }
    s.push('\n');
    let boxes: Vec<&Element> = o.elements.iter().filter(|e| e.kind == "box").collect();
    let inside = |b: &Element, r: u16, c: u16| {
        r > b.row && r + 1 < b.row + b.height.unwrap_or(0) && c > b.col && c + 1 < b.col + b.width
    };
    let contains = |a: &Element, b: &Element| {
        !std::ptr::eq(a, b) && inside(a, b.row, b.col) && inside(a, b.row + b.height.unwrap_or(1) - 1, b.col)
    };
    let parent = |b: &Element| -> Option<usize> {
        boxes
            .iter()
            .enumerate()
            .filter(|(_, a)| contains(a, b))
            .min_by_key(|(_, a)| a.width as u32 * a.height.unwrap_or(0) as u32)
            .map(|(i, _)| i)
    };
    let hls: Vec<&Element> = cands.iter().collect();
    // the focus label says how it is known: one line in the style seen moving is the focus; several (a
    // button bar drawn like the selection) leave it open
    let styled = hls.iter().filter(|h| focus_bg.is_some() && h.bg.as_deref() == focus_bg).count();
    let label = |h: &Element, among: usize| -> &'static str {
        if focus_bg.is_some() && h.bg.as_deref() == focus_bg {
            if styled == 1 {
                "  ← focus (seen moving with navigation keys)"
            } else {
                "  ← in the focus style (several are: which one has focus is not known)"
            }
        } else if among == 1 {
            "  ← highlighted (likely the selection: not confirmed)"
        } else {
            "  ← highlighted"
        }
    };
    // lines of a column range over rows, with the highlight that covers each line
    let lines = |r0: u16, r1: u16, c0: u16, c1: u16, skip: &dyn Fn(u16, u16) -> bool| -> Lines<'_> {
        let mut out = Vec::new();
        for r in r0..r1 {
            let Some(t) = rows.get(r as usize) else { continue };
            let text: String = t
                .chars()
                .enumerate()
                .filter(|(c, _)| (*c as u16) >= c0 && (*c as u16) < c1 && !skip(r, *c as u16))
                .map(|(_, ch)| ch)
                .collect();
            let text = text.split_whitespace().collect::<Vec<_>>().join(" ");
            if text.is_empty() || text.chars().all(|c| "─│┌┐└┘╭╮╰╯├┤┬┴┼═║╔╗╚╝-|+".contains(c))
            {
                continue;
            }
            let h = hls.iter().copied().find(|h| h.row == r && h.col < c1 && h.col + h.width > c0);
            out.push((text, h));
        }
        out
    };
    let emit = |s: &mut String, indent: &str, ls: Lines<'_>| {
        // runs of one repeated line (vim's `~` filler, separators) become one line with a count
        let mut merged: Vec<(String, Option<&Element>, usize)> = Vec::new();
        for (t, h) in ls {
            match merged.last_mut() {
                Some((pt, None, n)) if h.is_none() && *pt == t => *n += 1,
                _ => merged.push((t, h, 1)),
            }
        }
        let ls: Lines<'_> =
            merged.into_iter().map(|(t, h, n)| (if n > 1 { format!("{t}  (×{n})") } else { t }, h)).collect();
        let among = ls.iter().filter(|(_, h)| h.is_some()).count();
        let focus = ls.iter().position(|(_, h)| h.is_some()).unwrap_or(0);
        let n = ls.len();
        let keep = |i: usize| n <= 14 || i < 3 || i + 2 >= n || i.abs_diff(focus) <= 3;
        let mut skipped = 0;
        for (i, (t, h)) in ls.into_iter().enumerate() {
            if !keep(i) {
                skipped += 1;
                continue;
            }
            if skipped > 0 {
                let _ = writeln!(s, "{indent}… {skipped} more");
                skipped = 0;
            }
            let t: String = t.chars().take(100).collect();
            let _ = writeln!(s, "{indent}{t}{}", h.map(|h| label(h, among)).unwrap_or(""));
        }
        if skipped > 0 {
            let _ = writeln!(s, "{indent}… {skipped} more");
        }
    };
    fn walk<'a>(
        s: &mut String,
        i: usize,
        depth: usize,
        boxes: &[&'a Element],
        kids: &[Vec<usize>],
        body: &dyn Fn(usize) -> Lines<'a>,
        emit: &dyn Fn(&mut String, &str, Lines<'a>),
    ) {
        let b = boxes[i];
        let pad = "  ".repeat(depth);
        let title = if b.text.is_empty() { "(untitled panel)" } else { b.text.as_str() };
        let _ = writeln!(s, "{pad}▸ {title}  [panel r{}-{}]", b.row, b.row + b.height.unwrap_or(1) - 1);
        emit(s, &format!("{pad}  "), body(i));
        for &k in &kids[i] {
            walk(s, k, depth + 1, boxes, kids, body, emit);
        }
    }
    let parents: Vec<Option<usize>> = boxes.iter().map(|b| parent(b)).collect();
    let mut kids = vec![Vec::new(); boxes.len()];
    for (i, p) in parents.iter().enumerate() {
        if let Some(p) = p {
            kids[*p].push(i);
        }
    }
    let body = |i: usize| {
        let b = boxes[i];
        let skip = |r: u16, c: u16| {
            kids[i].iter().any(|&k| {
                let k = boxes[k];
                r >= k.row && r < k.row + k.height.unwrap_or(1) && c >= k.col && c < k.col + k.width
            })
        };
        lines(b.row + 1, b.row + b.height.unwrap_or(2) - 1, b.col + 1, b.col + b.width - 1, &skip)
    };
    for (i, p) in parents.iter().enumerate() {
        if p.is_none() {
            walk(&mut s, i, 0, &boxes, &kids, &body, &emit);
        }
    }
    // everything outside the panels, key-hint bars excluded (listed below)
    let keys: Vec<&Element> = o.elements.iter().filter(|e| e.kind == "key").collect();
    let in_top = |r: u16, c: u16| {
        parents.iter().enumerate().any(|(i, p)| {
            let b = boxes[i];
            p.is_none() && r >= b.row && r < b.row + b.height.unwrap_or(1) && c >= b.col && c < b.col + b.width
        }) || keys.iter().any(|k| k.row == r && c >= k.col && c < k.col + k.width)
    };
    let rest = lines(0, rows.len() as u16, 0, o.cols, &in_top);
    if !rest.is_empty() {
        if !boxes.is_empty() {
            s.push_str("outside panels:\n");
        }
        emit(&mut s, "  ", rest);
    }
    if !keys.is_empty() {
        let k: Vec<String> = keys.iter().map(|k| format!("{} {}", k.key.as_deref().unwrap_or("?"), k.text)).collect();
        let _ = writeln!(s, "keys shown on screen (not verified to work): {}", k.join(" · "));
    }
    s
}

pub fn render(o: &p::Observation, detail: Option<&str>, region: Option<[u16; 2]>) -> String {
    // auto: a plain command line with nothing structured on it stays plain text
    let detail = detail.unwrap_or(if !o.modes.alt_screen && o.elements.is_empty() && o.removed.is_empty() {
        "brief"
    } else {
        "normal"
    });
    let [top, bottom] = region.unwrap_or([0, u16::MAX]);
    let inside = |r: u16| r >= top && r <= bottom;
    let mut s = format!("session {} rev {} {}x{}", o.session, o.revision, o.cols, o.rows);
    if region.is_some() {
        let _ = write!(s, " showing rows {top}-{}", bottom.min(o.rows.saturating_sub(1)));
    }
    for (on, name) in [(o.modes.alt_screen, "alt-screen"), (o.modes.mouse_tracking, "mouse"), (o.exited, "EXITED")] {
        if on {
            let _ = write!(s, " {name}");
        }
    }
    let _ = write!(s, " cursor r{} c{}{}", o.cursor.row, o.cursor.col, if o.cursor.visible { "" } else { " hidden" });
    if let Some(w) = &o.cursor_word {
        let _ = write!(s, " on {:?}", w.chars().take(40).collect::<String>()); // agent evaluation: models miscount columns
    }
    if !o.title.is_empty() {
        let _ = write!(s, " title {:?}", o.title);
    }
    if o.hidden_input == Some(true) {
        s.push_str(" INPUT-NOT-ECHOED(password prompt?)");
    }
    s.push('\n');
    if let Some(h) = &o.history {
        let _ = writeln!(s, "-- scrollback, last {} lines --", h.len());
        for l in h {
            let _ = writeln!(s, "{l}");
        }
    }
    let rows: Vec<(u16, &str)> = match (&o.text, &o.changes) {
        (Some(t), _) => t.iter().enumerate().map(|(i, r)| (i as u16, r.as_str())).collect(),
        (None, Some(c)) => {
            // say it: models read a missing row as "changed" (agent evaluation: "cheese is unchecked" when it was not)
            let _ = writeln!(
                s,
                "-- {} rows changed since rev {} (rows not listed are unchanged) --",
                c.len(),
                o.base_revision.unwrap_or(0)
            );
            c.iter().map(|c| (c.row, c.text.as_str())).collect()
        }
        _ => Vec::new(),
    };
    let mut blank = 0;
    let flush = |s: &mut String, blank: &mut usize| {
        if *blank > 0 {
            let _ = writeln!(s, "   ({} blank rows)", blank);
            *blank = 0;
        }
    };
    // brief full screens drop row numbers: a command line is read, rarely pointed at
    let numbers = detail != "brief" || o.text.is_none();
    for (r, t) in rows.into_iter().filter(|(r, _)| inside(*r)) {
        if t.is_empty() && o.text.is_some() {
            blank += 1;
            continue;
        }
        flush(&mut s, &mut blank);
        if numbers {
            let _ = writeln!(s, "{r:2}|{t}");
        } else {
            let _ = writeln!(s, "{t}");
        }
        if let (true, Some(sp)) = (detail == "full", &o.spans) {
            for (col, si, txt) in sp.rows.get(r as usize).into_iter().flatten() {
                // simplification: blank runs stay quoted; a "[N blank]" count measured no smaller (agent evaluation, verbosity)
                if *si != 0 {
                    let _ = writeln!(s, "   ~c{col} {:?} {}", txt, style_str(&sp.styles[*si]));
                }
            }
        }
    }
    flush(&mut s, &mut blank);
    if detail == "brief" {
        return s;
    }
    let els: Vec<&Element> =
        o.elements.iter().filter(|e| e.row <= bottom && e.row + e.height.unwrap_or(1).max(1) > top).collect();
    if !els.is_empty() || !o.removed.is_empty() {
        s.push_str("-- elements --\n"); // evidence legend: docs and the MCP tool description
    }
    for e in els {
        s.push_str(&describe(e));
        s.push('\n');
    }
    if !o.removed.is_empty() {
        let _ = writeln!(s, "gone: {}", o.removed.join(" "));
    }
    s
}

#[cfg(test)]
pub mod tests {
    use super::*;

    /// A grid from plain rows; `hl` paints (row, col0, col1) inverse.
    pub fn grid(rows: &[&str], hl: &[(usize, u16, u16)]) -> Grid {
        let cols = 40;
        Grid {
            cols,
            rows: rows
                .iter()
                .enumerate()
                .map(|(r, t)| {
                    let mut chars: Vec<String> = t.chars().map(String::from).collect();
                    chars.resize(cols as usize, " ".into());
                    Row {
                        cells: chars
                            .into_iter()
                            .enumerate()
                            .map(|(c, text)| Cell {
                                col: c as u16,
                                width: 1,
                                text,
                                style: Style {
                                    inverse: hl.iter().any(|&(hr, a, b)| hr == r && (a..b).contains(&(c as u16))),
                                    ..Default::default()
                                },
                                sem: None,
                            })
                            .collect(),
                        ..Default::default()
                    }
                })
                .collect(),
            cursor_style: None,
            cursor: None,
        }
    }

    #[test]
    fn highlight_box_keys_checks() {
        let g = grid(
            &[
                "╭─ Files ──────╮",
                "│ a.txt        │",
                "│ b.txt        │",
                "╰──────────────╯",
                "[x] verbose  ( ) quiet",
                "F1Help F2SetupF3Search ^X Exit",
                "ctrl+p commands",
            ],
            &[(2, 2, 14)],
        );
        let v = elements(&g);
        let kinds: Vec<_> = v.iter().map(|e| (e.kind.as_str(), e.text.as_str())).collect();
        assert!(kinds.contains(&("box", "Files")), "{kinds:?}");
        assert!(kinds.contains(&("highlight", "b.txt")), "{kinds:?}");
        assert!(kinds.contains(&("checkbox", "verbose")), "{kinds:?}");
        assert!(kinds.contains(&("radio", "quiet")), "{kinds:?}");
        for (k, l) in [("F1", "Help"), ("F2", "Setup"), ("F3", "Search"), ("^X", "Exit"), ("ctrl+p", "commands")] {
            assert!(v.iter().any(|e| e.kind == "key" && e.key.as_deref() == Some(k) && e.text == l), "{k} {v:?}");
        }
        let hl = v.iter().find(|e| e.kind == "highlight").unwrap();
        assert_eq!((hl.row, hl.col, hl.width, hl.bg.as_deref()), (2, 2, 12, Some("inv:fg")));
        assert!(check_span(&g, 2, 2, None, "b.txt", Some("inv:fg")));
        assert!(check_span(&g, 2, 2, Some(5), "b.txt", None));
        assert!(!check_span(&g, 2, 2, Some(6), "b.txt", None), "exact width");
        assert!(!check_span(&g, 1, 2, None, "b.txt", None));
        assert!(!check_span(&g, 1, 2, None, "a.txt", Some("inv:fg")), "style guard");
    }

    #[test]
    fn regions_and_bars() {
        // a 3-row inverse block is a region, not three highlights; 4 same-bg labels on a row are a bar
        let g = grid(
            &["  dialog  ", "  body    ", "  [ OK ]  ", "", "1Help 2Menu 3View 4Edit"],
            &[(0, 1, 9), (1, 1, 9), (2, 1, 9), (4, 1, 5), (4, 7, 11), (4, 13, 17), (4, 19, 23)],
        );
        let v = elements(&g);
        let r = v.iter().find(|e| e.kind == "region").expect("region");
        assert_eq!((r.row, r.height, r.text.as_str()), (0, Some(3), "dialog"));
        assert_eq!(v.iter().filter(|e| e.kind == "bar").count(), 1, "{v:?}");
        assert!(!v.iter().any(|e| e.kind == "highlight"), "{v:?}");
    }

    #[test]
    fn band_outliers_merges_and_cursor() {
        // fzf: every row has a 2-cell coloured gutter; the current line extends it
        let mut g = grid(&["> apple", "  banana", "  cherry"], &[(0, 0, 7), (1, 0, 2), (2, 0, 2)]);
        let v = elements(&g);
        let h: Vec<_> = v.iter().filter(|e| e.kind == "highlight").map(|e| e.text.as_str()).collect();
        assert_eq!(h, ["> apple"], "{v:?}");
        assert!(v.iter().any(|e| e.kind == "region" && e.width == 2), "{v:?}");
        // dialog: "( ) a  Apple" painted as three runs with blank gaps is one item
        g = grid(&["  ( ) a  Apple  "], &[(0, 2, 5), (0, 6, 7), (0, 9, 14)]);
        let h: Vec<_> = elements(&g).into_iter().filter(|e| e.kind == "highlight").map(|e| e.text).collect();
        assert_eq!(h, ["( ) a  Apple"]);
        // nvim visual line: the cursor cell is not painted but is part of the selection
        g = grid(&["line one"], &[(0, 1, 8)]);
        g.cursor = Some((0, 0));
        let e = elements(&g).into_iter().find(|e| e.kind == "highlight").unwrap();
        assert_eq!((e.text.as_str(), e.col, e.evidence.as_str()), ("line one", 0, "heuristic"));
    }

    #[test]
    fn holes_in_regions() {
        // a white dialog (inverse) on a default screen; the current item shows the screen colour through it
        let g = grid(
            &["  Pick      ", "  ( ) Apple ", "  (*) Pear  ", "  < OK >    "],
            &[(0, 1, 12), (1, 1, 2), (1, 11, 12), (2, 1, 12), (3, 1, 12)],
        );
        let h: Vec<_> = elements(&g).into_iter().filter(|e| e.kind == "highlight").map(|e| e.text).collect();
        assert_eq!(h, ["( ) Apple"]);
    }

    #[test]
    fn find_wide_and_spans() {
        let mut g = grid(&["ab"], &[]);
        // "한" is one cell of width 2 at col 2; "x" at col 4
        g.rows[0].cells.truncate(2);
        g.rows[0].cells.push(Cell { col: 2, width: 2, text: "한".into(), ..Default::default() });
        g.rows[0].cells.push(Cell { col: 4, width: 1, text: "x".into(), ..Default::default() });
        let m = find(&g, &Regex::new("x").unwrap());
        assert_eq!((m[0].col, m[0].width), (4, 1));
        let m = find(&g, &Regex::new("한").unwrap());
        assert_eq!((m[0].col, m[0].width), (2, 2));
        let sp = spans(&grid(&["ab cd"], &[(0, 3, 5)]));
        assert_eq!(sp.rows[0], vec![(0, 0, "ab ".to_string()), (3, 1, "cd".to_string())]);
        assert!(sp.styles[1].inverse);
    }

    #[test]
    fn cursor_word() {
        let g = grid(&["About | Pricing | x", ""], &[]);
        assert_eq!(word_at(&g, 0, 10).as_deref(), Some("Pricing"));
        assert_eq!(word_at(&g, 0, 5), None, "blank cell");
        assert_eq!(word_at(&g, 1, 0), None);
        let mut w = grid(&["", ""], &[]);
        let cell = |col, width, t: &str| Cell { col, width, text: t.into(), ..Default::default() };
        w.rows[0].cells = vec![cell(0, 1, "a"), cell(1, 2, "漢"), cell(3, 1, "x"), cell(4, 1, " ")];
        assert_eq!(word_at(&w, 0, 2).as_deref(), Some("a漢x"), "the second column of a wide cell is that cell");
    }

    #[test]
    fn detail_levels_and_region() {
        let g = grid(&["$ ls", "a b", "", "menu", "> one", "  two"], &[(4, 0, 5)]);
        let el = |els: Vec<Element>| {
            els.into_iter().map(|mut e| {
                e.id = "@1".into();
                e
            })
        };
        let mut o = p::Observation {
            text: Some(g.rows.iter().map(Row::text).collect()),
            rows: 6,
            spans: Some(spans(&g)),
            ..Default::default()
        };
        // a plain command line: auto is brief, no row numbers, no element section
        let v = render(&o, None, None);
        assert!(v.contains("\n$ ls\na b\n") && !v.contains("|") && !v.contains("elements"), "{v}");
        o.elements = el(elements(&g)).collect();
        o.modes.alt_screen = true;
        let v = render(&o, None, None);
        assert!(v.contains(" 4|> one") && v.contains("@1 highlight r4"), "{v}");
        assert!(!v.contains("~c"), "normal has no style runs");
        // full + region: only rows 4-5, with their styled runs, and the elements there
        let v = render(&o, Some("full"), Some([4, 5]));
        assert!(v.contains("showing rows 4-5") && !v.contains("$ ls") && v.contains("~c0 \"> one\" inverse"), "{v}");
        assert!(render(&o, Some("normal"), Some([0, 1])).lines().all(|l| !l.contains("highlight")));
        assert!(!render(&o, Some("brief"), None).contains("elements"));
    }

    #[test]
    fn outline_nests_panels_and_labels_focus_by_evidence() {
        let rows = [
            "Menu demo",
            "╭─ Items ──────╮",
            "│ alpha        │",
            "│ bravo        │",
            "╰──────────────╯",
            "~",
            "~",
            "~",
            " F1Help  F10Quit",
        ];
        let g = grid(&rows, &[(3, 1, 14)]);
        let text = Some(rows.iter().map(|r| r.to_string()).collect());
        let mut o = p::Observation { text, cols: 40, rows: 9, ..Default::default() };
        o.elements = elements(&g);
        let cands: Vec<Element> = o.elements.iter().filter(|e| e.kind == "highlight").cloned().collect();
        let plain = outline(&o, &cands, None);
        assert!(plain.contains("▸ Items"), "{plain}");
        assert!(plain.contains("bravo  ← highlighted (likely the selection: not confirmed)"), "{plain}");
        assert!(plain.contains("~  (×3)"), "repeated filler collapses: {plain}");
        assert!(plain.contains("keys shown on screen (not verified to work): F1 Help"), "{plain}");
        let bg = o.elements.iter().find(|e| e.kind == "highlight").and_then(|e| e.bg.clone());
        let seen = outline(&o, &cands, bg.as_deref());
        assert!(seen.contains("bravo  ← focus (seen moving with navigation keys)"), "{seen}");
        let mut two = cands.clone();
        two.push(Element { row: 0, text: "Menu demo".into(), ..cands[0].clone() });
        let both = outline(&o, &two, bg.as_deref());
        assert!(both.contains("bravo  ← in the focus style (several are"), "never claim one of two: {both}");
    }
}
