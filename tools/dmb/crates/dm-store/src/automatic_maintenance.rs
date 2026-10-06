//! One cooperative, admitted maintenance step per admitted database lifetime.
//! Exact collectors/cursors grant authority; age controls work only. Live named
//! aliases, pins and stages remain protected by their transactional incoming
//! counts. No namespace guessing, full pass, compaction or cache deletion.
use super::*;
impl Store {
    pub(super) fn automatic_maintenance(&self,cancel:Option<&AtomicBool>)->io::Result<()> {
        let started=Instant::now();
        let deadline=started+Duration::from_millis(100);
        let account=std::sync::Arc::new(dm_work::retained_memory::AllocationAccount::default());
        // Covers bounded candidate keys, marker decoding and collector scratch.
        // Existing redb cache/record bounds govern backend row bodies; this is
        // not a claim that every arbitrarily large stored value fits16MiB.
        // Phases are sequential; no payloads escape this maintenance call.
        let Some(_lease)=account.try_reserve(16*1024*1024,16*1024*1024)else{
            if std::env::var_os("DM_BUILD_TRACE").is_some(){eprintln!("DM_BUILD_TRACE automatic cache maintenance declined: {} reason=admission",self.path.display());}
            return Ok(());
        };
        let result=(||->io::Result<_>{
            let named=self.maintain_retirable_roots_until(16,256*1024,cancel,Some(deadline))?;
            let pages=if Instant::now()<deadline{Some(self.maintain_dependencies_until(32,4*1024*1024,cancel,Some(deadline))?)}else{None};
            let payloads=if Instant::now()<deadline{Some(self.maintain_payloads_until(32,4*1024*1024,cancel,Some(deadline))?)}else{None};
            Ok((named,pages,payloads))
        })();
        // Deadline checks happen between bounded records/phases. Redb IO and
        // durable commits can exceed100ms; this is not a wall-clock guarantee.
        if std::env::var_os("DM_BUILD_TRACE").is_some(){eprintln!("DM_BUILD_TRACE automatic cache maintenance: {} elapsed={:.3}s result={result:?}",self.path.display(),started.elapsed().as_secs_f64());}
        result.map(|_|())
    }
}
