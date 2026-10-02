//! Exact durable reverse edges, derived from ordinary recorded witness pages.
//! No resident reverse graph is required on a structural restart. A cache miss
//! retains the full ordinary header/Salsa restoration path.
use super::*;
const INDEX_BYTES:usize=64*1024*1024;
const PAGE_BYTES:usize=4*1024*1024;
#[derive(Serialize,Deserialize)]
struct IndexHead {version:u8,context:String,pages:Vec<String>,rows:usize,primary:usize,edges:usize}
#[derive(Serialize,Deserialize)]
struct EdgeRow {fact:BindingFact,value:FactValue,readers:Vec<u32>}
fn invalid()->io::Error {io::Error::new(io::ErrorKind::InvalidData,"invalid durable context dependency index")}
fn limited()->io::Error {io::Error::new(io::ErrorKind::InvalidInput,"context dependency index exceeds bounded budget")}
fn address(bytes:&[u8])->String {crate::content_hash::text(Sha256::digest(bytes).into())}
fn read_blob(store:&dm_store::Store,namespace:&str,name:&str,limit:usize)->io::Result<Vec<u8>> {
    if name.len()!=64||!name.bytes().all(|byte|byte.is_ascii_hexdigit()){return Err(invalid());}
    let bytes=store.read_many_bounded(&[dm_store::Key::new(namespace,name)],limit,limit+32,None)?
        .values.into_iter().next().flatten().ok_or_else(invalid)?;
    if address(&bytes)!=name{return Err(invalid());}Ok(bytes)
}
impl ProjectProcedureGraph {
    pub(super) fn publish_context_index(&self,head:&ContextHead,rows:&[ContextRow],primary:usize)->io::Result<()> {
        let Some(p)=self.persistence.as_ref() else{return Ok(());};
        let started=std::time::Instant::now();
        let namespace=format!("{}-reverse-v1",p.headers_namespace);
        let blobs=format!("graph-reverse-pages-v1-{DISK_STAGE}");
        // A historical baseline remains authoritative for its own descriptors.
        // Keeping it across body edits is conservative: delta admission restores
        // those exact descriptors/candidate IDs, and ordinary probes reject any
        // changed body/frame before reading or emitting its artifact. New roots
        // are not in that baseline and always enter ordinary readset validation.
        // Thus newly introduced body reads are never licensed by older edges.
        if let Ok(batch)=p.store.read_many_bounded(&[dm_store::Key::new(&namespace,"latest")],1024*1024,1024*1024,None) {
            if let Some(Some(bytes))=batch.values.into_iter().next() {
                if let Ok(previous)=rmp_serde::from_slice::<IndexHead>(&bytes) {
                    if previous.version==1&&previous.primary==primary&&previous.rows<=128000
                        &&previous.primary<=previous.rows&&previous.pages.len()<=256 {
                        if let Ok(bytes)=read_blob(&p.store,&blobs,&previous.context,1024*1024) {
                            if let Ok(previous_head)=rmp_serde::from_slice::<ContextHead>(&bytes) {
                                if previous_head.version==1&&previous_head.count==previous.rows
                                    &&previous_head.proof==head.proof&&previous_head.keys==head.keys {
                                    if std::env::var_os("DM_BUILD_TRACE").is_some(){eprintln!("DM_BUILD_TRACE graph reverse index historical baseline reused: rows={} seconds={:.3}",previous.rows,started.elapsed().as_secs_f64());}
                                    return Ok(());
                                }
                            }
                        }
                    }
                }
            }
        }
        let directory:BTreeMap<_,_>=rows.iter().enumerate().map(|(id,row)|(&row.key,id as u32)).collect();
        // Canonical semantic names/values intern once, never process-local IDs.
        let mut arena:BTreeMap<Vec<u8>,(BindingFact,BTreeMap<Vec<u8>,(FactValue,Vec<u32>)>)>=BTreeMap::new();
        let mut charge=0usize;let mut edges=0usize;
        for group in rows.chunks(1024) {
            let keys:Vec<_>=group.iter().map(|row|row.key.clone()).collect();
            let count=pages::visit_witnesses(p,&keys,|key,descriptor,disk,witnesses| {
                let id=*directory.get(key).ok_or_else(invalid)?;
                let expected=&rows[id as usize];
                if !expected.descriptor.matches(descriptor)||expected.disk!=CompactIdentity::new(disk)
                    ||!witnesses.iter().any(|w|w.fact==BindingFact::SharedPresence)
                    ||!witnesses.windows(2).all(|pair|pair[0].fact<pair[1].fact){return Err(invalid());}
                for witness in witnesses {
                    let fact=serde_json::to_vec(&witness.fact).map_err(io::Error::other)?;
                    if !arena.contains_key(&fact){charge=charge.saturating_add(fact.len()+fact_heap(&witness.fact)+192);arena.insert(fact.clone(),(witness.fact.clone(),BTreeMap::new()));}
                    let values=&mut arena.get_mut(&fact).unwrap().1;
                    let value=serde_json::to_vec(&witness.value).map_err(io::Error::other)?;
                    if !values.contains_key(&value){charge=charge.saturating_add(value.len()+value_heap(&witness.value)+192);values.insert(value.clone(),(witness.value.clone(),Vec::new()));}
                    values.get_mut(&value).unwrap().1.push(id);charge=charge.saturating_add(8);edges+=1;
                    if charge>INDEX_BYTES{return Err(limited());}
                }Ok(())
            })?;
            if count!=group.len(){return Err(invalid());}
        }
        let context=rmp_serde::to_vec(head).map_err(io::Error::other)?;
        let context_id=address(&context);let mut writes=vec![(dm_store::Key::new(&blobs,&context_id),context)];
        let mut page=Vec::<EdgeRow>::new();let mut page_charge=0usize;let mut ids=Vec::new();let mut wire_total=0usize;
        let seal=|page:&mut Vec<EdgeRow>,writes:&mut Vec<(dm_store::Key,Vec<u8>)>,ids:&mut Vec<String>,wire_total:&mut usize|->io::Result<()> {
            if page.is_empty(){return Ok(());}
            let bytes=rmp_serde::to_vec(page).map_err(io::Error::other)?;
            *wire_total=wire_total.saturating_add(bytes.len());
            if bytes.len()>PAGE_BYTES||*wire_total>INDEX_BYTES||ids.len()>=256{return Err(limited());}
            let id=address(&bytes);ids.push(id.clone());writes.push((dm_store::Key::new(&blobs,id),bytes));page.clear();Ok(())
        };
        for (_, (fact,values)) in arena {
            for (_, (value,mut readers)) in values {
                readers.sort_unstable();readers.dedup();
                for readers in readers.chunks(4096) {
                    let row_charge=fact_heap(&fact)+value_heap(&value)+readers.len()*8+256;
                    if !page.is_empty()&&(page.len()>=1024||page_charge.saturating_add(row_charge)>PAGE_BYTES/2){seal(&mut page,&mut writes,&mut ids,&mut wire_total)?;page_charge=0;}
                    page.push(EdgeRow {fact:fact.clone(),value:value.clone(),readers:readers.to_vec()});page_charge+=row_charge;
                }
            }
        }
        seal(&mut page,&mut writes,&mut ids,&mut wire_total)?;
        let index=IndexHead {version:1,context:context_id,pages:ids,rows:rows.len(),primary,edges};
        let bytes=rmp_serde::to_vec(&index).map_err(io::Error::other)?;
        // Last successful generation is only a hint. Both immutable context and
        // every edge page are verified before it can license any certificate.
        writes.push((dm_store::Key::new(namespace,"latest"),bytes));
        p.store.put_many(writes,None)?;
        if std::env::var_os("DM_BUILD_TRACE").is_some(){eprintln!("DM_BUILD_TRACE graph reverse index sealed: rows={} edges={} bytes={} seconds={:.3}",rows.len(),edges,wire_total,started.elapsed().as_secs_f64());}
        Ok(())
    }

    /// Compare every recorded positive/negative edge in the previous durable
    /// generation with the current resolver. Only changed reader closures enter
    /// the ordinary persisted-readset/Salsa path. False means full fallback.
    pub fn admit_context_delta(&mut self,proof:&BindingContextProof,keys:&[ProcKey],mut resolve:impl FnMut(&ProcKey,&BindingFact)->FactValue)->io::Result<bool> {
        match self.admit_context_delta_inner(proof,keys,&mut resolve) {
            Ok(admitted)=>Ok(admitted),
            Err(error)=>{
                if std::env::var_os("DM_BUILD_TRACE").is_some(){eprintln!("DM_BUILD_TRACE graph reverse index fallback: {error}");}
                Ok(false)
            }
        }
    }
    fn admit_context_delta_inner(&mut self,_proof:&BindingContextProof,keys:&[ProcKey],resolve:&mut impl FnMut(&ProcKey,&BindingFact)->FactValue)->io::Result<bool> {
        // Live ordinary inputs must be refreshed normally, not overwritten by a
        // historical proof. The optimized route operates on a thin frontier.
        if !self.records.is_empty()||self.certificates.values().any(|c|!c.context_only){return Ok(false);}
        let Some(p)=self.persistence.as_ref() else{return Ok(false);};
        let started=std::time::Instant::now();let store=p.store.clone();
        let namespace=format!("{}-reverse-v1",p.headers_namespace);
        let blobs=format!("graph-reverse-pages-v1-{DISK_STAGE}");
        let bytes=store.read_many_bounded(&[dm_store::Key::new(namespace,"latest")],1024*1024,1024*1024,None)?.values.into_iter().next().flatten();
        let Some(bytes)=bytes else{return Ok(false);};
        let index:IndexHead=rmp_serde::from_slice(&bytes).map_err(|_|invalid())?;
        if index.version!=1||index.rows>128000||index.primary>index.rows||index.pages.len()>256||index.edges>16_000_000{return Err(invalid());}
        let bytes=read_blob(&store,&blobs,&index.context,1024*1024)?;
        let head:ContextHead=rmp_serde::from_slice(&bytes).map_err(|_|invalid())?;
        if head.version!=1||head.count!=index.rows||head.pages.len()>256{return Err(invalid());}
        let context_pages=format!("graph-context-pages-v1-{DISK_STAGE}");
        let mut rows=Vec::<ContextRow>::new();let mut total=0usize;
        for name in &head.pages {
            let bytes=read_blob(&store,&context_pages,name,PAGE_BYTES)?;total+=bytes.len();if total>32*1024*1024{return Err(limited());}
            let page:Vec<ContextRow>=rmp_serde::from_slice(&bytes).map_err(|_|invalid())?;
            if page.len()>1024||rows.len()+page.len()>index.rows{return Err(invalid());}rows.extend(page);
        }
        if rows.len()!=index.rows{return Err(invalid());}
        let primary_keys:Vec<_>=rows.iter().take(index.primary).map(|row|row.key.clone()).collect();
        if head.keys!=keys_digest(&primary_keys)?{return Err(invalid());}
        drop(primary_keys);
        let mut unique=BTreeSet::new();
        for row in &rows {
            if !unique.insert(&row.key)||row.key.path.len()>16384||!matches!(row.disk,CompactIdentity::Sha256(_))
                ||row.descriptor.body.heap_bytes()>256||row.descriptor.frame.heap_bytes()>256{return Err(invalid());}
        }
        let mut changed=BTreeSet::<u32>::new();let mut covered=vec![false;rows.len()];
        let mut shared:BTreeMap<BindingFact,FactValue>=BTreeMap::new();let mut edges=0usize;let mut wire=0usize;
        let mut private=Vec::<(u32,Arc<BindingFact>,Arc<FactValue>)>::new();let mut private_bytes=0usize;
        for name in &index.pages {
            let bytes=read_blob(&store,&blobs,name,PAGE_BYTES)?;wire+=bytes.len();if wire>INDEX_BYTES{return Err(limited());}
            let page:Vec<EdgeRow>=rmp_serde::from_slice(&bytes).map_err(|_|invalid())?;
            if page.len()>1024{return Err(invalid());}
            let decoded=page.iter().map(|edge|fact_heap(&edge.fact)+value_heap(&edge.value)+edge.readers.capacity()*4+128).sum::<usize>();
            if decoded>16*1024*1024{return Err(limited());}
            for edge in page {
                if edge.readers.is_empty()||edge.readers.len()>4096||!edge.readers.windows(2).all(|pair|pair[0]<pair[1]){return Err(invalid());}
                let is_shared=edge.fact.is_shared();
                let is_presence=edge.fact==BindingFact::SharedPresence;
                if !is_shared{private_bytes=private_bytes.saturating_add(fact_heap(&edge.fact)+value_heap(&edge.value)+128);}
                let fact=Arc::new(edge.fact);let value=Arc::new(edge.value);
                for id in edge.readers {
                    let row=rows.get(id as usize).ok_or_else(invalid)?;edges+=1;
                    if is_presence{covered[id as usize]=true;}
                    if is_shared {
                        let current=shared.entry(fact.as_ref().clone()).or_insert_with(||resolve(&row.key,&fact));
                        if *current!=*value{changed.insert(id);}
                    } else {
                        private_bytes=private_bytes.saturating_add(64);
                        if private_bytes>INDEX_BYTES{return Err(limited());}
                        private.push((id,Arc::clone(&fact),Arc::clone(&value)));
                    }
                }
            }
        }
        if edges!=index.edges||covered.iter().any(|seen|!*seen){return Err(invalid());}
        // The existing resolver retains one invocation frame. Visit private
        // edges in source procedure order, avoiding rebuilding that frame once
        // per fact-major reverse edge.
        private.sort_unstable_by_key(|edge|edge.0);
        for (id,fact,value) in private {if resolve(&rows[id as usize].key,&fact)!=*value{changed.insert(id);}}
        let current:BTreeSet<_>=keys.iter().collect();
        let mut restore:Vec<_>=keys.iter().filter(|key|!unique.contains(*key)).cloned().collect();
        for id in &changed {restore.push(rows[*id as usize].key.clone());}
        // All cache IO/shape checks completed before revoking or licensing rows.
        drop(unique);
        for (ordinal,row) in rows.into_iter().enumerate() {
            // Stable ordinal is the immutable context directory position, never
            // the process-local graph ID (which may have a different layout).
            let valid=!changed.contains(&(ordinal as u32));
            let id=if let Some(c)=self.certificates.get(&row.key){c.id}else{let id=u32::try_from(self.procedure_names.len()).map_err(io::Error::other)?;self.procedure_names.push(row.key.clone());id};
            let active=current.contains(&row.key)||row.key.path.starts_with('@');
            self.certificates.insert(row.key.clone(),ValidatedCertificate {id,descriptor:row.descriptor,disk:row.disk,facts:Vec::new(),valid,active,context_only:true});
            if let Some(p)=&mut self.persistence{if valid{p.headers_seen.insert(row.key);}else{p.headers_seen.remove(&row.key);}}
        }
        self.accepted_context=None;
        self.stats.procedures=self.records.len()+self.certificates.len();
        self.stats.metadata_bytes=self.certificates.iter().map(|(key,c)|certificate_heap(key,c)).sum::<usize>()
            +self.procedure_names.iter().map(|key|key.path.capacity()+96).sum::<usize>();
        self.prepare_keys(&restore)?;
        if std::env::var_os("DM_BUILD_TRACE").is_some(){eprintln!("DM_BUILD_TRACE graph reverse context admission: edges={} changed_readers={} restored_keys={} seconds={:.3}",edges,changed.len(),restore.len(),started.elapsed().as_secs_f64());}
        Ok(true)
    }
}
