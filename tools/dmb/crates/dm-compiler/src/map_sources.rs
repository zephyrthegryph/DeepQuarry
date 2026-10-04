//! Immutable map input and its producer-minted content proofs.
use sha2::{Digest, Sha256};
use std::{ops::Deref, path::{Path, PathBuf}, sync::Arc};
#[derive(Clone)]
pub struct MapSources(Arc<Payload>);
struct Payload { files: Vec<(PathBuf,String)>, digests: Vec<[u8;32]>, identity: [u8;32] }
/// The source text and SHA cannot be supplied independently by a caller.
pub(super) struct FileIdentity<'a> { source: &'a str, digest: &'a [u8;32] }
impl FileIdentity<'_> {
    pub(super) fn source(&self)->&str { self.source }
    pub(super) fn digest(&self)->&[u8;32] { self.digest }
}
impl From<Vec<(PathBuf,String)>> for MapSources {
    fn from(files:Vec<(PathBuf,String)>)->Self {
        let digests:Vec<[u8;32]>=files.iter().map(|(_,source)|Sha256::digest(source.as_bytes()).into()).collect();
        let mut hash=Sha256::new(); hash.update(b"immutable-map-sources-v1"); hash.update((files.len() as u64).to_le_bytes());
        for ((path,source),digest) in files.iter().zip(&digests) {
            hash_path(&mut hash,path); hash.update((source.len() as u64).to_le_bytes()); hash.update(digest);
        }
        Self(Arc::new(Payload { files,digests,identity:hash.finalize().into() }))
    }
}
fn hash_path(hash:&mut Sha256,path:&Path) {
    #[cfg(windows)] {
        use std::os::windows::ffi::OsStrExt;
        let units=path.as_os_str().encode_wide(); hash.update((path.as_os_str().encode_wide().count() as u64).to_le_bytes());
        for unit in units { hash.update(unit.to_le_bytes()); }
    }
    #[cfg(not(windows))] {
        use std::os::unix::ffi::OsStrExt;
        let bytes=path.as_os_str().as_bytes(); hash.update((bytes.len() as u64).to_le_bytes()); hash.update(bytes);
    }
}
impl Default for MapSources { fn default()->Self { Vec::new().into() } }
impl Deref for MapSources { type Target=[(PathBuf,String)]; fn deref(&self)->&Self::Target { &self.0.files } }
impl<'a> IntoIterator for &'a MapSources {
    type Item=&'a (PathBuf,String); type IntoIter=std::slice::Iter<'a,(PathBuf,String)>;
    fn into_iter(self)->Self::IntoIter { self.0.files.iter() }
}
impl MapSources {
    pub fn source_identity(&self)->[u8;32] { self.0.identity }
    pub fn get_file_digest(&self,index:usize)->Option<[u8;32]> { self.0.digests.get(index).copied() }
    pub(super) fn file_identity(&self,index:usize)->Option<FileIdentity<'_>> {
        Some(FileIdentity { source:&self.0.files.get(index)?.1,digest:self.0.digests.get(index)? })
    }
    /// Extra producer metadata only; the original source strings are not copied.
    pub fn metadata_bytes(&self)->usize { std::mem::size_of::<Payload>()+self.0.digests.capacity()*32+2*std::mem::size_of::<usize>() }
}
