//! Transactional raw-payload collection. Named heads and explicit content-owner
//! edges contribute to the same counts; named records and DAG pages are roots;
//! this module never removes them. Maintenance is explicit and bounded.
use super::*;
pub(super) const COUNTS:TableDefinition<&str,u64>=TableDefinition::new("payload_refs_v4");
const STATE:TableDefinition<&str,&[u8]>=TableDefinition::new("payload_gc_v4");
#[derive(Default,Serialize,Deserialize)]
pub(super) struct State {pub complete:bool,pub head_cursor:Option<String>,sweep_cursor:Option<String>}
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
    // Called only while atomically upgrading the schema; restarting an existing
    // v4 database must never reset its progress or reference counts.
    save(tx,&State::default())
}
fn adjust(table:&mut redb::Table<'_,&str,u64>,identity:&str,add:bool)->io::Result<()> {
    let old=table.get(identity).map_err(error)?.map(|value|value.value()).unwrap_or(0);
    let next=if add{old.checked_add(1)}else{old.checked_sub(1)}.ok_or_else(||invalid_data("payload reference count overflow/underflow"))?;
    table.insert(identity,next).map_err(error)?;Ok(())
}
pub(super) fn replace(table:&mut redb::Table<'_,&str,u64>,state:&State,key:&str,old:Option<&str>,new:Option<&str>)->io::Result<()> {
    if !state.complete&&!state.head_cursor.as_deref().is_some_and(|cursor|key<=cursor){return Ok(());}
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
    /// Advance reference-count migration or reclaim unreachable raw payloads.
    /// Never removes named records/pages. Limits bound each transaction to at
    /// most 1024 rows and the caller's byte budget (maximum 256 MiB). Invoke
    /// during explicit maintenance, not each compiler query. redb reuses freed
    /// pages; this does not promise to shrink the database file.
    pub fn maintain_payloads(&self,max_rows:usize,max_bytes:usize,cancel:Option<&AtomicBool>)->io::Result<PayloadGcStats> {
        if max_rows==0||max_rows>1024||max_bytes==0||max_bytes>MAX_RECORD{return Err(io::Error::new(io::ErrorKind::InvalidInput,"invalid payload GC budget"));}
        self.access(cancel,|db|{
            let tx=db.begin_write().map_err(error)?;let mut state=load(&tx)?;let mut stats=PayloadGcStats::default();
            let mut counts=tx.open_table(COUNTS).map_err(error)?;
            if !state.complete {
                let mut rows=Vec::new();let mut bytes=0usize;let mut exhausted=true;
                {
                    let heads=tx.open_table(HEADS).map_err(error)?;
                    let start=state.head_cursor.as_deref().unwrap_or("");
                    for row in heads.range(start..).map_err(error)? {
                        let (key,value)=row.map_err(error)?;let key=key.value();
                        if state.head_cursor.as_deref()==Some(key){continue;}
                        if cancel.is_some_and(|flag|flag.load(Ordering::Relaxed)){return Err(io::Error::new(io::ErrorKind::Interrupted,"payload GC cancelled"));}
                        let cost=key.len().saturating_add(value.value().len());
                        if rows.len()==max_rows||cost>max_bytes.saturating_sub(bytes){
                            if rows.is_empty(){return Err(io::Error::new(io::ErrorKind::InvalidInput,"payload GC head exceeds transaction byte budget"));}
                            exhausted=false;break;
                        }
                        let (identity,_)=immutable_records::decode_head(value.value())?;
                        bytes+=cost;rows.push((key.to_owned(),identity));
                    }
                }
                for (key,identity) in rows {adjust(&mut counts,&identity,true)?;state.head_cursor=Some(key);stats.heads_scanned+=1;}
                state.complete=exhausted;
            } else {
                let mut rows=Vec::new();let mut bytes=0usize;let mut exhausted=true;
                {
                    let payloads=tx.open_table(PAYLOADS).map_err(error)?;
                    let start=state.sweep_cursor.as_deref().unwrap_or("");
                    for row in payloads.range(start..).map_err(error)? {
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
                for (key,size,remove) in rows {if remove{payloads.remove(key.as_str()).map_err(error)?;counts.remove(key.as_str()).map_err(error)?;stats.payloads_deleted+=1;stats.reclaimed_bytes+=size;}state.sweep_cursor=Some(key);stats.payloads_scanned+=1;}
                if exhausted{state.sweep_cursor=None;}
            }
            stats.migration_complete=state.complete;drop(counts);save(&tx,&state)?;tx.commit().map_err(error)?;Ok(stats)
        })
    }
}
