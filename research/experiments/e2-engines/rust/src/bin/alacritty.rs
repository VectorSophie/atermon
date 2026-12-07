use alacritty_terminal::event::VoidListener;
use alacritty_terminal::grid::Dimensions;
use alacritty_terminal::index::{Column, Line};
use alacritty_terminal::term::cell::Flags;
use alacritty_terminal::term::{Config, Term, TermMode};
use alacritty_terminal::vte::ansi::Processor;
use atermon_engines::*;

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

struct A {
    t: Term<VoidListener>,
    p: Processor,
    cols: usize,
    rows: usize,
}

impl Engine for A {
    fn new(cols: usize, rows: usize) -> Self {
        A { t: Term::new(Config::default(), &Sz(cols, rows), VoidListener), p: Processor::new(), cols, rows }
    }
    fn feed(&mut self, b: &[u8]) {
        self.p.advance(&mut self.t, b);
    }
    fn shot(&mut self) -> Shot {
        // ponytail: a pending synchronized update (mode 2026) is flushed so we compare what a frame would show.
        if self.p.sync_timeout().sync_timeout().is_some() {
            self.p.stop_sync(&mut self.t);
        }
        let g = self.t.grid();
        let mut rows = Vec::new();
        for l in 0..self.rows {
            let mut s = String::new();
            for c in 0..self.cols {
                let cell = &g[Line(l as i32)][Column(c)];
                if cell.flags.intersects(Flags::WIDE_CHAR_SPACER | Flags::LEADING_WIDE_CHAR_SPACER) {
                    continue;
                }
                s.push(if cell.c == '\t' { ' ' } else { cell.c }); // alacritty keeps a literal TAB in the cell for copy/paste
                if let Some(z) = cell.zerowidth() {
                    s.extend(z.iter());
                }
            }
            rows.push(trim(s));
        }
        let p = g.cursor.point;
        Shot { rows, cursor: (p.line.0 as usize, p.column.0), alt: self.t.mode().contains(TermMode::ALT_SCREEN) }
    }
}

fn main() {
    run::<A>("alacritty_terminal-0.26.0");
}
