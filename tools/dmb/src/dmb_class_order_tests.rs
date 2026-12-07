use super::*;
use crate::dmb::{ChangedRows, Dmb};

fn fixtures() -> Vec<Dmb> {
    [
        &include_bytes!("../fixtures/translation/constructor_order.native.bin")[..],
        &include_bytes!("../fixtures/translation/class_init_order.native.bin")[..],
        &include_bytes!("../fixtures/translation/builtin_type_tags/probe.native.bin")[..],
        &include_bytes!("../fixtures/native_template.bin")[..],
    ]
    .into_iter()
    .map(|bytes| Dmb::from_bytes(bytes).unwrap())
    .collect()
}

/// A slot permutation that moves the last slot into the middle (a type added mid-tree, seen from its slot) and swaps
/// the first two.
fn insertion(classes: usize) -> Vec<u32> {
    let n = classes as u32;
    let k = n / 2;
    (0..n)
        .map(|slot| match slot {
            0 => 1,
            1 => 0,
            slot if slot == n - 1 => k,
            slot if slot >= k => slot + 1,
            slot => slot,
        })
        .collect()
}

/// The model in slot space under `positions`, and the same world renumbered in place (the existing mechanism).
fn pair(model: &Dmb, positions: &[u32]) -> (Dmb, Dmb) {
    let mut slotted = model.clone();
    slotted.class_order = ClassOrder::from_positions(positions.to_vec()).unwrap();
    let mut renumbered = model.clone();
    let placeholder = renumbered.classes[0].clone();
    renumbered.renumber_classes(positions, positions.len(), &placeholder).unwrap();
    (slotted, renumbered)
}

#[test]
fn writing_slots_in_order_equals_renumbering_the_world() {
    let mut sites = 0;
    for model in fixtures() {
        let roles = class_rows(&model).unwrap();
        for (index, role) in roles.iter().enumerate() {
            if let Some(role) = role {
                sites += class_sites(*role, &model.lists[index]).unwrap().len();
            }
        }
        let (slotted, renumbered) = pair(&model, &insertion(model.classes.len()));
        assert!(!slotted.class_order.is_identity());
        assert_eq!(slotted.encode().unwrap().bytes(), renumbered.encode().unwrap().bytes());
        let decoded = Dmb::from_bytes(slotted.encode().unwrap().bytes()).unwrap();
        assert!(decoded.class_order.is_identity());
    }
    assert!(sites > 0, "the fixtures hold class-valued code or values");
}

#[test]
fn identity_positions_are_the_identity() {
    assert!(ClassOrder::from_positions(vec![0, 1, 2]).unwrap().is_identity());
    assert!(ClassOrder::from_positions(vec![0, 0, 2]).is_err());
    assert!(ClassOrder::from_positions(vec![0, 3, 1]).is_err());
    let order = ClassOrder::from_positions(vec![1, 0]).unwrap();
    assert_eq!(order.position(0), 1);
    assert_eq!(order.position(NONE), NONE);
}

#[test]
fn certified_rows_follow_an_order_change_and_splice_under_the_same_order() {
    let model = fixtures().remove(0);
    let n = model.classes.len();
    let first = insertion(n);
    // Encode under the first order and keep its certificate.
    let (slotted, _) = pair(&model, &first);
    let (image, certificate) = slotted.encode_reusing_list_rows(None, None).unwrap();
    assert_eq!(image.bytes(), slotted.encode().unwrap().bytes());
    assert!(slotted.lists.retain_encoded_rows(certificate));
    // Another order: the certified rows with class ids are not reused, the rest are.
    let second: Vec<u32> = (0..n as u32).rev().collect();
    let (moved, renumbered) = pair(&slotted, &second);
    let mut moved = moved;
    moved.class_order = ClassOrder::from_positions(second.clone()).unwrap();
    let mut moved_slots = slotted.clone();
    moved_slots.class_order = moved.class_order.clone();
    let (image, _) = moved_slots
        .encode_reusing_rows(slotted.lists.encoded_rows().as_ref(), None)
        .unwrap();
    let mut expected = model.clone();
    let placeholder = expected.classes[0].clone();
    expected.renumber_classes(&second, n, &placeholder).unwrap();
    assert_eq!(image.bytes(), expected.encode().unwrap().bytes());
    drop(renumbered);
    // Back to the identity from a certificate written under an order.
    let mut plain = slotted.clone();
    plain.class_order = ClassOrder::default();
    let (image, _) = plain.encode_reusing_rows(slotted.lists.encoded_rows().as_ref(), None).unwrap();
    assert_eq!(image.bytes(), model.encode().unwrap().bytes());
    // Same order, one code row changed: spliced by rows, equal to a full encode.
    let code = (0..slotted.procs.len())
        .map(|index| slotted.procs[index].code_locals_args[0])
        .find(|&id| id != NONE && class_sites(ClassRow::Code, &slotted.lists[id as usize]).is_ok_and(|sites| !sites.is_empty()))
        .expect("a code row with a class id") as usize;
    let base = slotted.lists.encoded_rows().unwrap();
    let mut edited = slotted.clone();
    let words = edited.lists[code].clone();
    edited.lists.set_shared(code, std::sync::Arc::new(words));
    let changed = ChangedRows {
        lists: vec![code],
        ..ChangedRows::default()
    };
    let (image, _) = edited.encode_changed_rows(&base, &changed).unwrap();
    assert_eq!(image.bytes(), edited.encode().unwrap().bytes());
    // A different order refuses the splice.
    let mut other = edited.clone();
    other.class_order = ClassOrder::from_positions(second).unwrap();
    assert!(other.encode_changed_rows(&base, &changed).is_err());
}
