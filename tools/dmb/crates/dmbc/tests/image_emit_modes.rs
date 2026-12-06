//! `dmbc compile --emit-image` writes the units image in every mode a build runs in: a one-shot compile with the
//! on-disk cache, a compile served by a resident daemon, and a compile that follows an incremental one (a build
//! the daemon patched from its retained output, which holds no whole-program units). The image must equal the
//! image read from the `.dmb` of the same compile each time; a stored session hit or a patched output must not
//! answer a request for an image.
//!
//! The daemon is private to this test (`DMB_DAEMON_NAMESPACE`, `DMB_CACHE_DIR`) and exits by itself shortly after
//! the test (`DMB_DAEMON_IDLE_EXIT_SECS`); nothing here touches another build's daemon or cache.

use std::path::{Path, PathBuf};
use std::process::Command;

struct Env {
    dir: PathBuf,
    namespace: String,
}

impl Env {
    fn new(label: &str) -> Env {
        let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("image_emit_{label}_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("src")).unwrap();
        std::fs::write(dir.join("src/t.dme"), "#include \"t.dm\"\n").unwrap();
        Env { dir, namespace: format!("imgemit{}x{}", std::process::id(), label) }
    }

    fn source(&self, body: &str) {
        std::fs::write(self.dir.join("src/t.dm"), body).unwrap();
    }

    fn run(&self, daemon: bool, emit: Option<&str>) -> std::process::Output {
        let mut command = Command::new(env!("CARGO_BIN_EXE_dmbc"));
        command
            .arg("compile")
            .arg("--artifact-directory")
            .arg(self.dir.join("out"))
            .env("DMB_CACHE_DIR", self.dir.join("cache"))
            .env("DMB_DAEMON_NAMESPACE", &self.namespace)
            .env("DMB_DAEMON_IDLE_EXIT_SECS", "20");
        if !daemon {
            command.arg("--no-daemon");
        }
        if let Some(name) = emit {
            command.arg("--emit-image").arg(self.dir.join("out").join(name));
        }
        command.arg(self.dir.join("src/t.dme"));
        command.output().expect("dmbc runs")
    }

    /// Both images of the last compile, which must agree.
    fn assert_image_equals_dmb(&self, name: &str) {
        let out = self.dir.join("out");
        let from_dmb = rustydream_image::from_dmb::from_dmb(&out.join("t.dmb")).expect("the .dmb loads");
        let image_path = out.join(name);
        let file = std::fs::File::open(&image_path).unwrap_or_else(|e| panic!("{}: {e}", image_path.display()));
        let units = rustydream_image::ProgramImage::load(std::io::BufReader::new(file)).expect("the image loads");
        let report = rustydream_image::canon::diff(&from_dmb, &units, 5);
        assert_eq!(report.total(), 0, "{name} differs from the .dmb image:\n{report}");
    }

    /// stderr of a successful run.
    fn ok(&self, output: std::process::Output, what: &str) -> String {
        assert!(
            output.status.success(),
            "{what} failed:\n{}\n{}",
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        );
        String::from_utf8_lossy(&output.stderr).into_owned()
    }
}

const FIRST: &str = "/obj/thing\n\tvar/n = 1\n/obj/thing/proc/f()\n\treturn 1\n/proc/g()\n\treturn 2\n";
/// A change inside one body only: the daemon patches it from its retained output.
const EDITED: &str = "/obj/thing\n\tvar/n = 1\n/obj/thing/proc/f()\n\treturn 10\n/proc/g()\n\treturn 2\n";

#[test]
fn emit_image_after_a_cached_one_shot_compile() {
    let env = Env::new("oneshot");
    env.source(FIRST);
    env.ok(env.run(false, None), "first compile");
    // The same inputs again: the session record answers a plain compile, but an image request must compile.
    env.ok(env.run(false, Some("again.img")), "cached compile with an image");
    env.assert_image_equals_dmb("again.img");
}

#[test]
fn emit_image_through_the_daemon_and_after_an_incremental_compile() {
    let env = Env::new("daemon");
    env.source(FIRST);
    env.ok(env.run(true, Some("cold.img")), "daemon compile with an image");
    env.assert_image_equals_dmb("cold.img");

    // A hit on the daemon's stored session: the image is still written.
    let hit = env.ok(env.run(true, None), "daemon hit");
    assert!(hit.contains("native compile: hit"), "the plain repeat should be a session hit:\n{hit}");
    let emitted = env.ok(env.run(true, Some("hit.img")), "daemon compile with an image after a hit");
    assert!(emitted.contains("program image:"), "an image request must compile, not take the stored hit:\n{emitted}");
    env.assert_image_equals_dmb("hit.img");

    // An edit the daemon patches from its retained output, then an edit compiled with an image.
    env.source(EDITED);
    let patched = env.ok(env.run(true, None), "incremental compile");
    assert!(patched.contains("native compile: patch"), "a one-body edit should be patched from the retained output:\n{patched}");
    env.source(&EDITED.replace("return 10", "return 11"));
    let emitted = env.ok(env.run(true, Some("patched.img")), "daemon compile with an image after an incremental one");
    assert!(emitted.contains("program image:"), "an image request must not take the patch path:\n{emitted}");
    env.assert_image_equals_dmb("patched.img");
}
