// SPDX-License-Identifier: AGPL-3.0-only
//! Terminal queries an application sends, which the host's engine already answers. Stripped from the
//! output streamed to renderer clients so their terminals don't answer a second time (research: "the host must
//! not forward a client's answers"). Patterns come from the terminal query census (research/experiments/e1-traces).
// SPDX-License-Identifier: AGPL-3.0-only

use regex::bytes::Regex;
use std::borrow::Cow;
use std::sync::LazyLock;

static QUERIES: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(concat!(
        r"\x1b\[[>=]?0?c",                            // DA1 / DA2 / DA3
        r"|\x1b\[\??[56]n",                           // DSR, CPR
        r"|\x1b\[>0?q",                               // XTVERSION
        r"|\x1b\](?:1[0-9]|4;\d+);\?(?:\x07|\x1b\\)", // OSC 10-19 / OSC 4 colour queries
        r"|\x1b\[\??\d+\$p",                          // DECRQM
        r"|\x1b\[\?u",                                // kitty keyboard query
        r"|\x1bP[+$]q[^\x1b]*\x1b\\",                 // XTGETTCAP, DECRQSS
        r"|\x1b\[1[468]t",                            // XTWINOPS size reports
        r"|\x1b_G[^\x1b]*a=q[^\x1b]*\x1b\\",          // kitty graphics query
    ))
    .expect("valid regex")
});

// simplification: per-chunk regex; a query split across two PTY reads slips through (rare: queries are a
// few bytes and usually written in one call). Carry a tail across chunks if that ever shows up.
pub fn strip(data: &[u8]) -> Cow<'_, [u8]> {
    QUERIES.replace_all(data, &b""[..])
}

#[test]
fn strips_queries_only() {
    let s = b"a\x1b[c\x1b[>0c\x1b[6n\x1b]11;?\x07\x1b[?2026$p\x1b[?u\x1bP+q544e\x1b\\\x1b[14t\x1b[1;31mb\x1b[0m\x1b[2J";
    assert_eq!(&*strip(s), b"a\x1b[1;31mb\x1b[0m\x1b[2J");
    assert_eq!(&*strip(b"\x1b[?1049h\x1b[?25l"), b"\x1b[?1049h\x1b[?25l");
}
