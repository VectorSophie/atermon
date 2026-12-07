use atermon_engines::*;

struct V(vt100::Parser, u16);

impl Engine for V {
    fn new(cols: usize, rows: usize) -> Self {
        V(vt100::Parser::new(std::num::NonZero::new(rows as u16).unwrap(), std::num::NonZero::new(cols as u16).unwrap(), 0), cols as u16)
    }
    fn feed(&mut self, b: &[u8]) {
        self.0.process(b);
    }
    fn shot(&mut self) -> Shot {
        let s = self.0.screen();
        let (r, c) = s.cursor_position();
        Shot { rows: s.rows(0, self.1).map(trim).collect(), cursor: (r as usize, c as usize), alt: s.alternate_screen() }
    }
    fn serialize(&mut self) -> Option<Vec<u8>> {
        Some(self.0.screen().state_formatted().into())
    }
}

fn main() {
    run::<V>("vt100-0.18.1");
}
