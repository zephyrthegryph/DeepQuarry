use std::{fs, path::PathBuf};

use rustydream_conformance::{
    Capture, Direction, DispatchCoverage, StatefulDispatchCoverage, TransportChunk,
    target_selector_coverage,
};
use rustydream_protocol::{
    resources::encode_large_server_frame,
    transport::{
        RunsubState, add_server_key_contribution, decode_interactive_client_handshake,
        decode_interactive_server_handshake_plaintext, recover_interactive_key,
    },
};

fn official_captures() -> Vec<PathBuf> {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../captures");
    let mut paths: Vec<_> = fs::read_dir(root)
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .filter(|path| {
            path.file_name()
                .and_then(|name| name.to_str())
                .is_some_and(|name| {
                    name.starts_with("official-516.1687-") && name.ends_with(".json")
                })
        })
        .collect();
    paths.sort();
    paths
}

#[test]
fn every_official_capture_decrypts_and_dispatches() {
    let paths = official_captures();
    assert_eq!(
        paths.len(),
        17,
        "update the audited corpus count intentionally"
    );

    let mut total_frames = 0;
    for path in paths {
        let bytes = fs::read(&path).unwrap();
        let capture: Capture = serde_json::from_slice(&bytes).unwrap();
        let report = capture
            .replay_516_1687()
            .unwrap_or_else(|error| panic!("{}: {error}", path.display()));
        assert_eq!(report.client_version, 516, "{}", path.display());
        assert_eq!(report.client_minor_version, 1687, "{}", path.display());
        assert_eq!(report.server_version, 516, "{}", path.display());
        assert!(
            report
                .frames
                .iter()
                .any(|frame| frame.direction == Direction::ClientToServer)
        );
        assert_eq!(
            report.stateful_context_frames,
            report.stateful_semantic_frames + report.stateful_rejected_frames,
            "{}",
            path.display()
        );
        assert_eq!(report.stateful_context_frames, 2, "{}", path.display());
        assert_eq!(report.stateful_semantic_frames, 2, "{}", path.display());
        assert_eq!(report.stateful_rejected_frames, 0, "{}", path.display());
        for frame in report
            .frames
            .iter()
            .filter(|frame| frame.dispatch == DispatchCoverage::ContextRequired)
        {
            assert!(
                frame.stateful_dispatch.is_some(),
                "{}: {frame:?}",
                path.display()
            );
        }
        assert!(
            report
                .frames
                .iter()
                .any(|frame| frame.direction == Direction::ServerToClient)
        );
        assert!(
            report
                .frames
                .iter()
                .all(|frame| frame.dispatch != DispatchCoverage::Unknown),
            "{} contains unknown packet IDs: {:?}",
            path.display(),
            report.unresolved_frames().collect::<Vec<_>>()
        );
        total_frames += report.frames.len();
    }
    assert!(
        total_frames >= 400,
        "unexpectedly small replay corpus: {total_frames}"
    );
}

#[test]
fn coverage_report_counts_packet_families() {
    let capture: Capture = serde_json::from_slice(
        &fs::read(
            PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                .join("../../captures/official-516.1687-interactive-matrix.json"),
        )
        .unwrap(),
    )
    .unwrap();
    let report = capture.replay_516_1687().unwrap();
    let counts = report.packet_counts();
    assert_eq!(counts.get(&(Direction::ClientToServer, 0x0001)), Some(&1));
    assert_eq!(counts.get(&(Direction::ServerToClient, 0x0001)), Some(&1));
    assert_eq!(counts.get(&(Direction::ClientToServer, 0x001a)), Some(&1));
    assert!(counts.contains_key(&(Direction::ServerToClient, 0x003b)));
    assert_eq!(report.stateful_world_dimensions, Some([5, 5, 1]));
    assert!(report.stateful_context_frames > 0);
    assert!(report.stateful_semantic_frames > 0);
    assert!(report.frames.iter().any(|frame| {
        frame.packet_type == 0x0020
            && frame.dispatch == DispatchCoverage::Typed
            && frame.stateful_dispatch == Some(StatefulDispatchCoverage::Typed)
    }));
}

#[test]
fn aggregate_coverage_reports_observation_and_semantic_gaps_separately() {
    let reports = official_captures()
        .into_iter()
        .map(|path| {
            let capture: Capture = serde_json::from_slice(&fs::read(path).unwrap()).unwrap();
            capture.replay_516_1687().unwrap()
        })
        .collect::<Vec<_>>();
    assert!(reports.iter().all(|report| {
        report
            .frames
            .iter()
            .all(|frame| frame.dispatch != DispatchCoverage::Unknown)
    }));
    assert!(
        reports
            .iter()
            .flat_map(|report| &report.frames)
            .all(|frame| frame.transport_envelope.is_none()),
        "the retained corpus must not gain extended-envelope evidence silently"
    );
    let coverage = target_selector_coverage(&reports);
    assert_eq!(coverage.target_selector_count, 54);
    assert_eq!(coverage.observed_target_selector_count, 42);
    assert!(coverage.observed_target_selector_count < coverage.target_selector_count);
    assert!(!coverage.unobserved_target_selectors.is_empty());
    assert!(!coverage.unobserved_target_selectors.iter().any(|gap| {
        gap.packet_type == 0x0001
            && matches!(
                gap.direction,
                Direction::ClientToServer | Direction::ServerToClient
            )
    }));
    assert!(
        coverage
            .unobserved_target_selectors
            .iter()
            .any(|gap| gap.packet_type == 0x006d && gap.direction == Direction::ServerToClient)
    );
    assert!(
        coverage
            .unobserved_target_selectors
            .iter()
            .any(|gap| { gap.packet_type == 0x00a0 && gap.direction == Direction::ServerToClient })
    );
    assert_eq!(coverage.semantic_evidence_gaps.len(), 3);
    assert!(coverage.semantic_evidence_gaps.iter().all(|gap| {
        gap.direction == Direction::ClientToServer
            && matches!(gap.packet_type, 0x000c | 0x0073 | 0x0077)
    }));
    assert!(
        !coverage
            .semantic_evidence_gaps
            .iter()
            .any(|gap| gap.packet_type == 0x00a0)
    );
    let json = serde_json::to_value(&coverage).unwrap();
    assert!(json["unobserved_target_selectors"].is_array());
    assert!(json["semantic_evidence_gaps"].is_array());
}

#[test]
fn mouse_matrix_capture_contains_no_mouse_command_evidence() {
    let capture: Capture = serde_json::from_slice(
        &fs::read(
            PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                .join("../../captures/official-516.1687-mouse-matrix.json"),
        )
        .unwrap(),
    )
    .unwrap();
    let report = capture.replay_516_1687().unwrap();
    assert_eq!(
        report
            .packet_counts()
            .get(&(Direction::ClientToServer, 0x0002)),
        None,
        "the named fixture rendered no objects and captured no mouse commands"
    );
}

#[test]
fn replay_tracks_extended_outer_selector_split_across_capture_chunks() {
    let mut capture: Capture = serde_json::from_slice(
        &fs::read(
            PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                .join("../../captures/official-516.1687-interactive-matrix.json"),
        )
        .unwrap(),
    )
    .unwrap();
    let client = capture
        .directional_bytes(Direction::ClientToServer)
        .unwrap();
    let server = capture
        .directional_bytes(Direction::ServerToClient)
        .unwrap();
    let (hello, _) = decode_interactive_client_handshake(&client).unwrap();
    let initial_key = recover_interactive_key(
        hello.encryption_key_modified,
        hello.minimum_version,
        hello.byond_version,
    );
    let server_hello_len = u16::from_be_bytes([server[2], server[3]]) as usize;
    let mut cipher = RunsubState::new(initial_key, 0);
    let plaintext = cipher
        .decrypt_message(&server[4..4 + server_hello_len])
        .unwrap();
    let server_hello = decode_interactive_server_handshake_plaintext(&plaintext).unwrap();
    let session_key = add_server_key_contribution(initial_key, server_hello.key_contribution);

    // A valid duplicated 50 ms tick interval, carried through the extended
    // envelope even though this small payload would ordinarily use 16-bit framing.
    let extended = encode_large_server_frame(0x0037, &[0, 0, 0, 50], session_key).unwrap();
    let next_sequence = capture.chunks.last().unwrap().sequence + 1;
    capture.chunks.extend([
        TransportChunk {
            sequence: next_sequence,
            unix_time_ns: 0,
            direction: Direction::ServerToClient,
            bytes_hex: hex::encode(&extended[..1]),
        },
        TransportChunk {
            sequence: next_sequence + 1,
            unix_time_ns: 1,
            direction: Direction::ServerToClient,
            bytes_hex: hex::encode(&extended[1..]),
        },
    ]);

    let report = capture.replay_516_1687().unwrap();
    assert!(report.frames.iter().any(|frame| {
        frame.packet_type == 0x0037
            && frame.transport_envelope == Some(0x00a0)
            && frame.dispatch == DispatchCoverage::Typed
    }));
    assert_eq!(
        report
            .packet_counts()
            .get(&(Direction::ServerToClient, 0x00a0)),
        Some(&1)
    );
}
