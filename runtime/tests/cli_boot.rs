use std::process::Command;

#[test]
fn boots_an_opendream_json_world_to_ready() {
    let output = Command::new(env!("CARGO_BIN_EXE_rustydream"))
        .args([
            "boot-open-dream-ecs",
            concat!(
                env!("CARGO_MANIFEST_DIR"),
                "/tests/fixtures/boot_empty_world.json"
            ),
            "--ticks",
            "16",
            "--exit-after-ready",
        ])
        .output()
        .expect("run boot command");
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(stdout.starts_with("READY "), "{stdout}");
    assert!(stdout.contains("world_type=1"), "{stdout}");
}

#[test]
fn reports_a_bounded_boot_timeout() {
    let output = Command::new(env!("CARGO_BIN_EXE_rustydream"))
        .args([
            "boot-open-dream-ecs",
            concat!(
                env!("CARGO_MANIFEST_DIR"),
                "/tests/fixtures/boot_empty_world.json"
            ),
            "--ticks",
            "1",
            "--exit-after-ready",
        ])
        .output()
        .expect("run boot command");
    assert!(!output.status.success());
    assert!(String::from_utf8_lossy(&output.stderr).contains("current phase: GlobalInitializer"));
}
