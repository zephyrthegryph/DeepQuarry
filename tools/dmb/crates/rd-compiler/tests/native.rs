use dm_preprocess::SourceProvider;
use rd_compiler::Compiler;
use rustydream_image::{Operand, ProcId, ProgramImage};
use std::{path::Path, time::Instant};
struct Input<'a>(&'a str);
impl SourceProvider for Input<'_> {
    fn read(&self, _: &Path) -> Result<String, String> {
        Ok(self.0.into())
    }
}
fn build(c: &Compiler, src: &str) -> Result<rd_compiler::Build, String> {
    let rev = c.index(Path::new("unit.dme"), &Input(src), &Default::default(), 2)?;
    c.compile(&rev)
}
#[test]
fn relocation_and_undo() {
    let c = Compiler::default();
    let src = "/proc/twice(n)\n\treturn n * 2\n/proc/value()\n\treturn twice(21)\n";
    let base = build(&c, src).unwrap();
    assert_eq!(base.lowered, 2);
    let bytes = base.image.to_bytes();
    assert_eq!(ProgramImage::from_bytes(&bytes).unwrap(), base.image);
    let edit = build(&c, &src.replace("21", "22")).unwrap();
    assert_eq!(edit.lowered, 1);
    assert_eq!(edit.reused_code, 1);
    assert_ne!(edit.image.to_bytes(), bytes);
    let reordered = build(&c, &format!("/proc/new_name()\n\treturn 4\n{src}")).unwrap();
    assert_eq!(reordered.lowered, 1);
    assert!(reordered.image.procs[2]
        .code
        .iter()
        .any(|i| i.operands.contains(&Operand::Proc(ProcId(1)))));
    let undo = build(&c, src).unwrap();
    assert_eq!(undo.lowered, 0);
    assert_eq!(undo.reused_code, 2);
    assert_eq!(undo.image.to_bytes(), bytes);
}
#[test]
fn variants() {
    let c = Compiler::default();
    let input=Input("/proc/choice()\n#ifdef CITESTING\n\treturn 3\n#else\n\treturn 5\n#endif\n/proc/common()\n\treturn 7\n");
    let path = Path::new("unit.dme");
    let a = c.index(path, &input, &Default::default(), 2).unwrap();
    let b = c
        .index(path, &input, &[("CITESTING".into(), "1".into())].into(), 2)
        .unwrap();
    let x = c.compile(&a).unwrap();
    let y = c.compile(&b).unwrap();
    assert_eq!(y.lowered, 1);
    assert_ne!(x.image, y.image);
}
#[test]
fn control_flow() {
    let out=build(&Compiler::default(),"/proc/calc(x)\n\tvar/n = 0\n\twhile(x > 0)\n\t\tn += x\n\t\tx -= 1\n\tif(n == 0)\n\t\treturn \"empty\"\n\treturn n\n").unwrap();
    assert!(out.image.strings.contains(&b"empty".to_vec()));
    assert!(out.image.procs[0].code.iter().any(|i| i.opcode == 0xf8));
}
#[test]
fn rejected_revisions_do_not_publish() {
    let c = Compiler::default();
    let src = "/proc/x()\n\treturn missing()\n";
    assert!(build(&c, src).err().unwrap().contains("unresolved"));
    assert!(build(&c, "/proc/x()\n\treturn 2\n/proc/x()\n\treturn 1\n").is_err());
    assert!(build(&c, "/obj/test\n\tvar/a = missing()\n").is_err());
    assert!(build(&c, &format!("{src}/proc/missing()\n\treturn 0\n")).is_ok());
}
#[test]
#[ignore = "full checkout frontend measurement"]
fn station_index() {
    let c = Compiler::default();
    let timer = Instant::now();
    let root = Path::new(env!("CARGO_MANIFEST_DIR"))
        .ancestors()
        .nth(4)
        .unwrap();
    let flags = ["CBT", "CIBUILDING", "CITESTING", "DEBUG"]
        .map(|k| (k.into(), "1".into()))
        .into();
    let generation = std::sync::Arc::new(std::sync::atomic::AtomicU64::new(0));
    let snapshot = Snapshot {
        generation: generation.clone(),
        file: root.join("code/tests/unit_tests/p2_food_behaviour.dm"),
        files: Default::default(),
    };
    let mut ws = rd_compiler::Workspace::new(root.join("fluffstation.dme"), snapshot, 4).unwrap();
    let r = ws.update(&c, &flags).unwrap();
    eprintln!(
        "index only {:?} files={} declarations={} chunks={} parsed={}",
        timer.elapsed(),
        r.files,
        r.declarations(),
        r.chunks(),
        r.parsed
    );
    assert!(r.files > 8000);
    match c
        .compile_project(r, &dm_resources::capture::FileSystemCapture)
        .map(|(b, _)| b)
    {
        Ok(build) => eprintln!("full image: {} procedures", build.functions()),
        Err(reason) => eprintln!("full image rejected: {reason}"),
    }
    eprintln!("plan, expand, partition, parse {:?}", r.phases);
    let mut census: Vec<_> = r.audit().into_iter().collect();
    census.sort_by_key(|(_, count)| std::cmp::Reverse(*count));
    eprintln!(
        "local error census (excludes binding and linking): {} {:?}",
        census.iter().map(|(_, n)| n).sum::<usize>(),
        &census[..census.len().min(14)]
    );
    let before = r.declarations();
    generation.store(1, std::sync::atomic::Ordering::SeqCst);
    let r = ws.update(&c, &flags).unwrap();
    eprintln!(
        "edit phases {:?}, reused {} regions, parsed {} chunks",
        r.phases, r.reused_regions, r.parsed
    );
    assert_eq!(r.declarations(), before);
    assert!(r.reused_regions > 0);
    assert_eq!(r.parsed, 1);
    let mut variant = flags;
    variant.insert("CITESTING_FULL_MAP".into(), "1".into());
    let next = ws.update(&c, &variant).unwrap();
    eprintln!(
        "full-map index phases {:?} shared={} parsed={} files={}",
        next.phases,
        next.chunks() - next.parsed,
        next.parsed,
        next.files
    );
    assert!(next.chunks() - next.parsed > 0);
}

use std::{
    collections::{BTreeSet, HashMap},
    path::PathBuf,
    sync::{
        atomic::{AtomicU64, Ordering},
        Arc, Mutex,
    },
};

struct Snapshot {
    generation: Arc<AtomicU64>,
    file: PathBuf,
    files: Mutex<HashMap<PathBuf, Arc<str>>>,
}
impl dm_preprocess::SourceChanges for Snapshot {
    fn revision(&self) -> u64 {
        self.generation.load(Ordering::SeqCst)
    }
    fn changes_since(&self, from: u64) -> Option<Arc<BTreeSet<PathBuf>>> {
        Some(Arc::new(
            if self.generation.load(Ordering::SeqCst) == from {
                BTreeSet::new()
            } else {
                [self.file.clone()].into()
            },
        ))
    }
}
impl SourceProvider for Snapshot {
    fn read(&self, path: &Path) -> Result<String, String> {
        let hit = self.files.lock().unwrap().get(path).cloned();
        let original = match hit {
            Some(s) => s,
            None => {
                let s = dm_preprocess::FileSystem.read(path)?;
                self.files
                    .lock()
                    .unwrap()
                    .entry(path.into())
                    .or_insert_with(|| s.into())
                    .clone()
            }
        };
        if path == self.file && self.generation.load(Ordering::SeqCst) == 1 {
            let edit = original.replacen(
                "/obj/item/p2_hot_probe/is_hot()\n\treturn 1000",
                "/obj/item/p2_hot_probe/is_hot()\n\treturn 6111",
                1,
            );
            assert_ne!(edit, original.as_ref());
            Ok(edit)
        } else {
            Ok(original.to_string())
        }
    }
}
#[test]
fn inheritance_and_method_binding() {
    let c = Compiler::default();
    let out=build(&c,"/obj/item/child/score()\n\treturn points + 1\n/obj/item\n\tvar/points = 4\n/obj/item/child\n\tpoints = 6\n").unwrap();
    let ty = out.image.types.last().unwrap();
    assert_eq!(ty.procs, vec![ProcId(0)]);
    assert_eq!(
        ty.var_defaults[0].1,
        rustydream_image::Const::Number(6f32.to_bits())
    );
    assert!(build(&c, "/obj/item/child/score()\n\treturn points + 1\n").is_err());
}

#[test]
fn concurrent_owners_rebind_calls_and_do_not_pin_dead_images() {
    let c = Compiler::default();
    let jobs: Vec<_> = std::thread::scope(|scope| {
        let jobs: Vec<_> = (0..8)
            .map(|i| {
                let c = &c;
                scope.spawn(move || {
                    let prefix = if i % 2 == 0 {
                        ""
                    } else {
                        "/proc/first()\n\treturn 123\n"
                    };
                    build(
                        c,
                        &format!("{prefix}/proc/a()\n\treturn b()\n/proc/b()\n\treturn 10\n"),
                    )
                    .unwrap()
                })
            })
            .collect();
        jobs.into_iter().map(|j| j.join().unwrap()).collect()
    });
    assert_eq!(jobs.iter().map(|b| b.lowered).sum::<usize>(), 3);
    for (i, b) in jobs.iter().enumerate() {
        assert!(b.image.procs[i % 2].code[0]
            .operands
            .contains(&Operand::Proc(ProcId(1 + (i % 2) as u32))));
    }
    drop(jobs);
    c.collect();
    assert_eq!(
        build(&c, "/proc/a()\n\treturn b()\n/proc/b()\n\treturn 10\n")
            .unwrap()
            .lowered,
        2
    );
}
#[test]
fn changed_line_count_matches_fresh_after_journal_gap() {
    #[derive(Clone)]
    struct Project(Arc<AtomicU64>);
    impl dm_preprocess::SourceChanges for Project {
        fn revision(&self) -> u64 {
            self.0.load(Ordering::SeqCst)
        }
        fn changes_since(&self, _: u64) -> Option<Arc<BTreeSet<PathBuf>>> {
            if self.0.load(Ordering::SeqCst) == 2 {
                return None;
            }
            Some(Arc::new([PathBuf::from("body.dm")].into()))
        }
    }
    impl SourceProvider for Project {
        fn read(&self, p: &Path) -> Result<String, String> {
            match p.to_str().unwrap() {
                "root.dme" => {
                    Ok("#include \"head.dm\"\n#include \"body.dm\"\n#include \"end.dm\"\n".into())
                }
                "body.dm" => Ok(match self.0.load(Ordering::SeqCst) {
                    0 => "/proc/key()\n\treturn 1\n",
                    1 => "/proc/key()\n\t// moved\n\treturn 1234567\n",
                    2 => "/proc/key()\n\treturn 7\n",
                    _ => "#include \"missing.dm\"\n",
                }
                .into()),
                "head.dm" | "end.dm" => Ok((0..200)
                    .map(|i| {
                        format!(
                            "/proc/p{}_{i}()\n\treturn {i}\n",
                            p.file_stem().unwrap().to_str().unwrap()
                        )
                    })
                    .collect()),
                _ => Err("missing file".into()),
            }
        }
    }
    let c = Compiler::default();
    let p = Project(Arc::new(AtomicU64::new(0)));
    let root = Path::new("root.dme");
    let mut w = rd_compiler::Workspace::new(root.to_owned(), p.clone(), 2).unwrap();
    let mut last = None;
    for i in 0..3 {
        p.0.store(i, Ordering::SeqCst);
        let r = w.update(&c, &Default::default()).unwrap();
        let fresh = Compiler::default();
        let expected = fresh.index(root, &p, &Default::default(), 2).unwrap();
        r.compare(&expected).unwrap();
        let build = c.compile(r).unwrap();
        if i > 0 {
            assert_eq!(build.lowered, 1);
            assert_eq!(build.reused_code, 400)
        }
        assert_eq!(build.image, fresh.compile(&expected).unwrap().image);
        last = Some(build);
    }
    p.0.store(3, Ordering::SeqCst);
    assert!(w.update(&c, &Default::default()).is_err());
    assert_eq!(
        c.compile(w.current().unwrap()).unwrap().image,
        last.unwrap().image
    )
}

#[test]
fn inherited_method_shadows_global_without_stale_operands() {
    let c = Compiler::default();
    let src="/var/score = 1\n/proc/bump()\n\tscore += 1\n\treturn score\n/obj/item/value()\n\treturn bump()\n";
    let base = build(&c, src).unwrap();
    let changed = build(&c, &format!("{src}/obj/proc/bump()\n\treturn 9\n")).unwrap();
    assert_eq!(base.image.procs[1].code[0].opcode, 0x30);
    assert_eq!(changed.image.procs[1].code[0].opcode, 0x29);
    assert_eq!(changed.lowered, 1);
    assert_eq!(changed.reused_code, 1);
    assert_eq!(changed.image.globals.len(), 1);
    assert_eq!(changed.image.procs[1].code[0].operands[1], Operand::Word(0));
    assert_eq!(build(&c, src).unwrap().image, base.image);
}

#[test]
fn type_global_list_initialized_once() {
    let out=build(&Compiler::default(),"/datum/stock/var/global/list/food = list(\"apple\", list(1,2))\n/datum/stock/proc/items()\n\treturn food\n").unwrap();
    let im = out.image;
    let d = im.types.last().unwrap().var_decls[0];
    assert_eq!(d.flags & 1, 1);
    assert_eq!(im.globals[0].name, d.name);
    let init = &im.procs[im.world.global_init.unwrap().index()];
    assert_eq!(init.owner, rustydream_image::ProcOwner::Generated);
    assert_eq!(
        init.code.iter().map(|i| i.opcode).collect::<Vec<_>>(),
        [0x60, 0x60, 0x60, 0x1a, 0x1a, 0x34, 0]
    );
    assert_eq!(ProgramImage::from_bytes(&im.to_bytes()).unwrap(), im);
}

#[test]
fn constructor_binds_after_declarations() {
    let c = Compiler::default();
    let out = build(&c, "/var/datum/a/current = new\n/datum/a\n").unwrap();
    let init = &out.image.procs[out.image.world.global_init.unwrap().index()];
    assert_eq!(init.code[1].opcode, 0x01);
    assert!(build(&c, "/var/datum/a/current = new\n").is_err());
}

#[test]
fn annotations_bind_to_the_correct_slot() {
    let out=build(&Compiler::default(),"/datum/x\n\tvar/name as text\n\tvar/count = 2 as num\n/proc/show(mob/m, t as text|null, n as num) as text\n\treturn \"as text\"\n").unwrap();
    assert_eq!(
        out.image.procs[0]
            .params
            .iter()
            .map(|p| p.type_flags)
            .collect::<Vec<_>>(),
        [1, 132, 8]
    );
    assert_eq!(out.image.types.last().unwrap().var_decls.len(), 2);
}

#[test]
fn accesses_and_comparisons_follow_vm_stack_rules() {
    let out = build(
        &Compiler::default(),
        "/proc/test(o, list/l)\n\tl[1] = o.name\n\treturn l[1] == 4 || o.check(5)\n",
    )
    .unwrap();
    let code = &out.image.procs[0].code;
    let ops = code.iter().map(|i| i.opcode).collect::<Vec<_>>();
    assert!(ops.windows(4).any(|w| w == [0x37, 0x51, 0x36, 0xb2]));
    assert!(ops.contains(&0x7b) && ops.contains(&0x7c));
    assert!(code.iter().any(|i| i.opcode == 0x29
        && matches!(i.operands.as_slice(), [Operand::Var(_), Operand::Word(1)])));
}

#[test]
fn verb_defaults_and_scopes() {
    let c = Compiler::default();
    let b = build(
        &c,
        r#"/mob/verb/example(a = list(1,2), n = 0 as num)
    set name = "Test"
    set hidden = 1
    if(n)
        var/list/a = list(2)
        return "value [a]"
    return a
"#,
    )
    .unwrap();
    let p = &b.image.procs[0];
    assert!(p.is_verb);
    assert_eq!(p.params.len(), 2);
    assert_eq!(p.flags_extended, Some((5, 0)));
    assert_eq!(p.locals.len(), 1);
    assert_eq!(p.code.iter().filter(|i| i.opcode == 0x9e).count(), 2);
    assert_eq!(
        ProgramImage::from_bytes(&b.image.to_bytes()).unwrap(),
        b.image
    );
}

#[test]
fn nested_iteration() {
    let b=build(&Compiler::default(),"/proc/count(xs, ys)\n\tvar/n = 0\n\tfor(var/x in xs)\n\t\tfor(var/y in ys)\n\t\t\tif(y in xs)\n\t\t\t\tcontinue\n\t\t\tn++\n\t\t\tif(n>4)\n\t\t\t\tbreak\n\treturn n\n").unwrap();
    let code = &b.image.procs[0].code;
    assert_eq!(code.iter().filter(|i| i.opcode == 0x55).count(), 2);
    assert_eq!(code.iter().filter(|i| i.opcode == 0x54).count(), 2);
}

#[test]
fn scoped_statics_and_range_switch() {
    let b=build(&Compiler::default(),"/datum/a/var/static/count = 1\n/datum/b/var/static/count = 2\n/datum/a/proc/f()\n\treturn count\n/datum/b/proc/g()\n\treturn count\n/proc/run()\n\tfor(var/i in 1 to 10)\n\t\tswitch(i)\n\t\t\tif(1,2)\n\t\t\t\tcontinue\n\t\t\tif(3 to 5)\n\t\t\t\tbreak\n\treturn 3\n").unwrap();
    assert_ne!(b.image.procs[0].code, b.image.procs[1].code);
    assert!(b.image.procs[2].code.iter().any(|i| i.opcode == 0xfd));
}

fn run_number(source: &str) -> f32 {
    use rustydream_bvm::{conformance::MemHost, Scheduler, Value, Vm};
    let out = build(&Compiler::default(), source).unwrap();
    let im = std::sync::Arc::new(ProgramImage::from_bytes(&out.image.to_bytes()).unwrap());
    let mut vm = Vm::new(im.clone());
    let mut host = MemHost::new(im);
    vm.run_global_init(&mut host).unwrap();
    let entry = vm.find_global_proc(b"entry").unwrap();
    let result = Scheduler::new()
        .call(&mut vm, &mut host, entry, Value::Null, vec![])
        .unwrap();
    match result {
        Value::Num(v) => v,
        _ => panic!("expected number, got {result:?}"),
    }
}
#[test]
fn execute_native() {
    assert_eq!(
        run_number("/proc/times(a,b=7)\n\treturn a*b\n/proc/entry()\n\treturn times(6)\n"),
        42.
    );
    assert_eq!(run_number("/proc/entry()\n\tvar/s=0\n\tfor(var/i in 1 to 10)\n\t\tswitch(i)\n\t\t\tif(1,2)\n\t\t\t\tcontinue\n\t\t\tif(5 to 6)\n\t\t\t\tbreak\n\t\ts+=i\n\treturn s\n"),7.);
    assert_eq!(run_number("/proc/entry()\n\tvar/n=0\n\tfor(var/x in list(1,2,3))\n\t\tfor(var/y in list(1,3))\n\t\t\tif(x==y)\n\t\t\t\tcontinue\n\t\t\tn++\n\treturn n\n"),4.);
}

#[test]
fn asset_bindings_follow_snapshot() {
    let c = Compiler::default();
    let r = c
        .index(
            Path::new("unit.dme"),
            &Input("/obj/widget\n\ticon = 'widget.dmi'\n/proc/example()\n\treturn 'widget.dmi'\n"),
            &Default::default(),
            1,
        )
        .unwrap();
    assert!(c.compile(&r).is_err());
    let first = c.compile_with_assets(&r, &[("widget.dmi", 12, 3)]).unwrap();
    let second = c
        .compile_with_assets(&r, &[("new.dmi", 45, 3), ("widget.dmi", 15, 3)])
        .unwrap();
    assert_eq!(second.lowered, 0);
    assert_ne!(first.image.procs[0].code, second.image.procs[0].code);
    assert_eq!(second.image.types.last().unwrap().icon.unwrap().index(), 1);
}
#[test]
fn null_safe_call_skips_side_effects() {
    assert_eq!(
        run_number("/proc/entry()\n\tvar/x = null\n\tvar/i = 1\n\tx?.run(i++)\n\treturn i\n"),
        1.
    );
}

#[test]
fn dimensioned_variables() {
    assert_eq!(
        run_number("/proc/entry()\n\tvar/x[3]\n\treturn length(x)\n"),
        3.
    );
    let b = build(
        &Compiler::default(),
        "/obj/test/var/list/buffers[3]\n/obj/test/proc/f()\n\treturn /obj/test::buffers\n",
    )
    .unwrap();
    assert_eq!(b.image.procs.len(), 2);
}

#[test]
fn static_cells_and_exception_handlers() {
    assert_eq!(run_number("/savefile/byond_version = 516\n/proc/add()\n\tvar/static/count=0\n\treturn ++count\n/proc/entry()\n\treturn add()+add()\n"),3.);
    assert_eq!(
        run_number(
            "/proc/entry()\n\ttry\n\t\tthrow 42\n\tcatch(var/e)\n\t\treturn e\n\treturn 0\n"
        ),
        42.
    );
}

#[test]
fn indexed_and_dynamic() {
    assert_eq!(run_number("/proc/add(x)\n\treturn x+1\n/proc/entry()\n\tvar/list/xs=list(1,2)\n\tvar/i=1\n\txs[i++] += 40\n\treturn call(/proc/add)(xs[i-1])\n"),42.);
    let im = build(
        &Compiler::default(),
        "/obj/base/sub\n\tinvisibility = 0\n/obj/base\n\tinvisibility = 1\n\tdensity = 1\n",
    )
    .unwrap()
    .image;
    assert_eq!(im.types.last().unwrap().flags & 6, 6);
}

#[test]
fn c_loop_and_mob_settings() {
    assert_eq!(
        run_number("/proc/entry()\n\tvar/s=0\n\tfor(var/i=0;i<4;i++)\n\t\ts+=i\n\treturn s\n"),
        6.
    );
    let im = build(
        &Compiler::default(),
        "/mob/x\n\tsee_in_dark=5\n/mob\n\tsee_invisible=15\n",
    )
    .unwrap()
    .image;
    assert_eq!(
        im.types
            .last()
            .unwrap()
            .mob
            .as_ref()
            .unwrap()
            .extended_sight,
        Some((128, 5, 15))
    );
}

#[test]
fn parent_graph_and_index_side_effects() {
    let c = Compiler::default();
    assert!(build(
        &c,
        "/datum/a\n\tparent_type=/datum/b\n/datum/b\n\tparent_type=/datum/a\n"
    )
    .err()
    .unwrap()
    .contains("cycle"));
    let b = build(&c, "/obj/a\n\tparent_type=/obj/b\n/obj/b\n\tdensity=1\n").unwrap();
    assert_eq!(b.image.types[b.image.types.len() - 2].flags & 2, 2);
    assert_eq!(run_number("/proc/entry()\n\tvar/list/x=list(3)\n\tvar/n=x[1]++\n\tvar/i=1\n\ti ||= n++\n\treturn x[1]*10+n\n"),43.);
}

#[test]
#[ignore = "strict integration gate, must emit a complete station image"]
fn station_image() -> Result<(), String> {
    check_station(&["CBT", "CIBUILDING", "CITESTING", "DEBUG"])
}
#[test]
#[ignore = "production station image and initialization"]
fn production_image() -> Result<(), String> {
    check_station(&["CBT"])
}
fn check_station(defines: &[&str]) -> Result<(), String> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"))
        .ancestors()
        .nth(4)
        .unwrap();
    let snapshot = std::env::var_os("RD_COMPARE_BUNDLE")
        .and_then(|p| Path::new(&p).parent().map(|d| d.join("verified-inputs")))
        .filter(|p| p.is_dir());
    let root = snapshot.as_deref().unwrap_or(root);
    let c = Compiler::default();
    let flags = defines
        .iter()
        .map(|k| (k.to_string(), "1".into()))
        .collect();
    let rev = c.index(
        &root.join("fluffstation.dme"),
        &dm_preprocess::FileSystem,
        &flags,
        4,
    )?;
    let (build, capture) = c.compile_project(&rev, &dm_resources::capture::FileSystemCapture)?;
    assert!(!capture.resources.inputs.is_empty());
    assert!(build.functions() > 10_000);
    assert!(!build.image.map.runs.is_empty());
    let image = ProgramImage::from_bytes(&build.image.to_bytes()).map_err(|e| format!("{e:?}"))?;
    if let Some(dir) = std::env::var_os("RD_BOOT_FIXTURE") {
        let dir = Path::new(&dir);
        std::fs::create_dir(dir).map_err(|e| e.to_string())?;
        std::fs::write(dir.join("program.img"), build.image.to_bytes())
            .map_err(|e| e.to_string())?;
        std::fs::write(
            dir.join("program.rsc"),
            capture.resources.rsc_bytes().map_err(|e| e.to_string())?,
        )
        .map_err(|e| e.to_string())?;
    }
    if let Some(dir) = std::env::var_os("RD_COMPARE_BUNDLE") {
        let path = Path::new(&dir);
        let (published, source) = rustydream_image::open::open(&path.join("program.rdpack"))
            .map_err(|e| format!("bundle read: {e:?}"))?;
        assert_eq!(source, rustydream_image::open::Source::Image);
        if published != image {
            return Err("daemon and fresh compiler images differ".into());
        }
        let archive = capture.resources.rsc_bytes().map_err(|e| e.to_string())?;
        if std::fs::read(path.join("program.rsc")).map_err(|e| e.to_string())? != archive {
            return Err("daemon and fresh compiler archives differ".into());
        }
    }
    validate_operands(&image)?;
    if std::env::var_os("RD_CHECK_GLOBAL_INIT").is_some() {
        assert!(image.world.global_init.is_some());
        let image = std::sync::Arc::new(image.clone());
        let mut vm = rustydream_bvm::Vm::new(image.clone());
        let mut host = rustydream_bvm::conformance::MemHost::new(image);
        vm.run_global_init(&mut host)
            .map_err(|e| format!("startup: {e:?}"))?;
    }
    assert_eq!(image, build.image);
    Ok(())
}

#[test]
fn map_grid_order_and_overrides() {
    struct P;
    impl dm_resources::capture::CaptureProvider for P {
        fn read_candidate(&self, p: &Path) -> std::io::Result<Option<dm_resources::SharedBytes>> {
            let data = match p.file_name().and_then(|s| s.to_str()) {
                Some("a.dmm") => {
                    r#""a"=(/obj/t{v=2},/turf/a,/area/a)
"b"=(/turf/b,/area/a)
(1,1,1)={"
aa
bb
"}"#
                }
                Some("b.dmm") => {
                    r#""q"=(/turf/a,/area/a)
(1,1,1)={"qq"}"#
                }
                _ => return Ok(None),
            };
            Ok(Some(data.as_bytes().into()))
        }
    }
    let c = Compiler::default();
    let source =
        "/obj/t/var/v = 1\n/turf/a\n/turf/b\n/area/a\n#include \"a.dmm\"\n#include \"b.dmm\"\n";
    let r = c
        .index(
            &std::env::current_dir().unwrap().join("unit.dme"),
            &Input(source),
            &Default::default(),
            1,
        )
        .unwrap();
    let im = c.compile_project(&r, &P).unwrap().0.image;
    assert_eq!(im.map.dimensions, [2, 2, 2]);
    assert_eq!(im.map.runs.len(), 4);
    assert!(im.map.runs[0].contents.is_none());
    let id = im.map.contents[im.map.runs[1].contents.unwrap().index()][0];
    assert!(im.instances[id.index()].init.is_some());
    assert_eq!(im.map.runs[1].turf, im.map.runs[2].turf);
    assert!(im.types.iter().all(|t| t.initializer.is_none()));
}

#[test]
fn publication_is_transactional() {
    let c = Compiler::default();
    let mut p = rd_compiler::Publication::default();
    let src = "/proc/value(x)\n\treturn x + 1\n/proc/entry()\n\treturn value(10)\n";
    let index = |s: &str| {
        c.index(Path::new("unit.dme"), &Input(s), &Default::default(), 1)
            .unwrap()
    };
    p.publish(&c, &index(src)).unwrap();
    assert!(p.relinked());
    let edited = src.replace("10", "21 * 2");
    let check = p.publish(&c, &index(&edited)).unwrap().image.to_bytes();
    assert_eq!(
        check,
        build(&Compiler::default(), &edited)
            .unwrap()
            .image
            .to_bytes()
    );
    assert!(!p.relinked());
    assert_eq!(p.changed(), [1]);
    let invalid = src.replace("+ 1", "+ 4").replace("value(10)", "missing(0)");
    assert!(p.publish(&c, &index(&invalid)).is_err());
    assert_eq!(check, p.current().unwrap().image.to_bytes());
    let reordered = format!("/proc/newproc()\n\treturn 3\n{src}");
    p.publish(&c, &index(&reordered)).unwrap();
    assert!(p.relinked());
    assert_eq!(
        p.current().unwrap().image.to_bytes(),
        build(&Compiler::default(), &reordered)
            .unwrap()
            .image
            .to_bytes()
    );
}

#[test]
fn world_and_pair_iteration() {
    let b=build(&Compiler::default(),"/world\n\tmob=/mob/start\n\tview=\"13x15\"\n\tfps=40\n/mob/start\n/mob/verb/greet(target in world)\n\treturn target\n").unwrap();
    assert_eq!(b.image.world.view_dimensions, 0x0d0f);
    assert_eq!(b.image.world.tick_lag_ms, 25);
    assert_eq!(b.image.procs[0].params[0].value_source, 0x7f10);
    assert_eq!(run_number("/proc/entry()\n\tvar/n=0\n\tfor(var/key, value in list(a=1,b=2))\n\t\tn+=value\n\treturn n\n"),3.);
}

#[test]
fn parameter_sources_and_text() {
    let b=build(&Compiler::default(),"/obj/test\n\tdesc=\"left\" + \"right\"\n/mob/verb/test(n as num in list(1,2),)\n\tset src = usr\n\treturn n\n").unwrap();
    let p = &b.image.procs[0];
    assert_eq!(p.src_kind, 8);
    assert_eq!(p.params[0].source_proc, Some(ProcId(1)));
    assert_eq!(b.image.world.global_init, None);
}

#[test]
fn labeled_control() {
    assert_eq!(run_number("/proc/entry()\n\tvar/list/x=list(0)\n\touter:\n\t\tfor(var/i in 1 to 3)\n\t\t\tfor(var/j in list(1,2))\n\t\t\t\tx[1] ||= 5\n\t\t\t\tx[1]++\n\t\t\t\tcontinue outer\n\treturn x[1]\n"),8.);
}

#[test]
fn prototype_and_logical_index() {
    let b = build(
        &Compiler::default(),
        "/obj/a/var/v=1\n/proc/entry()\n\treturn new /obj/a{v=42}()\n",
    )
    .unwrap();
    assert_eq!(b.image.instances.len(), 1);
    assert_eq!(b.image.instances[0].init, Some(ProcId(1)));
    assert_eq!(b.image.world.global_init, None);
}

#[test]
fn inferred_owner_and_initial() {
    assert_eq!(run_number("/datum/sample\n\tvar/value=42\n/proc/entry()\n\tvar/datum/sample/x=new()\n\tx.value=13\n\treturn istype(x) ? initial(x.value) : 0\n"),42.);
}
#[test]
fn same_owner_parent() {
    assert_eq!(run_number("/datum/sample/proc/number()\n\treturn 20\n/datum/sample/number()\n\treturn ..()+22\n/proc/entry()\n\tvar/datum/sample/x=new /datum/sample()\n\treturn x.number()\n"),42.);
}
#[test]
fn explicit_global_and_builtin_defaults() {
    assert_eq!(run_number("/var/v=36\n/proc/add(x)\n\treturn x+global.v\n/proc/entry()\n\tvar/v=2\n\treturn global.add(max(4, findtext(\"abcde!\", \"!\")))\n"),42.);
}
#[test]
fn client_settings_are_in_the_image() {
    let image = build(
        &Compiler::default(),
        "/client\n\tcontrol_freak=3\n\tshow_verb_panel=0\n\tpreload_rsc=2\n",
    )
    .unwrap()
    .image;
    assert_eq!(image.world.control, 3);
    assert_eq!(image.header.flags & 0x1c00, 0x1400);
}

fn validate_operands(image: &ProgramImage) -> Result<(), String> {
    use Operand::*;
    let mut errors = std::collections::BTreeMap::new();
    for (i, p) in image.procs.iter().enumerate() {
        for (pc, ins) in p.code.iter().enumerate() {
            let Some(spec) = rustydream_bvm::ops::lookup(ins.opcode) else {
                return Err(format!("unknown opcode {:x} proc {i} pc {pc}", ins.opcode));
            };
            let shape = spec.shape.trim_matches('-');
            let valid = ins.operands.len() == shape.len()
                && ins
                    .operands
                    .iter()
                    .zip(shape.bytes())
                    .all(|(operand, tag)| match operand {
                        Word(_) => tag == b'u',
                        Var(_) => tag == b'v',
                        Value(_) => tag == b'V',
                        Target(t) => tag == b'u' && (*t as usize) < p.code.len(),
                        Str(id) => tag == b'u' && id.index() < image.strings.len(),
                        Proc(id) => tag == b'u' && id.index() < image.procs.len(),
                        Switch { .. } => tag == b'S',
                        PickSwitch { .. } => tag == b'P',
                        RangeSwitch { .. } => tag == b'R',
                        PickProb(targets) => {
                            tag == b'Q' && targets.iter().all(|t| (*t as usize) < p.code.len())
                        }
                    });
            if !valid {
                errors.entry(spec.name).or_insert_with(|| {
                    format!(
                        "{i}:{pc} expected {shape} got {ins:?} length {}",
                        p.code.len()
                    )
                });
            }
        }
    }
    if errors.is_empty() {
        Ok(())
    } else {
        Err(format!("{errors:?}"))
    }
}

#[test]
fn packed_body_edits_recover_from_corrupt_and_missing_pages() {
    use rustydream_image::pages::{self, PackedBase, PROCEDURES_PER_PAGE};
    use sha2::{Digest, Sha256};
    use std::fs;
    let dir = std::env::temp_dir().join(format!(
        "rd-packed-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    fs::create_dir(&dir).unwrap();
    let c = Compiler::default();
    let mut src = String::new();
    for i in 0..(PROCEDURES_PER_PAGE * 2 + 1) {
        src.push_str(&format!("/proc/f{i}()\n\treturn {i}\n"));
    }
    let original = build(&c, &src).unwrap().image;
    let next = build(&c, &src.replace("return 128\n", "return 777\n"))
        .unwrap()
        .image;
    let path = dir.join("base/program.rdpack");
    let run = |jobs: &mut [pages::PageJob<'_>]| jobs.iter_mut().for_each(pages::PageJob::run);
    pages::save_packed(&path, &original, None, run).unwrap();
    let digest = Sha256::digest(fs::read(&path).unwrap()).into();
    let segment = dir.join("base/.rdpages/proc-00000000.bin");
    let initial = fs::read(&segment).unwrap();
    for (mode, expected) in [
        ("good", 2),
        ("bad", 1),
        ("deleted", 0),
        ("wrongmanifest", 0),
    ] {
        match mode {
            "bad" => {
                let mut data = initial.clone();
                data[0] ^= 1;
                fs::write(&segment, data).unwrap();
            }
            "deleted" => fs::remove_file(&segment).unwrap(),
            "wrongmanifest" => fs::write(&segment, &initial).unwrap(),
            _ => {}
        }
        let output = dir.join(mode).join("program.rdpack");
        let base = PackedBase {
            manifest: &path,
            digest: if mode == "wrongmanifest" {
                [0; 32]
            } else {
                digest
            },
            changed: &[128],
        };
        let stats = pages::save_packed(&output, &next, Some(base), run).unwrap();
        assert_eq!(stats.skipped_proc_pages, expected);
        assert_eq!(pages::load(&output).unwrap(), next);
    }
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn reopened_parent_and_explicit_builtin_resets() {
    let source = "/obj/base/child\n\ticon_state = null\n/obj/base/child/reset\n\tdir = 2\n\tlayer = 0\n\ticon_state = null\n\ticon_state = \"different\"\n/obj/base\n\tdir = 8\n\tlayer = 7\n\ticon_state = \"base\"\n";
    let im = build(&Compiler::default(), source).unwrap().image;
    let lookup = |path: &str| {
        im.types
            .iter()
            .find(|t| im.strings[t.path.index()] == path.as_bytes())
            .unwrap()
    };
    let child = lookup("/obj/base/child");
    assert_eq!(child.dir, 8);
    assert_eq!(f32::from_bits(child.layer_bits), 7.);
    assert!(child.builtin_overrides.iter().any(
        |(k, v)| im.strings[k.index()] == b"icon_state" && *v == rustydream_image::Const::Null
    ));
    let reset = lookup("/obj/base/child/reset");
    assert_eq!(reset.dir, 2);
    assert_eq!(reset.layer_bits, 0);
    assert_eq!(reset.builtin_overrides.len(), 1);
    let (field, value) = reset.builtin_overrides[0];
    assert_eq!(im.strings[field.index()], b"icon_state");
    assert_eq!(
        value,
        rustydream_image::Const::Str(reset.icon_state.unwrap())
    );
    assert_eq!(im.strings[reset.icon_state.unwrap().index()], b"different");
}

#[test]
fn shared_image_detaches_for_variable_length_edit_and_keeps_asset_receipts() {
    use dm_resources::capture::CaptureProvider;
    use std::sync::atomic::{AtomicUsize, Ordering};
    struct Assets(AtomicUsize);
    impl CaptureProvider for Assets {
        fn read_candidate(&self, p: &Path) -> std::io::Result<Option<dm_resources::SharedBytes>> {
            self.0.fetch_add(1, Ordering::Relaxed);
            Ok((p.file_name().unwrap() == "sample.ogg").then(|| Vec::from(&b"sample"[..]).into()))
        }
    }
    let c = Compiler::default();
    let assets = Assets(AtomicUsize::new(0));
    let mut a = rd_compiler::ProjectPublication::new(&assets);
    let mut b = rd_compiler::ProjectPublication::new(&assets);
    let source = "/proc/value()\n\treturn 1\n/proc/sound_file()\n\treturn 'sample.ogg'\n";
    let index = |s: &str| {
        c.index(
            &std::env::current_dir().unwrap().join("unit.dme"),
            &Input(s),
            &Default::default(),
            1,
        )
        .unwrap()
    };
    let first = index(source);
    a.publish(&c, &first).unwrap();
    b.publish(&c, &index(source)).unwrap();
    assert!(std::ptr::eq(a.current().unwrap(), b.current().unwrap()));
    b.release_bound_image();
    assert!(b.current().is_none());
    let reads = assets.0.load(Ordering::Relaxed);
    assert_eq!(
        b.publish(&c, &first).unwrap().image,
        a.current().unwrap().image
    );
    assert_eq!(reads, assets.0.load(Ordering::Relaxed));
    struct Other;
    impl CaptureProvider for Other {
        fn read_candidate(&self, p: &Path) -> std::io::Result<Option<dm_resources::SharedBytes>> {
            Ok((p.file_name().unwrap() == "sample.ogg")
                .then(|| Vec::from(&b"alternate"[..]).into()))
        }
    }
    let mut different = rd_compiler::ProjectPublication::new(Other);
    let actual = &different.publish(&c, &first).unwrap().image;
    assert_eq!(actual, &c.compile_project(&first, &Other).unwrap().0.image);
    assert_ne!(actual.resources, a.current().unwrap().image.resources);
    // Re-emission after a code edit must match the complete RSC encoder.
    // Changing the asset provider invalidates the digest along with the bytes.
    let mut original = Vec::new();
    let original_info = different.write_archive(&mut original).unwrap();
    assert_eq!(original, different.capture().unwrap().resources.rsc_bytes().unwrap());
    assert_eq!(original_info, different.write_archive(std::io::sink()).unwrap());
    let mut changed = different.with_validated_reader(&assets);
    changed.invalidate_resources();
    changed.publish(&c, &first).unwrap();
    let mut fresh = Vec::new();
    let (size, hash) = changed.write_archive(&mut fresh).unwrap();
    assert_ne!(hash, original_info.1);
    assert_eq!(size, fresh.len());
    assert_eq!(fresh, changed.capture().unwrap().resources.rsc_bytes().unwrap());
    assert_eq!(&hash[..], &<sha2::Sha256 as sha2::Digest>::digest(&fresh)[..]);
    let calls = assets.0.load(Ordering::Relaxed);
    let edited = source.replace("return 1", "return 123456");
    a.publish(&c, &index(&edited)).unwrap();
    assert!(!a.relinked());
    assert_eq!(a.changed(), [0]);
    assert_ne!(a.current().unwrap().image, b.current().unwrap().image);
    assert_eq!(
        a.capture().unwrap().literals[0].span.start,
        b.capture().unwrap().literals[0].span.start + 5
    );
    let structural = format!("{edited}/proc/new_method()\n\treturn 2\n");
    a.publish(&c, &index(&structural)).unwrap();
    assert!(a.relinked());
    assert_eq!(assets.0.load(Ordering::Relaxed), calls);
    assert_eq!(
        a.current().unwrap().image,
        c.compile_project(&index(&structural), &assets)
            .unwrap()
            .0
            .image
    );
    assert_eq!(
        b.current().unwrap().image,
        c.compile_project(&first, &assets).unwrap().0.image
    );
    let reads = assets.0.load(Ordering::Relaxed);
    a.publish(&c, &first).unwrap();
    assert!(std::ptr::eq(a.current().unwrap(), b.current().unwrap()));
    assert_eq!(assets.0.load(Ordering::Relaxed), reads);
}

#[test]
fn world_methods_use_singleton_dispatch_and_preserve_overrides() {
    let b = build(&Compiler::default(),"/world/proc/Genesis()\n\treturn 7\n/world/Genesis()\n\treturn 9\n/world/New()\n\treturn Genesis()\n").unwrap();
    let vm = rustydream_bvm::Vm::new(std::sync::Arc::new(b.image));
    assert_eq!(vm.find_world_proc(b"Genesis").unwrap().index(), 1);
    assert_eq!(vm.find_world_proc(b"New").unwrap().index(), 2);
}

#[test]
fn mixed_positional_text_and_named_arguments() {
    let code =
        "/proc/f(label, value)\n\treturn value\n/proc/entry()\n\treturn f(\"fire\",value=42)\n";
    assert_eq!(run_number(code), 42.);
}

#[test]
fn world_initializer_sees_procedure_static_registry() {
    let world = "/var/start = world.Genesis()\n/world/proc/Genesis()\n\treturn registry()\n";
    let registry = "/proc/registry()\n\tvar/static/list/items = list()\n\treturn items\n";
    for source in [format!("{world}{registry}"), format!("{registry}{world}")] {
        let b = build(&Compiler::default(), &source).unwrap();
        let id = b.image.world.global_init.unwrap();
        let writes: Vec<_> = b.image.procs[id.index()]
            .code
            .iter()
            .filter(|i| i.opcode == 0x34)
            .flat_map(|i| i.operands.iter())
            .filter_map(|o| match o {
                rustydream_image::Operand::Var(rustydream_image::VarRef::Global(g)) => {
                    Some(g.index())
                }
                _ => None,
            })
            .collect();
        assert_eq!(writes, [1, 0]);
    }
}

#[test]
fn explicit_args_parameter_shadows_the_implicit_argument_vector() {
    use rustydream_image::VarRef;
    let b = build(&Compiler::default(), "/proc/explicit_args(t, list/args, children)\n\treturn args\n/proc/implicit_args(t, ...)\n\treturn args\n").unwrap();
    for (p, expected) in b.image.procs.iter().zip([VarRef::Arg(1), VarRef::Args]) {
        assert_eq!(p.code[0].operands, [Operand::Var(expected)]);
    }
}

#[test]
fn null_receiver_skips_chained_index() {
    assert_eq!(run_number("/proc/entry()\n\tvar/x = null\n\tvar/i = 1\n\tvar/r = x?.args[i++]\n\treturn i + isnull(r)\n"),2.);
}

#[test]
fn typed_icon_calls_bind_positional_host_operations() {
    let b=build(&Compiler::default(),"/proc/entry()\n\tvar/icon/device\n\tdevice = new(null)\n\tvar/icon/another = icon(device, frame = 1, dir = 2)\n\treturn device.IconStates()\n").unwrap();
    let code = &b.image.procs[0].code;
    assert_eq!(code.iter().filter(|i| i.opcode == 0xde).count(), 2);
    assert!(code.iter().any(|i| i.opcode == 0xdd));
}

#[test]
fn typed_matrix_operations_preserve_dynamic_dispatch_on_untyped_receivers() {
    let b=build(&Compiler::default(),"/proc/entry(matrix/m, other)\n\tm.Translate(1, 2)\n\tm.Turn(45)\n\tother.Translate(1, 2)\n").unwrap();
    let code = &b.image.procs[0].code;
    assert_eq!(code.iter().filter(|i| i.opcode == 0x12a).count(), 2);
    assert_eq!(code.iter().filter(|i| i.opcode == 0x29).count(), 1);
}

#[test]
fn builtin_vars_are_addressable_without_source_mentions() {
    let out = build(&Compiler::default(), "/obj/example\n").unwrap();
    for block in rustydream_image::builtin_vars::BLOCKS {
        for name in *block {
            assert!(
                out.image.strings.iter().any(|s| s == name.as_bytes()),
                "{name}"
            );
        }
    }
}

#[test]
fn stream_statements_and_icon_mutations_have_native_opcodes() {
    let c = Compiler::default();
    let b = build(&c, "/proc/load(savefile/s, icon/i, list/l, n)\n\ts[\"k\"] >> l[1]\n\ts[\"k\"] << n\n\ti.Blend(\"#ffffff\", 1, y = 3, x = 2)\n\treturn n >> 1\n").unwrap();
    let ops: Vec<_> = b.image.procs[0]
        .code
        .iter()
        .map(|insn| insn.opcode)
        .collect();
    assert_eq!(ops.iter().filter(|&&op| op == 0xb0).count(), 2);
    for op in [0xaf, 0x7c, 0x119, 0x83] {
        assert!(ops.contains(&op), "{ops:?}");
    }
}

#[test]
fn structural_publish_preserves_pages_and_truncates_the_tail() {
    use rustydream_image::pages::{self, PackedBase, PROCEDURES_PER_PAGE};
    use sha2::{Digest, Sha256};
    let dir = std::env::temp_dir().join(format!("rd-tail-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let c = Compiler::default();
    let mut p = rd_compiler::Publication::default();
    let mut previous = None;
    let n = PROCEDURES_PER_PAGE;
    for (step, count) in [n + 7, n * 2 + 1, n + 3, n + 4].into_iter().enumerate() {
        let src: String = (0..count).map(|i| format!("/proc/r{i}()\n\treturn {i}\n")).collect();
        let rev = c.index(Path::new("unit.dme"), &Input(&src), &Default::default(), 1).unwrap();
        p.publish(&c, &rev).unwrap();
        let manifest = dir.join(step.to_string()).join("program.rdpack");
        let base = previous.as_ref().map(|(path, digest): &(std::path::PathBuf, [u8; 32])| PackedBase {
            manifest: path, digest: *digest, changed: p.changed(),
        });
        let stats = pages::save_packed(&manifest, &p.current().unwrap().image, base, |jobs| {
            jobs.iter_mut().for_each(pages::PageJob::run)
        }).unwrap();
        if step > 0 {
            assert!(stats.skipped_proc_pages >= 1);
        }
        assert_eq!(pages::load(&manifest).unwrap(), build(&Compiler::default(), &src).unwrap().image);
        let digest = Sha256::digest(std::fs::read(&manifest).unwrap()).into();
        previous = Some((manifest, digest));
    }
    std::fs::remove_dir_all(dir).unwrap();
}

#[cfg(unix)]
#[test]
fn shared_publications_validate_whole_groups_before_reuse() {
    use rustydream_image::pages::{self, PackedBase};
    use sha2::{Digest, Sha256};
    use std::{fs, os::unix::fs::MetadataExt};
    let dir = std::env::temp_dir().join(format!("rd-share-{}", std::process::id()));
    let image = build(&Compiler::default(), "/proc/f()\n\treturn 7\n").unwrap().image;
    let run = |jobs: &mut [pages::PageJob<'_>]| jobs.iter_mut().for_each(pages::PageJob::run);
    let path = dir.join("base/program.rdpack");
    pages::save_packed_shared(&path, &image, None, true, run).unwrap();
    let digest = Sha256::digest(fs::read(&path).unwrap()).into();
    let segment = dir.join("base/.rdpages/proc-00000000.bin");
    for (step, share) in [true, false].into_iter().enumerate() {
        let output = dir.join(step.to_string()).join("program.rdpack");
        if !share {
            // Replace just the hint. Existing linked releases stay immutable.
            let mut data = fs::read(&segment).unwrap();
            data[0] ^= 1;
            fs::remove_file(&segment).unwrap();
            fs::write(&segment, data).unwrap();
            let mut mode = fs::metadata(&segment).unwrap().permissions();
            mode.set_readonly(true);
            fs::set_permissions(&segment, mode).unwrap();
        }
        let base = PackedBase { manifest: &path, digest, changed: &[] };
        pages::save_packed_shared(&output, &image, Some(base), true, run).unwrap();
        let linked = output.parent().unwrap().join(".rdpages/proc-00000000.bin");
        assert_eq!(fs::metadata(linked).unwrap().ino() == fs::metadata(&segment).unwrap().ino(), share);
        assert_eq!(pages::load(&output).unwrap(), image);
    }
    assert_eq!(pages::load(&dir.join("0/program.rdpack")).unwrap(), image);
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn detached_methods_relocate_and_refuse_changed_imports() {
    struct Assets;
    impl dm_resources::capture::CaptureProvider for Assets {
        fn read_candidate(&self, _: &Path) -> std::io::Result<Option<dm_resources::SharedBytes>> {
            Ok(None)
        }
    }
    let c = Compiler::default();
    let index = |src: &str| c.index(Path::new("unit.dme"), &Input(src), &Default::default(), 1).unwrap();
    let src = "/proc/twice(n)\n\treturn n * 2\n/proc/value()\n\treturn twice(21)\n";
    let mut state = rd_compiler::ProjectPublication::new(Assets);
    let mut prior = index(src);
    let mut image = state.publish(&c, &prior).unwrap().image.clone();
    state.compact(Default::default());
    assert!(state.current().is_none() && state.capture().is_none());
    for source in [src.replace("21", "120 + 3"), src.to_owned()] {
        let rev = index(&source);
        let edits = state.packed_edits(&c, &prior, &rev).unwrap();
        assert_eq!(edits.rows(), vec![1]);
        edits.patch(1, &mut image.procs[1]).unwrap();
        state.compact(edits);
        assert_eq!(image, build(&Compiler::default(), &source).unwrap().image);
        prior = rev;
    }
    for source in [src.replace("twice(21)", "value()"), src.replace("value()", "other()"),
                   src.replace("21", "'new.ogg'")] {
        assert!(state.packed_edits(&c, &prior, &index(&source)).is_none());
    }
}

#[test]
fn structural_relink_uses_validated_assets_and_matches_clean_output() {
    struct Assets;
    impl dm_resources::capture::CaptureProvider for Assets {
        fn read_candidate(&self, p: &Path) -> std::io::Result<Option<dm_resources::SharedBytes>> {
            Ok((p.file_name().unwrap() == "sample.ogg").then(|| Vec::from(&b"sample"[..]).into()))
        }
    }
    let c = Compiler::default();
    let index = |source: &str| c.index(Path::new("unit.dme"), &Input(source), &Default::default(), 1).unwrap();
    let src = "/proc/sound_file()\n\treturn 'sample.ogg'\n/proc/caller()\n\treturn sound_file()\n";
    let before = index(src);
    let mut previous = rd_compiler::ProjectPublication::new(Assets);
    previous.publish(&c, &before).unwrap();
    previous.compact(Default::default());
    let previous = previous.with_validated_reader(());
    let added = format!("/proc/added(x)\n\treturn x + 22\n{src}");
    let after = index(&added);
    assert!(before.same_resource_plan(&after));
    assert!(!before.same_resource_plan(&index(&src.replace("sample.ogg", "changed.ogg"))));
    let mut next = rd_compiler::ProjectPublication::new(Assets);
    next.relink_validated(&c, &after, &previous).unwrap();
    let fresh = Compiler::default();
    let clean = fresh.index(Path::new("unit.dme"), &Input(&added), &Default::default(), 1).unwrap();
    let mut full = rd_compiler::ProjectPublication::new(Assets);
    assert_eq!(next.current().unwrap().image, full.publish(&fresh, &clean).unwrap().image);
}

#[test]
fn compact_layout_proof_covers_forward_targets_and_partial_tail() {
    struct Assets;
    impl dm_resources::capture::CaptureProvider for Assets {
        fn read_candidate(&self, _: &Path) -> std::io::Result<Option<dm_resources::SharedBytes>> {
            Ok(None)
        }
    }
    let compiler = Compiler::default();
    let index = |source: &str| compiler.index(Path::new("unit.dme"), &Input(source), &Default::default(), 2).unwrap();
    let mut src = String::new();
    for n in 0..255 {
        src.push_str(&format!("/proc/probe{n}()\n    return {n}\n"));
    }
    src.push_str("/proc/caller()\n    return target()\n");
    let tail = "/proc/target()\n    return 3\n";
    let before = index(&format!("{src}{tail}"));
    let mut previous = rd_compiler::ProjectPublication::new(Assets);
    previous.publish(&compiler, &before).unwrap();
    previous.compact(Default::default());
    let previous = previous.with_validated_reader(());
    let after = index(&format!("{src}/proc/added()\n    return 2\n{tail}"));
    let mut next = rd_compiler::ProjectPublication::new(Assets);
    next.relink_validated(&compiler, &after, &previous).unwrap();
    assert!(next.changed().iter().all(|&i| i >= 128));
    assert!(next.changed().contains(&255));
    assert!(next.changed().contains(&257));
    // The stable path keeps target at 256, so even caller's page can be
    // reused. Moving two declarations in the tail must preserve that proof.
    let mut stable = rd_compiler::ProjectPublication::new(Assets);
    stable.relink_stable(&compiler, &after, &before, &previous, 257).unwrap();
    assert!(stable.changed().iter().all(|&i| i >= 256));
    let image = &stable.current().unwrap().image;
    assert_eq!(image.world.global_procs[256..], [ProcId(257), ProcId(256)]);
    assert!(image.procs[255].code.iter().any(|op| op.operands.contains(&Operand::Proc(ProcId(256)))));
    let rows = image.procs.len();
    stable.compact(Default::default());
    let mut restored = rd_compiler::ProjectPublication::new(Assets);
    restored.relink_stable(&compiler, &before, &after, &stable.with_validated_reader(()), rows).unwrap();
    assert!(restored.changed().iter().all(|&i| i >= 256));

    let mut clean = rd_compiler::ProjectPublication::new(Assets);
    assert_eq!(next.current().unwrap().image, clean.publish(&Compiler::default(), &after).unwrap().image);
}

#[test]
fn switching_defines_rechecks_macro_reads_and_restores_original() {
    let compiler = Compiler::default();
    let input = Input("/proc/value()\n    return FLAG\n/proc/common()\n    return 3\n");
    let path = Path::new("unit.dme");
    let config = |v: &str| [("FLAG".to_owned(), v.to_owned())].into();
    let first = compiler.index(path, &input, &config("1"), 2).unwrap();
    let baseline = compiler.compile(&first).unwrap();
    let second = compiler.index_validated(path, &input, &config("2"), 2, Some(&first), 2, Default::default()).unwrap();
    let changed = compiler.compile(&second).unwrap();
    assert_ne!(baseline.image, changed.image);
    assert_eq!(changed.lowered, 1);
    let third = compiler.index_validated(path, &input, &config("1"), 2, Some(&second), 3, Default::default()).unwrap();
    let restored = compiler.compile(&third).unwrap();
    assert_eq!(baseline.image, restored.image);
    assert_eq!(restored.lowered, 0);
}

#[test]
fn independent_link_preserves_slots_dispatch_and_subsequent_edits() {
    #[derive(Clone)]
    struct Empty;
    impl dm_resources::capture::CaptureProvider for Empty {
        fn read_candidate(&self, _: &Path) -> std::io::Result<Option<dm_resources::SharedBytes>> {
            Ok(None)
        }
    }
    let c = Compiler::default();
    let index = |src: &str| c.index(Path::new("unit.dme"), &Input(src), &Default::default(), 2).unwrap();
    let old = index("/proc/a()\n    return 1\n/proc/b()\n    return a()\n");
    let mut state = rd_compiler::ProjectPublication::new(Empty);
    let mut img = state.publish(&c,&old).unwrap().image.clone();
    let original = std::mem::take(&mut img.procs);
    state.compact(Default::default());
    let src = "/proc/a()\n    return 1\n/proc/c()\n    return b() + 3\n/proc/b()\n    return a()\n";
    let next = index(src);
    let updated = state.extend_layout(&c,&old,&next,original.len(),&mut img).unwrap();
    assert_eq!(img.world.global_procs, vec![ProcId(0), ProcId(2), ProcId(1)]);
    assert_eq!(img.procs.len(),1);
    assert!(img.procs[0].code.iter().any(|op| op.operands.contains(&Operand::Proc(ProcId(1)))));
    let body = index(&src.replace("+ 3", "+ 4"));
    let changes = updated.packed_edits(&c,&next,&body).unwrap();
    assert_eq!(changes.rows(),vec![2]);
    changes.patch(2,&mut img.procs[0]).unwrap();
    // A changed schema needs full binding but existing slots must survive.
    let previous = updated.with_validated_reader(());
    let reordered = index("/proc/b()\n    return c()\n/proc/c()\n    return 4\n/proc/a()\n    return b()\n");
    let mut linked = rd_compiler::ProjectPublication::new(Empty);
    linked.relink_stable(&c,&reordered,&next,&previous,original.len()+1).unwrap();
    let image = &linked.current().unwrap().image;
    assert_eq!(image.world.global_procs,vec![ProcId(1), ProcId(2), ProcId(0)]);
    assert!(image.procs[1].code.iter().any(|op| op.operands.contains(&Operand::Proc(ProcId(2)))));
    let rows = image.procs.len();
    linked.compact(Default::default());
    let removed = index("/proc/c()\n    return 4\n");
    let mut last = rd_compiler::ProjectPublication::new(Empty);
    last.relink_stable(&c,&removed,&reordered,&linked.with_validated_reader(()),rows).unwrap();
    assert_eq!(last.current().unwrap().image.world.global_procs,vec![ProcId(2)]);
    let missing = index(&src.replace("b() +", "missing() +"));
    assert!(state.extend_layout(&c,&old,&missing,original.len(),&mut img).is_none());
}

#[test]
fn locate_clause_in_expression_returns_the_local_match() {
    let c = Compiler::default();
    let result = build(&c, "/proc/find(L, what)\n\treturn locate(what) in L\n/proc/member(L, what)\n\treturn what in L\n").unwrap();
    let code = &result.image.procs[0].code;
    assert!(code.iter().any(|op| op.opcode == 0x97));
    assert!(!code.iter().any(|op| matches!(op.opcode, 0x5b | 0xa9)));
    assert!(result.image.procs[1].code.iter().any(|op| op.opcode == 0xa9));
}
