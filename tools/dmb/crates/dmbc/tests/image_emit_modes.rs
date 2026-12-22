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
        let (units, source) = rustydream_image::open::open(&image_path).expect("the image loads");
        assert_eq!(source, rustydream_image::open::Source::Image);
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

#[test]
fn nested_body_changes_after_restoring_another_sessions_plan() {
    let mut env = Env::new("nested");
    env.source("#include \"nested.dm\"\n");
    let source = env.dir.join("src/nested.dm");
    let out = env.dir.join("out");
    let image = |name: &str| std::fs::read(out.join(name)).unwrap();
    std::fs::write(&source, FIRST).unwrap();
    env.ok(env.run(true, Some("first.img")), "seed nested plan");
    env.namespace.push_str("second");
    for (name, body) in [
        ("restored.img", FIRST),
        ("edit.img", &FIRST.replace("return 1", "return 9")),
        ("undo.img", FIRST),
    ] {
        std::fs::write(&source, body).unwrap();
        env.ok(env.run(true, Some(name)), name);
        env.assert_image_equals_dmb(name);
        assert_eq!(image(name) == image("first.img"), body == FIRST, "{name}");
    }
}

#[test]
fn paged_image_tracks_macro_views() {
    let env = Env::new("pages");
    for (name, directives) in [("normal", ""), ("test", "#define TEST_ONLY\n"), ("restored", "")] {
        env.source(&format!("{directives}{FIRST}#ifdef TEST_ONLY\n/proc/test_only()\n\treturn 42\n#endif\n"));
        let file = format!("{name}.rdpack");
        env.ok(env.run(true, Some(&file)), name);
        env.assert_image_equals_dmb(&file);
    }
    let read = |name| std::fs::read(env.dir.join("out").join(name)).unwrap();
    assert_eq!(read("normal.rdpack"), read("restored.rdpack"));
    assert_ne!(read("normal.rdpack"), read("test.rdpack"));
}

/// A debug origin change is observable even when symbolic code is identical.
/// Compare every generation with a separate DMB producer. A later string edit
/// also tests interning and table rebindings across page boundaries.
#[test]
fn native_page_inputs_match_debug_origins_and_symbols() {
    let env = Env::new("native-proofs");
    let mut baseline = None;
    for (name, prefix, literal) in [
        ("base", "", "original"),
        ("line", "\n\n", "original"),
        ("string", "\n\n", "replacement"),
        ("undo", "", "original"),
    ] {
        let mut text = prefix.to_string();
        for n in 0..300 {
            let word = if n == 140 { literal } else { "shared" };
            text.push_str(&format!("/proc/example{n}()\n\treturn \"{word}\"\n"));
        }
        env.source(&text);
        let root = env.dir.join(name);
        let mut native_log = String::new();
        for native in [true, false] {
            let mut cmd = Command::new(env!("CARGO_BIN_EXE_dmbc"));
            cmd.args(["compile", "--progress", "-DDEBUG"])
                .env("DMB_CACHE_DIR", env.dir.join("cache"))
                .env("DMB_DAEMON_NAMESPACE", &env.namespace)
                .env("DMB_DAEMON_IDLE_EXIT_SECS", "20");
            if native {
                cmd.arg("--native-bundle").arg(&root);
            } else {
                cmd.arg("--artifact-directory").arg(env.dir.join("out"));
            }
            cmd.arg(env.dir.join("src/t.dme"));
            let log = env.ok(cmd.output().unwrap(), name);
            if native {native_log = log;}
        }
        let path = root.join("program.rdpack");
        let (image, _) = rustydream_image::open::open(&path).unwrap();
        let reference = rustydream_image::from_dmb::from_dmb(&env.dir.join("out/t.dmb")).unwrap();
        let report = rustydream_image::canon::diff(&reference, &image, 5);
        assert_eq!(report.total(), 0, "{name}: {report}");
        let bytes = std::fs::read(path).unwrap();
        match name {
            "base" => baseline = Some(bytes),
            "undo" => {
                let (base, _) = rustydream_image::open::open(&env.dir.join("base/program.rdpack")).unwrap();
                let diff = rustydream_image::canon::diff(&base, &image, 5);
                assert_eq!(diff.total(), 0, "{diff}");
                assert_eq!(baseline.as_ref(), Some(&bytes));
                assert!(native_log.contains("native procedure pages: encoded=0 "), "{native_log}");
            }
            _ => assert_ne!(baseline.as_ref(), Some(&bytes)),
        }
    }
}

#[test]
fn standalone_bundle_without_dmb() {
    let env = Env::new("bundle");
    std::fs::write(env.dir.join("src/probe.txt"), b"native bundle asset").unwrap();
    env.source(&format!("{FIRST}/obj/thing/var/asset = 'probe.txt'\n"));
    let dest = env.dir.join("native");
    let build = |directory: &Path| Command::new(env!("CARGO_BIN_EXE_dmbc"))
        .arg("compile").arg("--progress").arg("--native-bundle").arg(directory)
        .arg(env.dir.join("src/t.dme"))
        .env("DMB_CACHE_DIR", env.dir.join("cache"))
        .env("DMB_DAEMON_NAMESPACE", &env.namespace)
        .env("DMB_DAEMON_IDLE_EXIT_SECS", "20")
        .output().unwrap();
    let initial_log=env.ok(build(&dest), "native-only");
    let repeat=env.dir.join("identical");
    let log=env.ok(build(&repeat),"same native generation");
    assert!(log.contains("dmbd memory admission: retained native frontend"), "{log}");
    assert_eq!(std::fs::read(dest.join("program.rdpack")).unwrap(), std::fs::read(repeat.join("program.rdpack")).unwrap());
    if initial_log.contains("linked=true") {
        assert!(log.contains("native archive: linked=true digest_reused=true"),"{log}");
    }
    if std::fs::hard_link(dest.join("program.rdpack"),env.dir.join("link-probe")).is_ok() {
        assert!(log.contains("native procedure pages: encoded=0 skipped=1"),"{log}");
    }
    // Simulate slot eviction after the publisher has renamed its stage.
    std::fs::rename(env.dir.join("cache/rdpage-slots-v1"), env.dir.join("evicted")).unwrap();
    let recovered = env.dir.join("recovered");
    let log = env.ok(build(&recovered), "restore from published page");
    assert!(log.contains("native procedure pages: encoded=0 skipped=1"), "{log}");
    assert_eq!(std::fs::read(recovered.join("program.rdpack")).unwrap(),
               std::fs::read(dest.join("program.rdpack")).unwrap());
    // Occupied slots can link successfully while naming unrelated content.
    let slots = env.dir.join("cache/rdpage-slots-v1");
    for item in std::fs::read_dir(env.dir.join("evicted")).unwrap() {
        let slot = slots.join(item.unwrap().file_name());
        if !slot.exists() { std::fs::write(slot, b"unrelated cache payload").unwrap(); }
    }
    let collided = env.dir.join("collided");
    let log = env.ok(build(&collided), "restore after slot collision");
    assert!(log.contains("native procedure pages: encoded=0 skipped=1"), "{log}");
    rustydream_image::open::open(&collided.join("program.rdpack")).unwrap();
    // A stale or damaged segment is never authority for the next build.
    // Reject the published payload and regenerate the affected page.
    let segment = collided.join(".rdpages/proc-00000000.bin");
    let mut bytes = std::fs::read(&segment).unwrap();
    bytes[0] ^= 1;
    std::fs::write(&segment, bytes).unwrap();
    assert!(rustydream_image::open::open(&collided.join("program.rdpack")).is_err());
    let repaired = env.dir.join("repaired");
    let log = env.ok(build(&repaired), "repair damaged procedure segment");
    assert!(log.contains("native procedure pages: encoded=1 skipped=0"), "{log}");
    rustydream_image::open::open(&repaired.join("program.rdpack")).unwrap();
    assert!(!env.dir.join("src/t.dmb").exists());
    assert!(dest.join("program.rsc").exists());
    assert!(!build(&dest).status.success());
    let (image, _) = rustydream_image::open::open(&dest.join("program.rdpack")).unwrap();
    env.ok(env.run(true, None), "reference");
    let exported = std::fs::read(dest.join("program.rsc")).unwrap();
    assert!(!exported.is_empty());
    assert_eq!(exported, std::fs::read(env.dir.join("out/t.rsc")).unwrap());
    let reference = rustydream_image::from_dmb::from_dmb(&env.dir.join("out/t.dmb")).unwrap();
    assert_eq!(rustydream_image::canon::diff(&reference,&image,5).total(), 0);
    let asset = env.dir.join("src/probe.txt");
    let export = |revision: &str| {
        let path = env.dir.join(revision);
        let log = env.ok(build(&path), revision);
        assert!(log.contains("program.rdpack"), "{log}");
        std::fs::read(path.join("program.rsc")).unwrap()
    };
    env.source(&format!("{EDITED}/obj/thing/var/asset = 'probe.txt'\n"));
    assert_eq!(export("body-only"), exported);
    let mut transport = rustydream_image::from_dmb::ReloadBase::default();
    let initial = dest.join("program.rdpack");
    let (base, _) = rustydream_image::from_dmb::reload_image(&initial, &mut transport).unwrap();
    let (edited, _) = rustydream_image::from_dmb::reload_image(
        &env.dir.join("body-only/program.rdpack"), &mut transport,
    ).unwrap();
    assert_ne!(*base, *edited);
    assert!(transport.decoded_procedures().is_some_and(|n| n > 0 && n <= 128));
    let (undo, _) = rustydream_image::from_dmb::reload_image(&initial, &mut transport).unwrap();
    assert_eq!(*base, *undo);
    assert_ne!(*edited, *undo);
    std::fs::write(asset, b"new version of the asset").unwrap();
    let updated = export("asset-changed");
    assert_ne!(updated, exported);
    assert_eq!(std::fs::read(dest.join("program.rsc")).unwrap(), exported);
    env.ok(env.run(true, None), "changed reference");
    assert_eq!(updated, std::fs::read(env.dir.join("out/t.rsc")).unwrap());
}

/// Run on a real --native-bundle directory. Pass RD_REFERENCE_DMB only
/// for a reference compiled from the same snapshot and effective defines.
#[test]
#[ignore = "requires an explicit standalone game image"]
fn load_native_station() {
    let root = PathBuf::from(std::env::var_os("RD_STATION_BUNDLE").unwrap());
    let (image, _) = rustydream_image::open::open(&root.join("program.rdpack")).unwrap();
    assert!(!image.types.is_empty() && !image.procs.is_empty());
    assert!(root.join("program.rsc").is_file());
    println!("{} types {} procedures {} instructions {} resources",
        image.types.len(), image.procs.len(), image.instruction_count(), image.resources.len());
    if let Some(reference) = std::env::var_os("RD_REFERENCE_DMB") {
        let oracle = rustydream_image::from_dmb::from_dmb(Path::new(&reference)).unwrap();
        let report = rustydream_image::canon::diff(&oracle, &image, 5);
        assert_eq!(report.total(), 0, "{report}");
    }
}
