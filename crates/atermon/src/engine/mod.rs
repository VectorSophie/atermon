//! The authoritative terminal state. One engine per session, owned by that session's actor
//! thread (libghostty-vt is not thread-safe). See docs/design/decisions/0002.
// SPDX-License-Identifier: AGPL-3.0-only

use crate::keys::KeySpec;
use atermon_protocol::{Cursor, Modes, MouseAction};

#[cfg(feature = "alacritty")]
mod alacritty;
#[cfg(feature = "ghostty")]
mod ghostty;

pub struct MouseSpec {
    pub action: MouseAction,
    /// None = motion without a button.
    pub button: Option<MouseButton>,
    pub row: u16,
    pub col: u16,
    pub mods: crate::keys::Mods,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MouseButton {
    Left,
    Middle,
    Right,
    WheelUp,
    WheelDown,
}

pub trait Engine {
    /// Parse PTY output. Answers to terminal queries accumulate for `take_replies`.
    fn feed(&mut self, data: &[u8]);
    /// Bytes the terminal must send back to the application (DA, CPR, OSC 10/11 replies...).
    fn take_replies(&mut self) -> Vec<u8>;
    /// Did anything visible (grid, cursor, modes, title) change since the last call?
    fn take_dirty(&mut self) -> bool;
    fn resize(&mut self, cols: u16, rows: u16);
    fn size(&self) -> (u16, u16);
    /// Visible rows, trailing blanks trimmed.
    fn text(&mut self) -> Vec<String>;
    /// Per visible row: soft-wrapped into the next one.
    fn wrapped(&mut self) -> Vec<bool>;
    /// VT that recreates the state on a blank terminal of the same size.
    fn vt(&mut self) -> String;
    /// Every visible cell with its style (`crate::view`). Fields an engine cannot provide stay empty.
    fn grid(&mut self) -> crate::view::Grid;
    /// Up to `max` scrollback lines above the screen, oldest first, trailing blanks trimmed.
    fn history(&mut self, max: usize) -> Vec<String>;
    fn cursor(&mut self) -> Cursor;
    fn modes(&self) -> Modes;
    fn title(&self) -> String;
    fn encode_key(&mut self, key: &KeySpec) -> Vec<u8>;
    /// Err when the application has not enabled mouse reporting.
    fn encode_mouse(&mut self, m: &MouseSpec) -> Result<Vec<u8>, String>;
    #[allow(dead_code)] // engine identity for diagnostics and tests
    fn name(&self) -> &'static str;
}

pub fn new(cols: u16, rows: u16) -> Box<dyn Engine> {
    #[cfg(feature = "ghostty")]
    {
        if std::env::var("ATERMON_ENGINE").as_deref() != Ok("alacritty") {
            return Box::new(ghostty::Ghostty::new(cols, rows));
        }
    }
    #[cfg(feature = "alacritty")]
    {
        return Box::new(alacritty::Alacritty::new(cols, rows));
    }
    #[allow(unreachable_code)]
    {
        panic!("built without an engine: enable feature `ghostty` or `alacritty`")
    }
}

pub fn available() -> Vec<&'static str> {
    [("ghostty", cfg!(feature = "ghostty")), ("alacritty", cfg!(feature = "alacritty"))]
        .into_iter()
        .filter(|e| e.1)
        .map(|e| e.0)
        .collect()
}

#[cfg(test)]
#[allow(clippy::vec_init_then_push)] // cfg-gated pushes
mod tests {
    use super::*;

    /// Runs against whichever engines are compiled in.
    fn engines() -> Vec<Box<dyn Engine>> {
        let mut v: Vec<Box<dyn Engine>> = Vec::new();
        #[cfg(feature = "ghostty")]
        v.push(Box::new(ghostty::Ghostty::new(10, 4)));
        #[cfg(feature = "alacritty")]
        v.push(Box::new(alacritty::Alacritty::new(10, 4)));
        v
    }

    #[test]
    fn basics_and_vt_roundtrip() {
        for mut e in engines() {
            e.feed("ab\x1b[1;31mc\x1b[0m\r\n한x\x1b(0lqk\x1b(B".as_bytes());
            assert!(e.take_dirty(), "{}", e.name());
            assert!(!e.take_dirty(), "{}", e.name());
            assert_eq!(e.text(), vec!["abc", "한x┌─┐", "", ""], "{}", e.name());
            assert_eq!(e.cursor(), Cursor { row: 1, col: 6, visible: true }, "{}", e.name());
            e.feed(b"\x1b[6n");
            assert_eq!(e.take_replies(), b"\x1b[2;7R", "{} CPR", e.name());
            e.feed(b"\x1b[?1049h\x1b[?2004hALT");
            let m = e.modes();
            assert!(m.alt_screen && m.bracketed_paste, "{}", e.name());
            // reconnect: the VT snapshot reproduces text + cursor in a fresh engine
            let vt = e.vt();
            let mut f = new_like(e.name());
            f.feed(vt.as_bytes());
            assert_eq!(f.text(), e.text(), "{} vt roundtrip text", e.name());
            assert_eq!(f.cursor(), e.cursor(), "{} vt roundtrip cursor", e.name());
        }
    }

    #[test]
    fn colour_only_change_is_dirty() {
        // a selection that moves by colour alone: same text, cursor and modes (it guards input revisions)
        for mut e in engines() {
            e.feed(b"\x1b[7mone\x1b[0m\r\ntwo\x1b[H");
            e.take_dirty();
            e.feed(b"one\r\n\x1b[7mtwo\x1b[0m\x1b[H");
            assert!(e.take_dirty(), "{}", e.name());
        }
    }

    #[test]
    fn grid_styles_and_history() {
        for mut e in engines() {
            e.feed(b"\x1b[7mse\x1b[0m \x1b[1;4;38;5;196mx\x1b[0m\x1b[48;2;1;2;3m \x1b[0m\x1b]8;;https://a.b\x1b\\L\x1b]8;;\x1b\\");
            let g = e.grid();
            let c = &g.rows[0].cells;
            assert!(c[0].style.inverse && c[0].text == "s", "{} {:?}", e.name(), c[0]);
            assert!(c[3].style.bold && c[3].style.underline.as_deref() == Some("single"), "{} {:?}", e.name(), c[3]);
            assert_eq!(c[3].style.fg.as_deref(), Some("196"), "{}", e.name());
            assert_eq!(c[4].style.bg.as_deref(), Some("#010203"), "{}", e.name());
            assert_eq!(c[5].style.link.as_deref(), Some("https://a.b"), "{}", e.name());
            assert_eq!(g.rows[0].text(), "se x L", "{}", e.name());
            // erase with a background colour: both engines report it on the blank cells
            e.feed(b"[44m[K[0m");
            assert_eq!(e.grid().rows[0].cells[9].style.bg.as_deref(), Some("4"), "{} erased bg", e.name());
            e.feed(b"\r\n1\r\n2\r\n3\r\n4\r\n5");
            assert_eq!(e.history(2), vec!["se x L", "1"], "{}", e.name());
        }
    }

    fn new_like(name: &str) -> Box<dyn Engine> {
        match name {
            #[cfg(feature = "ghostty")]
            "ghostty" => Box::new(ghostty::Ghostty::new(10, 4)),
            #[cfg(feature = "alacritty")]
            "alacritty" => Box::new(alacritty::Alacritty::new(10, 4)),
            _ => unreachable!(),
        }
    }

    #[test]
    fn keys_follow_app_mode() {
        for mut e in engines() {
            let up = crate::keys::parse("up").unwrap();
            assert_eq!(e.encode_key(&up), b"\x1b[A", "{}", e.name());
            e.feed(b"\x1b[?1h"); // DECCKM
            assert_eq!(e.encode_key(&up), b"\x1bOA", "{}", e.name());
            assert_eq!(e.encode_key(&crate::keys::parse("ctrl+c").unwrap()), b"\x03", "{}", e.name());
            let click = MouseSpec {
                action: MouseAction::Press,
                button: Some(MouseButton::Left),
                row: 1,
                col: 2,
                mods: Default::default(),
            };
            assert!(e.encode_mouse(&click).is_err(), "{} mouse off", e.name());
            e.feed(b"\x1b[?1000h\x1b[?1006h");
            assert_eq!(e.encode_mouse(&click).unwrap(), b"\x1b[<0;3;2M", "{} SGR mouse", e.name());
        }
    }
}
