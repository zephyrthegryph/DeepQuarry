use std::{
    net::TcpListener,
    path::{Path, PathBuf},
    process::Command,
    sync::Arc,
    time::Duration,
};

fn client(args: &[&str], output: &PathBuf) -> std::process::Output {
    Command::new(env!("CARGO_BIN_EXE_rd-headless-bootstrap"))
        .args(args)
        .arg("--request-resource")
        .arg("0xfc88f994")
        .arg("--download-transfer")
        .arg(output)
        .output()
        .unwrap()
}

fn client_extra(address: &str, args: &[&str], output: &PathBuf) -> std::process::Output {
    let mut command = Command::new(env!("CARGO_BIN_EXE_rd-headless-bootstrap"));
    command.arg(address).args(args);
    if !args.contains(&"--request-resource") {
        command.arg("--request-resource").arg("0xfc88f994");
    }
    command
        .arg("--download-transfer")
        .arg(output)
        .output()
        .unwrap()
}

fn client_owned(address: String, args: Vec<String>, output: PathBuf) -> std::process::Output {
    Command::new(env!("CARGO_BIN_EXE_rd-headless-bootstrap"))
        .arg(address)
        .args(args)
        .arg("--request-resource")
        .arg("0xfc88f994")
        .arg("--download-transfer")
        .arg(output)
        .output()
        .unwrap()
}

fn assert_ss13_stream(output: &std::process::Output) -> String {
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let stdout = String::from_utf8(output.stdout.clone()).unwrap();
    for selector in [
        "0x0007", // map block
        "0x0009", // appearance assignment
        "0x0026", // appearance definition
        "0x0033", // client image membership
        "0x006a", // stat panel/row stream
        "0x006d", // sound
        "0x0076", // screen membership
        "0x0084", // browser content
        "0x00a7", // targeted output
        "0x00a8", // winset
    ] {
        assert!(
            stdout.contains(&format!("type={selector}")),
            "missing {selector}:\n{stdout}"
        );
    }
    stdout
}

fn exercise_input(
    address: &str,
    base: &Path,
    name: &str,
    kind: &str,
    payload: &str,
    acknowledgement: &str,
) {
    let path = base.with_extension(format!("{name}.bin"));
    let output = client(
        &[address, "--send-type", kind, "--send-payload-hex", payload],
        &path,
    );
    let stdout = assert_ss13_stream(&output);
    assert!(
        stdout.contains(&hex::encode(acknowledgement)),
        "missing semantic acknowledgement {acknowledgement}:\n{stdout}"
    );
    std::fs::remove_file(path).unwrap();
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn two_clients_and_fresh_reconnect_are_connection_isolated() {
    let reserved = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = reserved.local_addr().unwrap();
    drop(reserved);
    let server = tokio::spawn(rustydream_server::serve(address));
    tokio::time::sleep(Duration::from_millis(100)).await;

    let base = std::env::temp_dir().join(format!("rustydream-e2e-{}", std::process::id()));
    let topic_path = base.with_extension("topic.bin");
    let movement_path = base.with_extension("movement.bin");
    let verb_path = base.with_extension("verb.bin");
    let address_text = address.to_string();
    let topic_address = address_text.clone();
    let topic_output = topic_path.clone();
    let topic = tokio::task::spawn_blocking(move || {
        client(
            &[
                &topic_address,
                "--send-type",
                "0x0081",
                "--send-payload-hex",
                "3f636c69656e743d6100",
            ],
            &topic_output,
        )
    });
    let movement_address = address_text.clone();
    let movement_output = movement_path.clone();
    let movement = tokio::task::spawn_blocking(move || {
        client(
            &[
                &movement_address,
                "--send-type",
                "0x0002",
                "--send-payload-hex",
                "0000040000ffff000000",
            ],
            &movement_output,
        )
    });
    let (topic, movement) = tokio::join!(topic, movement);
    let topic = topic.unwrap();
    let movement = movement.unwrap();
    let topic_stdout = assert_ss13_stream(&topic);
    let movement_stdout = assert_ss13_stream(&movement);
    assert!(
        topic_stdout.contains("3f636c69656e743d6100"),
        "Topic echo was not returned to its connection"
    );
    assert!(
        !movement_stdout.contains("3f636c69656e743d6100"),
        "Topic echo leaked to the other connection"
    );
    assert!(
        movement_stdout.matches("type=0x0084").count() >= 3,
        "movement client missed browser update/close transitions"
    );
    assert!(
        movement_stdout.matches("type=0x006d").count() >= 3,
        "movement client missed sound update/stop transitions"
    );
    assert!(movement_stdout.contains("type=0x00f0"));
    assert!(movement_stdout.matches("type=0x0008").count() >= 3);
    assert!(movement_stdout.matches("type=0x0007").count() >= 3);
    assert!(movement_stdout.matches("type=0x006a").count() >= 3);
    assert_eq!(
        topic_stdout.matches("type=0x0084").count(),
        1,
        "movement-triggered browser state leaked to topic client"
    );

    let verb_address = address_text;
    let verb_output = verb_path.clone();
    let verb = tokio::task::spawn_blocking(move || {
        client(
            &[
                &verb_address,
                "--invoke-verb",
                "0",
                "--invoke-payload-hex",
                "02000000020000000000",
            ],
            &verb_output,
        )
    })
    .await
    .unwrap();
    let reconnect_stdout = assert_ss13_stream(&verb);
    assert_eq!(reconnect_stdout.matches("type=0x0007").count(), 1);
    assert_eq!(reconnect_stdout.matches("type=0x0008").count(), 1);
    assert_eq!(reconnect_stdout.matches("type=0x006a").count(), 1);
    assert_eq!(reconnect_stdout.matches("type=0x0084").count(), 1);
    assert_eq!(reconnect_stdout.matches("type=0x006d").count(), 1);
    assert!(!reconnect_stdout.contains("type=0x00f0"));

    let expected = include_bytes!("../../../fixtures/byond-516/probe-resource-v5.txt");
    for path in [&topic_path, &movement_path, &verb_path] {
        assert_eq!(std::fs::read(path).unwrap(), expected);
        std::fs::remove_file(path).unwrap();
    }

    for (name, kind, payload, acknowledgement) in [
        (
            "verb_text",
            "0x0002",
            "02000300020000000001025465737400",
            "verb:3:1",
        ),
        (
            "verb_number",
            "0x0002",
            "02000400020000000001010000f642",
            "verb:4:1",
        ),
        (
            "verb_multiple",
            "0x0002",
            "02000900020000000002027800010000f642",
            "verb:9:2",
        ),
        (
            "mouse_click",
            "0x0002",
            "0300aabb030102030402033412ffff746172676574000269636f6e2d783d372669636f6e2d793d313100",
            "mouse:Click:2",
        ),
        (
            "mouse_drag",
            "0x0002",
            "0800aabb08000000000202000200",
            "mouse:Drag:2",
        ),
        ("stat_selection", "0x006b", "020007446562756700", "stat:2:7"),
        (
            "prompt_reply",
            "0x0062",
            "026d61747269782d746578740078563412",
            "prompt:305419896",
        ),
        ("alert_reply", "0x0092", "040302014f6b00", "alert:16909060"),
    ] {
        exercise_input(
            &address.to_string(),
            &base,
            name,
            kind,
            payload,
            acknowledgement,
        );
    }

    for (name, extra, acknowledgement) in [
        (
            "fragmented",
            vec![
                "--send-type",
                "0x0002",
                "--send-payload-hex",
                "02000300020000000001026672616700",
                "--fragment-send-at",
                "5",
            ],
            "verb:3:1",
        ),
        (
            "coalesced",
            vec![
                "--send-type",
                "0x0002",
                "--send-payload-hex",
                "0800aabb08000000000202000200",
                "--coalesce-resource-request",
            ],
            "mouse:Drag:2",
        ),
    ] {
        let path = base.with_extension(format!("{name}.bin"));
        let output = client_extra(&address.to_string(), &extra, &path);
        let stdout = assert_ss13_stream(&output);
        assert!(stdout.contains(&hex::encode(acknowledgement)));
        assert_eq!(std::fs::read(&path).unwrap(), expected);
        std::fs::remove_file(path).unwrap();
    }

    let adversarial = [
        (
            "checksum",
            vec![
                "--send-type",
                "0x0002",
                "--send-payload-hex",
                "02000300020000000000",
                "--corrupt-send-checksum",
            ],
        ),
        (
            "sequence",
            vec![
                "--send-type",
                "0x0002",
                "--send-payload-hex",
                "02000300020000000000",
                "--send-sequence-offset",
                "1",
            ],
        ),
        (
            "malformed_ui",
            vec!["--send-type", "0x0062", "--send-payload-hex", "02"],
        ),
        (
            "malformed_resource",
            vec!["--send-type", "0x009f", "--send-payload-hex", "00"],
        ),
    ];
    let mut bad_tasks = Vec::new();
    for (name, extra) in adversarial {
        let bad_address = address.to_string();
        let path = base.with_extension(format!("{name}.bin"));
        bad_tasks.push(tokio::task::spawn_blocking(move || {
            let output = client_extra(&bad_address, &extra, &path);
            (output, path)
        }));
    }
    let healthy_path = base.with_extension("concurrent_healthy.bin");
    let healthy_address = address.to_string();
    let healthy_output = healthy_path.clone();
    let healthy = tokio::task::spawn_blocking(move || {
        client(
            &[
                &healthy_address,
                "--send-type",
                "0x0002",
                "--send-payload-hex",
                "02000300020000000001026865616c74687900",
            ],
            &healthy_output,
        )
    });
    for task in bad_tasks {
        let (output, path) = task.await.unwrap();
        assert!(!output.status.success());
        assert!(!path.exists());
    }
    let healthy = healthy.await.unwrap();
    let healthy_stdout = assert_ss13_stream(&healthy);
    assert!(healthy_stdout.contains(&hex::encode("verb:3:1")));
    assert_eq!(std::fs::read(&healthy_path).unwrap(), expected);
    std::fs::remove_file(healthy_path).unwrap();

    let malformed_path = base.with_extension("malformed.bin");
    let malformed = client(
        &[
            &address.to_string(),
            "--send-type",
            "0x0002",
            "--send-payload-hex",
            "020003",
        ],
        &malformed_path,
    );
    assert!(!malformed.status.success());
    assert!(!malformed_path.exists());

    // A rejected malformed connection must not poison the server or retain
    // partial action state for the next session.
    let recovery_path = base.with_extension("recovery.bin");
    let recovery = client(
        &[
            &address.to_string(),
            "--send-type",
            "0x0002",
            "--send-payload-hex",
            "02000300020000000001026f6b00",
        ],
        &recovery_path,
    );
    let recovery_stdout = assert_ss13_stream(&recovery);
    assert!(recovery_stdout.contains(&hex::encode("verb:3:1")));
    assert_eq!(std::fs::read(&recovery_path).unwrap(), expected);
    std::fs::remove_file(recovery_path).unwrap();
    server.abort();
}

#[tokio::test(flavor = "multi_thread", worker_threads = 8)]
async fn bounded_multi_client_churn_cleans_up_sessions_and_resources() {
    let reserved = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = reserved.local_addr().unwrap();
    drop(reserved);
    let server = tokio::spawn(rustydream_server::serve(address));
    tokio::time::sleep(Duration::from_millis(100)).await;

    let base = std::env::temp_dir().join(format!("rustydream-churn-{}", std::process::id()));
    let mut tasks = Vec::new();
    for index in 0..15 {
        let output = base.with_extension(format!("wave1-{index}.bin"));
        let args = match index % 5 {
            0 => vec![
                "--send-type".into(),
                "0x0081".into(),
                "--send-payload-hex".into(),
                hex::encode(format!("?soak={index}\0")),
            ],
            1 => vec![
                "--send-type".into(),
                "0x0002".into(),
                "--send-payload-hex".into(),
                "0000040000ffff000000".into(),
            ],
            2 => vec![
                "--send-type".into(),
                "0x0002".into(),
                "--send-payload-hex".into(),
                "0200030002000000000102736f616b00".into(),
            ],
            3 if index == 8 => vec![
                "--send-type".into(),
                "0x0002".into(),
                "--send-payload-hex".into(),
                "02000300020000000000".into(),
                "--corrupt-send-checksum".into(),
            ],
            3 if index == 13 => vec![
                "--send-type".into(),
                "0x009f".into(),
                "--send-payload-hex".into(),
                "00".into(),
            ],
            3 => vec![
                "--send-type".into(),
                "0x0002".into(),
                "--send-payload-hex".into(),
                "02000300020000000000".into(),
                "--send-sequence-offset".into(),
                "1".into(),
            ],
            _ => vec!["--max-download-parts".into(), "0".into()],
        };
        let address = address.to_string();
        let task_output = output.clone();
        tasks.push((
            index,
            output,
            tokio::task::spawn_blocking(move || client_owned(address, args, task_output)),
        ));
    }

    let expected = include_bytes!("../../../fixtures/byond-516/probe-resource-v5.txt");
    let mut topic_outputs = Vec::new();
    for (index, path, task) in tasks {
        let output = task.await.unwrap();
        if index % 5 == 3 {
            assert!(
                !output.status.success(),
                "adversarial client {index} survived"
            );
            assert!(!path.exists());
            continue;
        }
        assert!(
            output.status.success(),
            "client {index}: {}",
            String::from_utf8_lossy(&output.stderr)
        );
        if index % 5 == 4 {
            assert_eq!(std::fs::read(&path).unwrap(), b"");
        } else {
            assert_eq!(std::fs::read(&path).unwrap(), expected);
        }
        if index % 5 == 0 {
            topic_outputs.push((index, String::from_utf8(output.stdout).unwrap()));
        }
        std::fs::remove_file(path).unwrap();
    }
    for (index, stdout) in &topic_outputs {
        assert!(stdout.contains(&hex::encode(format!("?soak={index}\0"))));
        for (other, _) in &topic_outputs {
            if other != index {
                assert!(!stdout.contains(&hex::encode(format!("?soak={other}\0"))));
            }
        }
    }

    // A second wave reuses no connection state: each fresh handshake starts
    // at its own negotiated sequence and independently serves the resource.
    let mut reconnects = Vec::new();
    for index in 0..8 {
        let path = base.with_extension(format!("wave2-{index}.bin"));
        let address = address.to_string();
        let task_path = path.clone();
        reconnects.push((
            path,
            tokio::task::spawn_blocking(move || {
                client_owned(
                    address,
                    vec![
                        "--send-type".into(),
                        "0x0002".into(),
                        "--send-payload-hex".into(),
                        "0200030002000000000102726500".into(),
                    ],
                    task_path,
                )
            }),
        ));
    }
    for (path, task) in reconnects {
        let output = task.await.unwrap();
        assert_ss13_stream(&output);
        assert_eq!(std::fs::read(&path).unwrap(), expected);
        std::fs::remove_file(path).unwrap();
    }
    server.abort();
}

#[tokio::test(flavor = "multi_thread", worker_threads = 6)]
async fn concurrent_multipart_resources_restart_after_interruption() {
    let reserved = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = reserved.local_addr().unwrap();
    drop(reserved);
    let server = tokio::spawn(rustydream_server::serve(address));
    tokio::time::sleep(Duration::from_millis(100)).await;

    let base = std::env::temp_dir().join(format!("rustydream-multipart-{}", std::process::id()));
    let small_path = base.with_extension("small.bin");
    let large_path = base.with_extension("large.bin");
    let interrupted_path = base.with_extension("interrupted.bin");
    let address_text = address.to_string();

    let small = {
        let address = address_text.clone();
        let path = small_path.clone();
        tokio::task::spawn_blocking(move || {
            client_extra(
                &address,
                &[
                    "--send-type",
                    "0x0081",
                    "--send-payload-hex",
                    "3f7265736f757263653d736d616c6c00",
                ],
                &path,
            )
        })
    };
    let large = {
        let address = address_text.clone();
        let path = large_path.clone();
        tokio::task::spawn_blocking(move || {
            client_extra(
                &address,
                &[
                    "--readiness-word",
                    "1",
                    "--request-resource",
                    "0x7d2e5167",
                    "--interleave-type",
                    "0x0002",
                    "--interleave-payload-hex",
                    "0000040000ffff000000",
                ],
                &path,
            )
        })
    };
    let interrupted = {
        let address = address_text.clone();
        let path = interrupted_path.clone();
        tokio::task::spawn_blocking(move || {
            client_extra(
                &address,
                &[
                    "--readiness-word",
                    "1",
                    "--request-resource",
                    "0x7d2e5167",
                    "--max-download-parts",
                    "1",
                    "--interleave-type",
                    "0x0081",
                    "--interleave-payload-hex",
                    "3f696e74657272757074656400",
                ],
                &path,
            )
        })
    };
    let (small, large, interrupted) = tokio::join!(small, large, interrupted);
    let small = small.unwrap();
    let large = large.unwrap();
    let interrupted = interrupted.unwrap();
    assert!(small.status.success());
    assert!(
        large.status.success(),
        "{}",
        String::from_utf8_lossy(&large.stderr)
    );
    assert!(interrupted.status.success());
    assert_eq!(
        std::fs::read(&small_path).unwrap(),
        include_bytes!("../../../fixtures/byond-516/probe-resource-v5.txt")
    );
    let large_bytes = std::fs::read(&large_path).unwrap();
    let interrupted_bytes = std::fs::read(&interrupted_path).unwrap();
    assert!(large_bytes.len() > 0x7fe00);
    assert_eq!(interrupted_bytes, large_bytes[..0x7fe00]);
    let large_stdout = String::from_utf8(large.stdout).unwrap();
    assert!(large_stdout.contains("transfer id=0x7d2ea0a0"));
    assert!(large_stdout.matches("type=0x00a7").count() >= 2);

    // A new socket requests the advertised id again, receives the same
    // metadata transfer id, restarts at part one, and reconstructs exact bytes.
    let restarted_path = base.with_extension("restarted.bin");
    let restarted = client_extra(
        &address_text,
        &[
            "--readiness-word",
            "1",
            "--request-resource",
            "0x7d2e5167",
            "--interleave-type",
            "0x0002",
            "--interleave-payload-hex",
            "02000300020000000001027265737461727400",
        ],
        &restarted_path,
    );
    assert!(
        restarted.status.success(),
        "{}",
        String::from_utf8_lossy(&restarted.stderr)
    );
    let restarted_stdout = String::from_utf8(restarted.stdout).unwrap();
    assert!(restarted_stdout.contains("transfer id=0x7d2ea0a0"));
    assert_eq!(std::fs::read(&restarted_path).unwrap(), large_bytes);

    for path in [small_path, large_path, interrupted_path, restarted_path] {
        std::fs::remove_file(path).unwrap();
    }
    server.abort();
}

#[tokio::test(flavor = "multi_thread", worker_threads = 8)]
async fn teardown_at_every_phase_releases_connection_tasks_before_reconnect() {
    let reserved = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = reserved.local_addr().unwrap();
    drop(reserved);
    let metrics = Arc::new(rustydream_server::ServerConnectionMetrics::default());
    let server = tokio::spawn(rustydream_server::serve_with_metrics(
        address,
        Arc::clone(&metrics),
    ));
    tokio::time::sleep(Duration::from_millis(100)).await;
    let base = std::env::temp_dir().join(format!("rustydream-teardown-{}", std::process::id()));

    let cases = [
        ("phase1", vec!["--half-close-after", "phase1"]),
        ("phase2", vec!["--half-close-after", "phase2"]),
        (
            "initialization",
            vec!["--half-close-after", "initialization"],
        ),
        ("readiness", vec!["--half-close-after", "readiness"]),
        ("metadata", vec!["--half-close-after", "metadata"]),
        (
            "part",
            vec![
                "--readiness-word",
                "1",
                "--request-resource",
                "0x7d2e5167",
                "--half-close-after",
                "part",
                "--half-close-part",
                "1",
            ],
        ),
        (
            "reset",
            vec![
                "--send-type",
                "0x0002",
                "--send-payload-hex",
                "02000300020000000000",
                "--corrupt-send-checksum",
            ],
        ),
    ];
    let mut teardown_tasks = Vec::new();
    for (name, args) in cases {
        let address = address.to_string();
        let path = base.with_extension(format!("{name}.bin"));
        let task_path = path.clone();
        teardown_tasks.push((
            path,
            tokio::task::spawn_blocking(move || client_extra(&address, &args, &task_path)),
        ));
    }
    let healthy_path = base.with_extension("healthy.bin");
    let healthy_address = address.to_string();
    let healthy_task_path = healthy_path.clone();
    let healthy = tokio::task::spawn_blocking(move || {
        client_extra(
            &healthy_address,
            &[
                "--send-type",
                "0x0081",
                "--send-payload-hex",
                "3f74656172646f776e2d6865616c74687900",
            ],
            &healthy_task_path,
        )
    });
    for (path, task) in teardown_tasks {
        let output = task.await.unwrap();
        if path.to_string_lossy().contains(".reset.bin") {
            assert!(!output.status.success());
        } else {
            assert!(
                output.status.success(),
                "{}",
                String::from_utf8_lossy(&output.stderr)
            );
        }
        if path.exists() {
            std::fs::remove_file(path).unwrap();
        }
    }
    let healthy = healthy.await.unwrap();
    assert_ss13_stream(&healthy);
    assert_eq!(
        std::fs::read(&healthy_path).unwrap(),
        include_bytes!("../../../fixtures/byond-516/probe-resource-v5.txt")
    );
    std::fs::remove_file(healthy_path).unwrap();

    tokio::time::timeout(Duration::from_secs(3), async {
        loop {
            if metrics.snapshot().0 == 0 {
                break;
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    })
    .await
    .expect("connection tasks leaked after half-close");
    let (active, started, completed) = metrics.snapshot();
    assert_eq!(active, 0);
    assert_eq!(started, 8);
    assert_eq!(completed, started);

    let mut reconnects = Vec::new();
    for index in 0..6 {
        let address = address.to_string();
        let path = base.with_extension(format!("reconnect-{index}.bin"));
        let task_path = path.clone();
        reconnects.push((
            path,
            tokio::task::spawn_blocking(move || client_extra(&address, &[], &task_path)),
        ));
    }
    for (path, task) in reconnects {
        let output = task.await.unwrap();
        assert_ss13_stream(&output);
        std::fs::remove_file(path).unwrap();
    }
    tokio::time::timeout(Duration::from_secs(3), async {
        while metrics.snapshot().0 != 0 {
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    })
    .await
    .expect("reconnect tasks leaked");
    let (active, started, completed) = metrics.snapshot();
    assert_eq!((active, started, completed), (0, 14, 14));
    server.abort();
}

#[tokio::test(flavor = "multi_thread", worker_threads = 6)]
async fn partial_frame_clients_time_out_without_blocking_multipart_peer() {
    use std::io::Write as _;

    let reserved = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = reserved.local_addr().unwrap();
    drop(reserved);
    let metrics = Arc::new(rustydream_server::ServerConnectionMetrics::default());
    let server = tokio::spawn(rustydream_server::serve_with_metrics(
        address,
        Arc::clone(&metrics),
    ));
    tokio::time::sleep(Duration::from_millis(100)).await;
    let base = std::env::temp_dir().join(format!("rustydream-slow-{}", std::process::id()));

    let raw_address = address;
    let partial_handshake = tokio::task::spawn_blocking(move || {
        let mut stream = std::net::TcpStream::connect(raw_address).unwrap();
        stream.write_all(&[0, 1]).unwrap();
        std::thread::sleep(Duration::from_secs(4));
    });
    let mut partials = Vec::new();
    for (name, bytes) in [("header", "2"), ("body", "10")] {
        let address = address.to_string();
        let path = base.with_extension(format!("{name}.bin"));
        let task_path = path.clone();
        partials.push((
            path,
            tokio::task::spawn_blocking(move || {
                client_extra(
                    &address,
                    &[
                        "--send-type",
                        "0x0002",
                        "--send-payload-hex",
                        "0200030002000000000102736c6f7700",
                        "--partial-send-bytes",
                        bytes,
                    ],
                    &task_path,
                )
            }),
        ));
    }
    let mut stalled = Vec::new();
    for index in 0..3 {
        let address = address.to_string();
        let path = base.with_extension(format!("stalled-{index}.bin"));
        let task_path = path.clone();
        stalled.push((
            path,
            tokio::task::spawn_blocking(move || {
                client_extra(
                    &address,
                    &[
                        "--readiness-word",
                        "1",
                        "--request-resource",
                        "0x7d2e5167",
                        "--stall-after-part-request",
                        "1",
                    ],
                    &task_path,
                )
            }),
        ));
    }
    let healthy_path = base.with_extension("healthy-large.bin");
    let healthy_address = address.to_string();
    let healthy_task_path = healthy_path.clone();
    let healthy = tokio::task::spawn_blocking(move || {
        client_extra(
            &healthy_address,
            &["--readiness-word", "1", "--request-resource", "0x7d2e5167"],
            &healthy_task_path,
        )
    });

    let healthy = healthy.await.unwrap();
    assert!(
        healthy.status.success(),
        "{}",
        String::from_utf8_lossy(&healthy.stderr)
    );
    assert!(std::fs::metadata(&healthy_path).unwrap().len() > 0x7fe00);
    std::fs::remove_file(healthy_path).unwrap();
    for (path, task) in partials {
        let output = task.await.unwrap();
        assert!(!output.status.success());
        assert!(!path.exists());
    }
    for (path, task) in stalled {
        let output = task.await.unwrap();
        assert!(output.status.success());
        assert!(!path.exists());
    }
    tokio::time::timeout(Duration::from_secs(5), async {
        while metrics.snapshot().0 != 0 {
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    })
    .await
    .expect("partial-frame connection tasks exceeded progress deadline");
    partial_handshake.await.unwrap();
    let (active, started, completed) = metrics.snapshot();
    assert_eq!((active, started, completed), (0, 7, 7));
    server.abort();
}

#[tokio::test(flavor = "multi_thread", worker_threads = 8)]
async fn deterministic_client_selector_mutations_follow_failure_policy() {
    let reserved = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = reserved.local_addr().unwrap();
    drop(reserved);
    let metrics = Arc::new(rustydream_server::ServerConnectionMetrics::default());
    let server = tokio::spawn(rustydream_server::serve_with_metrics(
        address,
        Arc::clone(&metrics),
    ));
    tokio::time::sleep(Duration::from_millis(100)).await;
    let base = std::env::temp_dir().join(format!("rustydream-mutations-{}", std::process::id()));

    // Active selectors with bounded truncation/count/terminator mutations
    // decode far enough to exercise their real dispatcher, then fail.
    let cases = [
        ("quit", "0x0000", "00", true, vec![]),
        ("command", "0x0002", "020003", true, vec![]),
        ("view_ready", "0x000b", "00", true, vec![]),
        ("input_state", "0x000d", "00", false, vec![]),
        ("init_ack", "0x0019", "00", false, vec![]),
        ("phase_one", "0x001a", "00", false, vec![]),
        ("resource_select", "0x003c", "00", true, vec![]),
        ("prompt", "0x0062", "02", true, vec![]),
        ("stat", "0x006b", "00", true, vec![]),
        ("topic", "0x0081", "3f", true, vec![]),
        ("alert", "0x0092", "00000000", true, vec![]),
        ("resource", "0x009f", "00", true, vec![]),
        ("phase_two", "0x00b7", "00", false, vec![]),
        (
            "checksum",
            "0x0002",
            "02000300020000000000",
            true,
            vec!["--corrupt-send-checksum"],
        ),
        (
            "sequence",
            "0x0002",
            "02000300020000000000",
            false,
            vec!["--send-sequence-offset", "1"],
        ),
    ];
    let mut mutations = Vec::new();
    for (name, kind, payload, expects_disconnect, extra) in cases {
        let address = address.to_string();
        let path = base.with_extension(format!("{name}.bin"));
        let task_path = path.clone();
        let mut args = vec![
            "--send-type".to_owned(),
            kind.to_owned(),
            "--send-payload-hex".to_owned(),
            payload.to_owned(),
        ];
        args.extend(extra.into_iter().map(str::to_owned));
        mutations.push((
            name,
            expects_disconnect,
            path,
            tokio::task::spawn_blocking(move || client_owned(address, args, task_path)),
        ));
    }
    for (name, args) in [
        (
            "phase1_truncated",
            vec!["--phase-one-payload-hex".into(), "00".into()],
        ),
        (
            "phase2_wrong_selector",
            vec!["--phase-two-type".into(), "0x0002".into()],
        ),
    ] {
        let address = address.to_string();
        let path = base.with_extension(format!("{name}.bin"));
        let task_path = path.clone();
        mutations.push((
            name,
            true,
            path,
            tokio::task::spawn_blocking(move || client_owned(address, args, task_path)),
        ));
    }

    // Initialization itself intentionally tolerates opaque view/input/ack
    // bodies. Mutated canonical bodies must still reach exact resource bytes.
    let tolerant_path = base.with_extension("tolerant-init.bin");
    let tolerant_address = address.to_string();
    let tolerant_task_path = tolerant_path.clone();
    let tolerant = tokio::task::spawn_blocking(move || {
        client_extra(
            &tolerant_address,
            &[
                "--view-payload-hex",
                "ff",
                "--input-payload-hex",
                "8055",
                "--ack-payload-hex",
                "deadbeef",
            ],
            &tolerant_task_path,
        )
    });
    let healthy_path = base.with_extension("healthy.bin");
    let healthy_address = address.to_string();
    let healthy_task_path = healthy_path.clone();
    let healthy = tokio::task::spawn_blocking(move || {
        client_extra(&healthy_address, &[], &healthy_task_path)
    });

    for (name, expects_disconnect, path, task) in mutations {
        let output = task.await.unwrap();
        assert!(!output.status.success(), "mutation {name} survived");
        let stdout = String::from_utf8(output.stdout).unwrap();
        assert_eq!(
            stdout.contains("type=0x0000"),
            expects_disconnect,
            "wrong failure disposition for {name}:\n{stdout}"
        );
        assert!(!path.exists());
    }
    let expected = include_bytes!("../../../fixtures/byond-516/probe-resource-v5.txt");
    for (path, output) in [
        (tolerant_path, tolerant.await.unwrap()),
        (healthy_path, healthy.await.unwrap()),
    ] {
        assert_ss13_stream(&output);
        assert_eq!(std::fs::read(&path).unwrap(), expected);
        std::fs::remove_file(path).unwrap();
    }
    tokio::time::timeout(Duration::from_secs(3), async {
        while metrics.snapshot().0 != 0 {
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    })
    .await
    .expect("mutation connection task leaked");
    let (active, started, completed) = metrics.snapshot();
    assert_eq!((active, started, completed), (0, 19, 19));
    server.abort();
}
