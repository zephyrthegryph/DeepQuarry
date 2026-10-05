//! Isolate real project preprocessing and disk persistence, never DM lowering/runtime.
use dm_preprocess::{FileSystem, PreprocessCache, preprocess_project_cached_segmented};
use std::{collections::BTreeMap, io, path::PathBuf, time::{Duration, Instant}};
fn main() -> io::Result<()> {
    dm_host::run_on_compiler_thread(||run().map_err(|error|error.to_string())).map_err(io::Error::other)
}
fn run() -> io::Result<()> {
    let mut args=std::env::args().skip(1);
    let project=std::fs::canonicalize(args.next().ok_or_else(||io::Error::other("usage: persistence_bench PROJECT CACHE_PATH [seconds<=300]"))?)?;
    let cache_path=PathBuf::from(args.next().ok_or_else(||io::Error::other("missing cache path"))?);
    let seconds:u64=args.next().unwrap_or_else(||"300".into()).parse().map_err(io::Error::other)?;
    if !(1..=300).contains(&seconds){return Err(io::Error::other("seconds must be 1..300 for both phases combined"));}
    std::env::set_var("DM_MEMORY_LIMIT_MB","2048");
    let _memory_guard=dm_host::install_process_budget()?;
    // This isolated cache is disposable. Hard exit also bounds blocked store IO.
    // Raw trace preserves the last gate/phase before a timeout; no fixture edits.
    std::thread::spawn(move||{std::thread::sleep(Duration::from_secs(seconds));eprintln!("preprocessing benchmark hard timeout after {seconds}s");std::process::exit(124);});
    let defines=BTreeMap::from([("DM_VERSION".into(),"516".into()),("DM_BUILD".into(),"1687".into())]);
    let started=Instant::now();
    for phase in ["initial","disk-reload"] {
        let phase_start=Instant::now();
        let mut cache=PreprocessCache::load_incremental(&cache_path);
        let restored=phase_start.elapsed().as_secs_f64();
        let expand_start=Instant::now();
        let (output,parts)=preprocess_project_cached_segmented(&project,&FileSystem,&defines,&mut cache);
        let expansion=expand_start.elapsed().as_secs_f64();
        eprintln!("preprocess phase={phase} expansion_s={expansion:.6} diagnostics={} dependencies={} resident_bytes={}",output.diagnostics.len(),output.dependencies.len(),cache.resident_bytes());
        let save_start=Instant::now();
        cache.save_incremental(&cache_path).map_err(io::Error::other)?;
        let persistence=save_start.elapsed().as_secs_f64();
        drop(parts);drop(output);drop(cache);
        println!("{{\"phase\":\"{phase}\",\"restore_s\":{restored:.6},\"expansion_s\":{expansion:.6},\"persistence_s\":{persistence:.6},\"elapsed_s\":{:.6},\"total_s\":{:.6},\"provider\":\"FileSystem\",\"verified_journal\":false}}",phase_start.elapsed().as_secs_f64(),started.elapsed().as_secs_f64());
    }
    Ok(())
}
