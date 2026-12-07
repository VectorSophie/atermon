use atermon_engines::*;
use std::sync::Arc;
use wezterm_term::color::ColorPalette;
use wezterm_term::config::TerminalConfiguration;
use wezterm_term::{Terminal, TerminalSize};

#[derive(Debug)]
struct Cfg;
impl TerminalConfiguration for Cfg {
    fn color_palette(&self) -> ColorPalette {
        ColorPalette::default()
    }
}

struct W(Terminal);

impl Engine for W {
    fn new(cols: usize, rows: usize) -> Self {
        let size = TerminalSize { rows, cols, pixel_width: cols * 8, pixel_height: rows * 16, dpi: 96 };
        W(Terminal::new(size, Arc::new(Cfg), "atermon-lab", "0", Box::new(std::io::sink())))
    }
    fn feed(&mut self, b: &[u8]) {
        self.0.advance_bytes(b);
    }
    fn shot(&mut self) -> Shot {
        let s = self.0.screen();
        let rows = s.lines_in_phys_range(s.phys_range(&(0..s.physical_rows as i64))).iter().map(|l| trim(l.as_str().into_owned())).collect();
        let c = self.0.cursor_pos();
        Shot { rows, cursor: (c.y as usize, c.x), alt: self.0.is_alt_screen_active() }
    }
}

fn main() {
    run::<W>("wezterm-term@aed0492");
}
