// SPDX-License-Identifier: GPL-2.0-or-later
//! Release names, ordered as the console's `muos-update version` does.

/// `(1, 3, 2, 999, 1)` for v1.3.2.1; candidates (-rcN) sort before their
/// release. None when the text holds no version (developer images).
pub type Version = (u32, u32, u32, u32, u32);

pub fn parse(text: &str) -> Option<Version> {
    text.char_indices().filter(|(_, c)| *c == 'v').find_map(|(i, _)| parse_at(&text[i + 1..]))
}

fn number(s: &str) -> Option<(u32, &str)> {
    let end = s.find(|c: char| !c.is_ascii_digit()).unwrap_or(s.len());
    Some((s[..end].parse().ok()?, &s[end..]))
}

fn parse_at(s: &str) -> Option<Version> {
    let (a, s) = number(s)?;
    let (b, s) = number(s.strip_prefix('.')?)?;
    let (c, mut s) = number(s.strip_prefix('.')?)?;
    let mut hotfix = 0;
    if let Some((h, rest)) = s.strip_prefix('.').and_then(number) {
        (hotfix, s) = (h, rest);
    }
    let rc = s.strip_prefix("-rc").and_then(number).map_or(999, |(n, _)| n);
    Some((a, b, c, rc, hotfix))
}

/// "v1.3.2.1" out of "MustardOS-R36S-port-v1.3.2.1.img.xz".
pub fn label(text: &str) -> Option<String> {
    let (a, b, c, rc, h) = parse(text)?;
    let mut s = format!("v{a}.{b}.{c}");
    if h > 0 {
        s += &format!(".{h}");
    }
    if rc != 999 {
        s += &format!("-rc{rc}");
    }
    Some(s)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn order() {
        let names = ["v1.0.0-rc2", "v1.0.0", "v1.2.1", "v1.3.0", "v1.3.1", "v1.3.1.1", "v1.3.2", "v1.3.2.1", "v1.3.3", "v1.10.0"];
        for w in names.windows(2) {
            assert!(parse(w[0]) < parse(w[1]), "{w:?}");
        }
        assert_eq!(label("MustardOS-R36S-port-v1.3.2.1.img.xz").as_deref(), Some("v1.3.2.1"));
        assert_eq!(label("MustardOS-R36S-port-v1.3.3 (1).img.xz").as_deref(), Some("v1.3.3"));
        assert_eq!(label("release=MustardOS-R36S-port-v1.0.0-rc2").as_deref(), Some("v1.0.0-rc2"));
        assert_eq!(parse("test128-m21w"), None);
    }
}
