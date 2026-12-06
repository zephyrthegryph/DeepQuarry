use rustydream_conformance::{FieldGapImpact, protocol_field_gap_summary_516_1687};
use rustydream_protocol::inventory::{
    Direction as InventoryDirection, OUTER_SELECTOR_INVENTORY_516_1687,
};
use serde::Deserialize;
use std::{collections::HashSet, fs, path::PathBuf};

#[derive(Debug, Deserialize)]
struct Inventory {
    target: String,
    scope: String,
    gaps: Vec<FieldGap>,
}

#[derive(Debug, Deserialize)]
struct FieldGap {
    id: String,
    direction: String,
    selector: Option<u16>,
    status: String,
    impact: FieldGapImpact,
    current_handling: String,
    evidence_needed: String,
    blocks_full_support: bool,
}

#[test]
fn field_gap_inventory_is_unique_bounded_and_points_to_target_selectors() {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../docs/protocol-field-gaps-516.1687.json");
    let inventory: Inventory =
        serde_json::from_slice(&fs::read(path).expect("field-gap inventory"))
            .expect("valid field-gap inventory");
    assert_eq!(inventory.target, "516.1687");
    assert_eq!(
        inventory.scope,
        "field_and_variant_evidence_not_represented_by_selector_coverage"
    );

    let mut ids = HashSet::new();
    let mut implementation = HashSet::new();
    let mut evidence_only = HashSet::new();
    for gap in inventory.gaps {
        assert!(ids.insert(gap.id.clone()), "duplicate gap {}", gap.id);
        assert!(
            gap.blocks_full_support,
            "non-blocking item belongs elsewhere"
        );
        assert!(!gap.status.is_empty());
        assert!(!gap.current_handling.is_empty());
        assert!(!gap.evidence_needed.is_empty());
        match gap.impact {
            FieldGapImpact::ImplementationImpact => {
                implementation.insert(gap.id.clone());
            }
            FieldGapImpact::EvidenceOnly => {
                evidence_only.insert(gap.id.clone());
            }
        }
        if let Some(selector) = gap.selector {
            let directions: &[InventoryDirection] = match gap.direction.as_str() {
                "client_to_server" => &[InventoryDirection::ClientToServer],
                "server_to_client" => &[InventoryDirection::ServerToClient],
                "bidirectional" => &[
                    InventoryDirection::ClientToServer,
                    InventoryDirection::ServerToClient,
                ],
                value => panic!("unknown direction {value}"),
            };
            assert!(
                directions.iter().any(|direction| {
                    OUTER_SELECTOR_INVENTORY_516_1687
                        .iter()
                        .any(|entry| entry.direction == *direction && entry.selector == selector)
                }),
                "gap {} references unknown selector {selector:#06x}",
                gap.id
            );
        }
    }
    let summary = protocol_field_gap_summary_516_1687();
    assert_eq!(summary.total, 0);
    assert_eq!(summary.implementation_impact_count, 0);
    assert_eq!(summary.evidence_only_count, 0);
    assert_eq!(
        summary
            .implementation_impact_ids
            .into_iter()
            .collect::<HashSet<_>>(),
        implementation
    );
    assert_eq!(
        summary
            .evidence_only_ids
            .into_iter()
            .collect::<HashSet<_>>(),
        evidence_only
    );
    assert!(evidence_only.is_empty());
}
