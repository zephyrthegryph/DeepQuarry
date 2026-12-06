use rustydream_resources::dmb::extract_string_table_516_514_468;

#[test]
fn extracts_and_authenticates_retained_516_string_tables() {
    for relative in [
        "../../fixtures/byond-516/initialization_settings_base.dmb",
        "../../fixtures/byond-516/initialization_settings_auth.dmb",
        "../../fixtures/byond-516/initialization_settings_click.dmb",
        "../../fixtures/byond-516/initialization_settings_fps.dmb",
    ] {
        let bytes = std::fs::read(format!("{}/{}", env!("CARGO_MANIFEST_DIR"), relative)).unwrap();
        let table = extract_string_table_516_514_468(&bytes).unwrap();
        assert!(!table.strings.is_empty());
        assert!(table.table_offset < table.end_offset);
        assert!(table.end_offset < bytes.len());
        let hub = table.world_hub_id.and_then(|id| table.get(id));
        assert_eq!(hub, None);
        assert!(!table
            .strings
            .iter()
            .any(|value| value == b"c2d87b11ceb54461753f8434311d9a80"));
    }
}

#[test]
fn rejects_truncation_and_corruption_transactionally() {
    let path = format!(
        "{}/../../fixtures/byond-516/initialization_settings_base.dmb",
        env!("CARGO_MANIFEST_DIR")
    );
    let bytes = std::fs::read(path).unwrap();
    for end in 0..bytes.len().min(256) {
        assert!(extract_string_table_516_514_468(&bytes[..end]).is_err());
    }
    let mut corrupt = bytes;
    let table = extract_string_table_516_514_468(&corrupt).unwrap();
    corrupt[table.end_offset - 1] ^= 1;
    assert!(extract_string_table_516_514_468(&corrupt).is_err());
}
