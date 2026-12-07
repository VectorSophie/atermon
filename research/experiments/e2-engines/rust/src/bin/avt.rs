use atermon_engines::*;

// avt consumes text, so carry incomplete UTF-8 sequences across chunk boundaries.
struct V(avt::Terminal, Vec<u8>);

impl Engine for V {
    fn new(cols: usize, rows: usize) -> Self {
        V(avt::Terminal::new(cols, rows).unwrap(), Vec::new())
    }
    fn feed(&mut self, b: &[u8]) {
        self.1.extend_from_slice(b);
        let keep = match std::str::from_utf8(&self.1) {
            Ok(_) => 0,
            Err(e) if e.error_len().is_none() => self.1.len() - e.valid_up_to(),
            Err(_) => 0,
        };
        let cut = self.1.len() - keep;
        let s = String::from_utf8_lossy(&self.1[..cut]).into_owned();
        self.1.drain(..cut);
        self.0.feed(s.as_str());
    }
    fn shot(&mut self) -> Shot {
        let c = self.0.cursor();
        Shot {
            rows: self.0.screen().visible_rows().map(|r: &avt::Row| trim(r.text())).collect(),
            cursor: (c.row, c.col),
            alt: matches!(self.0.cursor_position().screen, avt::ScreenKind::Alternate),
        }
    }
    fn serialize(&mut self) -> Option<Vec<u8>> {
        Some(self.0.dump().into_bytes())
    }
}

fn main() {
    run::<V>("avt-0.21.0");
}
