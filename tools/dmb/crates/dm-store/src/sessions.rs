//! Short shared connection leases amortize redb recovery/allocator publication.
//! Derived cache commits are atomic but coalesce durable checkpoints at the
//! 512-commit or eight-MiB logical-write trigger. A single committed transaction
//! may cross the byte trigger. The age trigger is five
//! seconds for compatible clients; cooperating managed clients adapt it from
//! five to twenty seconds using the last successful checkpoint cost (age-polled).
//! These triggers are not physical-memory bounds or real-time deadlines. Existing
//! redb cache/admission limits remain in force. Non-durable redb transactions
//! retain freed-page bookkeeping until a durable checkpoint; larger windows can
//! temporarily retain more backing pages even with the same page-cache budget.
//! A crash may discard the uncheckpointed derived suffix; authoritative source
//! and emitted output files do not use this write path. Every lease handoff
//! checkpoints before releasing the advisory lock.
use super::*;
use std::sync::{Arc, Mutex, OnceLock, Weak, atomic::AtomicUsize};
// Source/owner derivation routinely leaves a database unused for hundreds of
// milliseconds. Closing after100ms discards its page cache between adjacent
// publication batches. Measured type publication also idles between phases for
// longer than two seconds; retain the bounded lease for ten seconds to reduce
// needless reopen/checkpoint work. This is an experiment, not a timing promise:
// real waiters still receive250ms demand-driven handoff, older clients retain
// the ten-second compatibility handoff, and cache pressure may evict immediately.
const IDLE: Duration = Duration::from_secs(10);
const OWNERSHIP: Duration = Duration::from_millis(250);
// Older callers do not signal the request gate. Keep a conservative periodic
// handoff for them; current callers receive demand-driven handoffs sooner.
// Legacy callers without the request gate must still get periodic access,
// within the ordinary30s acquisition timeout. Current callers are observed
// every250ms; they do not wait for this compatibility fallback.
const COMPATIBILITY_HANDOFF:Duration=Duration::from_secs(10);
const COMMIT_WINDOW: usize = 512;
const BYTE_WINDOW: usize = 8 * 1024 * 1024;
const CHECKPOINT_AGE: Duration = Duration::from_secs(5);
const MANAGED_CHECKPOINT_AGE_MAX: Duration = Duration::from_secs(20);
// Keep the existing count/byte windows: slow fsync/allocator checkpoints should
// not repeatedly consume a five-second timer, but adapting age must not admit
// more uncheckpointed transactions or logical bytes. This targets at most one
// checkpoint cost per sixteen units of elapsed age, within the bounded age;
// count, byte and ownership-boundary triggers can still checkpoint sooner.
// It is a derived-cache loss/throughput policy, not a physical-memory bound.
// Optional diagnostic changes only the shared connection-cache working set.
// Actual permits, pressure eviction, transaction/source admission and process
// memory watchdogs remain in force; this is not a total-memory allowance.
fn cache_limit()->io::Result<usize>{
    static POLICY:OnceLock<Result<usize,String>>=OnceLock::new();
    match POLICY.get_or_init(||{
        let mib=match std::env::var("DM_STORE_CACHE_POOL_MIB"){
            Ok(value)=>{
                if value.is_empty()||!value.bytes().all(|byte|byte.is_ascii_digit()){
                    return Err("DM_STORE_CACHE_POOL_MIB must be an integer from 64 through 256".into());
                }
                match value.parse::<usize>(){
                    Ok(mib)if (64..=256).contains(&mib)=>mib,
                    _=>return Err("DM_STORE_CACHE_POOL_MIB must be an integer from 64 through 256".into()),
                }
            },
            Err(std::env::VarError::NotPresent)=>64,
            Err(std::env::VarError::NotUnicode(_))=>return Err("DM_STORE_CACHE_POOL_MIB must be an integer from 64 through 256".into()),
        };
        eprintln!("DM_STORE connection cache pool: budget_mib={mib} diagnostic=true");
        Ok(mib*1024*1024)
    }){
        Ok(bytes)=>Ok(*bytes),
        Err(message)=>Err(io::Error::new(io::ErrorKind::InvalidInput,message.clone())),
    }
}
static CACHE_BYTES: AtomicUsize = AtomicUsize::new(0);
static SESSIONS: OnceLock<Mutex<BTreeMap<PathBuf,Weak<Session>>>> = OnceLock::new();
// Diagnostic policy is fixed for the process. Disabling allocator snapshots
// keeps Immediate durability and two-phase commit, but crash reopening may
// verify the entire database and reconstruct its allocator instead of repairing
// quickly. Clean shutdown still checkpoints before handing off ownership.
fn quick_repair()->io::Result<bool>{
    static POLICY:OnceLock<Result<bool,String>>=OnceLock::new();
    match POLICY.get_or_init(||{
        let enabled=match std::env::var("DM_STORE_QUICK_REPAIR"){
            Ok(value)=>match value.as_str(){"0"=>false,"1"=>true,_=>return Err("DM_STORE_QUICK_REPAIR must be 0 or 1".into())},
            Err(std::env::VarError::NotPresent)=>true,
            Err(std::env::VarError::NotUnicode(_))=>return Err("DM_STORE_QUICK_REPAIR must be 0 or 1".into()),
        };
        eprintln!("DM_STORE checkpoint policy: quick_repair={} durability=Immediate two_phase=true",u8::from(enabled));
        Ok(enabled)
    }){
        Ok(enabled)=>Ok(*enabled),
        Err(message)=>Err(io::Error::new(io::ErrorKind::InvalidInput,message.clone())),
    }
}
// Opt-in diagnostic for cooperating Store clients. Every supported acquisition
// holds the request gate while waiting for the DB lock, and live leases probe
// it every250ms. Direct-redb/older clients without that signal may wait until
// idle, pressure or last-owner release; default compatibility fairness remains.
fn managed_leases()->io::Result<bool>{
    static POLICY:OnceLock<Result<bool,String>>=OnceLock::new();
    match POLICY.get_or_init(||{
        let enabled=match std::env::var("DM_STORE_MANAGED_LEASES"){
            Ok(value)=>match value.as_str(){"0"=>false,"1"=>true,_=>return Err("DM_STORE_MANAGED_LEASES must be 0 or 1".into())},
            Err(std::env::VarError::NotPresent)=>false,
            Err(std::env::VarError::NotUnicode(_))=>return Err("DM_STORE_MANAGED_LEASES must be 0 or 1".into()),
        };
        eprintln!("DM_STORE lease policy: managed={} request_probe_ms=250 compatibility_handoff={}",u8::from(enabled),if enabled{"disabled-for-cooperating-clients"}else{"10s"});
        Ok(enabled)
    }){
        Ok(enabled)=>Ok(*enabled),
        Err(message)=>Err(io::Error::new(io::ErrorKind::InvalidInput,message.clone())),
    }
}
#[derive(Debug,Default)]
pub(super) struct Session { state:Mutex<Option<Lease>>, open_failure:Mutex<Option<(Instant,String)>>, compatible_owners:AtomicUsize, managed_owners:AtomicUsize }
pub(super) struct PolicyRegistration {session:Weak<Session>,managed:bool,_lease:dm_work::retained_memory::AllocationReservation}
impl std::fmt::Debug for PolicyRegistration{fn fmt(&self,f:&mut std::fmt::Formatter<'_>)->std::fmt::Result{f.debug_struct("PolicyRegistration").field("managed",&self.managed).finish()}}
impl PolicyRegistration {pub(super) fn managed(&self)->bool{self.managed}}
impl Drop for PolicyRegistration {
    fn drop(&mut self){if let Some(session)=self.session.upgrade(){let count=if self.managed{&session.managed_owners}else{&session.compatible_owners};count.fetch_sub(1,Ordering::AcqRel);}}
}
impl Session {
    pub(super) fn register_policy(self:&Arc<Self>,managed:bool)->io::Result<Arc<PolicyRegistration>>{
        let count=if managed{&self.managed_owners}else{&self.compatible_owners};
        count.fetch_update(Ordering::AcqRel,Ordering::Acquire,|n|n.checked_add(1)).map_err(|_|io::Error::other("Store policy owner count overflow"))?;
        // Fixed mandatory runtime bookkeeping is charged once per independent open; clones share it.
        static ACCOUNT:OnceLock<Arc<dm_work::retained_memory::AllocationAccount>>=OnceLock::new();
        let lease=ACCOUNT.get_or_init(||Arc::new(Default::default())).reserve(std::mem::size_of::<PolicyRegistration>()+32);
        Ok(Arc::new(PolicyRegistration{session:Arc::downgrade(self),managed,_lease:lease}))
    }
    fn request_managed(&self,diagnostic:bool)->bool{
        diagnostic||(self.compatible_owners.load(Ordering::Acquire)==0&&self.managed_owners.load(Ordering::Acquire)>0)
    }
}
#[derive(Debug)]
struct CleanTransactionAbort(io::Error);
impl std::fmt::Display for CleanTransactionAbort{fn fmt(&self,f:&mut std::fmt::Formatter<'_>)->std::fmt::Result{std::fmt::Display::fmt(&self.0,f)}}
impl std::error::Error for CleanTransactionAbort{fn source(&self)->Option<&(dyn std::error::Error+'static)>{Some(&self.0)}}
fn clean_transaction_abort(error:io::Error)->io::Error{
    if !crate::source_error::is_required_source_error(&error)&&matches!(error.kind(),io::ErrorKind::WouldBlock|io::ErrorKind::Unsupported|io::ErrorKind::Interrupted){
        io::Error::new(error.kind(),CleanTransactionAbort(error))
    }else{error}
}
fn unwrap_transaction_abort(error:io::Error)->io::Error{
    if error.get_ref().is_some_and(|inner|inner.is::<CleanTransactionAbort>()){
        error.into_inner().unwrap().downcast::<CleanTransactionAbort>().unwrap().0
    }else{error}
}
struct Lease {
    db:Option<Database>, lock:Option<Lock>, permit:CachePermit,
    pending_commits:usize, pending_bytes:usize, checkpoint_at:Instant, managed_checkpoint_age:Duration,
    opened:Instant, touched:Instant, request_checked:Instant, request_gate:File, managed:bool, path:PathBuf, close_reason:&'static str,
}
impl std::fmt::Debug for Lease {
    fn fmt(&self,f:&mut std::fmt::Formatter<'_>)->std::fmt::Result {f.debug_struct("Lease").field("path",&self.path).finish()}
}
struct CachePermit(usize);
impl Drop for CachePermit {fn drop(&mut self){CACHE_BYTES.fetch_sub(self.0,Ordering::AcqRel);}}
impl Lease {
    fn checkpoint_age_due(&self,managed:bool)->bool{
        self.pending_commits>0&&self.checkpoint_at.elapsed()>=if managed{self.managed_checkpoint_age}else{CHECKPOINT_AGE}
    }
    fn handoff_reason(&mut self,managed:bool)->Option<&'static str>{
        if !managed&&self.opened.elapsed()>=COMPATIBILITY_HANDOFF{return Some("compatibility-handoff");}
        if self.request_checked.elapsed()<OWNERSHIP{return None;}
        self.request_checked=Instant::now();
        match self.request_gate.try_lock_exclusive(){
            Ok(())=>{let _=FileExt::unlock(&self.request_gate);None},
            Err(error)if error.kind()==io::ErrorKind::WouldBlock||error.raw_os_error()==Some(33)=>Some("requested-handoff"),
            Err(error)=>{eprintln!("DM_STORE waiter probe failed; yielding database ownership: {}: {error}",self.path.display());Some("request-probe-error")},
        }
    }
    fn checkpoint(&mut self,trigger:&str)->io::Result<()> {
        if self.pending_commits==0{return Ok(());}
        let quick_repair=quick_repair()?;
        let started=Instant::now();
        let mut tx=self.db.as_ref().unwrap().begin_write().map_err(error)?;
        // Durable allocator snapshot avoids a whole-database repair after crash.
        tx.set_durability(redb::Durability::Immediate);
        tx.set_two_phase_commit(true);
        tx.set_quick_repair(quick_repair);
        tx.commit().map_err(error)?;
        let elapsed=started.elapsed();
        self.managed_checkpoint_age=elapsed.saturating_mul(16).clamp(CHECKPOINT_AGE,MANAGED_CHECKPOINT_AGE_MAX);
        crate::store_trace::checkpoint(self.pending_commits,self.pending_bytes,elapsed);
        // Aggregate tracing still exposes expensive fences and their actual first
        // trigger. Counters and timing are recorded once, independent of logging.
        if crate::store_trace::detailed()||(crate::store_trace::enabled()&&elapsed>=Duration::from_millis(250)){eprintln!("DM_BUILD_TRACE store durable checkpoint: {} trigger={} commits={} logical_bytes={} elapsed={:.3}s managed_age_ms={}",self.path.display(),trigger,self.pending_commits,self.pending_bytes,elapsed.as_secs_f64(),self.managed_checkpoint_age.as_millis());}
        self.pending_commits=0;self.pending_bytes=0;self.checkpoint_at=Instant::now();Ok(())
    }
}
impl Drop for Lease {
    fn drop(&mut self) {
        let started=Instant::now();
        if let Err(failure)=self.checkpoint(self.close_reason){
            eprintln!("DM_STORE durable checkpoint failed; retaining database ownership: {}: {}",self.path.display(),failure);
            // A destructor cannot report sync failure. Keep the lock and database
            // alive rather than release an uncheckpointed cross-process lease.
            if let Some(db)=self.db.take(){std::mem::forget(db);}
            if let Some(lock)=self.lock.take(){std::mem::forget(lock);}
            std::mem::forget(std::mem::replace(&mut self.permit,CachePermit(0)));
            return;
        }
        drop(self.db.take());
        drop(self.lock.take());
        if crate::store_trace::enabled(){crate::producer_stage::trace_lifecycle();}
        crate::store_trace::closed(&self.path,self.close_reason);
        if crate::store_trace::detailed() {
            eprintln!("DM_BUILD_TRACE store connection close: {} {:.3}s cache_bytes={} reason={}",self.path.display(),started.elapsed().as_secs_f64(),self.permit.0,self.close_reason);
        }
    }
}
fn close_lease(state:&mut Option<Lease>,reason:&'static str)->io::Result<()> {
    if let Some(lease)=state.as_mut(){lease.checkpoint(reason)?;}
    if let Some(mut lease)=state.take(){lease.close_reason=reason;drop(lease);}
    Ok(())
}
pub(super) fn canonical_path(path:&Path)->io::Result<PathBuf> {
    let absolute=if path.is_absolute(){path.to_owned()}else{std::env::current_dir()?.join(path)};
    let parent=absolute.parent().ok_or_else(||invalid_data("store path lacks parent"))?;
    fs::create_dir_all(parent)?;
    Ok(fs::canonicalize(parent)?.join(absolute.file_name().ok_or_else(||invalid_data("store path lacks filename"))?))
}
pub(super) fn session(path:&Path)->Arc<Session> {
    let registry=SESSIONS.get_or_init(|| {
        std::thread::Builder::new().name("dm-store-lease-reaper".into()).spawn(||loop {
            std::thread::sleep(Duration::from_millis(10));
            let Some(registry)=SESSIONS.get() else {continue;};
            let sessions={
                let mut rows=registry.lock().unwrap_or_else(|error|error.into_inner());
                rows.retain(|_,weak|weak.strong_count()!=0);
                rows.values().filter_map(Weak::upgrade).collect::<Vec<_>>()
            };
            for session in sessions {
                if let Ok(mut state)=session.state.try_lock() {
                    if let Some(lease)=state.as_mut(){
                        if lease.checkpoint_age_due(session.request_managed(lease.managed)){
                            if let Err(failure)=lease.checkpoint("reaper-age"){eprintln!("DM_STORE background checkpoint failed: {failure}");continue;}
                        }
                    }
                    let reason=state.as_mut().and_then(|lease|if lease.touched.elapsed()>=IDLE{Some("idle")}else{lease.handoff_reason(session.request_managed(lease.managed))});
                    if let Some(reason)=reason{
                        if let Err(failure)=close_lease(&mut state,reason){eprintln!("DM_STORE lease checkpoint failed: {failure}");}
                    }
                }
            }
        }).expect("store lease reaper thread");
        Mutex::new(BTreeMap::new())
    });
    let mut rows=registry.lock().unwrap_or_else(|error|error.into_inner());
    if let Some(session)=rows.get(path).and_then(Weak::upgrade){return session;}
    let session=Arc::new(Session::default());rows.insert(path.to_owned(),Arc::downgrade(&session));session
}
/// Free one inactive local lease under cache pressure, even before its idle
/// timeout. Never wait for an active access or hold the registry during redb
/// close. The requesting session already owns its state lock and is excluded.
fn evict_oldest_idle(requester:&Session)->bool {
    let Some(registry)=SESSIONS.get() else{return false;};
    let sessions={let rows=registry.lock().unwrap_or_else(|error|error.into_inner());rows.values().filter_map(Weak::upgrade).collect::<Vec<_>>()};
    let mut oldest:Option<(Instant,Arc<Session>)>=None;
    for session in sessions {
        if std::ptr::eq(session.as_ref(),requester){continue;}
        if let Ok(state)=session.state.try_lock(){
            if let Some(lease)=state.as_ref(){if oldest.as_ref().is_none_or(|(time,_)|lease.touched<*time){oldest=Some((lease.touched,session.clone()));}}
        };
    }
    let Some((observed,session))=oldest else{return false;};
    // A new access may have happened after selection. Never evict that refreshed
    // lease or block its owner; retry admission/selection instead.
    let Ok(mut state)=session.state.try_lock() else{return false;};
    if state.as_ref().is_none_or(|lease|lease.touched!=observed){return false;}
    close_lease(&mut state,"pressure").is_ok()
}
impl Session {
    pub(super) fn access<T>(&self,store:&Store,cancel:Option<&AtomicBool>,f:impl FnOnce(&Database)->io::Result<T>)->io::Result<T> {
        self.access_lease(store,cancel,|lease|f(lease.db.as_ref().unwrap()))
    }
    pub(super) fn flush(&self,store:&Store)->io::Result<()> {self.access_lease(store,None,|lease|lease.checkpoint("explicit-flush"))}
    pub(super) fn commit(&self,store:&Store,cancel:Option<&AtomicBool>,bytes:usize,f:impl FnOnce(&redb::WriteTransaction)->io::Result<Commit>)->io::Result<Commit> {
        self.transaction(store,cancel,|tx|f(tx).map(|result|(result,result,bytes)))
    }
    /// Return callback values only after an Applied write commits. Conflict
    /// aborts the snapshot, including intentional read-only ownership checks.
    /// Every committed write joins the same bounded derived-cache checkpoint
    /// window; durable flush and lock handoff remain unchanged.
    pub(super) fn transaction<T>(&self,store:&Store,cancel:Option<&AtomicBool>,f:impl FnOnce(&redb::WriteTransaction)->io::Result<(Commit,T,usize)>)->io::Result<T> {
        self.access_lease(store,cancel,|lease|{
            if lease.checkpoint_age_due(self.request_managed(lease.managed)){lease.checkpoint("foreground-age")?;}
            let mut tx=lease.db.as_ref().unwrap().begin_write().map_err(error)?;
            tx.set_durability(redb::Durability::None);
            // Application guard/admission/cancellation exits drop this live
            // transaction without committing; they do not poison redb. Backend
            // begin/commit/checkpoint failures never receive this marker.
            let (result,value,bytes)=f(&tx).map_err(clean_transaction_abort)?;
            if matches!(result,Commit::Applied){
                if cancel.is_some_and(|flag|flag.load(Ordering::Relaxed)){return Err(clean_transaction_abort(io::Error::new(io::ErrorKind::Interrupted,"store publication cancelled")));}
                tx.commit().map_err(error)?;
                if lease.pending_commits==0{lease.checkpoint_at=Instant::now();}
                lease.pending_commits+=1;lease.pending_bytes=lease.pending_bytes.saturating_add(bytes);
                let trigger=if lease.pending_commits>=COMMIT_WINDOW{Some("commit-count")}else if lease.pending_bytes>=BYTE_WINDOW{Some("logical-bytes")}else if lease.checkpoint_age_due(self.request_managed(lease.managed)){Some("postcommit-age")}else{None};
                if let Some(trigger)=trigger{lease.checkpoint(trigger)?;}
            }
            Ok(value)
        })
    }
    fn access_lease<T>(&self,store:&Store,cancel:Option<&AtomicBool>,f:impl FnOnce(&mut Lease)->io::Result<T>)->io::Result<T> {
        let cache_limit=cache_limit()?;let managed=managed_leases()?;
        let started=Instant::now();
        let mut state=loop {
            if cancel.is_some_and(|flag|flag.load(Ordering::Relaxed)) {return Err(io::Error::new(io::ErrorKind::Interrupted,"store acquisition cancelled"));}
            match self.state.try_lock() {
                Ok(state)=>break state,
                Err(std::sync::TryLockError::Poisoned(error))=>break error.into_inner(),
                Err(std::sync::TryLockError::WouldBlock)=>{},
            }
            if started.elapsed()>=store.timeout {return Err(io::Error::new(io::ErrorKind::TimedOut,"store local acquisition timed out"));}
            std::thread::sleep(Duration::from_millis(2));
        };
        {
            let mut failure=self.open_failure.lock().unwrap_or_else(|error|error.into_inner());
            if let Some((at,message))=failure.as_ref() {
                if at.elapsed()<store.timeout {
                    return Err(io::Error::other(format!("store open temporarily unavailable after prior failure: {message}")));
                }
                *failure=None;
            }
        }
        let reason=state.as_mut().and_then(|lease|if lease.permit.0!=store.cache_bytes{Some("cache-configuration")}else{lease.handoff_reason(self.request_managed(lease.managed))});
        if let Some(reason)=reason{
            close_lease(&mut state,reason)?;
            // Let the gate holder acquire the real DB lock before this process
            // queues behind it. Durable checkpoint precedes every unlock.
            std::thread::sleep(Duration::from_millis(5));
        }
        if state.is_none() {
            let permit=loop {
                let held=CACHE_BYTES.load(Ordering::Acquire);
                if store.cache_bytes<=cache_limit && held<=cache_limit.saturating_sub(store.cache_bytes)
                    && CACHE_BYTES.compare_exchange_weak(held,held+store.cache_bytes,Ordering::AcqRel,Ordering::Acquire).is_ok() {crate::store_trace::cache_admitted(held+store.cache_bytes);break CachePermit(store.cache_bytes);}
                if cancel.is_some_and(|flag|flag.load(Ordering::Relaxed)) {return Err(io::Error::new(io::ErrorKind::Interrupted,"store cache admission cancelled"));}
                if started.elapsed()>=store.timeout {return Err(io::Error::new(io::ErrorKind::TimedOut,"store cache admission timed out"));}
                if evict_oldest_idle(self){continue;}
                std::thread::sleep(Duration::from_millis(5));
            };
            let lock=store.lock(cancel)?;
            let request_gate=store.request_gate()?;
            let db=match store.open_database() {
                Ok(db)=>db,
                Err(error)=>{
                    if std::env::var_os("DM_BUILD_TRACE").is_some(){eprintln!("DM_BUILD_TRACE store connection open failed: {} kind={:?} error={}",store.path.display(),error.kind(),error);}
                    *self.open_failure.lock().unwrap_or_else(|error|error.into_inner())=Some((Instant::now(),error.to_string()));
                    return Err(error);
                }
            };
            let now=Instant::now();
            *state=Some(Lease {db:Some(db),lock:Some(lock),permit,pending_commits:0,pending_bytes:0,checkpoint_at:now,managed_checkpoint_age:CHECKPOINT_AGE,opened:now,touched:now,request_checked:now,request_gate,managed,path:store.path.clone(),close_reason:"last-owner"});
        }
        let lease=state.as_mut().unwrap();
        let result=f(lease);
        lease.touched=Instant::now();
        // Failed transactions must not keep a poisoned connection across calls.
        if result.as_ref().is_err_and(|error| !error.get_ref().is_some_and(|inner|inner.is::<CleanTransactionAbort>())&&!matches!(error.kind(),io::ErrorKind::InvalidInput|io::ErrorKind::InvalidData|io::ErrorKind::NotFound)) {
            close_lease(&mut state,"access-error")?;
        }
        result.map_err(unwrap_transaction_abort)
    }
}

