//! Session-owned current declaration artifacts. Immutable metadata roots are
//! direct children, so rewriting an input selector cannot release old results.
use dm_store::{Commit, Key, PackedRecords, ProducerStage, RootPin, ScopedRootPublisher, Store};
use dm_work::retained_memory::AllocationReservation;
use sha2::{Digest, Sha256};
use std::{
    collections::{BTreeMap,VecDeque},
    io,
    path::Path,
    sync::{Arc, Mutex},
};
pub(crate) struct OwnerArtifactContext {
    pub(super) records: PackedRecords,
    store: Store,
    state: Mutex<State>,
    output_adopter: Mutex<(u64, Option<dm_output::wire_image::OutputPayloadAdopter>)>,
}
pub(super) struct QueuedOwner {group:String,root:String,bytes:Vec<u8>,children:Vec<Key>,charge:usize,_lease:AllocationReservation}
struct RememberedSelection {
    selector:dm_store::PackedReceiptIdentity,result:dm_store::PackedReceiptIdentity,
    _lease:AllocationReservation,charge:usize,
}
fn selection_account()->Arc<dm_work::retained_memory::AllocationAccount>{
    static ACCOUNT:std::sync::OnceLock<Arc<dm_work::retained_memory::AllocationAccount>>=std::sync::OnceLock::new();
    ACCOUNT.get_or_init(||Arc::new(Default::default())).clone()
}
struct PrivatePage {name:String,bytes:Vec<u8>,children:Vec<Key>,identities:Vec<(String,RememberedSelection)>,_lease:AllocationReservation}
fn page_account()->Arc<dm_work::retained_memory::AllocationAccount>{
    static ACCOUNT:std::sync::OnceLock<Arc<dm_work::retained_memory::AllocationAccount>>=std::sync::OnceLock::new();
    ACCOUNT.get_or_init(||Arc::new(Default::default())).clone()
}
struct State {
    private_pages:Vec<PrivatePage>,private_page_bytes:usize,

    recent:BTreeMap<String,RememberedSelection>,recent_order:VecDeque<String>,recent_hits:usize,
    pending_identities:Vec<(String,RememberedSelection)>,

    queued:Vec<QueuedOwner>,queued_bytes:usize,
    publisher: ScopedRootPublisher,
    previous: Option<RootPin>,
    generation: Arc<ProducerStage>,
    window: Arc<ProducerStage>,
    selected: BTreeMap<String, String>,
    pending: Vec<(String, String)>,
    pages: Vec<Key>,
    page_leases:Vec<AllocationReservation>,
    records:usize,
    leases: Vec<AllocationReservation>,
    bytes: usize,
    active: bool,
    complete: bool,
}
impl OwnerArtifactContext {
    pub(crate) fn open(root: &Path, scope: &str) -> io::Result<Arc<Self>> {
        let store = crate::cache_store::open(root.join("declaration-operations.redb"))?;
        let records = PackedRecords::new(store.clone(), "typed-owner-operations-v4")?;
        let publisher = ScopedRootPublisher::new(
            store.clone(),
            // Scope already binds the current project/configuration. Result
            // keys retain their emission/schema guards; ownership must replace
            // the prior generation across compiler revisions as well.
            "declaration-owner-current-v3",
            scope,
        )?;
        Ok(Arc::new(Self {
            records,
            output_adopter: Mutex::new((0, None)),
            store: store.clone(),
            state: Mutex::new(State {
                private_pages:Vec::new(),private_page_bytes:0,
                recent:BTreeMap::new(),recent_order:VecDeque::new(),recent_hits:0,pending_identities:Vec::new(),
                queued:Vec::new(),queued_bytes:0,
                publisher,
                previous: None,
                generation: Arc::new(store.begin_producer_stage(None)?),
                window: Arc::new(store.begin_producer_stage(None)?),
                selected: BTreeMap::new(),
                pending: Vec::new(),
                pages: Vec::new(),page_leases:Vec::new(),records:0,
                leases: Vec::new(),
                bytes: 0,
                active: false,
                complete: true,
            }),
        }))
    }
    // Take the optional receipts out before running publication: callbacks may
    // acquire state, and no context mutex may span source IO or stage handoff.
    pub(super) fn with_output_adopter<T>(&self, run:impl FnOnce(&mut dm_output::wire_image::OutputPayloadAdopter)->Result<T,String>)->Result<T,String> {
        let (epoch,mut adopter)={let mut cached=self.output_adopter.lock().unwrap_or_else(|e|e.into_inner());(cached.0,cached.1.take().unwrap_or_default())};
        let result=run(&mut adopter);
        if result.is_ok(){
            adopter.bound_retained_receipts();
            let mut cached=self.output_adopter.lock().unwrap_or_else(|e|e.into_inner());
            if cached.0==epoch&&cached.1.is_none(){cached.1=Some(adopter);}
        }
        // A failed publication drops optional receipts; actual source/stage
        // ownership remains with escaped handles and existing parent barriers.
        result
    }
    fn reset_output_adopter(&self){
        let old={let mut cached=self.output_adopter.lock().unwrap_or_else(|e|e.into_inner());cached.0=cached.0.checked_add(1).expect("owner adopter epoch exhausted");cached.1.take()};
        drop(old); // Stage/pin drops must run outside the adopter mutex.
    }
    pub(crate) fn begin_generation(&self) -> Result<(), String> {
        super::declaration_operations::flush_owner_publications()?;
        self.reset_output_adopter();
        let mut state = self.state.lock().unwrap_or_else(|e| e.into_inner());
        state.previous = state
            .publisher
            .pin_current(None)
            .map_err(|e| e.to_string())?;
        state.generation = Arc::new(self
            .store
            .begin_producer_stage(None)
            .map_err(|e| e.to_string())?);
        state.window = Arc::new(self
            .store
            .begin_producer_stage(None)
            .map_err(|e| e.to_string())?);
        state.private_pages.clear();state.private_page_bytes=0;
        state.recent.clear();state.recent_order.clear();state.pending_identities.clear();state.recent_hits=0;
        state.queued.clear();state.queued_bytes=0;
        state.selected.clear();
        state.pending.clear();
        state.pages.clear();state.page_leases.clear();state.records=0;
        state.leases.clear();
        state.bytes = 0;
        state.active = true;
        state.complete = true;
        Ok(())
    }
    /// Fresh owner members and metadata publish directly into this bounded
    /// current-generation window. No per-owner stage/transfer/retirement exists.
    pub(super) fn publication_stage(&self) -> io::Result<Option<Arc<ProducerStage>>> {
        let mut state=self.state.lock().unwrap_or_else(|e|e.into_inner());
        if !state.active{return Err(io::Error::other("owner generation is not active"));}
        if !state.complete{return Ok(None);}
        if (!state.pending.is_empty()||!state.queued.is_empty()) && (state.pending.len()+state.queued.len()>=32
            || state.window.owned_member_count()>=2048
            || state.window.retained_bytes()>=4*1024*1024) {
            self.flush_page(&mut state)?;
            if state.complete&&(state.window.owned_member_count()>=2048||state.window.retained_bytes()>=4*1024*1024){self.flush_pages(&mut state)?;}
        }
        if !state.complete{return Ok(None);}
        Ok(Some(Arc::clone(&state.window)))
    }
    /// Reserve a complete 32-owner authoring cohort in one actual window.
    /// Earlier selected rows must be handed off before deferred children use it.
    pub(super) fn publication_cohort_stage(&self)->io::Result<Option<Arc<ProducerStage>>>{
        let mut state=self.state.lock().unwrap_or_else(|e|e.into_inner());
        if !state.active{return Err(io::Error::other("owner generation is not active"));}
        if !state.complete{return Ok(None);}
        if !state.pending.is_empty()||!state.queued.is_empty(){self.flush_page(&mut state)?;}
        if !state.complete{return Ok(None);}
        Ok(Some(state.window.clone()))
    }
    /// Metadata is an optional accelerator; live member receipts already own
    /// their pages. Only an Applied batch may enter the complete generation.
    pub(super) fn queue_publication(&self,group:&str,root:String,bytes:Vec<u8>,children:Vec<Key>,stage:&Arc<ProducerStage>)->io::Result<()> {
        let mut state=self.state.lock().unwrap_or_else(|e|e.into_inner());
        if !state.active||!state.complete{return Err(io::Error::other("owner publication generation unavailable"));}
        if !Arc::ptr_eq(stage,&state.window){return Err(io::Error::other("owner publication window mismatch"));}
        let charge=bytes.capacity()+group.len()*8+root.capacity()*8+children.capacity()*std::mem::size_of::<Key>()*3+children.iter().map(|key|(key.namespace.capacity()+key.name.capacity())*3+128).sum::<usize>()+1024+(group.len()+root.len()+192)*4+1024;
        if charge>1024*1024{return Err(io::Error::new(io::ErrorKind::Unsupported,"owner publication row budget"));}
        if !state.queued.is_empty()&&(state.queued.len()>=32||state.queued.iter().any(|row|row.group==group)||state.queued_bytes.saturating_add(charge)>1024*1024){self.flush_queued(&mut state)?;}
        if !state.selected.contains_key(group)&&state.records.saturating_add(state.pending.len()).saturating_add(state.queued.len())>=65536 {
            state.complete=false;
            eprintln!("DM_STORE owner current generation retained prior root: selected owner bound");
            return Err(io::Error::new(io::ErrorKind::Unsupported,"owner generation inventory bound"));
        }
        let lease=super::member_source::reserve_scratch(charge)?;
        state.queued_bytes+=charge;state.queued.push(QueuedOwner{group:group.to_owned(),root,bytes,children,charge,_lease:lease});
        if state.queued.len()>=32{self.flush_queued(&mut state)?;}
        Ok(())
    }
    /// A private parent row. Its reservation covers retained bytes and all
    /// temporary cloned dependency inventories until combined Applied.
    pub(super) fn prepare_publication(&self,group:&str,root:String,bytes:Vec<u8>,children:Vec<Key>)->io::Result<QueuedOwner>{
        let charge=bytes.capacity().saturating_add(group.len().saturating_mul(8)).saturating_add(root.capacity().saturating_mul(8)).saturating_add(children.capacity().saturating_mul(std::mem::size_of::<Key>()).saturating_mul(4)).saturating_add(children.iter().fold(0usize,|n,key|n.saturating_add((key.namespace.capacity()+key.name.capacity()).saturating_mul(4)).saturating_add(256))).saturating_add(2048).saturating_add((group.len()+root.len()+192).saturating_mul(4));
        if charge>1024*1024{return Err(io::Error::new(io::ErrorKind::Unsupported,"owner combined metadata row budget"));}
        let lease=super::member_source::reserve_scratch(charge)?;
        Ok(QueuedOwner{group:group.to_owned(),root,bytes,children,charge,_lease:lease})
    }
    pub(super) fn publication_charge(row:&QueuedOwner)->usize{row.charge}
    pub(super) fn publication_payload_bytes(row:&QueuedOwner)->usize{row.bytes.len()}
    pub(super) fn publish_member_cohort(&self,rows:Vec<QueuedOwner>,writer:&mut super::member_source::MemberCaptureWriter,stage:&Arc<ProducerStage>)->io::Result<()> {
        if rows.len()>32||rows.iter().map(Self::publication_charge).try_fold(0usize,usize::checked_add).is_none_or(|n|n>1024*1024){return Err(io::Error::new(io::ErrorKind::Unsupported,"owner combined metadata cohort budget"));}
        let mut state=self.state.lock().unwrap_or_else(|e|e.into_inner());
        if !state.active||!state.complete||!Arc::ptr_eq(stage,&state.window){return Err(io::Error::new(io::ErrorKind::Unsupported,"owner combined generation unavailable"));}
        // Earlier parents may be sealed, but do not rotate this exact stage
        // while freshly authored member pages remain private in the writer.
        self.flush_queued(&mut state)?;
        if state.pending.len().saturating_add(rows.len())>32||state.records.saturating_add(state.pending.len()).saturating_add(rows.len())>65536{return Err(io::Error::new(io::ErrorKind::Unsupported,"owner combined generation inventory bound"));}
        let borrowed=rows.iter().flat_map(|row|[(row.root.as_str(),row.bytes.as_slice()),(row.group.as_str(),row.root.as_bytes())]).collect::<Vec<_>>();
        let mut edges=BTreeMap::new();let mut selectors=Vec::with_capacity(rows.len());
        for row in &rows{let root=self.records.locator_key(&row.root);let selector=self.records.locator_key(&row.group);if edges.insert(root.clone(),row.children.clone()).is_some()||edges.insert(selector.clone(),vec![root]).is_some(){return Err(io::Error::new(io::ErrorKind::Unsupported,"owner combined duplicate row"));}selectors.push(selector);}
        writer.flush_with_parents(&self.records,stage,&borrowed,&edges)?;
        // Applied selectors remain mutable; only immutable results may later
        // enter eligibility. No facade or selected row escapes before this.
        stage.keep_written_members_mutable(&selectors)?;
        drop(borrowed);drop(edges);drop(selectors);
        for row in rows{let QueuedOwner{group,root,bytes,children,mut _lease,..}=row;let extra=group.len()+root.len()+192;drop(bytes);drop(children);_lease.resize(extra*4+1024);state.bytes+=extra;state.leases.push(_lease);state.selected.insert(group.clone(),root.clone());state.pending.push((group,root));}
        Ok(())
    }
    /// Cold selector readers must see the same already-authored publication
    /// frontier that a synchronous lookup would have observed.
    pub(super) fn seal_publications(&self)->io::Result<()>{
        let mut state=self.state.lock().unwrap_or_else(|e|e.into_inner());
        self.flush_queued(&mut state)
    }
    fn flush_queued(&self,state:&mut State)->io::Result<()> {
        if state.queued.is_empty(){return Ok(());}
        let rows=state.queued.iter().flat_map(|row|[(row.root.as_str(),row.bytes.as_slice()),(row.group.as_str(),row.root.as_bytes())]).collect::<Vec<_>>();
        let mut edges=BTreeMap::new();for row in &state.queued{let root=self.records.locator_key(&row.root);edges.insert(root.clone(),row.children.clone());edges.insert(self.records.locator_key(&row.group),vec![root]);}
        if self.records.write_many_borrowed_owned(&rows,&edges,&state.window,None)?!=Commit::Applied{return Err(io::Error::other("owner metadata batch publication conflicted"));}
        // Selectors are mutable input addresses, not immutable result nodes.
        // Applied packed publication retains their exact complete closure; only
        // metadata/page results enter immutable eligibility at window completion.
        let selectors=state.queued.iter().map(|row|self.records.locator_key(&row.group)).collect::<Vec<_>>();
        state.window.keep_written_members_mutable(&selectors)?;
        drop(selectors);
        drop(rows);drop(edges);
        for row in state.queued.drain(..){
            let QueuedOwner{group,root,bytes,children,mut _lease,..}=row;
            let extra=group.len()+root.len()+192;
            drop(bytes);drop(children);_lease.resize(extra*4+1024);
            state.bytes+=extra;state.leases.push(_lease);state.selected.insert(group.clone(),root.clone());state.pending.push((group,root));
        }
        state.queued_bytes=0;
        Ok(())
    }
    pub(super) fn select_published(&self, group:&str, root:&str, stage:&Arc<ProducerStage>)->io::Result<()> {
        self.select_inner(group,root,Some(stage))
    }
    pub(super) fn select(&self, group: &str, root: &str) -> io::Result<()> {
        self.select_inner(group,root,None)
    }
    /// Transfer only exact accepted selector/result receipts. Source stages stay
    /// live through the atomic handoff; page rotation never strands later rows.
    pub(super) fn select_many(&self,rows:&[(&str,&str,&dm_store::OwnedPackedReceipt,&dm_store::OwnedPackedReceipt)])->io::Result<()> {
        if rows.len()>32{return Err(io::Error::new(io::ErrorKind::InvalidInput,"owner selection cohort exceeds32"));}
        let mut state=self.state.lock().unwrap_or_else(|e|e.into_inner());
        self.flush_queued(&mut state)?;
        if !state.active{return Err(io::Error::other("owner generation is not active"));}
        let mut at=0;
        while at<rows.len()&&state.complete {
            if state.pending.len()>=32{self.flush_page(&mut state)?;}
            if !state.complete{break;}
            let room=32usize.checked_sub(state.pending.len()).ok_or_else(||io::Error::other("owner selection pending count invalid"))?;
            let end=at.checked_add(room).ok_or_else(||io::Error::other("owner selection count overflow"))?.min(rows.len());
            let mut accepted:Vec<(&str,&str,usize,AllocationReservation)>=Vec::new();let mut receipts=Vec::new();
            for &(group,root,selector,result) in &rows[at..end] {
                if selector.key()!=&self.records.locator_key(group)||result.key()!=&self.records.locator_key(root){return Err(io::Error::new(io::ErrorKind::InvalidInput,"owner selection receipt address mismatch"));}
                if state.recent.get(group).is_some_and(|entry|selector.matches_identity(&entry.selector)&&result.matches_identity(&entry.result)){state.recent_hits+=1;continue;}
                // A sealed private page has not entered the generation memo,
                // but its exact roots are still owned by this current window.
                // Re-selecting that same accepted pair adds no new dependency.
                if state.window.owns(result.key())&&state.private_pages.iter().flat_map(|page|&page.identities).any(|(old,entry)|old==group&&selector.matches_identity(&entry.selector)&&result.matches_identity(&entry.result)){state.recent_hits+=1;continue;}
                if accepted.iter().rev().find(|(old,_,_,_)|*old==group).map(|(_,old,_,_)|*old==root).unwrap_or_else(||state.selected.get(group).is_some_and(|old|old==root)){continue;}
                let extra=group.len()+root.len()+192;
                let lease=if state.records+state.pending.len()+accepted.len()<65536 {super::member_source::reserve_scratch(extra.saturating_mul(4).saturating_add(1024)).ok()}else{None};
                let Some(lease)=lease else {state.complete=false;eprintln!("DM_STORE owner current generation retained prior root: metadata pressure");return Ok(());};
                receipts.push(selector);receipts.push(result);accepted.push((group,root,extra,lease));
            }
            if !receipts.is_empty(){
                let matched=self.records.admit_owned_receipts(&receipts,&state.window,None)?;
                if matched.len()!=receipts.len()||matched.iter().any(|accepted|!*accepted){return Err(io::Error::other("selected owner receipt changed"));}
            }
            for(group,root,extra,lease)in accepted {
                // Only exact receipts admitted above are remembered. Their source
                // stages are deliberately not retained by the bounded memo.
                if let Some((_,_,selector,result))=rows[at..end].iter().rev().find(|(g,r,_,_)|*g==group&&*r==root){
                    let charge=selector.identity_retained_bytes().saturating_add(result.identity_retained_bytes()).saturating_add(group.len().saturating_mul(2)).saturating_add(512);
                    let account=selection_account();
                    let mut reservation=account.try_reserve(charge,1024*1024);
                    while reservation.is_none(){let Some(old)=state.recent_order.pop_front()else{break;};state.recent.remove(&old);reservation=account.try_reserve(charge,1024*1024);}
                    if let Some(reservation)=reservation{state.pending_identities.push((group.to_owned(),RememberedSelection{selector:selector.identity(),result:result.identity(),_lease:reservation,charge}));}
                }
                state.leases.push(lease);state.bytes+=extra;state.selected.insert(group.to_owned(),root.to_owned());state.pending.push((group.to_owned(),root.to_owned()));
            }
            if state.pending.len()>=32 {self.flush_page(&mut state)?;}
            at=end;
        }
        Ok(())
    }
    fn select_inner(&self, group:&str, root:&str, published:Option<&Arc<ProducerStage>>)->io::Result<()> {
        let mut state = self.state.lock().unwrap_or_else(|e| e.into_inner());
        self.flush_queued(&mut state)?;
        if !state.active {
            return Err(io::Error::other("owner generation is not active"));
        }
        if !state.complete {
            return Ok(());
        }
        if state.selected.get(group).is_some_and(|old| old == root) {
            return Ok(());
        }
        let extra = group.len() + root.len() + 192;
        let lease = if state.records.saturating_add(state.pending.len()) < 65536 {
            super::member_source::reserve_scratch(extra.saturating_mul(4).saturating_add(1024)).ok()
        } else {
            None
        };
        let Some(lease) = lease else {
            state.complete = false;
            eprintln!("DM_STORE owner current generation retained prior root: metadata pressure");
            return Ok(());
        };
        let keys = [
            self.records.locator_key(group),
            self.records.locator_key(root),
        ];
        let witnesses = self.store.witness_many(&keys, 64 * 1024, None)?;
        if witnesses.len() != 2 || witnesses.iter().any(|row| row.value_digest.is_none()) {
            return Err(io::Error::other("selected owner source disappeared"));
        }
        // The synchronous Applied writer already owns these exact rows. Only
        // accepted carried/cold roots require a separate ownership transfer.
        if let Some(stage)=published {
            if !Arc::ptr_eq(stage,&state.window)||keys.iter().any(|key|!stage.owns(key)){
                return Err(io::Error::other("owner publication window mismatch"));
            }
        } else if state.window.retain_named(&witnesses, None)? != Commit::Applied {
            return Err(io::Error::other("selected owner source changed"));
        }
        state.leases.push(lease);
        state.bytes += extra;
        state.selected.insert(group.to_owned(), root.to_owned());
        state.pending.push((group.to_owned(), root.to_owned()));
        if state.pending.len() >= 32 {
            self.flush_page(&mut state)?;
        }
        Ok(())
    }
    /// Encode one existing32-owner page privately. The window continues to own
    /// its exact result roots until a complete bounded page cohort is handed off.
    fn flush_page(&self,state:&mut State)->io::Result<()> {
        self.flush_queued(state)?;
        if state.pending.is_empty(){return Ok(());}
        // Reserve framing, geometric child capacities and publication copies
        // before encoding; persistent private-page bytes stay below512KiB.
        let raw_bound=state.pending.iter().map(|(group,root)|group.len()+root.len()+16).sum::<usize>().saturating_add(16);
        let allowance=raw_bound.saturating_mul(2)+state.pending.iter().map(|(_,root)|root.len()*4+self.records.locator_key(root).namespace.len()*4+512).sum::<usize>()+4096;
        if raw_bound>128*1024||state.private_page_bytes.saturating_add(allowance)>512*1024{state.complete=false;eprintln!("DM_STORE owner current generation retained prior root: private page admission pressure");return Ok(());}
        let Some(mut lease)=page_account().try_reserve(allowance,512*1024)else{state.complete=false;eprintln!("DM_STORE owner current generation retained prior root: private page admission pressure");return Ok(());};
        let mut buffer=dm_store::BoundedBytes::new(128*1024);
        serde::Serialize::serialize(&state.pending,&mut rmp_serde::Serializer::new(&mut buffer)).map_err(io::Error::other)?;
        let bytes=buffer.into_inner();
        let name=format!("owner-generation-page:{:x}",Sha256::digest(&bytes));
        let mut children=state.pending.iter().map(|(_,root)|self.records.locator_key(root)).collect::<Vec<_>>();children.sort();children.dedup();
        let charge=bytes.capacity()+name.capacity()*3+children.capacity()*std::mem::size_of::<Key>()*3+children.iter().map(|key|(key.namespace.capacity()+key.name.capacity())*3+128).sum::<usize>()+4096;
        if charge>allowance{state.complete=false;eprintln!("DM_STORE owner current generation retained prior root: private page admission pressure");return Ok(());}
        lease.resize(charge);
        state.private_page_bytes+=charge;state.private_pages.push(PrivatePage{name,bytes,children,identities:std::mem::take(&mut state.pending_identities),_lease:lease});
        state.records=state.records.saturating_add(state.pending.len());
        state.pending.clear();state.selected.clear();state.leases.clear();state.bytes=0;
        if state.private_pages.len()>=4||state.window.owned_member_count()>=2048||state.window.retained_bytes()>=4*1024*1024{self.flush_pages(state)?;}
        Ok(())
    }
    /// The complete cohort is Applied before generation retention, eligibility
    /// or memo admission. Failed publication leaves all private state owned.
    fn flush_pages(&self,state:&mut State)->io::Result<()> {
        if state.private_pages.is_empty(){return Ok(());}
        if !state.pending.is_empty(){return Err(io::Error::other("owner page handoff has unsealed rows"));}
        // Compact generation inventory is charged separately from the transient
        //512KiB private-page workspace, and remains admitted after page release.
        let keys=state.private_pages.iter().map(|page|self.records.locator_key(&page.name)).collect::<Vec<_>>();
        let inventory_charge=keys.iter().map(|key|key.namespace.capacity()+key.name.capacity()+std::mem::size_of::<Key>()*2+std::mem::size_of::<AllocationReservation>()*2+64).sum::<usize>();
        let mut inventory_lease=match super::member_source::reserve_scratch(inventory_charge){Ok(lease)=>lease,Err(error)if error.kind()==io::ErrorKind::Unsupported&&!dm_store::source_error::is_required_source_error(&error)=>{state.complete=false;eprintln!("DM_STORE owner current generation retained prior root: private page admission pressure");return Ok(());},Err(error)=>return Err(error)};
        let rows=state.private_pages.iter().map(|page|(page.name.as_str(),page.bytes.as_slice())).collect::<Vec<_>>();
        let edges=state.private_pages.iter().map(|page|(self.records.locator_key(&page.name),page.children.clone())).collect::<BTreeMap<_,_>>();
        if self.records.write_many_borrowed_owned(&rows,&edges,&state.window,None)?!=Commit::Applied{return Err(io::Error::other("owner generation page publication conflict"));}
        drop(rows);drop(edges);
        let witnesses=self.store.witness_many(&keys,64*1024,None)?;
        if witnesses.len()!=keys.len()||witnesses.iter().zip(&keys).any(|(witness,key)|witness.key!=*key||witness.value_digest.is_none()){return Err(io::Error::other("owner generation page witness mismatch"));}
        if state.generation.retain_named(&witnesses,None)?!=Commit::Applied{return Err(io::Error::other("owner generation page retention conflict"));}
        state.window.mark_complete_packed_members(None)?;
        // Transfer the separately admitted inventory reservation to compact
        // generation keys; release raw page buffers after handoff.
        for (page,key) in state.private_pages.drain(..).zip(keys){
            let charge=key.namespace.capacity()+key.name.capacity()+std::mem::size_of::<Key>()*2+std::mem::size_of::<AllocationReservation>()*2+64;
            let lease=inventory_lease.split_off(charge).ok_or_else(||io::Error::other("owner generation page accounting transfer"))?;
            state.page_leases.push(lease);state.pages.push(key);
            // Only now does the generation own this page's exact result closure.
            for(group,entry)in page.identities{
                if state.recent.contains_key(&group){state.recent_order.retain(|old|old!=&group);}
                while state.recent.len()>=1024{let Some(old)=state.recent_order.pop_front()else{break;};state.recent.remove(&old);}
                state.recent_order.push_back(group.clone());state.recent.insert(group,entry);
            }
        }
        state.private_page_bytes=0;
        state.window=Arc::new(self.store.begin_producer_stage(None)?);
        Ok(())
    }
    pub(crate) fn finish_generation(&self) -> Result<(), String> {
        super::declaration_operations::flush_owner_publications()?;
        self.reset_output_adopter();
        let mut state = self.state.lock().unwrap_or_else(|e| e.into_inner());
        if !state.active {
            return Ok(());
        }
        if !state.complete {
            state.active = false;
            state.private_pages.clear();state.private_page_bytes=0;
            state.recent.clear();state.recent_order.clear();state.pending_identities.clear();
            state.queued.clear();state.queued_bytes=0;
            state.pending.clear();
            state.pages.clear();state.page_leases.clear();state.records=0;
            state.selected.clear();
            state.leases.clear();
            state.bytes = 0;
            return Ok(());
        }
        self.flush_page(&mut state).map_err(|e| e.to_string())?;
        if state.complete{self.flush_pages(&mut state).map_err(|e| e.to_string())?;}
        if !state.complete{
            state.active=false;state.private_pages.clear();state.private_page_bytes=0;
            state.pending.clear();state.selected.clear();state.leases.clear();state.bytes=0;
            state.pending_identities.clear();state.recent.clear();state.recent_order.clear();
            state.pages.clear();state.page_leases.clear();state.records=0;
            return Ok(());
        }
        eprintln!("DM_STORE owner selection memo: hits={} entries={} records={}",state.recent_hits,state.recent.len(),state.records);
        // Smaller ownership windows must not enlarge the complete head beyond
        // its child/byte limits. Immutable fanout nodes own exact page roots.
        if state.pages.len()>512 {
            let mut groups=Vec::new();
            for pages in state.pages.chunks(128) {
                let mut buffer=dm_store::BoundedBytes::new(64*1024);
                serde::Serialize::serialize(pages,&mut rmp_serde::Serializer::new(&mut buffer)).map_err(|e|e.to_string())?;
                let bytes=buffer.into_inner();
                let name=format!("owner-generation-fanout:{:x}",Sha256::digest(&bytes));
                let key=self.records.locator_key(&name);
                let edges=BTreeMap::from([(key.clone(),pages.to_vec())]);
                if self.records.write_many_borrowed_owned(&[(&name,&bytes)],&edges,&state.generation,None).map_err(|e|e.to_string())?!=Commit::Applied {
                    return Err("owner generation fanout publication conflict".into());
                }
                groups.push(key);
            }
            state.pages=groups;
        }
        let mut buffer = dm_store::BoundedBytes::new(128 * 1024);
        serde::Serialize::serialize(
            &(2u32, state.records, &state.pages),
            &mut rmp_serde::Serializer::new(&mut buffer),
        )
        .map_err(|e| e.to_string())?;
        let bytes = buffer.into_inner();
        let name = format!("owner-generation:{:x}", Sha256::digest(&bytes));
        let edges = BTreeMap::from([(self.records.locator_key(&name), state.pages.clone())]);
        if self
            .records
            .write_many_borrowed_owned(&[(&name, &bytes)], &edges, &state.generation, None)
            .map_err(|e| e.to_string())?
            != Commit::Applied
        {
            return Err("owner generation publication conflict".into());
        }
        let witness = self
            .store
            .witness_many(&[self.records.locator_key(&name)], 64 * 1024, None)
            .map_err(|e| e.to_string())?
            .pop()
            .ok_or("owner generation witness absent")?;
        let pin = state
            .publisher
            .publish(&witness, None)
            .map_err(|e| e.to_string())?;
        // Only an Applied complete current generation permits witnessed
        // migration of this exact scope's historical selector families.
        if let Err(error)=state.publisher.retire_previous_namespaces(&["declaration-owner-current-v2-"],64,256*1024,None){
            eprintln!("DM_STORE owner historical scoped aliases retained conservatively: {error}");
        }
        state
            .generation
            .mark_complete_packed_members(None)
            .map_err(|e| e.to_string())?;
        state.previous = Some(pin);
        state.active = false;
        state.recent.clear();state.recent_order.clear();state.pending_identities.clear();
        // The published pin now owns the complete encoded inventory. No current
        // lookup uses this construction roster after successful handoff.
        state.selected = BTreeMap::new();
        state.pending = Vec::new();
        state.pages = Vec::new();state.page_leases=Vec::new();state.records=0;
        state.leases = Vec::new();
        state.bytes = 0;
        Ok(())
    }
    pub(crate) fn resident_bytes(&self) -> usize {
        let adopter_bytes=self.output_adopter.lock().unwrap_or_else(|e|e.into_inner()).1.as_ref().map_or(0,dm_output::wire_image::OutputPayloadAdopter::retained_bytes);
        let state = self.state.lock().unwrap_or_else(|e| e.into_inner());
        std::mem::size_of::<Self>() + adopter_bytes
            + state.bytes
            + state.private_page_bytes
            + state.recent.values().map(|entry|entry.charge).sum::<usize>()
            + state.pending_identities.iter().map(|(_,entry)|entry.charge).sum::<usize>()
            + state.private_pages.iter().flat_map(|page|&page.identities).map(|(_,entry)|entry.charge).sum::<usize>()
            + state.queued_bytes
            + state.queued.capacity()*std::mem::size_of::<QueuedOwner>()
            + state.pages.capacity() * std::mem::size_of::<Key>()
            +state.pages.iter().map(|key|key.namespace.capacity()+key.name.capacity()).sum::<usize>()
            +state.page_leases.capacity()*std::mem::size_of::<AllocationReservation>()
            + state.pending.capacity() * std::mem::size_of::<(String, String)>()
            + state.generation.retained_bytes()
            + state.window.retained_bytes()
            + state.previous.as_ref().map_or(0, RootPin::retained_bytes)
            + self.records.retained_index_bytes()
            + state.publisher.retained_bytes()
    }
}
