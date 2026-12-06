//! `rustydream test-diff <dreamdaemon.json> <runtime.json>`: compare two `unit_tests.json` files
//! (the game's per-test rows: `status`, `message`, `name`, `duration_ds`, `runtimes`, `runtime_errors`,
//! `ticks`) test for test. A `data/test-runs/<id>.json` record (rows under `tests`) is accepted too.
//!
//! Compared per test: `status`, `message`, `runtimes`, `runtime_errors` and (unless `ignore_duration`)
//! `duration_ds`. `ticks` are scheduler timings and are never compared.

use std::collections::BTreeMap;
use std::fmt::Write;

use serde_json::Value;

/// One side's tests by name.
pub type Rows = BTreeMap<String, Value>;

/// Rows of a results document: an object of rows keyed by name, an array of rows with a `name`, or a
/// test-run record whose rows are under `tests`.
pub fn rows(doc: &Value) -> Result<Rows, String> {
    let doc = match doc.get("tests") {
        Some(t) if doc.get("counts").is_some() || t.is_object() && doc.get("kind").is_some() => t,
        _ => doc,
    };
    let mut out = Rows::new();
    match doc {
        Value::Object(m) => {
            for (k, v) in m {
                if !v.is_object() {
                    return Err(format!("row {k:?} is not an object"));
                }
                let name = v.get("name").and_then(Value::as_str).unwrap_or(k);
                out.insert(name.to_string(), v.clone());
            }
        }
        Value::Array(a) => {
            for v in a {
                let name = v.get("name").and_then(Value::as_str).ok_or("array row without a name")?;
                out.insert(name.to_string(), v.clone());
            }
        }
        _ => return Err("expected an object or array of test rows".into()),
    }
    Ok(out)
}

#[derive(Debug, Default, PartialEq)]
pub struct Report {
    pub both_pass: usize,
    pub both_skip: usize,
    pub both_fail_same: usize,
    pub both_fail_other_message: Vec<String>,
    pub status_differs: Vec<String>,
    pub other_fields_differ: Vec<String>,
    pub only_left: Vec<String>,
    pub only_right: Vec<String>,
    /// Human-readable detail for every difference, in test order.
    pub detail: String,
}

impl Report {
    pub fn differences(&self) -> usize {
        self.both_fail_other_message.len() + self.status_differs.len() + self.other_fields_differ.len() + self.only_left.len() + self.only_right.len()
    }
}

fn status_name(v: &Value) -> String {
    match v.get("status") {
        Some(Value::Number(n)) => match n.as_i64() {
            Some(0) => "passed".into(),
            Some(1) => "failed".into(),
            Some(2) => "skipped".into(),
            _ => format!("status {n}"),
        },
        Some(Value::String(s)) => s.clone(),
        _ => "no status".into(),
    }
}

fn message(v: &Value) -> String {
    v.get("message").and_then(Value::as_str).unwrap_or("").to_string()
}

/// Compare `left` (DreamDaemon) with `right` (the runtime).
pub fn compare(left: &Rows, right: &Rows, ignore_duration: bool) -> Report {
    let mut r = Report::default();
    let mut names: Vec<&String> = left.keys().chain(right.keys()).collect();
    names.sort();
    names.dedup();
    for name in names {
        let (a, b) = match (left.get(name), right.get(name)) {
            (Some(a), Some(b)) => (a, b),
            (Some(a), None) => {
                r.only_left.push(name.clone());
                let _ = writeln!(r.detail, "only in the first file: {name} ({})", status_name(a));
                continue;
            }
            (None, Some(b)) => {
                r.only_right.push(name.clone());
                let _ = writeln!(r.detail, "only in the second file: {name} ({})", status_name(b));
                continue;
            }
            (None, None) => unreachable!(),
        };
        let (sa, sb) = (status_name(a), status_name(b));
        if sa != sb {
            r.status_differs.push(name.clone());
            let _ = writeln!(r.detail, "status differs: {name}\n  first:  {sa}: {:?}\n  second: {sb}: {:?}", message(a), message(b));
            continue;
        }
        if sa == "failed" {
            if message(a) == message(b) {
                r.both_fail_same += 1;
            } else {
                r.both_fail_other_message.push(name.clone());
                let _ = writeln!(r.detail, "both failed, messages differ: {name}\n  first:  {:?}\n  second: {:?}", message(a), message(b));
                continue;
            }
        } else if message(a) != message(b) {
            r.other_fields_differ.push(name.clone());
            let _ = writeln!(r.detail, "message differs ({sa}): {name}\n  first:  {:?}\n  second: {:?}", message(a), message(b));
            continue;
        }
        let mut fields = vec!["runtimes", "runtime_errors"];
        if !ignore_duration {
            fields.push("duration_ds");
        }
        let mut diffs = Vec::new();
        for f in fields {
            if a.get(f) != b.get(f) {
                diffs.push(format!("  {f}: {} vs {}", a.get(f).map_or("absent".into(), Value::to_string), b.get(f).map_or("absent".into(), Value::to_string)));
            }
        }
        if !diffs.is_empty() {
            r.other_fields_differ.push(name.clone());
            let _ = writeln!(r.detail, "fields differ ({sa}): {name}\n{}", diffs.join("\n"));
            continue;
        }
        match sa.as_str() {
            "passed" => r.both_pass += 1,
            "skipped" => r.both_skip += 1,
            _ => {}
        }
    }
    r
}

/// The text `test-diff` prints.
pub fn render(r: &Report) -> String {
    let mut s = String::new();
    let _ = writeln!(
        s,
        "both pass: {}\nboth skipped: {}\nboth fail, same message: {}\nboth fail, other message: {}\nstatus differs: {}\nother fields differ: {}\nonly in the first file: {}\nonly in the second file: {}",
        r.both_pass,
        r.both_skip,
        r.both_fail_same,
        r.both_fail_other_message.len(),
        r.status_differs.len(),
        r.other_fields_differ.len(),
        r.only_left.len(),
        r.only_right.len()
    );
    if r.differences() > 0 {
        s.push('\n');
        s.push_str(&r.detail);
    }
    s
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn row(status: i64, message: &str) -> Value {
        json!({"status": status, "message": message, "duration_ds": 3, "runtimes": 0, "runtime_errors": [], "ticks": null})
    }

    fn rows_of(v: Value) -> Rows {
        rows(&v).unwrap()
    }

    #[test]
    fn identical_files_have_no_differences() {
        let a = rows_of(json!({"/t/a": row(0, ""), "/t/b": row(1, "boom"), "/t/c": row(2, "")}));
        let r = compare(&a, &a, false);
        assert_eq!((r.both_pass, r.both_fail_same, r.both_skip, r.differences()), (1, 1, 1, 0));
    }

    #[test]
    fn categories() {
        let a = rows_of(json!({"/t/pass": row(0, ""), "/t/f1": row(1, "x"), "/t/f2": row(1, "x"), "/t/s": row(0, ""), "/t/only_a": row(0, "")}));
        let b = rows_of(json!({"/t/pass": row(0, ""), "/t/f1": row(1, "x"), "/t/f2": row(1, "y"), "/t/s": row(1, "bad"), "/t/only_b": row(0, "")}));
        let r = compare(&a, &b, false);
        assert_eq!(r.both_pass, 1);
        assert_eq!(r.both_fail_same, 1);
        assert_eq!(r.both_fail_other_message, vec!["/t/f2"]);
        assert_eq!(r.status_differs, vec!["/t/s"]);
        assert_eq!(r.only_left, vec!["/t/only_a"]);
        assert_eq!(r.only_right, vec!["/t/only_b"]);
        assert_eq!(r.differences(), 4);
        let text = render(&r);
        assert!(text.contains("status differs: /t/s") && text.contains("\"bad\""));
    }

    #[test]
    fn duration_is_compared_unless_ignored() {
        let a = rows_of(json!({"/t/a": row(0, "")}));
        let mut slow = row(0, "");
        slow["duration_ds"] = json!(99);
        let b = rows_of(json!({"/t/a": slow}));
        assert_eq!(compare(&a, &b, false).other_fields_differ, vec!["/t/a"]);
        assert_eq!(compare(&a, &b, true).differences(), 0);
    }

    #[test]
    fn runtime_counts_and_ticks() {
        let a = rows_of(json!({"/t/a": row(0, "")}));
        let mut other = row(0, "");
        other["runtimes"] = json!(2);
        other["ticks"] = json!({"x": 1});
        let b = rows_of(json!({"/t/a": other}));
        let r = compare(&a, &b, true);
        assert_eq!(r.other_fields_differ, vec!["/t/a"]);
        assert!(r.detail.contains("runtimes: 0 vs 2") && !r.detail.contains("ticks"));
    }

    #[test]
    fn accepts_test_run_records_and_arrays() {
        let rec = json!({"kind": "test", "counts": {"passed": 1}, "tests": {"/t/a": row(0, "")}});
        assert_eq!(rows(&rec).unwrap().len(), 1);
        let arr = json!([{"name": "/t/a", "status": 0, "message": ""}]);
        assert_eq!(rows(&arr).unwrap().len(), 1);
        assert!(rows(&json!(5)).is_err());
    }
}
