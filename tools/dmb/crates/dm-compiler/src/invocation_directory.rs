//! Addressed immutable invocation outputs. Ordinals retain authored source order;
//! callers restore projected headers or full semantic plans in bounded windows.
use super::*;
use dm_store::PackedRecords;
const ROWS:usize=128;
const WINDOW:usize=1024;
const PAGE_BYTES:usize=8*1024*1024;
#[derive(Clone,Serialize,Deserialize)]
pub(in crate::bootstrap) struct InvocationHeader {
    pub path:String,
    pub params:Vec<ParsedParameter>,
    pub metadata:Arc<ProcMetadata>,
    pub frame_digest:String,
    pub static_ids:HashMap<String,u32>,
    pub declaration_identity:String,
}
impl From<&InvocationPlan> for InvocationHeader {
    fn from(plan:&InvocationPlan)->Self {Self {path:plan.path.clone(),params:plan.params.clone(),metadata:Arc::clone(&plan.metadata),frame_digest:plan.frame_digest.clone(),static_ids:plan.static_ids.clone(),declaration_identity:plan.declaration_identity.clone()}}
}
#[derive(Clone,Serialize,Deserialize)]
struct Page {start:usize,len:usize,headers:String,plans:String}
#[derive(Clone,Serialize,Deserialize)]
struct Manifest {version:u32,count:usize,pages:Vec<Page>}
pub(in crate::bootstrap) struct InvocationDirectory {records:PackedRecords,manifest:Manifest}
fn invalid(message:&str)->std::io::Error {std::io::Error::new(std::io::ErrorKind::InvalidData,message)}
fn encode<T:Serialize+?Sized>(value:&T)->std::io::Result<Vec<u8>> {rmp_serde::to_vec_named(value).map_err(std::io::Error::other)}
fn digest(bytes:&[u8])->String {format!("{:x}",Sha256::digest(bytes))}
impl InvocationDirectory {
    fn records(root:&Path)->std::io::Result<PackedRecords> {PackedRecords::new(Store::open(root.join("declaration-fragments.redb"))?,format!("addressed-invocations-v1-{}",env!("DM_EMISSION_FINGERPRINT")))}
    /// Publish projected and full outputs together before their manifest. Failed
    /// publication leaves unreachable immutable pages, never an incomplete view.
    pub(in crate::bootstrap) fn publish(root:&Path,key:&str,plans:&[InvocationPlan])->std::io::Result<Self> {
        let records=Self::records(root)?;let mut pages=Vec::new();let mut pending=Vec::new();let mut pending_bytes=0;
        for (ordinal,rows) in plans.chunks(ROWS).enumerate() {
            let headers:Vec<_>=rows.iter().map(InvocationHeader::from).collect();
            let header_bytes=encode(&headers)?;let plan_bytes=encode(rows)?;
            if header_bytes.len()>PAGE_BYTES||plan_bytes.len()>PAGE_BYTES {return Err(invalid("invocation page exceeds byte bound"));}
            let header_name=format!("headers:{}",digest(&header_bytes));let plan_name=format!("plans:{}",digest(&plan_bytes));
            if pending_bytes+header_bytes.len()+plan_bytes.len()>PAGE_BYTES&&!pending.is_empty() {publish_records(&records,&pending)?;pending.clear();pending_bytes=0;}
            pending_bytes+=header_bytes.len()+plan_bytes.len();pending.push((header_name.clone(),header_bytes));pending.push((plan_name.clone(),plan_bytes));
            pages.push(Page {start:ordinal*ROWS,len:rows.len(),headers:header_name,plans:plan_name});
        }
        if !pending.is_empty(){publish_records(&records,&pending)?;}
        let manifest=Manifest {version:1,count:plans.len(),pages};
        publish_records(&records,&[(format!("manifest:{key}"),encode(&manifest)?)])?;
        Ok(Self {records,manifest})
    }
    pub(in crate::bootstrap) fn open(root:&Path,key:&str)->std::io::Result<Option<Self>> {
        let records=Self::records(root)?;let mut rows=records.read_many(&[format!("manifest:{key}")],2*1024*1024,2*1024*1024,None)?;
        let Some(bytes)=rows.pop().flatten()else{return Ok(None);};
        let manifest:Manifest=rmp_serde::from_slice(&bytes).map_err(std::io::Error::other)?;
        if manifest.version!=1||manifest.count>2_000_000 {return Err(invalid("invocation manifest schema/count"));}
        let mut cursor=0;for page in &manifest.pages {if page.start!=cursor||page.len==0||page.len>ROWS||!valid_name(&page.headers,"headers:")||!valid_name(&page.plans,"plans:"){return Err(invalid("invocation manifest page"));}cursor+=page.len;}
        if cursor!=manifest.count {return Err(invalid("invocation manifest extent"));}
        Ok(Some(Self {records,manifest}))
    }
    pub(in crate::bootstrap) fn len(&self)->usize {self.manifest.count}
    pub(in crate::bootstrap) fn header_range(&self,start:usize,end:usize)->std::io::Result<Vec<InvocationHeader>> {self.range(start,end,true)}
    pub(in crate::bootstrap) fn plan_range(&self,start:usize,end:usize)->std::io::Result<Vec<InvocationPlan>> {self.range(start,end,false)}
    pub(in crate::bootstrap) fn plan(&self,index:usize)->std::io::Result<InvocationPlan> {self.plan_range(index,index.checked_add(1).ok_or_else(||invalid("invocation index overflow"))?)?.pop().ok_or_else(||invalid("invocation plan missing"))}
    fn range<T:serde::de::DeserializeOwned+Clone>(&self,start:usize,end:usize,headers:bool)->std::io::Result<Vec<T>> {
        if start>end||end>self.len()||end-start>WINDOW {return Err(std::io::Error::new(std::io::ErrorKind::InvalidInput,"invocation restore window"));}
        let mut result=Vec::with_capacity(end-start);
        // Consume one immutable page at a time: an oversized neighbor cannot
        // force whole-directory restoration or unbounded decoded retention.
        for page in self.manifest.pages.iter().skip(start/ROWS).take_while(|page|page.start<end) {
            let name=if headers {&page.headers}else{&page.plans};
            let mut values=self.records.read_many(&[name.clone()],PAGE_BYTES,PAGE_BYTES,None)?;
            let bytes=values.pop().flatten().ok_or_else(||invalid("invocation immutable page missing"))?;
            if name.split_once(':').map(|(_,hash)|hash)!=Some(digest(&bytes).as_str()) {return Err(invalid("invocation immutable page checksum"));}
            let rows:Vec<T>=rmp_serde::from_slice(&bytes).map_err(std::io::Error::other)?;
            if rows.len()!=page.len {return Err(invalid("invocation page row extent"));}
            let left=start.saturating_sub(page.start);let right=(end-page.start).min(page.len);
            result.extend_from_slice(&rows[left..right]);
        }
        if result.len()!=end-start {return Err(invalid("invocation restore incomplete"));}Ok(result)
    }
    pub(in crate::bootstrap) fn resident_bytes(&self)->usize {self.manifest.pages.capacity()*std::mem::size_of::<Page>()+self.manifest.pages.iter().map(|page|page.headers.capacity()+page.plans.capacity()).sum::<usize>()+self.records.retained_index_bytes()}
    pub(in crate::bootstrap) fn trim(&self){self.records.clear_index_cache();}
}
fn valid_name(name:&str,prefix:&str)->bool {name.strip_prefix(prefix).is_some_and(|hash|hash.len()==64&&hash.bytes().all(|byte|byte.is_ascii_hexdigit()))}

fn publish_records(records:&PackedRecords,rows:&[(String,Vec<u8>)])->std::io::Result<()> {
    match records.write_many(rows,None)? {
        dm_store::Commit::Applied=>Ok(()),
        dm_store::Commit::Conflict=>Err(std::io::Error::new(std::io::ErrorKind::WouldBlock,"invocation directory publication conflicted")),
    }
}
