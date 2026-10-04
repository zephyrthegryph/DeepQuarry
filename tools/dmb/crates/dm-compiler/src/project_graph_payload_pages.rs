//! Bounded physical storage for oversized self-contained prepared envelopes.
//! The memo keeps its full byte SHA; the manifest has a separate HEAD witness.
use super::*;
const CHUNK_BYTES:usize=1024*1024;
const MANIFEST_BYTES:usize=4096;
#[derive(Serialize,Deserialize)]
struct Manifest{version:u8,digest:dm_store::Digest256,length:u32,#[serde(deserialize_with="chunks")] chunks:Vec<dm_store::Digest256>}
fn chunks<'de,D:serde::Deserializer<'de>>(d:D)->Result<Vec<dm_store::Digest256>,D::Error>{
    struct Visitor;
    impl<'de> serde::de::Visitor<'de> for Visitor{type Value=Vec<dm_store::Digest256>;
        fn expecting(&self,f:&mut std::fmt::Formatter)->std::fmt::Result{f.write_str("at most32 payload chunks")}
        fn visit_seq<A:serde::de::SeqAccess<'de>>(self,mut seq:A)->Result<Self::Value,A::Error>{
            if seq.size_hint().is_some_and(|n|n>32){return Err(serde::de::Error::custom("payload chunk count"));}
            let mut out=Vec::new();while let Some(digest)=seq.next_element()?{if out.len()==32{return Err(serde::de::Error::custom("payload chunk count"));}out.push(digest);}Ok(out)
        }
    }d.deserialize_seq(Visitor)
}
pub(super) fn key(p:&Persistence,name:&str)->dm_store::Key{dm_store::Key::new(format!("{}-paged-v1",p.payloads_namespace),name)}
fn chunk_key(p:&Persistence,digest:dm_store::Digest256)->dm_store::Key{dm_store::Key::new(format!("{}-chunks-v1",p.payloads_namespace),crate::content_hash::text(digest.into_bytes()))}
pub(super) fn oversized(key:&dm_store::Key,bytes:&[u8])->bool{bytes.len()+key.namespace.len()+key.name.len()+256>7*1024*1024}
pub(super) struct Published{pub root:dm_store::ReadWitness,pub complete:Vec<dm_store::ReadWitness>}
pub(super) fn publish(p:&Persistence,stage:&dm_store::ProducerStage,name:&str,bytes:&[u8])->io::Result<Published>{
    if bytes.is_empty()||bytes.len()>MAX_PAYLOAD||format!("{:x}",Sha256::digest(bytes))!=name{return Err(io::Error::new(io::ErrorKind::InvalidData,"paged prepared payload identity/extent mismatch"));}
    let mut digests=Vec::new();let mut complete=Vec::new();let mut changes=Vec::new();
    for chunk in bytes.chunks(CHUNK_BYTES){
        let digest=dm_store::Digest256::new(Sha256::digest(chunk).into());let key=chunk_key(p,digest);
        complete.push(context::raw_witness(key.clone(),chunk));digests.push(digest);changes.push(dm_store::Change::Put(key,chunk.to_vec()));
        if changes.len()==6{write_chunks(stage,std::mem::take(&mut changes))?;}
    }
    if !changes.is_empty(){write_chunks(stage,changes)?;}
    let manifest=Manifest{version:1,digest:pages::artifact_digest(name)?,length:bytes.len()as u32,chunks:digests};
    let bytes=rmp_serde::to_vec(&manifest).map_err(io::Error::other)?;
    if bytes.len()>MANIFEST_BYTES{return Err(io::Error::new(io::ErrorKind::InvalidInput,"prepared payload manifest bound"));}
    let key=key(p,name);let root=context::raw_witness(key.clone(),&bytes);
    let edges=BTreeMap::from([(key.clone(),complete.iter().map(|w|w.key.clone()).collect())]);
    context::require_applied(stage.write_named_owned(&[dm_store::Change::Put(key,bytes)],&edges,None)?,"prepared payload manifest publication conflicted")?;
    // Duplicate content chunks share one immutable root and one receipt.
    let complete:BTreeMap<_,_>=complete.into_iter().map(|w|(w.key.clone(),w)).collect();
    let mut complete:Vec<_>=complete.into_values().collect();complete.push(root.clone());
    if std::env::var_os("DM_BUILD_TRACE").is_some(){eprintln!("DM_BUILD_TRACE graph paged payload staged: bytes={} chunks={} immutable_roots={}",manifest.length,manifest.chunks.len(),complete.len());}
    Ok(Published{root,complete})
}
fn write_chunks(stage:&dm_store::ProducerStage,changes:Vec<dm_store::Change>)->io::Result<()>{
    let unique:BTreeMap<_,_>=changes.into_iter().map(|change|match change{dm_store::Change::Put(key,bytes)=>(key,bytes),_=>unreachable!()}).collect();
    let changes:Vec<_>=unique.into_iter().map(|(key,bytes)|dm_store::Change::Put(key,bytes)).collect();
    context::require_applied(stage.write_named_owned(&changes,&BTreeMap::new(),None)?,"prepared payload chunk publication conflicted")
}
pub(super) fn read(p:&Persistence,name:&str)->io::Result<Option<Vec<u8>>>{
    let batch=p.store.read_many_bounded(&[key(p,name)],MANIFEST_BYTES,MANIFEST_BYTES,None)?;
    let Some(bytes)=batch.values.into_iter().next().flatten()else{return Ok(None)};
    let manifest:Manifest=rmp_serde::from_slice(&bytes).map_err(io::Error::other)?;
    let length=manifest.length as usize;
    if manifest.version!=1||manifest.digest!=pages::artifact_digest(name)?||length==0||length>MAX_PAYLOAD||manifest.chunks.len()!=length.div_ceil(CHUNK_BYTES){return Err(io::Error::new(io::ErrorKind::InvalidData,"prepared payload manifest shape/identity mismatch"));}
    let mut output=Vec::with_capacity(length);
    for group in manifest.chunks.chunks(6){
        let keys:Vec<_>=group.iter().map(|digest|chunk_key(p,*digest)).collect();
        let batch=p.store.read_many_bounded(&keys,CHUNK_BYTES,7*CHUNK_BYTES,None)?;
        for (digest,bytes) in group.iter().zip(batch.values){
            let bytes=bytes.ok_or_else(||io::Error::new(io::ErrorKind::NotFound,"prepared payload chunk missing"))?;
            if bytes.len()!=CHUNK_BYTES.min(length.saturating_sub(output.len()))||Sha256::digest(&bytes).as_slice()!=digest.as_bytes(){return Err(io::Error::new(io::ErrorKind::InvalidData,"prepared payload chunk identity/extent mismatch"));}
            output.extend_from_slice(&bytes);
        }
    }
    if output.len()!=length||Sha256::digest(&output).as_slice()!=manifest.digest.as_bytes(){return Err(io::Error::new(io::ErrorKind::InvalidData,"prepared payload full byte identity mismatch"));}
    if std::env::var_os("DM_BUILD_TRACE").is_some(){eprintln!("DM_BUILD_TRACE graph paged payload demand: bytes={} chunks={}",output.len(),manifest.chunks.len());}
    Ok(Some(output))
}
