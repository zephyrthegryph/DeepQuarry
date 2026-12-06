use std::{fs, path::PathBuf};

use rustydream_protocol::world::MAP_RELOCATION_GRAMMAR_BOUNDARY_516_1687;
use serde::Deserialize;

#[derive(Debug, Deserialize)]
struct Manifest {
    target: String,
    selector: u16,
    scope: String,
    receiver_result: String,
    implemented_forms: Vec<Form>,
    relocation_boundary: Boundary,
    retained_evidence: Vec<String>,
    retained_count_topologies: Vec<CountTopology>,
    contradicted_offset_semantics: Vec<String>,
    unresolved: Vec<String>,
}

#[derive(Debug, Deserialize)]
struct Form {
    name: String,
    opcodes: Vec<u8>,
    lengths: Vec<usize>,
}

#[derive(Debug, Deserialize)]
struct Boundary {
    fixed_lengths: Vec<usize>,
    operations_per_payload: usize,
    has_explicit_child_reference: bool,
    has_record_count: bool,
    has_counted_reference_sections: bool,
    counted_tail_offsets: TailOffsets,
    first_six_record_widths_extended_reference_profile: Vec<usize>,
    nested_containment: String,
}

#[derive(Debug, Deserialize)]
struct TailOffsets {
    #[serde(rename = "95_byte_header_07")]
    header_95: usize,
    #[serde(rename = "105_byte_header_67")]
    header_105: usize,
}

#[derive(Debug, Deserialize)]
struct CountTopology {
    length: usize,
    profile: String,
    first_six_counts: Vec<u8>,
    cursor_after_six: usize,
    all_section_counts: Vec<u8>,
    terminal_flag_offset: Option<usize>,
    ignored_padding: Option<Vec<usize>>,
}

#[test]
fn map_receiver_completion_manifest_matches_executable_boundary() {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");
    let manifest: Manifest = serde_json::from_slice(
        &fs::read(root.join("docs/map-receiver-completion-516.1687.json")).unwrap(),
    )
    .unwrap();
    assert_eq!(manifest.target, "516.1687");
    assert_eq!(manifest.selector, 0x0007);
    assert_eq!(
        manifest.scope,
        "global_receiver_branch_and_retained_capture_audit"
    );
    assert_eq!(
        manifest.receiver_result,
        "shared_prefix_plus_counted_reference_sections_proven; no_outer_multi_operation_batch_recovered"
    );
    assert_eq!(manifest.implemented_forms.len(), 11);
    assert!(
        manifest
            .implemented_forms
            .iter()
            .all(|form| !form.name.is_empty() && !form.opcodes.is_empty())
    );
    assert!(
        manifest
            .implemented_forms
            .iter()
            .any(|form| form.name == "spatial_change" && form.lengths == [60, 77])
    );

    let boundary = MAP_RELOCATION_GRAMMAR_BOUNDARY_516_1687;
    assert_eq!(
        manifest.relocation_boundary.fixed_lengths,
        boundary.fixed_lengths
    );
    assert_eq!(
        manifest.relocation_boundary.operations_per_payload,
        boundary.operations_per_payload
    );
    assert_eq!(
        manifest.relocation_boundary.has_explicit_child_reference,
        boundary.has_explicit_child_reference
    );
    assert_eq!(
        manifest.relocation_boundary.has_record_count,
        boundary.has_record_count
    );
    assert!(manifest.relocation_boundary.has_counted_reference_sections);
    assert_eq!(
        manifest.relocation_boundary.counted_tail_offsets.header_95,
        39
    );
    assert_eq!(
        manifest.relocation_boundary.counted_tail_offsets.header_105,
        41
    );
    assert_eq!(
        manifest
            .relocation_boundary
            .first_six_record_widths_extended_reference_profile,
        [6, 12, 10, 7, 10, 14]
    );
    assert_eq!(
        manifest.relocation_boundary.nested_containment,
        "represented_as_repeated_single_implicit_target_packets"
    );
    for evidence in manifest.retained_evidence {
        assert!(root.join(evidence).is_file());
    }
    assert_eq!(manifest.unresolved.len(), 3);
    assert_eq!(manifest.retained_count_topologies.len(), 3);
    assert_eq!(manifest.contradicted_offset_semantics.len(), 3);
    let reinsertion = manifest
        .retained_count_topologies
        .iter()
        .find(|topology| topology.length == 105)
        .unwrap();
    assert_eq!(reinsertion.profile, "reinsertion");
    assert_eq!(reinsertion.first_six_counts, [0, 1, 1, 1, 1, 1]);
    assert_eq!(reinsertion.cursor_after_six, 100);
    assert_eq!(
        reinsertion.all_section_counts,
        [0, 1, 1, 1, 1, 1, 0, 0, 0, 0]
    );
    assert_eq!(reinsertion.terminal_flag_offset, Some(104));
    assert_eq!(reinsertion.ignored_padding, None);
    let nonzero = manifest
        .retained_count_topologies
        .iter()
        .find(|topology| topology.profile == "nonzero_coordinates")
        .unwrap();
    assert_eq!(nonzero.terminal_flag_offset, Some(85));
    assert_eq!(nonzero.ignored_padding, Some(vec![86, 95]));
}

fn collect_payloads(value: &serde_json::Value, output: &mut Vec<Vec<u8>>) {
    match value {
        serde_json::Value::Object(fields) => {
            if let Some(payload) = fields.get("payload_hex").and_then(|value| value.as_str()) {
                let bytes = hex::decode(payload).unwrap();
                if matches!(bytes.len(), 95 | 105) {
                    output.push(bytes);
                }
            }
            for value in fields.values() {
                collect_payloads(value, output);
            }
        }
        serde_json::Value::Array(values) => {
            for value in values {
                collect_payloads(value, output);
            }
        }
        _ => {}
    }
}

fn first_six_counts(bytes: &[u8]) -> (Vec<u8>, usize, Vec<(usize, usize)>) {
    let widths = [6, 12, 10, 7, 10, 14];
    let mut cursor = match (bytes[0], bytes.len()) {
        (0x07, 95) => 39,
        (0x67, 105) => 41,
        shape => panic!("unsupported retained shape {shape:?}"),
    };
    let mut counts = Vec::new();
    let mut boundaries = Vec::new();
    for width in widths {
        let count = bytes[cursor];
        cursor += 1;
        let start = cursor;
        cursor += usize::from(count) * width;
        assert!(cursor <= bytes.len());
        counts.push(count);
        boundaries.push((start, cursor));
    }
    (counts, cursor, boundaries)
}

#[derive(Debug, PartialEq, Eq)]
struct RetainedTailTopology {
    counts: Vec<u8>,
    boundaries: Vec<(usize, usize)>,
    terminal_flag: Option<usize>,
    ignored_padding: Option<(usize, usize)>,
}

fn retained_tail_topology(bytes: &[u8]) -> RetainedTailTopology {
    let (mut counts, mut cursor, mut boundaries) = first_six_counts(bytes);
    for width in [14, 14] {
        let count = bytes[cursor];
        cursor += 1;
        let start = cursor;
        cursor += usize::from(count) * width;
        counts.push(count);
        boundaries.push((start, cursor));
    }

    // Section 9 records have a six-byte reference/context prefix followed by
    // the receiver's self-delimiting typed-value replacement helper. The
    // retained helper uses a big-endian u16 count and five-byte values.
    let count_9 = bytes[cursor];
    cursor += 1;
    let start_9 = cursor;
    for _ in 0..count_9 {
        cursor += 6;
        let value_count = usize::from(u16::from_be_bytes([bytes[cursor], bytes[cursor + 1]]));
        cursor += 2 + value_count * 5;
    }
    counts.push(count_9);
    boundaries.push((start_9, cursor));

    // A present section-10 visual-state replacement owns the entire terminal
    // remainder. Otherwise the receiver consumes one optional state byte and
    // ignores any padding after it.
    let count_10 = bytes[cursor];
    cursor += 1;
    let start_10 = cursor;
    let (terminal_flag, ignored_padding) = if count_10 == 1 {
        cursor += 10;
        assert!(
            cursor < bytes.len(),
            "section-10 visual state must be present"
        );
        cursor = bytes.len();
        (None, None)
    } else {
        assert_eq!(count_10, 0);
        let flag = (cursor < bytes.len()).then_some(cursor);
        if flag.is_some() {
            cursor += 1;
        }
        let padding = (cursor < bytes.len()).then_some((cursor, bytes.len()));
        cursor = bytes.len();
        (flag, padding)
    };
    counts.push(count_10);
    boundaries.push((start_10, cursor));
    assert_eq!(cursor, bytes.len());
    RetainedTailTopology {
        counts,
        boundaries,
        terminal_flag,
        ignored_padding,
    }
}

#[test]
fn every_retained_95_and_105_capture_obeys_emerging_count_topology() {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");
    let mut payloads = Vec::new();
    for evidence in [
        "captures/official-516.1687-container-relocation-matrix.evidence.json.txt",
        "captures/official-516.1687-detached-container-matrix.evidence.json.txt",
        "captures/official-516.1687-reinsertion-single-field-matrix.evidence.json.txt",
    ] {
        let value: serde_json::Value =
            serde_json::from_slice(&fs::read(root.join(evidence)).unwrap()).unwrap();
        collect_payloads(&value, &mut payloads);
    }
    assert_eq!(payloads.len(), 9);
    for bytes in payloads {
        let topology = retained_tail_topology(&bytes);
        let counts = &topology.counts[..6];
        let boundaries = &topology.boundaries[..6];
        match bytes.len() {
            105 => {
                assert_eq!(counts, [0, 1, 1, 1, 1, 1]);
                assert_eq!(topology.counts, [0, 1, 1, 1, 1, 1, 0, 0, 0, 0]);
                assert_eq!(boundaries[1], (43, 55));
                assert_eq!(boundaries[5], (86, 100));
                assert_eq!(topology.terminal_flag, Some(104));
                assert_eq!(topology.ignored_padding, None);
            }
            95 => {
                assert!(counts == [0, 0, 0, 0, 0, 0] || counts == [3, 0, 0, 0, 1, 0]);
                if counts[0] == 3 {
                    assert_eq!(topology.counts, [3, 0, 0, 0, 1, 0, 0, 0, 1, 0]);
                    assert_eq!(boundaries[0], (40, 58));
                    assert_eq!(boundaries[4], (62, 72));
                    assert_eq!(topology.terminal_flag, Some(85));
                    assert_eq!(topology.ignored_padding, Some((86, 95)));
                    assert!((40..58).contains(&41));
                    assert!((62..72).contains(&63));
                    assert!((62..72).contains(&71));
                    assert!(
                        boundaries[4].1 < 75,
                        "legacy appearance u32 crosses section boundary"
                    );
                } else {
                    assert_eq!(topology.counts, [0, 0, 0, 0, 0, 0, 1, 0, 1, 1]);
                    assert_eq!(topology.boundaries[6], (46, 60));
                    assert_eq!(topology.boundaries[8], (62, 75));
                    assert_eq!(topology.boundaries[9], (76, 95));
                    assert_eq!(topology.terminal_flag, None);
                }
            }
            _ => unreachable!(),
        }
    }
}
