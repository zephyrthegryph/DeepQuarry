//! Encoders and decoders: JSON, URL escapes, query strings, hashes, colours.

use crate::host::Host;
use crate::list::DmList;
use crate::value::{format_number, Value};
use crate::vm::{Trap, Vm};

const HEX: &[u8; 16] = b"0123456789abcdef";

pub fn url_encode(t: &[u8], plus_for_space: bool) -> Vec<u8> {
    let mut out = Vec::with_capacity(t.len());
    for &b in t {
        if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.') {
            out.push(b);
        } else if b == b' ' && plus_for_space {
            out.push(b'+');
        } else {
            out.extend_from_slice(&[b'%', HEX[(b >> 4) as usize], HEX[(b & 15) as usize]]);
        }
    }
    out
}

pub fn url_decode(t: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(t.len());
    let mut i = 0;
    while i < t.len() {
        match t[i] {
            b'+' => out.push(b' '),
            b'%' if i + 2 < t.len() + 0 && t.get(i + 1).is_some_and(u8::is_ascii_hexdigit) && t.get(i + 2).is_some_and(u8::is_ascii_hexdigit) => {
                let h = (t[i + 1] as char).to_digit(16).unwrap() * 16 + (t[i + 2] as char).to_digit(16).unwrap();
                out.push(h as u8);
                i += 2;
            }
            b => out.push(b),
        }
        i += 1;
    }
    out
}

pub fn hex(bytes: &[u8]) -> Vec<u8> {
    let mut o = Vec::with_capacity(bytes.len() * 2);
    for b in bytes {
        o.push(HEX[(b >> 4) as usize]);
        o.push(HEX[(b & 15) as usize]);
    }
    o
}

pub fn md5(data: &[u8]) -> [u8; 16] {
    const S: [u32; 64] = [
        7, 12, 17, 22, 7, 12, 17, 22, 7, 12, 17, 22, 7, 12, 17, 22, 5, 9, 14, 20, 5, 9, 14, 20, 5, 9, 14, 20, 5, 9, 14, 20, 4, 11, 16, 23, 4, 11, 16, 23, 4,
        11, 16, 23, 4, 11, 16, 23, 6, 10, 15, 21, 6, 10, 15, 21, 6, 10, 15, 21, 6, 10, 15, 21,
    ];
    let k: Vec<u32> = (0..64).map(|i| ((i as f64 + 1.0).sin().abs() * 4294967296.0) as u32).collect();
    let (mut a0, mut b0, mut c0, mut d0) = (0x67452301u32, 0xefcdab89u32, 0x98badcfeu32, 0x10325476u32);
    let mut msg = data.to_vec();
    msg.push(0x80);
    while msg.len() % 64 != 56 {
        msg.push(0);
    }
    msg.extend_from_slice(&((data.len() as u64) * 8).to_le_bytes());
    for chunk in msg.chunks(64) {
        let m: Vec<u32> = chunk.chunks(4).map(|w| u32::from_le_bytes([w[0], w[1], w[2], w[3]])).collect();
        let (mut a, mut b, mut c, mut d) = (a0, b0, c0, d0);
        for i in 0..64 {
            let (mut f, g) = match i / 16 {
                0 => ((b & c) | (!b & d), i),
                1 => ((d & b) | (!d & c), (5 * i + 1) % 16),
                2 => (b ^ c ^ d, (3 * i + 5) % 16),
                _ => (c ^ (b | !d), (7 * i) % 16),
            };
            f = f.wrapping_add(a).wrapping_add(k[i]).wrapping_add(m[g]);
            a = d;
            d = c;
            c = b;
            b = b.wrapping_add(f.rotate_left(S[i]));
        }
        a0 = a0.wrapping_add(a);
        b0 = b0.wrapping_add(b);
        c0 = c0.wrapping_add(c);
        d0 = d0.wrapping_add(d);
    }
    let mut out = [0u8; 16];
    for (i, v) in [a0, b0, c0, d0].iter().enumerate() {
        out[i * 4..i * 4 + 4].copy_from_slice(&v.to_le_bytes());
    }
    out
}

pub fn sha1(data: &[u8]) -> [u8; 20] {
    let mut h: [u32; 5] = [0x67452301, 0xEFCDAB89, 0x98BADCFE, 0x10325476, 0xC3D2E1F0];
    let mut msg = data.to_vec();
    msg.push(0x80);
    while msg.len() % 64 != 56 {
        msg.push(0);
    }
    msg.extend_from_slice(&((data.len() as u64) * 8).to_be_bytes());
    for chunk in msg.chunks(64) {
        let mut w = [0u32; 80];
        for i in 0..16 {
            w[i] = u32::from_be_bytes([chunk[i * 4], chunk[i * 4 + 1], chunk[i * 4 + 2], chunk[i * 4 + 3]]);
        }
        for i in 16..80 {
            w[i] = (w[i - 3] ^ w[i - 8] ^ w[i - 14] ^ w[i - 16]).rotate_left(1);
        }
        let (mut a, mut b, mut c, mut d, mut e) = (h[0], h[1], h[2], h[3], h[4]);
        for (i, wi) in w.iter().enumerate() {
            let (f, k) = match i / 20 {
                0 => ((b & c) | (!b & d), 0x5A827999u32),
                1 => (b ^ c ^ d, 0x6ED9EBA1),
                2 => ((b & c) | (b & d) | (c & d), 0x8F1BBCDC),
                _ => (b ^ c ^ d, 0xCA62C1D6),
            };
            let t = a.rotate_left(5).wrapping_add(f).wrapping_add(e).wrapping_add(k).wrapping_add(*wi);
            e = d;
            d = c;
            c = b.rotate_left(30);
            b = a;
            a = t;
        }
        for (x, y) in h.iter_mut().zip([a, b, c, d, e]) {
            *x = x.wrapping_add(y);
        }
    }
    let mut out = [0u8; 20];
    for (i, v) in h.iter().enumerate() {
        out[i * 4..i * 4 + 4].copy_from_slice(&v.to_be_bytes());
    }
    out
}

fn json_str(out: &mut Vec<u8>, t: &[u8]) {
    out.push(b'"');
    if let Ok(s) = std::str::from_utf8(t) {
        if !s.is_ascii() {
            // Non-ASCII characters are written as \uXXXX escapes (surrogate pairs above the BMP).
            for ch in s.chars() {
                if ch.is_ascii() {
                    json_str_byte(out, ch as u8);
                } else {
                    let mut buf = [0u16; 2];
                    for u in ch.encode_utf16(&mut buf) {
                        out.extend_from_slice(format!("\\u{:04x}", u).as_bytes());
                    }
                }
            }
            out.push(b'"');
            return;
        }
    }
    for &b in t {
        json_str_byte(out, b);
    }
    out.push(b'"');
}

fn json_str_byte(out: &mut Vec<u8>, b: u8) {
    {
        match b {
            b'"' => out.extend_from_slice(b"\\\""),
            b'\\' => out.extend_from_slice(b"\\\\"),
            b'\n' => out.extend_from_slice(b"\\n"),
            b'\r' => out.extend_from_slice(b"\\r"),
            b'\t' => out.extend_from_slice(b"\\t"),
            0..=0x1f => out.extend_from_slice(format!("\\u{:04x}", b).as_bytes()),
            _ => out.push(b),
        }
    }
}

/// A cursor over JSON text.
struct Json<'a> {
    t: &'a [u8],
    i: usize,
}

impl Json<'_> {
    fn ws(&mut self) {
        while self.i < self.t.len() && self.t[self.i].is_ascii_whitespace() {
            self.i += 1;
        }
    }
}

impl Vm {
    pub(crate) fn json_encode<H: Host>(&mut self, host: &mut H, v: &Value, out: &mut Vec<u8>, depth: usize) -> Result<(), Trap> {
        if depth > 64 {
            return Err(Trap::Runtime("json_encode: nesting too deep".into()));
        }
        match v {
            Value::Null => out.extend_from_slice(b"null"),
            Value::Num(n) => out.extend_from_slice(if n.is_finite() { format_number(*n) } else { "null".into() }.as_bytes()),
            Value::Str(s) => json_str(out, s),
            Value::List(l) => {
                let list = host.lists().get(*l).cloned().ok_or_else(|| Trap::Runtime("bad list".into()))?;
                // `list(1 = "a", 2 = "b")` and `list("a" = 1, "b")` are built from (index, value) pairs: a
                // numeric key equal to its position is a plain element.
                let mut list = list;
                if let Some(av) = &list.assoc {
                    let positional: Vec<bool> = list.items.iter().enumerate().map(|(i, k)| matches!(k, Value::Num(n) if *n == (i + 1) as f32) && !av[i].is_null()).collect();
                    if positional.iter().any(|p| *p) {
                        let mut flat = DmList::default();
                        for (i, k) in list.items.iter().enumerate() {
                            if positional[i] {
                                flat.push(av[i].clone());
                            } else if av[i].is_null() {
                                flat.push(k.clone());
                            } else {
                                flat.push_assoc(k.clone(), av[i].clone());
                            }
                        }
                        if flat.assoc.as_ref().is_some_and(|a| a.iter().all(|v| v.is_null())) {
                            flat.assoc = None;
                        }
                        list = flat;
                    }
                }
                if let Some(av) = &list.assoc {
                    out.push(b'{');
                    for (i, k) in list.items.iter().enumerate() {
                        if i > 0 {
                            out.push(b',');
                        }
                        let key = self.to_text(host, k);
                        json_str(out, &key);
                        out.push(b':');
                        self.json_encode(host, &av[i], out, depth + 1)?;
                    }
                    out.push(b'}');
                } else {
                    out.push(b'[');
                    for (i, it) in list.items.iter().enumerate() {
                        if i > 0 {
                            out.push(b',');
                        }
                        self.json_encode(host, it, out, depth + 1)?;
                    }
                    out.push(b']');
                }
            }
            other => {
                let t = self.to_text(host, other);
                json_str(out, &t);
            }
        }
        Ok(())
    }

    pub(crate) fn json_decode<H: Host>(&mut self, host: &mut H, t: &[u8]) -> Result<Value, Trap> {
        let mut c = Json { t, i: 0 };
        let v = self.json_value(host, &mut c, 0)?;
        c.ws();
        if c.i != t.len() {
            return Err(Trap::Runtime("json_decode: trailing characters".into()));
        }
        Ok(v)
    }

    fn json_value<H: Host>(&mut self, host: &mut H, c: &mut Json, depth: usize) -> Result<Value, Trap> {
        let err = |m: &str| Trap::Runtime(format!("json_decode: {m}"));
        if depth > 64 {
            return Err(err("nesting too deep"));
        }
        c.ws();
        let Some(&b) = c.t.get(c.i) else { return Err(err("unexpected end")) };
        match b {
            b'{' => {
                c.i += 1;
                let mut l = DmList::default();
                c.ws();
                if c.t.get(c.i) == Some(&b'}') {
                    c.i += 1;
                } else {
                    loop {
                        c.ws();
                        let k = self.json_value(host, c, depth + 1)?;
                        c.ws();
                        if c.t.get(c.i) != Some(&b':') {
                            return Err(err("expected ':'"));
                        }
                        c.i += 1;
                        let v = self.json_value(host, c, depth + 1)?;
                        l.push_assoc(k, v);
                        c.ws();
                        match c.t.get(c.i) {
                            Some(b',') => c.i += 1,
                            Some(b'}') => {
                                c.i += 1;
                                break;
                            }
                            _ => return Err(err("expected ',' or '}'")),
                        }
                    }
                }
                Ok(Value::List(host.lists().alloc(l)))
            }
            b'[' => {
                c.i += 1;
                let mut items = Vec::new();
                c.ws();
                if c.t.get(c.i) == Some(&b']') {
                    c.i += 1;
                } else {
                    loop {
                        items.push(self.json_value(host, c, depth + 1)?);
                        c.ws();
                        match c.t.get(c.i) {
                            Some(b',') => c.i += 1,
                            Some(b']') => {
                                c.i += 1;
                                break;
                            }
                            _ => return Err(err("expected ',' or ']'")),
                        }
                    }
                }
                Ok(Value::List(host.lists().alloc_items(items)))
            }
            b'"' => {
                c.i += 1;
                let mut s = Vec::new();
                loop {
                    let Some(&b) = c.t.get(c.i) else { return Err(err("unterminated string")) };
                    c.i += 1;
                    match b {
                        b'"' => break,
                        b'\\' => {
                            let Some(&e) = c.t.get(c.i) else { return Err(err("bad escape")) };
                            c.i += 1;
                            match e {
                                b'n' => s.push(b'\n'),
                                b'r' => s.push(b'\r'),
                                b't' => s.push(b'\t'),
                                b'b' => s.push(8),
                                b'f' => s.push(12),
                                b'u' => {
                                    let h = c.t.get(c.i..c.i + 4).ok_or_else(|| err("bad \\u escape"))?;
                                    let code = u32::from_str_radix(&String::from_utf8_lossy(h), 16).map_err(|_| err("bad \\u escape"))?;
                                    c.i += 4;
                                    let ch = char::from_u32(code).unwrap_or('?');
                                    let mut buf = [0; 4];
                                    s.extend_from_slice(ch.encode_utf8(&mut buf).as_bytes());
                                }
                                other => s.push(other),
                            }
                        }
                        other => s.push(other),
                    }
                }
                Ok(Value::bytes(&s))
            }
            b't' if c.t[c.i..].starts_with(b"true") => {
                c.i += 4;
                Ok(Value::Num(1.0))
            }
            b'f' if c.t[c.i..].starts_with(b"false") => {
                c.i += 5;
                Ok(Value::Num(0.0))
            }
            b'n' if c.t[c.i..].starts_with(b"null") => {
                c.i += 4;
                Ok(Value::Null)
            }
            _ => {
                let start = c.i;
                while c.i < c.t.len() && matches!(c.t[c.i], b'-' | b'+' | b'.' | b'e' | b'E' | b'0'..=b'9') {
                    c.i += 1;
                }
                if start == c.i {
                    return Err(err("unexpected character"));
                }
                let n: f64 = String::from_utf8_lossy(&c.t[start..c.i]).parse().map_err(|_| err("bad number"))?;
                Ok(Value::Num(n as f32))
            }
        }
    }

    pub(crate) fn params2list<H: Host>(&mut self, host: &mut H, t: &[u8]) -> Value {
        let mut l = DmList::default();
        for part in t.split(|&b| b == b'&' || b == b';') {
            if part.is_empty() {
                continue;
            }
            match part.iter().position(|&b| b == b'=') {
                Some(p) => l.push_assoc(Value::bytes(&url_decode(&part[..p])), Value::bytes(&url_decode(&part[p + 1..]))),
                None => l.push_assoc(Value::bytes(&url_decode(part)), Value::bytes(b"")),
            }
        }
        Value::List(host.lists().alloc(l))
    }

    pub(crate) fn list2params<H: Host>(&mut self, host: &mut H, v: &Value) -> Vec<u8> {
        let Value::List(id) = v else { return Vec::new() };
        let Some(list) = host.lists().get(*id).cloned() else { return Vec::new() };
        let mut out = Vec::new();
        for (i, k) in list.items.iter().enumerate() {
            if i > 0 {
                out.push(b'&');
            }
            let key = self.to_text(host, k);
            out.extend_from_slice(&url_encode(&key, true));
            if let Some(av) = &list.assoc {
                if !av[i].is_null() {
                    out.push(b'=');
                    let val = self.to_text(host, &av[i]);
                    out.extend_from_slice(&url_encode(&val, true));
                }
            }
        }
        out
    }
}

/// `#rgb`, `#rrggbb` or `#rrggbbaa` to channels.
pub fn parse_color(t: &[u8]) -> Option<Vec<u8>> {
    let s = std::str::from_utf8(t).ok()?.strip_prefix('#')?;
    let d: Vec<u32> = s.chars().map(|c| c.to_digit(16)).collect::<Option<_>>()?;
    match d.len() {
        3 => Some(d.iter().map(|x| (x * 17) as u8).collect()),
        4 => Some(d.iter().map(|x| (x * 17) as u8).collect()),
        6 | 8 => Some(d.chunks(2).map(|p| (p[0] * 16 + p[1]) as u8).collect()),
        _ => None,
    }
}

/// Convert `(a, b, c)` in colour `space` (0 RGB, 1 HSV, 2 HSL) to 0..255 RGB.
pub fn to_rgb(space: i64, a: f32, b: f32, c: f32) -> [u8; 3] {
    let clamp = |x: f32| x.round().clamp(0.0, 255.0) as u8;
    match space {
        1 | 2 => {
            let h = a.rem_euclid(360.0) / 60.0;
            let (s, v) = (b / 100.0, c / 100.0);
            let (r, g, bl) = if space == 1 {
                let ch = v * s;
                let x = ch * (1.0 - (h % 2.0 - 1.0).abs());
                let m = v - ch;
                let (r, g, b) = hue_sector(h, ch, x);
                (r + m, g + m, b + m)
            } else {
                let l = v;
                let ch = (1.0 - (2.0 * l - 1.0).abs()) * s;
                let x = ch * (1.0 - (h % 2.0 - 1.0).abs());
                let m = l - ch / 2.0;
                let (r, g, b) = hue_sector(h, ch, x);
                (r + m, g + m, b + m)
            };
            [clamp(r * 255.0), clamp(g * 255.0), clamp(bl * 255.0)]
        }
        _ => [clamp(a), clamp(b), clamp(c)],
    }
}

fn hue_sector(h: f32, c: f32, x: f32) -> (f32, f32, f32) {
    match h as i32 {
        0 => (c, x, 0.0),
        1 => (x, c, 0.0),
        2 => (0.0, c, x),
        3 => (0.0, x, c),
        4 => (x, 0.0, c),
        _ => (c, 0.0, x),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn h(b: &[u8]) -> String {
        String::from_utf8(hex(b)).unwrap()
    }

    #[test]
    fn md5_known_vectors() {
        assert_eq!(h(&md5(b"")), "d41d8cd98f00b204e9800998ecf8427e");
        assert_eq!(h(&md5(b"abc")), "900150983cd24fb0d6963f7d28e17f72");
    }

    #[test]
    fn sha1_known_vectors() {
        assert_eq!(h(&sha1(b"abc")), "a9993e364706816aba3e25717850c26c9cd0d89d");
        assert_eq!(h(&sha1(b"")), "da39a3ee5e6b4b0d3255bfef95601890afd80709");
    }

    #[test]
    fn url_round_trip() {
        let e = url_encode(b"a b&c=d/\xe9", false);
        assert_eq!(e, b"a%20b%26c%3dd%2f%e9");
        assert_eq!(url_decode(&e), b"a b&c=d/\xe9");
        assert_eq!(url_decode(b"a+b"), b"a b");
    }

    #[test]
    fn colours() {
        assert_eq!(parse_color(b"#ff8000"), Some(vec![255, 128, 0]));
        assert_eq!(parse_color(b"#f80"), Some(vec![255, 136, 0]));
        assert_eq!(to_rgb(1, 0.0, 100.0, 100.0), [255, 0, 0]);
        assert_eq!(to_rgb(1, 120.0, 100.0, 100.0), [0, 255, 0]);
        assert_eq!(to_rgb(2, 240.0, 100.0, 50.0), [0, 0, 255]);
    }
}
