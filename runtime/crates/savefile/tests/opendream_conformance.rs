use rustydream_savefile::{SaveValue, Savefile, SavefileLimits};

#[test]
fn indexed_output_input_and_missing_seek_match_representable_operator_semantics() {
    let root = tempfile::tempdir().unwrap();
    let mut savefile =
        Savefile::open(root.path(), "operators.sav", SavefileLimits::default()).unwrap();
    savefile
        .write("players/alice/score", SaveValue::number(42.0))
        .unwrap();
    assert_eq!(
        savefile
            .read_dm_index("players/alice/score")
            .unwrap()
            .unwrap()
            .as_number(),
        Some(42.0)
    );
    assert_eq!(savefile.read_dm_index("players/bob/missing").unwrap(), None);
    assert!(savefile.directory_entries().contains(&"players".to_owned()));
    savefile.set_current_dir("/players/bob").unwrap();
    assert!(savefile.directory_entries().contains(&"missing".to_owned()));
}

#[test]
fn current_node_io_sets_eof_and_preserves_children() {
    let root = tempfile::tempdir().unwrap();
    let mut savefile =
        Savefile::open(root.path(), "current.sav", SavefileLimits::default()).unwrap();
    savefile.set_current_dir("/character").unwrap();
    savefile
        .write("name", SaveValue::Text("Alice".to_owned()))
        .unwrap();
    savefile.write_current(SaveValue::number(1.0)).unwrap();
    assert_eq!(savefile.input_current().unwrap().as_number(), Some(1.0));
    assert!(savefile.eof());
    assert_eq!(
        savefile.read("name").unwrap(),
        Some(SaveValue::Text("Alice".to_owned()))
    );
    savefile.set_current_dir(".").unwrap();
    assert!(!savefile.eof());
    savefile.set_eof(-1);
    assert!(savefile.eof());
    assert_eq!(savefile.input_current(), None);
    assert_eq!(
        savefile.read("name").unwrap(),
        Some(SaveValue::Text("Alice".to_owned()))
    );
}

#[test]
fn replacing_a_value_does_not_destroy_its_subtree() {
    let root = tempfile::tempdir().unwrap();
    let mut savefile = Savefile::open(root.path(), "merge.sav", SavefileLimits::default()).unwrap();
    savefile
        .write("node/child", SaveValue::Text("retained".to_owned()))
        .unwrap();
    savefile
        .write("node", SaveValue::Text("first".to_owned()))
        .unwrap();
    savefile
        .write("node", SaveValue::Text("replacement".to_owned()))
        .unwrap();
    assert_eq!(
        savefile.read("node").unwrap(),
        Some(SaveValue::Text("replacement".to_owned()))
    );
    assert_eq!(
        savefile.read("node/child").unwrap(),
        Some(SaveValue::Text("retained".to_owned()))
    );
}

#[test]
fn dir_view_is_sorted_and_add_remove_rename_mutate_subtrees() {
    let root = tempfile::tempdir().unwrap();
    let mut savefile = Savefile::open(root.path(), "dir.sav", SavefileLimits::default()).unwrap();
    savefile.add_directory("zeta").unwrap();
    savefile.add_directory("alpha").unwrap();
    savefile
        .write("middle/value", SaveValue::number(3.0))
        .unwrap();
    savefile
        .write("renamed/old", SaveValue::Text("overwritten".to_owned()))
        .unwrap();
    assert_eq!(
        savefile.directory_entries(),
        ["alpha", "middle", "renamed", "zeta"]
    );
    assert!(savefile.rename_tree("middle", "renamed").unwrap());
    assert_eq!(
        savefile.read("renamed/value").unwrap().unwrap().as_number(),
        Some(3.0)
    );
    assert_eq!(savefile.read("renamed/old").unwrap(), None);
    assert_eq!(savefile.read("middle/value").unwrap(), None);
    assert!(savefile.remove_tree("renamed").unwrap());
    assert_eq!(savefile.directory_entries(), ["alpha", "zeta"]);
}

#[test]
fn root_current_value_survives_flush() {
    let root = tempfile::tempdir().unwrap();
    {
        let mut savefile =
            Savefile::open(root.path(), "root-value.sav", SavefileLimits::default()).unwrap();
        savefile
            .write_current(SaveValue::Text("root".to_owned()))
            .unwrap();
        savefile.flush().unwrap();
    }
    let mut savefile =
        Savefile::open(root.path(), "root-value.sav", SavefileLimits::default()).unwrap();
    assert_eq!(
        savefile.input_current(),
        Some(SaveValue::Text("root".to_owned()))
    );
}

#[test]
fn directory_nodes_and_current_values_survive_flush() {
    let root = tempfile::tempdir().unwrap();
    {
        let mut savefile =
            Savefile::open(root.path(), "tree.sav", SavefileLimits::default()).unwrap();
        savefile.add_directory("empty").unwrap();
        savefile.set_current_dir("/valued").unwrap();
        savefile
            .write_current(SaveValue::Text("node".to_owned()))
            .unwrap();
        savefile.flush().unwrap();
    }
    let mut savefile = Savefile::open(root.path(), "tree.sav", SavefileLimits::default()).unwrap();
    assert_eq!(savefile.directory_entries(), ["empty", "valued"]);
    savefile.set_current_dir("valued").unwrap();
    assert_eq!(
        savefile.input_current(),
        Some(SaveValue::Text("node".to_owned()))
    );
}
