//! Durable shared reverse edges and streamed invocation-private readsets.
//! Decoded working sets are bounded independently of total inventory size.
use super::*;
const PAGE_BYTES:usize=4*1024*1024;
const HEAD_BYTES:usize=8*1024*1024;
const ARENA_BYTES:usize=64*1024*1024;
const MAX_PAGES:usize=4096;
#[derive(Clone,Copy,Eq,PartialEq,Ord,PartialOrd,Serialize,Deserialize)]
struct ValueIdentity([u8;32]);
impl ValueIdentity {
    fn of(value:&FactValue)->io::Result<Self> {crate::content_hash::compact(b"dm-binding-value-identity-v1",value).map(Self).ok_or_else(invalid)}
}
type Inventory=BTreeMap<[u8;32],(BindingFact,BTreeMap<ValueIdentity,Vec<u32>>) >;
#[derive(Serialize,Deserialize)]
struct IndexHead {version:u8,context:String,pages:Vec<String>,rows:usize,primary:usize,edges:usize,
    #[serde(default)] witness_roots:Vec<Option<[u8;32]>>,#[serde(default)] private_pages:Vec<String>}
#[derive(Serialize,Deserialize)]
struct EdgeRow {fact:BindingFact,value:ValueIdentity,readers:Vec<u32>}
#[derive(Serialize,Deserialize)]
struct PrivateRow {reader:u32,scopes:[Option<[u8;32]>;5],witnesses:Vec<(BindingFact,ValueIdentity)>}
fn invalid()->io::Error {io::Error::new(io::ErrorKind::InvalidData,"invalid durable context dependency index")}
fn limited(site:&str)->io::Error {io::Error::new(io::ErrorKind::InvalidInput,format!("context dependency index exceeds bounded budget: {site}"))}
fn address(bytes:&[u8])->String {crate::content_hash::text(Sha256::digest(bytes).into())}
fn read_blob(store:&dm_store::Store,namespace:&str,name:&str,limit:usize)->io::Result<Vec<u8>> {
    if name.len()!=64||!name.bytes().all(|byte|byte.is_ascii_hexdigit()){return Err(invalid());}
    let bytes=store.read_many_bounded(&[dm_store::Key::new(namespace,name)],limit,limit+32,None)?.values.into_iter().next().flatten().ok_or_else(invalid)?;
    if address(&bytes)!=name{return Err(invalid());}Ok(bytes)
}
fn latest(p:&Persistence,namespace:&str)->io::Result<IndexHead> {
    let bytes=p.store.read_many_bounded(&[dm_store::Key::new(namespace,"latest")],HEAD_BYTES,HEAD_BYTES,None)?.values.into_iter().next().flatten().ok_or_else(invalid)?;
    let head:IndexHead=rmp_serde::from_slice(&bytes).map_err(|_|invalid())?;
    if !matches!(head.version,1|2|3|4)||head.rows>128000||head.primary>head.rows||head.pages.len()>MAX_PAGES||head.private_pages.len()>MAX_PAGES
        ||head.edges>16_000_000||(head.version>=2&&head.witness_roots.len()!=head.rows){return Err(invalid());}Ok(head)
}
fn context_rows(p:&Persistence,blobs:&str,index:&IndexHead)->io::Result<(ContextHead,Vec<ContextRow>)> {
    let bytes=read_blob(&p.store,blobs,&index.context,1024*1024)?;
    let head:ContextHead=rmp_serde::from_slice(&bytes).map_err(|_|invalid())?;
    if head.version!=1||head.count!=index.rows||head.pages.len()>256{return Err(invalid());}
    let mut rows=Vec::<ContextRow>::new();let mut wire=0usize;
    for name in &head.pages {
        let bytes=read_blob(&p.store,&format!("graph-context-pages-v1-{DISK_STAGE}"),name,PAGE_BYTES)?;wire+=bytes.len();if wire>32*1024*1024{return Err(limited("context directory total wire"));}
        let page:Vec<ContextRow>=rmp_serde::from_slice(&bytes).map_err(|_|invalid())?;
        if page.len()>1024||rows.len()+page.len()>index.rows{return Err(invalid());}rows.extend(page);
    }
    if rows.len()!=index.rows{return Err(invalid());}
    let keys:Vec<_>=rows.iter().take(index.primary).map(|row|row.key.clone()).collect();
    if head.keys!=keys_digest(&keys)?{return Err(invalid());}
    let unique:BTreeSet<_>=rows.iter().map(|row|&row.key).collect();
    if unique.len()!=rows.len()||rows.iter().any(|row|row.key.path.len()>16384||!matches!(row.disk,CompactIdentity::Sha256(_))
        ||row.descriptor.body.heap_bytes()>256||row.descriptor.frame.heap_bytes()>256){return Err(invalid());}
    Ok((head,rows))
}
/// Immutable pages publish in bounded transactions; only the final locator
/// makes the complete generation visible. Failed publication leaves no head.
struct PageSink<T> {store:dm_store::Store,namespace:String,rows:Vec<T>,charge:usize,ids:Vec<String>,wire:usize,pending:Vec<(dm_store::Key,Vec<u8>)>,pending_bytes:usize}
impl<T:Serialize> PageSink<T> {
    fn new(p:&Persistence,namespace:&str)->Self {Self{store:p.store.clone(),namespace:namespace.into(),rows:Vec::new(),charge:0,ids:Vec::new(),wire:0,pending:Vec::new(),pending_bytes:0}}
    fn push(&mut self,row:T,charge:usize)->io::Result<()> {
        if !self.rows.is_empty()&&(self.rows.len()>=1024||self.charge.saturating_add(charge)>PAGE_BYTES/2){self.flush()?;}
        if charge>16*1024*1024{return Err(limited("single page decoded charge"));}self.rows.push(row);self.charge+=charge;Ok(())
    }
    fn flush(&mut self)->io::Result<()> {
        if self.rows.is_empty(){return Ok(());}
        let bytes=rmp_serde::to_vec(&self.rows).map_err(io::Error::other)?;
        if bytes.len()>PAGE_BYTES{return Err(limited(&format!("single page wire={} rows={}",bytes.len(),self.rows.len())));}
        if self.ids.len()>=MAX_PAGES{return Err(limited("page count"));}
        if self.wire.saturating_add(bytes.len())>2*1024*1024*1024usize{return Err(limited("inventory disk wire"));}
        let name=address(&bytes);self.wire+=bytes.len();
        if self.pending_bytes.saturating_add(bytes.len())>8*1024*1024{self.commit_pages()?;}
        self.pending_bytes+=bytes.len();self.pending.push((dm_store::Key::new(&self.namespace,&name),bytes));
        self.ids.push(name);self.rows.clear();self.charge=0;Ok(())
    }
    fn commit_pages(&mut self)->io::Result<()> {
        if !self.pending.is_empty(){self.store.put_many(std::mem::take(&mut self.pending),None)?;self.pending_bytes=0;}Ok(())
    }
    fn finish(&mut self)->io::Result<()> {self.flush()?;self.commit_pages()}
}
fn arena_add(arena:&mut Inventory,charge:&mut usize,fact:BindingFact,value:ValueIdentity,readers:impl IntoIterator<Item=u32>)->io::Result<usize> {
    let name=crate::content_hash::compact(b"dm-binding-fact-identity-v1",&fact).ok_or_else(invalid)?;
    if !arena.contains_key(&name){*charge=charge.saturating_add(fact_heap(&fact)+224);arena.insert(name,(fact,BTreeMap::new()));}
    let values=&mut arena.get_mut(&name).unwrap().1;
    if !values.contains_key(&value){*charge=charge.saturating_add(192);values.insert(value,Vec::new());}
    let target=values.get_mut(&value).unwrap();let mut count=0;
    for id in readers{target.push(id);*charge=charge.saturating_add(8);count+=1;if *charge>ARENA_BYTES{return Err(limited("shared arena decoded"));}}Ok(count)
}
fn drain_arena(arena:&mut Inventory,charge:&mut usize,sink:&mut PageSink<EdgeRow>)->io::Result<()> {
    for (_, (fact,values)) in std::mem::take(arena) {for (value,mut readers) in values {
        readers.sort_unstable();readers.dedup();for readers in readers.chunks(4096){let bytes=fact_heap(&fact)+readers.len()*8+160;
            sink.push(EdgeRow{fact:fact.clone(),value,readers:readers.to_vec()},bytes)?;}
    }}*charge=0;Ok(())
}
fn edges(p:&Persistence,blobs:&str,names:&[String],mut visit:impl FnMut(EdgeRow)->io::Result<()>)->io::Result<()> {
    for name in names {
        let bytes=read_blob(&p.store,blobs,name,PAGE_BYTES)?;
        let page:Vec<EdgeRow>=rmp_serde::from_slice(&bytes).map_err(|_|invalid())?;
        if page.len()>1024||page.iter().map(|row|fact_heap(&row.fact)+32+row.readers.capacity()*4+128).sum::<usize>()>16*1024*1024{return Err(limited("decoded edge page"));}
        for row in page {if row.readers.is_empty()||row.readers.len()>4096||!row.readers.windows(2).all(|p|p[0]<p[1]){return Err(invalid());}visit(row)?;}
    }Ok(())
}
fn private_rows(p:&Persistence,blobs:&str,names:&[String],mut visit:impl FnMut(PrivateRow)->io::Result<()>)->io::Result<()> {
    for name in names {
        let bytes=read_blob(&p.store,blobs,name,PAGE_BYTES)?;
        let page:Vec<PrivateRow>=rmp_serde::from_slice(&bytes).map_err(|_|invalid())?;
        if page.len()>1024{return Err(invalid());}
        let charge:usize=page.iter().map(|row|256+row.witnesses.iter().map(|(f,v)|fact_heap(f)+32+64).sum::<usize>()).sum();
        if charge>16*1024*1024{return Err(limited("single page decoded charge"));}
        for row in page {if row.witnesses.len()>64000||row.witnesses.iter().any(|(f,_)|f.is_shared())
            ||!row.witnesses.windows(2).all(|p|p[0].0<p[1].0){return Err(invalid());}visit(row)?;}
    }Ok(())
}
impl ProjectProcedureGraph {
    pub(super) fn publish_context_index(&self,head:&ContextHead,rows:&[ContextRow],primary:usize)->io::Result<()> {
        let Some(p)=self.persistence.as_ref() else{return Ok(());};let started=std::time::Instant::now();
        let namespace=format!("{}-reverse-v1",p.headers_namespace);let blobs=format!("graph-reverse-pages-v1-{DISK_STAGE}");
        let previous=latest(p,&namespace).ok();
        if let Some(index)=&previous {
            if index.version==4&&index.primary==primary {if let Ok(bytes)=read_blob(&p.store,&blobs,&index.context,1024*1024) {
                if let Ok(saved)=rmp_serde::from_slice::<ContextHead>(&bytes) {if saved.version==1&&saved.count==index.rows&&saved.proof==head.proof&&saved.keys==head.keys {
                    if std::env::var_os("DM_BUILD_TRACE").is_some(){eprintln!("DM_BUILD_TRACE graph reverse index historical baseline reused: rows={} seconds={:.3}",index.rows,started.elapsed().as_secs_f64());}return Ok(());
                }}
            }}
        }
        let current:BTreeMap<_,_>=rows.iter().enumerate().map(|(id,row)|(&row.key,id as u32)).collect();
        let mut roots=vec![None;rows.len()];
        if previous.as_ref().is_some_and(|index|index.version==4) {
            // A baseline uses compact current roots to avoid decoding retained
            // arenas. A fully cold seal gets roots directly from its one
            // authoritative witness-page pass, without reading locators twice.
            for (window,group) in rows.chunks(1024).enumerate() {let keys:Vec<_>=group.iter().map(|row|row.key.clone()).collect();let expected:Vec<_>=group.iter().map(|row|(row.descriptor.expanded(),row.disk.text())).collect();
                let current_roots=pages::witness_roots(p,&keys,&expected)?;roots[window*1024..window*1024+group.len()].copy_from_slice(&current_roots);}
        }
        let mut arena=Inventory::new();let mut charge=0;let mut edge_count=0usize;let mut retained=BTreeSet::new();let mut private=PageSink::<PrivateRow>::new(p,&blobs);let mut shared=PageSink::<EdgeRow>::new(p,&blobs);
        // Carry historical witnesses only when their exact current producer root
        // matches. Private rows stream directly; no all-private decoded arena.
        if let Some(index)=previous.as_ref().filter(|index|index.version==4) {
            if let Ok((_,old))=context_rows(p,&blobs,index) {
                let mapping:Vec<_>=old.iter().enumerate().map(|(id,row)|current.get(&row.key).copied().filter(|new|index.witness_roots[id].is_some()&&index.witness_roots[id]==roots[*new as usize])).collect();
                let mut covered=BTreeSet::new();let mut old_edges=0usize;
                let result=edges(p,&blobs,&index.pages,|edge| {
                    if !edge.fact.is_shared(){return Err(invalid());}old_edges+=edge.readers.len();
                    let mut readers=Vec::new();for id in edge.readers{if let Some(new)=*mapping.get(id as usize).ok_or_else(invalid)?{readers.push(new);retained.insert(new);if edge.fact==BindingFact::SharedPresence{covered.insert(new);}}}
                    if !readers.is_empty(){edge_count+=arena_add(&mut arena,&mut charge,edge.fact,edge.value,readers)?;
                        if charge>=8*1024*1024{drain_arena(&mut arena,&mut charge,&mut shared)?;}}Ok(())
                }).and_then(|_|private_rows(p,&blobs,&index.private_pages,|mut row| {
                    old_edges+=row.witnesses.len();if let Some(new)=*mapping.get(row.reader as usize).ok_or_else(invalid)? {
                        row.reader=new;edge_count+=row.witnesses.len();let bytes=256+row.witnesses.iter().map(|(f,v)|fact_heap(f)+32+64).sum::<usize>();
                        private.push(row,bytes)?;
                    }Ok(())
                }));
                if result.is_err()||old_edges!=index.edges||retained!=covered {
                    // Derived-page failure is a full fresh index rebuild. Any
                    // already published immutable pages remain unreachable.
                    arena.clear();charge=0;edge_count=0;retained.clear();private=PageSink::new(p,&blobs);shared=PageSink::new(p,&blobs);
                }
            }
        }
        for group in rows.chunks(1024) {
            let keys:Vec<_>=group.iter().filter(|row|!retained.contains(current.get(&row.key).unwrap())).map(|row|row.key.clone()).collect();if keys.is_empty(){continue;}
            let count=pages::visit_witnesses(p,&keys,|key,descriptor,disk,witnesses,witness_root| {
                let id=*current.get(key).ok_or_else(invalid)?;let row=&rows[id as usize];
                roots[id as usize]=Some(witness_root);
                if !row.descriptor.matches(descriptor)||row.disk!=CompactIdentity::new(disk)||!witnesses.iter().any(|w|w.fact==BindingFact::SharedPresence)
                    ||!witnesses.windows(2).all(|p|p[0].fact<p[1].fact){return Err(invalid());}
                let mut local=Vec::new();let mut bytes=256;
                for witness in witnesses {if witness.fact.is_shared(){edge_count+=arena_add(&mut arena,&mut charge,witness.fact.clone(),ValueIdentity::of(&witness.value)?,[id])?;
                        if charge>=8*1024*1024{drain_arena(&mut arena,&mut charge,&mut shared)?;}}
                    else{bytes+=fact_heap(&witness.fact)+96;local.push((witness.fact.clone(),ValueIdentity::of(&witness.value)?));edge_count+=1;}}
                if !local.is_empty(){private.push(PrivateRow{reader:id,scopes:self.private_scopes.get(key).copied().unwrap_or([None;5]),witnesses:local},bytes)?;}Ok(())
            })?;if count!=keys.len(){return Err(invalid());}
        }
        private.finish()?;
        drain_arena(&mut arena,&mut charge,&mut shared)?;shared.finish()?;
        let bytes=rmp_serde::to_vec(head).map_err(io::Error::other)?;let context=address(&bytes);
        let index=IndexHead{version:4,context:context.clone(),pages:shared.ids,rows:rows.len(),primary,edges:edge_count,witness_roots:roots,private_pages:private.ids};
        let index_bytes=rmp_serde::to_vec(&index).map_err(io::Error::other)?;if index_bytes.len()>HEAD_BYTES{return Err(limited("index head wire"));}
        p.store.put_many(vec![(dm_store::Key::new(&blobs,context),bytes),(dm_store::Key::new(namespace,"latest"),index_bytes)],None)?;
        if std::env::var_os("DM_BUILD_TRACE").is_some(){eprintln!("DM_BUILD_TRACE graph reverse index sealed: rows={} edges={} retained_readsets={} reread_readsets={} bytes={} seconds={:.3}",rows.len(),edge_count,retained.len(),rows.len()-retained.len(),shared.wire+private.wire,started.elapsed().as_secs_f64());}Ok(())
    }
    pub fn admit_context_delta(&mut self,proof:&BindingContextProof,keys:&[ProcKey],mut resolve:impl FnMut(&ProcKey,&BindingFact)->FactValue)->io::Result<bool> {
        self.admit_context_delta_scoped(proof,keys,|key,fact,_|(Some(resolve(key,fact)),None))
    }
    pub fn admit_context_delta_scoped(&mut self,proof:&BindingContextProof,keys:&[ProcKey],mut resolve:impl FnMut(&ProcKey,&BindingFact,Option<[u8;32]>)->(Option<FactValue>,Option<[u8;32]>))->io::Result<bool> {
        match self.admit_context_delta_inner(proof,keys,&mut resolve){Ok(admitted)=>Ok(admitted),Err(error)=>{if std::env::var_os("DM_BUILD_TRACE").is_some(){eprintln!("DM_BUILD_TRACE graph reverse index fallback: {error}");}Ok(false)}}
    }
    fn admit_context_delta_inner(&mut self,_proof:&BindingContextProof,keys:&[ProcKey],resolve:&mut impl FnMut(&ProcKey,&BindingFact,Option<[u8;32]>)->(Option<FactValue>,Option<[u8;32]>))->io::Result<bool> {
        if !self.records.is_empty()||self.certificates.values().any(|c|!c.context_only){return Ok(false);}
        let Some(p)=self.persistence.as_ref() else{return Ok(false);};let started=std::time::Instant::now();
        let namespace=format!("{}-reverse-v1",p.headers_namespace);let blobs=format!("graph-reverse-pages-v1-{DISK_STAGE}");let index=latest(p,&namespace)?;
        // Previous all-private formats remain optional rebuildable caches. The
        // streamed format is the sole scalable production admission route.
        if index.version!=4{return Ok(false);}let (_,rows)=context_rows(p,&blobs,&index)?;
        let mut changed=BTreeSet::<u32>::new();let mut covered=vec![false;rows.len()];let mut edge_count=0usize;
        let mut shared=BTreeMap::<BindingFact,ValueIdentity>::new();
        edges(p,&blobs,&index.pages,|edge| {
            if !edge.fact.is_shared(){return Err(invalid());}
            for id in edge.readers{let row=rows.get(id as usize).ok_or_else(invalid)?;edge_count+=1;if edge.fact==BindingFact::SharedPresence{covered[id as usize]=true;}
                let current=if let Some(value)=shared.get(&edge.fact){value.clone()}else{let value=ValueIdentity::of(&resolve(&row.key,&edge.fact,None).0.ok_or_else(invalid)?)?;shared.insert(edge.fact.clone(),value);value};
                if current!=edge.value{changed.insert(id);}
            }Ok(())
        })?;
        let mut scopes=BTreeMap::<ProcKey,[Option<[u8;32]>;5]>::new();let mut scope_bytes=0usize;let mut skipped=0usize;
        private_rows(p,&blobs,&index.private_pages,|row| {
            let owner=rows.get(row.reader as usize).ok_or_else(invalid)?;
            let capture=scopes.contains_key(&owner.key)||scope_bytes.saturating_add(owner.key.path.len()+384)<=32*1024*1024;
            if capture&&!scopes.contains_key(&owner.key){scope_bytes+=owner.key.path.len()+384;scopes.insert(owner.key.clone(),[None;5]);}
            for (fact,value) in row.witnesses{edge_count+=1;let kind=private_fact_kind(&fact).ok_or_else(invalid)?;let expected=row.scopes[kind];
                let (current,scope)=resolve(&owner.key,&fact,expected);if let Some(captured)=scopes.get_mut(&owner.key){captured[kind]=scope;}
                if expected.is_some()&&scope==expected&&current.is_none(){skipped+=1;}
                else if ValueIdentity::of(&current.ok_or_else(invalid)?)?!=value{changed.insert(row.reader);}
            }Ok(())
        })?;
        if edge_count!=index.edges||covered.iter().any(|covered|!*covered){return Err(invalid());}
        let old:BTreeSet<_>=rows.iter().map(|row|&row.key).collect();let current:BTreeSet<_>=keys.iter().collect();
        let mut restore:Vec<_>=keys.iter().filter(|key|!old.contains(*key)).cloned().collect();for id in &changed{restore.push(rows[*id as usize].key.clone());}drop(old);
        for (ordinal,row) in rows.into_iter().enumerate(){let valid=!changed.contains(&(ordinal as u32));
            let id=if let Some(c)=self.certificates.get(&row.key){c.id}else{let id=u32::try_from(self.procedure_names.len()).map_err(io::Error::other)?;self.procedure_names.push(row.key.clone());id};
            let active=current.contains(&row.key)||row.key.path.starts_with('@');self.certificates.insert(row.key.clone(),ValidatedCertificate{id,descriptor:row.descriptor,disk:row.disk,facts:Vec::new(),valid,active,context_only:true});
            if let Some(p)=&mut self.persistence{if valid{p.headers_seen.insert(row.key);}else{p.headers_seen.remove(&row.key);}}
        }
        self.private_scopes=scopes;self.private_scope_bytes=scope_bytes;self.accepted_context=None;self.stats.procedures=self.records.len()+self.certificates.len();
        self.stats.metadata_bytes=self.certificates.iter().map(|(key,c)|certificate_heap(key,c)).sum::<usize>()+self.procedure_names.iter().map(|key|key.path.capacity()+96).sum::<usize>();
        self.prepare_keys(&restore)?;
        if std::env::var_os("DM_BUILD_TRACE").is_some(){eprintln!("DM_BUILD_TRACE graph reverse context admission: edges={} scoped_private_skips={} changed_readers={} restored_keys={} seconds={:.3}",edge_count,skipped,changed.len(),restore.len(),started.elapsed().as_secs_f64());}Ok(true)
    }
}
