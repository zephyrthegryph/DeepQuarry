//! BYOND's `/regex`: pattern translation, matching and the object's state.
//!
//! BYOND runs its own regular-expression engine (not PCRE). What was measured on DreamDaemon 516.1687
//! (`rx_*` snippets of `runtime/conformance/snippets/regex2.dm`):
//! * flags `g` (global), `i`, `m` mean what they say; every other flag letter is accepted and ignored;
//! * lookahead, lookbehind, back references, lazy and non-capturing groups work; `(?i)`, `(?>`, named
//!   groups, possessive quantifiers and POSIX classes do not (the first two read as "? + * or { follows nothing",
//!   a possessive as "nested *?+", `[[:alpha:]]` is an ordinary class);
//! * `{,n}` is literal text; `\d`, `\w`, `\s` are ASCII-only; `.` and case folding are UTF-8 aware; positions
//!   are 1-based byte offsets;
//! * `Find(text, start, end)` searches `[start, end)` (end 0 = to the end, a negative start counts from the end);
//!   a global regex continues from `next` and ignores `start` once a search has armed it;
//! * `Replace` templates know `$0`, `$&`, `$1`..`$9` (one digit), `$$`; a backslash is literal.
//!
//! The matching itself is `fancy-regex` over bytes; [`translate`] rewrites the pattern to its dialect and
//! rejects what BYOND rejects. Positions that depend on engine internals (error texts of malformed
//! patterns beyond the ones above) are listed in `runtime/conformance/known_differences.md`.

use fancy_regex::{Regex, RegexBuilder};

/// A compiled `/regex`.
pub(crate) struct Compiled {
    re: Regex,
    pub global: bool,
}

/// One match: byte offsets of the whole match and of every group (`None` = did not take part).
pub(crate) struct Found {
    pub start: usize,
    pub end: usize,
    pub groups: Vec<Option<(usize, usize)>>,
}

const ASCII_WORD: &str = "A-Za-z0-9_";
const ASCII_SPACE: &str = " \\t\\n\\r\\x0b\\x0c";

/// Whether `p[i..]` starts with four hex digits.
fn hex4(p: &[char], i: usize) -> bool {
    p.get(i..i + 4).is_some_and(|d| d.iter().all(char::is_ascii_hexdigit))
}

/// Translate a BYOND pattern into `fancy-regex` syntax, or fail with BYOND's message.
pub(crate) fn translate(pattern: &[u8]) -> Result<String, String> {
    let p: Vec<char> = String::from_utf8_lossy(pattern).chars().collect();
    let mut out = String::new();
    let mut i = 0;
    // Whether the previous token can take a quantifier (to spot a doubled one).
    let mut quantified = false;
    let (mut depth, mut groups, mut max_backref) = (0usize, 0usize, 0usize);
    while i < p.len() {
        let c = p[i];
        match c {
            '\\' => {
                let Some(&n) = p.get(i + 1) else { return Err("Regex fail: trailing \\".into()) };
                i += 2;
                quantified = true;
                if let Some(d) = n.to_digit(10).filter(|d| *d > 0) {
                    max_backref = max_backref.max(d as usize);
                }
                match n {
                    'd' => out.push_str("[0-9]"),
                    'D' => out.push_str("[^0-9]"),
                    'w' => out.push_str(&format!("[{ASCII_WORD}]")),
                    'W' => out.push_str(&format!("[^{ASCII_WORD}]")),
                    's' => out.push_str(&format!("[{ASCII_SPACE}]")),
                    'S' => out.push_str(&format!("[^{ASCII_SPACE}]")),
                    // BYOND's letter class: ASCII letters only (an accented letter is not one); host corpus
                    // `regex_letter_classes`.
                    'l' => out.push_str("[A-Za-z]"),
                    'L' => out.push_str("[^A-Za-z]"),
                    // `\uXXXX` is a code point; `\u` without four hex digits and `\U` are not escapes in BYOND's syntax
                    // (`regex_upper_escapes`; the tgui list input's `[^\u0020-\u8000]`).
                    'u' if hex4(&p, i) => {
                        out.push_str("\\u");
                    }
                    'u' | 'U' => return Err(format!("Regex fail: bad escape {n}")),
                    _ => {
                        out.push('\\');
                        out.push(n);
                    }
                }
                continue;
            }
            '[' => {
                // A class: `[` inside it is literal, so `[[:alpha:]]` is the class `[:alph` followed by `]+`.
                out.push('[');
                i += 1;
                if p.get(i) == Some(&'^') {
                    out.push('^');
                    i += 1;
                }
                if p.get(i) == Some(&']') {
                    out.push_str("\\]");
                    i += 1;
                }
                let mut prev: Option<char> = None;
                loop {
                    let Some(&k) = p.get(i) else { return Err("Regex fail: unmatched []".into()) };
                    i += 1;
                    if k == '-' && prev.is_some() && p.get(i).is_some_and(|c| *c != ']') && p[i] != '\\' {
                        if prev.unwrap() > p[i] {
                            return Err("Regex fail: invalid [] range".into());
                        }
                        prev = None;
                    } else {
                        prev = if k == '\\' || k == '[' { None } else { Some(k) };
                    }
                    match k {
                        ']' => {
                            out.push(']');
                            break;
                        }
                        '[' => out.push_str("\\["),
                        '\\' => {
                            let Some(&n) = p.get(i) else { return Err("Regex fail: trailing \\".into()) };
                            i += 1;
                            match n {
                                'd' => out.push_str("0-9"),
                                'w' => out.push_str(ASCII_WORD),
                                's' => out.push_str(ASCII_SPACE),
                                'l' => out.push_str("A-Za-z"),
                                'L' => out.push_str("[^A-Za-z]"),
                                // DreamDaemon's message names the character after the escape too (`bad escape u]`).
                                'u' if hex4(&p, i) => out.push_str("\\u"),
                                'u' | 'U' => {
                                    let after: String = p.get(i).map(|c| c.to_string()).unwrap_or_default();
                                    return Err(format!("Regex fail: bad escape {n}{after}"));
                                }
                                _ => {
                                    out.push('\\');
                                    out.push(n);
                                }
                            }
                        }
                        _ => out.push(k),
                    }
                }
                quantified = true;
                continue;
            }
            '(' => {
                if p.get(i + 1) == Some(&'?') {
                    let rest: String = p[i + 2..].iter().take(2).collect();
                    let ok = rest.starts_with(':') || rest.starts_with('=') || rest.starts_with('!') || rest == "<=" || rest == "<!";
                    if !ok {
                        return Err("Regex fail: ? + * or { follows nothing".into());
                    }
                    // Copy the group prefix whole so its `?` is not read as a quantifier.
                    let len = if rest.starts_with('<') { 4 } else { 3 };
                    out.extend(&p[i..i + len]);
                    i += len;
                    depth += 1;
                    quantified = false;
                    continue;
                }
                depth += 1;
                groups += 1;
                out.push('(');
                i += 1;
                quantified = false;
                continue;
            }
            '*' | '+' | '?' => {
                if !quantified {
                    return Err("Regex fail: ? + * or { follows nothing".into());
                }
                out.push(c);
                i += 1;
                if p.get(i) == Some(&'?') {
                    out.push('?');
                    i += 1;
                }
                if matches!(p.get(i), Some('*' | '+' | '?' | '{')) {
                    return Err("Regex fail: nested *?+".into());
                }
                quantified = false;
                continue;
            }
            '{' => {
                match p.get(i + 1) {
                    Some(d) if d.is_ascii_digit() => {
                        let mut j = i + 1;
                        while p.get(j).is_some_and(|c| c.is_ascii_digit()) {
                            j += 1;
                        }
                        if p.get(j) == Some(&',') {
                            j += 1;
                            while p.get(j).is_some_and(|c| c.is_ascii_digit()) {
                                j += 1;
                            }
                        }
                        if p.get(j) != Some(&'}') {
                            return Err("Regex fail: expected comma or closing brace".into());
                        }
                        let body: String = p[i + 1..j].iter().collect();
                        if let Some((lo, hi)) = body.split_once(',') {
                            if let (Ok(lo), Ok(hi)) = (lo.parse::<u64>(), hi.parse::<u64>()) {
                                if lo > hi {
                                    return Err("Regex fail: invalid repeat {n,m}".into());
                                }
                            }
                        }
                        out.extend(&p[i..=j]);
                        i = j + 1;
                        if p.get(i) == Some(&'?') {
                            out.push('?');
                            i += 1;
                        }
                        if matches!(p.get(i), Some('*' | '+' | '?' | '{')) {
                            return Err("Regex fail: nested *?+".into());
                        }
                    }
                    Some(',') => {
                        out.push_str("\\{");
                        i += 1;
                    }
                    _ => return Err("Regex fail: expected comma or closing brace".into()),
                }
                quantified = false;
                continue;
            }
            ')' => {
                if depth == 0 {
                    return Err("Regex fail: unmatched ()".into());
                }
                depth -= 1;
                out.push(')');
            }
            '}' => out.push_str("\\}"),
            '|' => {
                out.push('|');
                i += 1;
                quantified = false;
                continue;
            }
            _ => out.push(c),
        }
        i += 1;
        quantified = true;
    }
    if depth > 0 {
        return Err("Regex fail: unterminated ()".into());
    }
    if max_backref > groups {
        return Err("Regex fail: illegal backreference".into());
    }
    Ok(out)
}

impl Compiled {
    /// Compile `pattern` with BYOND flag letters.
    pub(crate) fn new(pattern: &[u8], flags: &[u8]) -> Result<Compiled, String> {
        let text = translate(pattern)?;
        let re = RegexBuilder::new(&text)
            .case_insensitive(flags.contains(&b'i'))
            .multi_line(flags.contains(&b'm'))
            .build()
            .map_err(|e| format!("Regex fail: {e}"))?;
        Ok(Compiled { re, global: flags.contains(&b'g') })
    }

    /// The first match in `hay` starting at or after byte `pos`.
    pub(crate) fn find_at(&self, hay: &[u8], mut pos: usize) -> Option<Found> {
        while pos < hay.len() && (hay[pos] & 0xc0) == 0x80 {
            pos += 1;
        }
        if pos > hay.len() {
            return None;
        }
        let caps = self.re.captures_from_pos(hay, pos).ok()??;
        let whole = caps.get(0)?;
        let groups = (1..caps.len()).map(|i| caps.get(i).map(|m| (m.start(), m.end()))).collect();
        Some(Found { start: whole.start(), end: whole.end(), groups })
    }

    /// Every match from `pos`: an empty match advances one character, and one may follow a non-empty match.
    pub(crate) fn find_all(&self, hay: &[u8], from: usize, only_first: bool) -> Vec<Found> {
        let mut out = Vec::new();
        let mut pos = from;
        while pos <= hay.len() {
            let Some(m) = self.find_at(hay, pos) else { break };
            pos = if m.end == m.start { m.end + 1 } else { m.end };
            out.push(m);
            if only_first {
                break;
            }
        }
        out
    }
}

/// Expand a replacement template (`$0`/`$&` the match, `$1`..`$9` groups, `$$` a dollar sign).
pub(crate) fn expand(template: &[u8], hay: &[u8], m: &Found) -> Vec<u8> {
    let mut out = Vec::with_capacity(template.len());
    let mut i = 0;
    while i < template.len() {
        let c = template[i];
        if c == b'$' {
            match template.get(i + 1) {
                Some(b'$') => {
                    out.push(b'$');
                    i += 2;
                    continue;
                }
                Some(b'&') | Some(b'0') => {
                    out.extend_from_slice(&hay[m.start..m.end]);
                    i += 2;
                    continue;
                }
                Some(d @ b'1'..=b'9') => {
                    if let Some(Some((s, e))) = m.groups.get((d - b'1') as usize) {
                        out.extend_from_slice(&hay[*s..*e]);
                    }
                    i += 2;
                    continue;
                }
                // A dollar sign before any other character is dropped; a final one stays.
                Some(_) => {
                    i += 1;
                    continue;
                }
                None => {}
            }
        }
        out.push(c);
        i += 1;
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn find(p: &str, f: &str, t: &str) -> Option<(usize, usize)> {
        Compiled::new(p.as_bytes(), f.as_bytes()).unwrap().find_at(t.as_bytes(), 0).map(|m| (m.start, m.end))
    }

    #[test]
    fn dialect() {
        assert_eq!(find("a(b+)c", "", "xabbbcx"), Some((1, 6)));
        assert_eq!(find("ABC", "i", "xabc"), Some((1, 4)));
        assert_eq!(find("\\w", "", "é"), None);
        assert_eq!(find("^.$", "", "é"), Some((0, 2)));
        assert_eq!(find("a{,2}", "", "a{,2}"), Some((0, 5)));
        assert_eq!(find("[[:alpha:]]+", "", "12abc34"), None);
        assert_eq!(find("a(?=b)", "", "ab"), Some((0, 1)));
        assert_eq!(find("(a)\\1", "", "xaa"), Some((1, 3)));
    }

    #[test]
    fn rejected_like_byond() {
        assert_eq!(translate(b"(?i)abc").unwrap_err(), "Regex fail: ? + * or { follows nothing");
        assert_eq!(translate(b"a++b").unwrap_err(), "Regex fail: nested *?+");
        assert_eq!(translate(b"a{").unwrap_err(), "Regex fail: expected comma or closing brace");
    }

    #[test]
    fn empty_matches_advance() {
        let c = Compiled::new(b"b*", b"g").unwrap();
        let all = c.find_all(b"abbc", 0, false);
        assert_eq!(all.iter().map(|m| (m.start, m.end)).collect::<Vec<_>>(), vec![(0, 0), (1, 3), (3, 3), (4, 4)]);
    }

    #[test]
    fn templates() {
        let c = Compiled::new(b"(a)(b)", b"").unwrap();
        let m = c.find_at(b"ab", 0).unwrap();
        assert_eq!(expand(b"$2$1|$0|$&|$$|$3|\\1", b"ab", &m), b"ba|ab|ab|$||\\1");
    }
    #[test]
    fn dmm_reader_pattern() {
        // code/content/maps/reader.dm dmm_regex, on the head of maps/templates/unit_tests.dmm.
        let pat = br#""([a-zA-Z]+)" = (?:\(\n|\()((?:.|\n)*?)\)\n(?!\t)|\((\d+),(\d+),(\d+)\) = \{"([a-zA-Z\n]*)"\}"#;
        let text = b"//MAP HEADER\n\"a\" = (\n/turf/simulated/wall,\n/area/unit_test)\n\"b\" = (\n/turf/simulated/floor,\n/area/unit_test)\n\n(1,1,1) = {\"\na\nb\n\"}\n";
        let c = Compiled::new(pat, b"g").expect("compiles");
        let all = c.find_all(text, 0, false);
        eprintln!("translated: {:?}", translate(pat));
        assert_eq!(all.len(), 3, "two models and one coordinate block: {:?}", all.iter().map(|m| (m.start, m.end)).collect::<Vec<_>>());
    }
}
