use std::{collections::BTreeSet, fs, path::PathBuf};

use rustydream_conformance::{
    Capture, CoverageAxis, Direction, GoldenVectorProvenance, selector_coverage_matrix,
};
use rustydream_protocol::resources::decode_large_server_frame_header;

fn official_reports(workspace: &std::path::Path) -> Vec<rustydream_conformance::ReplayReport> {
    fs::read_dir(workspace.join("captures"))
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .filter(|path| {
            path.file_name()
                .and_then(|name| name.to_str())
                .is_some_and(|name| {
                    name.starts_with("official-516.1687-") && name.ends_with(".json")
                })
        })
        .map(|path| {
            let capture: Capture = serde_json::from_slice(&fs::read(path).unwrap()).unwrap();
            capture.replay_516_1687().unwrap()
        })
        .collect()
}

#[test]
fn requested_selector_vectors_are_not_misattributed_to_the_official_corpus() {
    let workspace = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");
    let manifest: serde_json::Value = serde_json::from_slice(
        &fs::read(workspace.join("docs/selector-evidence-manifest-516.1687.json")).unwrap(),
    )
    .unwrap();
    let entries = manifest["selectors"].as_array().unwrap();
    assert_eq!(entries.len(), 8);
    let retained_headless = entries
        .iter()
        .filter(|entry| !entry["raw_capture"].is_null())
        .map(|entry| entry["selector"].as_str().unwrap())
        .collect::<BTreeSet<_>>();
    assert_eq!(
        retained_headless,
        BTreeSet::from(["0x0033", "0x0034", "0x00a7", "0x00a8"])
    );

    let requested = entries
        .iter()
        .map(|entry| {
            let direction = match entry["direction"].as_str().unwrap() {
                "client_to_server" => Direction::ClientToServer,
                "server_to_client" => Direction::ServerToClient,
                value => panic!("unknown manifest direction {value}"),
            };
            let selector = u16::from_str_radix(
                entry["selector"].as_str().unwrap().trim_start_matches("0x"),
                16,
            )
            .unwrap();
            (direction, selector)
        })
        .collect::<BTreeSet<_>>();
    assert_eq!(requested.len(), entries.len());

    for selector in ["0x006b", "0x0081"] {
        let entry = entries
            .iter()
            .find(|entry| entry["selector"] == selector)
            .unwrap();
        assert_eq!(entry["official_non_gui_producer"], false);
        assert!(entry["official_producer"].as_str().is_some_and(|value| {
            value.contains("byondcore.dll") && value.contains("VA 0x100")
        }));
    }

    let captures = fs::read_dir(workspace.join("captures")).unwrap();
    for path in captures.map(|entry| entry.unwrap().path()).filter(|path| {
        path.file_name()
            .and_then(|name| name.to_str())
            .is_some_and(|name| name.starts_with("official-516.1687-") && name.ends_with(".json"))
    }) {
        let capture: Capture = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
        let report = capture.replay_516_1687().unwrap();
        for frame in report.frames {
            assert!(
                !requested.contains(&(frame.direction, frame.packet_type)),
                "{} unexpectedly supplies authoritative selector evidence for {:?} {:#06x}; update the manifest",
                path.display(),
                frame.direction,
                frame.packet_type
            );
        }
    }
}

#[test]
fn executable_matrix_covers_inventory_without_upgrading_missing_raw_evidence() {
    let workspace = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");
    let matrix = selector_coverage_matrix(&official_reports(&workspace));
    assert_eq!(matrix.target_selector_count, 54);
    assert_eq!(matrix.selectors.len(), 54);
    assert_eq!(matrix.decoder_deficits, 0);
    assert_eq!(matrix.encoder_deficits, 0);
    assert_eq!(matrix.state_semantics_deficits, 0);
    assert_eq!(matrix.golden_vector_deficits, 3);
    assert_eq!(matrix.raw_capture_deficits, 5);
    assert!(matrix.selectors.iter().all(|row| {
        row.decoder == CoverageAxis::Covered
            && row.encoder != CoverageAxis::Missing
            && row.state_semantics != CoverageAxis::Missing
    }));
    let golden_deficits = matrix
        .selectors
        .iter()
        .filter(|row| row.golden_vector_provenance == GoldenVectorProvenance::Missing)
        .map(|row| (row.direction, row.packet_type))
        .collect::<BTreeSet<_>>();
    assert_eq!(
        golden_deficits,
        [
            (Direction::ClientToServer, 0x000c),
            (Direction::ClientToServer, 0x0073),
            (Direction::ClientToServer, 0x0077),
        ]
        .into_iter()
        .collect()
    );
    for (direction, selector) in [
        (Direction::ClientToServer, 0x001a),
        (Direction::ClientToServer, 0x003c),
        (Direction::ClientToServer, 0x009f),
        (Direction::ServerToClient, 0x0007),
        (Direction::ServerToClient, 0x0038),
        (Direction::ServerToClient, 0x0061),
        (Direction::ServerToClient, 0x0071),
        (Direction::ServerToClient, 0x008d),
        (Direction::ServerToClient, 0x009f),
    ] {
        let row = matrix
            .selectors
            .iter()
            .find(|row| row.direction == direction && row.packet_type == selector)
            .unwrap();
        assert_eq!(row.state_semantics, CoverageAxis::Covered);
    }

    let extended = matrix
        .selectors
        .iter()
        .find(|row| row.direction == Direction::ServerToClient && row.packet_type == 0x00a0)
        .unwrap();
    assert!(extended.raw_capture);
    assert_eq!(
        extended.golden_vector_provenance,
        GoldenVectorProvenance::RetainedHeadlessCapture
    );
    for selector in [0x006d, 0x00f0] {
        let row = matrix
            .selectors
            .iter()
            .find(|row| row.direction == Direction::ServerToClient && row.packet_type == selector)
            .unwrap();
        assert!(row.raw_capture);
        assert_eq!(
            row.golden_vector_provenance,
            GoldenVectorProvenance::RetainedHeadlessCapture
        );
    }

    let raw_deficits = matrix
        .selectors
        .iter()
        .filter(|row| !row.raw_capture)
        .map(|row| (row.direction, row.packet_type))
        .collect::<BTreeSet<_>>();
    let expected = [
        (Direction::ClientToServer, 0x000c),
        (Direction::ClientToServer, 0x006b),
        (Direction::ClientToServer, 0x0073),
        (Direction::ClientToServer, 0x0077),
        (Direction::ClientToServer, 0x0081),
    ]
    .into_iter()
    .collect();
    assert_eq!(raw_deficits, expected);

    for (direction, selector) in [
        (Direction::ServerToClient, 0x000e),
        (Direction::ServerToClient, 0x0018),
        (Direction::ServerToClient, 0x003b),
        (Direction::ClientToServer, 0x003c),
        (Direction::ServerToClient, 0x008d),
        (Direction::ClientToServer, 0x009f),
        (Direction::ServerToClient, 0x009f),
        (Direction::ServerToClient, 0x00a0),
        (Direction::ClientToServer, 0x00b7),
        (Direction::ServerToClient, 0x00cd),
        (Direction::ServerToClient, 0x00ef),
        (Direction::ServerToClient, 0x00fe),
        (Direction::ClientToServer, 0x0019),
    ] {
        let row = matrix
            .selectors
            .iter()
            .find(|row| row.direction == direction && row.packet_type == selector)
            .unwrap();
        assert_eq!(
            row.state_semantics,
            CoverageAxis::Covered,
            "missing state integration for {direction:?} {selector:#06x}"
        );
    }
}

#[test]
fn sanitized_headless_extended_headers_are_exact_and_self_consistent() {
    let workspace = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");
    let artifact: serde_json::Value = serde_json::from_slice(
        &fs::read(workspace.join("captures/headless-extended-transport-516.1687/observation.json"))
            .unwrap(),
    )
    .unwrap();
    assert_eq!(artifact["target"], "BYOND 516.1687");
    let frames = artifact["outer_frames"].as_array().unwrap();
    assert_eq!(frames.len(), 2);
    for frame in frames {
        let bytes = hex::decode(frame["header_hex"].as_str().unwrap()).unwrap();
        assert_eq!(&bytes[..4], &[0x00, 0xa0, 0x00, 0x06]);
        let header = decode_large_server_frame_header(&bytes[4..]).unwrap();
        assert_eq!(u64::from(header.packet_type), frame["inner_selector"]);
        assert_eq!(u64::from(header.encoded_len), frame["encoded_length"]);
        assert_eq!(
            frame["plaintext_length"].as_u64().unwrap() + 1,
            frame["encoded_length"].as_u64().unwrap()
        );
    }
}
