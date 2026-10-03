//! Immutable raw payloads rooted atomically by bounded named producer records.
//! Roots are conservatively retained until explicit witnessed retirement. A read
//! snapshot protects in-flight admission; lazy readers need retained roots.
use super::*;
const ROOT_NAMESPACE:&str="content-object-roots-v1";
const ROOT_PREFIX:&str="{\"namespace\":\"content-object-roots-v1\",";
const OWNERS:TableDefinition<&str,&[u8]>=TableDefinition::new("content_payload_owners_v6");
const MAGIC:&[u8;8]=b"DMOBJR01";
const MAX_OBJECTS:usize=8192;
const MAX_BYTES:usize=8*1024*1024;
const MAX_RETAINED_AUTH_BYTES:usize=64*1024*1024;
pub(super) struct Prepared{root:String,root_identity:String,root_payload:AuthenticatedPayload,retained_auth_bytes:usize,identities:Vec<String>,payloads:BTreeMap<String,AuthenticatedPayload>}
impl Prepared {
    pub(super) fn publication_stats(&self)->(usize,usize){(self.payloads.len(),self.payloads.values().map(|payload|payload.envelope().len()).sum())}
}
pub(super) fn initialize(tx:&redb::WriteTransaction)->io::Result<()>{tx.open_table(OWNERS).map_err(error)?;Ok(())}
fn descriptor(identities:&[String])->io::Result<Vec<u8>>{
    let mut bytes=MAGIC.to_vec();bytes.extend_from_slice(&(identities.len() as u32).to_le_bytes());
    for identity in identities{for pair in identity.as_bytes().chunks_exact(2){let text=std::str::from_utf8(pair).map_err(error)?;bytes.push(u8::from_str_radix(text,16).map_err(error)?);}}
    Ok(bytes)
}
fn decode_owner(bytes:&[u8])->io::Result<Vec<String>>{
    if bytes.len()>12+32*MAX_OBJECTS+32{return Err(invalid_data("content root ownership exceeds bound"));}
    let bytes=decode_record(bytes)?;
    if bytes.len()<12||&bytes[..8]!=MAGIC{return Err(invalid_data("content root ownership header"));}
    let count=u32::from_le_bytes(bytes[8..12].try_into().unwrap()) as usize;
    if count>MAX_OBJECTS||bytes.len()!=12+32*count{return Err(invalid_data("content root ownership extent"));}
    let identities=bytes[12..].chunks_exact(32).map(immutable_records::hex).collect::<Vec<_>>();
    if !identities.windows(2).all(|pair|pair[0]<pair[1]){return Err(invalid_data("content root ownership order"));}Ok(identities)
}
// This namespace admits only immutable object publication and exact retirement.
// Ordinary named writes must not accidentally clear raw-payload ownership.
pub(super) fn validate_changes(witnesses:&[ReadWitness],changes:&[PublicationChange<'_>],prepared:Option<&Prepared>)->io::Result<()>{
    for change in changes{
        let key=change.key();if key.namespace!=ROOT_NAMESPACE{continue;}
        if change.payload().is_some(){
            let source=key.encode()?;
            if !prepared.is_some_and(|prepared|source==prepared.root&&change.prepared().is_some_and(|payload|payload.identity()==prepared.root_payload.identity())){
                return Err(io::Error::new(io::ErrorKind::InvalidInput,"content roots require immutable object publication"));
            }
        }else if !witnesses.iter().any(|witness|&witness.key==key&&witness.value_digest.is_some()){
            return Err(io::Error::new(io::ErrorKind::InvalidInput,"content root retirement requires an exact present witness"));
        }
    }
    Ok(())
}
pub(super) fn immutable_root_matches(prepared:&Prepared,heads:&redb::Table<'_,&str,&[u8]>,records:&redb::Table<'_,&str,&[u8]>,payloads:&redb::Table<'_,&str,&[u8]>)->io::Result<bool>{
    let existing=if let Some(head)=heads.get(prepared.root.as_str()).map_err(error)?{
        let (identity,len)=immutable_records::decode_head(head.value())?;
        if len>12+32*MAX_OBJECTS{return Err(invalid_data("existing content root exceeds extent bound"));}
        let raw=payloads.get(identity.as_str()).map_err(error)?.ok_or_else(||invalid_data("existing content root payload missing"))?;
        Some(immutable_records::verify_payload(raw.value(),Some((&identity,len)))?.identity().to_owned())
    }else if let Some(raw)=records.get(prepared.root.as_str()).map_err(error)?{
        if raw.value().len()>12+32*MAX_OBJECTS+32{return Err(invalid_data("existing content root exceeds extent bound"));}
        Some(immutable_records::verify_payload(raw.value(),None)?.identity().to_owned())
    }else{None};
    Ok(existing.is_none_or(|identity|identity==prepared.root_identity))
}
pub(super) fn publish_payloads(prepared:&Prepared,payloads:&mut redb::Table<'_,&str,&[u8]>,cancel:Option<&AtomicBool>)->io::Result<()>{
    for (identity,payload) in &prepared.payloads{
        let bytes=payload.envelope();
        if cancel.is_some_and(|flag|flag.load(Ordering::Relaxed)){return Err(io::Error::new(io::ErrorKind::Interrupted,"content publication cancelled"));}
        let same=payloads.get(identity.as_str()).map_err(error)?.is_some_and(|old|old.value()==bytes);
        if !same{payloads.insert(identity.as_str(),bytes).map_err(error)?;}
    }
    let mut retained_bytes=0usize;
    for identity in &prepared.identities{
        if prepared.payloads.contains_key(identity){continue;}
        if cancel.is_some_and(|flag|flag.load(Ordering::Relaxed)){return Err(io::Error::new(io::ErrorKind::Interrupted,"content retained validation cancelled"));}
        let bytes=payloads.get(identity.as_str()).map_err(error)?.ok_or_else(||invalid_data("retained content payload missing"))?;
        let cost=bytes.value().len();
        if cost>prepared.retained_auth_bytes.saturating_sub(retained_bytes){return Err(io::Error::new(io::ErrorKind::InvalidInput,"retained content validation exceeds explicit byte budget"));}
        retained_bytes+=cost;
        let value=immutable_records::verify_payload(bytes.value(),None)?;
        if value.identity()!=identity{return Err(invalid_data("retained content payload identity mismatch"));}
    }
    Ok(())
}
pub(super) fn replace_owner(tx:&redb::WriteTransaction,counts:&mut redb::Table<'_,&str,u64>,source:&str,prepared:Option<&Prepared>)->io::Result<()>{
    // Key::encode uses stable namespace-first struct fields. Avoid an extra
    // ownership-table read for every ordinary compiler named record.
    if !source.starts_with(ROOT_PREFIX){return Ok(());}
    let mut owners=tx.open_table(OWNERS).map_err(error)?;
    let old=owners.get(source).map_err(error)?.map(|value|decode_owner(value.value())).transpose()?.unwrap_or_default();
    let new=prepared.filter(|prepared|prepared.root==source).map(|prepared|prepared.identities.as_slice()).unwrap_or_default();
    // Ownership contributions are always counted, independently of legacy
    // HEAD migration's cursor. Its later scan adds only each HEAD contribution.
    for identity in &old{if counts.get(identity.as_str()).map_err(error)?.is_none_or(|value|value.value()==0){return Err(invalid_data("live content owner has no payload count"));}}
    if old==new{return Ok(());}
    for identity in &old{if new.binary_search(identity).is_err(){let current=counts.get(identity.as_str()).map_err(error)?.map_or(0,|value|value.value());let next=current.checked_sub(1).ok_or_else(||invalid_data("content owner count underflow"))?;counts.insert(identity.as_str(),next).map_err(error)?;}}
    for identity in new{if old.binary_search(identity).is_err(){let current=counts.get(identity.as_str()).map_err(error)?.map_or(0,|value|value.value());let next=current.checked_add(1).ok_or_else(||invalid_data("content owner count overflow"))?;counts.insert(identity.as_str(),next).map_err(error)?;}}
    if new.is_empty(){owners.remove(source).map_err(error)?;}else{
        // The root descriptor and ownership row use identical authenticated
        // bytes; reuse the certificate instead of encoding/hashing it again.
        let encoded=prepared.ok_or_else(||invalid_data("content owner lacks prepared root"))?.root_payload.envelope();
        owners.insert(source,encoded).map_err(error)?;
    }
    Ok(())
}
impl Store{
    /// Publish authenticated immutable objects and one named owning root in one
    /// transaction. No headless payload publication exists. Root namespace must
    /// be content-object-roots-v1; its name can carry a producer/version prefix.
    /// Fresh and retained identities jointly fit 8192 leaves; fresh encoded
    /// payloads fit 8MiB; retained-object verification has a separate 8MiB bound.
    /// Roots retain their objects until witnessed retirement. Re-publication of
    /// an existing root with a different descriptor returns Conflict atomically.
    pub fn publish_objects(&self,root:&Key,objects:&[(Digest256,&[u8])],retained:&[Digest256],cancel:Option<&AtomicBool>)->io::Result<Commit>{
        self.publish_objects_bounded(root,objects,retained,MAX_BYTES,cancel)
    }
    /// Same atomic ownership publication, with an explicit cumulative budget
    /// for authenticating existing retained children (1..64MiB). Each retained
    /// payload is verified and released before the next; fresh preparation
    /// remains independently bounded to8MiB. No ownership edge is omitted.
    pub fn publish_objects_bounded(&self,root:&Key,objects:&[(Digest256,&[u8])],retained:&[Digest256],retained_auth_bytes:usize,cancel:Option<&AtomicBool>)->io::Result<Commit>{
        if retained_auth_bytes==0||retained_auth_bytes>MAX_RETAINED_AUTH_BYTES{return Err(io::Error::new(io::ErrorKind::InvalidInput,"invalid retained content authentication budget"));}
        if root.namespace!=ROOT_NAMESPACE||root.name.len()>16384||objects.len()>MAX_OBJECTS||retained.len()>MAX_OBJECTS{return Err(io::Error::new(io::ErrorKind::InvalidInput,"content object publication limits"));}
        let mut payloads=BTreeMap::new();let mut bytes=0usize;
        for (identity,payload) in objects{
            bytes=bytes.saturating_add(payload.len()+32);
            if bytes>MAX_BYTES{return Err(io::Error::new(io::ErrorKind::InvalidInput,"content publication exceeds8MiB"));}
            if cancel.is_some_and(|flag|flag.load(Ordering::Relaxed)){return Err(io::Error::new(io::ErrorKind::Interrupted,"content preparation cancelled"));}
            let encoded=AuthenticatedPayload::borrowed(payload);
            if encoded.identity()!=*identity{return Err(invalid_data("content object identity does not match payload"));}
            payloads.insert(immutable_records::hex(identity.as_bytes()),encoded);
        }
        let mut identities=payloads.keys().cloned().chain(retained.iter().map(|identity|immutable_records::hex(identity.as_bytes()))).collect::<Vec<_>>();identities.sort();identities.dedup();
        if identities.len()>MAX_OBJECTS{return Err(io::Error::new(io::ErrorKind::InvalidInput,"content root exceeds8192 leaves"));}
        let root_payload=AuthenticatedPayload::owned(descriptor(&identities)?);
        let prepared=Prepared {root:root.encode()?,root_identity:immutable_records::hex(root_payload.identity().as_bytes()),root_payload,retained_auth_bytes,identities,payloads};
        let changes=[PublicationChange::Prepared(root,&prepared.root_payload)];
        self.commit_publication(&[],&changes,cancel,1,None,None,Some(&prepared))
    }
    /// One bounded read snapshot authenticates raw object bytes. Missing leaves
    /// return None for a caller-owned legacy/cache-miss recovery path; corruption
    /// returns an error. The named producer root must remain live for later reads.
    pub fn read_objects(&self,identities:&[Digest256],max_record_bytes:usize,max_batch_bytes:usize,cancel:Option<&AtomicBool>)->io::Result<Vec<Option<VerifiedRecord>>>{
        if identities.len()>MAX_OBJECTS||max_record_bytes>MAX_RECORD||max_batch_bytes>128*1024*1024{return Err(io::Error::new(io::ErrorKind::InvalidInput,"content read limits"));}
        self.with_read_snapshot(cancel,|tx|{
            let payloads=tx.open_table(PAYLOADS).map_err(error)?;let mut result=Vec::with_capacity(identities.len());let mut bytes=0usize;
            for identity in identities{
                if cancel.is_some_and(|flag|flag.load(Ordering::Relaxed)){return Err(io::Error::new(io::ErrorKind::Interrupted,"content read cancelled"));}
                let name=immutable_records::hex(identity.as_bytes());let raw=payloads.get(name.as_str()).map_err(error)?;
                let value=if let Some(raw)=raw{
                    let cost=raw.value().len();if cost<32||cost-32>max_record_bytes||cost>max_batch_bytes.saturating_sub(bytes){return Err(io::Error::new(io::ErrorKind::InvalidInput,"content read exceeds byte budget"));}bytes+=cost;
                    Some(immutable_records::verify_payload(raw.value(),Some((&name,cost-32)))?)
                }else{None};result.push(value);
            }
            Ok(result)
        })
    }
}
