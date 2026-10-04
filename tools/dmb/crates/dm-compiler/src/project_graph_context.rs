//! Durable validation is licensed by a complete current binding namespace proof.
//! A matching context skips dependency reconstruction, never descriptor checks.
use super::*;
#[path="project_graph_context_index.rs"]
mod index;
#[path="project_graph_range_pages.rs"]
mod range_pages;
pub(super) use range_pages::ContextCandidatePages;
#[derive(Clone,Debug,Eq,PartialEq,Serialize,Deserialize)]
pub struct BindingContextProof {identity:String}
impl BindingContextProof {
    pub(crate) fn retained_bytes(&self)->usize {std::mem::size_of::<Self>()+self.identity.capacity()}
    /// Components must include every shared/private resolver input, dense static
    /// assignment, owner namespace, generated helper policy and implementation
    /// identity. Producer owns canonical deterministic component ordering.
    pub fn from_components<T:Serialize>(components:&T)->io::Result<Self> {
        let identity=crate::content_hash::compact(b"dm-complete-binding-context-v1\0",components)
            .ok_or_else(||io::Error::other("binding context serialization failed"))?;
        Ok(Self {identity:crate::content_hash::text(identity)})
    }
}
#[derive(Serialize,Deserialize)]
pub(super) struct ContextHead {version:u8,proof:BindingContextProof,keys:String,pages:Vec<String>,count:usize}
#[derive(Serialize,Deserialize)]
struct ContextRow {key:ProcKey,descriptor:CompactDescriptor,disk:CompactIdentity,#[serde(default)] artifact:Option<ArtifactRef>}
/// New rows use one inline digest. Legacy full keys remain readable without
/// changing their namespace or granting them a current producer license.
#[derive(Clone,Serialize,Deserialize)]
#[serde(untagged)]
enum ArtifactRef{Digest(dm_store::Digest256),Legacy(dm_store::Key)}
impl ArtifactRef{
    fn digest(&self)->io::Result<dm_store::Digest256>{match self{Self::Digest(digest)=>Ok(*digest),Self::Legacy(key)=>pages::artifact_digest(&key.name)}}
    fn key(&self,p:&Persistence)->io::Result<dm_store::Key>{
        if let Self::Legacy(key)=self{if key.namespace!=p.certificate_artifacts_namespace{return Err(io::Error::new(io::ErrorKind::InvalidData,"legacy artifact namespace mismatch"));}}
        Ok(pages::artifact_key(p,self.digest()?))
    }
}
pub(super) fn raw_witness(key:dm_store::Key,bytes:&[u8])->dm_store::ReadWitness {dm_store::ReadWitness{key,value_digest:Some(format!("{:x}",Sha256::digest(bytes)))}}
fn context_page_witnesses(head:&ContextHead)->Vec<dm_store::ReadWitness>{head.pages.iter().map(|name|dm_store::ReadWitness{key:dm_store::Key::new(format!("graph-context-pages-v1-{DISK_STAGE}"),name),value_digest:Some(name.clone())}).collect()}
pub(super) fn require_applied(result:dm_store::Commit,site:&str)->io::Result<()>{if result==dm_store::Commit::Applied{Ok(())}else{Err(io::Error::new(io::ErrorKind::WouldBlock,site.to_owned()))}}
/// Known inline candidate pages and their immutable head use one bounded stage.
/// The head pin remains on the graph while its candidate page directory is live.
fn publish_context_head(p:&Persistence,head:&ContextHead,writes:Vec<(dm_store::Key,Vec<u8>)>)->io::Result<()> {
    let stage=p.store.begin_producer_stage(None)?;
    for (key,bytes) in writes {
        let rows:Vec<ContextRow>=rmp_serde::from_slice(&bytes).map_err(io::Error::other)?;
        let children:Vec<_>=rows.iter().filter_map(|row|row.artifact.as_ref()).map(|artifact|artifact.key(p)).collect::<io::Result<_>>()?;
        let local=p.store.begin_producer_stage(None)?;
        let witnesses:Vec<_>=children.iter().map(|key|dm_store::ReadWitness{key:key.clone(),value_digest:Some(key.name.clone())}).collect();
        for group in witnesses.chunks(512){require_applied(local.retain_named(group,None)?,"context artifact retention conflicted")?;}
        let witness=raw_witness(key.clone(),&bytes);
        require_applied(local.write_named_owned(&[dm_store::Change::Put(key.clone(),bytes)],&BTreeMap::from([(key,children)]),None)?,"context artifact page publication conflicted")?;
        require_applied(stage.retain_named(std::slice::from_ref(&witness),None)?,"context artifact page handoff conflicted")?;
    }
    let leaves=context_page_witnesses(head);
    require_applied(stage.retain_named(&leaves,None)?,"context page retention conflicted")?;
    let bytes=rmp_serde::to_vec(head).map_err(io::Error::other)?;
    let key=dm_store::Key::new(format!("{}-context-roots-v2",p.headers_namespace),format!("{:x}",Sha256::digest(&bytes)));
    let witness=raw_witness(key.clone(),&bytes);
    let edges=BTreeMap::from([(key.clone(),leaves.iter().map(|w|w.key.clone()).collect())]);
    require_applied(stage.write_named_owned(&[dm_store::Change::Put(key,bytes)],&edges,None)?,"context head stage conflicted")?;
    let pin=p.context_pages_publisher.lock().map_err(|_|io::Error::other("context page publisher poisoned"))?.publish(&witness,None)?;
    *p.admitted_context_pin.lock().map_err(|_|io::Error::other("context reader pin poisoned"))?=Some(pin);
    let mut complete=leaves;complete.push(witness);
    require_applied(p.store.mark_retirable_roots(&complete,None)?,"context eligibility conflicted")
}
fn stage_raw_writes(stage:&dm_store::ProducerStage,writes:Vec<(dm_store::Key,Vec<u8>)>)->io::Result<()> {
    let mut changes=Vec::new();let mut charge=0usize;
    for (key,bytes) in writes {
        let size=bytes.len()+key.namespace.len()+key.name.len()+256;
        if size>8*1024*1024{return Err(io::Error::new(io::ErrorKind::InvalidInput,"graph staged raw row exceeds bound"));}
        if !changes.is_empty()&&(changes.len()==1024||charge+size>7*1024*1024){require_applied(stage.write_named_owned(&changes,&BTreeMap::new(),None)?,"graph raw page stage conflicted")?;changes.clear();charge=0;}
        charge+=size;changes.push(dm_store::Change::Put(key,bytes));
    }
    if !changes.is_empty(){require_applied(stage.write_named_owned(&changes,&BTreeMap::new(),None)?,"graph raw page stage conflicted")?;}Ok(())
}
fn keys_digest(keys:&[ProcKey])->io::Result<String> {
    crate::content_hash::compact(b"",keys).map(crate::content_hash::text)
        .ok_or_else(||io::Error::other("context key serialization failed"))
}
#[derive(Serialize,Deserialize)]
pub(super) struct RangeProjectionMemo {context:BindingContextProof,root:String,#[serde(deserialize_with="range_candidates")] candidates:Vec<(ProcKey,CompactIdentity)>,#[serde(default,deserialize_with="range_page_proofs")] pages:Vec<(usize,dm_store::Digest256)>,#[serde(default,deserialize_with="aggregate_children")] children:Vec<(dm_store::Digest256,String)>,#[serde(default)] observed:Option<Arc<RecordedRangeReads>>}
#[derive(Serialize,Deserialize)]
struct RecordedRangeReads {version:u8,#[serde(deserialize_with="range_descriptors")] descriptors:Vec<ProcDescriptor>,#[serde(deserialize_with="range_reads")] reads:Vec<(Option<ProcKey>,BindingFact,dm_store::Digest256)>,#[serde(skip)] descriptor_span:std::sync::OnceLock<Option<(usize,[u8;32])>>}
impl RecordedRangeReads {
 fn charge(&self)->usize{std::mem::size_of::<Self>()+self.descriptors.capacity()*std::mem::size_of::<ProcDescriptor>()+self.descriptors.iter().map(|d|d.body_digest.capacity()+d.frame_digest.capacity()).sum::<usize>()+self.reads.capacity()*std::mem::size_of::<(Option<ProcKey>,BindingFact,dm_store::Digest256)>()+self.reads.iter().map(|(key,fact,_)|key.as_ref().map_or(0,|key|key.path.capacity())+fact_heap(fact)).sum::<usize>()}
}
fn range_descriptors<'de,D:serde::Deserializer<'de>>(d:D)->Result<Vec<ProcDescriptor>,D::Error>{bounded_range_rows(d,1024)}
fn range_reads<'de,D:serde::Deserializer<'de>>(d:D)->Result<Vec<(Option<ProcKey>,BindingFact,dm_store::Digest256)>,D::Error>{bounded_range_rows(d,2048)}
fn bounded_range_rows<'de,D:serde::Deserializer<'de>,T:Deserialize<'de>>(d:D,limit:usize)->Result<Vec<T>,D::Error>{
 struct Rows<T>{limit:usize,marker:std::marker::PhantomData<T>}
 impl<'de,T:Deserialize<'de>> serde::de::Visitor<'de> for Rows<T>{type Value=Vec<T>;fn expecting(&self,f:&mut std::fmt::Formatter)->std::fmt::Result{f.write_str("bounded recorded range observations")}fn visit_seq<A:serde::de::SeqAccess<'de>>(self,mut seq:A)->Result<Vec<T>,A::Error>{if seq.size_hint().is_some_and(|n|n>self.limit){return Err(serde::de::Error::custom("range observation count"));}let mut rows=Vec::new();while rows.len()<self.limit{match seq.next_element()?{Some(row)=>rows.push(row),None=>return Ok(rows)}}if seq.next_element::<serde::de::IgnoredAny>()?.is_some(){return Err(serde::de::Error::custom("range observation count"));}Ok(rows)}}
 d.deserialize_seq(Rows{limit,marker:std::marker::PhantomData})
}
#[derive(Serialize,Deserialize)]
struct RangeProjectionRecord {version:u8,key:dm_store::Digest256,memo:RangeProjectionMemo}
fn aggregate_children<'de,D:serde::Deserializer<'de>>(d:D)->Result<Vec<(dm_store::Digest256,String)>,D::Error>{
    struct Visitor;
    impl<'de> serde::de::Visitor<'de> for Visitor {type Value=Vec<(dm_store::Digest256,String)>;
        fn expecting(&self,f:&mut std::fmt::Formatter)->std::fmt::Result{write!(f,"at most 64 leaf range projections")}
        fn visit_seq<A:serde::de::SeqAccess<'de>>(self,mut seq:A)->Result<Self::Value,A::Error>{
            if seq.size_hint().is_some_and(|n|n>64){return Err(serde::de::Error::custom("aggregate child count"));}
            let mut rows=Vec::new();while let Some(row)=seq.next_element()?{if rows.len()==64{return Err(serde::de::Error::custom("aggregate child count"));}rows.push(row);}Ok(rows)
        }
    }d.deserialize_seq(Visitor)
}
fn range_candidates<'de,D:serde::Deserializer<'de>>(d:D)->Result<Vec<(ProcKey,CompactIdentity)>,D::Error>{
    struct Visitor;
    impl<'de> serde::de::Visitor<'de> for Visitor {
        type Value=Vec<(ProcKey,CompactIdentity)>;
        fn expecting(&self,f:&mut std::fmt::Formatter)->std::fmt::Result{write!(f,"at most 1024 validated range candidates")}
        fn visit_seq<A:serde::de::SeqAccess<'de>>(self,mut seq:A)->Result<Self::Value,A::Error>{if seq.size_hint().is_some_and(|count|count>1024){return Err(serde::de::Error::custom("range candidate count"));}let mut rows=Vec::with_capacity(seq.size_hint().unwrap_or(0).min(1024));while rows.len()<1024{match seq.next_element()?{Some(row)=>rows.push(row),None=>return Ok(rows)}}if seq.next_element::<serde::de::IgnoredAny>()?.is_some(){return Err(serde::de::Error::custom("range candidate count"));}Ok(rows)}
    }d.deserialize_seq(Visitor)
}
fn range_page_proofs<'de,D:serde::Deserializer<'de>>(d:D)->Result<Vec<(usize,dm_store::Digest256)>,D::Error>{
    struct Visitor;
    impl<'de> serde::de::Visitor<'de> for Visitor {type Value=Vec<(usize,dm_store::Digest256)>;
        fn expecting(&self,f:&mut std::fmt::Formatter)->std::fmt::Result{write!(f,"at most three immutable candidate pages")}
        fn visit_seq<A:serde::de::SeqAccess<'de>>(self,mut seq:A)->Result<Self::Value,A::Error>{if seq.size_hint().is_some_and(|n|n>192){return Err(serde::de::Error::custom("range candidate page count"));}let mut rows=Vec::new();while rows.len()<192{match seq.next_element()?{Some(row)=>rows.push(row),None=>return Ok(rows)}}if seq.next_element::<serde::de::IgnoredAny>()?.is_some(){return Err(serde::de::Error::custom("range candidate page count"));}Ok(rows)}
    }d.deserialize_seq(Visitor)
}
fn range_projection_cost(memo:&RangeProjectionMemo)->usize {memo.candidates.capacity()*std::mem::size_of::<(ProcKey,CompactIdentity)>()+memo.candidates.iter().map(|(key,disk)|key.path.capacity()+disk.heap_bytes()).sum::<usize>()+memo.root.capacity()+memo.children.capacity()*std::mem::size_of::<(dm_store::Digest256,String)>()+memo.children.iter().map(|(_,root)|root.capacity()).sum::<usize>()+memo.context.identity.capacity()+memo.pages.capacity()*std::mem::size_of::<(usize,dm_store::Digest256)>()+std::mem::size_of::<RangeProjectionMemo>()+96+memo.observed.as_ref().map_or(0,|reads|reads.charge())}

impl ProjectProcedureGraph {
    /// Publishing an output generation is not a semantic eviction. Retain
    /// live Salsa inputs and their recorded reverse edges within the existing
    /// metadata budget; disk-only certificates stay thin. Query admission and
    /// artifact residency already have separate bounded accounting.
    fn sealed_query_frontier(&mut self, rows:&[ContextRow])->io::Result<Vec<u32>> {
        let mut ids=Vec::with_capacity(rows.len());
        for row in rows {
            if let Some(record)=self.records.get(&row.key) {
                // `rows` were produced from current_candidate immediately
                // before the publication above. No query inputs can mutate
                // during that single-threaded store transaction. Preserve its
                // input handle without replaying every dependency a second time.
                ids.push(record.id);
            } else {
                let certificate=self.certificates.get(&row.key)
                    .filter(|certificate|certificate.active&&certificate.valid
                        &&certificate.descriptor==row.descriptor&&certificate.disk==row.disk)
                    .ok_or_else(||io::Error::other("sealed disk query is not current"))?;
                ids.push(certificate.id);
            }
        }
        // Bytecode residency is independent of the semantic dependency graph.
        // Releasing decoded payloads must not reset the Salsa database.
        self.trim_decoded_to(0);
        self.private_scopes.clear();self.private_scope_bytes=0;
        if self.stats.metadata_bytes>self.limits.metadata_bytes {
            // Pressure may compact live queries to their exact per-reader
            // edges. It must not replace those edges with a whole-context-only
            // certificate, or publication would broaden the next invalidation.
            self.compact_validated_candidates();
        }
        if std::env::var_os("DM_BUILD_TRACE").is_some(){
            eprintln!("DM_BUILD_TRACE sealed semantic frontier: live_queries={} disk_queries={} facts={} metadata_bytes={} database_reset=false",
                self.records.len(),self.certificates.len(),self.stats.facts,self.stats.metadata_bytes);
        }
        Ok(ids)
    }
    /// Source and directory roots are projections of authenticated immutable
    /// inputs. Candidate snapshots additionally prevent historical-root reuse
    /// from leaving a newer same-context graph generation behind on a revert.
    pub fn range_projection_key(&self,_proof:&BindingContextProof,order:[u8;32],source:[u8;32])->Option<[u8;32]>{
        // This is an addressed query locator, not an authorization token. An
        // unrelated namespace change must not hide the unchanged symbolic
        // result. Current readsets/descriptors are admitted separately below.
        crate::content_hash::compact(b"semantic-range-locator-v2",&(order,source))
    }
    fn ensure_range_projection(&mut self,key:&[u8;32])->Option<()> {
        if !self.range_projections.contains_key(key){
            let p=self.persistence.as_ref()?;let namespace=format!("{}-range-projections-v1",p.headers_namespace);
            let row=p.store.read_many_bounded(&[dm_store::Key::new(namespace,crate::content_hash::text(*key))],512*1024,512*1024,None).ok()?.values.into_iter().next().flatten()?;
            let record:RangeProjectionRecord=rmp_serde::from_slice(&row).ok()?;
            if !matches!(record.version,1|2)||record.key.as_bytes()!=key||record.memo.root.len()!=64||!record.memo.root.bytes().all(|b|b.is_ascii_hexdigit())||(record.version==1&&(record.memo.candidates.is_empty()||!record.memo.children.is_empty()||record.memo.pages.len()>3))||(record.version==2&&(!record.memo.candidates.is_empty()||record.memo.children.is_empty()||record.memo.pages.is_empty()||record.memo.children.iter().any(|(_,root)|root.len()!=64||!root.bytes().all(|b|b.is_ascii_hexdigit()))))||record.memo.candidates.iter().any(|(key,disk)|key.path.len()>16384||!matches!(disk,CompactIdentity::Sha256(_))){return None;}
            let cost=range_projection_cost(&record.memo);if cost>16*1024*1024{return None;}if self.range_projection_bytes.saturating_add(cost)>16*1024*1024{self.range_projections.clear();self.range_projection_bytes=0;}
            self.range_projection_bytes+=cost;self.range_projections.insert(*key,record.memo);
        }
        Some(())
    }
    pub fn projected_range_identity(&mut self,key:&[u8;32])->Option<String>{
        self.ensure_range_projection(key)?;
        let memo=self.range_projections.get(key)?;
        if self.accepted_context.as_ref()!=Some(&memo.context){return None;}
        if !memo.children.is_empty(){
            if !self.context_candidate_pages.matches_aggregate(&memo.pages){return None;}
            let children=memo.children.clone();let root=memo.root.clone();
            for (child,expected) in children {
                if child.as_bytes()==key{return None;}
                self.ensure_range_projection(child.as_bytes())?;
                if self.range_projections.get(child.as_bytes()).is_none_or(|child|!child.children.is_empty()){return None;}
                if self.projected_range_identity(child.as_bytes()).as_ref()!=Some(&expected){return None;}
            }
            self.stats.range_page_hits+=1;return Some(root);
        }
        if !memo.pages.is_empty()&&self.context_candidate_pages.matches(&memo.pages){self.stats.range_page_hits+=1;return Some(memo.root.clone());}
        self.stats.range_row_fallbacks+=1;
        for (key,disk) in &memo.candidates {
            if let Some(record)=self.records.get(key) {
                if !record.active {return None;}
                let candidate=current_candidate(&self.db,record.input).as_ref()?;
                if candidate.disk.as_ref().is_none_or(|value|CompactIdentity::new(&value.key)!=*disk){return None;}
            } else {
                let certificate=self.certificates.get(key)?;
                if !certificate.active||!certificate.valid||certificate.disk!=*disk{return None;}
            }
        }
        Some(memo.root.clone())
    }
    /// Admit an existing immutable symbolic result against its CURRENT subset
    /// of graph inputs. A whole binding namespace identity is deliberately not
    /// an input to this query. Positive and negative readsets were refreshed by
    /// the ordinary graph/Salsa path before the caller supplies `revision`.
    ///
    /// This never restores a body, prepares an invocation, changes an input or
    /// treats an unknown fact as absent. Missing/unvalidated rows are misses.
    /// Exact descriptors and source order protect against stale locator heads.
    pub fn admit_current_range_projection(
        &mut self,
        key: &[u8;32],
        revision: &str,
        keys: &[ProcKey],
        descriptors: &[ProcDescriptor],
    ) -> Option<String> {
        if self.revision.as_deref()!=Some(revision)
            || keys.is_empty() || keys.len()>1024 || keys.len()!=descriptors.len() {
            return None;
        }
        self.ensure_range_projection(key)?;
        let memo=self.range_projections.get(key)?;
        if !memo.children.is_empty() || memo.candidates.len()!=keys.len() {return None;}
        for (((saved_key,saved_identity),current_key),descriptor) in
            memo.candidates.iter().zip(keys).zip(descriptors) {
            if saved_key!=current_key {return None;}
            self.stats.identity_probes+=1;
            if let Some(certificate)=self.certificates.get(current_key) {
                if !certificate.active || !certificate.valid
                    || !certificate.descriptor.matches(descriptor)
                    || certificate.disk!=*saved_identity {return None;}
                continue;
            }
            let record=self.records.get(current_key)?;
            if !record.active || record.descriptor!=*descriptor {return None;}
            let candidate=current_candidate(&self.db,record.input).as_ref()?;
            let disk=candidate.disk.as_ref()?;
            if CompactIdentity::new(&disk.key)!=*saved_identity {return None;}
        }
        self.stats.range_subset_hits+=1;
        self.stats.range_subset_procedures+=keys.len();
        Some(memo.root.clone())
    }
    /// An ephemeral admission from the ordinary producer's recorded readset.
    /// This does not install inputs or license any other candidate/page.
    pub fn admit_recorded_range_projection(&mut self,key:&[u8;32],keys:&[ProcKey],descriptors:&[ProcDescriptor],mut resolve:impl FnMut(&ProcKey,&BindingFact)->FactValue)->io::Result<Option<String>> {
        if keys.is_empty()||keys.len()>1024||keys.len()!=descriptors.len(){return Ok(None);}
        if self.ensure_range_projection(key).is_none(){return Ok(None);}
        if self.range_projections[key].observed.as_ref().is_none_or(|reads|reads.descriptors!=descriptors){return Ok(None);}
        self.admit_recorded_reads(key,keys,&mut resolve)
    }
    pub(crate) fn admit_recorded_range_projection_with_span(&mut self,key:&[u8;32],keys:&[ProcKey],span:&crate::descriptor_span::DescriptorSpanIdentity,mut resolve:impl FnMut(&ProcKey,&BindingFact)->FactValue)->io::Result<Option<String>> {
        if keys.is_empty()||keys.len()>1024||self.ensure_range_projection(key).is_none(){return Ok(None);}
        let Some(reads)=&self.range_projections[key].observed else{return Ok(None);};
        let recorded=reads.descriptor_span.get_or_init(||crate::descriptor_span::digest(reads.descriptors.iter().map(|row|(row.body_digest.as_str(),row.frame_digest.as_str()))));
        if recorded.is_none_or(|(count,digest)|!span.matches(count,digest)){return Ok(None);}
        self.admit_recorded_reads(key,keys,&mut resolve)
    }
    fn admit_recorded_reads(&self,key:&[u8;32],keys:&[ProcKey],resolve:&mut impl FnMut(&ProcKey,&BindingFact)->FactValue)->io::Result<Option<String>> {
        let memo=&self.range_projections[key];let Some(reads)=&memo.observed else{return Ok(None);};
        if !memo.children.is_empty()||reads.version!=1||reads.charge()>128*1024||reads.descriptors.len()!=keys.len()||memo.candidates.len()!=keys.len()||memo.candidates.iter().zip(keys).any(|((saved,_),current)|saved!=current){return Ok(None);}
        if !reads.reads.iter().any(|(scope,fact,_)|scope.is_none()&&*fact==BindingFact::SharedPresence)||!reads.reads.windows(2).all(|rows|(&rows[0].0,&rows[0].1)<(&rows[1].0,&rows[1].1)){return Ok(None);}
        // Current keys are source ordered. Build only a bounded borrowed address
        // index so each private read does not rescan every procedure in the span.
        let mut ordered_keys:Vec<_>=keys.iter().collect();ordered_keys.sort_unstable();
        for (scope,fact,expected) in &reads.reads {
            if scope.is_none()!=fact.is_shared(){return Ok(None);}
            let owner=match scope {Some(owner)=>{if ordered_keys.binary_search_by(|key|(*key).cmp(owner)).is_err(){return Ok(None);}owner},None=>&keys[0]};
            let value=resolve(owner,fact);
            if let FactValue::Unavailable(error)=&value{return Err(io::Error::new(io::ErrorKind::InvalidData,error.to_string()));}
            if pages::binding_value_identity(&value)?!=expected.into_bytes(){return Ok(None);}
        }
        Ok(Some(memo.root.clone()))
    }
    pub fn retain_range_projection(&mut self,key:[u8;32],keys:&[ProcKey],root:&str,context:&BindingContextProof){
        if keys.is_empty()||keys.len()>1024||root.len()!=64{return;}
        let Some(candidates)=keys.iter().map(|key| {
            if let Some(c)=self.certificates.get(key).filter(|c|c.valid){return Some((key.clone(),c.disk.clone()));}
            let record=self.records.get(key)?;let candidate=current_candidate(&self.db,record.input).as_ref()?;let disk=candidate.disk.as_ref()?;Some((key.clone(),CompactIdentity::new(&disk.key)))
        }).collect::<Option<Vec<_>>>() else{return;};
        let cost=candidates.capacity()*std::mem::size_of::<(ProcKey,CompactIdentity)>()+candidates.iter().map(|(key,disk)|key.path.capacity()+disk.heap_bytes()).sum::<usize>()+root.len()+context.identity.capacity()+std::mem::size_of::<RangeProjectionMemo>()+96;
        if cost>16*1024*1024{return;}
        if self.range_projection_bytes.saturating_add(cost)>16*1024*1024 {self.range_projections.clear();self.range_projection_bytes=0;}
        // v2 keys address the source/order query, while its result depends on
        // the exact recorded facts. Replace the locator after a real result
        // change; an old namespace receipt must not pin a stale query result.
        if let Some(old)=self.range_projections.get(&key) {
            if old.context==*context && old.root==root && old.candidates==candidates {return;}
        }
        if let Some(old)=self.range_projections.remove(&key) {
            self.range_projection_bytes=self.range_projection_bytes.saturating_sub(range_projection_cost(&old));
        }
        let captured=match self.capture_recorded_range(&candidates){Ok(value)=>value,Err(error)=>{eprintln!("recorded range source fallback: {error}");None}};
        let mut memo=RangeProjectionMemo{children:Vec::new(),context:context.clone(),root:root.to_owned(),candidates,pages:Vec::new(),observed:captured.as_ref().map(|(reads,_)|Arc::clone(reads))};
        if self.range_projection_bytes.saturating_add(range_projection_cost(&memo))>16*1024*1024{memo.observed=None;}
        if let Some(p)=self.persistence.as_mut(){let mut encoded=dm_store::BoundedBytes::new(512*1024);if (RangeProjectionRecord{version:1,key:key.into(),memo:RangeProjectionMemo{children:Vec::new(),context:memo.context.clone(),root:memo.root.clone(),candidates:memo.candidates.clone(),pages:memo.pages.clone(),observed:memo.observed.clone()}}).serialize(&mut rmp_serde::Serializer::new(&mut encoded)).is_ok(){let bytes=encoded.into_inner();
            let row=dm_store::Key::new(format!("{}-range-projections-v1",p.headers_namespace),crate::content_hash::text(key));
            if memo.observed.is_some(){if !match pages::queue_recorded_range(p,row,bytes,&captured.as_ref().expect("captured range reads").1){Ok(value)=>value,Err(error)=>{eprintln!("recorded range publication fallback: {error}");false}}{memo.observed=None;}}
            else {
            let previous=p.pending.get(&row).map_or(0,Vec::len);
            let next=p.pending_bytes.saturating_sub(previous).saturating_add(bytes.len());
            if bytes.len()<=512*1024&&next<=16*1024*1024 {p.pending_bytes=next;p.pending.insert(row,bytes);}
            }
        }}
        self.range_projection_bytes+=range_projection_cost(&memo);
        self.range_projections.insert(key,memo);
    }
    /// Aggregate query identities compose existing leaf proofs in caller source
    /// order. Source/debug provenance must already be included in those keys.
    pub fn aggregate_projection_key(&self,context:&BindingContextProof,children:&[([u8;32],String)],source:[u8;32])->Option<[u8;32]>{
        if children.is_empty()||children.len()>64{return None;}
        crate::content_hash::compact(b"validated-range-aggregate-v2",&(context,children,source))
    }
    /// Capture a cold-build intent in the existing bounded memo working set.
    /// Empty page proofs confer no admission authority and are never persisted.
    /// The completed context transaction promotes it through the ordinary leaf
    /// proof path, without repeating source/debug projection discovery.
    pub fn defer_aggregate_projection(&mut self,key:[u8;32],children:&[([u8;32],String)],root:&str,context:&BindingContextProof)->bool {
        if children.is_empty()||children.len()>64||root.len()!=64||!root.bytes().all(|b|b.is_ascii_hexdigit()){return false;}
        let mut stored=Vec::with_capacity(children.len());
        for (child,expected) in children {
            if child==&key||self.ensure_range_projection(child).is_none(){return false;}
            let Some(memo)=self.range_projections.get(child)else{return false;};
            if !memo.children.is_empty()||memo.context!=*context||memo.root!=*expected||memo.candidates.is_empty(){return false;}
            for (candidate,disk) in &memo.candidates {
                if let Some(record)=self.records.get(candidate){
                    if !record.active||current_candidate(&self.db,record.input).as_ref().and_then(|value|value.disk.as_ref()).is_none_or(|value|CompactIdentity::new(&value.key)!=*disk){return false;}
                }else if !self.certificates.get(candidate).is_some_and(|c|c.valid&&c.active&&c.disk==*disk){return false;}
            }
            stored.push(((*child).into(),expected.clone()));
        }
        if let Some(old)=self.range_projections.get(&key){
            if old.context==*context&&old.root==root&&old.children==stored{return true;}
            // The query key identifies exact inputs; a differing existing value
            // must remain an ordinary miss rather than silently being replaced.
            return false;
        }
        let memo=RangeProjectionMemo{children:stored,context:context.clone(),root:root.into(),candidates:Vec::new(),pages:Vec::new(),observed:None};
        let cost=range_projection_cost(&memo);
        if self.range_projection_bytes.saturating_add(cost)>16*1024*1024{return false;}
        self.range_projection_bytes+=cost;self.range_projections.insert(key,memo);true
    }
    fn clear_unlicensed_aggregates(&mut self){
        self.range_projections.retain(|_,memo|memo.children.is_empty()||!memo.pages.is_empty());
        self.range_projection_bytes=self.range_projections.values().map(range_projection_cost).sum();
    }
    fn finalize_aggregate_projections(&mut self){
        let pending:Vec<_>=self.range_projections.iter().filter(|(_,memo)|!memo.children.is_empty()&&memo.pages.is_empty()).map(|(key,_)|*key).collect();
        let mut promoted=0usize;
        for key in pending {
            let Some(memo)=self.range_projections.get(&key)else{continue;};
            let context=memo.context.clone();let root=memo.root.clone();
            let children:Vec<_>=memo.children.iter().map(|(key,root)|(*key.as_bytes(),root.clone())).collect();
            if self.retain_aggregate_projection(key,&children,&root,&context){promoted+=1;}
            else if let Some(old)=self.range_projections.get(&key).filter(|memo|!memo.children.is_empty()&&memo.pages.is_empty()){
                self.range_projection_bytes=self.range_projection_bytes.saturating_sub(range_projection_cost(old));self.range_projections.remove(&key);
            }
        }
        if promoted>0&&std::env::var_os("DM_BUILD_TRACE").is_some(){eprintln!("DM_BUILD_TRACE graph aggregate context promotion: promoted={promoted}");}
    }
    pub fn retain_aggregate_projection(&mut self,key:[u8;32],children:&[([u8;32],String)],root:&str,context:&BindingContextProof)->bool {
        if children.is_empty()||children.len()>64||root.len()!=64||!root.bytes().all(|b|b.is_ascii_hexdigit())||self.accepted_context.as_ref()!=Some(context){return false;}
        let mut pages=BTreeMap::new();let mut stored=Vec::with_capacity(children.len());
        for (child,expected) in children {
            if child==&key||self.ensure_range_projection(child).is_none(){return false;}
            if self.range_projections.get(child).is_none_or(|memo|!memo.children.is_empty()){return false;}
            if self.projected_range_identity(child).as_ref()!=Some(expected){return false;}
            let Some(memo)=self.range_projections.get(child)else{return false;};
            if !memo.children.is_empty()||memo.context!=*context||!self.context_candidate_pages.matches(&memo.pages){return false;}
            for (page,digest) in &memo.pages{if pages.insert(*page,*digest).is_some_and(|old|old!=*digest){return false;}}
            stored.push(((*child).into(),expected.clone()));
        }
        let memo=RangeProjectionMemo{children:stored,context:context.clone(),root:root.into(),candidates:Vec::new(),pages:pages.into_iter().collect(),observed:None};
        let cost=range_projection_cost(&memo);if cost>16*1024*1024{return false;}
        let Ok(bytes)=rmp_serde::to_vec(&RangeProjectionRecord{version:2,key:key.into(),memo:RangeProjectionMemo{children:memo.children.clone(),context:memo.context.clone(),root:memo.root.clone(),candidates:Vec::new(),pages:memo.pages.clone(),observed:memo.observed.clone()}})else{return false;};
        if bytes.len()>512*1024{return false;}
        if self.flush().is_err(){return false;}
        if let Some(p)=&self.persistence{
            let namespace=format!("{}-range-projections-v1",p.headers_namespace);let row=dm_store::Key::new(&namespace,crate::content_hash::text(key));
            let edges=BTreeMap::from([(row.clone(),children.iter().map(|(child,_)|dm_store::Key::new(&namespace,crate::content_hash::text(*child))).collect())]);
            if p.store.commit_with_dependencies(&[],&[dm_store::Change::Put(row,bytes)],&edges,None).ok()!=Some(dm_store::Commit::Applied){return false;}
        }
        if self.range_projection_bytes.saturating_add(cost)>16*1024*1024{self.range_projections.clear();self.range_projection_bytes=0;}
        if let Some(old)=self.range_projections.insert(key,memo){self.range_projection_bytes=self.range_projection_bytes.saturating_sub(range_projection_cost(&old));}
        self.range_projection_bytes+=cost;true
    }
    /// A source-ordered range proof is derived from the same validated positive
    /// and negative readsets as individual output probes. It contains no decoded
    /// procedure artifact; changing any descriptor or candidate changes the root.
    pub fn validated_range_identity(&mut self, keys:&[ProcKey], descriptors:&[ProcDescriptor])->Option<String> {
        if keys.is_empty()||keys.len()>1024||keys.len()!=descriptors.len() {return None;}
        let started=std::time::Instant::now();
        let rows:Option<Vec<_>>=keys.iter().zip(descriptors).map(|(key,descriptor)| {
            self.stats.identity_probes+=1;
            self.probe_compact_identity(key,descriptor).map(|identity|(key,descriptor,identity))
        }).collect();
        self.stats.identity_probe_seconds+=started.elapsed().as_secs_f64();
        struct TextIdentity<'a>(&'a CompactIdentity);
        impl Serialize for TextIdentity<'_> {
            fn serialize<S:serde::Serializer>(&self,serializer:S)->Result<S::Ok,S::Error> {
                match self.0 {
                    CompactIdentity::Literal(text)=>serializer.serialize_str(text),
                    CompactIdentity::Sha256(digest)=> {
                        const HEX:&[u8;16]=b"0123456789abcdef";
                        let mut text=[0u8;64];
                        for (at,byte) in digest.iter().enumerate() {text[at*2]=HEX[(byte>>4) as usize];text[at*2+1]=HEX[(byte&15) as usize];}
                        serializer.serialize_str(std::str::from_utf8(&text).expect("hex is UTF-8"))
                    }
                }
            }
        }
        let rows=rows?;
        let borrowed:Vec<_>=rows.iter().map(|(key,descriptor,identity)|(*key,*descriptor,TextIdentity(identity))).collect();
        // The string wire adapter preserves the existing root bytes while
        // binary candidate identities stay inline throughout the query.
        crate::content_hash::compact(b"dm-validated-procedure-range-v1",&borrowed).map(crate::content_hash::text)
    }
    /// Revoked context-only certificates have no live dependency inputs yet.
    /// The adapter must prepare their exact persisted readsets and resolver
    /// index even if its declaration revision string otherwise stayed equal.
    pub fn has_context_only_pending(&self)->bool {
        self.certificates.values().any(|certificate|certificate.context_only&&!certificate.valid&&certificate.active)
    }
    fn revoke_context_only(&mut self) {
        self.clear_unlicensed_aggregates();
        self.context_candidate_pages=ContextCandidatePages::default();
        // A revoked context certificate is already unusable through its valid
        // bit. It has no fact edges to enqueue: cloning every ProcKey into dirty
        // would duplicate the entire 68k-root inventory before exact readsets
        // are restored. Ordinary candidates still use the recorded fact queue.
        let mut revoked=false;
        for certificate in self.certificates.values_mut() {
            if certificate.context_only&&certificate.valid {certificate.valid=false;revoked=true;}
        }
        if revoked {
            if let Some(p)=&mut self.persistence {
                if self.records.is_empty()&&self.certificates.values().all(|certificate|certificate.context_only) {
                    // The successful sealed thin frontier owns every seen head.
                    p.headers_seen.clear();
                } else {
                    p.headers_seen.retain(|key|!self.certificates.get(key).is_some_and(|certificate|certificate.context_only&&!certificate.valid));
                }
            }
        }
        self.accepted_context=None;
    }
    /// Call before preparing headers/fact deltas. Context changes revoke compact
    /// context-only rows so the ordinary persisted exact readset path restores
    /// their positive and negative facts before any structural invalidation.
    pub fn accept_context(&mut self,proof:&BindingContextProof,keys:&[ProcKey])->io::Result<bool> {self.accept_context_order(proof,keys,None)}
    pub fn accept_context_order(&mut self,proof:&BindingContextProof,keys:&[ProcKey],order:Option<[u8;32]>)->io::Result<bool> {
        if self.accepted_context.as_ref()==Some(proof)&&self.context_candidate_pages.complete&&order.map(crate::content_hash::text).as_ref()==Some(&self.context_candidate_pages.order)&&self.dirty.is_empty()&&self.pending_shared.is_empty()&&self.pending_private.is_empty(){self.stats.context_order_hits+=1;return Ok(true);}
        if self.accepted_context.as_ref()==Some(proof)&&keys.iter().all(|key|self.certificates.get(key).is_some_and(|c|c.valid)||self.records.get(key).is_some_and(|r|current_candidate(&self.db,r.input).is_some())) {return Ok(true);}
        self.revoke_context_only();
        // Live full readsets must follow ordinary fact refresh: their current
        // Salsa values may still describe the preceding binding context.
        if !self.records.is_empty()||self.certificates.values().any(|c|!c.context_only) {return Ok(false);}
        let Some(p)=self.persistence.as_ref() else {return Ok(false);};
        let namespace=format!("{}-contexts-v1",p.headers_namespace);
        let mut admitted_pin=p.context_pages_publisher.lock().map_err(|_|io::Error::other("context page publisher poisoned"))?.pin_current(None)?;
        let mut current_bytes=None;
        if let Some(pin)=&admitted_pin {
            if pin.root().namespace!=format!("{}-context-roots-v2",p.headers_namespace){return Err(io::Error::new(io::ErrorKind::InvalidData,"context root namespace mismatch"));}
            let read=p.store.read_many_bounded(std::slice::from_ref(pin.root()),1024*1024,1024*1024,None)?;
            let bytes=read.values.into_iter().next().flatten().ok_or_else(||io::Error::new(io::ErrorKind::NotFound,"pinned context root missing"))?;
            if pin.root().name!=format!("{:x}",Sha256::digest(&bytes)){return Err(io::Error::new(io::ErrorKind::InvalidData,"context root SHA mismatch"));}
            if rmp_serde::from_slice::<ContextHead>(&bytes).is_ok_and(|head|head.proof==*proof){current_bytes=Some(bytes);}
        }
        let bytes=if let Some(bytes)=current_bytes{bytes}else{
            admitted_pin=None;
            let head=p.store.read_many_bounded(&[dm_store::Key::new(&namespace,&proof.identity)],1024*1024,1024*1024,None)?;
            let Some(bytes)=head.values.into_iter().next().flatten()else{return Ok(false)};bytes
        };
        let head:ContextHead=match rmp_serde::from_slice(&bytes){Ok(head)=>head,Err(_)=>return Ok(false)};
        if head.version!=1||head.proof!=*proof||head.keys!=keys_digest(keys)?||head.count<keys.len()||head.count>128000||head.pages.len()>256{return Ok(false);}
        let page_namespace=format!("graph-context-pages-v1-{DISK_STAGE}");
        let mut rows=Vec::with_capacity(head.count);let mut total=0usize;
        for group in head.pages.chunks(8) {
            if group.iter().any(|name|name.len()!=64||!name.bytes().all(|b|b.is_ascii_hexdigit())) {return Ok(false);}
            let names:Vec<_>=group.iter().map(|name|dm_store::Key::new(&page_namespace,name)).collect();
            let batch=p.store.read_many_bounded(&names,4*1024*1024,32*1024*1024,None)?;
            for (name,bytes) in group.iter().zip(batch.values) {
                let Some(bytes)=bytes else {return Ok(false);};total+=bytes.len();if total>32*1024*1024||format!("{:x}",Sha256::digest(&bytes))!=*name{return Ok(false);}
                let page:Vec<ContextRow>=match rmp_serde::from_slice(&bytes){Ok(page)=>page,Err(_)=>return Ok(false)};
                if page.len()!=1024.min(head.count.saturating_sub(rows.len()))||rows.len()+page.len()>head.count{return Ok(false);}
                rows.extend(page);
            }
        }
        if rows.len()!=head.count||rows.iter().take(keys.len()).zip(keys).any(|(row,key)|row.key!=*key||row.disk.text().len()!=64||row.key.path.len()>16384){return Ok(false);}
        if rows.iter().any(|row|!matches!(row.disk,CompactIdentity::Sha256(_))||row.key.path.len()>16384
            ||row.descriptor.body.heap_bytes()>256||row.descriptor.frame.heap_bytes()>256){return Ok(false);}
        *p.admitted_context_pin.lock().map_err(|_|io::Error::other("context reader pin poisoned"))?=admitted_pin;
        let mut restored_ids=Vec::with_capacity(rows.len());
        for row in rows {
            if let Some(artifact)=&row.artifact {
                let p=self.persistence.as_mut().unwrap();
                let root=artifact.digest()?;artifact.key(p)?;
                let name=dm_store::Digest256::new(Sha256::digest(serde_json::to_vec(&row.key).map_err(io::Error::other)?).into());
                if p.certificate_artifacts.len()>=128000&&!p.certificate_artifacts.contains_key(&name){return Ok(false);}
                p.certificate_artifacts.insert(name,pages::ArtifactReceipt{root,descriptor:row.descriptor.clone(),payload:row.disk.clone()});
            }
            if let Some(record)=self.records.get(&row.key){
                // Preserve the authenticated roster position even when this
                // candidate was already replaced by the current invocation.
                restored_ids.push(record.id);
                continue;
            }
            let id=if let Some(old)=self.certificates.get(&row.key){old.id}else{
                let id=u32::try_from(self.procedure_names.len()).map_err(io::Error::other)?;self.procedure_names.push(row.key.clone());id
            };
            restored_ids.push(id);
            self.certificates.insert(row.key.clone(),ValidatedCertificate {id,descriptor:row.descriptor,disk:row.disk,facts:Vec::new(),valid:true,active:true,context_only:true});
            self.dirty.remove(&row.key);self.persistence.as_mut().unwrap().headers_seen.insert(row.key);
        }
        self.context_candidate_pages=ContextCandidatePages::restore(&head,restored_ids,self.procedure_names.len());
        // Existing live records are current candidates, not licensed old-page
        // certificates. Revoke their pages so sealing rebuilds and validates
        // only those pages; never admit the old descriptor for a changed body.
        for record in self.records.values(){self.context_candidate_pages.invalidate(Some(record.id));}
        self.accepted_context=Some(proof.clone());
        self.stats.procedures=self.records.len()+self.certificates.len();
        self.stats.metadata_bytes=self.certificates.iter().map(|(key,c)|certificate_heap(key,c)).sum::<usize>()
            +self.procedure_names.iter().map(|key|key.path.capacity()+96).sum::<usize>()
            +self.fact_names.iter().map(|fact|fact_heap(fact)+96).sum::<usize>()
            +self.compact_reverse.values().map(|ids|96+ids.capacity()*4).sum::<usize>();
        Ok(true)
    }
    /// Compose the completed generation from its immutable candidate pages.
    /// Only revoked pages are rebuilt; historical reverse edges remain licensed
    /// by the exact namespace/order baseline and individual candidate checks.
    fn seal_changed_context_pages(&mut self,proof:&BindingContextProof,keys:&[ProcKey])->io::Result<bool> {
        let order=keys_digest(keys)?;
        if self.accepted_context.as_ref()!=Some(proof)||self.context_candidate_pages.order!=order
            ||self.context_candidate_pages.row_ids.is_empty()
            ||!self.reusable_context_index(proof,&order,keys.len()){return Ok(false);}
        // Primary source order is fixed by the authenticated key digest. Helpers
        // compose by stable key, never by the order their records were loaded.
        // The same key order is used by fresh sealing, so cache history cannot
        // choose helper ordinals. Only differing ordinal pages are revoked.
        let mut primary=BTreeSet::new();let mut ids=Vec::with_capacity(self.procedure_names.len());
        for key in keys {
            if !primary.insert(key){return Ok(false);}
            let id=if let Some(record)=self.records.get(key){record.id}
                else if let Some(c)=self.certificates.get(key){c.id}else{return Ok(false);};
            ids.push(id);
        }
        let mut helpers=BTreeMap::new();
        for (key,c) in &self.certificates {
            if !primary.contains(key)&&c.active {helpers.insert(key,c.id);}
        }
        for (key,record) in &self.records {
            if !primary.contains(key) {
                if record.active {helpers.insert(key,record.id);}else{helpers.remove(key);}
            }
        }
        ids.extend(helpers.values().copied());
        // Complete preflight precedes roster or output mutation. Every current
        // record needs its ordinary durable candidate; untouched certificates
        // remain licensed by the accepted complete binding context.
        for id in &ids {
            let Some(key)=self.procedure_names.get(*id as usize)else{return Ok(false);};
            if let Some(record)=self.records.get(key){
                if record.id!=*id||!record.active||current_candidate(&self.db,record.input).as_ref().and_then(|c|c.disk.as_ref()).is_none(){return Ok(false);}
            }else if !self.certificates.get(key).is_some_and(|c|c.id==*id&&c.valid&&c.active){return Ok(false);}
        }
        let old_count=self.context_candidate_pages.row_ids.len();
        if !self.context_candidate_pages.reconcile(ids,self.procedure_names.len()){return Ok(false);}
        // Candidate installs, fact invalidation and removal already revoke their
        // exact page. Resident unchanged queries survive publication and must
        // not revoke all pages simply because their inputs remain in memory.
        let roster_count=self.context_candidate_pages.row_ids.len();
        let dirty:Vec<_>=self.context_candidate_pages.dirty_pages().collect();
        let mut pages=self.context_candidate_pages.durable_pages.clone();let mut writes=Vec::new();let mut bytes_written=0usize;
        let namespace=format!("graph-context-pages-v1-{DISK_STAGE}");
        for page in &dirty {
            let mut rows=Vec::new();
            for id in self.context_candidate_pages.row_ids.iter().skip(*page*1024).take(1024){
                let key=&self.procedure_names[*id as usize];
                let row=if let Some(record)=self.records.get(key){
                    let Some(candidate)=current_candidate(&self.db,record.input).as_ref()else{return Ok(false);};
                    let Some(disk)=&candidate.disk else{return Ok(false);};
                    ContextRow{artifact:None,key:key.clone(),descriptor:CompactDescriptor::new(&candidate.descriptor),disk:CompactIdentity::new(&disk.key)}
                }else{let c=&self.certificates[key];ContextRow{artifact:None,key:key.clone(),descriptor:c.descriptor.clone(),disk:c.disk.clone()}};
                if !matches!(row.disk,CompactIdentity::Sha256(_)){return Ok(false);}let mut row=row;row.artifact=pages::artifact_for(self.persistence.as_ref().unwrap(),&row.key,&row.descriptor,&row.disk).map(ArtifactRef::Digest);rows.push(row);
            }
            let bytes=rmp_serde::to_vec(&rows).map_err(io::Error::other)?;
            bytes_written+=bytes.len();if bytes.len()>4*1024*1024||bytes_written>1922*1024*1024{return Ok(false);}
            let name=format!("{:x}",Sha256::digest(&bytes));pages[*page]=name.clone();writes.push((dm_store::Key::new(&namespace,name),bytes));
        }
        let head=ContextHead{version:1,proof:proof.clone(),keys:order,pages,count:self.context_candidate_pages.row_ids.len()};
        let p=self.persistence.as_ref().unwrap();
        publish_context_head(p,&head,writes)?;
        // Exact candidate IDs survive generation publication. The unchanged
        // query frontier must continue observing the same Salsa inputs, rather
        // than becoming dependent on one whole-program context certificate.
        self.trim_decoded_to(0);
        self.private_scopes.clear();self.private_scope_bytes=0;
        if self.stats.metadata_bytes>self.limits.metadata_bytes {
            self.compact_validated_candidates();
        }
        let ids=self.context_candidate_pages.row_ids.clone();self.context_candidate_pages=ContextCandidatePages::restore(&head,ids,self.procedure_names.len());
        self.refresh_range_page_proofs();self.flush()?;self.finalize_aggregate_projections();
        if std::env::var_os("DM_BUILD_TRACE").is_some(){eprintln!("DM_BUILD_TRACE graph context page composition: rebuilt={} reused={} bytes={}",dirty.len(),head.pages.len().saturating_sub(dirty.len()),bytes_written);eprintln!("DM_BUILD_TRACE graph context roster composition: previous={} current={}",old_count,roster_count);}
        Ok(true)
    }
    /// Seal only a completed validated graph. Page+head publication is one
    /// transaction; concurrent builds may replace the head only with their own
    /// fully published generation, and descriptor checks disambiguate bodies.
    pub fn seal_context(&mut self,proof:&BindingContextProof,keys:&[ProcKey])->io::Result<bool> {
        let result=self.seal_context_inner(proof,keys);
        if !matches!(&result,Ok(true)){self.clear_unlicensed_aggregates();}
        result
    }
    fn seal_context_inner(&mut self,proof:&BindingContextProof,keys:&[ProcKey])->io::Result<bool> {
        if self.persistence.is_none(){return Ok(false);}
        self.flush()?;
        if self.seal_changed_context_pages(proof,keys)?{return Ok(true);}
        let mut rows=Vec::with_capacity(keys.len());
        for key in keys {
            let row=if let Some(c)=self.certificates.get(key).filter(|c|c.valid) {ContextRow {artifact:None,key:key.clone(),descriptor:c.descriptor.clone(),disk:c.disk.clone()}}
            else if let Some(record)=self.records.get(key) {
                let Some(candidate)=current_candidate(&self.db,record.input) else {return Ok(false);};let Some(disk)=&candidate.disk else{return Ok(false);};
                ContextRow {artifact:None,key:key.clone(),descriptor:CompactDescriptor::new(&candidate.descriptor),disk:CompactIdentity::new(&disk.key)}
            } else{return Ok(false);};
            if !matches!(row.disk,CompactIdentity::Sha256(_)){return Ok(false);}let mut row=row;row.artifact=pages::artifact_for(self.persistence.as_ref().unwrap(),&row.key,&row.descriptor,&row.disk).map(ArtifactRef::Digest);rows.push(row);
        }
        let primary:BTreeSet<_>=keys.iter().collect();
        let mut helpers=BTreeMap::new();
        for (key,c) in &self.certificates {
            if !primary.contains(key)&&c.valid&&c.active {helpers.insert(key,ContextRow {artifact:None,key:key.clone(),descriptor:c.descriptor.clone(),disk:c.disk.clone()});}
        }
        for (key,record) in &self.records {
            if primary.contains(key){continue;}
            if !record.active {helpers.remove(key);continue;}
            // A live record is the authoritative current candidate, including
            // when an earlier certificate for the same helper still exists.
            let Some(candidate)=current_candidate(&self.db,record.input)else{return Ok(false);};
            let Some(disk)=&candidate.disk else{return Ok(false);};
            helpers.insert(key,ContextRow {artifact:None,key:key.clone(),descriptor:CompactDescriptor::new(&candidate.descriptor),disk:CompactIdentity::new(&disk.key)});
        }
        rows.extend(helpers.into_values());
        for row in &mut rows {row.artifact=pages::artifact_for(self.persistence.as_ref().unwrap(),&row.key,&row.descriptor,&row.disk).map(ArtifactRef::Digest);}
        if rows.len()>128000{return Ok(false);}
        let p=self.persistence.as_ref().unwrap();let namespace=format!("{}-contexts-v1",p.headers_namespace);let page_namespace=format!("graph-context-pages-v1-{DISK_STAGE}");
        let mut writes=Vec::new();let mut pages=Vec::new();let mut total=0usize;
        for group in rows.chunks(1024) {
            let bytes=rmp_serde::to_vec(group).map_err(io::Error::other)?;total+=bytes.len();if bytes.len()>4*1024*1024||total>32*1024*1024{return Ok(false);}
            let name=format!("{:x}",Sha256::digest(&bytes));pages.push(name.clone());writes.push((dm_store::Key::new(&page_namespace,name),bytes));
        }
        let head=ContextHead {version:1,proof:proof.clone(),keys:keys_digest(keys)?,pages,count:rows.len()};
        publish_context_head(p,&head,writes)?;
        // Optional reverse inventory is derived from the same durable witness
        // arenas. Publication failure preserves the ordinary restoration path.
        if let Err(error)=self.publish_context_index(&head,&rows,keys.len()) {
            if std::env::var_os("DM_BUILD_TRACE").is_some(){eprintln!("DM_BUILD_TRACE graph context index unavailable: {error}");}
        }
        let ids=self.sealed_query_frontier(&rows)?;
        self.context_candidate_pages=ContextCandidatePages::restore(&head,ids,self.procedure_names.len());
        self.accepted_context=Some(proof.clone());
        self.refresh_range_page_proofs();
        self.flush()?;
        self.finalize_aggregate_projections();
        if std::env::var_os("DM_BUILD_TRACE").is_some(){eprintln!("DM_BUILD_TRACE graph prepared storage: raw_bytes={} stored_bytes={}",self.stats.prepared_payload_raw_bytes,self.stats.prepared_payload_stored_bytes);}
        if std::env::var_os("DM_BUILD_TRACE").is_some() {eprintln!("DM_BUILD_TRACE sealed graph context retained: procedures={} metadata_bytes={}",self.certificates.len(),self.stats.metadata_bytes);}
        Ok(true)
    }
}
