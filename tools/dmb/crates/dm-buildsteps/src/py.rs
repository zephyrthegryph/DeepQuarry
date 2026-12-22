//! What the Python generators do with text and paths, reproduced exactly where it decides an output byte: `str.strip()` and
//! `str.split()` whitespace, `str.splitlines()`, text-mode reads (UTF-8 with `errors="replace"` and universal newlines), `os.walk`
//! order with the stat that comes with the listing, `os.path.normpath` / `relpath` on the relative forward-slash paths the
//! generators use, and the path order of `gen_dme.path_key`.

use std::cmp::Ordering;
use std::path::{Path, PathBuf};

/// `str.isspace()`: the characters Python's `strip()` and `split()` treat as whitespace.
pub fn is_space(c: char) -> bool {
    matches!(
        c,
        '\t' | '\n' | '\x0b' | '\x0c' | '\r' | '\x1c'..='\x1f' | ' ' | '\u{85}' | '\u{a0}' | '\u{1680}' | '\u{2000}'..='\u{200a}'
            | '\u{2028}' | '\u{2029}' | '\u{202f}' | '\u{205f}' | '\u{3000}'
    )
}

/// `s.strip()`.
pub fn strip(s: &str) -> &str {
    s.trim_matches(is_space)
}

/// `s.split()` (no separator: runs of whitespace, no empty words).
pub fn split_ws(s: &str) -> Vec<&str> {
    s.split(is_space).filter(|w| !w.is_empty()).collect()
}

/// `s.splitlines()`: every line boundary Python knows, the boundary itself dropped.
pub fn splitlines(s: &str) -> Vec<&str> {
    let mut out = Vec::new();
    let mut start = 0;
    let mut chars = s.char_indices().peekable();
    while let Some((i, c)) = chars.next() {
        let boundary = matches!(c, '\n' | '\r' | '\x0b' | '\x0c' | '\x1c' | '\x1d' | '\x1e' | '\u{85}' | '\u{2028}' | '\u{2029}');
        if !boundary {
            continue;
        }
        out.push(&s[start..i]);
        let mut end = i + c.len_utf8();
        if c == '\r' {
            if let Some(&(j, '\n')) = chars.peek() {
                chars.next();
                end = j + 1;
            }
        }
        start = end;
    }
    if start < s.len() {
        out.push(&s[start..]);
    }
    out
}

/// Bytes decoded as `open(path, encoding="utf-8", errors="replace", newline="")` does (no newline translation).
pub fn decode(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

/// Universal newlines, as a text-mode read without `newline=""` gives: `\r\n` and a lone `\r` become `\n`.
pub fn universal(text: String) -> String {
    if !text.contains('\r') {
        return text;
    }
    text.replace("\r\n", "\n").replace('\r', "\n")
}

/// `open(path, encoding="utf-8", errors="replace").read()`.
pub fn read_text(path: &Path) -> std::io::Result<String> {
    Ok(universal(decode(&std::fs::read(path)?)))
}

/// `open(path, encoding="utf-8", errors="replace", newline="").read()`.
pub fn read_raw(path: &Path) -> std::io::Result<String> {
    Ok(decode(&std::fs::read(path)?))
}

/// One file of a walk: the path relative to the root (with `/`), size and mtime in nanoseconds (Python's `st_mtime_ns`).
#[derive(Clone, Debug)]
pub struct Entry {
    pub rel: String,
    pub size: u64,
    pub mtime_ns: i64,
}

pub fn mtime_ns(meta: &std::fs::Metadata) -> i64 {
    match meta.modified() {
        Ok(t) => match t.duration_since(std::time::UNIX_EPOCH) {
            Ok(d) => d.as_nanos() as i64,
            Err(e) => -(e.duration().as_nanos() as i64),
        },
        Err(_) => 0,
    }
}

/// A walk of one directory tree in `dm_filecache.walk` order: a directory's entries sorted by name, its files (by `suffix`) in
/// place, each subdirectory walked where it sorts. `keep_dir` decides whether to descend (Python descends into all), and
/// `seen` receives every file name the walk lists that `on_other` wants (the `.gitignore` files of the tree).
pub struct Walk<'a> {
    pub suffix: &'a str,
    /// Leave out names starting with `.` (Juke's fast glob does; Python's walk does not).
    pub skip_dot: bool,
}

impl Walk<'_> {
    pub fn run(&self, root: &Path, top_rel: &str, out: &mut Vec<Entry>, others: &mut Vec<String>) {
        let dir = if top_rel.is_empty() { root.to_path_buf() } else { root.join(top_rel) };
        self.rec(&dir, top_rel, out, others);
    }

    fn rec(&self, dir: &Path, rel: &str, out: &mut Vec<Entry>, others: &mut Vec<String>) {
        let (files, gitignores, dirs) = self.list(dir, rel);
        out.extend(files);
        others.extend(gitignores);
        // os.walk order: this directory's files, then each subdirectory depth first. Subtrees are listed in parallel and joined
        // in that order.
        use rayon::prelude::*;
        let subs: Vec<(Vec<Entry>, Vec<String>)> = dirs
            .par_iter()
            .map(|(child, path)| {
                let mut o = Vec::new();
                let mut g = Vec::new();
                self.rec(path, child, &mut o, &mut g);
                (o, g)
            })
            .collect();
        for (o, g) in subs {
            out.extend(o);
            others.extend(g);
        }
    }

    #[allow(clippy::type_complexity)]
    fn list(&self, dir: &Path, rel: &str) -> (Vec<Entry>, Vec<String>, Vec<(String, PathBuf)>) {
        let mut files = Vec::new();
        let mut gitignores = Vec::new();
        let mut dirs: Vec<(String, PathBuf)> = Vec::new();
        let Ok(read) = std::fs::read_dir(dir) else { return (files, gitignores, dirs) };
        let mut entries: Vec<(String, std::fs::DirEntry)> =
            read.filter_map(Result::ok).map(|e| (e.file_name().to_string_lossy().into_owned(), e)).collect();
        entries.sort_by(|a, b| a.0.cmp(&b.0));
        for (name, entry) in entries {
            if self.skip_dot && name.starts_with('.') {
                continue;
            }
            let Ok(kind) = entry.file_type() else { continue };
            let child = if rel.is_empty() { name.clone() } else { format!("{rel}/{name}") };
            if kind.is_dir() {
                dirs.push((child, entry.path()));
            } else if name.ends_with(self.suffix) {
                let Ok(meta) = entry.metadata() else { continue };
                files.push(Entry { rel: child, size: meta.len(), mtime_ns: mtime_ns(&meta) });
            } else if name == ".gitignore" {
                gitignores.push(child);
            }
        }
        (files, gitignores, dirs)
    }
}

/// `os.path.normpath(os.path.join(dirname, raw.replace("\\", "/"))).replace("\\", "/")` for the relative paths of the generators
/// (Windows `ntpath`: an absolute or drive-qualified `raw` replaces the directory).
pub fn join_norm(dirname: &str, raw: &str) -> String {
    let raw = raw.replace('\\', "/");
    let rooted = raw.starts_with('/') || raw.as_bytes().get(1) == Some(&b':');
    let joined = if rooted || dirname.is_empty() { raw } else { format!("{dirname}/{raw}") };
    normpath(&joined)
}

/// `ntpath.normpath(p).replace("\\", "/")` with `p` using `/`.
pub fn normpath(p: &str) -> String {
    let (prefix, rest) = if p.as_bytes().get(1) == Some(&b':') { p.split_at(2) } else { ("", p) };
    let absolute = rest.starts_with('/');
    let mut parts: Vec<&str> = Vec::new();
    for seg in rest.split('/') {
        match seg {
            "" | "." => {}
            ".." => {
                if parts.last().is_some_and(|last| *last != "..") {
                    parts.pop();
                } else if !absolute {
                    parts.push("..");
                }
            }
            s => parts.push(s),
        }
    }
    let body = parts.join("/");
    let head = format!("{prefix}{}", if absolute { "/" } else { "" });
    if body.is_empty() && head.is_empty() {
        ".".into()
    } else {
        format!("{head}{body}")
    }
}

/// `os.path.dirname` of a `/` path.
pub fn dirname(p: &str) -> &str {
    p.rfind('/').map_or("", |i| &p[..i])
}

/// `ntpath.relpath(path, start)` for two relative `/` paths of one tree, joined with `/` (comparison is case-insensitive).
pub fn relpath(path: &str, start: &str) -> String {
    let a: Vec<&str> = path.split('/').filter(|s| !s.is_empty() && *s != ".").collect();
    let b: Vec<&str> = start.split('/').filter(|s| !s.is_empty() && *s != ".").collect();
    let mut common = 0;
    while common < a.len() && common < b.len() && a[common].to_lowercase() == b[common].to_lowercase() {
        common += 1;
    }
    let mut out: Vec<&str> = vec![".."; b.len() - common];
    out.extend_from_slice(&a[common..]);
    if out.is_empty() {
        ".".into()
    } else {
        out.join("/")
    }
}

/// `gen_dme.path_key`: by segment, case-insensitive, a directory's files before its subdirectories. Encoded as one byte string
/// whose byte order is the tuple order: per segment a kind byte (1 file, 2 directory), the lowercased segment, and a 0 terminator
/// (so a segment that is a prefix of another sorts first, as the shorter string does).
pub fn path_key(p: &str) -> Vec<u8> {
    let lower = p.to_lowercase();
    let mut key = Vec::with_capacity(lower.len() + 8);
    let mut parts = lower.split('/').peekable();
    while let Some(seg) = parts.next() {
        key.push(if parts.peek().is_some() { 2 } else { 1 });
        key.extend_from_slice(seg.as_bytes());
        key.push(0);
    }
    key
}

pub fn path_order(a: &str, b: &str) -> Ordering {
    path_key(a).cmp(&path_key(b))
}

/// `sorted(paths, key=path_key)` (stable).
pub fn sort_paths(paths: &mut Vec<String>) {
    let mut keyed: Vec<(Vec<u8>, String)> = paths.drain(..).map(|p| (path_key(&p), p)).collect();
    keyed.sort_by(|a, b| a.0.cmp(&b.0));
    paths.extend(keyed.into_iter().map(|(_, p)| p));
}

/// Replace the file only when its bytes differ (callers decide the text; this keeps unchanged files' mtimes).
pub fn write_if_changed(path: &Path, text: &str) -> std::io::Result<bool> {
    if std::fs::read(path).is_ok_and(|have| have == text.as_bytes()) {
        return Ok(false);
    }
    // A compiler can still map the previous manifest. Truncating that file
    // fails on Windows (ERROR_USER_MAPPED_FILE) and exposes partial reads.
    crate::icons::write_atomic(path, text.as_bytes())?;
    Ok(true)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn publish_manifest_without_truncating_live_readers() {
        use std::io::Read;
        let dir = crate::test_scratch::dir("manifest-replacement");
        let path = dir.join("nested/test.dme");
        assert!(write_if_changed(&path, "first").unwrap());
        let mut reader = std::fs::File::open(&path).unwrap();
        assert!(write_if_changed(&path, "second").unwrap());
        assert!(!write_if_changed(&path, "second").unwrap());
        let mut old = String::new();
        reader.read_to_string(&mut old).unwrap();
        assert_eq!(old, "first");
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "second");
    }

    #[test]
    fn normpath_like_ntpath() {
        assert_eq!(join_norm("code/a", "../b/c.dm"), "code/b/c.dm");
        assert_eq!(join_norm("code", "..\\..\\x.dm"), "../x.dm");
        assert_eq!(join_norm("code/a", "./x//y.dm"), "code/a/x/y.dm");
        assert_eq!(join_norm("code/a", "/abs.dm"), "/abs.dm");
        assert_eq!(normpath("a/.."), ".");
    }

    #[test]
    fn relpath_like_ntpath() {
        assert_eq!(relpath("code/tests/benchmarks/_b.dm", "code/tests/unit_tests"), "../benchmarks/_b.dm");
        assert_eq!(relpath("code/tests/unit_tests/a.dm", "code/tests/unit_tests"), "a.dm");
        assert_eq!(relpath("code/Tests/x.dm", "code/tests"), "x.dm");
    }

    #[test]
    fn path_order_files_before_directories() {
        let mut v: Vec<String> = ["code/game/sub/x.dm", "code/game/z.dm", "code/game/A.dm"].iter().map(|s| s.to_string()).collect();
        sort_paths(&mut v);
        assert_eq!(v, ["code/game/A.dm", "code/game/z.dm", "code/game/sub/x.dm"]);
    }

    #[test]
    fn python_whitespace_and_lines() {
        assert_eq!(strip("\x1c a \u{a0}"), "a");
        assert_eq!(split_ws(" a\t b "), ["a", "b"]);
        assert_eq!(splitlines("a\r\nb\rc\n\nd"), ["a", "b", "c", "", "d"]);
        assert_eq!(splitlines("a\n"), ["a"]);
        assert_eq!(universal("a\r\nb\rc".into()), "a\nb\nc");
    }
}
