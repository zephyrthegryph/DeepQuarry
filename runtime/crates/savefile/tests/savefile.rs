use rustydream_savefile::{
    SaveValue, SavedObjectReference, Savefile, SavefileError, SavefileLimits,
};
use serde_json::Value;
use std::fs;

#[test]
fn missing_newsfile_reads_null_repeatedly_without_mutation() {
    let root = tempfile::tempdir().unwrap();
    let savefile = Savefile::open(root.path(), "data/NEWSFILE", SavefileLimits::default()).unwrap();
    assert_eq!(savefile.read("title").unwrap(), None);
    assert_eq!(savefile.read("body").unwrap(), None);
    assert_eq!(savefile.read("title").unwrap(), None);
    assert_eq!(savefile.read("body").unwrap(), None);
    assert_eq!(savefile.len(), 0);
    assert!(!savefile.is_dirty());
}

#[test]
fn existing_empty_file_opens_as_a_new_empty_savefile() {
    let root = tempfile::tempdir().unwrap();
    std::fs::File::create(root.path().join("empty.sav")).unwrap();

    let savefile = Savefile::open(root.path(), "empty.sav", SavefileLimits::default()).unwrap();

    assert!(savefile.is_empty());
    assert_eq!(savefile.read("missing").unwrap(), None);
}

#[test]
fn newsfile_title_and_body_can_be_read_twice_after_reopen() {
    let root = tempfile::tempdir().unwrap();
    {
        let mut savefile =
            Savefile::open(root.path(), "data/NEWSFILE", SavefileLimits::default()).unwrap();
        savefile
            .write("title", SaveValue::Text("Station News".to_owned()))
            .unwrap();
        savefile
            .write("body", SaveValue::Text("Round begins.".to_owned()))
            .unwrap();
        savefile.flush().unwrap();
    }
    let savefile = Savefile::open(root.path(), "data/NEWSFILE", SavefileLimits::default()).unwrap();
    for _ in 0..2 {
        assert_eq!(
            savefile.read("title").unwrap(),
            Some(SaveValue::Text("Station News".to_owned()))
        );
        assert_eq!(
            savefile.read("body").unwrap(),
            Some(SaveValue::Text("Round begins.".to_owned()))
        );
    }
}

#[test]
fn hierarchical_current_directory_resolves_absolute_relative_and_parent_keys() {
    let root = tempfile::tempdir().unwrap();
    let mut savefile = Savefile::open(root.path(), "state.sav", SavefileLimits::default()).unwrap();
    savefile.set_current_dir("/players/alice").unwrap();
    assert_eq!(savefile.current_dir(), "/players/alice/");
    savefile.write("score", SaveValue::number(12.5)).unwrap();
    savefile.set_current_dir("../bob").unwrap();
    savefile.write("score", SaveValue::number(-0.0)).unwrap();
    assert_eq!(
        savefile
            .read("../alice/score")
            .unwrap()
            .unwrap()
            .as_number(),
        Some(12.5)
    );
    assert_eq!(
        savefile
            .read("score")
            .unwrap()
            .unwrap()
            .as_number()
            .unwrap()
            .to_bits(),
        (-0.0_f32).to_bits()
    );
    assert!(savefile.set_current_dir("../../../escape").is_err());
}

#[test]
fn all_value_boundaries_round_trip_losslessly() {
    let root = tempfile::tempdir().unwrap();
    let value = SaveValue::Assoc(vec![
        (SaveValue::Text("null".to_owned()), SaveValue::Null),
        (SaveValue::number(f32::NAN), SaveValue::Bool(true)),
        (
            SaveValue::TypePath("/obj/item".to_owned()),
            SaveValue::List(vec![
                SaveValue::ResourcePath("icons/items.dmi".to_owned()),
                SaveValue::ObjectReference(SavedObjectReference {
                    slot: 42,
                    generation: 7,
                }),
            ]),
        ),
    ]);
    let mut savefile =
        Savefile::open(root.path(), "values.sav", SavefileLimits::default()).unwrap();
    savefile.write("value", value.clone()).unwrap();
    let exported = savefile.export_text("value").unwrap().unwrap();
    savefile.import_text("copy", &exported).unwrap();
    assert_eq!(savefile.read("copy").unwrap(), Some(value.clone()));
    savefile.flush().unwrap();
    let reopened = Savefile::open(root.path(), "values.sav", SavefileLimits::default()).unwrap();
    assert_eq!(reopened.read("value").unwrap(), Some(value));
}

#[test]
fn flush_is_explicit_deterministic_and_replaces_prior_container() {
    let root = tempfile::tempdir().unwrap();
    let mut savefile =
        Savefile::open(root.path(), "nested/state.sav", SavefileLimits::default()).unwrap();
    savefile
        .write("b", SaveValue::Text("second".to_owned()))
        .unwrap();
    savefile
        .write("a", SaveValue::Text("first".to_owned()))
        .unwrap();
    assert!(!root.path().join("nested/state.sav").exists());
    savefile.flush().unwrap();
    let first = fs::read(root.path().join("nested/state.sav")).unwrap();
    savefile
        .write("a", SaveValue::Text("changed".to_owned()))
        .unwrap();
    savefile.flush().unwrap();
    let second = fs::read(root.path().join("nested/state.sav")).unwrap();
    assert_ne!(first, second);
    let disk: Value = serde_json::from_slice(&second).unwrap();
    assert_eq!(disk["format"], "rustydream-savefile-v1");
    assert_eq!(disk["entries"][0]["path"], "/a");
}

#[test]
fn sandbox_and_value_limits_fail_without_writing() {
    let root = tempfile::tempdir().unwrap();
    assert!(matches!(
        Savefile::open(root.path(), "../escape.sav", SavefileLimits::default()),
        Err(SavefileError::SandboxViolation(_))
    ));
    let mut limits = SavefileLimits::default();
    limits.max_string_bytes = 3;
    limits.max_collection_items = 2;
    let mut savefile = Savefile::open(root.path(), "bounded.sav", limits).unwrap();
    assert!(matches!(
        savefile.write("text", SaveValue::Text("four".to_owned())),
        Err(SavefileError::Limit { .. })
    ));
    assert!(matches!(
        savefile.write("list", SaveValue::List(vec![SaveValue::Null; 3])),
        Err(SavefileError::Limit { .. })
    ));
    assert!(savefile.is_empty());
    assert!(!root.path().join("bounded.sav").exists());
}

#[test]
fn existing_file_symlink_cannot_escape_project() {
    let root = tempfile::tempdir().unwrap();
    let outside = tempfile::tempdir().unwrap();
    let outside_file = outside.path().join("outside.sav");
    fs::write(&outside_file, b"do not read").unwrap();
    let link = root.path().join("linked.sav");
    #[cfg(windows)]
    let linked = std::os::windows::fs::symlink_file(&outside_file, &link);
    #[cfg(unix)]
    let linked = std::os::unix::fs::symlink(&outside_file, &link);
    if linked.is_err() {
        return;
    }
    assert!(matches!(
        Savefile::open(root.path(), "linked.sav", SavefileLimits::default()),
        Err(SavefileError::SandboxViolation(_))
    ));
}

#[test]
fn byond_export_text_imports_directories_and_primitives_into_a_sidecar() {
    let root = tempfile::tempdir().unwrap();
    let mut savefile = Savefile::open(
        root.path(),
        "data/banlist.bdb.rustydream.json",
        SavefileLimits::default(),
    )
    .unwrap();
    savefile
        .import_byond_export_text("\nbase\n\tkey = \"alice\"\n\tminutes = 42\n\tenabled = null\n")
        .unwrap();
    assert_eq!(savefile.directory_entries(), vec!["base"]);
    savefile.set_current_dir("/base").unwrap();
    assert_eq!(
        savefile.read("key").unwrap(),
        Some(SaveValue::Text("alice".into()))
    );
    assert_eq!(
        savefile
            .read("minutes")
            .unwrap()
            .and_then(|value| value.as_number()),
        Some(42.0)
    );
    assert_eq!(savefile.read("enabled").unwrap(), Some(SaveValue::Null));
    savefile.flush().unwrap();
    assert!(
        root.path()
            .join("data/banlist.bdb.rustydream.json")
            .is_file()
    );
}

#[test]
fn byond_export_text_rejects_unimplemented_object_syntax() {
    let root = tempfile::tempdir().unwrap();
    let mut savefile =
        Savefile::open(root.path(), "sidecar.json", SavefileLimits::default()).unwrap();
    assert!(matches!(
        savefile.import_byond_export_text("base\n\tplayer = object(\"/mob\")\n"),
        Err(SavefileError::ByondText { line: 2, .. })
    ));
    assert!(!root.path().join("sidecar.json").exists());
}
