//! Runtime cache session policy for cooperating compiler clients.
//! It never enters authored cache keys or serialized result formats.
pub const fn factory()->dm_store::CacheStoreFactory{dm_store::CacheStoreFactory::request_managed()}
pub fn open(path:impl AsRef<std::path::Path>)->std::io::Result<dm_store::Store>{factory().open(path)}