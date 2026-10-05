//! Expansion readsets compose immutable child receipts instead of replaying
//! every transitive path into every ancestor recorder. Flattening occurs only
//! for a bounded newly produced legacy unit or the public project boundary.
use super::{normalize, Arc, BTreeMap, BTreeSet, Path, PathBuf, Sha256, Digest};

#[derive(Clone)]
pub(super) enum ReadRoot {
    Source(PathBuf, [u8; 32]),
    Child { base: Arc<PathBuf>, relative: Arc<BTreeMap<PathBuf, [u8; 32]>> },
    Node(Arc<ReadNode>),
    Result(Arc<super::child_results::ChildResult>),
}
pub(super) struct ReadNode {pub identity:[u8;32],roots:Vec<ReadRoot>,pub charge:usize}
impl ReadNode{
    pub fn parts(&self)->impl Iterator<Item=ReadPart<'_>>{self.roots.iter().map(|root|match root{ReadRoot::Source(path,digest)=>ReadPart::Source(path,*digest),ReadRoot::Child{base,relative}=>ReadPart::Legacy(base,relative),ReadRoot::Node(node)=>ReadPart::Child(node),ReadRoot::Result(result)=>ReadPart::Result(result)})}
    pub fn flatten(&self,base:&Path,limit:usize)->Option<BTreeMap<PathBuf,[u8;32]>>{DependencyReads{roots:self.roots.clone()}.bounded_since(0,base,limit)}
    /// Compare complete observed source content, never runtime result-slot IDs.
    /// Both temporary inventories together stay within four MiB; pressure or
    /// conflicting observations decline the optional no-op optimization.
    pub fn same_sources(&self,other:&Self)->bool{
        fn inventory(node:&ReadNode)->Option<BTreeMap<PathBuf,[u8;32]>>{
            let mut rows=BTreeMap::new();let mut bytes=0usize;let mut observations=0usize;
            for root in &node.roots{
                if visit(root,0,&mut |path,digest|{
                    observations=observations.saturating_add(1);
                    if observations>32768{return Err("source comparison work bound".into());}
                    if let Some(old)=rows.get(&path){return if *old==digest{Ok(())}else{Err("conflicting source observations".into())};}
                    let charge=path.as_os_str().len().saturating_mul(2).saturating_add(256);
                    bytes=bytes.saturating_add(charge);
                    if rows.len()>=8192||bytes>2*1024*1024{return Err("source comparison bound".into());}
                    rows.insert(path,digest);Ok(())
                }).is_err(){return None;}
            }Some(rows)
        }
        let Some(left)=inventory(self)else{return false;};
        let Some(right)=inventory(other)else{return false;};left==right
    }

}
pub(super) enum ReadPart<'a>{Source(&'a Path,[u8;32]),Legacy(&'a Path,&'a BTreeMap<PathBuf,[u8;32]>),Child(&'a Arc<ReadNode>),Result(&'a Arc<super::child_results::ChildResult>)}
fn visit(root:&ReadRoot,depth:usize,add:&mut dyn FnMut(PathBuf,[u8;32])->Result<(),String>)->Result<(),String>{
    if depth>256{return Err("include dependency composition depth exceeded".into());}
    match root{ReadRoot::Source(path,digest)=>add(path.clone(),*digest),ReadRoot::Child{base,relative}=>{for(path,digest)in relative.iter(){add(normalize(base.join(path)),*digest)?;}Ok(())},ReadRoot::Node(node)=>{for child in &node.roots{visit(child,depth+1,add)?;}Ok(())},ReadRoot::Result(result)=>{for child in &result.current().roots{visit(child,depth+1,add)?;}Ok(())}}
}
#[derive(Default)]
pub(super) struct DependencyReads { roots: Vec<ReadRoot> }
impl DependencyReads {
    pub fn push(&mut self, (path, digest): (PathBuf, [u8; 32])) {
        self.roots.push(ReadRoot::Source(path, digest));
    }
    pub fn child(&mut self, base: Arc<PathBuf>, relative: Arc<BTreeMap<PathBuf, [u8; 32]>>) {
        self.roots.push(ReadRoot::Child { base, relative });
    }
    pub fn node(&mut self,node:Arc<ReadNode>){self.roots.push(ReadRoot::Node(node));}
    pub fn collapse_since(&mut self,start:usize,node:Arc<ReadNode>){self.roots.truncate(start);self.node(node);}
    pub fn composed_since(&self,start:usize)->Arc<ReadNode>{
        Self::compose(self.roots[start..].to_vec())
    }
    pub fn compose(roots:Vec<ReadRoot>)->Arc<ReadNode>{
        let mut hash=Sha256::new();hash.update(b"recorded-include-readset-tree-v1");
        let mut charge=128+roots.capacity()*std::mem::size_of::<ReadRoot>();
        for root in &roots{match root{
            ReadRoot::Source(path,digest)=>{hash.update([0]);let path=path.to_string_lossy();hash.update((path.len()as u64).to_le_bytes());hash.update(path.as_bytes());hash.update(digest);charge+=path.len()*2;},
            ReadRoot::Child{base,relative}=>{hash.update([1]);let name=base.to_string_lossy();hash.update((name.len()as u64).to_le_bytes());hash.update(name.as_bytes());hash.update(super::include_queries::dependency_identity(relative));charge+=base.as_os_str().len()*2+relative.keys().map(|path|path.as_os_str().len()*2+128).sum::<usize>();},
            ReadRoot::Node(node)=>{hash.update([2]);hash.update(node.identity);charge=charge.saturating_add(node.charge);}
            ReadRoot::Result(result)=>{hash.update([3]);hash.update(result.key);hash.update(result.effect);charge=charge.saturating_add(256+result.current().charge);}
        }}
        Arc::new(ReadNode{identity:hash.finalize().into(),roots,charge})
    }
    pub fn len(&self) -> usize { self.roots.len() }
    pub fn bounded_since(&self, start: usize, base: &Path, limit: usize) -> Option<BTreeMap<PathBuf, [u8; 32]>> {
        let mut output = BTreeMap::new();
        for root in &self.roots[start..] {
            let mut add = |path: PathBuf, digest| {
                let relative = path.strip_prefix(base).unwrap_or(&path).to_owned();
                output.insert(relative, digest);
                output.len() <= limit
            };
            if visit(root,0,&mut |path,digest|if add(path,digest){Ok(())}else{Err("readset bound".into())}).is_err(){return None;}
        }
        Some(output)
    }
    pub fn finish_project(&self, output: &mut BTreeSet<PathBuf>, mut observe: impl FnMut(&Path, [u8; 32]) -> Result<(), String>) -> Result<(), String> {
        let mut consumed = BTreeMap::new();
        let mut add = |path: PathBuf, digest| -> Result<(), String> {
            if let Some(previous) = consumed.insert(path.clone(), digest) {
                if previous != digest { return Err(format!("source changed within expansion: {}", path.display())); }
            }
            output.insert(path);
            Ok(())
        };
        for root in &self.roots {
            visit(root,0,&mut add)?;
        }
        for (path, digest) in consumed { observe(&path, digest)?; }
        Ok(())
    }
}
