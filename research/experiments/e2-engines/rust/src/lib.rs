//! Shared harness for engine adapters: read the flat trace, feed an engine, dump checkpoints as JSON.
use std::time::Instant;

pub enum Ev {
    Out(Vec<u8>),
    Mark(String),
}

pub fn read_trace(path: &str) -> Vec<Ev> {
    let b = std::fs::read(path).expect("read trace");
    let mut i = 0;
    let mut v = Vec::new();
    while i + 5 <= b.len() {
        let n = u32::from_le_bytes(b[i + 1..i + 5].try_into().unwrap()) as usize;
        let d = b[i + 5..i + 5 + n].to_vec();
        v.push(if b[i] == b'o' { Ev::Out(d) } else { Ev::Mark(String::from_utf8(d).unwrap()) });
        i += 5 + n;
    }
    v
}

pub struct Shot {
    pub rows: Vec<String>,
    pub cursor: (usize, usize),
    pub alt: bool,
}

pub trait Engine {
    fn new(cols: usize, rows: usize) -> Self;
    fn feed(&mut self, b: &[u8]);
    fn shot(&mut self) -> Shot;
    /// VT bytes that recreate the visible state on a blank terminal, if the engine can produce them.
    fn serialize(&mut self) -> Option<Vec<u8>> {
        None
    }
}

/// argv: TRACE COLS ROWS [repeat]. Prints one JSON object.
pub fn run<E: Engine>(name: &str) {
    let a: Vec<String> = std::env::args().collect();
    let (cols, rows): (usize, usize) = (a[2].parse().unwrap(), a[3].parse().unwrap());
    let repeat: usize = a.get(4).map(|s| s.parse().unwrap()).unwrap_or(1);
    let evs = read_trace(&a[1]);
    // Throughput: feed all output `repeat` times into a fresh engine, no dumps.
    let t = Instant::now();
    for _ in 0..repeat {
        let mut e = E::new(cols, rows);
        for ev in &evs {
            if let Ev::Out(d) = ev {
                e.feed(d);
            }
        }
    }
    let feed_ns = t.elapsed().as_nanos() / repeat as u128;
    let mut e = E::new(cols, rows);
    let mut cps = Vec::new();
    for ev in &evs {
        match ev {
            Ev::Out(d) => e.feed(d),
            Ev::Mark(m) => {
                let s = e.shot();
                let ser = e.serialize();
                let (ser_len, rt) = match &ser {
                    Some(v) => {
                        let mut f = E::new(cols, rows);
                        f.feed(v);
                        let r = f.shot();
                        (Some(v.len()), Some(r.rows == s.rows && r.cursor == s.cursor))
                    }
                    None => (None, None),
                };
                cps.push(serde_json::json!({"mark": m, "rows": s.rows, "cursor": [s.cursor.0, s.cursor.1], "alt": s.alt, "ser_len": ser_len, "rt_ok": rt}));
            }
        }
    }
    println!("{}", serde_json::json!({"engine": name, "feed_ns": feed_ns as u64, "checkpoints": cps}));
}

pub fn trim(s: String) -> String {
    s.trim_end().to_string()
}
