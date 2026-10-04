//! Durable shared reverse edges and streamed invocation-private readsets.
//! Decoded working sets are bounded independently of total inventory size.
use super::*;
const PAGE_BYTES:usize=4*1024*1024;
const HEAD_BYTES:usize=8*1024*1024;
const ARENA_BYTES:usize=64*1024*1024;
const MAX_PAGES:usize=4096;
#[derive(Clone,Copy,Eq,PartialEq,Ord,PartialOrd,Serialize,Deserialize)]
#[serde(transparent)]
struct ValueIdentity(dm_store::Digest256);
mod scope_wire {
    use super::*;
    pub fn serialize<S:serde::Serializer>(value:&[Option<[u8;32]>;5],serializer:S)->Result<S::Ok,S::Error>{
        value.map(|digest|digest.map(dm_store::Digest256::new)).serialize(serializer)
    }
    pub fn deserialize<'de,D:serde::Deserializer<'de>>(deserializer:D)->Result<[Option<[u8;32]>;5],D::Error>{
        let values=<[Option<dm_store::Digest256>;5]>::deserialize(deserializer)?;Ok(values.map(|digest|digest.map(dm_store::Digest256::into_bytes)))
    }
}
mod witness_wire {
    use super::*;
    pub fn serialize<S:serde::Serializer>(values:&[Option<[u8;32]>],serializer:S)->Result<S::Ok,S::Error>{
        use serde::ser::SerializeSeq;
        let mut seq=serializer.serialize_seq(Some(values.len()))?;
        for value in values {seq.serialize_element(&value.map(dm_store::Digest256::new))?;}
        seq.end()
    }
    pub fn deserialize<'de,D:serde::Deserializer<'de>>(deserializer:D)->Result<Vec<Option<[u8;32]>>,D::Error>{
        struct Visitor;
        impl<'de> serde::de::Visitor<'de> for Visitor {
            type Value=Vec<Option<[u8;32]>>;
            fn expecting(&self,f:&mut std::fmt::Formatter)->std::fmt::Result{f.write_str("at most 128000 optional digest roots")}
            fn visit_seq<A:serde::de::SeqAccess<'de>>(self,mut seq:A)->Result<Self::Value,A::Error>{
                let hint=seq.size_hint().unwrap_or(0);
                if hint>128000{return Err(serde::de::Error::custom("too many witness roots"));}
                let mut values=Vec::with_capacity(hint);
                while let Some(value)=seq.next_element::<Option<dm_store::Digest256>>()? {
                    if values.len()==128000{return Err(serde::de::Error::custom("too many witness roots"));}
                    values.push(value.map(dm_store::Digest256::into_bytes));
                }
                Ok(values)
            }
        }
        deserializer.deserialize_seq(Visitor)
    }
}
impl ValueIdentity {
    fn of(value:&FactValue)->io::Result<Self> {pages::binding_value_identity(value).map(|bytes|Self(bytes.into()))}
}
type Inventory=BTreeMap<[u8;32],(BindingFact,BTreeMap<ValueIdentity,Vec<u32>>) >;
#[derive(Clone,Serialize,Deserialize)]
struct PrivatePage {name:String,readers:Vec<u32>,edges:usize}
#[derive(Serialize,Deserialize)]
struct IndexHead {version:u8,context:String,pages:Vec<String>,rows:usize,primary:usize,edges:usize,
    #[serde(skip)] reader_pin:Option<dm_store::RootPin>,
    #[serde(default,with="witness_wire")] witness_roots:Vec<Option<[u8;32]>>,#[serde(default)] private_pages:Vec<String>,#[serde(default)] private_shapes:Vec<PrivatePage>}
#[derive(Serialize,Deserialize)]
struct EdgeRow {fact:BindingFact,value:ValueIdentity,readers:Vec<u32>}
#[derive(Serialize,Deserialize)]
struct PrivateRow {reader:u32,#[serde(with="scope_wire")] scopes:[Option<[u8;32]>;5],witnesses:Vec<(BindingFact,ValueIdentity)>,#[serde(default,with="witness_wire")] fact_scopes:Vec<Option<[u8;32]>>}
fn invalid()->io::Error {io::Error::new(io::ErrorKind::InvalidData,"invalid durable context dependency index")}
fn invalid_site(site:impl std::fmt::Display)->io::Error {io::Error::new(io::ErrorKind::InvalidData,format!("invalid durable context dependency index: {site}"))}
fn limited(site:&str)->io::Error {io::Error::new(io::ErrorKind::InvalidInput,format!("context dependency index exceeds bounded budget: {site}"))}
fn address(bytes:&[u8])->String {crate::content_hash::text(Sha256::digest(bytes).into())}
fn read_blob(store:&dm_store::Store,namespace:&str,name:&str,limit:usize)->io::Result<Vec<u8>> {
    if name.len()!=64||!name.bytes().all(|byte|byte.is_ascii_hexdigit()){return Err(invalid());}
    let bytes=store.read_many_bounded(&[dm_store::Key::new(namespace,name)],limit,limit+32,None)?.values.into_iter().next().flatten().ok_or_else(invalid)?;
    if address(&bytes)!=name{return Err(invalid());}Ok(bytes)
}
fn named_index(p:&Persistence,namespace:&str,name:&str)->io::Result<IndexHead> {
    let bytes=p.store.read_many_bounded(&[dm_store::Key::new(namespace,name)],HEAD_BYTES,HEAD_BYTES,None)?.values.into_iter().next().flatten().ok_or_else(invalid)?;
    decode_index(&bytes)
}
fn decode_index(bytes:&[u8])->io::Result<IndexHead> {
    let head:IndexHead=rmp_serde::from_slice(&bytes).map_err(|_|invalid())?;
    if !matches!(head.version,1|2|3|4|5|6|7)||head.rows>128000||head.primary>head.rows||head.pages.len()>MAX_PAGES||head.private_pages.len()>MAX_PAGES
        ||head.edges>16_000_000||(head.version>=2&&head.witness_roots.len()!=head.rows){return Err(invalid());}
    if matches!(head.version,5|6|7)&&(head.private_shapes.len()!=head.private_pages.len()||head.private_shapes.iter().zip(&head.private_pages).any(|(shape,name)|
        shape.name!=*name||shape.edges>head.edges||shape.readers.is_empty()||shape.readers.len()>1024
        ||shape.readers.iter().any(|id|*id as usize>=head.rows)||!shape.readers.windows(2).all(|p|p[0]<p[1]))){return Err(invalid());}Ok(head)
}
fn latest(p:&Persistence,namespace:&str)->io::Result<IndexHead>{
    let publisher=p.context_publisher.lock().map_err(|_|io::Error::other("graph context publisher poisoned"))?;
    if let Some(pin)=publisher.pin_current(None)? {
        if pin.root().namespace!=namespace||!pin.root().name.starts_with("index-"){return Err(invalid_site("current index root namespace"));}
        let bytes=p.store.read_many_bounded(std::slice::from_ref(pin.root()),HEAD_BYTES,HEAD_BYTES,None)?.values.pop().flatten().ok_or_else(invalid)?;
        if pin.root().name!=format!("index-{}",address(&bytes)){return Err(invalid_site("current index content identity"));}
        // The pin guards all child demand performed while decoding this head.
        // Historical nodes remain protected until their complete DAG migration.
        let mut index=decode_index(&bytes)?;
        *p.admitted_index_pin.lock().map_err(|_|io::Error::other("graph index reader pin poisoned"))?=Some(pin.clone());
        index.reader_pin=Some(pin);return Ok(index);
    }
    named_index(p,namespace,"latest")
}
fn optional_record<T>(result:io::Result<T>)->io::Result<Option<T>> {
    match result {
        Ok(value)=>Ok(Some(value)),
        Err(error) if matches!(error.kind(),io::ErrorKind::NotFound|io::ErrorKind::InvalidData|io::ErrorKind::InvalidInput)=>Ok(None),
        Err(error)=>Err(error),
    }
}
fn context_index_name(proof:&BindingContextProof,keys:&str,primary:usize)->io::Result<String> {
    let bytes=rmp_serde::to_vec(&("graph-context-index-query-v1",proof,keys,primary)).map_err(io::Error::other)?;
    Ok(format!("context-{}",address(&bytes)))
}
fn matching_index(p:&Persistence,namespace:&str,blobs:&str,proof:&BindingContextProof,keys:&str,primary:usize)->io::Result<Option<IndexHead>> {
    let name=context_index_name(proof,keys,primary)?;
    // Latest is only a compatibility hint. Another worktree's publication must
    // not displace this exact query's authenticated historical index root.
    for name in [name.as_str(),"latest"] {
        let Some(index)=optional_record(if name=="latest"{latest(p,namespace)}else{named_index(p,namespace,name)})? else{continue;};
        if !matches!(index.version,4|5|6|7)||index.primary!=primary {continue;}
        let Some(bytes)=optional_record(read_blob(&p.store,blobs,&index.context,1024*1024))? else{continue;};
        let Ok(saved)=rmp_serde::from_slice::<ContextHead>(&bytes)else{continue;};
        if saved.version==1&&saved.count==index.rows&&saved.pages.len()<=256&&saved.proof==*proof&&saved.keys==keys{
            if std::env::var_os("DM_BUILD_TRACE").is_some(){eprintln!("DM_BUILD_TRACE graph reverse context selected: addressed={} rows={}",name!="latest",index.rows);}
            return Ok(Some(index));
        }
    }
    Ok(None)
}
/// Exact addressed and compatibility heads use the same transactional ownership
/// publication. Fanout bounds preserve the Store's shared edge limit; context
/// and readset pages remain reachable even when another worktree replaces latest.
fn publish_index_heads(p:&Persistence,namespace:&str,blobs:&str,head:&ContextHead,index:&IndexHead,context_bytes:Vec<u8>,index_bytes:Vec<u8>,hint:bool)->io::Result<()> {
    let root_stage=p.store.begin_producer_stage(None)?;
    let context_stage=p.store.begin_producer_stage(None)?;
    let context_key=dm_store::Key::new(blobs,&index.context);
    let context_leaves=context_page_witnesses(head);
    require_applied(context_stage.retain_named(&context_leaves,None)?,"reverse context page retention conflicted")?;
    let context_witness=raw_witness(context_key.clone(),&context_bytes);
    let dependencies=BTreeMap::from([(context_key.clone(),context_leaves.iter().map(|w|w.key.clone()).collect())]);
    require_applied(context_stage.write_named_owned(&[dm_store::Change::Put(context_key.clone(),context_bytes)],&dependencies,None)?,"reverse context stage conflicted")?;
    let children:Vec<_>=std::iter::once(context_key).chain(index.pages.iter().chain(&index.private_pages).map(|name|dm_store::Key::new(blobs,name))).collect();
    let mut roots=Vec::new();let mut stages=Vec::new();let mut complete=context_leaves;complete.push(context_witness.clone());
    for group in children.chunks(512) {
        let stage=p.store.begin_producer_stage(None)?;
        let observed:Vec<_>=group.iter().map(|key|if key==&context_witness.key{context_witness.clone()}else{dm_store::ReadWitness{key:key.clone(),value_digest:Some(key.name.clone())}}).collect();
        require_applied(stage.retain_named(&observed,None)?,"reverse page retention conflicted")?;
        let bytes=rmp_serde::to_vec(group).map_err(io::Error::other)?;
        let key=dm_store::Key::new(namespace,format!("fanout-{}",address(&bytes)));
        let witness=raw_witness(key.clone(),&bytes);
        require_applied(stage.write_named_owned(&[dm_store::Change::Put(key.clone(),bytes)],&BTreeMap::from([(key.clone(),group.to_vec())]),None)?,"reverse fanout stage conflicted")?;
        require_applied(root_stage.retain_named(std::slice::from_ref(&witness),None)?,"reverse fanout handoff conflicted")?;
        complete.extend(observed);complete.push(witness);roots.push(key);stages.push(stage);
    }
    let key=dm_store::Key::new(namespace,format!("index-{}",address(&index_bytes)));
    let witness=raw_witness(key.clone(),&index_bytes);
    require_applied(root_stage.write_named_owned(&[dm_store::Change::Put(key.clone(),index_bytes)],&BTreeMap::from([(key,roots)]),None)?,"reverse index stage conflicted")?;
    if hint {
        p.context_publisher.lock().map_err(|_|io::Error::other("graph context publisher poisoned"))?.publish(&witness,None)?;
        complete.push(witness);
        let complete:BTreeMap<_,_>=complete.into_iter().map(|w|(w.key.clone(),w)).collect();
        let complete:Vec<_>=complete.into_values().collect();
        for group in complete.chunks(512){require_applied(p.store.mark_retirable_roots(group,None)?,"reverse eligibility conflicted")?;}
    }else{
        // Legacy promotion remains a protected historical selector, not an
        // eligible root without a current scoped owner.
        let bytes=rmp_serde::to_vec(index).map_err(io::Error::other)?;
        let key=dm_store::Key::new(namespace,context_index_name(&head.proof,&head.keys,index.primary)?);
        require_applied(p.store.commit_with_dependencies(&[],&[dm_store::Change::Put(key.clone(),bytes)],&BTreeMap::from([(key,vec![witness.key.clone()])]),None)?,"legacy reverse promotion conflicted")?;
    }
    Ok(())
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
struct PageSink<T> {stage:dm_store::ProducerStage,namespace:String,rows:Vec<T>,charge:usize,ids:Vec<String>,wire:usize,pending:Vec<(dm_store::Key,Vec<u8>)>,pending_bytes:usize,shapes:Vec<PrivatePage>,summarize:fn(&[T])->Option<(Vec<u32>,usize)>}
impl<T:Serialize> PageSink<T> {
    fn new(p:&Persistence,namespace:&str,summarize:fn(&[T])->Option<(Vec<u32>,usize)>)->io::Result<Self> {Ok(Self{stage:p.store.begin_producer_stage(None)?,namespace:namespace.into(),rows:Vec::new(),charge:0,ids:Vec::new(),wire:0,pending:Vec::new(),pending_bytes:0,shapes:Vec::new(),summarize})}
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
        if let Some((readers,edges))=(self.summarize)(&self.rows){self.shapes.push(PrivatePage{name:name.clone(),readers,edges});}
        self.ids.push(name);self.rows.clear();self.charge=0;Ok(())
    }
    fn commit_pages(&mut self)->io::Result<()> {
        if !self.pending.is_empty(){stage_raw_writes(&self.stage,std::mem::take(&mut self.pending))?;self.pending_bytes=0;}Ok(())
    }
    fn finish(&mut self)->io::Result<()> {self.flush()?;self.commit_pages()}
}
fn private_shape(rows:&[PrivateRow])->Option<(Vec<u32>,usize)> {
    let mut readers:Vec<_>=rows.iter().map(|row|row.reader).collect();readers.sort_unstable();readers.dedup();
    Some((readers,rows.iter().map(|row|row.witnesses.len()).sum()))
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
#[derive(Default)]
struct PageReadStats {wire:usize,pages:usize,rows:usize,read_seconds:f64,decode_seconds:f64}
fn edges(p:&Persistence,blobs:&str,names:&[String],stats:&mut PageReadStats,mut visit:impl FnMut(EdgeRow)->io::Result<()>)->io::Result<()> {
    for name in names {
        let started=std::time::Instant::now();let bytes=read_blob(&p.store,blobs,name,PAGE_BYTES)?;
        stats.read_seconds+=started.elapsed().as_secs_f64();stats.wire+=bytes.len();stats.pages+=1;
        let started=std::time::Instant::now();let page:Vec<EdgeRow>=rmp_serde::from_slice(&bytes).map_err(|_|invalid())?;
        if page.len()>1024||page.iter().map(|row|fact_heap(&row.fact)+32+row.readers.capacity()*4+128).sum::<usize>()>16*1024*1024{return Err(limited("decoded edge page"));}
        stats.decode_seconds+=started.elapsed().as_secs_f64();stats.rows+=page.len();
        for row in page {if row.readers.is_empty()||row.readers.len()>4096||!row.readers.windows(2).all(|p|p[0]<p[1]){return Err(invalid());}visit(row)?;}
    }Ok(())
}
fn private_rows(p:&Persistence,blobs:&str,names:&[String],stats:&mut PageReadStats,mut visit:impl FnMut(PrivateRow)->io::Result<()>)->io::Result<()> {
    for name in names {
        let started=std::time::Instant::now();let bytes=read_blob(&p.store,blobs,name,PAGE_BYTES)?;
        stats.read_seconds+=started.elapsed().as_secs_f64();stats.wire+=bytes.len();stats.pages+=1;
        let started=std::time::Instant::now();let page:Vec<PrivateRow>=rmp_serde::from_slice(&bytes).map_err(|_|invalid())?;
        if page.len()>1024{return Err(invalid());}
        let charge:usize=page.iter().map(|row|256+row.witnesses.iter().map(|(f,v)|fact_heap(f)+32+64+40).sum::<usize>()).sum();
        if charge>16*1024*1024{return Err(limited("single page decoded charge"));}
        stats.decode_seconds+=started.elapsed().as_secs_f64();stats.rows+=page.len();
        for row in page {if (!row.fact_scopes.is_empty()&&row.fact_scopes.len()!=row.witnesses.len())||row.witnesses.len()>64000||row.witnesses.iter().any(|(f,_)|f.is_shared())
            ||!row.witnesses.windows(2).all(|p|p[0].0<p[1].0){return Err(invalid());}visit(row)?;}
    }Ok(())
}
impl ProjectProcedureGraph {
    pub(super) fn reusable_context_index(&self,proof:&BindingContextProof,keys:&str,primary:usize)->bool {
        let Some(p)=self.persistence.as_ref()else{return false;};
        let namespace=format!("{}-reverse-v1",p.headers_namespace);
        let blobs=format!("graph-reverse-pages-v1-{DISK_STAGE}");
        matching_index(p,&namespace,&blobs,proof,keys,primary).ok().flatten().is_some()
    }
    pub(super) fn publish_context_index(&self,head:&ContextHead,rows:&[ContextRow],primary:usize)->io::Result<()> {
        let Some(p)=self.persistence.as_ref() else{return Ok(());};let started=std::time::Instant::now();
        let namespace=format!("{}-reverse-v1",p.headers_namespace);let blobs=format!("graph-reverse-pages-v1-{DISK_STAGE}");
        let previous=matching_index(p,&namespace,&blobs,&head.proof,&head.keys,primary)?.or_else(||latest(p,&namespace).ok());
        if let Some(index)=&previous {
            if matches!(index.version,4|5|6|7)&&index.primary==primary {if let Ok(bytes)=read_blob(&p.store,&blobs,&index.context,1024*1024) {
                if let Ok(saved)=rmp_serde::from_slice::<ContextHead>(&bytes) {if saved.version==1&&saved.count==index.rows&&saved.proof==head.proof&&saved.keys==head.keys {
                    // Promote compatible legacy latest to an addressed root,
                    // retaining its existing row-ID domain and dependency pages.
                    let name=context_index_name(&head.proof,&head.keys,primary)?;
                    if !named_index(p,&namespace,&name).is_ok_and(|addressed|addressed.context==index.context&&addressed.rows==index.rows&&addressed.primary==index.primary){
                        let index_bytes=rmp_serde::to_vec(index).map_err(io::Error::other)?;
                        publish_index_heads(p,&namespace,&blobs,&saved,index,bytes,index_bytes,false)?;
                    }
                    if std::env::var_os("DM_BUILD_TRACE").is_some(){eprintln!("DM_BUILD_TRACE graph reverse index historical baseline reused: rows={} seconds={:.3}",index.rows,started.elapsed().as_secs_f64());}return Ok(());
                }}
            }}
        }
        let current:BTreeMap<_,_>=rows.iter().enumerate().map(|(id,row)|(&row.key,id as u32)).collect();
        let previous_rows=previous.as_ref().filter(|index|matches!(index.version,4|5|6|7))
            .and_then(|index|context_rows(p,&blobs,index).ok().map(|(_,rows)|rows));
        let mut roots=vec![None;rows.len()];let mut root_seconds=0.0f64;let mut historical_candidate_roots=0usize;
        if previous.as_ref().is_some_and(|index|matches!(index.version,4|5|6|7)) {
            // A baseline uses compact current roots to avoid decoding retained
            // arenas. A fully cold seal gets roots directly from its one
            // authoritative witness-page pass, without reading locators twice.
            let roots_started=std::time::Instant::now();
            for (window,group) in rows.chunks(1024).enumerate() {let keys:Vec<_>=group.iter().map(|row|row.key.clone()).collect();let expected:Vec<_>=group.iter().map(|row|(row.descriptor.expanded(),row.disk.text())).collect();
                let current_roots=pages::witness_roots(p,&keys,&expected)?;roots[window*1024..window*1024+group.len()].copy_from_slice(&current_roots);}
            // Named certificate locators can advance to another candidate in
            // this or another worktree. A previous immutable index authenticates
            // its exact descriptor/payload and recorded readset independently of
            // that mutable locator. Reuse only the same selected candidate; a
            // changed/new candidate still requires ordinary witness restoration.
            if let (Some(index),Some(old))=(&previous,&previous_rows) {
                for (id,row) in old.iter().enumerate() {
                    if let Some(&new)=current.get(&row.key) {
                        let selected=&rows[new as usize];
                        if roots[new as usize].is_none()&&selected.descriptor.body==row.descriptor.body
                            &&selected.descriptor.frame==row.descriptor.frame&&selected.disk==row.disk {
                            roots[new as usize]=index.witness_roots[id];
                            if roots[new as usize].is_some(){historical_candidate_roots+=1;}
                        }
                    }
                }
            }
            root_seconds=roots_started.elapsed().as_secs_f64();
        }
        let mut arena=Inventory::new();let mut charge=0;let mut edge_count=0usize;let mut retained=BTreeSet::new();let mut reused_private_pages=0usize;let mut reread_private_pages=0usize;let mut private=PageSink::<PrivateRow>::new(p,&blobs,private_shape)?;let mut shared=PageSink::<EdgeRow>::new(p,&blobs,|_|None)?;
        let mut shared_read=PageReadStats::default();let mut private_read=PageReadStats::default();
        let mut witness_seconds=0.0f64;
        // Carry historical witnesses only when their exact current producer root
        // matches. Private rows stream directly; no all-private decoded arena.
        if let Some(index)=previous.as_ref().filter(|index|matches!(index.version,4|5|6|7)) {
            if let Some(old)=&previous_rows {
                let mapping:Vec<_>=old.iter().enumerate().map(|(id,row)|current.get(&row.key).copied().filter(|new|index.witness_roots[id].is_some()&&index.witness_roots[id]==roots[*new as usize])).collect();
                let mut covered=BTreeSet::new();let mut old_edges=0usize;
                let result=edges(p,&blobs,&index.pages,&mut shared_read,|edge| {
                    if !edge.fact.is_shared(){return Err(invalid());}old_edges+=edge.readers.len();
                    let mut readers=Vec::new();for id in edge.readers{if let Some(new)=*mapping.get(id as usize).ok_or_else(invalid)?{readers.push(new);retained.insert(new);if edge.fact==BindingFact::SharedPresence{covered.insert(new);}}}
                    if !readers.is_empty(){edge_count+=arena_add(&mut arena,&mut charge,edge.fact,edge.value,readers)?;
                        if charge>=8*1024*1024{drain_arena(&mut arena,&mut charge,&mut shared)?;}}Ok(())
                }).and_then(|_| {
                    // Immutable pages with unchanged reader ordinals and exact
                    // witness roots compose directly. No decode/hash/rewrite.
                    let mut read=Vec::new();
                    for (slot,name) in index.private_pages.iter().enumerate() {
                        let shape=index.private_shapes.get(slot).filter(|shape|shape.name==*name);
                        if let Some(shape)=shape.filter(|shape|shape.readers.iter().all(|id|mapping.get(*id as usize).is_some_and(|mapped|*mapped==Some(*id)))) {
                            if private.ids.len()>=MAX_PAGES{return Err(limited("reused private page count"));}
                            old_edges+=shape.edges;edge_count+=shape.edges;reused_private_pages+=1;private.ids.push(name.clone());private.shapes.push(shape.clone());
                        } else {reread_private_pages+=1;read.push(name.clone());}
                    }
                    private_rows(p,&blobs,&read,&mut private_read,|mut row| {
                        old_edges+=row.witnesses.len();if let Some(new)=*mapping.get(row.reader as usize).ok_or_else(invalid)? {
                            row.reader=new;edge_count+=row.witnesses.len();let bytes=256+row.witnesses.iter().map(|(f,_)|fact_heap(f)+96).sum::<usize>();private.push(row,bytes)?;
                        }Ok(())
                    })
                });
                if result.is_err()||old_edges!=index.edges||retained!=covered {
                    // Derived-page failure is a full fresh index rebuild. Any
                    // already published immutable pages remain unreachable.
                    arena.clear();charge=0;edge_count=0;retained.clear();reused_private_pages=0;reread_private_pages=0;private=PageSink::new(p,&blobs,private_shape)?;shared=PageSink::new(p,&blobs,|_|None)?;
                }
            }
        }
        let mut witness_session=pages::WitnessVisitSession::default();
        for group in rows.chunks(1024) {
            let keys:Vec<_>=group.iter().filter(|row|!retained.contains(current.get(&row.key).unwrap())).map(|row|row.key.clone()).collect();if keys.is_empty(){continue;}
            let witness_started=std::time::Instant::now();let count=pages::visit_witnesses(&mut witness_session,p,&keys,|key,descriptor,disk,witnesses,witness_root| {
                let id=*current.get(key).ok_or_else(||invalid_site(format!("authoritative certificate key absent from current context: {key:?}")))?;let row=&rows[id as usize];
                roots[id as usize]=Some(witness_root);
                let descriptor_match=row.descriptor.matches(descriptor);let payload_match=row.disk==CompactIdentity::new(disk);
                let presence=witnesses.iter().any(|w|*w.fact==BindingFact::SharedPresence);let ordered=witnesses.windows(2).all(|p|p[0].fact<p[1].fact);
                if !descriptor_match||!payload_match||!presence||!ordered {
                    return Err(invalid_site(format!("authoritative certificate mismatch key={key:?} descriptor_match={descriptor_match} payload_match={payload_match} presence={presence} ordered={ordered} current_descriptor={:?} authoritative_descriptor={descriptor:?} current_payload={} authoritative_payload={disk}",row.descriptor.expanded(),row.disk.text())));
                }
                let mut local=Vec::new();let mut bytes=256;
                for witness in witnesses {if witness.fact.is_shared(){edge_count+=arena_add(&mut arena,&mut charge,(*witness.fact).clone(),ValueIdentity(witness.value.into()),[id])?;
                        if charge>=8*1024*1024{drain_arena(&mut arena,&mut charge,&mut shared)?;}}
                    else{bytes+=fact_heap(&witness.fact)+136;local.push(((*witness.fact).clone(),ValueIdentity(witness.value.into())));edge_count+=1;}}
                if !local.is_empty(){private.push(PrivateRow{reader:id,scopes:[None;5],fact_scopes:local.iter().map(|(fact,_)|self.private_scopes.get(key).and_then(|scopes|scopes.get(fact)).copied()).collect(),witnesses:local},bytes)?;}Ok(())
            })?;witness_seconds+=witness_started.elapsed().as_secs_f64();if count!=keys.len(){return Err(invalid_site(format!("authoritative certificate count actual={count} expected={}",keys.len())));}
        }
        if std::env::var_os("DM_BUILD_TRACE").is_some(){eprintln!("DM_BUILD_TRACE graph witness page window: hits={} reads={} wire_bytes={}",witness_session.hits,witness_session.reads,witness_session.wire);}
        private.finish()?;
        drain_arena(&mut arena,&mut charge,&mut shared)?;shared.finish()?;
        let bytes=rmp_serde::to_vec(head).map_err(io::Error::other)?;let context=address(&bytes);
        let index=IndexHead{version:7,reader_pin:None,context:context.clone(),pages:shared.ids,rows:rows.len(),primary,edges:edge_count,witness_roots:roots,private_pages:private.ids,private_shapes:private.shapes};
        let head_started=std::time::Instant::now();let index_bytes=rmp_serde::to_vec(&index).map_err(io::Error::other)?;if index_bytes.len()>HEAD_BYTES{return Err(limited("index head wire"));}
        publish_index_heads(p,&namespace,&blobs,head,&index,bytes,index_bytes,true)?;
        if std::env::var_os("DM_BUILD_TRACE").is_some(){eprintln!("DM_BUILD_TRACE graph reverse index seal components: current_root_seconds={root_seconds:.3} historical_candidate_roots={historical_candidate_roots} certificate_seconds={witness_seconds:.3} carried_shared_bytes={} carried_shared_read_seconds={:.3} carried_shared_decode_seconds={:.3} carried_private_bytes={} carried_private_read_seconds={:.3} carried_private_decode_seconds={:.3} head_seconds={:.3}",shared_read.wire,shared_read.read_seconds,shared_read.decode_seconds,private_read.wire,private_read.read_seconds,private_read.decode_seconds,head_started.elapsed().as_secs_f64());}
        if std::env::var_os("DM_BUILD_TRACE").is_some(){eprintln!("DM_BUILD_TRACE graph reverse index sealed: rows={} edges={} retained_readsets={} reread_readsets={} reused_private_pages={} reread_private_pages={} bytes={} seconds={:.3}",rows.len(),edge_count,retained.len(),rows.len()-retained.len(),reused_private_pages,reread_private_pages,shared.wire+private.wire,started.elapsed().as_secs_f64());}Ok(())
    }
    pub fn admit_context_delta(&mut self,proof:&BindingContextProof,keys:&[ProcKey],mut resolve:impl FnMut(&ProcKey,&BindingFact)->FactValue)->io::Result<bool> {
        self.admit_context_delta_scoped(proof,keys,|key,fact,_|(Some(resolve(key,fact)),None))
    }
    pub fn admit_context_delta_scoped(&mut self,proof:&BindingContextProof,keys:&[ProcKey],mut resolve:impl FnMut(&ProcKey,&BindingFact,Option<[u8;32]>)->(Option<FactValue>,Option<[u8;32]>))->io::Result<bool> {
        match self.admit_context_delta_inner(proof,keys,&mut resolve){
            Ok(admitted)=>Ok(admitted),
            // Absent, corrupt, old or over-budget optional records are ordinary
            // misses. Store access failures must reach build coordination.
            Err(error) if matches!(error.kind(),io::ErrorKind::NotFound|io::ErrorKind::InvalidData|io::ErrorKind::InvalidInput)=>{
                if std::env::var_os("DM_BUILD_TRACE").is_some(){eprintln!("DM_BUILD_TRACE graph reverse index fallback: {error}");}
                Ok(false)
            },
            Err(error)=>Err(error),
        }
    }
    fn admit_context_delta_inner(&mut self,_proof:&BindingContextProof,keys:&[ProcKey],resolve:&mut impl FnMut(&ProcKey,&BindingFact,Option<[u8;32]>)->(Option<FactValue>,Option<[u8;32]>))->io::Result<bool> {
        if !self.records.is_empty()||self.certificates.values().any(|c|!c.context_only){return Ok(false);}
        let Some(p)=self.persistence.as_ref() else{return Ok(false);};let started=std::time::Instant::now();
        let namespace=format!("{}-reverse-v1",p.headers_namespace);let blobs=format!("graph-reverse-pages-v1-{DISK_STAGE}");let index=match matching_index(p,&namespace,&blobs,_proof,&keys_digest(keys)?,keys.len())? {Some(index)=>index,None=>optional_record(latest(p,&namespace))?.ok_or_else(invalid)?};
        // Previous all-private formats remain optional rebuildable caches. The
        // streamed format is the sole scalable production admission route.
        if !matches!(index.version,4|5|6|7){return Ok(false);}let context_started=std::time::Instant::now();let (_,rows)=context_rows(p,&blobs,&index)?;let context_seconds=context_started.elapsed().as_secs_f64();
        let mut shared_read=PageReadStats::default();let mut private_read=PageReadStats::default();let mut shared_resolve_seconds=0.0f64;let mut private_resolve_seconds=0.0f64;
        let mut changed=BTreeSet::<u32>::new();let mut covered=vec![false;rows.len()];let mut edge_count=0usize;
        let mut shared=BTreeMap::<[u8;32],ValueIdentity>::new();
        // Inline digest keys/values plus conservative B-tree node allowance.
        // Clearing only loses an accelerator: the pure resolver rechecks facts.
        const MEMO_ROW_BYTES:usize=192;const MEMO_BYTES:usize=8*1024*1024;
        let mut memo_hits=0usize;let mut memo_misses=0usize;let mut memo_clears=0usize;
        edges(p,&blobs,&index.pages,&mut shared_read,|edge| {
            if !edge.fact.is_shared(){return Err(invalid());}
            let name=crate::content_hash::compact(b"dm-binding-fact-identity-v1",&edge.fact).ok_or_else(invalid)?;
            let current=if let Some(value)=shared.get(&name){memo_hits+=1;*value}else {
                memo_misses+=1;
                let first=*edge.readers.first().ok_or_else(invalid)?;let row=rows.get(first as usize).ok_or_else(invalid)?;
                let resolve_started=std::time::Instant::now();let value=ValueIdentity::of(&resolve(&row.key,&edge.fact,None).0.ok_or_else(invalid)?)?;shared_resolve_seconds+=resolve_started.elapsed().as_secs_f64();
                if shared.len()>=MEMO_BYTES/MEMO_ROW_BYTES{shared.clear();memo_clears+=1;}
                shared.insert(name,value);value
            };
            for id in edge.readers{rows.get(id as usize).ok_or_else(invalid)?;edge_count+=1;if edge.fact==BindingFact::SharedPresence{covered[id as usize]=true;}
                if current!=edge.value{changed.insert(id);}
            }Ok(())
        })?;
        let mut scopes=BTreeMap::<ProcKey,BTreeMap<BindingFact,[u8;32]>>::new();let mut scope_bytes=0usize;let mut skipped=0usize;
        private_rows(p,&blobs,&index.private_pages,&mut private_read,|row| {
            let owner=rows.get(row.reader as usize).ok_or_else(invalid)?;
            let capture=scopes.contains_key(&owner.key)||scope_bytes.saturating_add(owner.key.path.len()+384)<=32*1024*1024;
            if capture&&!scopes.contains_key(&owner.key){scope_bytes+=owner.key.path.len()+384;scopes.insert(owner.key.clone(),BTreeMap::new());}
            for (slot,(fact,value)) in row.witnesses.into_iter().enumerate(){edge_count+=1;private_fact_kind(&fact).ok_or_else(invalid)?;let expected=row.fact_scopes.get(slot).copied().flatten();
                let resolve_started=std::time::Instant::now();let (current,scope)=resolve(&owner.key,&fact,expected);private_resolve_seconds+=resolve_started.elapsed().as_secs_f64();if let Some(scope)=scope{let charge=fact_heap(&fact)+128;if scope_bytes.saturating_add(charge)<=32*1024*1024{if let Some(captured)=scopes.get_mut(&owner.key){captured.insert(fact.clone(),scope);scope_bytes+=charge;}}}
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
        if std::env::var_os("DM_BUILD_TRACE").is_some(){eprintln!("DM_BUILD_TRACE graph reverse admission components: context_seconds={context_seconds:.3} shared_bytes={} shared_read_seconds={:.3} shared_decode_seconds={:.3} shared_resolve_seconds={shared_resolve_seconds:.3} private_bytes={} private_read_seconds={:.3} private_decode_seconds={:.3} private_resolve_seconds={private_resolve_seconds:.3}",shared_read.wire,shared_read.read_seconds,shared_read.decode_seconds,private_read.wire,private_read.read_seconds,private_read.decode_seconds);}
        if std::env::var_os("DM_BUILD_TRACE").is_some(){eprintln!("DM_BUILD_TRACE graph reverse context admission: edges={} scoped_private_skips={} changed_readers={} restored_keys={} shared_memo_hits={} shared_memo_misses={} shared_memo_clears={} seconds={:.3}",edge_count,skipped,changed.len(),restore.len(),memo_hits,memo_misses,memo_clears,started.elapsed().as_secs_f64());}Ok(true)
    }
}
