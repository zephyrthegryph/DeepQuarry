//! Isolate real project preprocessing and disk persistence, never DM lowering/runtime.
use dm_preprocess::{FileSystem, PreprocessCache, SourceProvider, VerifiedSource, preprocess_project_cached_segmented};
use std::{collections::BTreeMap, io, path::{Path,PathBuf}, sync::Arc, time::{Duration, Instant}};
struct Snapshot { rows:BTreeMap<PathBuf,(Arc<str>,VerifiedSource)>, verified_root:Option<PathBuf> }
impl SourceProvider for Snapshot {
    fn read(&self,path:&Path)->Result<String,String>{self.read_shared(path).map(|text|text.to_string())}
    fn read_shared(&self,path:&Path)->Result<Arc<str>,String>{self.rows.get(path).map(|row|Arc::clone(&row.0)).ok_or_else(||format!("snapshot source absent: {}",path.display()))}
    fn verified_source(&self,path:&Path)->Result<Option<VerifiedSource>,String>{Ok(self.rows.get(path).filter(|_|self.verified_root.as_ref().is_none_or(|root|root==path)).map(|row|row.1))}
    fn fingerprint_read(&self,path:&Path,_source:&str)->[u8;32]{self.rows[path].1.digest}
    fn fingerprint(&self,path:&Path)->Result<[u8;32],String>{self.rows.get(path).map(|row|row.1.digest).ok_or_else(||format!("snapshot fingerprint absent: {}",path.display()))}
}
fn main() -> io::Result<()> {
    dm_host::run_on_compiler_thread(||run().map_err(|error|error.to_string())).map_err(io::Error::other)
}
fn run() -> io::Result<()> {
    let mut args=std::env::args().skip(1);
    let project=std::fs::canonicalize(args.next().ok_or_else(||io::Error::other("usage: persistence_bench PROJECT CACHE_PATH [seconds<=300]"))?)?;
    let cache_path=PathBuf::from(args.next().ok_or_else(||io::Error::other("missing cache path"))?);
    let seconds:u64=args.next().unwrap_or_else(||"300".into()).parse().map_err(io::Error::other)?;
    let mode=args.next();
    let root_only=mode.as_deref()==Some("--root-only-verified");
    let reuse_only=match mode.as_deref(){None=>false,Some("--reuse-only"|"--root-only-verified")=>true,_=>return Err(io::Error::other("unknown mode; use --reuse-only or --root-only-verified for filesystem then verified snapshot reload"))};
    if !(1..=300).contains(&seconds){return Err(io::Error::other("seconds must be 1..300 for both phases combined"));}
    std::env::set_var("DM_MEMORY_LIMIT_MB","2048");
    std::env::set_var("DM_COMPILER_WORKERS","1");
    let _memory_guard=dm_host::install_process_budget()?;
    // This isolated cache is disposable. Hard exit also bounds blocked store IO.
    // Raw trace preserves the last gate/phase before a timeout; no fixture edits.
    std::thread::spawn(move||{std::thread::sleep(Duration::from_secs(seconds));eprintln!("preprocessing benchmark hard timeout after {seconds}s");std::process::exit(124);});
    let defines=BTreeMap::from([("DM_VERSION".into(),"516".into()),("DM_BUILD".into(),"1687".into())]);
    let started=Instant::now();
    let mut dependencies:Vec<PathBuf>=Vec::new();
    for phase in if root_only{["disk-reload","root-only-verified-reload"]}else if reuse_only{["disk-reload","verified-reload"]}else{["initial","disk-reload"]} {
        let phase_start=Instant::now();
        let mut cache=PreprocessCache::load_incremental(&cache_path);
        let restored=phase_start.elapsed().as_secs_f64();
        let expand_start=Instant::now();
        let snapshot=if phase=="verified-reload"||phase=="root-only-verified-reload" {
            let mut rows=BTreeMap::new();
            for path in &dependencies {
                let text=FileSystem.read_shared(path).map_err(io::Error::other)?;
                let digest=FileSystem.fingerprint_read(path,&text);
                let decoded_len=text.len();rows.insert(path.clone(),(text,VerifiedSource{digest,decoded_len}));
            }
            cache.advance_verified_sources(rows.iter().filter(|(path,_)|!root_only||*path==&project).map(|(path,row)|(path.clone(),row.1.digest)).collect());
            Some(Snapshot{rows,verified_root:root_only.then(||project.clone())})
        }else{None};
        let (output,parts)=match &snapshot{Some(provider)=>preprocess_project_cached_segmented(&project,provider,&defines,&mut cache),None=>preprocess_project_cached_segmented(&project,&FileSystem,&defines,&mut cache)};
        let expansion=expand_start.elapsed().as_secs_f64();
        eprintln!("preprocess phase={phase} expansion_s={expansion:.6} diagnostics={} dependencies={} resident_bytes={}",output.diagnostics.len(),output.dependencies.len(),cache.resident_bytes());
        let save_start=Instant::now();
        cache.save_incremental(&cache_path).map_err(io::Error::other)?;
        let persistence=save_start.elapsed().as_secs_f64();
        dependencies=output.dependencies.iter().cloned().collect();
        drop(parts);drop(output);drop(cache);
        let provider=if snapshot.is_some(){if root_only{"root-only-verified-snapshot"}else{"verified-snapshot"}}else{"FileSystem"};
        println!("{{\"phase\":\"{phase}\",\"restore_s\":{restored:.6},\"expansion_s\":{expansion:.6},\"persistence_s\":{persistence:.6},\"elapsed_s\":{:.6},\"total_s\":{:.6},\"provider\":\"{provider}\",\"verified_journal\":false}}",phase_start.elapsed().as_secs_f64(),started.elapsed().as_secs_f64());
    }
    Ok(())
}
