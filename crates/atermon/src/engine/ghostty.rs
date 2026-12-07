// SPDX-License-Identifier: AGPL-3.0-only
use super::{Engine, MouseButton, MouseSpec};
use crate::keys::{KeySpec, Mods, Named};
use crate::view::{Cell, Grid, Row};
use atermon_protocol::{Cursor, Modes, MouseAction};
use libghostty_vt::{
    Terminal,
    effect::{self},
    fmt::{Extras, Format, Formatter},
    key,
    mode::Mode,
    mouse,
    point::{Coordinate, Point},
    render::{CellIterator, Dirty, RenderState, RowIterator},
    report::SizeReportSize,
    screen::{CellContentTag, CellSemanticContent, CellWide, RowSemanticPrompt, Screen},
    style::{StyleColor, Underline},
    terminal::CursorStyle,
};

fn gcolor(c: StyleColor) -> Option<String> {
    match c {
        StyleColor::None => None,
        StyleColor::Palette(i) => Some(i.0.to_string()),
        StyleColor::Rgb(c) => Some(format!("#{:02x}{:02x}{:02x}", c.r, c.g, c.b)),
    }
}

fn gstyle(s: libghostty_vt::style::Style) -> atermon_protocol::Style {
    atermon_protocol::Style {
        fg: gcolor(s.fg_color),
        bg: gcolor(s.bg_color),
        underline_color: gcolor(s.underline_color),
        bold: s.bold,
        dim: s.faint,
        italic: s.italic,
        blink: s.blink,
        inverse: s.inverse,
        invisible: s.invisible,
        strike: s.strikethrough,
        overline: s.overline,
        underline: match s.underline {
            Underline::None => None,
            Underline::Single => Some("single"),
            Underline::Double => Some("double"),
            Underline::Curly => Some("curly"),
            Underline::Dotted => Some("dotted"),
            Underline::Dashed => Some("dashed"),
            _ => None,
        }
        .map(String::from),
        link: None,
    }
}

fn link_at(t: &Terminal<'_>, x: u16, y: u32) -> Option<String> {
    let r = t.grid_ref(Point::Viewport(Coordinate { x, y })).ok()?;
    let mut buf = vec![0u8; 4096];
    let n = r.hyperlink_uri(&mut buf).ok()?;
    buf.truncate(n.min(buf.len()));
    Some(String::from_utf8_lossy(&buf).into_owned()).filter(|s| !s.is_empty())
}

const CELL_W: u32 = 10;
const CELL_H: u32 = 20;

#[derive(Default)]
struct Effects {
    replies: Vec<u8>,
    rows: u16,
    cols: u16,
    title_changed: bool,
}

impl effect::OnPtyWrite for Effects {
    fn on_pty_write<'t>(&mut self, _t: &'t Terminal<'_>, data: &'t [u8]) {
        self.replies.extend_from_slice(data);
    }
}
impl effect::OnTitleChanged for Effects {
    fn on_title_changed(&mut self, _t: &Terminal<'_>) {
        self.title_changed = true;
    }
}
impl effect::OnXtversion for Effects {
    fn on_xtversion<'t>(&mut self, _t: &'t Terminal<'_>) -> Option<&'t [u8]> {
        Some(concat!("atermon ", env!("CARGO_PKG_VERSION")).as_bytes())
    }
}
impl effect::OnDeviceAttributes for Effects {
    fn on_device_attributes(&mut self, _t: &Terminal<'_>) -> Option<libghostty_vt::effect::DeviceAttributes> {
        None // library default (VT220-class with colour), what apps expect from xterm-256color
    }
}
impl effect::OnSize for Effects {
    fn on_size(&mut self, _t: &Terminal<'_>) -> Option<SizeReportSize> {
        Some(SizeReportSize { rows: self.rows, columns: self.cols, cell_width: CELL_W, cell_height: CELL_H })
    }
}

pub struct Ghostty {
    t: Terminal<'static>,
    rs: RenderState<'static>,
    rows_it: RowIterator<'static>,
    cells_it: CellIterator<'static>,
    keys: key::Encoder<'static>,
    mouse: mouse::Encoder<'static>,
}

impl Ghostty {
    pub fn new(cols: u16, rows: u16) -> Self {
        let mut t = Terminal::new(cols, rows).expect("ghostty terminal");
        t.register_effects(Effects { rows, cols, ..Default::default() })
            .and_then(|e| e.with_on_pty_write())
            .and_then(|e| e.with_on_title_changed())
            .and_then(|e| e.with_on_xtversion())
            .and_then(|e| e.with_on_device_attributes())
            .and_then(|e| e.with_on_size())
            .expect("register effects");
        // simplification: bounded scrollback for every session; make configurable when someone needs more.
        t.set_scrollback_max_lines(Some(10_000)).ok();
        Ghostty {
            t,
            rs: RenderState::new().expect("render state"),
            rows_it: RowIterator::new().expect("row iterator"),
            cells_it: CellIterator::new().expect("cell iterator"),
            keys: key::Encoder::new().expect("key encoder"),
            mouse: mouse::Encoder::new().expect("mouse encoder"),
        }
    }

    fn fx(&mut self) -> &mut Effects {
        self.t.effect_handler_mut::<Effects>().expect("effects registered")
    }
}

fn gkey(k: Named) -> (key::Key, Option<char>) {
    use key::Key as K;
    match k {
        Named::Enter => (K::Enter, None),
        Named::Tab => (K::Tab, None),
        Named::Esc => (K::Escape, None),
        Named::Backspace => (K::Backspace, None),
        Named::Space => (K::Space, Some(' ')),
        Named::Up => (K::ArrowUp, None),
        Named::Down => (K::ArrowDown, None),
        Named::Left => (K::ArrowLeft, None),
        Named::Right => (K::ArrowRight, None),
        Named::Home => (K::Home, None),
        Named::End => (K::End, None),
        Named::PageUp => (K::PageUp, None),
        Named::PageDown => (K::PageDown, None),
        Named::Insert => (K::Insert, None),
        Named::Delete => (K::Delete, None),
        Named::F(n) => (
            [K::F1, K::F2, K::F3, K::F4, K::F5, K::F6, K::F7, K::F8, K::F9, K::F10, K::F11, K::F12][n as usize - 1],
            None,
        ),
        Named::Char(c) => {
            let l = c.to_ascii_lowercase();
            let k = match l {
                'a'..='z' => [
                    K::A,
                    K::B,
                    K::C,
                    K::D,
                    K::E,
                    K::F,
                    K::G,
                    K::H,
                    K::I,
                    K::J,
                    K::K,
                    K::L,
                    K::M,
                    K::N,
                    K::O,
                    K::P,
                    K::Q,
                    K::R,
                    K::S,
                    K::T,
                    K::U,
                    K::V,
                    K::W,
                    K::X,
                    K::Y,
                    K::Z,
                ][(l as u8 - b'a') as usize],
                '0'..='9' => [
                    K::Digit0,
                    K::Digit1,
                    K::Digit2,
                    K::Digit3,
                    K::Digit4,
                    K::Digit5,
                    K::Digit6,
                    K::Digit7,
                    K::Digit8,
                    K::Digit9,
                ][(l as u8 - b'0') as usize],
                '-' => K::Minus,
                '=' => K::Equal,
                '[' => K::BracketLeft,
                ']' => K::BracketRight,
                '\\' => K::Backslash,
                ';' => K::Semicolon,
                '\'' => K::Quote,
                ',' => K::Comma,
                '.' => K::Period,
                '/' => K::Slash,
                '`' => K::Backquote,
                _ => K::Unidentified,
            };
            (k, Some(c))
        }
    }
}

fn gmods(m: Mods) -> key::Mods {
    let mut g = key::Mods::empty();
    if m.ctrl {
        g |= key::Mods::CTRL;
    }
    if m.alt {
        g |= key::Mods::ALT;
    }
    if m.shift {
        g |= key::Mods::SHIFT;
    }
    g
}

impl Engine for Ghostty {
    fn name(&self) -> &'static str {
        "ghostty"
    }

    fn feed(&mut self, data: &[u8]) {
        self.t.vt_write(data);
    }

    fn take_replies(&mut self) -> Vec<u8> {
        std::mem::take(&mut self.fx().replies)
    }

    fn take_dirty(&mut self) -> bool {
        let title = std::mem::take(&mut self.fx().title_changed);
        let snap = self.rs.update(&self.t).expect("render update");
        let dirty = !matches!(snap.dirty(), Ok(Dirty::Clean));
        snap.clean().ok();
        // row dirty flags persist until cleared; clear them so the next update is accurate
        if dirty && let Ok(mut rows) = self.rows_it.update(&snap) {
            while let Some(row) = rows.next() {
                row.set_dirty(false).ok();
            }
        }
        dirty || title
    }

    fn resize(&mut self, cols: u16, rows: u16) {
        self.t.resize(cols, rows, cols as u32 * CELL_W, rows as u32 * CELL_H).ok();
        let fx = self.fx();
        fx.cols = cols;
        fx.rows = rows;
    }

    fn size(&self) -> (u16, u16) {
        (self.t.cols().unwrap_or(0), self.t.rows().unwrap_or(0))
    }

    fn text(&mut self) -> Vec<String> {
        let snap = self.rs.update(&self.t).expect("render update");
        let mut out = Vec::new();
        let mut rows = self.rows_it.update(&snap).expect("rows");
        while let Some(row) = rows.next() {
            let mut line = String::new();
            let mut cells = self.cells_it.update(row).expect("cells");
            while let Some(cell) = cells.next() {
                if matches!(cell.raw_cell().and_then(|c| c.wide()), Ok(CellWide::SpacerTail | CellWide::SpacerHead)) {
                    continue;
                }
                let g = cell.graphemes().unwrap_or_default();
                if g.is_empty() {
                    line.push(' ');
                } else {
                    line.extend(g);
                }
            }
            line.truncate(line.trim_end().len());
            out.push(line);
        }
        out
    }

    fn wrapped(&mut self) -> Vec<bool> {
        let snap = self.rs.update(&self.t).expect("render update");
        let mut rows = self.rows_it.update(&snap).expect("rows");
        let mut out = Vec::new();
        while let Some(row) = rows.next() {
            out.push(row.raw_row().and_then(|r| r.is_wrapped()).unwrap_or(false));
        }
        out
    }

    fn vt(&mut self) -> String {
        let mut f = Formatter::new(&self.t).expect("formatter");
        // palette omitted: ~5.6 KB of defaults per snapshot (engine benchmark, research/experiments/e2-engines); apps that recolour the palette lose it on resync.
        f.set_format(Format::Vt)
            .and_then(|f| f.set_trim(false))
            .and_then(|f| f.set_extras(Extras::ALL - Extras::PALETTE))
            .expect("formatter options");
        let mut buf = vec![0u8; f.format_len().unwrap_or(0) + 64];
        let n = f.format_buf(&mut buf).unwrap_or(0);
        buf.truncate(n);
        String::from_utf8_lossy(&buf).into_owned()
    }

    fn grid(&mut self) -> Grid {
        let cols = self.t.cols().unwrap_or(0);
        let snap = self.rs.update(&self.t).expect("render update");
        let cursor_style = snap.cursor_visual_style().ok().and_then(|s| match s {
            CursorStyle::Bar => Some("bar"),
            CursorStyle::Block => Some("block"),
            CursorStyle::Underline => Some("underline"),
            CursorStyle::BlockHollow => Some("block_hollow"),
            _ => None,
        });
        let mut out = Grid { cols, rows: Vec::new(), cursor_style, cursor: None };
        let mut rows = self.rows_it.update(&snap).expect("rows");
        let mut y = 0u32;
        while let Some(row) = rows.next() {
            let raw = row.raw_row().ok();
            let mut r = Row {
                wrapped: raw.and_then(|x| x.is_wrapped().ok()).unwrap_or(false),
                prompt: match raw.and_then(|x| x.semantic_prompt().ok()) {
                    Some(RowSemanticPrompt::Prompt) => Some("prompt"),
                    Some(RowSemanticPrompt::Continuation) => Some("continuation"),
                    _ => None,
                },
                cells: Vec::with_capacity(cols as usize),
            };
            let mut cells = self.cells_it.update(row).expect("cells");
            let mut x = 0u16;
            while let Some(cell) = cells.next() {
                let raw = cell.raw_cell().ok();
                let wide = raw.and_then(|c| c.wide().ok());
                if !matches!(wide, Some(CellWide::SpacerTail | CellWide::SpacerHead)) {
                    let g = cell.graphemes().unwrap_or_default();
                    let mut style = cell.style().map(gstyle).unwrap_or_default();
                    // a blank cell erased with a colour stores it as content, not style
                    match raw.and_then(|c| c.content_tag().ok()) {
                        Some(CellContentTag::BgColorPalette) => {
                            style.bg = raw.and_then(|c| c.bg_color_palette().ok()).map(|i| i.0.to_string())
                        }
                        Some(CellContentTag::BgColorRgb) => {
                            style.bg = raw
                                .and_then(|c| c.bg_color_rgb().ok())
                                .map(|c| format!("#{:02x}{:02x}{:02x}", c.r, c.g, c.b))
                        }
                        _ => {}
                    }
                    if raw.and_then(|c| c.has_hyperlink().ok()).unwrap_or(false) {
                        style.link = link_at(&self.t, x, y);
                    }
                    r.cells.push(Cell {
                        col: x,
                        width: if matches!(wide, Some(CellWide::Wide)) { 2 } else { 1 },
                        text: if g.is_empty() { " ".into() } else { g.into_iter().collect() },
                        style,
                        sem: match raw.and_then(|c| c.semantic_content().ok()) {
                            Some(CellSemanticContent::Input) => Some("input"),
                            Some(CellSemanticContent::Prompt) => Some("prompt"),
                            _ => None,
                        },
                    });
                }
                x += 1;
            }
            out.rows.push(r);
            y += 1;
        }
        out
    }

    fn history(&mut self, max: usize) -> Vec<String> {
        let n = self.t.scrollback_rows().unwrap_or(0);
        let cols = self.t.cols().unwrap_or(0);
        let mut buf = ['\0'; 32];
        (n.saturating_sub(max)..n)
            .map(|y| {
                let mut s = String::new();
                for x in 0..cols {
                    let Ok(r) = self.t.grid_ref(Point::History(Coordinate { x, y: y as u32 })) else { continue };
                    if matches!(r.cell().and_then(|c| c.wide()), Ok(CellWide::SpacerTail | CellWide::SpacerHead)) {
                        continue;
                    }
                    match r.graphemes(&mut buf) {
                        Ok(k) if k > 0 => s.extend(&buf[..k.min(buf.len())]),
                        _ => s.push(' '),
                    }
                }
                s.truncate(s.trim_end().len());
                s
            })
            .collect()
    }

    fn cursor(&mut self) -> Cursor {
        Cursor {
            row: self.t.cursor_y().unwrap_or(0),
            col: self.t.cursor_x().unwrap_or(0),
            visible: self.t.is_cursor_visible().unwrap_or(true),
        }
    }

    fn modes(&self) -> Modes {
        Modes {
            alt_screen: matches!(self.t.active_screen(), Ok(Screen::Alternate)),
            bracketed_paste: self.t.mode(Mode::BRACKETED_PASTE).unwrap_or(false),
            mouse_tracking: self.t.is_mouse_tracking().unwrap_or(false),
            app_cursor: self.t.mode(Mode::DECCKM).unwrap_or(false),
        }
    }

    fn title(&self) -> String {
        self.t.title().map(|t| String::from_utf8_lossy(t).into_owned()).unwrap_or_default()
    }

    fn encode_key(&mut self, k: &KeySpec) -> Vec<u8> {
        let (gk, ch) = gkey(k.key);
        let mut ev = key::Event::new().expect("key event");
        ev.set_action(key::Action::Press).set_key(gk).set_mods(gmods(k.mods));
        if let Some(c) = ch {
            ev.set_unshifted_codepoint(c.to_ascii_lowercase());
            if !k.mods.ctrl {
                let c = if k.mods.shift { c.to_uppercase().next().unwrap_or(c) } else { c };
                ev.set_utf8(Some(c.to_string()));
            }
        }
        self.keys.set_options_from_terminal(&self.t);
        let mut v = Vec::new();
        if self.keys.encode_to_vec(&ev, &mut v).is_err() || (v.is_empty() && ch.is_some()) {
            // keys ghostty has no layout mapping for (non-ASCII chars): fall back to legacy
            return crate::keys::legacy(k, self.modes().app_cursor);
        }
        v
    }

    fn encode_mouse(&mut self, m: &MouseSpec) -> Result<Vec<u8>, String> {
        if !self.t.is_mouse_tracking().unwrap_or(false) {
            return Err("the application has not enabled mouse reporting".into());
        }
        let (cols, rows) = self.size();
        self.mouse.set_options_from_terminal(&self.t);
        self.mouse
            .set_size(mouse::EncoderSize {
                screen_width: cols as u32 * CELL_W,
                screen_height: rows as u32 * CELL_H,
                cell_width: CELL_W,
                cell_height: CELL_H,
                padding_top: 0,
                padding_bottom: 0,
                padding_right: 0,
                padding_left: 0,
            })
            .map_err(|e| e.to_string())?;
        let mut ev = mouse::Event::new().map_err(|e| e.to_string())?;
        ev.set_action(match m.action {
            MouseAction::Press | MouseAction::Click => mouse::Action::Press, // the session splits Click
            MouseAction::Release => mouse::Action::Release,
            MouseAction::Move => mouse::Action::Motion,
        })
        .set_button(m.button.map(|b| match b {
            MouseButton::Left => mouse::Button::Left,
            MouseButton::Middle => mouse::Button::Middle,
            MouseButton::Right => mouse::Button::Right,
            MouseButton::WheelUp => mouse::Button::Four,
            MouseButton::WheelDown => mouse::Button::Five,
        }))
        .set_mods(gmods(m.mods))
        .set_position(mouse::Position {
            x: (m.col as u32 * CELL_W + CELL_W / 2) as f32,
            y: (m.row as u32 * CELL_H + CELL_H / 2) as f32,
        });
        let mut v = Vec::new();
        self.mouse.encode_to_vec(&ev, &mut v).map_err(|e| e.to_string())?;
        Ok(v)
    }
}
