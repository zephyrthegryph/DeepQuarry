//! `gen_dme.glob_re`: `*` is one path segment's characters, `**` any depth (also none), `?` one character; a pattern naming a
//! directory matches its files. Case-insensitive, anchored.

use regex::Regex;
use std::collections::HashMap;
use std::sync::Mutex;

pub fn glob_source(pattern: &str) -> String {
    let mut out = String::new();
    let chars: Vec<char> = pattern.chars().collect();
    let mut i = 0;
    while i < chars.len() {
        let rest: String = chars[i..].iter().take(3).collect();
        if rest.starts_with("**/") {
            out.push_str("(?:.*/)?");
            i += 3;
            continue;
        }
        if rest.starts_with("**") {
            out.push_str(".*");
            i += 2;
            continue;
        }
        match chars[i] {
            '*' => out.push_str("[^/]*"),
            '?' => out.push_str("[^/]"),
            c => out.push_str(&regex::escape(&c.to_string())),
        }
        i += 1;
    }
    format!("(?i)^{out}(?:/.*)?$")
}

/// A compiled pattern. A pattern with no wildcard (most `before` rules name files) is matched without a regex: the path equals
/// it or lies under it, ignoring ASCII case (a non-ASCII literal takes the regex, whose case folding is Unicode).
#[derive(Clone)]
pub enum Glob {
    Literal(String),
    Re(Regex),
}

impl Glob {
    pub fn is_match(&self, path: &str) -> bool {
        match self {
            // A non-ASCII path takes the regex: Unicode case folding can equate it with an ASCII literal (K and the Kelvin sign).
            Glob::Literal(lit) if !path.is_ascii() => Regex::new(&glob_source(lit)).is_ok_and(|re| re.is_match(path)),
            Glob::Literal(lit) => {
                path.len() >= lit.len()
                    && path.as_bytes()[..lit.len()].eq_ignore_ascii_case(lit.as_bytes())
                    && (path.len() == lit.len() || path.as_bytes()[lit.len()] == b'/')
            }
            Glob::Re(re) => re.is_match(path),
        }
    }
}

static CACHE: Mutex<Option<HashMap<String, Glob>>> = Mutex::new(None);

/// The compiled pattern (memoised, as `functools.lru_cache` does for the Python one).
pub fn glob_re(pattern: &str) -> Glob {
    let mut guard = CACHE.lock().unwrap();
    let map = guard.get_or_insert_with(HashMap::new);
    if let Some(g) = map.get(pattern) {
        return g.clone();
    }
    let literal = pattern.is_ascii() && !pattern.contains(['*', '?']) && !pattern.is_empty() && !pattern.ends_with('/');
    let g = if literal { Glob::Literal(pattern.to_string()) } else { Glob::Re(Regex::new(&glob_source(pattern)).expect("glob pattern compiles")) };
    map.insert(pattern.to_string(), g.clone());
    g
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn literal_and_regex_agree() {
        for (pat, path) in [("code/a.dm", "code/a.dm"), ("code/a.dm", "CODE/A.DM"), ("code/a", "code/a/b.dm"), ("code/a", "code/ab"), ("code/a.dm", "code/a.dmx"), ("code/a/", "code/a/x"), ("code/a", "code/a/")] {
            let re = Regex::new(&glob_source(pat)).unwrap();
            assert_eq!(glob_re(pat).is_match(path), re.is_match(path), "{pat} {path}");
        }
    }

    #[test]
    fn globs() {
        assert!(glob_re("code/__defines/**").is_match("code/__defines/a/b.dm"));
        assert!(glob_re("code/**/x.dm").is_match("code/x.dm"));
        assert!(glob_re("code/*.dm").is_match("CODE/a.dm"));
        assert!(!glob_re("code/*.dm").is_match("code/a/b.dm"));
        assert!(glob_re("code/a").is_match("code/a/b.dm"));
        assert!(!glob_re("code/a").is_match("code/ab.dm"));
        assert!(glob_re("code/a?.dm").is_match("code/ab.dm"));
    }
}
