//! Transactional raw-payload collection. Named heads and explicit content-owner
//! edges contribute to the same counts; named records and DAG pages are roots;
//! this module never removes them. Maintenance is explicit and bounded.
use super::*;
pub(super) const COUNTS:TableDefinition<&str,u64>=TableDefinition::new("payload_refs_v4");
const STATE:TableDefinition<&str,&[u8]>=TableDefinition::new("payload_gc_v4");
#[derive(Default,Serialize,Deserialize)]
pub(super) struct State {sweep_cursor:Option<String>}
#[derive(Clone,Copy,Debug,Default)]
pub struct PayloadGcStats {pub heads_scanned:usize,pub payloads_scanned:usize,pub payloads_deleted:usize,pub reclaimed_bytes:usize,pub migration_complete:bool}
pub(super) fn load(tx:&redb::WriteTransaction)->io::Result<State> {
    let table=tx.open_table(STATE).map_err(error)?;
    let value=table.get("state").map_err(error)?.ok_or_else(||invalid_data("missing payload GC state"))?;
    if value.value().len()>2*1024*1024{return Err(invalid_data("oversize payload GC state"));}
    serde_json::from_slice(&decode_record(value.value())?).map_err(error)
}
fn save(tx:&redb::WriteTransaction,state:&State)->io::Result<()> {
    let bytes=encode_record(&serde_json::to_vec(state).map_err(error)?);
    tx.open_table(STATE).map_err(error)?.insert("state",bytes.as_slice()).map_err(error)?;Ok(())
}
pub(super) fn initialize(tx:&redb::WriteTransaction)->io::Result<()> {
    tx.open_table(COUNTS).map_err(error)?;
    // Initialize only the newly created current schema.
    save(tx,&State::default())
}
fn adjust(table:&mut redb::Table<'_,&str,u64>,identity:&str,add:bool)->io::Result<()> {
    let old=table.get(identity).map_err(error)?.map(|value|value.value()).unwrap_or(0);
    let next=if add{old.checked_add(1)}else{old.checked_sub(1)}.ok_or_else(||invalid_data("payload reference count overflow/underflow"))?;
    table.insert(identity,next).map_err(error)?;Ok(())
}
pub(super) fn replace(table:&mut redb::Table<'_,&str,u64>,_key:&str,old:Option<&str>,new:Option<&str>)->io::Result<()> {
    if old==new {
        if let Some(identity)=old {
            if table.get(identity).map_err(error)?.is_none_or(|value|value.value()==0){return Err(invalid_data("live payload has no positive reference count"));}
        }
        return Ok(());
    }
    if let Some(old)=old{adjust(table,old,false)?;}
    if let Some(new)=new{adjust(table,new,true)?;}
    Ok(())
}
impl Store {
    /// Reclaim unreachable raw payloads using current transactional reference counts.
    /// Never removes named records/pages. Limits bound each transaction to at
    /// most 1024 rows and the caller's byte budget (maximum 256 MiB). Invoke
    /// during explicit maintenance, not each compiler query. redb reuses freed
    /// pages; this does not promise to shrink the database file.
    pub fn maintain_payloads(&self,max_rows:usize,max_bytes:usize,cancel:Option<&AtomicBool>)->io::Result<PayloadGcStats> {
        self.maintain_payloads_until(max_rows,max_bytes,cancel,None)
    }
    pub(super) fn maintain_payloads_until(&self,max_rows:usize,max_bytes:usize,cancel:Option<&AtomicBool>,deadline:Option<Instant>)->io::Result<PayloadGcStats>{
        if max_rows==0||max_rows>1024||max_bytes==0||max_bytes>MAX_RECORD{return Err(io::Error::new(io::ErrorKind::InvalidInput,"invalid payload GC budget"));}
        self.session.transaction(self,cancel,|tx|{
            let mut state=load(tx)?;let previous_cursor=state.sweep_cursor.clone();let mut stats=PayloadGcStats::default();
            let mut counts=tx.open_table(COUNTS).map_err(error)?;
            {
                let mut rows=Vec::new();let mut bytes=0usize;let mut exhausted=true;
                {
                    let payloads=tx.open_table(PAYLOADS).map_err(error)?;
                    let start=state.sweep_cursor.as_deref().unwrap_or("");
                    for row in payloads.range(start..).map_err(error)? {
                        if deadline.is_some_and(|end|Instant::now()>=end){exhausted=false;break;}
                        let (key,value)=row.map_err(error)?;let key=key.value();
                        if state.sweep_cursor.as_deref()==Some(key){continue;}
                        if cancel.is_some_and(|flag|flag.load(Ordering::Relaxed)){return Err(io::Error::new(io::ErrorKind::Interrupted,"payload GC cancelled"));}
                        if rows.len()==max_rows{exhausted=false;break;}
                        let refs=counts.get(key).map_err(error)?.map(|value|value.value()).unwrap_or(0);
                        let size=value.value().len();let remove=refs==0&&size<=max_bytes.saturating_sub(bytes);
                        if remove{bytes+=size;}
                        rows.push((key.to_owned(),size,remove));
                    }
                }
                let mut payloads=tx.open_table(PAYLOADS).map_err(error)?;
                for (key,size,remove) in rows {if deadline.is_some_and(|end|Instant::now()>=end){exhausted=false;break;}if cancel.is_some_and(|flag|flag.load(Ordering::Relaxed)){return Err(io::Error::new(io::ErrorKind::Interrupted,"payload GC cancelled"));}if remove{payloads.remove(key.as_str()).map_err(error)?;counts.remove(key.as_str()).map_err(error)?;stats.payloads_deleted+=1;stats.reclaimed_bytes+=size;}state.sweep_cursor=Some(key);stats.payloads_scanned+=1;}
                if exhausted{state.sweep_cursor=None;}
            }
            stats.migration_complete=true;drop(counts);
            let changed=stats.payloads_deleted>0||state.sweep_cursor!=previous_cursor;
            if changed{save(tx,&state)?;}
            let bytes=stats.reclaimed_bytes.saturating_add(state.sweep_cursor.as_ref().map_or(128,|value|value.len()+128));
            Ok((if changed{Commit::Applied}else{Commit::Conflict},stats,bytes))
        })
    }
}
