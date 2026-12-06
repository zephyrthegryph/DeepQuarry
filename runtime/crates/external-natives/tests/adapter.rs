use rustydream_external_natives::{CALLABLE_SYMBOLS, ExternalNativeError, ExternalNativeHost};
use serde_json::Value;
use std::fs;
use std::process::Command;
use tempfile::TempDir;

fn strings(values: &[&str]) -> Vec<String> {
    values.iter().map(|value| (*value).to_owned()).collect()
}

fn git(directory: &TempDir, arguments: &[&str]) {
    let output = Command::new("git")
        .current_dir(directory.path())
        .args(arguments)
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "git failed: {}",
        String::from_utf8_lossy(&output.stderr)
    );
}

fn committed_repo() -> TempDir {
    let directory = tempfile::tempdir().unwrap();
    git(&directory, &["init", "--quiet"]);
    fs::write(directory.path().join("tracked.txt"), "known bytes\n").unwrap();
    git(&directory, &["add", "tracked.txt"]);
    let output = Command::new("git")
        .current_dir(directory.path())
        .args([
            "-c",
            "user.name=RustyDream Test",
            "-c",
            "user.email=test@rustydream.invalid",
            "commit",
            "--quiet",
            "-m",
            "deterministic fixture",
        ])
        .env("GIT_AUTHOR_DATE", "2024-01-02T03:04:05Z")
        .env("GIT_COMMITTER_DATE", "2024-01-02T03:04:05Z")
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "git commit failed: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    directory
}

#[test]
fn symbol_registry_is_explicit_unique_and_rejects_unknown_calls() {
    let mut names = CALLABLE_SYMBOLS
        .iter()
        .map(|symbol| symbol.name)
        .collect::<Vec<_>>();
    let count = names.len();
    names.sort_unstable();
    names.dedup();
    assert_eq!(names.len(), count);
    let directory = tempfile::tempdir().unwrap();
    let mut host = ExternalNativeHost::new(directory.path()).unwrap();
    assert!(matches!(
        host.call("load_arbitrary_dll", &[]),
        Err(ExternalNativeError::UnsupportedSymbol(_))
    ));
    assert!(matches!(
        host.call("hash_string", &strings(&["sha256"])),
        Err(ExternalNativeError::Arity { .. })
    ));
}

#[test]
fn git_calls_use_repository_and_deterministic_commit_time() {
    let directory = committed_repo();
    let mut host = ExternalNativeHost::new(directory.path()).unwrap();
    let revision = host.call("rg_git_revparse", &strings(&["HEAD"])).unwrap();
    assert_eq!(revision.len(), 40);
    assert!(revision.bytes().all(|byte| byte.is_ascii_hexdigit()));
    assert_eq!(
        host.call("rg_git_commit_date", &strings(&["HEAD", "%F %T %z"]))
            .unwrap(),
        "2024-01-02 03:04:05 +0000"
    );
    assert_eq!(
        host.call("rg_git_commit_date_head", &strings(&["%Y"]))
            .unwrap(),
        "2024"
    );
    assert!(
        host.call("git_version", &[])
            .unwrap()
            .starts_with("git version ")
    );
    for revision in ["--help", "HEAD;touch owned", "HEAD\0bad"] {
        assert!(matches!(
            host.call("rg_git_revparse", &strings(&[revision])),
            Err(ExternalNativeError::InvalidRevision(_))
        ));
    }
    assert!(!directory.path().join("owned").exists());
}

#[test]
fn fixed_clock_and_logs_are_deterministic_and_sandboxed() {
    let directory = tempfile::tempdir().unwrap();
    let mut host =
        ExternalNativeHost::with_fixed_timestamp(directory.path(), 1_700_000_000).unwrap();
    assert_eq!(host.call("unix_timestamp", &[]).unwrap(), "1700000000");
    host.call(
        "log_write",
        &strings(&["data/logs/game.log", "first", "true"]),
    )
    .unwrap();
    host.call(
        "log_write",
        &strings(&["data/logs/game.log", "second", "false"]),
    )
    .unwrap();
    assert_eq!(
        fs::read_to_string(directory.path().join("data/logs/game.log")).unwrap(),
        "[1700000000] first\nsecond\n"
    );
    assert!(matches!(
        host.call("log_write", &strings(&["../escape.log", "bad"])),
        Err(ExternalNativeError::SandboxViolation(_))
    ));
    assert!(
        !directory
            .path()
            .parent()
            .unwrap()
            .join("escape.log")
            .exists()
    );
}

#[test]
fn file_append_preserves_text_exactly_and_cannot_escape_the_sandbox() {
    let directory = tempfile::tempdir().unwrap();
    let mut host = ExternalNativeHost::new(directory.path()).unwrap();
    host.call("file_write", &strings(&["header", "data/server.log"]))
        .unwrap();
    host.call("file_append", &strings(&["+entry", "data/server.log"]))
        .unwrap();
    assert_eq!(
        fs::read_to_string(directory.path().join("data/server.log")).unwrap(),
        "header+entry"
    );
    assert!(matches!(
        host.call("file_append", &strings(&["bad", "../escape.log"])),
        Err(ExternalNativeError::SandboxViolation(_))
    ));
}

#[test]
fn named_monotonic_timers_reset_and_report_elapsed_units() {
    let directory = tempfile::tempdir().unwrap();
    let mut host = ExternalNativeHost::new(directory.path()).unwrap();

    assert_eq!(
        host.call("time_milliseconds", &strings(&["missing"]))
            .unwrap(),
        "0"
    );
    assert_eq!(host.call("time_reset", &strings(&["startup"])).unwrap(), "");
    let microseconds = host
        .call("time_microseconds", &strings(&["startup"]))
        .unwrap()
        .parse::<u128>()
        .unwrap();
    let milliseconds = host
        .call("time_milliseconds", &strings(&["startup"]))
        .unwrap()
        .parse::<u128>()
        .unwrap();
    assert!(microseconds >= milliseconds * 1_000);
}

#[test]
fn toml_read_and_encode_match_rustg_result_envelope() {
    let directory = tempfile::tempdir().unwrap();
    fs::write(
        directory.path().join("config.toml"),
        "title = \"CHOMP\"\n[server]\nport = 1234\n",
    )
    .unwrap();
    let mut host = ExternalNativeHost::new(directory.path()).unwrap();
    let envelope: Value = serde_json::from_str(
        &host
            .call("toml_file_to_json", &strings(&["config.toml"]))
            .unwrap(),
    )
    .unwrap();
    assert_eq!(envelope["success"], true);
    let content: Value = serde_json::from_str(envelope["content"].as_str().unwrap()).unwrap();
    assert_eq!(content["title"], "CHOMP");
    assert_eq!(content["server"]["port"], 1234);

    let encoded: Value = serde_json::from_str(
        &host
            .call(
                "toml_encode",
                &strings(&[r#"{"name":"station","nested":{"enabled":true}}"#]),
            )
            .unwrap(),
    )
    .unwrap();
    assert_eq!(encoded["success"], true);
    let parsed: toml::Value = toml::from_str(encoded["content"].as_str().unwrap()).unwrap();
    assert_eq!(parsed["name"].as_str(), Some("station"));

    let missing: Value = serde_json::from_str(
        &host
            .call("toml_file_to_json", &strings(&["missing.toml"]))
            .unwrap(),
    )
    .unwrap();
    assert_eq!(missing["success"], false);
}

#[test]
fn hashing_and_json_helpers_are_exact_and_file_reads_are_sandboxed() {
    let directory = tempfile::tempdir().unwrap();
    fs::write(directory.path().join("value.txt"), "abc").unwrap();
    let mut host = ExternalNativeHost::new(directory.path()).unwrap();
    assert_eq!(
        host.call("hash_string", &strings(&["md5", "abc"])).unwrap(),
        "900150983cd24fb0d6963f7d28e17f72"
    );
    assert_eq!(
        host.call("hash_file", &strings(&["sha256", "value.txt"]))
            .unwrap(),
        "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
    );
    assert_eq!(
        host.call("hash_string", &strings(&["base64", "abc"]))
            .unwrap(),
        "YWJj"
    );
    assert_eq!(
        host.call("json_is_valid", &strings(&["{\"a\":1}"]))
            .unwrap(),
        "true"
    );
    assert_eq!(
        host.call("json_is_valid", &strings(&["{"])).unwrap(),
        "false"
    );
    assert_eq!(
        host.call("json_compact", &strings(&["{ \"a\": [1, 2] }"]))
            .unwrap(),
        "{\"a\":[1,2]}"
    );
    assert!(matches!(
        host.call("hash_file", &strings(&["sha256", "../outside"])),
        Err(ExternalNativeError::SandboxViolation(_))
    ));
    assert!(matches!(
        host.call("hash_string", &strings(&["not-a-hash", "abc"])),
        Err(ExternalNativeError::InvalidHashAlgorithm(_))
    ));
}

#[test]
fn file_write_replaces_content_inside_the_sandbox_and_rejects_escape() {
    let directory = tempfile::tempdir().unwrap();
    let mut host = ExternalNativeHost::new(directory.path()).unwrap();

    host.call("file_write", &strings(&["first", "logs/category.json"]))
        .unwrap();
    host.call("file_write", &strings(&["second", "logs/category.json"]))
        .unwrap();

    assert_eq!(
        fs::read_to_string(directory.path().join("logs/category.json")).unwrap(),
        "second"
    );
    assert!(matches!(
        host.call("file_write", &strings(&["bad", "../outside.txt"])),
        Err(ExternalNativeError::SandboxViolation(_))
    ));
}

#[test]
fn formatted_timestamp_uses_the_injected_clock_and_explicit_offset() {
    let directory = tempfile::tempdir().unwrap();
    let mut host =
        ExternalNativeHost::with_fixed_timestamp(directory.path(), 1_700_000_000).unwrap();

    assert_eq!(
        host.call("formatted_timestamp", &strings(&["%Y-%m-%d %H:%M:%S", "0"]),)
            .unwrap(),
        "2023-11-14 22:13:20"
    );
}

#[test]
fn log_directory_symlinks_cannot_escape_the_project() {
    let directory = tempfile::tempdir().unwrap();
    let outside = tempfile::tempdir().unwrap();
    let link = directory.path().join("linked");
    #[cfg(windows)]
    let linked = std::os::windows::fs::symlink_dir(outside.path(), &link);
    #[cfg(unix)]
    let linked = std::os::unix::fs::symlink(outside.path(), &link);
    // Windows developer-mode/privilege settings may prohibit creating the
    // fixture; all normal path traversal checks remain covered above.
    if linked.is_err() {
        return;
    }
    let mut host = ExternalNativeHost::new(directory.path()).unwrap();
    assert!(matches!(
        host.call("log_write", &strings(&["linked/escape.log", "bad"])),
        Err(ExternalNativeError::SandboxViolation(_))
    ));
    assert!(!outside.path().join("escape.log").exists());
}
