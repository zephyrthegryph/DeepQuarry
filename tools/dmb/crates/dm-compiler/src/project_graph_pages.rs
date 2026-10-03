//! Immutable certificate pages with local fact/value arenas. Mutable addressed
//! locators publish alongside their page in the existing graph transaction.
use super::*;
const PAGE_MAGIC: &[u8; 8] = b"DMCERT01";
const PAGE_RAW_BYTES: usize = 8 * 1024 * 1024;
const PAGE_DECODED_BYTES: usize = 32 * 1024 * 1024;

pub(super) struct PendingCertificate {
    pub header: DiskHeader,
    pub witnesses: Vec<(WitnessRow, WitnessRow)>,
}
mod optional_digest_wire {
    use super::*;
    pub fn serialize<S:serde::Serializer>(value:&Option<[u8;32]>,serializer:S)->Result<S::Ok,S::Error>{value.map(dm_store::Digest256::new).serialize(serializer)}
    pub fn deserialize<'de,D:serde::Deserializer<'de>>(deserializer:D)->Result<Option<[u8;32]>,D::Error>{Option::<dm_store::Digest256>::deserialize(deserializer).map(|value|value.map(dm_store::Digest256::into_bytes))}
}
#[derive(Serialize, Deserialize)]
struct Locator { version: u8, page: String, slot: u32, #[serde(default,with="optional_digest_wire")] witness:Option<[u8;32]>, #[serde(default)] descriptor:Option<CompactDescriptor>, #[serde(default)] payload:Option<CompactIdentity> }
#[derive(Serialize, Deserialize)]
struct PackedHeader { header: DiskHeader, witnesses: Vec<(u32, u32)> }
#[derive(Serialize, Deserialize)]
struct CertificatePage {
    version: u8,
    facts: Vec<Vec<u8>>,
    values: Vec<Vec<u8>>,
    headers: Vec<PackedHeader>,
}

fn query_results(p:&Persistence)->io::Result<dm_store::QueryResults>{dm_store::QueryResults::new(p.store.clone(),format!("{}-immutable-results-v3",p.certificate_heads_namespace))}
/// Each phase uses the same Store authority. Raw named arena/payload roots are
/// conservatively retained, so failed later publication leaves the old selector
/// valid and a retry can reuse already durable children.
pub(super) fn publish_pending(p:&Persistence,changes:&mut Vec<dm_store::Change>)->io::Result<dm_store::Commit>{
 let mut raw=Vec::new();let mut heads=Vec::new();
 for change in std::mem::take(changes){match &change{
  dm_store::Change::Put(key,bytes) if key.namespace==p.certificate_heads_namespace&&!bytes.is_empty()=>heads.push(change),
  _=>raw.push(change),
 }}
 let result=(||{
 if !raw.is_empty()&&!matches!(p.store.commit(&[],&raw,None)?,dm_store::Commit::Applied){return Ok(dm_store::Commit::Conflict);}
 let results=query_results(p)?;
 // Compact selectors are published in <=1MiB windows. They retain exact arena
 // and prepared payload children, not a second witness validity database.
 for window in heads.chunks(128){
  let mut records=Vec::with_capacity(window.len());
  for change in window{let dm_store::Change::Put(key,bytes)=change else{unreachable!()};
   if bytes.len()>1024{return Err(io::Error::new(io::ErrorKind::InvalidData,"certificate locator exceeds1024 bytes"));}
   let locator:Locator=rmp_serde::from_slice(bytes).map_err(|e|io::Error::new(io::ErrorKind::InvalidData,e.to_string()))?;
   if locator.page.len()!=64||locator.slot>=1024{return Err(io::Error::new(io::ErrorKind::InvalidData,"invalid certificate publication locator"));}
   let payload=locator.payload.as_ref().ok_or_else(||io::Error::new(io::ErrorKind::InvalidData,"certificate publication payload missing"))?;
   records.push(dm_store::QueryResultRecord{key:key.name.clone(),payload:bytes.to_vec(),dependencies:vec![dm_store::Key::new(&p.certificate_pages_namespace,&locator.page),dm_store::Key::new(&p.payloads_namespace,payload.text())]});
  }
  let descriptors=results.publish(&records,None)?;let mut selectors=Vec::new();let mut edges=BTreeMap::new();
  for(change,descriptor)in window.iter().zip(descriptors){let dm_store::Change::Put(key,_)=change else{unreachable!()};let bytes=rmp_serde::to_vec_named(&descriptor).map_err(|e|io::Error::other(e.to_string()))?;edges.insert(key.clone(),vec![descriptor.locator()]);selectors.push(dm_store::Change::Put(key.clone(),bytes));}
  if !matches!(p.store.commit_with_dependencies(&[],&selectors,&edges,None)?,dm_store::Commit::Applied){return Ok(dm_store::Commit::Conflict);}
 }
 Ok(dm_store::Commit::Applied)})();
 raw.extend(heads);*changes=raw;result
}

pub(super) fn seal(p: &mut Persistence) {
    let certificates = std::mem::take(&mut p.pending_certificates);
    p.pending_certificate_bytes = 0;
    for group in certificates.chunks(1024) { seal_group(p, group); }
}
fn seal_group(p: &mut Persistence, group: &[PendingCertificate]) {
    if group.is_empty() { return; }
    let mut facts = BTreeMap::new();
    let mut values = BTreeMap::new();
    let mut page = CertificatePage { version: 1, facts: Vec::new(), values: Vec::new(), headers: Vec::new() };
    for certificate in group {
        let mut witnesses = Vec::with_capacity(certificate.witnesses.len());
        for (fact, value) in &certificate.witnesses {
            let fact_id = *facts.entry(fact.name.as_str()).or_insert_with(|| {
                let id = page.facts.len() as u32; page.facts.push(fact.bytes.to_vec()); id
            });
            let value_id = *values.entry(value.name.as_str()).or_insert_with(|| {
                let id = page.values.len() as u32; page.values.push(value.bytes.to_vec()); id
            });
            witnesses.push((fact_id, value_id));
        }
        page.headers.push(PackedHeader { header: certificate.header.clone(), witnesses });
    }
    let Ok(raw) = rmp_serde::to_vec(&page) else { return; };
    if raw.len() > PAGE_RAW_BYTES {
        if group.len()>1 { let middle=group.len()/2; seal_group(p,&group[..middle]); seal_group(p,&group[middle..]); }
        return;
    }
    let mut encoded = PAGE_MAGIC.to_vec();
    encoded.extend(lz4_flex::compress_prepend_size(&raw));
    let digest = format!("{:x}", Sha256::digest(&encoded));
    let mut records = vec![(dm_store::Key::new(&p.certificate_pages_namespace, &digest), encoded)];
    for (slot, certificate) in group.iter().enumerate() {
        let Ok(key_bytes) = serde_json::to_vec(&certificate.header.key) else { continue; };
        let name = format!("{:x}", Sha256::digest(key_bytes));
        let names:Vec<_>=certificate.witnesses.iter().map(|(fact,value)|(fact.name.as_str(),value.name.as_str())).collect();
        let witness=crate::content_hash::compact(b"dm-recorded-readset-v1",&names);
        let locator = Locator { version: 2, page: digest.clone(), slot: slot as u32,witness,descriptor:Some(CompactDescriptor::new(&certificate.header.descriptor)),payload:Some(CompactIdentity::new(&certificate.header.payload)) };
        if let Ok(bytes) = rmp_serde::to_vec(&locator) {
            records.push((dm_store::Key::new(&p.certificate_heads_namespace, name), bytes));
        }
    }
    for (key, bytes) in records {
        let charge = pending_record_bytes(&key,&bytes);
        if let Some((old_key, old)) = p.pending.get_key_value(&key) {
            p.pending_bytes = p.pending_bytes.saturating_sub(pending_record_bytes(old_key,old));
        }
        p.pending_bytes = p.pending_bytes.saturating_add(charge);
        p.pending.insert(key,bytes);
    }
}

impl ProjectProcedureGraph {
    /// Addressed locator read followed by one shared arena read. Corrupt or
    /// absent pages leave the corresponding legacy header eligible for restore.
    pub(super) fn restore_packed_window(&mut self, keys: &[ProcKey]) -> io::Result<BTreeSet<ProcKey>> {
        let Some(p)=self.persistence.as_ref() else { return Ok(BTreeSet::new()); };
        let names: Vec<_> = keys.iter().map(|key| dm_store::Key::new(&p.certificate_heads_namespace,
            format!("{:x}",Sha256::digest(serde_json::to_vec(key).expect("procedure key"))))).collect();
        let heads = p.store.read_grouped_bounded(&names,128,1024, PAGE_RAW_BYTES,PAGE_RAW_BYTES,None)?;
        let mut requests: BTreeMap<String, Vec<(ProcKey,u32)>> = BTreeMap::new();
        let results=query_results(p)?;
        let mut values=heads.values;let mut descriptors=Vec::new();let mut ordinals=Vec::new();
        for (ordinal,(name,bytes)) in names.iter().zip(&values).enumerate(){if let Some(bytes)=bytes{if let Ok(descriptor)=rmp_serde::from_slice::<dm_store::QueryResultDescriptor>(bytes){
            if descriptor.key()!=name.name{return Err(io::Error::new(io::ErrorKind::InvalidData,"certificate query selector mismatch"));}
            descriptors.push(descriptor);ordinals.push(ordinal);
        }}}
        for (descriptor_window,ordinal_window)in descriptors.chunks(1024).zip(ordinals.chunks(1024)){
            let addressed=results.read_many(descriptor_window,1024,1024*1024,None)?;
            for (ordinal,value)in ordinal_window.iter().zip(addressed){values[*ordinal]=value;}
        }
        for (key, bytes) in keys.iter().zip(values) {
            let Some(bytes)=bytes else { continue; };
            let Ok(locator)=rmp_serde::from_slice::<Locator>(&bytes) else { continue; };
            if matches!(locator.version,1|2) && locator.page.len()==64 && locator.slot<1024 {
                requests.entry(locator.page).or_default().push((key.clone(),locator.slot));
            }
        }
        let page_names: Vec<_> = requests.keys().map(|name| dm_store::Key::new(&p.certificate_pages_namespace,name)).collect();
        // Bound decoded pages independently: consume each addressed page before
        // moving to the next rather than retaining an entire project's arenas.
        let mut restored = BTreeSet::new();
        for names in page_names.chunks(8) {
            let store=self.persistence.as_ref().unwrap().store.clone();
            let batch = match store.read_grouped_bounded(names,1,PAGE_RAW_BYTES+16,PAGE_RAW_BYTES+48,32*1024*1024,None) {
                Ok(batch)=>batch,
                Err(error) if error.kind()==io::ErrorKind::InvalidInput => {
                    // Unusually large pages are read individually.
                    for name in names {
                        if let Ok(batch)=store.read_many_bounded(&[name.clone()],PAGE_RAW_BYTES+16,PAGE_RAW_BYTES+48,None) {
                            if let Some(Some(bytes))=batch.values.into_iter().next() {
                                self.install_packed_page(name,&bytes,&requests,&mut restored);
                            }
                        }
                    }
                    continue;
                }
                Err(_)=>continue,
            };
            for (name,bytes) in names.iter().zip(batch.values) {
                if let Some(bytes)=bytes { self.install_packed_page(name,&bytes,&requests,&mut restored); }
            }
        }
        Ok(restored)
    }
    fn install_packed_page(&mut self, name: &dm_store::Key, bytes: &[u8], requests: &BTreeMap<String,Vec<(ProcKey,u32)>>, restored: &mut BTreeSet<ProcKey>) {
        if !bytes.starts_with(PAGE_MAGIC) || bytes.len()<12 || format!("{:x}",Sha256::digest(bytes))!=name.name { return; }
        let raw_len=u32::from_le_bytes(bytes[8..12].try_into().unwrap()) as usize;
        if raw_len>PAGE_RAW_BYTES { return; }
        let Ok(raw)=lz4_flex::decompress_size_prepended(&bytes[8..]) else { return; };
        let Ok(page)=rmp_serde::from_slice::<CertificatePage>(&raw) else { return; };
        if page.version!=1 || page.headers.len()>1024 || page.facts.len()>64_000 || page.values.len()>64_000 { return; }
        let facts: Option<Vec<BindingFact>>=page.facts.iter().map(|bytes|serde_json::from_slice(bytes).ok()).collect();
        let values: Option<Vec<FactValue>>=page.values.iter().map(|bytes|serde_json::from_slice(bytes).ok()).collect();
        let (Some(facts),Some(values))=(facts,values) else { return; };
        let charge=facts.iter().map(fact_heap).sum::<usize>().saturating_add(values.iter().map(value_heap).sum::<usize>())
            .saturating_add(page.headers.iter().map(|header|header.witnesses.len().saturating_mul(16)+header.header.key.path.len()+512).sum::<usize>());
        if charge>PAGE_DECODED_BYTES { return; }
        // One interner lookup per arena entry, rather than one clone and JSON
        // encoding per procedure edge. These handles are bounded by this page;
        // the existing graph collection/epoch mechanism owns their retention.
        let fact_ids: Vec<_> = facts.iter().map(|fact| self.intern_fact(fact)).collect();
        let value_refs: Vec<_> = values.iter().map(|value| self.intern_value(value)).collect();
        for (key,slot) in &requests[&name.name] {
            let Some(header)=page.headers.get(*slot as usize).filter(|header|header.header.key==*key) else { continue; };
            if header.witnesses.len()>64_000 || header.header.payload.len()!=64 { continue; }
            let dependency_charge: Option<usize>=header.witnesses.iter().try_fold(0usize,|total,(fact,value)| {
                Some(total.saturating_add(fact_heap(facts.get(*fact as usize)?)).saturating_add(value_heap(values.get(*value as usize)?)).saturating_add(64))
            });
            if !dependency_charge.is_some_and(|bytes|bytes<=PAGE_DECODED_BYTES) { continue; }
            let dependencies: Option<Vec<CompactWitness>>=header.witnesses.iter().map(|(fact,value)|Some(CompactWitness {
                fact:*fact_ids.get(*fact as usize)?,value:Arc::clone(value_refs.get(*value as usize)?),
            })).collect();
            let Some(dependencies)=dependencies else { continue; };
            if self.install_compact_candidate(key.clone(),header.header.descriptor.clone(),dependencies,None,
                Some(ProcedureMemoRef{key:header.header.payload.clone()}),true) {
                self.persistence.as_mut().unwrap().headers_seen.insert(key.clone());
                self.stats.metadata_bytes+=key.path.len()+96;
                restored.insert(key.clone());
            }
        }
    }
}

/// Exact value identity shared by reverse publication and current resolution.
/// Values are hashed once per verified certificate arena, not once per reader.
pub(super) fn binding_value_identity(value:&FactValue)->io::Result<[u8;32]>{crate::content_hash::compact(b"dm-binding-value-identity-v1",value).ok_or_else(||io::Error::new(io::ErrorKind::InvalidData,"binding value identity serialization"))}
pub(super) struct RecordedWitnessIdentity<'a>{pub fact:&'a BindingFact,pub value:[u8;32]}

const WITNESS_WINDOW_BYTES:usize=16*1024*1024;
struct WitnessArena {page:CertificatePage,facts:Vec<BindingFact>,value_charge:Vec<usize>,identities:Vec<[u8;32]>,fact_names:Vec<String>,value_names:Vec<String>,charge:usize}
/// Scoped verified immutable read window for one reverse-index publication.
/// Payload and JSON value decoding never repeat while a page stays in this cap.
#[derive(Default)]
pub(super) struct WitnessVisitSession {arenas:BTreeMap<String,Arc<WitnessArena>>,order:std::collections::VecDeque<String>,bytes:usize,pub hits:usize,pub reads:usize,pub wire:usize}
impl WitnessVisitSession {
    fn arena(&mut self,p:&Persistence,name:&str)->io::Result<Arc<WitnessArena>>{
        if let Some(arena)=self.arenas.get(name){self.hits+=1;return Ok(Arc::clone(arena));}
        let invalid=||io::Error::new(io::ErrorKind::InvalidData,"invalid certificate reverse-index arena");
        let key=dm_store::Key::new(&p.certificate_pages_namespace,name);
        let bytes=p.store.read_many_bounded(&[key],PAGE_RAW_BYTES+16,PAGE_RAW_BYTES+48,None)?.values.into_iter().next().flatten().ok_or_else(invalid)?;
        self.reads+=1;self.wire+=bytes.len();
        if !bytes.starts_with(PAGE_MAGIC)||bytes.len()<12||format!("{:x}",Sha256::digest(&bytes))!=name{return Err(invalid());}
        if u32::from_le_bytes(bytes[8..12].try_into().unwrap()) as usize>PAGE_RAW_BYTES{return Err(invalid());}
        let raw=lz4_flex::decompress_size_prepended(&bytes[8..]).map_err(|_|invalid())?;
        let page:CertificatePage=rmp_serde::from_slice(&raw).map_err(|_|invalid())?;
        if page.version!=1||page.headers.len()>1024||page.facts.len()>64000||page.values.len()>64000{return Err(invalid());}
        let facts:Vec<BindingFact>=page.facts.iter().map(|bytes|serde_json::from_slice(bytes).map_err(|_|invalid())).collect::<io::Result<_>>()?;
        let values:Vec<FactValue>=page.values.iter().map(|bytes|serde_json::from_slice(bytes).map_err(|_|invalid())).collect::<io::Result<_>>()?;
        let value_charge:Vec<_>=values.iter().map(value_heap).collect();
        if facts.iter().map(fact_heap).sum::<usize>()+value_charge.iter().sum::<usize>()+(page.facts.len()+page.values.len())*96>PAGE_DECODED_BYTES{return Err(invalid());}
        let identities=values.iter().map(binding_value_identity).collect::<io::Result<Vec<_>>>()?;
        let fact_names:Vec<_>=page.facts.iter().map(|bytes|crate::content_hash::text(Sha256::digest(bytes).into())).collect();
        let value_names:Vec<_>=page.values.iter().map(|bytes|crate::content_hash::text(Sha256::digest(bytes).into())).collect();
        drop(values);
        let charge=page.facts.capacity()*std::mem::size_of::<Vec<u8>>()+page.values.capacity()*std::mem::size_of::<Vec<u8>>()+page.facts.iter().chain(&page.values).map(Vec::capacity).sum::<usize>()+page.headers.capacity()*std::mem::size_of::<PackedHeader>()+page.headers.iter().map(|row|row.witnesses.capacity()*8+row.header.key.path.capacity()+row.header.descriptor.body_digest.capacity()+row.header.descriptor.frame_digest.capacity()+row.header.payload.capacity()).sum::<usize>()+facts.capacity()*std::mem::size_of::<BindingFact>()+facts.iter().map(fact_heap).sum::<usize>()+value_charge.capacity()*std::mem::size_of::<usize>()+identities.capacity()*32+(fact_names.capacity()+value_names.capacity())*std::mem::size_of::<String>()+fact_names.iter().chain(&value_names).map(String::capacity).sum::<usize>()+name.len()*2+256;
        let arena=Arc::new(WitnessArena{page,facts,value_charge,identities,fact_names,value_names,charge});
        if charge<=WITNESS_WINDOW_BYTES {
            while self.bytes.saturating_add(charge)>WITNESS_WINDOW_BYTES{let Some(old)=self.order.pop_front()else{break;};if let Some(old)=self.arenas.remove(&old){self.bytes=self.bytes.saturating_sub(old.charge);}}
            self.bytes+=charge;self.order.push_back(name.to_owned());self.arenas.insert(name.to_owned(),Arc::clone(&arena));
        }Ok(arena)
    }
}

/// Read the authoritative recorded witness arenas without installing Salsa
/// inputs. Used only when sealing a durable reverse dependency generation.
pub(super) fn visit_witnesses(
    session:&mut WitnessVisitSession,p:&Persistence,keys:&[ProcKey],mut visit:impl FnMut(&ProcKey,&ProcDescriptor,&str,&[RecordedWitnessIdentity<'_>],[u8;32])->io::Result<()>
)->io::Result<usize> {
    let invalid=||io::Error::new(io::ErrorKind::InvalidData,"invalid certificate reverse-index source");
    let names:Vec<_>=keys.iter().map(|key|dm_store::Key::new(&p.certificate_heads_namespace,
        format!("{:x}",Sha256::digest(serde_json::to_vec(key).expect("procedure key"))))).collect();
    let heads=p.store.read_grouped_bounded(&names,128,1024,PAGE_RAW_BYTES,PAGE_RAW_BYTES,None)?;
    let mut requests:BTreeMap<String,Vec<(&ProcKey,u32,Option<[u8;32]>)>>=BTreeMap::new();
    for (key,bytes) in keys.iter().zip(heads.values) {
        let bytes=bytes.ok_or_else(invalid)?;
        let locator:Locator=rmp_serde::from_slice(&bytes).map_err(|_|invalid())?;
        if !matches!(locator.version,1|2)||locator.page.len()!=64||locator.slot>=1024{return Err(invalid());}
        requests.entry(locator.page).or_default().push((key,locator.slot,locator.witness));
    }
    let mut count=0;
    for (name,requested) in requests {
        let arena=session.arena(p,&name)?;
        let page=&arena.page;let facts=&arena.facts;let identities=&arena.identities;let fact_names=&arena.fact_names;let value_names=&arena.value_names;
        for (key,slot,recorded_root) in requested {
            let header=page.headers.get(slot as usize).filter(|row|row.header.key==*key).ok_or_else(invalid)?;
            if header.witnesses.len()>64000{return Err(invalid());}
            let dependency_charge=header.witnesses.iter().try_fold(0usize,|charge,(fact,value)| {
                Some(charge.saturating_add(fact_heap(facts.get(*fact as usize)?)).saturating_add(*arena.value_charge.get(*value as usize)?).saturating_add(64))
            }).ok_or_else(invalid)?;
            if dependency_charge>PAGE_DECODED_BYTES{return Err(invalid());}
            let witnesses:Vec<_>=header.witnesses.iter().map(|(fact,value)|Ok(RecordedWitnessIdentity {
                fact:facts.get(*fact as usize).ok_or_else(invalid)?,
                value:*identities.get(*value as usize).ok_or_else(invalid)?,
            })).collect::<io::Result<_>>()?;
            let names:Vec<_>=header.witnesses.iter().map(|(fact,value)|Ok((
                fact_names.get(*fact as usize).ok_or_else(invalid)?.as_str(),
                value_names.get(*value as usize).ok_or_else(invalid)?.as_str(),
            ))).collect::<io::Result<_>>()?;
            let witness_root=crate::content_hash::compact(b"dm-recorded-readset-v1",&names).ok_or_else(invalid)?;
            if recorded_root.is_some_and(|root|root!=witness_root){return Err(invalid());}
            visit(key,&header.header.descriptor,&header.header.payload,&witnesses,witness_root)?;count+=1;
        }
    }
    Ok(count)
}

/// Producer-authenticated exact recorded readset roots. These roots describe
/// witness names+values, not bytecode payload equality. Old locators return None.
pub(super) fn witness_roots(p:&Persistence,keys:&[ProcKey],expected:&[(ProcDescriptor,String)])->io::Result<Vec<Option<[u8;32]>>> {
    let names:Vec<_>=keys.iter().map(|key|dm_store::Key::new(&p.certificate_heads_namespace,
        format!("{:x}",Sha256::digest(serde_json::to_vec(key).expect("procedure key"))))).collect();
    let batch=p.store.read_grouped_bounded(&names,128,2048,PAGE_RAW_BYTES,PAGE_RAW_BYTES,None)?;
    if expected.len()!=keys.len(){return Err(io::Error::new(io::ErrorKind::InvalidInput,"witness root descriptor count"));}
    Ok(batch.values.into_iter().zip(expected).map(|(bytes,(descriptor,payload))|bytes.and_then(|bytes|rmp_serde::from_slice::<Locator>(&bytes).ok())
        .filter(|row|row.version==2&&row.page.len()==64&&row.slot<1024
            &&row.descriptor.as_ref().is_some_and(|saved|saved.matches(descriptor))
            &&row.payload.as_ref()==Some(&CompactIdentity::new(payload))).and_then(|row|row.witness)).collect())
}
