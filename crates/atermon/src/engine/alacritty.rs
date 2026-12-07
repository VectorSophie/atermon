//! Fallback engine (alacritty_terminal 0.26). Limits vs ghostty: legacy key encoding only (no kitty
//! keyboard), a minimal VT serializer (no scrollback, hyperlinks or charset state), ignores `?47`.
// SPDX-License-Identifier: AGPL-3.0-only
use super::{Engine, MouseButton, MouseSpec};
use crate::keys::KeySpec;
use crate::view::{Cell, Grid, Row};
use alacritty_terminal::event::{Event, EventListener};
use alacritty_terminal::grid::Dimensions;
use alacritty_terminal::index::{Column, Line};
use alacritty_terminal::term::cell::Flags;
use alacritty_terminal::term::{Config, Term, TermMode};
use alacritty_terminal::vte::ansi::CursorShape;
use alacritty_terminal::vte::ansi::{Color, NamedColor, Processor};
use atermon_protocol::{Cursor, Modes, MouseAction};
use std::fmt::Write as _;
use std::sync::{Arc, Mutex};

#[derive(Clone, Default)]
struct Listener(Arc<Mutex<(Vec<u8>, Option<String>)>>);
impl EventListener for Listener {
    fn send_event(&self, e: Event) {
        let mut s = self.0.lock().unwrap();
        match e {
            Event::PtyWrite(text) => s.0.extend_from_slice(text.as_bytes()),
            Event::Title(t) => s.1 = Some(t),
            _ => {}
        }
    }
}

struct Sz(usize, usize);
impl Dimensions for Sz {
    fn total_lines(&self) -> usize {
        self.1
    }
    fn screen_lines(&self) -> usize {
        self.1
    }
    fn columns(&self) -> usize {
        self.0
    }
}

pub struct Alacritty {
    t: Term<Listener>,
    p: Processor,
    l: Listener,
    title: String,
    last: u64,
}

impl Alacritty {
    pub fn new(cols: u16, rows: u16) -> Self {
        let l = Listener::default();
        Alacritty {
            t: Term::new(Config::default(), &Sz(cols as usize, rows as usize), l.clone()),
            p: Processor::new(),
            l,
            title: String::new(),
            last: 0,
        }
    }
}

fn sgr_color(out: &mut String, c: Color, fg: bool) {
    let base = if fg { 30 } else { 40 };
    match c {
        Color::Named(NamedColor::Foreground) | Color::Named(NamedColor::Background) => {}
        Color::Named(n) if (n as usize) < 8 => {
            let _ = write!(out, ";{}", base + n as usize);
        }
        Color::Named(n) if (n as usize) < 16 => {
            let _ = write!(out, ";{}", base + 60 + n as usize - 8);
        }
        Color::Named(_) => {}
        Color::Indexed(i) => {
            let _ = write!(out, ";{};5;{i}", base + 8);
        }
        Color::Spec(rgb) => {
            let _ = write!(out, ";{};2;{};{};{}", base + 8, rgb.r, rgb.g, rgb.b);
        }
    }
}

/// Palette index or RGB; terminal defaults (Foreground/Background/...) are `None`.
/// A colour as a hashable key.
fn ckey(c: Color) -> u64 {
    match c {
        Color::Named(n) => 1 << 32 | n as u64,
        Color::Indexed(i) => 2 << 32 | i as u64,
        Color::Spec(c) => 3 << 32 | (c.r as u64) << 16 | (c.g as u64) << 8 | c.b as u64,
    }
}

fn acolor(c: Color) -> Option<String> {
    match c {
        Color::Named(n) if (n as usize) < 16 => Some((n as usize).to_string()),
        Color::Named(n) if (NamedColor::DimBlack as usize..=NamedColor::DimWhite as usize).contains(&(n as usize)) => {
            Some((n as usize - NamedColor::DimBlack as usize).to_string())
        }
        Color::Named(_) => None,
        Color::Indexed(i) => Some(i.to_string()),
        Color::Spec(c) => Some(format!("#{:02x}{:02x}{:02x}", c.r, c.g, c.b)),
    }
}

fn astyle(cell: &alacritty_terminal::term::cell::Cell) -> atermon_protocol::Style {
    let f = cell.flags;
    atermon_protocol::Style {
        fg: acolor(cell.fg),
        bg: acolor(cell.bg),
        underline_color: cell.underline_color().and_then(acolor),
        bold: f.contains(Flags::BOLD),
        dim: f.contains(Flags::DIM),
        italic: f.contains(Flags::ITALIC),
        inverse: f.contains(Flags::INVERSE),
        invisible: f.contains(Flags::HIDDEN),
        strike: f.contains(Flags::STRIKEOUT),
        underline: [
            (Flags::UNDERLINE, "single"),
            (Flags::DOUBLE_UNDERLINE, "double"),
            (Flags::UNDERCURL, "curly"),
            (Flags::DOTTED_UNDERLINE, "dotted"),
            (Flags::DASHED_UNDERLINE, "dashed"),
        ]
        .into_iter()
        .find(|(x, _)| f.contains(*x))
        .map(|(_, n)| n.to_string()),
        link: cell.hyperlink().map(|h| h.uri().to_string()),
        // alacritty_terminal 0.26 has no blink or overline attribute
        ..Default::default()
    }
}

fn arow(row: &alacritty_terminal::grid::Row<alacritty_terminal::term::cell::Cell>, cols: usize) -> Row {
    let mut r = Row { wrapped: row[Column(cols - 1)].flags.contains(Flags::WRAPLINE), ..Default::default() };
    for c in 0..cols {
        let cell = &row[Column(c)];
        if cell.flags.intersects(Flags::WIDE_CHAR_SPACER | Flags::LEADING_WIDE_CHAR_SPACER) {
            continue;
        }
        let mut text = String::from(if cell.c == '\t' { ' ' } else { cell.c });
        if let Some(z) = cell.zerowidth() {
            text.extend(z.iter());
        }
        r.cells.push(Cell {
            col: c as u16,
            width: if cell.flags.contains(Flags::WIDE_CHAR) { 2 } else { 1 },
            text,
            style: astyle(cell),
            sem: None, // alacritty_terminal does not track OSC 133
        });
    }
    r
}

impl Engine for Alacritty {
    fn name(&self) -> &'static str {
        "alacritty"
    }

    fn feed(&mut self, data: &[u8]) {
        self.p.advance(&mut self.t, data);
        // simplification: flush synchronized updates immediately; ghostty handles 2026 properly.
        if self.p.sync_timeout().sync_timeout().is_some() {
            self.p.stop_sync(&mut self.t);
        }
    }

    fn take_replies(&mut self) -> Vec<u8> {
        std::mem::take(&mut self.l.0.lock().unwrap().0)
    }

    fn take_dirty(&mut self) -> bool {
        if let Some(t) = self.l.0.lock().unwrap().1.take() {
            self.title = t;
        }
        // simplification: hash text+styles+cursor+modes+title instead of alacritty's damage API; O(screen) per batch.
        // Styles count: a selection that moves by colour alone is a visible change (and must move the revision
        // that guards input).
        use std::hash::{Hash, Hasher};
        let mut h = std::collections::hash_map::DefaultHasher::new();
        (self.text(), self.cursor().row, self.cursor().col, self.t.mode().bits(), &self.title).hash(&mut h);
        let g = self.t.grid();
        for l in 0..self.t.screen_lines() {
            let row = &g[Line(l as i32)];
            for c in 0..self.t.columns() {
                let cell = &row[Column(c)];
                (ckey(cell.fg), ckey(cell.bg), cell.flags.bits()).hash(&mut h);
            }
        }
        let v = h.finish();
        std::mem::replace(&mut self.last, v) != v
    }

    fn resize(&mut self, cols: u16, rows: u16) {
        self.t.resize(Sz(cols as usize, rows as usize));
    }

    fn size(&self) -> (u16, u16) {
        (self.t.columns() as u16, self.t.screen_lines() as u16)
    }

    fn text(&mut self) -> Vec<String> {
        let g = self.t.grid();
        (0..self.t.screen_lines())
            .map(|l| {
                let mut s = String::new();
                for c in 0..self.t.columns() {
                    let cell = &g[Line(l as i32)][Column(c)];
                    if cell.flags.intersects(Flags::WIDE_CHAR_SPACER | Flags::LEADING_WIDE_CHAR_SPACER) {
                        continue;
                    }
                    s.push(if cell.c == '\t' { ' ' } else { cell.c });
                    if let Some(z) = cell.zerowidth() {
                        s.extend(z.iter());
                    }
                }
                s.truncate(s.trim_end().len());
                s
            })
            .collect()
    }

    fn wrapped(&mut self) -> Vec<bool> {
        let last = Column(self.t.columns() - 1);
        let g = self.t.grid();
        (0..self.t.screen_lines()).map(|l| g[Line(l as i32)][last].flags.contains(Flags::WRAPLINE)).collect()
    }

    fn vt(&mut self) -> String {
        let m = self.modes();
        let mut out = String::new();
        if m.alt_screen {
            out.push_str("\x1b[?1049h");
        }
        out.push_str("\x1b[H\x1b[2J");
        let g = self.t.grid();
        let mut last_sgr = String::from("\x1b[0");
        for l in 0..self.t.screen_lines() {
            let _ = write!(out, "\x1b[{};1H", l + 1);
            // trailing default blanks stay unwritten (already cleared by 2J): clients see empty cells, not spaces
            let row = &g[Line(l as i32)];
            let blank = |c: usize| {
                let cell = &row[Column(c)];
                cell.c == ' '
                    && cell.flags.is_empty()
                    && cell.bg == Color::Named(NamedColor::Background)
                    && cell.zerowidth().is_none()
            };
            let end = (0..self.t.columns()).rev().find(|&c| !blank(c)).map_or(0, |c| c + 1);
            for c in 0..end {
                let cell = &row[Column(c)];
                if cell.flags.intersects(Flags::WIDE_CHAR_SPACER | Flags::LEADING_WIDE_CHAR_SPACER) {
                    continue;
                }
                let mut sgr = String::from("\x1b[0");
                for (f, n) in [
                    (Flags::BOLD, 1),
                    (Flags::DIM, 2),
                    (Flags::ITALIC, 3),
                    (Flags::UNDERLINE, 4),
                    (Flags::INVERSE, 7),
                    (Flags::STRIKEOUT, 9),
                ] {
                    if cell.flags.contains(f) {
                        let _ = write!(sgr, ";{n}");
                    }
                }
                sgr_color(&mut sgr, cell.fg, true);
                sgr_color(&mut sgr, cell.bg, false);
                if sgr != last_sgr {
                    out.push_str(&sgr);
                    out.push('m');
                    last_sgr = sgr;
                }
                out.push(if cell.c == '\t' { ' ' } else { cell.c });
                if let Some(z) = cell.zerowidth() {
                    out.extend(z.iter());
                }
            }
        }
        let cur = self.cursor();
        let _ = write!(out, "\x1b[0m\x1b[{};{}H", cur.row + 1, cur.col + 1);
        for (on, set) in [(m.app_cursor, "\x1b[?1h"), (m.bracketed_paste, "\x1b[?2004h"), (!cur.visible, "\x1b[?25l")] {
            if on {
                out.push_str(set);
            }
        }
        let mode = *self.t.mode();
        for (f, set) in [
            (TermMode::MOUSE_REPORT_CLICK, "\x1b[?1000h"),
            (TermMode::MOUSE_DRAG, "\x1b[?1002h"),
            (TermMode::MOUSE_MOTION, "\x1b[?1003h"),
            (TermMode::SGR_MOUSE, "\x1b[?1006h"),
        ] {
            if mode.contains(f) {
                out.push_str(set);
            }
        }
        out
    }

    fn grid(&mut self) -> Grid {
        let cols = self.t.columns();
        let g = self.t.grid();
        Grid {
            cols: cols as u16,
            rows: (0..self.t.screen_lines()).map(|l| arow(&g[Line(l as i32)], cols)).collect(),
            cursor_style: match self.t.cursor_style().shape {
                CursorShape::Block => Some("block"),
                CursorShape::Underline => Some("underline"),
                CursorShape::Beam => Some("bar"),
                CursorShape::HollowBlock => Some("block_hollow"),
                CursorShape::Hidden => None,
            },
            cursor: None,
        }
    }

    fn history(&mut self, max: usize) -> Vec<String> {
        let cols = self.t.columns();
        let g = self.t.grid();
        let n = g.history_size();
        (1..=n.min(max)).rev().map(|k| arow(&g[Line(-(k as i32))], cols).text()).collect()
    }

    fn cursor(&mut self) -> Cursor {
        let p = self.t.grid().cursor.point;
        Cursor { row: p.line.0 as u16, col: p.column.0 as u16, visible: self.t.mode().contains(TermMode::SHOW_CURSOR) }
    }

    fn modes(&self) -> Modes {
        let m = self.t.mode();
        Modes {
            alt_screen: m.contains(TermMode::ALT_SCREEN),
            bracketed_paste: m.contains(TermMode::BRACKETED_PASTE),
            mouse_tracking: m.intersects(TermMode::MOUSE_MODE),
            app_cursor: m.contains(TermMode::APP_CURSOR),
        }
    }

    fn title(&self) -> String {
        self.title.clone()
    }

    fn encode_key(&mut self, k: &KeySpec) -> Vec<u8> {
        crate::keys::legacy(k, self.modes().app_cursor)
    }

    fn encode_mouse(&mut self, m: &MouseSpec) -> Result<Vec<u8>, String> {
        let mode = *self.t.mode();
        if !mode.intersects(TermMode::MOUSE_MODE) {
            return Err("the application has not enabled mouse reporting".into());
        }
        if m.action == MouseAction::Move && !mode.intersects(TermMode::MOUSE_DRAG | TermMode::MOUSE_MOTION) {
            return Ok(Vec::new());
        }
        let mut b: u8 = match m.button {
            Some(MouseButton::Left) => 0,
            Some(MouseButton::Middle) => 1,
            Some(MouseButton::Right) => 2,
            Some(MouseButton::WheelUp) => 64,
            Some(MouseButton::WheelDown) => 65,
            None => 3,
        };
        if m.action == MouseAction::Move {
            b += 32;
        }
        b += 4 * m.mods.shift as u8 + 8 * m.mods.alt as u8 + 16 * m.mods.ctrl as u8;
        let (x, y) = (m.col as u32 + 1, m.row as u32 + 1);
        Ok(if mode.contains(TermMode::SGR_MOUSE) {
            format!("\x1b[<{b};{x};{y}{}", if m.action == MouseAction::Release { 'm' } else { 'M' }).into_bytes()
        } else {
            let b = if m.action == MouseAction::Release { 3 + (b & !3) } else { b };
            vec![0x1b, b'[', b'M', 32 + b, (32 + x.min(223)) as u8, (32 + y.min(223)) as u8]
        })
    }
}
