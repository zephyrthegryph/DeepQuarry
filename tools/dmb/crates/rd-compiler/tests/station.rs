//! Invoked by the private worktree harness. Reads only. The selected return
//! value is applied as a checkout-private source overlay.
use dm_preprocess::{FileSystem, SourceChanges, SourceProvider};
use rd_compiler::{Compiler, Workspace};
use rustydream_image::{Const, Operand, ProgramImage};
use std::{
    collections::BTreeSet,
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicU64, Ordering},
        Arc,
    },
    time::Instant,
};

struct Inputs {
    probe: PathBuf,
    rev: Arc<AtomicU64>,
    number: u32,
}
impl SourceProvider for Inputs {
    fn read(&self, path: &Path) -> Result<String, String> {
        let s = FileSystem.read(path)?;
        if path == self.probe && self.rev.load(Ordering::SeqCst) % 2 == 1 {
            let before = "/obj/item/p2_hot_probe/is_hot()\n\treturn 1000";
            if !s.contains(before) {
                return Err("station probe missing".into());
            }
            Ok(s.replacen(before, &before.replace("1000", &self.number.to_string()), 1))
        } else {
            Ok(s)
        }
    }
}
impl SourceChanges for Inputs {
    fn revision(&self) -> u64 {
        self.rev.load(Ordering::SeqCst)
    }
    fn changes_since(&self, from: u64) -> Option<Arc<BTreeSet<PathBuf>>> {
        Some(Arc::new(if from == self.rev.load(Ordering::SeqCst) {
            BTreeSet::new()
        } else {
            [self.probe.clone()].into()
        }))
    }
}
#[test]
#[ignore = "private worktree matrix only"]
fn station_pair() {
    let base = PathBuf::from(std::env::var_os("RD_INDEX_ROOT").expect("private worktree root"));
    let compiler = Compiler::default();
    std::thread::scope(|scope| {
        for i in 0..2 {
            let root = base.join(format!("w{i}"));
            let c = &compiler;
            scope.spawn(move || {
 let rev=Arc::new(AtomicU64::new(0));
 let flags=["CBT","CIBUILDING","CITESTING","DEBUG"].map(|k|(k.to_owned(),"1".to_owned()));
 let number=6111+111*i;
 let inputs=||Inputs{probe:root.join("code/tests/unit_tests/p2_food_behaviour.dm"),rev:rev.clone(),number};
 let project=root.join("fluffstation.dme");
 let mut workspace=Workspace::new(project.clone(),inputs(),4).unwrap();
 let mut flags:std::collections::BTreeMap<_,_>=flags.into();
 let mut original=None;
 let mut published=rd_compiler::ProjectPublication::new(dm_resources::capture::FileSystemCapture);
 for n in 0..6{
 if n==3{flags.insert("CITESTING_FULL_MAP".into(),"1".into());}
 rev.store(if n%3==1{n*2+1}else{n*2},Ordering::SeqCst);
 let start=Instant::now();
 let r=workspace.update(c,&flags).unwrap();
 let index=start.elapsed();
 if std::env::var_os("RD_WHOLE").is_some(){
     let expected=if n%3==1{number}else{1000};
     let out=published.publish(c,r).unwrap();
     let compile=start.elapsed();
     let id=out.image.procs.iter().position(|p|p.path.is_some_and(|s|out.image.string(s)==b"/obj/item/p2_hot_probe/proc/is_hot")).expect("probe procedure");
     let count=out.functions();
     let bytes=out.image.to_bytes();
     let elapsed=start.elapsed();
     let image=Arc::new(ProgramImage::from_bytes(&bytes).unwrap());
     assert_eq!(*image,out.image);
     assert!(!image.map.runs.is_empty());
     let mut vm=rustydream_bvm::Vm::new(image.clone());
     let mut host=rustydream_bvm::conformance::MemHost::new(image);
     let result=rustydream_bvm::Scheduler::new().call(&mut vm,&mut host,rustydream_image::ProcId(id as u32),rustydream_bvm::Value::Null,vec![]).unwrap();
     assert!(matches!(result,rustydream_bvm::Value::Num(v) if v==expected as f32));
     eprintln!("whole w{i} step={n} index={index:?} compiled={compile:?} serialized={elapsed:?} phases={:?} methods={count} changed={} relinked={} bytes={}",r.phases,published.changed().len(),published.relinked(),bytes.len());
     if n%3!=0{assert_eq!(published.changed(),&[id]);}
     continue;
 }
 let out=c.isolated(r,"/obj/item/p2_hot_probe/is_hot()").unwrap();
 let bytes=out.image.to_bytes();
 let elapsed=start.elapsed();
 let expected=if n%3==1{number}else{1000};
 let image=Arc::new(ProgramImage::from_bytes(&bytes).unwrap());
 let mut vm=rustydream_bvm::Vm::new(image.clone());
 let mut host=rustydream_bvm::conformance::MemHost::new(image);
 vm.run_global_init(&mut host).unwrap();
 let result=rustydream_bvm::Scheduler::new().call(&mut vm,&mut host,rustydream_image::ProcId(0),rustydream_bvm::Value::Null,vec![]).unwrap();
 assert!(matches!(result,rustydream_bvm::Value::Num(v) if v==expected as f32));
 assert_eq!(out.image,ProgramImage::from_bytes(&bytes).unwrap());
 assert!(out.image.procs[0].code.iter().any(|ins|ins.operands.iter().any(|o|matches!(o,Operand::Value(v) if v.constant==Const::Number((expected as f32).to_bits())))));
 if n==0{original=Some(bytes.clone())}
 assert_eq!(original.as_ref().unwrap()==&bytes,n%3!=1);
 eprintln!("index w{i} step={n} index={index:?} with_probe={elapsed:?} phases={:?} files={} chunks={} parsed={} regions={}",r.phases,r.files,r.chunks(),r.parsed,r.reused_regions);
 if n%3==1{
 let cold=Compiler::default();
 let reference=cold.index(&project,&inputs(),&flags,4).unwrap();
 r.compare(&reference).unwrap();
 assert_eq!(bytes,cold.isolated(&reference,"/obj/item/p2_hot_probe/is_hot()").unwrap().image.to_bytes());
 }
 }
 });
        }
    });
}
