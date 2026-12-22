use dreammaker::{objtree::*, Context, FileId, Location};
fn tree(ctx: &Context, rows: &[(FileId, u32, &str)]) -> (ObjectTree, Mentions) {
    record_mentions(true);
    let mut b = ObjectTreeBuilder::with_builtin_types();
    for &(file, line, path) in rows {
        b.add_type_path(
            Location {
                file,
                line,
                column: 1,
            },
            path,
        );
    }
    (b.finish_tree(ctx, false), take_mentions().unwrap())
}
#[test]
fn cross_file() {
    let c = Context::default();
    let a = c.register_file("a.dm".as_ref());
    let b = c.register_file("b.dm".as_ref());
    let (mut old, mentions) = tree(
        &c,
        &[
            (a, 1, "/obj/one"),
            (a, 2, "/obj/two"),
            (b, 1, "/obj/one"),
            (b, 2, "/obj/one/sub"),
        ],
    );
    old.remember_mentions(mentions);
    for rows in [
        vec![(a, 1, "/obj/two"), (a, 2, "/obj/one")],
        vec![(a, 1, "/obj/two")],
        vec![(a, 1, "/obj/one"), (a, 2, "/obj/two")],
    ] {
        let (partial, m) = tree(&c, &rows);
        let mut all = rows;
        all.extend([(b, 1, "/obj/one"), (b, 2, "/obj/one/sub")]);
        let (expected, _) = tree(&c, &all);
        old.splice_patch(a, &partial.file_patch_with(a, Some(&m)))
            .unwrap();
        assert_eq!(old.differences(&expected, 10), Vec::<String>::new());
    }
}

#[test]
fn moving_lines_preserves_unrelated_out_of_order_includes() {
    let c = Context::default();
    let a = c.register_file("first.dm".as_ref());
    let b = c.register_file("second.dm".as_ref());
    let nested = c.register_file("included.dm".as_ref());
    let mut rows = [
        (a, 1, "/obj/first"),
        (nested, 1, "/obj/nested"),
        (a, 3, "/obj/last"),
        (b, 1, "/obj/one"),
        (b, 2, "/obj/two"),
    ];
    let (mut old, mentions) = tree(&c, &rows);
    old.remember_mentions(mentions);
    rows[3].1 = 4;
    rows[4].1 = 5;
    let (partial, m) = tree(&c, &rows[3..]);
    let (expected, _) = tree(&c, &rows);
    old.splice_patch(b, &partial.file_patch_with(b, Some(&m))).unwrap();
    assert_eq!(old.differences(&expected, 10), Vec::<String>::new());
}
