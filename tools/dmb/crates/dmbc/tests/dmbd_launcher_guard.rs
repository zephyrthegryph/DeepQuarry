//! The daemon launcher (`src/bin/dmbd.rs`) never launches itself: a private copy whose sibling `dmbc` is the launcher's
//! own bytes refuses at once, and one whose sibling is another launcher build (the same bytes plus one) starts that
//! sibling once, which refuses because it was started by a launcher. Each case is one error and no chain; the test
//! starts only its own copies and waits for them.
#[path = "../../../shared/test_scratch.rs"]
mod test_scratch;

use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

fn exe(name: &str) -> String {
    if cfg!(windows) { format!("{name}.exe") } else { name.to_string() }
}

/// Run the copy at `dir` and wait at most 60 s (a chain would never finish: the test then kills only that child).
fn run(dir: &std::path::Path) -> (i32, String) {
    let mut child = Command::new(dir.join(exe("dmbd")))
        .env_remove("DMB_LAUNCHER_PARENT")
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .spawn()
        .expect("start the launcher copy");
    let started = Instant::now();
    loop {
        if let Some(status) = child.try_wait().expect("wait for the launcher copy") {
            let mut stderr = String::new();
            std::io::Read::read_to_string(child.stderr.as_mut().unwrap(), &mut stderr).unwrap();
            return (status.code().unwrap_or(-1), stderr);
        }
        if started.elapsed() > Duration::from_secs(60) {
            let _ = child.kill();
            panic!("the launcher copy did not exit within 60 s (a launch chain)");
        }
        std::thread::sleep(Duration::from_millis(50));
    }
}

fn copy_with_sibling(label: &str, sibling: &[u8]) -> std::path::PathBuf {
    let dir = test_scratch::dir(label);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::copy(env!("CARGO_BIN_EXE_dmbd"), dir.join(exe("dmbd"))).unwrap();
    std::fs::write(dir.join(exe("dmbc")), sibling).unwrap();
    dir
}

#[test]
fn a_sibling_with_the_launchers_own_bytes_is_refused() {
    let bytes = std::fs::read(env!("CARGO_BIN_EXE_dmbd")).unwrap();
    let dir = copy_with_sibling("dmbd-self", &bytes);
    let (code, stderr) = run(&dir);
    assert_eq!(code, 1, "{stderr}");
    assert_eq!(stderr.matches("dmbd:").count(), 1, "one error: {stderr}");
    assert!(stderr.contains("own image"), "{stderr}");
}

#[test]
fn a_launcher_started_by_a_launcher_refuses() {
    // Another launcher build: the same program, different bytes (a trailing byte the loader ignores).
    let mut bytes = std::fs::read(env!("CARGO_BIN_EXE_dmbd")).unwrap();
    bytes.push(0);
    let dir = copy_with_sibling("dmbd-other", &bytes);
    let (code, stderr) = run(&dir);
    assert_eq!(code, 1, "{stderr}");
    assert_eq!(stderr.matches("dmbd:").count(), 1, "one error, from the one child: {stderr}");
    assert!(stderr.contains("started by the launcher"), "{stderr}");
}
