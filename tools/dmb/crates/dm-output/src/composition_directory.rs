//! Disk-backed structural composition, using the linker's existing witnesses.
//! This index authorizes no semantic reuse: callers still use ObjectWitness and
//! the authoritative dependency graph. Physical prefixes must remain exact.
use crate::object_directory::{AllocationCounts,LinkedObject,ObjectWitness,OrderedDirectory};
use dm_store::{Digest256,Key,Store};
use serde::{Deserialize,Serialize};
use sha2::{Digest,Sha256};
use std::{collections::{BTreeMap,BTreeSet},io,io::Write,ops::Range,sync::{Arc,Mutex}};
const LEAF:usize=64;
const FANOUT:usize=32;
const PAGE_BYTES:usize=1024*1024;
const MAX_OBJECTS:usize=1_000_000;
const MAX_DEPTH:u8=16;
const ORDER_BYTES:usize=16*1024*1024;
const NODE_NAMESPACE:&str="ordered-composition-nodes-v2";
fn invalid(message:&'static str)->io::Error{io::Error::new(io::ErrorKind::InvalidData,message)}
#[derive(Clone,Debug,Eq,PartialEq,Serialize,Deserialize)]
pub struct PrefixSummary {pub objects:usize,pub start:AllocationCounts,pub end:AllocationCounts}
impl PrefixSummary {
    fn valid(&self)->bool{self.objects>0&&self.objects<=MAX_OBJECTS&&self.end.strings>=self.start.strings&&self.end.variables>=self.start.variables&&self.end.lists>=self.start.lists&&self.end.procedures>=self.start.procedures&&self.end.references>=self.start.references&&self.end.instances>=self.start.instances}
    /// Observed physical counts, including reserved slots. These are not a
    /// relocatable allocation function: rebase through the existing recipes.
    pub fn observed_delta(&self)->Option<AllocationCounts>{Some(AllocationCounts{strings:self.end.strings.checked_sub(self.start.strings)?,variables:self.end.variables.checked_sub(self.start.variables)?,lists:self.end.lists.checked_sub(self.start.lists)?,procedures:self.end.procedures.checked_sub(self.start.procedures)?,references:self.end.references.checked_sub(self.start.references)?,instances:self.end.instances.checked_sub(self.start.instances)?})}
}
#[derive(Clone,Debug,Eq,PartialEq,Serialize,Deserialize)]
struct NodeRef {identity:Digest256,depth:u8,summary:PrefixSummary}
#[derive(Serialize,Deserialize)]
enum Node {Leaf(#[serde(deserialize_with="decode_leaf")] Vec<LinkedObject>),Branch(#[serde(deserialize_with="decode_children")] Vec<NodeRef>)}
fn bounded<'de,D,T,const N:usize>(deserializer:D)->Result<Vec<T>,D::Error> where D:serde::Deserializer<'de>,T:Deserialize<'de>{
    struct Items<T,const N:usize>(std::marker::PhantomData<T>);
    impl<'de,T:Deserialize<'de>,const N:usize> serde::de::Visitor<'de> for Items<T,N>{type Value=Vec<T>;
        fn expecting(&self,f:&mut std::fmt::Formatter)->std::fmt::Result{write!(f,"at most {N} composition entries")}
        fn visit_seq<A:serde::de::SeqAccess<'de>>(self,mut seq:A)->Result<Vec<T>,A::Error>{let mut rows=Vec::with_capacity(seq.size_hint().unwrap_or(0).min(N));while let Some(row)=seq.next_element()?{if rows.len()>=N{return Err(serde::de::Error::custom("composition node count exceeds bound"));}rows.push(row);}Ok(rows)}
    }deserializer.deserialize_seq(Items::<T,N>(std::marker::PhantomData))
}
fn decode_leaf<'de,D:serde::Deserializer<'de>>(deserializer:D)->Result<Vec<LinkedObject>,D::Error>{bounded::<D,LinkedObject,LEAF>(deserializer)}
fn decode_children<'de,D:serde::Deserializer<'de>>(deserializer:D)->Result<Vec<NodeRef>,D::Error>{bounded::<D,NodeRef,FANOUT>(deserializer)}
struct PageSink(Vec<u8>);
impl Write for PageSink {
    fn write(&mut self,bytes:&[u8])->io::Result<usize>{if self.0.len().saturating_add(bytes.len())>PAGE_BYTES{return Err(invalid("composition page encoding exceeds bound"));}self.0.extend_from_slice(bytes);Ok(bytes.len())}
    fn flush(&mut self)->io::Result<()>{Ok(())}
}
fn encode(value:&impl Serialize)->io::Result<Vec<u8>>{let mut sink=PageSink(Vec::new());rmp_serde::encode::write(&mut sink,value).map_err(io::Error::other)?;Ok(sink.0)}
#[derive(Clone,Serialize,Deserialize)]
struct RootRecord {version:u8,node:Option<NodeRef>,order:Digest256}
/// Constructed only from publication or an authenticated persisted root.
#[derive(Clone)]
pub struct CompositionRoot {identity:Digest256,record:RootRecord,pin:dm_store::RootPin}
impl CompositionRoot {
    pub fn identity(&self)->Digest256{self.identity}
    pub fn len(&self)->usize{self.record.node.as_ref().map_or(0,|node|node.summary.objects)}
    pub fn is_empty(&self)->bool{self.len()==0}
    pub fn summary(&self)->Option<&PrefixSummary>{self.record.node.as_ref().map(|node|&node.summary)}
    pub fn retained_pin_bytes(&self)->usize{self.pin.retained_bytes()}
}
/// The caller already owns these ordered keys from its authoritative graph.
/// They certify only structural order; no body/lookup proof is duplicated here.
pub struct OrderSplice<'a> {pub previous:&'a [&'a str],pub current:&'a [&'a str]}
#[derive(Clone)]
pub struct CompositionDirectory {store:Store,nodes:dm_store::PackedRecords,pending:Arc<Mutex<Publication>>}
#[derive(Default)]
struct Publication {objects:BTreeMap<Digest256,Vec<u8>>,dependencies:BTreeMap<Digest256,Vec<Key>>,stage:Option<dm_store::ProducerStage>,bytes:usize}
fn identity(bytes:&[u8])->Digest256{Digest256::new(Sha256::digest(bytes).into())}
fn node_name(sha:Digest256)->String{const HEX:&[u8;16]=b"0123456789abcdef";let mut name=String::with_capacity(64);for &byte in sha.as_bytes(){name.push(HEX[(byte>>4)as usize]as char);name.push(HEX[(byte&15)as usize]as char);}name}
fn order_identity(keys:&[&str])->io::Result<Digest256>{
    if keys.len()>MAX_OBJECTS{return Err(invalid("composition order count exceeds bound"));}
    let mut hash=Sha256::new();hash.update(b"ordered-composition-keys-v1");let mut bytes=0usize;let mut seen=BTreeSet::new();
    for &value in keys{bytes=bytes.checked_add(value.len()).ok_or_else(||invalid("composition key bytes overflow"))?;if bytes>ORDER_BYTES||value.is_empty()||!seen.insert(value){return Err(invalid("composition keys duplicate or exceed bound"));}hash.update((value.len() as u64).to_le_bytes());hash.update(value.as_bytes());}
    Ok(Digest256::new(hash.finalize().into()))
}
fn join(summaries:impl IntoIterator<Item=PrefixSummary>)->io::Result<PrefixSummary>{
    let mut summaries=summaries.into_iter();let mut result=summaries.next().ok_or_else(||invalid("empty composition node"))?;if !result.valid(){return Err(invalid("composition summary invalid"));}
    for next in summaries{if !next.valid()||result.end!=next.start{return Err(invalid("composition prefix changed; rebase existing range recipes first"));}result.objects=result.objects.checked_add(next.objects).ok_or_else(||invalid("composition object count overflow"))?;result.end=next.end;}
    if result.objects>MAX_OBJECTS{return Err(invalid("composition object count exceeds bound"));}Ok(result)
}
impl CompositionDirectory {
    pub fn new(store:Store)->Self{Self{nodes:dm_store::PackedRecords::new(store.clone(),NODE_NAMESPACE).expect("constant composition namespace"),store,pending:Arc::new(Mutex::new(Publication::default()))}}
    /// The producer checkpoint owns this named root and its recorded node DAG.
    pub fn root_locator(&self,root:&CompositionRoot)->Key{root.pin.root().clone()}
    fn pin_root(&self,sha:Digest256)->io::Result<dm_store::RootPin>{
        let key=self.nodes.locator_key(&node_name(sha));let batch=self.store.read_many_bounded(&[key],4096,4096,None)?;
        let witness=batch.witnesses.first().ok_or_else(||invalid("composition root witness missing"))?;
        let pin=self.store.pin_named_root(witness,None)?;
        // Pin first, then verify the addressed value again: a concurrent root
        // retirement or locator replacement cannot release its old children
        // between authenticated restoration and this reader's lifetime.
        let _:RootRecord=self.read(sha)?;Ok(pin)
    }
    pub fn resident_bytes(&self)->usize{let pending=self.pending.lock().unwrap_or_else(|error|error.into_inner());pending.bytes+pending.stage.as_ref().map_or(0,dm_store::ProducerStage::retained_bytes)}
    fn flush(&self,pending:&mut Publication)->io::Result<()>{
        if pending.objects.is_empty(){return Ok(());}
        let objects:Vec<_>=pending.objects.iter().map(|(sha,bytes)|(node_name(*sha),bytes.clone())).collect();
        let dependencies=pending.dependencies.iter().map(|(sha,children)|(self.nodes.locator_key(&node_name(*sha)),children.clone())).collect();
        if pending.stage.is_none(){pending.stage=Some(self.store.begin_producer_stage(None)?);}
        if !matches!(self.nodes.write_many_owned(&objects,&dependencies,pending.stage.as_ref().unwrap(),None)?,dm_store::Commit::Applied){return Err(invalid("composition publication conflict"));}
        pending.objects.clear();pending.dependencies.clear();pending.bytes=0;Ok(())
    }
    fn finish_stage(&self)->io::Result<()>{
        let stage=self.pending.lock().map_err(|_|invalid("composition publication lock poisoned"))?.stage.take();
        let Some(stage)=stage else{return Ok(());};
        for group in stage.members().chunks(512){
            let batch=self.store.read_many_bounded(group,4096,2*1024*1024,None)?;
            if batch.values.iter().any(Option::is_none){return Err(invalid("composition staged node disappeared"));}
            if !matches!(self.store.mark_retirable_roots(&batch.witnesses,None)?,dm_store::Commit::Applied){return Err(invalid("composition eligibility publication conflicted"));}
        }
        // Complete root pins/checkpoints now own the graph. Releasing this
        // producer stage makes only unreachable intermediate nodes collectible.
        drop(stage);Ok(())
    }
    fn publish(&self,bytes:&[u8],children:&[Digest256])->io::Result<Digest256>{
        if bytes.len()>PAGE_BYTES||children.len()>FANOUT{return Err(invalid("composition publication exceeds bound"));}
        self.retain_children(children)?;
        let mut migration_bytes=0usize;for child in children{self.ensure_node(*child,0,&mut migration_bytes)?;}
        self.stage(bytes,children)
    }
    fn retain_children(&self,children:&[Digest256])->io::Result<()>{
        let (keys,stage)={let mut pending=self.pending.lock().map_err(|_|invalid("composition publication lock poisoned"))?;
            let keys=children.iter().filter(|sha|!pending.objects.contains_key(*sha)).map(|sha|self.nodes.locator_key(&node_name(*sha))).filter(|key|pending.stage.as_ref().is_none_or(|stage|!stage.owns(key))).collect::<Vec<_>>();
            if keys.is_empty(){return Ok(());}
            if pending.stage.is_none(){pending.stage=Some(self.store.begin_producer_stage(None)?);}(keys,pending.stage.as_ref().unwrap().clone())};
        let batch=self.store.read_many_bounded(&keys,4096,128*1024,None)?;
        let witnesses=batch.witnesses.into_iter().zip(batch.values).filter_map(|(witness,value)|value.map(|_|witness)).collect::<Vec<_>>();
        if !witnesses.is_empty()&&!matches!(stage.retain_named(&witnesses,None)?,dm_store::Commit::Applied){return Err(invalid("composition child ownership changed"));}Ok(())
    }
    /// One-time upgrade of legacy raw nodes. New nodes always record their exact
    /// child edges. Legacy batch roots remain protected; no ownership is guessed.
    fn ensure_node(&self,sha:Digest256,depth:u8,migration_bytes:&mut usize)->io::Result<()>{
        if depth>MAX_DEPTH{return Err(invalid("composition migration depth exceeds bound"));}
        if self.pending.lock().map_err(|_|invalid("composition publication lock poisoned"))?.objects.contains_key(&sha){return Ok(());}
        let key=node_name(sha);
        if let Some(bytes)=self.nodes.read_many(&[key],PAGE_BYTES,PAGE_BYTES,None)?.pop().flatten(){if identity(&bytes)!=sha{return Err(invalid("composition named node identity mismatch"));}self.retain_children(&[sha])?;if self.pending.lock().map_err(|_|invalid("composition publication lock poisoned"))?.stage.as_ref().is_none_or(|stage|!stage.owns(&self.nodes.locator_key(&node_name(sha)))){return Err(invalid("composition child retired during admission"));}return Ok(());}
        let value=self.store.read_objects(&[sha],PAGE_BYTES,PAGE_BYTES+32,None)?.pop().flatten().ok_or_else(||invalid("composition legacy child missing"))?;
        *migration_bytes=migration_bytes.saturating_add(value.bytes().len()+256);if *migration_bytes>64*1024*1024{return Err(io::Error::new(io::ErrorKind::InvalidInput,"composition legacy migration exceeds64MiB"));}
        let node:Node=rmp_serde::from_slice(value.bytes()).map_err(io::Error::other)?;
        let children=match node{Node::Leaf(_)=>Vec::new(),Node::Branch(children)=>children.into_iter().map(|child|child.identity).collect::<Vec<_>>()};
        self.retain_children(&children)?;
        for child in &children{self.ensure_node(*child,depth+1,migration_bytes)?;}
        self.stage(value.bytes(),&children)?;Ok(())
    }
    fn stage(&self,bytes:&[u8],children:&[Digest256])->io::Result<Digest256>{
        if bytes.len()>PAGE_BYTES||children.len()>FANOUT{return Err(invalid("composition publication exceeds bound"));}
        let sha=identity(bytes);let mut pending=self.pending.lock().map_err(|_|invalid("composition publication lock poisoned"))?;
        let charge=bytes.len()+256+children.len()*256;
        if pending.bytes.saturating_add(charge)>8*1024*1024||pending.objects.len()>=256{self.flush(&mut pending)?;}
        if let Some(previous)=pending.objects.get(&sha){if previous!=bytes{return Err(invalid("composition content identity collision"));}}
        else{pending.objects.insert(sha,bytes.to_vec());pending.dependencies.insert(sha,children.iter().map(|child|self.nodes.locator_key(&node_name(*child))).collect());pending.bytes+=charge;}
        Ok(sha)
    }
    fn read<T:serde::de::DeserializeOwned>(&self,sha:Digest256)->io::Result<T>{
        {let pending=self.pending.lock().map_err(|_|invalid("composition publication lock poisoned"))?;if let Some(bytes)=pending.objects.get(&sha){return rmp_serde::from_slice(bytes).map_err(io::Error::other);}}
        if let Some(bytes)=self.nodes.read_many(&[node_name(sha)],PAGE_BYTES,PAGE_BYTES,None)?.pop().flatten(){if identity(&bytes)!=sha{return Err(invalid("composition named node identity mismatch"));}return rmp_serde::from_slice(&bytes).map_err(io::Error::other);}
        let value=self.store.read_objects(&[sha],PAGE_BYTES,PAGE_BYTES+32,None)?.pop().flatten().ok_or_else(||invalid("composition immutable node missing"))?;rmp_serde::from_slice(value.bytes()).map_err(io::Error::other)
    }
    fn leaf(&self,objects:Vec<LinkedObject>)->io::Result<NodeRef>{
        if objects.is_empty()||objects.len()>LEAF||objects.iter().any(|object|!object.valid_ranges()){return Err(invalid("composition leaf invalid"));}
        let summary=join(objects.iter().map(|object|PrefixSummary{objects:1,start:object.witness.start.clone(),end:object.end.clone()}))?;
        let bytes=encode(&Node::Leaf(objects))?;Ok(NodeRef{identity:self.publish(&bytes,&[])?,depth:0,summary})
    }
    fn branch(&self,children:Vec<NodeRef>)->io::Result<NodeRef>{
        if children.is_empty()||children.len()>FANOUT||children.iter().any(|child|child.depth!=children[0].depth){return Err(invalid("composition child shape invalid"));}
        let depth=children[0].depth.checked_add(1).ok_or_else(||invalid("composition depth overflow"))?;if depth>MAX_DEPTH{return Err(invalid("composition depth exceeds bound"));}
        let summary=join(children.iter().map(|child|child.summary.clone()))?;let dependencies:Vec<_>=children.iter().map(|child|child.identity).collect();
        let bytes=encode(&Node::Branch(children))?;Ok(NodeRef{identity:self.publish(&bytes,&dependencies)?,depth,summary})
    }
    fn node(&self,reference:&NodeRef)->io::Result<Node>{
        if reference.depth>MAX_DEPTH||!reference.summary.valid(){return Err(invalid("composition reference invalid"));}
        let node:Node=self.read(reference.identity)?;
        let actual=match &node{
            Node::Leaf(objects)=>{if reference.depth!=0||objects.is_empty()||objects.len()>LEAF||objects.iter().any(|object|!object.valid_ranges()){return Err(invalid("composition leaf shape invalid"));}join(objects.iter().map(|object|PrefixSummary{objects:1,start:object.witness.start.clone(),end:object.end.clone()}))?},
            Node::Branch(children)=>{if reference.depth==0||children.is_empty()||children.len()>FANOUT||children.iter().any(|child|child.depth.checked_add(1)!=Some(reference.depth)){return Err(invalid("composition branch shape invalid"));}join(children.iter().map(|child|child.summary.clone()))?},
        };
        if actual!=reference.summary{return Err(invalid("composition node summary mismatch"));}Ok(node)
    }
    fn seal(&self,node:Option<NodeRef>,order:Digest256)->io::Result<CompositionRoot>{
        let record=RootRecord{version:1,node,order};let children:Vec<_>=record.node.iter().map(|node|node.identity).collect();let bytes=encode(&record)?;
        let identity=self.publish(&bytes,&children)?;let mut pending=self.pending.lock().map_err(|_|invalid("composition publication lock poisoned"))?;self.flush(&mut pending)?;drop(pending);
        let root=CompositionRoot{pin:self.pin_root(identity)?,identity,record};self.finish_stage()?;Ok(root)
    }
    pub fn restore(&self,sha:Digest256)->io::Result<CompositionRoot>{
        let record:RootRecord=self.read(sha)?;if record.version!=1{return Err(invalid("composition root version unsupported"));}if let Some(node)=&record.node{self.node(node)?;}
        let bytes=encode(&record)?;let children:Vec<_>=record.node.iter().map(|node|node.identity).collect();if self.publish(&bytes,&children)?!=sha{return Err(invalid("composition restored root identity mismatch"));}let mut pending=self.pending.lock().map_err(|_|invalid("composition publication lock poisoned"))?;self.flush(&mut pending)?;drop(pending);let root=CompositionRoot{pin:self.pin_root(sha)?,identity:sha,record};self.finish_stage()?;Ok(root)
    }
    pub fn build(&self,directory:&OrderedDirectory)->io::Result<CompositionRoot>{
        if directory.objects.len()>MAX_OBJECTS||!directory.validate(){return Err(invalid("composition ordered directory invalid"));}
        let keys:Vec<_>=directory.objects.iter().map(|object|object.key.as_str()).collect();let order=order_identity(&keys)?;
        let mut nodes=Vec::new();for objects in directory.objects.chunks(LEAF){nodes.push(self.leaf(objects.to_vec())?);}
        while nodes.len()>1{let mut next=Vec::with_capacity(nodes.len().div_ceil(FANOUT));for children in nodes.chunks(FANOUT){next.push(self.branch(children.to_vec())?);}nodes=next;}
        self.seal(nodes.pop(),order)
    }
    pub fn object_at(&self,root:&CompositionRoot,mut ordinal:usize)->io::Result<LinkedObject>{
        if ordinal>=root.len(){return Err(invalid("composition ordinal out of bounds"));}let mut reference=root.record.node.clone().ok_or_else(||invalid("composition root empty"))?;
        loop{match self.node(&reference)?{Node::Leaf(objects)=>return objects.get(ordinal).cloned().ok_or_else(||invalid("composition leaf ordinal missing")),Node::Branch(children)=>{let mut found=None;for child in children{if ordinal<child.summary.objects{found=Some(child);break;}ordinal-=child.summary.objects;}reference=found.ok_or_else(||invalid("composition child ordinal missing"))?;}}}
    }
    pub fn reusable_at(&self,root:&CompositionRoot,ordinal:usize,current:&ObjectWitness)->io::Result<Option<LinkedObject>>{let object=self.object_at(root,ordinal)?;Ok(object.reusable(current).then_some(object))}
    /// Stream bounded leaf slices. The callback must not retain an unbounded
    /// inventory; the directory itself retains no decoded page cache.
    pub fn visit_range(&self,root:&CompositionRoot,range:Range<usize>,mut visit:impl FnMut(usize,&[LinkedObject])->io::Result<()>)->io::Result<()>{
        if range.start>range.end||range.end>root.len(){return Err(invalid("composition visit range invalid"));}
        if range.is_empty(){return Ok(());}
        fn walk(directory:&CompositionDirectory,node:&NodeRef,base:usize,range:&Range<usize>,visit:&mut impl FnMut(usize,&[LinkedObject])->io::Result<()>)->io::Result<()>{
            if range.end<=base||range.start>=base+node.summary.objects{return Ok(());}
            match directory.node(node)?{
                Node::Leaf(objects)=>{let start=range.start.saturating_sub(base).min(objects.len());let end=range.end.saturating_sub(base).min(objects.len());visit(base+start,&objects[start..end])},
                Node::Branch(children)=>{let mut offset=base;for child in children{walk(directory,&child,offset,range,visit)?;offset+=child.summary.objects;}Ok(())},
            }
        }
        if let Some(node)=&root.record.node{walk(self,node,0,&range,&mut visit)?;}Ok(())
    }
    fn rewrite(&self,reference:&NodeRef,range:Range<usize>,replacement:&mut Option<&[LinkedObject]>)->io::Result<Vec<NodeRef>>{
        if range.start==0&&range.end==reference.summary.objects&&replacement.is_none(){return Ok(Vec::new());}
        match self.node(reference)?{
            Node::Leaf(objects)=>{let mut values=Vec::with_capacity(LEAF*3);values.extend_from_slice(&objects[..range.start]);if let Some(additions)=replacement.take(){values.extend_from_slice(additions);}values.extend_from_slice(&objects[range.end..]);values.chunks(LEAF).map(|objects|self.leaf(objects.to_vec())).collect()},
            Node::Branch(children)=>{let mut next=Vec::with_capacity(FANOUT+2);let mut offset=0usize;for child in children{let end=offset+child.summary.objects;let removes=range.start<end&&range.end>offset;let inserts=replacement.is_some()&&range.start>=offset&&range.start<=end;if removes||inserts{next.extend(self.rewrite(&child,range.start.saturating_sub(offset).min(child.summary.objects)..range.end.saturating_sub(offset).min(child.summary.objects),replacement)?);}else{next.push(child);}offset=end;}next.chunks(FANOUT).map(|children|self.branch(children.to_vec())).collect()},
        }
    }
    fn splice_checked(&self,root:&CompositionRoot,range:Range<usize>,replacement:&[LinkedObject],order:Digest256)->io::Result<CompositionRoot>{
        if range.start>range.end||range.end>root.len()||replacement.len()>LEAF||root.len()-range.len()+replacement.len()>MAX_OBJECTS{return Err(invalid("composition splice exceeds bound"));}
        let mut additions=Some(replacement);let mut nodes=if let Some(node)=&root.record.node{self.rewrite(node,range,&mut additions)?}else{additions.take();replacement.chunks(LEAF).map(|objects|self.leaf(objects.to_vec())).collect::<io::Result<Vec<_>>>()?};
        if additions.is_some(){return Err(invalid("composition replacement not consumed"));}
        while nodes.len()>1{let mut next=Vec::new();for children in nodes.chunks(FANOUT){next.push(self.branch(children.to_vec())?);}nodes=next;}
        let mut node=nodes.pop();while let Some(reference)=&node{if reference.depth==0{break;}match self.node(reference)?{Node::Branch(children) if children.len()==1=>node=children.into_iter().next(),_=>break,}}
        self.seal(node,order)
    }
    /// Same ordered identities: only boundary paths and replacement pages load.
    pub fn replace(&self,root:&CompositionRoot,range:Range<usize>,replacement:&[LinkedObject])->io::Result<CompositionRoot>{
        if range.start>range.end||range.end>root.len()||range.len()!=replacement.len()||replacement.len()>LEAF{return Err(invalid("composition replacement shape invalid"));}
        if replacement.is_empty(){return Ok(root.clone());}
        for (offset,object) in replacement.iter().enumerate(){if self.object_at(root,range.start+offset)?.key!=object.key{return Err(invalid("composition replacement changes ordered identity"));}}
        self.splice_checked(root,range,replacement,root.record.order)
    }
    /// Structural edits reuse the caller's exact previous/current order lists.
    /// Unchanged nodes are retained; shifted physical prefixes must be supplied
    /// already rebased by existing typed recipes, never silently reassigned.
    pub fn splice(&self,root:&CompositionRoot,range:Range<usize>,replacement:&[LinkedObject],order:OrderSplice<'_>)->io::Result<CompositionRoot>{
        if range.start>range.end||range.end>root.len()||order.previous.len()!=root.len()||order_identity(order.previous)?!=root.record.order||replacement.len()>LEAF{return Err(invalid("composition previous order witness invalid"));}
        let expected=root.len()-range.len()+replacement.len();if order.current.len()!=expected||order.current[..range.start]!=order.previous[..range.start]||order.current[range.start+replacement.len()..]!=order.previous[range.end..]||!replacement.iter().map(|object|object.key.as_str()).eq(order.current[range.start..range.start+replacement.len()].iter().copied()){return Err(invalid("composition splice order differs outside replacement"));}
        let current=order_identity(order.current)?;self.splice_checked(root,range,replacement,current)
    }
}
