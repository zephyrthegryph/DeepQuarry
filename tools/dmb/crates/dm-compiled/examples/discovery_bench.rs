//! Production source discovery only; never lowers, links, or starts BYOND.
use dm_compiled::project_discovery::DiscoveryCache;
use std::{collections::BTreeMap, path::PathBuf, time::{Duration,Instant}};

fn run()->Result<(),String>{
    let mut args=std::env::args().skip(1);
    let mut manifest=None;let mut cache_root=None;let mut defines=BTreeMap::new();
    let mut seconds=300u64;let mut passes=1usize;
    while let Some(arg)=args.next(){match arg.as_str(){
        "--manifest"=>manifest=Some(PathBuf::from(args.next().ok_or("missing manifest")?)),
        "--cache-root"=>cache_root=Some(PathBuf::from(args.next().ok_or("missing cache root")?)),
        "--timeout-seconds"=>seconds=args.next().ok_or("missing timeout")?.parse().map_err(|_|"invalid timeout")?,
        "--passes"=>passes=args.next().ok_or("missing passes")?.parse().map_err(|_|"invalid passes")?,
        "--define"=>{let value=args.next().ok_or("missing define")?;let(name,value)=value.split_once('=').unwrap_or((&value,"1"));if name.is_empty(){return Err("empty define".into());}defines.insert(name.to_owned(),value.to_owned());},
        _=>return Err(format!("unknown argument: {arg}")),
    }}
    if seconds==0||seconds>300||passes==0||passes>2{return Err("timeout must be 1..300 seconds; passes must be 1..2".into());}
    let manifest=std::fs::canonicalize(manifest.ok_or("--manifest is required")?).map_err(|e|e.to_string())?;
    let cache_root=cache_root.ok_or("--cache-root is required")?;
    let defines=dm_compiler::target_defines(defines);
    std::env::set_var("DM_COMPILER_CACHE_ROOT",&cache_root);
    // The same hard deadline covers cache open, every pass, and persistence.
    std::env::set_var("DM_MEMORY_LIMIT_MB","2048");
    std::env::set_var("DM_BUILD_TRACE","1");
    let _budget=dm_host::install_process_budget().map_err(|e|e.to_string())?;
    std::thread::spawn(move||{std::thread::sleep(Duration::from_secs(seconds));eprintln!("production discovery watchdog exceeded {seconds}s");std::process::exit(124);});
    dm_host::run_on_compiler_thread(move||{
        let started=Instant::now();
        let mut cache=DiscoveryCache::load_with_cache_root(&manifest,cache_root.clone());
        for pass in 0..passes{
            let phase=Instant::now();
            let prepared=cache.prepare(&manifest,&defines).map_err(|e|e.to_string())?;
            let diagnostics=prepared.project.diagnostics.iter().take(32).map(|row|format!("{row:?}")).collect::<Vec<_>>();
            println!("{}",serde_json::json!({"phase":"production_discovery","pass":pass+1,"manifest":manifest,"cache_root":cache_root,"defines":defines,"seconds":phase.elapsed().as_secs_f64(),"total_seconds":started.elapsed().as_secs_f64(),"source_count":prepared.sources.len(),"source_files_read":prepared.stats.source_files_read,"source_bytes_read":prepared.stats.source_bytes_read,"sources_reused":prepared.stats.sources_reused,"disk_restored":prepared.stats.disk_restored,"retained_hit":prepared.stats.retained_hit,"preprocessed":prepared.stats.preprocessed,"diagnostic_count":prepared.project.diagnostics.len(),"diagnostics_first_32":diagnostics,"resident_bytes":cache.resident_bytes(),"project_digest":prepared.project_digest,"expanded_digest":prepared.expanded_digest}));
        }
        Ok(())
    })
}
fn main(){if let Err(error)=run(){eprintln!("production discovery failed: {error}");std::process::exit(1);}}
