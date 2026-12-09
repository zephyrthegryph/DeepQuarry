//! The replacement table (`runtime/docs/replacements.md`) over a fixture world compiled from the DM below (not the game): a pure
//! replacement (and its verify), one that writes a field, one that calls back into DM, a child override whose `..()` reaches a
//! replacement, named arguments, an error, the refusals (a sleeping body, a tracked var written past its setter) and the lock
//! (an edited body and an added override both leave the DM running and say why).
//! Needs `dmbc` (set `DMBC_BIN` or have one under `E:/fluff-cache/dmb-bin/v/`).

use std::sync::Arc;

use rustydream_bvm::replace::{render_lock, Args, CallKey, FieldDecl, FieldKey, Kind, Native, ProcIndex, Replacement};
use rustydream_bvm::{Host, Trap, Value, Vm};
use rustydream_bworld::World;
use rustydream_image::ProgramImage;

const DM_A: &str = r#"
/datum/shape
	var/w = 2
	var/h = 3
	var/area_cache = 0
	var/tracked_v = 0

/datum/shape/proc/area()
	return w * h

/datum/shape/proc/sum_list(list/L)
	. = 0
	for(var/x in L)
		. += weight(x)

/datum/shape/proc/weight(x)
	return x * 2

/datum/shape/proc/store_area()
	area_cache = w * h
	return area_cache

/datum/shape/proc/describe()
	return "[name_part()]:[w]"

/datum/shape/proc/name_part()
	return "shape"

/datum/shape/proc/scaled(k, extra)
	if(isnull(k))
		k = 1
	return w * k + extra

/datum/shape/proc/set_tracked_v(v)
	tracked_v = v

/datum/shape/proc/bump_tracked()
	set_tracked_v(tracked_v + 1)

/datum/shape/proc/bump_raw()
	tracked_v += 1

/datum/shape/proc/naps()
	sleep(1)
	return 1

/datum/shape/proc/fails()
	return 1

/datum/shape/square/area()
	return ..() + 100

/datum/shape/square/name_part()
	return "square"

/proc/drive_area(datum/shape/S)
	return S.area()

/proc/drive_sum(datum/shape/S, list/L)
	return S.sum_list(L)

/proc/drive_store(datum/shape/S)
	return S.store_area()

/proc/read_cache(datum/shape/S)
	return S.area_cache

/proc/drive_describe(datum/shape/S)
	return S.describe()

/proc/drive_scaled(datum/shape/S)
	return S.scaled(extra = 5)

/proc/drive_fails(datum/shape/S)
	var/r = S.fails()
	return isnull(r) ? "continued" : "no"

/proc/make_list()
	return list(1, 2, 3)

/proc/drive_make_list()
	var/list/L = make_list()
	return L

/proc/sig_of(v)
	if(isnum(v))
		return "n[v]"
	return "other"

/proc/drive_sig(v)
	return sig_of(v)
"#;

fn dm_b() -> String {
    // One body edited (`describe`), one override added below a covered helper (`weight` under /datum/shape/square).
    DM_A.replace("return \"[name_part()]:[w]\"", "return \"[name_part()]-[w]\"") + "\n/datum/shape/square/weight(x)\n\treturn x * 3\n"
}

fn compile(tag: &str, src: &str) -> Arc<ProgramImage> {
    let dir = std::env::temp_dir().join(format!("replace-fixture-{tag}-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("fix.dm"), rustydream_bvm::conformance::tabify(src)).unwrap();
    std::fs::write(dir.join("fix.dme"), "#include \"fix.dm\"\n").unwrap();
    let o = std::process::Command::new(rustydream_bvm::conformance::dmbc())
        .args(["compile", "fix.dme", "--no-daemon"])
        .current_dir(&dir)
        .output()
        .expect("run dmbc (set DMBC_BIN)");
    let dmb = dir.join("fix.dmb");
    assert!(dmb.exists(), "dmbc failed:\n{}\n{}", String::from_utf8_lossy(&o.stdout), String::from_utf8_lossy(&o.stderr));
    let image = rustydream_image::from_dmb::from_dmb(&dmb).unwrap();
    let _ = std::fs::remove_dir_all(&dir);
    Arc::new(image)
}

fn num(v: &Value) -> f32 {
    v.as_num().unwrap_or(f32::NAN)
}

const W: FieldKey = FieldKey(0);
const H: FieldKey = FieldKey(1);
const CACHE: FieldKey = FieldKey(2);
const NAME_PART: CallKey = CallKey(0);

fn run_area(n: &mut Native<'_>, src: &Value, _usr: &Value, _a: &Args) -> Result<Value, Trap> {
    let w = n.get(src, W)?;
    let h = n.get(src, H)?;
    Ok(Value::Num(num(&w) * num(&h)))
}

fn run_sum(n: &mut Native<'_>, _src: &Value, _usr: &Value, a: &Args) -> Result<Value, Trap> {
    let Value::List(l) = a.get(0) else { return Ok(Value::Num(0.0)) };
    let items = n.lists().get(*l).map(|x| x.items.clone()).unwrap_or_default();
    Ok(Value::Num(items.iter().map(|x| num(x) * 2.0).sum()))
}

fn run_store(n: &mut Native<'_>, src: &Value, _usr: &Value, _a: &Args) -> Result<Value, Trap> {
    let v = Value::Num(num(&n.get(src, W)?) * num(&n.get(src, H)?));
    n.set(src, CACHE, v.clone())?;
    Ok(v)
}

fn run_describe(n: &mut Native<'_>, src: &Value, _usr: &Value, _a: &Args) -> Result<Value, Trap> {
    let name = n.call(src, NAME_PART, Vec::new())?;
    let w = n.get(src, W)?;
    let mut t = n.to_text(&name);
    t.push(b':');
    t.extend(n.to_text(&w));
    Ok(Value::bytes(&t))
}

fn run_scaled(n: &mut Native<'_>, src: &Value, _usr: &Value, a: &Args) -> Result<Value, Trap> {
    // The DM default (`if(isnull(k)) k = 1`) belongs to the body: applied here. The test reads `given` through the result.
    let k = if a.get(0).is_null() { 1.0 } else { num(a.get(0)) };
    let given = if a.given(0) { 1000.0 } else { 0.0 } + if a.given(1) { 2000.0 } else { 0.0 };
    Ok(Value::Num(num(&n.get(src, W)?) * k + num(a.get(1)) + given))
}

fn run_fails(_n: &mut Native<'_>, _src: &Value, _usr: &Value, _a: &Args) -> Result<Value, Trap> {
    Err(Trap::Runtime("replacement fixture: boom".into()))
}

fn run_wrong_list(n: &mut Native<'_>, _src: &Value, _usr: &Value, _a: &Args) -> Result<Value, Trap> {
    Ok(Value::List(n.lists().alloc_items(vec![Value::Num(1.0), Value::Num(2.0), Value::Num(4.0)])))
}

/// Numbers in Rust; anything else falls through to the DM body.
fn run_sig(n: &mut Native<'_>, src: &Value, usr: &Value, a: &Args) -> Result<Value, Trap> {
    match a.get(0) {
        Value::Num(_) => {
            let mut t = b"n".to_vec();
            t.extend(n.to_text(a.get(0)));
            Ok(Value::bytes(&t))
        }
        _ => n.fall_through(src, usr, a),
    }
}

fn run_never(_n: &mut Native<'_>, _src: &Value, _usr: &Value, _a: &Args) -> Result<Value, Trap> {
    unreachable!("a refused replacement never runs")
}

const SHAPE_WH: &[FieldDecl] = &[FieldDecl { ty: "/datum/shape", var: "w", write: false }, FieldDecl { ty: "/datum/shape", var: "h", write: false }];
const SHAPE_STORE: &[FieldDecl] = &[
    FieldDecl { ty: "/datum/shape", var: "w", write: false },
    FieldDecl { ty: "/datum/shape", var: "h", write: false },
    FieldDecl { ty: "/datum/shape", var: "area_cache", write: true },
];

static TABLE: &[Replacement] = &[
    Replacement { name: "area", proc: "/datum/shape/proc/area", covers: &[], kind: Kind::Pure, fields: SHAPE_WH, calls: &[], types: &[], procs: &[], globals: &[], run: run_area },
    Replacement { name: "sum", proc: "/datum/shape/proc/sum_list", covers: &["/datum/shape/proc/weight"], kind: Kind::Pure, fields: &[], calls: &[], types: &[], procs: &[], globals: &[], run: run_sum },
    Replacement { name: "store", proc: "/datum/shape/proc/store_area", covers: &[], kind: Kind::Effectful, fields: SHAPE_STORE, calls: &[], types: &[], procs: &[], globals: &[], run: run_store },
    Replacement { name: "describe", proc: "/datum/shape/proc/describe", covers: &[], kind: Kind::Effectful, fields: SHAPE_WH, calls: &["name_part"], types: &[], procs: &[], globals: &[], run: run_describe },
    Replacement { name: "scaled", proc: "/datum/shape/proc/scaled", covers: &[], kind: Kind::Effectful, fields: SHAPE_WH, calls: &[], types: &[], procs: &[], globals: &[], run: run_scaled },
    Replacement { name: "fails", proc: "/datum/shape/proc/fails", covers: &[], kind: Kind::Effectful, fields: &[], calls: &[], types: &[], procs: &[], globals: &[], run: run_fails },
    Replacement { name: "wrong_list", proc: "/proc/make_list", covers: &[], kind: Kind::Pure, fields: &[], calls: &[], types: &[], procs: &[], globals: &[], run: run_wrong_list },
    Replacement {
        name: "bump",
        proc: "/datum/shape/proc/bump_tracked",
        covers: &[],
        kind: Kind::Effectful,
        fields: &[FieldDecl { ty: "/datum/shape", var: "tracked_v", write: true }],
        calls: &[],
        types: &[],
        procs: &[],
        globals: &[],
        run: run_never,
    },
    Replacement { name: "sig", proc: "/proc/sig_of", covers: &[], kind: Kind::Pure, fields: &[], calls: &[], types: &[], procs: &[], globals: &[], run: run_sig },
    Replacement { name: "naps", proc: "/datum/shape/proc/naps", covers: &[], kind: Kind::Effectful, fields: &[], calls: &[], types: &[], procs: &[], globals: &[], run: run_never },
    // The DM body writes the tracked var raw itself: the Rust may make the same raw write.
    Replacement {
        name: "bump_raw",
        proc: "/datum/shape/proc/bump_raw",
        covers: &[],
        kind: Kind::Effectful,
        fields: &[FieldDecl { ty: "/datum/shape", var: "tracked_v", write: true }],
        calls: &[],
        types: &[],
        procs: &[],
        globals: &[],
        run: run_never,
    },
];

struct Fixture {
    vm: Vm,
    world: World,
    index: ProcIndex,
}

impl Fixture {
    fn new(image: &Arc<ProgramImage>) -> Fixture {
        let mut world = World::from_image(image.clone());
        let mut vm = Vm::new(image.clone());
        vm.run_global_init(&mut world).unwrap();
        Fixture { vm, world, index: ProcIndex::new(image) }
    }
    fn make(&mut self, path: &str) -> Value {
        let t = self.vm.type_by_path(path.as_bytes()).unwrap_or_else(|| panic!("no type {path}"));
        self.vm.new_sync(&mut self.world, t, Vec::new()).unwrap()
    }
    fn call(&mut self, proc: &str, args: Vec<Value>) -> Value {
        let p = self.index.find(proc).unwrap_or_else(|| panic!("no proc {proc}"));
        self.vm.call_sync(&mut self.world, p, Value::Null, args).unwrap()
    }
    fn calls(&self, name: &str) -> u64 {
        self.vm.replacement_profile().iter().find(|r| r.0 == name).map_or(0, |r| r.2)
    }
    fn text(&mut self, v: &Value) -> String {
        String::from_utf8_lossy(&self.vm.to_text(&mut self.world, v)).into_owned()
    }
}

fn names(table: &[Replacement]) -> Vec<&'static str> {
    table.iter().map(|r| r.name).collect()
}

#[test]
fn replacement_table_on_a_fixture_world() {
    let a = compile("a", DM_A);
    let (lock, _) = render_lock(&[&a], TABLE).unwrap();
    eprintln!("{lock}");

    // Replacements off: the DM's answers (the reference).
    let mut off = Fixture::new(&a);
    let s = off.make("/datum/shape");
    let sq = off.make("/datum/shape/square");
    let ref_area = off.call("/proc/drive_area", vec![s.clone()]);
    let ref_sq = off.call("/proc/drive_area", vec![sq.clone()]);
    let l = Value::List(off.world.lists().alloc_items(vec![Value::Num(1.0), Value::Num(2.0), Value::Num(5.0)]));
    let ref_sum = off.call("/proc/drive_sum", vec![s.clone(), l]);
    let ref_store = off.call("/proc/drive_store", vec![s.clone()]);
    let ref_cache = off.call("/proc/read_cache", vec![s.clone()]);
    let v = off.call("/proc/drive_describe", vec![sq.clone()]);
    let ref_describe = off.text(&v);
    let ref_scaled = off.call("/proc/drive_scaled", vec![s.clone()]);
    let v = off.call("/proc/drive_fails", vec![s.clone()]);
    let ref_fails = off.text(&v);
    assert_eq!((num(&ref_area), num(&ref_sq), num(&ref_sum), num(&ref_store), num(&ref_cache)), (6.0, 106.0, 16.0, 6.0, 6.0));
    assert_eq!(ref_describe, "square:2");
    assert_eq!(num(&ref_scaled), 7.0);
    assert_eq!(ref_fails, "no");

    // Replacements on.
    let mut on = Fixture::new(&a);
    let report = on.vm.install_replacements_named(TABLE, &lock, &names(TABLE));
    eprintln!("{}\n{:?}\n{:?}", report.summary(), report.stale, report.refused);
    assert!(report.stale.is_empty(), "{:?}", report.stale);
    assert_eq!(report.installed, vec!["area", "sum", "store", "describe", "scaled", "fails", "wrong_list", "sig", "bump_raw"]);
    assert_eq!(report.refused.len(), 2, "{:?}", report.refused);
    assert!(report.refused[0].contains("refused bump") && report.refused[0].contains("set_tracked_v"), "{:?}", report.refused);
    assert!(report.refused[1].contains("refused naps") && report.refused[1].contains("Sleep"), "{:?}", report.refused);
    let s = on.make("/datum/shape");
    let sq = on.make("/datum/shape/square");

    // Pure, verified against the DM body.
    on.vm.set_replacement_verify(true);
    assert_eq!(num(&on.call("/proc/drive_area", vec![s.clone()])), 6.0);
    assert_eq!(on.calls("area"), 1);
    // The child override runs as DM; its `..()` reaches the replacement.
    assert_eq!(num(&on.call("/proc/drive_area", vec![sq.clone()])), 106.0);
    assert_eq!(on.calls("area"), 2);
    // A list argument, a covered helper.
    let l = Value::List(on.world.lists().alloc_items(vec![Value::Num(1.0), Value::Num(2.0), Value::Num(5.0)]));
    assert_eq!(num(&on.call("/proc/drive_sum", vec![s.clone(), l])), 16.0);
    assert_eq!(on.calls("sum"), 1);
    let verified: u64 = on.vm.replacement_profile().iter().map(|r| r.4).sum();
    assert_eq!(verified, 3, "area twice and sum once checked against the DM");
    assert_eq!(on.vm.replacement_verify_failures(), 0);

    // A wrong pure replacement: verify catches it (a runtime error, the caller goes on with null).
    let got = on.call("/proc/drive_make_list", Vec::new());
    assert!(got.is_null(), "verify must turn the mismatch into an error");
    assert_eq!(on.vm.replacement_verify_failures(), 1);
    on.vm.set_replacement_verify(false);

    // A field write, read back by DM.
    assert_eq!(num(&on.call("/proc/drive_store", vec![s.clone()])), 6.0);
    assert_eq!(num(&on.call("/proc/read_cache", vec![s.clone()])), 6.0);
    assert_eq!(on.calls("store"), 1);

    // Calling back into DM: dynamic dispatch picks the subtype's override.
    let v = on.call("/proc/drive_describe", vec![sq.clone()]);
    assert_eq!(on.text(&v), "square:2");
    assert_eq!(on.calls("describe"), 1);

    // Named arguments: `scaled(extra = 5)` binds position 1 only.
    assert_eq!(num(&on.call("/proc/drive_scaled", vec![s.clone()])), 7.0 + 2000.0);

    // An error ends the replaced call; the caller goes on with null and the error is counted at the replaced proc.
    let v = on.call("/proc/drive_fails", vec![s.clone()]);
    assert_eq!(on.text(&v), "continued");
    assert!(on.vm.counters.errors.keys().any(|k| k.3.contains("boom")));

    // A host callback of a replaced proc (`call_sync`).
    assert_eq!(num(&on.call("/datum/shape/proc/area", vec![])), 0.0, "src is null here: w and h read null");

    // Falling through to the DM body for a case the Rust leaves alone (verified too).
    on.vm.set_replacement_verify(true);
    let v = on.call("/proc/drive_sig", vec![Value::Num(3.0)]);
    assert_eq!(on.text(&v), "n3");
    let v = on.call("/proc/drive_sig", vec![Value::text("x")]);
    assert_eq!(on.text(&v), "other");
    assert_eq!(on.calls("sig"), 2);
    assert_eq!(on.vm.replacement_fallbacks().iter().find(|r| r.0 == "sig").map(|r| r.1), Some(1));
    assert_eq!(on.vm.replacement_verify_failures(), 1, "only the wrong_list failure above");
    on.vm.set_replacement_verify(false);

    // BWORLD_REPLACE-style selection: only `area`.
    let mut one = Fixture::new(&a);
    let r = one.vm.install_replacements_named(TABLE, &lock, &["area"]);
    assert_eq!(r.installed, vec!["area"]);
    assert_eq!(r.skipped.len(), TABLE.len() - 1);

    // The lock: an edited body and an added override both make an entry stale; the DM runs.
    let b = compile("b", &dm_b());
    let mut stale = Fixture::new(&b);
    let r = stale.vm.install_replacements_named(TABLE, &lock, &names(TABLE));
    eprintln!("{}\n{:?}", r.summary(), r.stale);
    assert!(r.stale.iter().any(|l| l == "replace: stale /datum/shape/proc/describe: body changed (production build)"), "{:?}", r.stale);
    assert!(r.stale.iter().any(|l| l == "replace: stale /datum/shape/proc/weight: override added at /datum/shape/square/weight"), "{:?}", r.stale);
    assert!(!r.installed.contains(&"describe".to_string()) && !r.installed.contains(&"sum".to_string()));
    assert!(r.installed.contains(&"area".to_string()));
    let sq = stale.make("/datum/shape/square");
    let v = stale.call("/proc/drive_describe", vec![sq]);
    assert_eq!(stale.text(&v), "square-2", "the stale entry falls back to the edited DM");
    assert_eq!(stale.calls("describe"), 0);
}

/// One lock holds on a unit-test build and a production build whose bodies differ (`#ifdef UNIT_TESTS` code): `--update` over
/// both images writes `body@test` / `body@production` for the body that differs and one `body` line for the rest; each build
/// installs against its own hash, and an edit in one build is stale there only.
#[test]
fn one_lock_holds_on_the_test_and_the_production_build() {
    let production = compile("prod", DM_A);
    let test_src = DM_A.replace("return \"[name_part()]:[w]\"", "var/probe = w\n\treturn \"[name_part()]:[probe]\"") + "\n/datum/unit_test\n";
    let test = compile("test", &test_src);
    assert_eq!(rustydream_bvm::replace::build_variant(&test), "test");
    assert_eq!(rustydream_bvm::replace::build_variant(&production), "production");
    let (lock, _) = render_lock(&[&test, &production], TABLE).unwrap();
    eprintln!("{lock}");
    assert!(lock.contains("  body@test /datum/shape/proc/describe "), "{lock}");
    assert!(lock.contains("  body@production /datum/shape/proc/describe "), "{lock}");
    assert!(lock.contains("  body /datum/shape/proc/area "), "a body the same in both builds is one line: {lock}");
    assert!(render_lock(&[&production, &production], TABLE).is_err(), "two images of one build");
    for image in [&test, &production] {
        let mut f = Fixture::new(image);
        let r = f.vm.install_replacements_named(TABLE, &lock, &names(TABLE));
        assert!(r.stale.is_empty(), "{:?}", r.stale);
        assert!(r.installed.contains(&"describe".to_string()));
    }
    // The test build's body edited again: stale in the test build, named so.
    let edited = compile("test2", &test_src.replace("var/probe = w", "var/probe = w + 0"));
    let mut f = Fixture::new(&edited);
    let r = f.vm.install_replacements_named(TABLE, &lock, &names(TABLE));
    assert!(r.stale.iter().any(|l| l == "replace: stale /datum/shape/proc/describe: body changed (test build)"), "{:?}", r.stale);
}
