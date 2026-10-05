//! Bounded producer publication benchmark; never invokes the DM compiler/runtime.
use dm_store::{Change, Commit, Key, Store};
use std::{collections::BTreeMap, io, path::PathBuf, time::{Duration, Instant}};

fn main() -> io::Result<()> {
    let mut args = std::env::args().skip(1);
    let path = PathBuf::from(args.next().ok_or_else(|| io::Error::other("usage: publication_bench NEW_DATABASE [seconds<=300] [rows] [batch<=128]"))?);
    let seconds: u64 = args.next().unwrap_or_else(|| "30".into()).parse().map_err(io::Error::other)?;
    let rows: usize = args.next().unwrap_or_else(|| "8192".into()).parse().map_err(io::Error::other)?;
    let batch: usize = args.next().unwrap_or_else(|| "1".into()).parse().map_err(io::Error::other)?;
    if !(1..=300).contains(&seconds) || !(1..=65_536).contains(&rows) || !(1..=128).contains(&batch) {
        return Err(io::Error::other("seconds must be 1..300; rows 1..65536; batch 1..128"));
    }
    let resolved = Store::resolved_database_path(&path)?;
    if resolved.exists() { return Err(io::Error::other("benchmark requires a new database; existing data is never overwritten")); }
    // Cancellation reaches store acquisition and publication. The hard watchdog
    // also bounds a blocked OS/database call; timed-out data is rebuildable.
    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_secs(seconds));
        eprintln!("publication benchmark hard timeout after {seconds}s");
        std::process::exit(124);
    });
    let started = Instant::now();
    let store = Store::open(path)?;
    let mut stage = store.begin_producer_stage(None)?;
    let mut published = 0;
    while published < rows {
        if published > 0 && published % 1024 == 0 {
            drop(stage);
            stage = store.begin_producer_stage(None)?;
        }
        let count = batch.min(rows-published).min(1024-published%1024);
        let changes = (published..published+count).map(|row| {
            let key = Key::new("publication-benchmark-v1", format!("owner:{row:08x}"));
            Change::Put(key, vec![row as u8; 2048])
        }).collect::<Vec<_>>();
        let result = stage.write_named_owned(&changes, &BTreeMap::new(), None)?;
        if result != Commit::Applied { return Err(io::Error::other("unexpected publication conflict")); }
        published += count;
        if published % 256 == 0 {
            eprintln!("publication progress rows={published} elapsed_s={:.3} stage_bytes={}", started.elapsed().as_secs_f64(), stage.retained_bytes());
        }
    }
    drop(stage);
    store.flush_durable()?;
    drop(store);
    println!("{{\"rows\":{published},\"batch\":{batch},\"elapsed_s\":{:.6},\"timeout_s\":{seconds}}}", started.elapsed().as_secs_f64());
    Ok(())
}
