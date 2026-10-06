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
static CACHE_PEAK:AtomicU64=AtomicU64::new(0);
static CLOSE_REASONS:[AtomicU64;9]=[const {AtomicU64::new(0)};9];
pub(super) fn cache_admitted(bytes:usize){if aggregate(){CACHE_PEAK.fetch_max(bytes as u64,Ordering::Relaxed);}}
pub(super) fn closed(path:&std::path::Path,reason:&str){
 if !aggregate(){return;}CLOSES.fetch_add(1,Ordering::Relaxed);
 let reason_index=match reason{"idle"=>0,"compatibility-handoff"=>1,"pressure"=>2,"requested-handoff"=>3,"last-owner"=>4,"cache-configuration"=>5,"access-error"=>6,"request-probe-error"=>7,_=>8};CLOSE_REASONS[reason_index].fetch_add(1,Ordering::Relaxed);
 let read=|value:&AtomicU64|value.load(Ordering::Relaxed);
 eprintln!("DM_BUILD_TRACE store aggregate totals: close_path={} transactions={} changes={} witnesses={} logical_bytes={} transaction_seconds={:.6} applied={} conflicts={} errors={} checkpoints={} checkpoint_commits={} checkpoint_bytes={} checkpoint_seconds={:.6} opens={} closes={}",path.display(),read(&TRANSACTIONS),read(&CHANGES),read(&WITNESSES),read(&LOGICAL_BYTES),read(&TRANSACTION_NS)as f64/1e9,read(&APPLIED),read(&CONFLICTS),read(&ERRORS),read(&CHECKPOINTS),read(&CHECKPOINT_COMMITS),read(&CHECKPOINT_BYTES),read(&CHECKPOINT_NS)as f64/1e9,read(&OPENS),read(&CLOSES));
 eprintln!("DM_BUILD_TRACE store lease totals: cache_peak_bytes={} idle={} compatibility={} pressure={} requested={} last_owner={} configuration={} access_error={} probe_error={} other={}",read(&CACHE_PEAK),read(&CLOSE_REASONS[0]),read(&CLOSE_REASONS[1]),read(&CLOSE_REASONS[2]),read(&CLOSE_REASONS[3]),read(&CLOSE_REASONS[4]),read(&CLOSE_REASONS[5]),read(&CLOSE_REASONS[6]),read(&CLOSE_REASONS[7]),read(&CLOSE_REASONS[8]));
}
