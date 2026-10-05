//! Preserve actual store admission errors until bounded writer rotation.
#[derive(Debug)]
pub(super) enum PublicationError { Store(std::io::Error), Message(String) }
impl PublicationError {
    pub fn is_capacity(&self)->bool { matches!(self,Self::Store(error) if dm_store::ProducerStage::is_capacity_error(error)) }
}
impl From<std::io::Error> for PublicationError { fn from(error:std::io::Error)->Self {Self::Store(error)} }
impl From<String> for PublicationError { fn from(error:String)->Self {Self::Message(error)} }
impl From<&str> for PublicationError { fn from(error:&str)->Self {Self::Message(error.into())} }
impl std::fmt::Display for PublicationError {
    fn fmt(&self,f:&mut std::fmt::Formatter<'_>)->std::fmt::Result {match self{Self::Store(error)=>error.fmt(f),Self::Message(error)=>error.fmt(f)}}
}
impl From<PublicationError> for String { fn from(error:PublicationError)->Self {error.to_string()} }
