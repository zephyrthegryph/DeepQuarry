//! A client that starts the daemon does not hand it the caller's output pipe: a caller that reads the client's output to the
//! end (a shell's `$(dmbc ...)`, the build's `runCaptured`) gets end-of-file when the client exits, while the daemon lives on.
//!
//! The client is reached through one more process, as `analyze` reaches its compiler and a superseded version reaches the
//! current one: that process's inheritable handles arrive in the client under values it does not know, which is the case
//! clearing the inherit flag on the client's own standard handles missed (`check_ratchets.sh` sat at `$("$bin" gen)` until its
//! timeout, 2026-12-08). The middle process is this test executable run again as `forwarding_hop`.
//!
//! The daemon is private to this test (`DMB_DAEMON_NAMESPACE`, `DMB_DAEMON_DIR`, `DMB_CACHE_DIR`); the test retires it at the
//! end (its idle exit, `DMB_DAEMON_IDLE_EXIT_SECS`, is far longer than the wait for end-of-file, so a held pipe fails the read). Nothing here touches another build's daemon.

use std::io::Read;
use std::path::Path;
use std::process::{Command, Stdio};
use std::time::Duration;

const HOP_ARGUMENTS: &str = "DMB_TEST_HOP_DME";

fn private(command: &mut Command, dir: &Path, namespace: &str) {
    command
        .env("DMB_CACHE_DIR", dir.join("cache"))
        .env("DMB_DAEMON_DIR", dir.join("daemon"))
        .env("DMB_DAEMON_NAMESPACE", namespace)
        .env("DMB_DAEMON_IDLE_EXIT_SECS", "600")
        .env_remove("DMB_DAEMON_AUTOSTART")
        .env_remove("DMB_FORWARDED");
}

/// The middle process: runs the client with its own standard streams, like `Command::status()` in the forwarding paths of
/// `main.rs`. Does nothing in an ordinary test run.
#[test]
fn forwarding_hop() {
    let Some(dme) = std::env::var_os(HOP_ARGUMENTS) else { return };
    let dir = Path::new(&dme).parent().unwrap().parent().unwrap().to_path_buf();
    let status = Command::new(env!("CARGO_BIN_EXE_dmbc"))
        .arg("compile")
        .arg("--artifact-directory")
        .arg(dir.join("out"))
        .arg(&dme)
        .env_remove(HOP_ARGUMENTS)
        .status()
        .expect("the client runs");
    std::process::exit(status.code().unwrap_or(1));
}

#[test]
fn a_caller_reading_the_clients_output_is_not_held_by_the_daemon() {
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("autostart_detach_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("src")).unwrap();
    std::fs::write(dir.join("src/t.dme"), "#include \"t.dm\"\n").unwrap();
    std::fs::write(dir.join("src/t.dm"), "/proc/g()\n\treturn 2\n").unwrap();
    let namespace = format!("detach{}", std::process::id());

    let mut hop = Command::new(std::env::current_exe().unwrap());
    hop.args(["--exact", "forwarding_hop", "--nocapture", "--test-threads=1"])
        .env(HOP_ARGUMENTS, dir.join("src/t.dme"))
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    private(&mut hop, &dir, &namespace);
    let mut child = hop.spawn().expect("the middle process starts");

    // What `$(...)` does: read both streams until every holder of the pipe has closed it.
    let (sender, receiver) = std::sync::mpsc::channel();
    let mut stdout = child.stdout.take().unwrap();
    let mut stderr = child.stderr.take().unwrap();
    let errors = std::thread::spawn(move || {
        let mut text = String::new();
        let _ = stderr.read_to_string(&mut text);
        text
    });
    std::thread::spawn(move || {
        let mut text = String::new();
        let _ = stdout.read_to_string(&mut text);
        let _ = sender.send((text, errors.join().unwrap_or_default()));
    });
    let read = receiver.recv_timeout(Duration::from_secs(60));

    // The daemon must be the one this run started and must still be alive: otherwise the read proved nothing.
    let mut retire = Command::new(env!("CARGO_BIN_EXE_dmbc"));
    retire.arg("--daemon-retire");
    private(&mut retire, &dir, &namespace);
    let retired = retire.output().expect("the retire request runs");
    let answer = String::from_utf8_lossy(&retired.stdout).trim().to_string();

    if read.is_err() {
        let _ = child.kill();
    }
    let status = child.wait().expect("the middle process ends");
    let (out, err) = read.expect("the client's output pipe reached end-of-file only when the daemon exited: the daemon inherited it");
    assert!(status.success(), "the compile through the daemon failed:\n{out}\n{err}");
    assert_eq!(
        answer,
        "retiring",
        "no daemon was alive after the client exited, so the run started none (stderr: {})\n{out}\n{err}",
        String::from_utf8_lossy(&retired.stderr)
    );
    let _ = std::fs::remove_dir_all(&dir);
}
