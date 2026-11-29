//! A file's line endings are not program content: the same program with LF and with CRLF line endings (git checks a file out
//! either way, `* text=auto`) has one declaration identity, so every worktree of one commit shares stored bases and answers.
use super::*;

struct Files(BTreeMap<std::path::PathBuf, String>);
impl SourceProvider for Files {
    fn read(&self, path: &Path) -> Result<String, String> {
        self.0.get(path).cloned().ok_or_else(|| format!("no {}", path.display()))
    }
}
fn identity(sources: &[(&str, String)], crlf: bool) -> (u128, u128) {
    let mut files = BTreeMap::new();
    let mut dme = String::new();
    for (name, text) in sources {
        dme.push_str(&format!("#include \"{name}\"\n"));
        let text = if crlf { text.replace("\r\n", "\n").replace('\n', "\r\n") } else { text.replace("\r\n", "\n") };
        files.insert(std::path::PathBuf::from(name), text);
    }
    files.insert(std::path::PathBuf::from("project.dme"), if crlf { dme.replace('\n', "\r\n") } else { dme });
    let frontend = crate::frontend::build(Path::new("project.dme"), &Files(files), &Default::default(), 1).expect("frontend");
    (frontend.snapshot.tree.declaration_identity(), frontend.snapshot.tree.identity())
}
const SAMPLE: &str = "#define LIMIT 3\n#define PAIR(a, b) list(a, b)\n/datum/alarm\n\tvar/name = \"alarm\"\n\tvar/list/sources = list(\n\t\t\"a\" = 1,\n\t\t\"b\" = LIMIT,\n\t)\n\tvar/static/list/pairs = PAIR(1, \\\n\t\t2)\n\tvar/text = {\"line one\nline two\"}\n\n/datum/alarm/proc/raise(level = LIMIT, list/extra)\n\tset name = \"Raise\"\n\tif(level > LIMIT)\n\t\treturn 0\n\treturn level\n\n/datum/alarm/verb/check()\n\treturn\n";

#[test]
fn line_endings_do_not_change_the_declaration_identity() {
    let sources = [("alarm.dm", SAMPLE.to_owned())];
    assert_eq!(identity(&sources, false), identity(&sources, true));
}

#[test]
#[ignore = "diagnostic: which construct carries the line ending"]
fn constructs_line_endings() {
    for (label, text) in [
        ("define", "#define LIMIT 3\n/datum/a\n\tvar/x = LIMIT\n"),
        ("plain", "/datum/a\n\tvar/name = \"alarm\"\n/datum/a/proc/f()\n\treturn 1\n"),
        ("multiline_list", "/datum/a\n\tvar/list/s = list(\n\t\t\"a\" = 1,\n\t\t\"b\" = 2,\n\t)\n"),
        ("continuation", "#define PAIR(a, b) list(a, b)\n/datum/a\n\tvar/static/list/p = PAIR(1, \\\n\t\t2)\n"),
        ("braced_string", "/datum/a\n\tvar/t = {\"one\ntwo\"}\n"),
        ("proc_args", "/datum/a/proc/raise(level = 3, list/extra)\n\tset name = \"Raise\"\n\treturn level\n"),
        ("verb", "/datum/a/verb/check()\n\treturn\n"),
    ] {
        let sources = [("a.dm", text.to_owned())];
        let same = identity(&sources, false) == identity(&sources, true);
        eprintln!("{} {label}", if same { "same" } else { "DIFFERS" });
    }
}

#[test]
#[ignore = "diagnostic over real files: DQ_EOL_FILES=path;path"]
fn real_files_line_endings() {
    let Some(list) = std::env::var_os("DQ_EOL_FILES") else { return };
    let list = list.to_string_lossy().into_owned();
    for path in list.split(';').filter(|p| !p.is_empty()) {
        let text = std::fs::read_to_string(path).expect("read");
        let sources = [("file.dm", text)];
        let (lf, crlf) = (identity(&sources, false), identity(&sources, true));
        eprintln!("{} {path}", if lf == crlf { "same" } else { "DIFFERS" });
    }
}
