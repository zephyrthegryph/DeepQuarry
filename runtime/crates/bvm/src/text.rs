//! Text built-ins on byte strings (DM text is bytes, UTF-8 by convention).

use crate::value::{format_number, Value};

/// Resolve DM's `(start, end)` pair on a text of `len` units into a 0-based
/// half-open range. `start` is 1-based and may be negative (from the end);
/// `end` is 1-based exclusive, `0` means "to the end", negative counts from the end.
pub fn resolve_range(len: usize, start: i64, end: i64) -> Option<(usize, usize)> {
    let len = len as i64;
    let s = if start < 0 { len + start + 1 } else { start };
    let e = if end <= 0 { len + end + 1 } else { end };
    if s < 1 || s > len + 1 || e < s || e > len + 1 {
        // DM clamps an oversized end; an unusable start gives no range.
        let e = e.min(len + 1);
        if s >= 1 && s <= len + 1 && e >= s {
            return Some(((s - 1) as usize, (e - 1) as usize));
        }
        return None;
    }
    Some(((s - 1) as usize, (e - 1) as usize))
}

pub fn copytext(t: &[u8], start: i64, end: i64) -> Vec<u8> {
    match resolve_range(t.len(), start, end) {
        Some((s, e)) => t[s..e].to_vec(),
        None => Vec::new(),
    }
}

fn fold(b: u8) -> u8 {
    b.to_ascii_lowercase()
}

/// 1-based position of the first occurrence of `needle` at or after `start`
/// and ending before `end`, or 0.
pub fn findtext(hay: &[u8], needle: &[u8], start: i64, end: i64, exact: bool) -> usize {
    let Some((s, e)) = resolve_range(hay.len(), start, end) else { return 0 };
    let h = &hay[s..e];
    if needle.is_empty() {
        return s + 1;
    }
    if needle.len() > h.len() {
        return 0;
    }
    for i in 0..=(h.len() - needle.len()) {
        let ok = if exact {
            &h[i..i + needle.len()] == needle
        } else {
            h[i..i + needle.len()].iter().zip(needle).all(|(a, b)| fold(*a) == fold(*b))
        };
        if ok {
            return s + i + 1;
        }
    }
    0
}

pub fn findlasttext(hay: &[u8], needle: &[u8], start: i64, end: i64, exact: bool) -> usize {
    // `start` counts from the end for findlasttext: it is the position to search backwards from.
    let len = hay.len() as i64;
    let from = if start == 0 { len } else if start < 0 { len + start + 1 } else { start };
    let stop = if end <= 0 { 0 } else { end - 1 };
    if needle.len() > hay.len() {
        return 0;
    }
    let mut i = (from - needle.len() as i64).min(len - needle.len() as i64);
    while i >= stop.max(0) {
        let u = i as usize;
        let seg = &hay[u..u + needle.len()];
        let ok = if exact { seg == needle } else { seg.iter().zip(needle).all(|(a, b)| fold(*a) == fold(*b)) };
        if ok {
            return u + 1;
        }
        i -= 1;
    }
    0
}

pub fn replacetext(hay: &[u8], needle: &[u8], repl: &[u8], start: i64, end: i64, exact: bool) -> Vec<u8> {
    let Some((s, e)) = resolve_range(hay.len(), start, end) else { return hay.to_vec() };
    if needle.is_empty() {
        return hay.to_vec();
    }
    let mut out = hay[..s].to_vec();
    let mut i = s;
    while i < e {
        let hit = i + needle.len() <= e
            && if exact {
                &hay[i..i + needle.len()] == needle
            } else {
                hay[i..i + needle.len()].iter().zip(needle).all(|(a, b)| fold(*a) == fold(*b))
            };
        if hit {
            out.extend_from_slice(repl);
            i += needle.len();
        } else {
            out.push(hay[i]);
            i += 1;
        }
    }
    out.extend_from_slice(&hay[e..]);
    out
}

pub fn splittext(t: &[u8], delim: &[u8], start: i64, end: i64, include: bool) -> Vec<Vec<u8>> {
    let Some((s, e)) = resolve_range(t.len(), start, end) else { return Vec::new() };
    let t = &t[s..e];
    let mut parts = Vec::new();
    if delim.is_empty() {
        for b in t {
            parts.push(vec![*b]);
        }
        return parts;
    }
    let mut cur = Vec::new();
    let mut i = 0;
    while i < t.len() {
        if i + delim.len() <= t.len() && &t[i..i + delim.len()] == delim {
            parts.push(std::mem::take(&mut cur));
            if include {
                parts.push(delim.to_vec());
            }
            i += delim.len();
        } else {
            cur.push(t[i]);
            i += 1;
        }
    }
    parts.push(cur);
    parts
}

pub fn upper(t: &[u8]) -> Vec<u8> {
    t.to_ascii_uppercase()
}

pub fn lower(t: &[u8]) -> Vec<u8> {
    t.to_ascii_lowercase()
}

/// `text2num`: the leading decimal number of the text, or null.
pub fn text2num(t: &[u8]) -> Value {
    let s = String::from_utf8_lossy(t);
    let s = s.trim_start();
    let mut end = 0;
    let b = s.as_bytes();
    let mut seen_digit = false;
    let mut i = 0;
    if i < b.len() && (b[i] == b'-' || b[i] == b'+') {
        i += 1;
    }
    while i < b.len() && b[i].is_ascii_digit() {
        i += 1;
        seen_digit = true;
        end = i;
    }
    if i < b.len() && b[i] == b'.' {
        let mut j = i + 1;
        let mut frac = false;
        while j < b.len() && b[j].is_ascii_digit() {
            j += 1;
            frac = true;
        }
        if frac || seen_digit {
            seen_digit |= frac;
            end = j;
            i = j;
        }
    }
    if seen_digit && i < b.len() && (b[i] == b'e' || b[i] == b'E') {
        let mut j = i + 1;
        if j < b.len() && (b[j] == b'-' || b[j] == b'+') {
            j += 1;
        }
        let ds = j;
        while j < b.len() && b[j].is_ascii_digit() {
            j += 1;
        }
        if j > ds {
            end = j;
        }
    }
    if !seen_digit {
        return Value::Null;
    }
    match s[..end].parse::<f64>() {
        Ok(v) => Value::Num(v as f32),
        Err(_) => Value::Null,
    }
}

pub fn num2text(n: f32) -> Vec<u8> {
    format_number(n).into_bytes()
}

pub fn text2ascii(t: &[u8], pos: i64) -> Value {
    if pos < 1 || pos as usize > t.len() {
        return Value::Null;
    }
    // A multibyte UTF-8 sequence yields its code point.
    let rest = &t[pos as usize - 1..];
    let len = match rest[0] {
        0..=0x7f => 1,
        0xc0..=0xdf => 2,
        0xe0..=0xef => 3,
        _ => 4,
    }
    .min(rest.len());
    match std::str::from_utf8(&rest[..len]).ok().and_then(|s| s.chars().next()) {
        Some(c) => Value::Num(c as u32 as f32),
        None => Value::Num(rest[0] as f32),
    }
}

pub fn ascii2text(n: f32) -> Vec<u8> {
    match char::from_u32(n as u32) {
        Some(c) => c.to_string().into_bytes(),
        None => Vec::new(),
    }
}

pub fn trim(t: &[u8], left: bool, right: bool) -> Vec<u8> {
    let ws = |b: &u8| matches!(*b, b' ' | b'\t' | b'\n' | b'\r');
    let mut s = 0;
    let mut e = t.len();
    if left {
        while s < e && ws(&t[s]) {
            s += 1;
        }
    }
    if right {
        while e > s && ws(&t[e - 1]) {
            e -= 1;
        }
    }
    t[s..e].to_vec()
}

pub fn ckey(t: &[u8]) -> Vec<u8> {
    t.iter().filter(|b| b.is_ascii_alphanumeric() || **b == b'@').map(|b| b.to_ascii_lowercase()).collect()
}

pub fn html_encode(t: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(t.len());
    for &b in t {
        match b {
            b'<' => out.extend_from_slice(b"&lt;"),
            b'>' => out.extend_from_slice(b"&gt;"),
            b'&' => out.extend_from_slice(b"&amp;"),
            b'"' => out.extend_from_slice(b"&quot;"),
            _ => out.push(b),
        }
    }
    out
}

pub fn html_decode(t: &[u8]) -> Vec<u8> {
    let mut s = t.to_vec();
    for (from, to) in [(&b"&lt;"[..], &b"<"[..]), (b"&gt;", b">"), (b"&quot;", b"\""), (b"&amp;", b"&")] {
        s = replacetext(&s, from, to, 1, 0, true);
    }
    s
}

/// Case-insensitive three-way comparison as `sorttext` reports it.
pub fn sorttext(a: &[u8], b: &[u8], exact: bool) -> i32 {
    let ord = if exact { a.cmp(b) } else { a.to_ascii_lowercase().cmp(&b.to_ascii_lowercase()) };
    match ord {
        std::cmp::Ordering::Less => -1,
        std::cmp::Ordering::Equal => 0,
        std::cmp::Ordering::Greater => 1,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn copytext_ranges() {
        assert_eq!(copytext(b"abcdef", 2, 4), b"bc");
        assert_eq!(copytext(b"abcdef", 2, 0), b"bcdef");
        assert_eq!(copytext(b"abcdef", -2, 0), b"ef");
        assert_eq!(copytext(b"abcdef", 1, -1), b"abcde");
        assert_eq!(copytext(b"abc", 9, 0), b"");
    }

    #[test]
    fn find_and_replace() {
        assert_eq!(findtext(b"Hello", b"LL", 1, 0, false), 3);
        assert_eq!(findtext(b"Hello", b"LL", 1, 0, true), 0);
        assert_eq!(replacetext(b"aXbxc", b"x", b"-", 1, 0, false), b"a-b-c");
        assert_eq!(replacetext(b"aXbxc", b"x", b"-", 1, 0, true), b"aXb-c");
        assert_eq!(findlasttext(b"abcabc", b"b", 0, 0, false), 5);
    }

    #[test]
    fn numbers_from_text() {
        assert!(matches!(text2num(b"12"), Value::Num(n) if n == 12.0));
        assert!(matches!(text2num(b"-3.5x"), Value::Num(n) if n == -3.5));
        assert!(text2num(b"abc").is_null());
    }

    #[test]
    fn split() {
        let p = splittext(b"a,b,,c", b",", 1, 0, false);
        assert_eq!(p, vec![b"a".to_vec(), b"b".to_vec(), vec![], b"c".to_vec()]);
    }
}
