//! One or more calls per rust-g family, through the same entry the runtime registers (`call`), against the pinned crate.

use rustydream_natives_rustg::{LIBRARIES, RUST_G_VERSION, call, dm_number_text, symbols};

fn run(symbol: &str, args: &[&str]) -> String {
    let args: Vec<String> = args.iter().map(|a| (*a).to_owned()).collect();
    call(symbol, &args).unwrap_or_else(|e| panic!("{e}"))
}

fn scratch(name: &str) -> String {
    let dir = std::env::temp_dir().join(format!("natives-rustg-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    dir.join(name).to_string_lossy().replace('\\', "/")
}

#[test]
fn every_symbol_the_game_calls_is_registered() {
    // `RUSTG_CALL(RUST_G, "name")` in code/ names 70 distinct symbols (`get_version` among them).
    assert_eq!(symbols().count(), 70);
    let mut names: Vec<_> = symbols().collect();
    names.sort_unstable();
    names.dedup();
    assert_eq!(names.len(), 70, "a symbol is listed twice");
    assert_eq!(LIBRARIES, ["rust_g64", "rust_g"]);
}

#[test]
fn version_is_the_vendored_crates() {
    assert_eq!(run("get_version", &[]), RUST_G_VERSION);
    let manifest = include_str!("../../../third_party/rust-g/Cargo.toml");
    assert!(manifest.contains(&format!("version = \"{RUST_G_VERSION}\"")), "third_party/rust-g is not {RUST_G_VERSION}");
}

#[test]
fn unknown_symbols_and_nul_arguments_are_refused_by_name() {
    assert!(call("no_such_symbol", &[]).unwrap_err().to_string().contains("no_such_symbol"));
    assert!(call("file_read", &["a\0b".to_owned()]).unwrap_err().to_string().contains("NUL"));
}

#[test]
fn hash_family() {
    assert_eq!(run("hash_string", &["md5", "hello"]), "5d41402abc4b2a76b9719d911017c592");
    assert_eq!(
        run("hash_string", &["sha256", "abc"]),
        "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
    );
    assert_eq!(run("decode_base64", &["aGVsbG8="]), "hello");
}

#[test]
fn file_family() {
    let path = scratch("file_family.txt");
    assert_eq!(run("file_exists", &[&path]), "false");
    assert_eq!(run("file_write", &["one\ntwo\n", &path]), "");
    assert_eq!(run("file_append", &["three\n", &path]), "");
    assert_eq!(run("file_exists", &[&path]), "true");
    assert_eq!(run("file_read", &[&path]), "one\ntwo\nthree\n");
    assert_eq!(run("file_get_line_count", &[&path]), "3");
    assert_eq!(run("file_seek_line", &[&path, "1"]), "two", "rust-g counts lines from 0");
    assert_eq!(run("hash_file", &["md5", &path]), run("hash_string", &["md5", "one\ntwo\nthree\n"]));
    let _ = std::fs::remove_file(&path);
}

#[test]
fn json_and_toml_families() {
    assert_eq!(run("json_is_valid", &[r#"{"a":[1,2]}"#]), "true");
    assert_eq!(run("json_is_valid", &["{not json"]), "false");
    let toml = scratch("config.toml");
    run("file_write", &["answer = 42\n[table]\nname = \"x\"\n", &toml]);
    let json = run("toml_file_to_json", &[&toml]);
    let value: serde_json::Value = serde_json::from_str(&json).unwrap();
    assert_eq!(value["success"], true, "{json}");
    assert!(json.contains(r#"\"answer\":42"#), "{json}");
    let _ = std::fs::remove_file(&toml);
}

#[test]
fn noise_families() {
    let sample: f64 = run("noise_get_at_coordinates", &["1234", "0.5", "0.5"]).parse().expect("a number");
    assert!((0.0..=1.0).contains(&sample));
    assert_eq!(
        run("noise_get_at_coordinates", &["1234", "0.5", "0.5"]).parse::<f64>().unwrap(),
        sample,
        "the same seed and point give the same value"
    );
    let cave = run("cnoise_generate", &["50", "3", "4", "3", "16", "12"]);
    assert_eq!(cave.len(), 16 * 12, "one character per tile");
    assert!(cave.chars().all(|c| c == '0' || c == '1'));
}

#[test]
fn time_family() {
    assert!(run("unix_timestamp", &[]).parse::<f64>().unwrap() > 1.7e9);
    run("time_reset", &["probe"]);
    assert!(run("time_milliseconds", &["probe"]).parse::<f64>().unwrap() >= 0.0);
    assert_eq!(run("formatted_timestamp", &["%Y", "0"]).len(), 4);
}

#[test]
fn url_and_text_families() {
    let encoded = run("url_encode", &["a b&c=d/é"]);
    assert!(!encoded.contains(' ') && !encoded.contains('&'), "{encoded}");
    assert_eq!(run("url_decode", &[&encoded]), "a b&c=d/é");
    assert_eq!(run("sanitize_html", &["<b>ok</b><script>bad()</script>", "[]", "[\"b\"]"]), "<b>ok</b>");
}

#[test]
fn dmi_family_makes_a_qr_code() {
    assert!(run("create_qr_code_svg", &["https://example.invalid"]).contains("<svg"));
}

#[test]
fn git_family_reads_the_repository_at_the_working_directory() {
    // rust-g opens the repository at `.`: run from the repository root.
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../..");
    std::env::set_current_dir(&root).unwrap();
    let head = run("rg_git_revparse", &["HEAD"]);
    assert_eq!(head.len(), 40, "{head}");
    assert!(head.chars().all(|c| c.is_ascii_hexdigit()));
}

#[test]
fn services_that_are_not_there_answer_the_way_rust_g_does() {
    // No pool was ever connected: rust-g reports it offline, it does not pretend.
    assert_eq!(run("sql_connected", &["0"]), r#"{"status":"offline"}"#);
    // Nothing listens on port 9: the request fails and says so, it is not an HTTP 200.
    let answer = run("http_request_blocking", &["get", "http://127.0.0.1:9/", "", "", ""]);
    println!("http_request_blocking: {answer}");
    assert!(answer.contains("Connection Failed"), "{answer}");
}

#[test]
fn numbers_reach_rust_g_as_dm_prints_them() {
    assert_eq!(dm_number_text(5.0), "5");
    assert_eq!(dm_number_text(-3.0), "-3");
    assert_eq!(dm_number_text(1.5), "1.5");
    assert_eq!(dm_number_text(100000.0), "100000");
    assert_eq!(dm_number_text(1234567.0), "1.23457e+06");
    assert_eq!(dm_number_text(0.0001), "0.0001");
    assert_eq!(dm_number_text(0.00001), "1e-05");
    assert_eq!(dm_number_text(0.1 + 0.2), "0.3");
}
