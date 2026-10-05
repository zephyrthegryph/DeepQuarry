//! Explicit aggregate tracing; detailed Store traces remain the default.
use std::sync::{OnceLock,atomic::{AtomicU64,Ordering}};
use std::time::Duration;
struct Mode{enabled:bool,aggregate:bool}
fn mode()->&'static Mode{static MODE:OnceLock<Mode>=OnceLock::new();MODE.get_or_init(||Mode{enabled:std::env::var_os("DM_BUILD_TRACE").is_some(),aggregate:std::env::var("DM_STORE_TRACE").is_ok_and(|value|value=="aggregate")})}
pub(super) fn enabled()->bool{mode().enabled}
pub(super) fn detailed()->bool{enabled()&&!mode().aggregate}
fn aggregate()->bool{enabled()&&mode().aggregate}
static TRANSACTIONS:AtomicU64=AtomicU64::new(0);
static CHANGES:AtomicU64=AtomicU64::new(0);
static WITNESSES:AtomicU64=AtomicU64::new(0);
static LOGICAL_BYTES:AtomicU64=AtomicU64::new(0);
static TRANSACTION_NS:AtomicU64=AtomicU64::new(0);
static APPLIED:AtomicU64=AtomicU64::new(0);
static CONFLICTS:AtomicU64=AtomicU64::new(0);
static ERRORS:AtomicU64=AtomicU64::new(0);
static CHECKPOINTS:AtomicU64=AtomicU64::new(0);
static CHECKPOINT_COMMITS:AtomicU64=AtomicU64::new(0);
static CHECKPOINT_BYTES:AtomicU64=AtomicU64::new(0);
static CHECKPOINT_NS:AtomicU64=AtomicU64::new(0);
static OPENS:AtomicU64=AtomicU64::new(0);
static CLOSES:AtomicU64=AtomicU64::new(0);
fn ns(value:Duration)->u64{value.as_nanos().min(u64::MAX as u128)as u64}
pub(super) fn transaction(changes:usize,witnesses:usize,bytes:usize,elapsed:Duration,result:&std::io::Result<super::Commit>){
 if !aggregate(){return;}
 TRANSACTIONS.fetch_add(1,Ordering::Relaxed);CHANGES.fetch_add(changes as u64,Ordering::Relaxed);WITNESSES.fetch_add(witnesses as u64,Ordering::Relaxed);LOGICAL_BYTES.fetch_add(bytes as u64,Ordering::Relaxed);TRANSACTION_NS.fetch_add(ns(elapsed),Ordering::Relaxed);
 match result{Ok(super::Commit::Applied)=>{APPLIED.fetch_add(1,Ordering::Relaxed);},Ok(super::Commit::Conflict)=>{CONFLICTS.fetch_add(1,Ordering::Relaxed);},Err(_)=>{ERRORS.fetch_add(1,Ordering::Relaxed);}}
}
pub(super) fn checkpoint(commits:usize,bytes:usize,elapsed:Duration){if aggregate(){CHECKPOINTS.fetch_add(1,Ordering::Relaxed);CHECKPOINT_COMMITS.fetch_add(commits as u64,Ordering::Relaxed);CHECKPOINT_BYTES.fetch_add(bytes as u64,Ordering::Relaxed);CHECKPOINT_NS.fetch_add(ns(elapsed),Ordering::Relaxed);}}
pub(super) fn opened(){if aggregate(){OPENS.fetch_add(1,Ordering::Relaxed);}}
pub(super) fn closed(path:&std::path::Path){
 if !aggregate(){return;}CLOSES.fetch_add(1,Ordering::Relaxed);
 let read=|value:&AtomicU64|value.load(Ordering::Relaxed);
 eprintln!("DM_BUILD_TRACE store aggregate totals: close_path={} transactions={} changes={} witnesses={} logical_bytes={} transaction_seconds={:.6} applied={} conflicts={} errors={} checkpoints={} checkpoint_commits={} checkpoint_bytes={} checkpoint_seconds={:.6} opens={} closes={}",path.display(),read(&TRANSACTIONS),read(&CHANGES),read(&WITNESSES),read(&LOGICAL_BYTES),read(&TRANSACTION_NS)as f64/1e9,read(&APPLIED),read(&CONFLICTS),read(&ERRORS),read(&CHECKPOINTS),read(&CHECKPOINT_COMMITS),read(&CHECKPOINT_BYTES),read(&CHECKPOINT_NS)as f64/1e9,read(&OPENS),read(&CLOSES));
}
