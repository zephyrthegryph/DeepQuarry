#![cfg(all(windows, feature = "rd-native-compiler"))]
use dm_preprocess::SourceProvider;
use dmbc::input_snapshot::{FileSystemInputs, NativeSourceBatch, RecordingInputs};
use std::sync::Arc;
#[test]
fn independent_paths_share_only_the_live_file() {
    let root = std::env::temp_dir().join(format!("rd-source-{}", std::process::id()));
    std::fs::create_dir(&root).unwrap();
    let a = root.join("a.dm");
    let b = root.join("b.dm");
    std::fs::write(&a, "/obj/a").unwrap();
    std::fs::hard_link(&a, &b).unwrap();
    let x = RecordingInputs::new(FileSystemInputs, 0);
    let y = RecordingInputs::new(FileSystemInputs, 0);
    let one = NativeSourceBatch::new(&x);
    let two = NativeSourceBatch::new(&y);
    one.prefetch_sources(&vec![a.clone(); 128]);
    two.prefetch_sources(&vec![b.clone(); 128]);
    use dm_resources::capture::CaptureProvider;
    one.prepare_candidates(&vec![a.clone(); 128]);
    two.prepare_candidates(&vec![b.clone(); 128]);
    assert_eq!(
        one.read_candidate(&a).unwrap(),
        two.read_candidate(&b).unwrap()
    );
    assert_eq!(two.shared_assets(), 1);
    let original = one.prepared_source(&a).unwrap();
    assert!(Arc::ptr_eq(&original, &two.prepared_source(&b).unwrap()));
    assert_eq!(two.shared(), 1);
    assert!(x.snapshot().unwrap().contains_file(&a));
    assert!(!x.snapshot().unwrap().contains_file(&b));
    assert!(y.snapshot().unwrap().contains_file(&b));
    std::fs::remove_file(&b).unwrap();
    std::fs::write(&b, "/obj/b").unwrap();
    let z = RecordingInputs::new(FileSystemInputs, 0);
    let three = NativeSourceBatch::new(&z);
    three.prepare_candidates(&vec![b.clone(); 128]);
    assert_ne!(
        one.read_candidate(&a).unwrap(),
        three.read_candidate(&b).unwrap()
    );
    assert_eq!(three.shared_assets(), 0);
    three.prefetch_sources(&vec![b.clone(); 128]);
    assert!(!Arc::ptr_eq(&original, &three.prepared_source(&b).unwrap()));
    std::fs::remove_file(&a).unwrap();
    std::fs::remove_file(&b).unwrap();
    std::fs::remove_dir(root).unwrap();
}
