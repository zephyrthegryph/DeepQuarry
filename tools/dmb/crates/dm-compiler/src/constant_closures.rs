//! Typed procedure-constant sites are pure queries over authenticated list
//! payloads. Binding changes resolve their sites anew; unchanged payloads do not
//! need to be hydrated merely to discover that they contain no constants.
use super::*;

const BUDGET: usize = 8 * 1024 * 1024;
const MAX_SITES: usize = 65_536;
#[derive(Default)]
pub(super) struct ConstantClosures {
    packed: Option<dm_store::PackedRecords>,
    resident: HashMap<String, Arc<Vec<(usize, u32, u32)>>>,
    bytes: usize,
}
impl ConstantClosures {
    pub(super) fn open(root: &Path) -> Self {
        let packed = crate::cache_store::open(root.join("declaration-fragments.redb")).ok()
            .and_then(|store|dm_store::PackedRecords::new(store,"constant-list-sites-v3").ok());
        Self {packed,..Default::default()}
    }
    pub(super) fn resident_bytes(&self)->usize {self.bytes}
    pub(super) fn clear(&mut self) {self.resident.clear();self.bytes=0;}
    fn retain(&mut self,key:String,sites:Arc<Vec<(usize,u32,u32)>>) {
        let charge=key.capacity()+sites.capacity()*std::mem::size_of::<(usize,u32,u32)>()+128;
        if charge>BUDGET || self.resident.contains_key(&key) {return;}
        if self.bytes.saturating_add(charge)>BUDGET {self.clear();}
        self.bytes+=charge;self.resident.insert(key,sites);
    }
    fn key(identity:byond_dmb::dmb::ListReferenceIdentity)->String {
        format!("{}:{}:{}:{}",identity.kind as u8,identity.digest,identity.words,identity.width)
    }
    fn decode(bytes:&[u8])->Option<Arc<Vec<(usize,u32,u32)>>> {
        let count=u32::from_le_bytes(bytes.get(..4)?.try_into().ok()?) as usize;
        if count>MAX_SITES || bytes.len()!=4+count*12 {return None;}
        let mut sites=Vec::with_capacity(count);let mut previous=None;
        for row in bytes[4..].chunks_exact(12) {
            let at=u32::from_le_bytes(row[..4].try_into().ok()?) as usize;
            if previous.is_some_and(|previous|at<=previous) {return None;}
            sites.push((at,u32::from_le_bytes(row[4..8].try_into().ok()?),u32::from_le_bytes(row[8..].try_into().ok()?)));previous=Some(at);
        }
        Some(Arc::new(sites))
    }
    fn encode(sites:&[(usize,u32,u32)])->Option<Vec<u8>> {
        if sites.len()>MAX_SITES {return None;}
        let mut bytes=Vec::with_capacity(4+sites.len()*12);
        bytes.extend_from_slice(&(sites.len() as u32).to_le_bytes());
        for &(at,value,tag) in sites {bytes.extend_from_slice(&u32::try_from(at).ok()?.to_le_bytes());bytes.extend_from_slice(&value.to_le_bytes());bytes.extend_from_slice(&tag.to_le_bytes());}
        Some(bytes)
    }
    pub(super) fn resolve<I:AssemblyImage>(&mut self,dmb:&mut I,ids:&[u32],bindings:&HashMap<u32,u32>)->Result<(),String> {
        if bindings.is_empty() {return Ok(());}
        let started=std::time::Instant::now();let mut hits=0;let mut scanned=0;let mut changed=0;
        for window in ids.chunks(1024) {
            let keys:Vec<_>=window.iter().map(|id|dmb.list_reference_identity(*id).map(|identity|identity.map(Self::key))).collect::<Result<_,_>>().map_err(|error|error.to_string())?;
            let missing:Vec<_>=keys.iter().flatten().filter(|key|!self.resident.contains_key(*key)).cloned().collect();
            // Limits are applied before decode. Cache failures simply derive the
            // typed sites again from the authoritative output handle.
            let restored=self.packed.as_ref().and_then(|packed|packed.read_many(&missing,768*1024+4,BUDGET,None).ok());
            if let Some(restored)=restored {for (key,bytes) in missing.into_iter().zip(restored) {if let Some(sites)=bytes.as_deref().and_then(Self::decode) {self.retain(key,sites);}}}
            let mut pending=Vec::new();let mut pending_bytes=0usize;
            for (&id,key) in window.iter().zip(keys) {
                let cached=key.as_ref().and_then(|key|self.resident.get(key)).cloned();
                let sites=if let Some(sites)=cached {hits+=1;sites} else {
                    scanned+=1;let words=dmb.list_words(id).map_err(|error|error.to_string())?;
                    let mut sites=Vec::new();let mut at=0;
                    while at+2<words.len() {let kind=words[at+1]&0xff;if kind==38 {sites.push((at,((words[at+1]>>8)<<16)|words[at+2],words[at+1]));}at+=if kind==42 {4}else{3};}
                    let sites=Arc::new(sites);
                    if let Some(key)=key {
                        if let Some(bytes)=Self::encode(&sites) {
                            if pending_bytes.saturating_add(bytes.len())>BUDGET {if let Some(packed)=&self.packed {let _=packed.write_many(&pending,None);}pending.clear();pending_bytes=0;}
                            pending_bytes+=bytes.len();pending.push((key.clone(),bytes));self.retain(key,Arc::clone(&sites));
                        }
                    }
                    sites
                };
                let edits:Vec<_>=sites.iter().filter_map(|&(at,value,tag)|bindings.get(&value).filter(|&&id|id!=value || (38|((id>>16)<<8))!=tag).map(|&id|(at,value,tag,id))).collect();
                if !edits.is_empty() {
                    let sites=edits.into_iter().map(|(at,old,tag,value)|{
                        // The native tagged word stores upper procedure bits
                        // in its tag. The current slot is the full identity.
                        if tag!=(38|((old>>16)<<8)){return Err("procedure constant tag witness mismatch".to_owned());}
                        Ok(dm_output::wire_relocation::RelocationSite::Tagged {
                            offset:u32::try_from(at+1).map_err(|_|"procedure constant offset overflow")?,
                            tag:38,expected:old,current:value,
                        })
                    }).collect::<Result<Vec<_>,String>>()?;
                    changed+=sites.len();
                    dmb.relocate_list_words(id,sites).map_err(|error|error.to_string())?;
                }
            }
            if !pending.is_empty() {if let Some(packed)=&self.packed {let _=packed.write_many(&pending,None);}}
        }
        if std::env::var_os("DM_BUILD_TRACE").is_some() {eprintln!("DM_BUILD_TRACE procedure constant closures: lists={} summary_hits={} scanned={} writes={} seconds={:.3}",ids.len(),hits,scanned,changed,started.elapsed().as_secs_f64());}
        Ok(())
    }
}
