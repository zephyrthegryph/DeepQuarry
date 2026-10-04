//! Immutable certificate pages with local fact/value arenas. Mutable addressed
//! locators publish alongside their page in the existing graph transaction.
use super::*;
#[path="project_graph_certificate_source.rs"]
mod source;
const PAGE_MAGIC: &[u8; 8] = b"DMCERT01";
const PAGE_RAW_BYTES: usize = 8 * 1024 * 1024;
const PAGE_DECODED_BYTES: usize = 32 * 1024 * 1024;

pub(super) struct PendingCertificate {
    pub header: DiskHeader,
    pub witnesses: Vec<(WitnessRow, WitnessRow)>,
}
pub(super) struct ArtifactReceipt{pub root:dm_store::Digest256,pub descriptor:CompactDescriptor,pub payload:CompactIdentity}
impl ArtifactReceipt{pub fn retained_bytes(&self)->usize{std::mem::size_of::<Self>()+self.descriptor.body.heap_bytes()+self.descriptor.frame.heap_bytes()+self.payload.heap_bytes()}}
pub(super) fn artifact_digest(name:&str)->io::Result<dm_store::Digest256>{match CompactIdentity::new(name){CompactIdentity::Sha256(digest)=>Ok(digest.into()),_=>Err(io::Error::new(io::ErrorKind::InvalidData,"artifact digest is not canonical SHA"))}}
pub(super) fn artifact_key(p:&Persistence,digest:dm_store::Digest256)->dm_store::Key{dm_store::Key::new(&p.certificate_artifacts_namespace,crate::content_hash::text(digest.into_bytes()))}
pub(super) fn artifact_for(p:&Persistence,key:&ProcKey,descriptor:&CompactDescriptor,payload:&CompactIdentity)->Option<dm_store::Digest256>{
 let name=dm_store::Digest256::new(Sha256::digest(serde_json::to_vec(key).ok()?).into());
 let receipt=p.certificate_artifacts.get(&name)?;
 (receipt.descriptor==*descriptor&&receipt.payload==*payload).then_some(receipt.root)
}
mod optional_digest_wire {
    use super::*;
    pub fn serialize<S:serde::Serializer>(value:&Option<[u8;32]>,serializer:S)->Result<S::Ok,S::Error>{value.map(dm_store::Digest256::new).serialize(serializer)}
    pub fn deserialize<'de,D:serde::Deserializer<'de>>(deserializer:D)->Result<Option<[u8;32]>,D::Error>{Option::<dm_store::Digest256>::deserialize(deserializer).map(|value|value.map(dm_store::Digest256::into_bytes))}
}
#[derive(Serialize, Deserialize)]
struct Locator { version: u8, page: String, slot: u32, #[serde(default,with="optional_digest_wire")] witness:Option<[u8;32]>, #[serde(default)] descriptor:Option<CompactDescriptor>, #[serde(default)] payload:Option<CompactIdentity>, #[serde(default)] paged_payload:bool }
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
pub(super) fn publish_pending(p:&mut Persistence,changes:&mut Vec<dm_store::Change>)->io::Result<dm_store::Commit>{
 let mut raw=Vec::new();let mut heads=Vec::new();
 for change in std::mem::take(changes){match &change{
  dm_store::Change::Put(key,bytes) if key.namespace==p.certificate_heads_namespace&&!bytes.is_empty()=>heads.push(change),
  _=>raw.push(change),
 }}
 let result=(||{
 let raw_stage=p.store.begin_producer_stage(None)?;
 let mut paged=BTreeMap::new();
 for change in &raw{if let dm_store::Change::Put(key,bytes)=change{if key.namespace==p.payloads_namespace&&payload_pages::oversized(key,bytes){paged.insert(key.name.clone(),payload_pages::publish(p,&raw_stage,&key.name,bytes)?);}}}

 for change in &raw{if let dm_store::Change::Put(key,bytes)=change{
  if key.namespace==p.payloads_namespace||key.namespace==p.certificate_pages_namespace{
   if key.name!=format!("{:x}",Sha256::digest(bytes)){return Err(io::Error::new(io::ErrorKind::InvalidData,"certificate leaf digest mismatch"));}

  }
 }}
 // Oversized legacy readset/header rows remain protected through their old path.
 let mut owned:Vec<_>=raw.iter().filter(|change|matches!(change,dm_store::Change::Put(key,bytes)if (key.namespace==p.payloads_namespace||key.namespace==p.certificate_pages_namespace)&&bytes.len()+key.namespace.len()+key.name.len()+256<=7*1024*1024)).cloned().collect();
 owned.sort_by_key(|change|match change{dm_store::Change::Put(_,bytes)=>bytes.starts_with(source::MAGIC),_=>false});
 let legacy:Vec<_>=raw.iter().filter(|change|!matches!(change,dm_store::Change::Put(key,bytes)if ((key.namespace==p.payloads_namespace||key.namespace==p.certificate_pages_namespace)&&!payload_pages::oversized(key,bytes))||key.namespace==p.payloads_namespace&&paged.contains_key(&key.name))).cloned().collect();
 let protected:BTreeSet<_>=legacy.iter().filter_map(|change|match change{dm_store::Change::Put(key,_)=>Some(key.clone()),_=>None}).collect();
 if !protected.is_empty()&&std::env::var_os("DM_BUILD_TRACE").is_some(){eprintln!("DM_BUILD_TRACE graph leaf lifecycle protected fallback: rows={}",protected.len());}
 let mut window=Vec::new();let mut charge=0;
 for change in owned{let dm_store::Change::Put(key,bytes)=&change else{unreachable!()};let size=bytes.len()+key.namespace.len()+key.name.len()+256;
  if !window.is_empty()&&(charge+size>7*1024*1024||window.len()==1024){context::require_applied(write_source_window(p,&raw_stage,&window)?,"certificate leaf stage conflicted")?;window.clear();charge=0;}
  charge+=size;window.push(change);
 }
 if !window.is_empty(){context::require_applied(write_source_window(p,&raw_stage,&window)?,"certificate leaf stage conflicted")?;}
 let legacy_keys:BTreeSet<_>=legacy.iter().map(|change|match change{dm_store::Change::Put(key,_)|dm_store::Change::Delete(key)=>key}).collect();
 let legacy_edges=p.pending_dependencies.iter().filter(|(key,_)|legacy_keys.contains(key)).map(|(key,value)|(key.clone(),value.clone())).collect();
 if !legacy.is_empty()&&!matches!(p.store.commit_with_dependencies(&[],&legacy,&legacy_edges,None)?,dm_store::Commit::Applied){return Ok(dm_store::Commit::Conflict);}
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
   records.push(dm_store::QueryResultRecord{key:key.name.clone(),payload:bytes.to_vec(),dependencies:vec![dm_store::Key::new(&p.certificate_pages_namespace,&locator.page),if locator.paged_payload{payload_pages::key(p,&payload.text())}else{dm_store::Key::new(&p.payloads_namespace,payload.text())}]});
  }
  let stage=p.store.begin_producer_stage(None)?;
  let leaves:Vec<_>=records.iter().flat_map(|r|r.dependencies.iter()).map(|key|paged.get(&key.name).filter(|published|published.root.key==*key).map_or_else(||dm_store::ReadWitness{key:key.clone(),value_digest:Some(key.name.clone())},|published|published.root.clone())).collect();
  context::require_applied(stage.retain_named(&leaves,None)?,"certificate child retention conflicted")?;
  let descriptors=results.publish_owned(&records,&stage,None)?;let locators:Vec<_>=descriptors.iter().map(dm_store::QueryResultDescriptor::locator).collect();let mut selectors=Vec::new();let mut edges=BTreeMap::new();let mut artifacts=Vec::new();let mut artifact_puts=Vec::new();let mut artifact_edges=BTreeMap::new();let mut complete=leaves;
  complete.extend(raw.iter().filter_map(|change|match change{dm_store::Change::Put(key,bytes)if key.namespace==p.certificate_pages_namespace&&source::complete(bytes)=>Some(context::raw_witness(key.clone(),bytes)),_=>None}));
  for record in &records{for key in &record.dependencies{if let Some(published)=paged.get(&key.name).filter(|published|published.root.key==*key){complete.extend(published.complete.iter().cloned());}}}
  for((change,descriptor),record)in window.iter().zip(descriptors).zip(&records){let dm_store::Change::Put(key,_)=change else{unreachable!()};let bytes=rmp_serde::to_vec_named(&descriptor).map_err(|e|io::Error::other(e.to_string()))?;
   let root=artifact_key(p,dm_store::Digest256::new(Sha256::digest(&bytes).into()));
   let witness=context::raw_witness(root.clone(),&bytes);
   artifact_puts.push(dm_store::Change::Put(root.clone(),bytes.clone()));artifact_edges.insert(root.clone(),vec![descriptor.locator()]);
   let locator:Locator=rmp_serde::from_slice(&record.payload).map_err(io::Error::other)?;
   complete.push(witness);artifacts.push((artifact_digest(&key.name)?,ArtifactReceipt{root:artifact_digest(&root.name)?,descriptor:locator.descriptor.ok_or_else(||io::Error::other("certificate descriptor missing"))?,payload:locator.payload.ok_or_else(||io::Error::other("certificate payload missing"))?}));edges.insert(key.clone(),vec![root]);selectors.push(dm_store::Change::Put(key.clone(),bytes));
  }
  context::require_applied(stage.write_named_owned(&artifact_puts,&artifact_edges,None)?,"certificate artifact stage conflicted")?;
  if p.certificate_artifacts.len().saturating_add(artifacts.iter().filter(|(key,_)|!p.certificate_artifacts.contains_key(key)).count())>128000{return Err(io::Error::new(io::ErrorKind::InvalidInput,"certificate artifact receipt roster bound"));}
  if !matches!(p.store.commit_with_dependencies(&[],&selectors,&edges,None)?,dm_store::Commit::Applied){return Ok(dm_store::Commit::Conflict);}
  for (key,root) in artifacts {p.certificate_artifacts.insert(key,root);}
  // Only producer-known inline leaves and addressed result closures are eligible.
  let complete:BTreeMap<_,_>=complete.into_iter().filter(|w|!protected.contains(&w.key)).map(|w|(w.key.clone(),w)).collect();let complete:Vec<_>=complete.into_values().collect();
  for group in complete.chunks(512){context::require_applied(p.store.mark_retirable_roots(group,None)?,"certificate leaf eligibility conflicted")?;}
  // QueryResults records are known complete; raw artifact roots require the
  // witness-based path above rather than the packed-only convenience method.

  for group in locators.chunks(512){let observed=p.store.read_many_bounded(group,4096,2*1024*1024,None)?;context::require_applied(p.store.mark_retirable_roots(&observed.witnesses,None)?,"certificate result eligibility conflicted")?;}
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
    let (digest,mut records)=if let Some(encoded)=source::encode(p,&page){(encoded.name,encoded.records)}else{
        let Ok(raw)=rmp_serde::to_vec(&page)else{return;};
        if raw.len()>PAGE_RAW_BYTES{
            if group.len()>1{let middle=group.len()/2;seal_group(p,&group[..middle]);seal_group(p,&group[middle..]);}
            return;
        }
        let mut encoded=PAGE_MAGIC.to_vec();encoded.extend(lz4_flex::compress_prepend_size(&raw));
        let digest=format!("{:x}",Sha256::digest(&encoded));
        (digest.clone(),vec![(dm_store::Key::new(&p.certificate_pages_namespace,&digest),encoded)])
    };
    for (slot, certificate) in group.iter().enumerate() {
        let Ok(key_bytes) = serde_json::to_vec(&certificate.header.key) else { continue; };
        let name = format!("{:x}", Sha256::digest(key_bytes));
        let names:Vec<_>=certificate.witnesses.iter().map(|(fact,value)|(fact.name.as_str(),value.name.as_str())).collect();
        let witness=crate::content_hash::compact(b"dm-recorded-readset-v1",&names);
        let payload_key=dm_store::Key::new(&p.payloads_namespace,&certificate.header.payload);
        let paged_payload=p.pending.get(&payload_key).is_some_and(|bytes|payload_pages::oversized(&payload_key,bytes));
        let locator = Locator { paged_payload,version: 2, page: digest.clone(), slot: slot as u32,witness,descriptor:Some(CompactDescriptor::new(&certificate.header.descriptor)),payload:Some(CompactIdentity::new(&certificate.header.payload)) };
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
        if keys.len()>1024||p.certificate_artifacts.len().saturating_add(names.iter().filter(|key|artifact_digest(&key.name).is_ok_and(|digest|!p.certificate_artifacts.contains_key(&digest))).count())>128000{if std::env::var_os("DM_BUILD_TRACE").is_some(){eprintln!("DM_BUILD_TRACE certificate lazy ownership bounded fallback: keys={} groups={}",keys.len(),p.certificate_reader_pins.len());}return Ok(BTreeSet::new());}
        let reader_stage=p.store.begin_producer_stage(None)?;
        let mut reader_roots=Vec::new();let mut artifact_ordinals=BTreeMap::new();
        for start in (0..names.len()).step_by(256){
            let end=(start+256).min(names.len());
            let mut roots=Vec::new();let mut ordinals=Vec::new();
            for ordinal in start..end{if let Some(bytes)=heads.values[ordinal].as_ref(){if rmp_serde::from_slice::<dm_store::QueryResultDescriptor>(bytes).is_ok(){
                roots.push(artifact_key(p,dm_store::Digest256::new(Sha256::digest(bytes).into())));ordinals.push(ordinal);
            }}}
            let observed=p.store.read_many_bounded(&roots,4096,1024*1024,None)?;
            let mut witnesses=Vec::new();
            for ((ordinal,root),value) in ordinals.into_iter().zip(&roots).zip(observed.values){
                let Some(bytes)=value else{continue};
                if format!("{:x}",Sha256::digest(&bytes))!=root.name||heads.values[ordinal].as_ref()!=Some(&bytes){return Err(io::Error::new(io::ErrorKind::InvalidData,"certificate artifact root mismatch"));}
                witnesses.push(heads.witnesses[ordinal].clone());witnesses.push(context::raw_witness(root.clone(),&bytes));
                artifact_ordinals.insert(ordinal,root.clone());reader_roots.push(root.clone());
            }
            // Check mutable selector observation and immutable snapshot together.
            // A raced selector/result is a cache miss before installing effects.
            if !witnesses.is_empty()&&reader_stage.retain_named(&witnesses,None)?!=dm_store::Commit::Applied{return Ok(BTreeSet::new());}
        }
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
        let mut receipts=Vec::new();
        for (ordinal,(key, bytes)) in keys.iter().zip(values).enumerate() {
            let Some(bytes)=bytes else { continue; };
            let Ok(locator)=rmp_serde::from_slice::<Locator>(&bytes) else { continue; };
            if matches!(locator.version,1|2) && locator.page.len()==64 && locator.slot<1024 {
                if let Some(root)=artifact_ordinals.get(&ordinal){if let (Some(descriptor),Some(payload))=(&locator.descriptor,&locator.payload){
                    receipts.push((artifact_digest(&names[ordinal].name)?,ArtifactReceipt{root:artifact_digest(&root.name)?,descriptor:descriptor.clone(),payload:payload.clone()}));
                }}
                requests.entry(locator.page).or_default().push((key.clone(),locator.slot));
            }
        }
        let reader_pin=if reader_roots.is_empty(){None}else{
            let digests:Vec<_>=reader_roots.iter().map(|root|artifact_digest(&root.name)).collect::<io::Result<_>>()?;
            let bytes=rmp_serde::to_vec(&digests).map_err(io::Error::other)?;
            let group=dm_store::Digest256::new(Sha256::digest(&bytes).into());
            if p.certificate_reader_pins.len()>=256&&!p.certificate_reader_pins.contains_key(&group){if std::env::var_os("DM_BUILD_TRACE").is_some(){eprintln!("DM_BUILD_TRACE certificate reader group budget fallback: distinct_groups={}",p.certificate_reader_pins.len());}return Ok(BTreeSet::new());}
            let key=dm_store::Key::new(format!("{}-reader-groups-v1",p.certificate_heads_namespace),crate::content_hash::text(group.into_bytes()));
            let witness=context::raw_witness(key.clone(),&bytes);
            context::require_applied(reader_stage.write_named_owned(&[dm_store::Change::Put(key.clone(),bytes)],&BTreeMap::from([(key,reader_roots)]),None)?,"certificate reader group conflicted")?;
            let pin=if let Some(pin)=p.certificate_reader_pins.get(&group){pin.clone()}else{p.store.pin_named_root(&witness,None)?};
            context::require_applied(p.store.mark_retirable_root(&witness,None)?,"certificate reader group eligibility conflicted")?;Some((group,pin))
        };
        let p=self.persistence.as_mut().unwrap();
        if let Some((group,pin))=reader_pin{p.certificate_reader_pins.insert(group,pin);}
        for (key,receipt) in receipts{p.certificate_artifacts.insert(key,receipt);}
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
        if format!("{:x}",Sha256::digest(bytes))!=name.name{return;}
        if bytes.starts_with(source::MAGIC){
            match self.install_selected_columns(name,bytes,requests,restored){
                Ok(())=>return,
                Err(error)=>if std::env::var_os("DM_BUILD_TRACE").is_some(){eprintln!("DM_BUILD_TRACE selective certificate restore fallback: {error}");}
            }
        }
        let page=if bytes.starts_with(source::MAGIC){
            let Some(p)=self.persistence.as_ref()else{return;};let Ok(page)=source::full(p,bytes)else{return;};page
        }else{
            if !bytes.starts_with(PAGE_MAGIC)||bytes.len()<12{return;}
            let raw_len=u32::from_le_bytes(bytes[8..12].try_into().unwrap()) as usize;if raw_len>PAGE_RAW_BYTES{return;}
            let Ok(raw)=lz4_flex::decompress_size_prepended(&bytes[8..])else{return;};
            let Ok(page)=rmp_serde::from_slice::<CertificatePage>(&raw)else{return;};page
        };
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
            if let Some(p)=&self.persistence {
                let name=dm_store::Digest256::new(Sha256::digest(serde_json::to_vec(key).expect("procedure key")).into());
                if let Some(receipt)=p.certificate_artifacts.get(&name){
                    if receipt.descriptor!=CompactDescriptor::new(&header.header.descriptor)||receipt.payload!=CompactIdentity::new(&header.header.payload){continue;}
                }
            }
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
    /// The same complete source manifest, demanded only at requested slots.
    /// Page ordinals map to current interner handles; they are never table IDs.
    fn install_selected_columns(&mut self,name:&dm_store::Key,bytes:&[u8],requests:&BTreeMap<String,Vec<(ProcKey,u32)>>,restored:&mut BTreeSet<ProcKey>)->io::Result<()>{
        let invalid=||io::Error::new(io::ErrorKind::InvalidData,"invalid demanded certificate source");
        let requested=requests.get(&name.name).ok_or_else(invalid)?;
        let slots=requested.iter().map(|(_,slot)|*slot).collect();
        let selected=source::selected(self.persistence.as_ref().ok_or_else(invalid)?,bytes,&slots,PAGE_DECODED_BYTES,PAGE_DECODED_BYTES/8)?;
        let mut fact_ids=BTreeMap::new();let mut fact_charges=BTreeMap::new();
        for(ordinal,bytes)in &selected.facts{
            let fact:BindingFact=serde_json::from_slice(bytes).map_err(|_|invalid())?;
            fact_charges.insert(*ordinal,fact_heap(&fact));fact_ids.insert(*ordinal,self.intern_fact(&fact));
        }
        let mut value_refs=BTreeMap::new();
        for(ordinal,bytes)in &selected.values{
            let value:FactValue=serde_json::from_slice(bytes).map_err(|_|invalid())?;value_refs.insert(*ordinal,self.intern_value(&value));
        }
        for(key,slot)in requested{
            let Some(row)=selected.headers.get(slot).filter(|row|row.header.key==*key)else{continue;};
            if row.header.payload.len()!=64||row.witnesses.len()>64000{continue;}
            if let Some(p)=&self.persistence{
                let digest=dm_store::Digest256::new(Sha256::digest(serde_json::to_vec(key).expect("procedure key")).into());
                if let Some(receipt)=p.certificate_artifacts.get(&digest){if receipt.descriptor!=CompactDescriptor::new(&row.header.descriptor)||receipt.payload!=CompactIdentity::new(&row.header.payload){continue;}}
            }
            let charge=row.witnesses.iter().try_fold(0usize,|total,(fact,value)|Some(total.saturating_add(*fact_charges.get(fact)?).saturating_add(value_heap(value_refs.get(value)?)).saturating_add(64)));
            if !charge.is_some_and(|charge|charge<=PAGE_DECODED_BYTES){continue;}
            let dependencies=row.witnesses.iter().map(|(fact,value)|Some(CompactWitness{fact:*fact_ids.get(fact)?,value:Arc::clone(value_refs.get(value)?)})).collect::<Option<Vec<_>>>().ok_or_else(invalid)?;
            if self.install_compact_candidate(key.clone(),row.header.descriptor.clone(),dependencies,None,Some(ProcedureMemoRef{key:row.header.payload.clone()}),true){
                self.persistence.as_mut().unwrap().headers_seen.insert(key.clone());self.stats.metadata_bytes+=key.path.len()+96;restored.insert(key.clone());
            }
        }Ok(())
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
    fn arena_bounded(&mut self,p:&Persistence,name:&str,bounded:bool)->io::Result<Arc<WitnessArena>>{
        if let Some(arena)=self.arenas.get(name){if bounded&&self.bytes>14*1024*1024{return Err(io::Error::new(io::ErrorKind::InvalidInput,"optional range cached arena budget"));}self.hits+=1;return Ok(Arc::clone(arena));}
        let invalid=||io::Error::new(io::ErrorKind::InvalidData,"invalid certificate reverse-index arena");
        let key=dm_store::Key::new(&p.certificate_pages_namespace,name);
        let wire_limit=if bounded{(14*1024*1024usize).saturating_sub(self.bytes).min(PAGE_RAW_BYTES+16)}else{PAGE_RAW_BYTES+16};
        let bytes=p.store.read_many_bounded(&[key],wire_limit,wire_limit.saturating_add(32),None)?.values.into_iter().next().flatten().ok_or_else(invalid)?;
        self.reads+=1;self.wire+=bytes.len();
        if format!("{:x}",Sha256::digest(&bytes))!=name{return Err(invalid());}
        let page=if bytes.starts_with(source::MAGIC){source::full(p,&bytes)?}else{
            if !bytes.starts_with(PAGE_MAGIC)||bytes.len()<12{return Err(invalid());}
            if u32::from_le_bytes(bytes[8..12].try_into().unwrap()) as usize>PAGE_RAW_BYTES{return Err(invalid());}
            let raw_len=u32::from_le_bytes(bytes[8..12].try_into().unwrap()) as usize;
            let limit=14*1024*1024usize;
            if bounded&&self.bytes.saturating_add(bytes.len()).saturating_add(raw_len)>limit{return Err(io::Error::new(io::ErrorKind::InvalidInput,"optional range arena budget"));}
            let raw=lz4_flex::decompress_size_prepended(&bytes[8..]).map_err(|_|invalid())?;
            if bounded&&!msgpack_budget::preflight(&raw,limit.saturating_sub(self.bytes).saturating_sub(bytes.len()).saturating_sub(raw.len()))?{return Err(io::Error::new(io::ErrorKind::InvalidInput,"optional range decoded arena budget"));}
            rmp_serde::from_slice::<CertificatePage>(&raw).map_err(|_|invalid())?
        };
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
    visit_recorded_range_witnesses(session,p,keys,|key,descriptor,payload,witnesses,root,_source|visit(key,descriptor,payload,witnesses,root))
}

/// Visits complete authenticated certificate pages and exposes their exact
/// immutable source witness for transfer into the consuming producer stage.
/// The caller must retain this witness while its current source pin is live.
pub(super) fn visit_recorded_range_witnesses_bounded(
    session:&mut WitnessVisitSession,p:&Persistence,keys:&[ProcKey],
    visit:impl FnMut(&ProcKey,&ProcDescriptor,&str,&[RecordedWitnessIdentity<'_>],[u8;32],&dm_store::ReadWitness)->io::Result<()>
 )->io::Result<usize>{
    // Selective source demand has its own transient budget; do not overlap it
    // with decoded optional arenas retained by an earlier legacy visit.
    session.arenas.clear();session.order.clear();session.bytes=0;
    visit_recorded_range_witnesses_inner(session,p,keys,visit,true)
}

pub(super) fn visit_recorded_range_witnesses(
    session:&mut WitnessVisitSession,p:&Persistence,keys:&[ProcKey],
    visit:impl FnMut(&ProcKey,&ProcDescriptor,&str,&[RecordedWitnessIdentity<'_>],[u8;32],&dm_store::ReadWitness)->io::Result<()>
)->io::Result<usize>{visit_recorded_range_witnesses_inner(session,p,keys,visit,false)}

fn visit_recorded_range_witnesses_inner(
    session:&mut WitnessVisitSession,p:&Persistence,keys:&[ProcKey],
    mut visit:impl FnMut(&ProcKey,&ProcDescriptor,&str,&[RecordedWitnessIdentity<'_>],[u8;32],&dm_store::ReadWitness)->io::Result<()>,bounded:bool
)->io::Result<usize> {
    if bounded&&keys.len()>1024{return Err(io::Error::new(io::ErrorKind::InvalidInput,"optional range source key count"));}
    let invalid=||io::Error::new(io::ErrorKind::InvalidData,"invalid certificate reverse-index source");
    let names:Vec<_>=keys.iter().map(|key|dm_store::Key::new(&p.certificate_heads_namespace,
        format!("{:x}",Sha256::digest(serde_json::to_vec(key).expect("procedure key"))))).collect();
    let (locators,_source_stage)=read_source_locators(p,&names)?;
    let mut requests:BTreeMap<String,Vec<(&ProcKey,u32,Option<[u8;32]>)>>=BTreeMap::new();
    for (key,locator) in keys.iter().zip(locators) {
        let locator=locator.ok_or_else(invalid)?;
        if !matches!(locator.version,1|2)||locator.page.len()!=64||locator.slot>=1024{return Err(invalid());}
        requests.entry(locator.page).or_default().push((key,locator.slot,locator.witness));
    }
    let mut count=0;
    for (name,requested) in requests {
        if bounded{
            count+=visit_selected_page(session,p,&name,&requested,&mut visit)?;
            continue;
        }
        let arena=session.arena_bounded(p,&name,false)?;
        let page=&arena.page;let facts=&arena.facts;let identities=&arena.identities;let fact_names=&arena.fact_names;let value_names=&arena.value_names;
        for (key,slot,recorded_root) in requested {
            let header=page.headers.get(slot as usize).filter(|row|row.header.key==*key).ok_or_else(invalid)?;
            if header.witnesses.len()>64000{return Err(invalid());}
            if bounded&&header.witnesses.len()>2048{return Err(io::Error::new(io::ErrorKind::InvalidInput,"optional range witness count"));}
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
            let source=dm_store::ReadWitness{key:dm_store::Key::new(&p.certificate_pages_namespace,&name),value_digest:Some(name.clone())};
            visit(key,&header.header.descriptor,&header.header.payload,&witnesses,witness_root,&source)?;count+=1;
        }
    }
    Ok(count)
}

/// Producer-authenticated exact recorded readset roots. These roots describe
/// witness names+values, not bytecode payload equality. Old locators return None.
pub(super) fn witness_roots(p:&Persistence,keys:&[ProcKey],expected:&[(ProcDescriptor,String)])->io::Result<Vec<Option<[u8;32]>>> {
    let names:Vec<_>=keys.iter().map(|key|dm_store::Key::new(&p.certificate_heads_namespace,
        format!("{:x}",Sha256::digest(serde_json::to_vec(key).expect("procedure key"))))).collect();
    if expected.len()!=keys.len(){return Err(io::Error::new(io::ErrorKind::InvalidInput,"witness root descriptor count"));}
    let (locators,_source_stage)=read_source_locators(p,&names)?;
    Ok(locators.into_iter().zip(expected).map(|(locator,(descriptor,payload))|locator
        .filter(|row|row.version==2&&row.page.len()==64&&row.slot<1024
            &&row.descriptor.as_ref().is_some_and(|saved|saved.matches(descriptor))
            &&row.payload.as_ref()==Some(&CompactIdentity::new(payload))).and_then(|row|row.witness)).collect())
}

/// Queues a bounded optional range record only after exact source ownership
/// has transferred into the pending generation stage. Failure retains the old
/// pending generation; the caller may omit optional oversized range unions.
pub(super) fn queue_recorded_range(p:&mut Persistence,row:dm_store::Key,bytes:Vec<u8>,sources:&[dm_store::ReadWitness])->io::Result<bool>{
    let children:BTreeSet<_>=sources.iter().map(|source|source.key.clone()).collect();
    let existing:BTreeSet<_>=p.pending_dependencies.values().flatten().cloned().collect();
    if children.len()>1024||existing.union(&children).count()>1024||bytes.len()>512*1024{return Ok(false);}
    let edge_bytes=children.iter().map(|key|key.namespace.capacity()+key.name.capacity()+std::mem::size_of::<dm_store::Key>()+64).sum::<usize>();
    let old=p.pending.get(&row).map_or(0,Vec::len);
    let next=p.pending_bytes.saturating_sub(old).saturating_add(bytes.len()).saturating_add(edge_bytes);
    if next>16*1024*1024{return Ok(false);}
    if p.pending_range_stage.is_none(){p.pending_range_stage=Some(p.store.begin_producer_stage(None)?);}
    let stage=p.pending_range_stage.as_ref().unwrap();
    for window in sources.chunks(512){context::require_applied(stage.retain_named(window,None)?,"range witness retention conflicted")?;}
    p.pending_dependencies.insert(row.clone(),children.into_iter().collect());
    p.pending.insert(row,bytes);p.pending_bytes=next;Ok(true)
}

/// Selects only current requested immutable rows from the existing arena. The
/// codec buffer is unavoidable v1 source shape; unselected dictionaries remain
/// borrowed MessagePack slices and never become decoded Rust/JSON payloads.
fn visit_selected_page(
    session:&mut WitnessVisitSession,p:&Persistence,name:&str,
    requested:&[(&ProcKey,u32,Option<[u8;32]>)],
    visit:&mut impl FnMut(&ProcKey,&ProcDescriptor,&str,&[RecordedWitnessIdentity<'_>],[u8;32],&dm_store::ReadWitness)->io::Result<()>
)->io::Result<usize>{
    let invalid=||io::Error::new(io::ErrorKind::InvalidData,"invalid selected certificate arena");
    let pressure=||io::Error::new(io::ErrorKind::InvalidInput,"optional selected certificate budget");
    let source_key=dm_store::Key::new(&p.certificate_pages_namespace,name);
    let bytes=p.store.read_many_bounded(&[source_key.clone()],PAGE_RAW_BYTES+16,PAGE_RAW_BYTES+48,None)?.values.into_iter().next().flatten().ok_or_else(invalid)?;
    session.reads+=1;session.wire+=bytes.len();
    if bytes.starts_with(source::MAGIC){
        if format!("{:x}",Sha256::digest(&bytes))!=name{return Err(invalid());}
        let slots=requested.iter().map(|(_,slot,_)|*slot).collect();
        let selected=source::selected(p,&bytes,&slots,2*1024*1024,2048)?;
        return visit_selected_columns(source_key,name,requested,selected,visit);
    }
    if bytes.len()<12||!bytes.starts_with(PAGE_MAGIC)||format!("{:x}",Sha256::digest(&bytes))!=name{return Err(invalid());}
    let extent=u32::from_le_bytes(bytes[8..12].try_into().unwrap()) as usize;
    if extent>PAGE_RAW_BYTES{return Err(invalid());}
    if bytes.len().saturating_add(extent)>14*1024*1024{return Err(pressure());}
    let raw=lz4_flex::decompress_size_prepended(&bytes[8..]).map_err(|_|invalid())?;drop(bytes);
    let mut page=msgpack_budget::Array::new(&raw,4)?;
    if page.len()!=4{return Err(invalid());}
    let version=page.next()?.ok_or_else(invalid)?;
    if rmp_serde::from_slice::<u8>(version).map_err(|_|invalid())?!=1{return Err(invalid());}
    let facts=page.next()?.ok_or_else(invalid)?;
    let values=page.next()?.ok_or_else(invalid)?;
    let headers=page.next()?.ok_or_else(invalid)?;page.finish()?;
    let mut wanted:BTreeMap<u32,Vec<(&ProcKey,Option<[u8;32]>)>>=BTreeMap::new();
    for(key,slot,root)in requested{wanted.entry(*slot).or_default().push((*key,*root));}
    let mut rows=BTreeMap::new();let mut fact_ids=BTreeSet::new();let mut value_ids=BTreeSet::new();
    let mut charge=0usize;let mut pairs=0usize;
    let mut header_array=msgpack_budget::Array::new(headers,1024)?;
    for slot in 0..header_array.len(){
        let encoded=header_array.next()?.ok_or_else(invalid)?;
        if !wanted.contains_key(&(slot as u32)){continue;}
        let mut fields=msgpack_budget::Array::new(encoded,2)?;if fields.len()!=2{return Err(invalid());}
        let head=fields.next()?.ok_or_else(invalid)?;let refs=fields.next()?.ok_or_else(invalid)?;fields.finish()?;
        let allocation=head.len().saturating_mul(4).saturating_add(1024);
        if charge.saturating_add(allocation)>2*1024*1024||!msgpack_budget::preflight(head,2*1024*1024)?{return Err(pressure());}
        charge+=allocation;
        let header:DiskHeader=rmp_serde::from_slice(head).map_err(|_|invalid())?;
        let mut refs=msgpack_budget::Array::new(refs,2048)?;
        pairs=pairs.saturating_add(refs.len());if pairs>2048{return Err(pressure());}
        let mut witnesses=Vec::with_capacity(refs.len());
        while let Some(pair)=refs.next()?{
            let mut pair=msgpack_budget::Array::new(pair,2)?;if pair.len()!=2{return Err(invalid());}
            let fact=rmp_serde::from_slice::<u32>(pair.next()?.ok_or_else(invalid)?).map_err(|_|invalid())?;
            let value=rmp_serde::from_slice::<u32>(pair.next()?.ok_or_else(invalid)?).map_err(|_|invalid())?;pair.finish()?;
            fact_ids.insert(fact);value_ids.insert(value);witnesses.push((fact,value));
        }refs.finish()?;
        rows.insert(slot as u32,PackedHeader{header,witnesses});
    }header_array.finish()?;
    if rows.len()!=wanted.len(){return Err(invalid());}
    let mut selected_facts=BTreeMap::new();let mut selected_values=BTreeMap::new();
    let mut row_charge=0usize;
    let mut fact_array=msgpack_budget::Array::new(facts,64000)?;
    for ordinal in 0..fact_array.len(){
        let encoded=fact_array.next()?.ok_or_else(invalid)?;
        if !fact_ids.contains(&(ordinal as u32)){continue;}
        let remaining=(128*1024usize).saturating_sub(row_charge)/4;
        let bytes=msgpack_budget::bytes(encoded,remaining)?;row_charge=row_charge.saturating_add(bytes.len()*4+256);if row_charge>128*1024{return Err(pressure());}
        let fact:BindingFact=serde_json::from_slice(&bytes).map_err(|_|invalid())?;
        let digest=crate::content_hash::text(Sha256::digest(&bytes).into());
        selected_facts.insert(ordinal as u32,(fact,digest));
    }fact_array.finish()?;
    let mut value_array=msgpack_budget::Array::new(values,64000)?;
    for ordinal in 0..value_array.len(){
        let encoded=value_array.next()?.ok_or_else(invalid)?;
        if !value_ids.contains(&(ordinal as u32)){continue;}
        let remaining=(128*1024usize).saturating_sub(row_charge)/4;
        let bytes=msgpack_budget::bytes(encoded,remaining)?;row_charge=row_charge.saturating_add(bytes.len()*4+256);if row_charge>128*1024{return Err(pressure());}
        let value:FactValue=serde_json::from_slice(&bytes).map_err(|_|invalid())?;
        selected_values.insert(ordinal as u32,(binding_value_identity(&value)?,crate::content_hash::text(Sha256::digest(&bytes).into())));
    }value_array.finish()?;
    if selected_facts.len()!=fact_ids.len()||selected_values.len()!=value_ids.len(){return Err(invalid());}
    let source=dm_store::ReadWitness{key:source_key,value_digest:Some(name.to_owned())};
    let mut count=0;
    for(slot,requests)in wanted{
        let row=rows.get(&slot).ok_or_else(invalid)?;
        let names=row.witnesses.iter().map(|(fact,value)|Ok((selected_facts.get(fact).ok_or_else(invalid)?.1.as_str(),selected_values.get(value).ok_or_else(invalid)?.1.as_str()))).collect::<io::Result<Vec<_>>>()?;
        let root=crate::content_hash::compact(b"dm-recorded-readset-v1",&names).ok_or_else(invalid)?;
        let witnesses=row.witnesses.iter().map(|(fact,value)|Ok(RecordedWitnessIdentity{fact:&selected_facts.get(fact).ok_or_else(invalid)?.0,value:selected_values.get(value).ok_or_else(invalid)?.0})).collect::<io::Result<Vec<_>>>()?;
        for(key,expected_root)in requests{
            if row.header.key!=*key||expected_root.is_some_and(|expected|expected!=root){return Err(invalid());}
            visit(key,&row.header.descriptor,&row.header.payload,&witnesses,root,&source)?;count+=1;
        }
    }Ok(count)
}

fn write_source_window(p:&Persistence,stage:&dm_store::ProducerStage,changes:&[dm_store::Change])->io::Result<dm_store::Commit>{
    let mut edges=BTreeMap::new();
    for change in changes{if let dm_store::Change::Put(key,bytes)=change{if key.namespace==p.certificate_pages_namespace{if let Some(children)=source::edges(p,key,bytes)?{edges.insert(key.clone(),children);}}}}
    stage.write_named_owned(changes,&edges,None)
}
fn visit_selected_columns(
    source_key:dm_store::Key,name:&str,requested:&[(&ProcKey,u32,Option<[u8;32]>)],selected:source::Selected,
    visit:&mut impl FnMut(&ProcKey,&ProcDescriptor,&str,&[RecordedWitnessIdentity<'_>],[u8;32],&dm_store::ReadWitness)->io::Result<()>
)->io::Result<usize>{
    let invalid=||io::Error::new(io::ErrorKind::InvalidData,"invalid selected certificate columns");
    let facts=selected.facts.iter().map(|(id,bytes)|Ok((*id,(serde_json::from_slice::<BindingFact>(bytes).map_err(|_|invalid())?,crate::content_hash::text(Sha256::digest(bytes).into()))))).collect::<io::Result<BTreeMap<_,_>>>()?;
    let values=selected.values.iter().map(|(id,bytes)|{let value:FactValue=serde_json::from_slice(bytes).map_err(|_|invalid())?;Ok((*id,(binding_value_identity(&value)?,crate::content_hash::text(Sha256::digest(bytes).into()))))}).collect::<io::Result<BTreeMap<_,_>>>()?;
    let source=dm_store::ReadWitness{key:source_key,value_digest:Some(name.to_owned())};
    for(key,slot,expected_root)in requested{
        let row=selected.headers.get(slot).filter(|row|row.header.key==**key).ok_or_else(invalid)?;
        let names=row.witnesses.iter().map(|(fact,value)|Ok((facts.get(fact).ok_or_else(invalid)?.1.as_str(),values.get(value).ok_or_else(invalid)?.1.as_str()))).collect::<io::Result<Vec<_>>>()?;
        let root=crate::content_hash::compact(b"dm-recorded-readset-v1",&names).ok_or_else(invalid)?;
        if expected_root.is_some_and(|expected|expected!=root){return Err(invalid());}
        let witnesses=row.witnesses.iter().map(|(fact,value)|Ok(RecordedWitnessIdentity{fact:&facts.get(fact).ok_or_else(invalid)?.0,value:values.get(value).ok_or_else(invalid)?.0})).collect::<io::Result<Vec<_>>>()?;
        visit(key,&row.header.descriptor,&row.header.payload,&witnesses,root,&source)?;
    }Ok(requested.len())
}

/// Current wrapped selectors and legacy raw locators share one source loader.
/// The selector observation and immutable artifact are witnessed together before
/// result payload demand; the returned stage owns that exact closure through
/// the caller's arena visit/transfer, even if the mutable selector later changes.
fn read_source_locators(p:&Persistence,names:&[dm_store::Key])->io::Result<(Vec<Option<Locator>>,Option<dm_store::ProducerStage>)>{
    let invalid=||io::Error::new(io::ErrorKind::InvalidData,"invalid certificate source selector");
    if names.len()>1024{return Err(io::Error::new(io::ErrorKind::InvalidInput,"certificate source selector window"));}
    let heads=p.store.read_grouped_bounded(names,128,2048,PAGE_RAW_BYTES,PAGE_RAW_BYTES,None)?;
    let results=query_results(p)?;let mut values=Vec::with_capacity(names.len());let mut descriptors=Vec::new();let mut ordinals=Vec::new();
    for(ordinal,(key,value))in names.iter().zip(&heads.values).enumerate(){
        let Some(bytes)=value else{values.push(None);continue;};
        if let Ok(descriptor)=rmp_serde::from_slice::<dm_store::QueryResultDescriptor>(bytes){
            if descriptor.key()!=key.name{return Err(invalid());}results.validate_descriptor(&descriptor)?;
            descriptors.push(descriptor);ordinals.push(ordinal);values.push(None);
        }else{values.push(rmp_serde::from_slice::<Locator>(bytes).ok());}
    }
    if descriptors.is_empty(){return Ok((values,None));}
    let stage=p.store.begin_producer_stage(None)?;
    for group in ordinals.chunks(128){
        let roots=group.iter().map(|ordinal|{
            let bytes=heads.values[*ordinal].as_ref().expect("observed selector");
            artifact_key(p,dm_store::Digest256::new(Sha256::digest(bytes).into()))
        }).collect::<Vec<_>>();
        let observed=p.store.read_many_bounded(&roots,2048,512*1024,None)?;let mut witnesses=Vec::with_capacity(group.len()*2);
        for((ordinal,root),bytes)in group.iter().zip(&roots).zip(observed.values){
            let bytes=bytes.ok_or_else(invalid)?;
            if heads.values[*ordinal].as_ref()!=Some(&bytes)||format!("{:x}",Sha256::digest(&bytes))!=root.name{return Err(invalid());}
            witnesses.push(heads.witnesses[*ordinal].clone());witnesses.push(context::raw_witness(root.clone(),&bytes));
        }
        context::require_applied(stage.retain_named(&witnesses,None)?,"certificate source selector changed before retention")?;
    }
    for(descriptor_window,ordinal_window)in descriptors.chunks(128).zip(ordinals.chunks(128)){
        let payloads=results.read_many(descriptor_window,128,512*1024,None)?;
        for(ordinal,payload)in ordinal_window.iter().zip(payloads){
            let bytes=payload.ok_or_else(invalid)?;
            values[*ordinal]=Some(rmp_serde::from_slice(&bytes).map_err(|_|invalid())?);
        }
    }
    Ok((values,Some(stage)))
}
