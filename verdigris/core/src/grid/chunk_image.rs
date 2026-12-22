//! Serde's fixed array blanket implementations stop at 32. Encode
//! resident chunks as slices and reject the wrong length on read.
use super::CHUNK_CELLS;
use serde::{Deserialize, Serialize};
use std::sync::Arc;

type Level<T> = Vec<Option<Arc<[T; CHUNK_CELLS]>>>;

pub(super) fn serialize<S: serde::Serializer, T: Serialize>(
    levels: &[Level<T>],
    s: S,
) -> Result<S::Ok, S::Error> {
    use serde::ser::SerializeSeq;
    let mut out = s.serialize_seq(Some(levels.len()))?;
    for level in levels {
        let chunks: Vec<_> = level
            .iter()
            .map(|x| x.as_deref().map(|v| v.as_slice()))
            .collect();
        out.serialize_element(&chunks)?;
    }
    out.end()
}

pub(super) fn deserialize<'de, D: serde::Deserializer<'de>, T: Deserialize<'de>>(
    d: D,
) -> Result<Vec<Level<T>>, D::Error> {
    let levels = Vec::<Vec<Option<Vec<T>>>>::deserialize(d)?;
    levels
        .into_iter()
        .map(|level| {
            level
                .into_iter()
                .map(|chunk| {
                    chunk
                        .map(|v| {
                            v.try_into()
                                .map(Arc::new)
                                .map_err(|_| serde::de::Error::custom("wrong grid chunk size"))
                        })
                        .transpose()
                })
                .collect()
        })
        .collect()
}
