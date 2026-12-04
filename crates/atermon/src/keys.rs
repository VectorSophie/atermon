//! Named keys ("ctrl+c", "shift+tab", "f5", "a") -> a parsed spec. Engines encode the spec for the
//! app's negotiated keyboard mode; `legacy` is the xterm-compatible encoding used by the fallback engine.
// SPDX-License-Identifier: AGPL-3.0-only

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Named {
    Enter,
    Tab,
    Esc,
    Backspace,
    Space,
    Up,
    Down,
    Left,
    Right,
    Home,
    End,
    PageUp,
    PageDown,
    Insert,
    Delete,
    F(u8),
    Char(char),
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Mods {
    pub ctrl: bool,
    pub alt: bool,
    pub shift: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct KeySpec {
    pub key: Named,
    pub mods: Mods,
}

pub fn parse(spec: &str) -> Result<KeySpec, String> {
    let mut mods = Mods::default();
    // a trailing '+' is the plus key itself: "+", "ctrl++", "ctrl+alt++"
    let (prefix, last) = match spec.strip_suffix('+') {
        Some(rest) if rest.is_empty() || rest.ends_with('+') => (rest.trim_end_matches('+'), "+"),
        _ => spec.rsplit_once('+').unwrap_or(("", spec)),
    };
    if last.is_empty() {
        return Err("empty key".into());
    }
    for m in prefix.split('+').filter(|m| !m.is_empty()) {
        match m.to_ascii_lowercase().as_str() {
            "ctrl" | "control" | "c" => mods.ctrl = true,
            "alt" | "meta" | "m" | "opt" | "option" => mods.alt = true,
            "shift" | "s" => mods.shift = true,
            other => return Err(format!("unknown modifier '{other}' in '{spec}'")),
        }
    }
    let lower = last.to_ascii_lowercase();
    let key = match lower.as_str() {
        "enter" | "return" | "cr" => Named::Enter,
        "tab" => Named::Tab,
        "esc" | "escape" => Named::Esc,
        "backspace" | "bs" => Named::Backspace,
        "space" => Named::Space,
        "up" => Named::Up,
        "down" => Named::Down,
        "left" => Named::Left,
        "right" => Named::Right,
        "home" => Named::Home,
        "end" => Named::End,
        "pageup" | "pgup" => Named::PageUp,
        "pagedown" | "pgdn" => Named::PageDown,
        "insert" | "ins" => Named::Insert,
        "delete" | "del" => Named::Delete,
        f if f.len() >= 2
            && f.starts_with('f')
            && f[1..].parse::<u8>().is_ok_and(|n| (1..=12).contains(&n)) =>
        {
            Named::F(f[1..].parse().unwrap())
        }
        _ => {
            let mut chars = last.chars();
            match (chars.next(), chars.next()) {
                (Some(c), None) => Named::Char(c),
                _ => return Err(format!("unknown key '{last}'")),
            }
        }
    };
    Ok(KeySpec { key, mods })
}

/// xterm legacy encoding (no kitty / modifyOtherKeys). `app_cursor` = DECCKM.
pub fn legacy(k: &KeySpec, app_cursor: bool) -> Vec<u8> {
    let m = k.mods;
    let modparam = 1 + (m.shift as u8) + 2 * (m.alt as u8) + 4 * (m.ctrl as u8);
    let csi_mod = |final_: &str, num: &str| -> Vec<u8> {
        if modparam > 1 {
            format!(
                "\x1b[{};{}{}",
                if num.is_empty() { "1" } else { num },
                modparam,
                final_
            )
            .into_bytes()
        } else if num.is_empty() {
            if app_cursor && "ABCDHF".contains(final_) {
                format!("\x1bO{final_}")
            } else {
                format!("\x1b[{final_}")
            }
            .into_bytes()
        } else {
            format!("\x1b[{num}{final_}").into_bytes()
        }
    };
    let esc_if_alt = |mut v: Vec<u8>| {
        if m.alt {
            v.insert(0, 0x1b);
        }
        v
    };
    match k.key {
        Named::Enter => esc_if_alt(vec![b'\r']),
        Named::Tab if m.shift => b"\x1b[Z".to_vec(),
        Named::Tab => esc_if_alt(vec![b'\t']),
        Named::Esc => esc_if_alt(vec![0x1b]),
        Named::Backspace => esc_if_alt(vec![if m.ctrl { 0x08 } else { 0x7f }]),
        Named::Space => esc_if_alt(vec![if m.ctrl { 0 } else { b' ' }]),
        Named::Up => csi_mod("A", ""),
        Named::Down => csi_mod("B", ""),
        Named::Right => csi_mod("C", ""),
        Named::Left => csi_mod("D", ""),
        Named::Home => csi_mod("H", ""),
        Named::End => csi_mod("F", ""),
        Named::Insert => csi_mod("~", "2"),
        Named::Delete => csi_mod("~", "3"),
        Named::PageUp => csi_mod("~", "5"),
        Named::PageDown => csi_mod("~", "6"),
        Named::F(n @ 1..=4) => {
            let f = ["P", "Q", "R", "S"][n as usize - 1];
            if modparam > 1 {
                format!("\x1b[1;{modparam}{f}").into_bytes()
            } else {
                format!("\x1bO{f}").into_bytes()
            }
        }
        Named::F(n) => {
            let code = [15, 17, 18, 19, 20, 21, 23, 24][(n as usize).clamp(5, 12) - 5];
            csi_mod("~", &code.to_string())
        }
        Named::Char(c) => {
            let c = if m.shift { c.to_ascii_uppercase() } else { c };
            let mut v = if m.ctrl && c.is_ascii() {
                match c.to_ascii_lowercase() {
                    l @ 'a'..='z' => vec![l as u8 - b'a' + 1],
                    '@' | ' ' | '2' => vec![0],
                    '[' | '3' => vec![0x1b],
                    '\\' | '4' => vec![0x1c],
                    ']' | '5' => vec![0x1d],
                    '^' | '6' => vec![0x1e],
                    '_' | '/' | '7' => vec![0x1f],
                    '?' | '8' => vec![0x7f],
                    _ => c.to_string().into_bytes(),
                }
            } else {
                c.to_string().into_bytes()
            };
            if m.alt {
                v.insert(0, 0x1b);
            }
            v
        }
    }
}

/// Paste: bracketed when the app enabled mode 2004 (end marker stripped from the payload so the
/// paste cannot terminate itself), otherwise newlines become CR like a real terminal paste.
pub fn paste(text: &str, bracketed: bool) -> Vec<u8> {
    if bracketed {
        let body = text.replace("\x1b[201~", "");
        format!("\x1b[200~{body}\x1b[201~").into_bytes()
    } else {
        text.replace("\r\n", "\r").replace('\n', "\r").into_bytes()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn enc(s: &str) -> Vec<u8> {
        legacy(&parse(s).unwrap(), false)
    }

    #[test]
    fn parse_and_legacy() {
        assert_eq!(enc("ctrl+c"), b"\x03");
        assert_eq!(enc("enter"), b"\r");
        assert_eq!(enc("shift+tab"), b"\x1b[Z");
        assert_eq!(enc("alt+x"), b"\x1bx");
        assert_eq!(enc("up"), b"\x1b[A");
        assert_eq!(legacy(&parse("up").unwrap(), true), b"\x1bOA");
        assert_eq!(enc("ctrl+right"), b"\x1b[1;5C");
        assert_eq!(enc("f5"), b"\x1b[15~");
        assert_eq!(enc("f1"), b"\x1bOP");
        assert_eq!(enc("+"), b"+");
        assert_eq!(enc("ctrl++"), b"+");
        assert_eq!(enc("ctrl+alt++"), b"\x1b+");
        assert!(parse("hyper+x").is_err());
        assert!(parse("f13").is_err());
        assert_eq!(paste("a\nb", false), b"a\rb");
        assert_eq!(paste("x\x1b[201~y", true), b"\x1b[200~xy\x1b[201~");
    }
}
