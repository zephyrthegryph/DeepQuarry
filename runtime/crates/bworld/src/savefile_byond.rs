//! Reading a savefile DreamDaemon wrote (`new /savefile(path)` of an existing file: the game's `data/banlist.bdb`).
//!
//! The layout, measured on DreamDaemon 516.1687 files (host corpus `savefile_*`; the samples are described in
//! `runtime/docs/STATUS.md`, lane 5 step 2):
//!
//! - The file is a run of blocks: `u32 length`, `u8 used` (1; 0 is a free block), then `length` bytes.
//! - The first block is a 16-byte header. Every other block is one node: `u32 id`, `i32 parent` (-1 for the root, id 0),
//!   `u8 name length`, the name, `u32 value length`, the value. A node with an empty value is a directory only.
//! - Names and values are obfuscated by XOR with a byte stream that starts at 0x53 (names) or 0x3a (values) and adds 9
//!   per byte.
//! - A value is a type byte and its payload: 0x00 null; 0x01 text (`u16` length, bytes); 0x03 type path (`u16` length,
//!   the path); 0x04 number (`f32`); 0x0d list (`u32` count, `u8` 0, then the items) when no item has an associated value.
//!   Other kinds (a list with associated values, an object, 0x0b, saved as a subtree) are reported, not guessed.
//!
//! bworld does not write this format: a savefile the program writes stays in memory (`files.rs`).

use std::collections::{BTreeMap, BTreeSet};

use rustydream_bvm::Value;

use crate::world::World;

const NAME_SEED: u8 = 0x53;
const VALUE_SEED: u8 = 0x3a;

fn unmask(bytes: &[u8], seed: u8) -> Vec<u8> {
    bytes
        .iter()
        .enumerate()
        .map(|(k, b)| b ^ seed.wrapping_add((k as u8).wrapping_mul(9)))
        .collect()
}

/// One node of the file.
struct Node {
    parent: i64,
    name: Vec<u8>,
    value: Vec<u8>,
}

/// Whether `bytes` look like a DreamDaemon savefile (a 16-byte header block).
pub fn is_byond_savefile(bytes: &[u8]) -> bool {
    bytes.len() >= 21 && bytes[..4] == [16, 0, 0, 0] && bytes[4] == 1
}

fn nodes(bytes: &[u8]) -> Result<BTreeMap<u32, Node>, String> {
    let u32_at = |b: &[u8], i: usize| -> Result<u32, String> {
        b.get(i..i + 4)
            .map(|s| u32::from_le_bytes([s[0], s[1], s[2], s[3]]))
            .ok_or_else(|| "savefile: a block is cut short".to_string())
    };
    let mut out = BTreeMap::new();
    let mut i = 0usize;
    let mut first = true;
    while i + 5 <= bytes.len() {
        let len = u32_at(bytes, i)? as usize;
        let used = bytes[i + 4];
        let body = bytes
            .get(i + 5..i + 5 + len)
            .ok_or("savefile: a block runs past the end of the file")?;
        i += 5 + len;
        if first {
            first = false;
            continue;
        }
        if used == 0 {
            continue;
        }
        let id = u32_at(body, 0)?;
        let parent = u32_at(body, 4)? as i32 as i64;
        let nl = *body.get(8).ok_or("savefile: a node has no name length")? as usize;
        let name = unmask(
            body.get(9..9 + nl)
                .ok_or("savefile: a node's name is cut short")?,
            NAME_SEED,
        );
        let vl = u32_at(body, 9 + nl)? as usize;
        let value = unmask(
            body.get(13 + nl..13 + nl + vl)
                .ok_or("savefile: a node's value is cut short")?,
            VALUE_SEED,
        );
        out.insert(
            id,
            Node {
                parent,
                name,
                value,
            },
        );
    }
    Ok(out)
}

impl World {
    /// Decode a DreamDaemon savefile into absolute paths: the directories and the values.
    pub(crate) fn read_byond_savefile(
        &mut self,
        bytes: &[u8],
    ) -> Result<(BTreeSet<Vec<u8>>, BTreeMap<Vec<u8>, Value>), String> {
        let nodes = nodes(bytes)?;
        let mut dirs = BTreeSet::new();
        dirs.insert(b"/".to_vec());
        let mut data = BTreeMap::new();
        for (&id, node) in &nodes {
            if node.parent < 0 {
                continue;
            }
            // The node's path: its names up to the root (a cycle or a missing parent is a broken file).
            let mut parts: Vec<&[u8]> = vec![&node.name];
            let mut at = node.parent;
            let mut hops = 0;
            while at > 0 {
                let p = nodes
                    .get(&(at as u32))
                    .ok_or_else(|| format!("savefile: node {id} has a missing parent {at}"))?;
                parts.push(&p.name);
                at = p.parent;
                hops += 1;
                if hops > nodes.len() {
                    return Err("savefile: the node tree has a cycle".into());
                }
            }
            let mut path = Vec::new();
            for p in parts.iter().rev() {
                path.push(b'/');
                path.extend_from_slice(p);
            }
            if node.value.is_empty() {
                dirs.insert(path);
            } else {
                let (v, _) = self
                    .savefile_value(&node.value, 0)
                    .map_err(|e| format!("savefile: {}: {e}", String::from_utf8_lossy(&path)))?;
                data.insert(path, v);
            }
        }
        // Every directory above a node is a directory.
        let above: Vec<Vec<u8>> = dirs.iter().chain(data.keys()).cloned().collect();
        for p in above {
            let mut at = p;
            while let Some(i) = at.iter().rposition(|b| *b == b'/') {
                at.truncate(i.max(1));
                if !dirs.insert(at.clone()) || at == b"/" {
                    break;
                }
            }
        }
        Ok((dirs, data))
    }

    /// One value at `b[at..]`: the value and the position after it.
    fn savefile_value(&mut self, b: &[u8], at: usize) -> Result<(Value, usize), String> {
        let short = || "a value is cut short".to_string();
        let kind = *b.get(at).ok_or_else(short)?;
        let u16_at = |i: usize| {
            b.get(i..i + 2)
                .map(|s| u16::from_le_bytes([s[0], s[1]]) as usize)
                .ok_or_else(short)
        };
        match kind {
            0x00 => Ok((Value::Null, at + 1)),
            0x01 | 0x03 => {
                let n = u16_at(at + 1)?;
                let text = b.get(at + 3..at + 3 + n).ok_or_else(short)?;
                let v = if kind == 0x01 {
                    Value::text(&String::from_utf8_lossy(text))
                } else {
                    match self.types.by_path(&String::from_utf8_lossy(text)) {
                        Some(t) => self.type_value(t),
                        None => Value::Null,
                    }
                };
                Ok((v, at + 3 + n))
            }
            0x04 => {
                let s = b.get(at + 1..at + 5).ok_or_else(short)?;
                Ok((
                    Value::Num(f32::from_le_bytes([s[0], s[1], s[2], s[3]])),
                    at + 5,
                ))
            }
            0x0d => {
                let s = b.get(at + 1..at + 5).ok_or_else(short)?;
                let n = u32::from_le_bytes([s[0], s[1], s[2], s[3]]) as usize;
                if *b.get(at + 5).ok_or_else(short)? != 0 {
                    return Err("a list with associated values (its layout is not decoded)".into());
                }
                let mut items = Vec::with_capacity(n.min(4096));
                let mut i = at + 6;
                for _ in 0..n {
                    let (v, next) = self.savefile_value(b, i)?;
                    items.push(v);
                    i = next;
                }
                Ok((Value::List(self.lists.alloc_items(items)), i))
            }
            other => Err(format!(
                "a value of kind {other:#04x} (an object or another kind not decoded)"
            )),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// DreamDaemon's `data/banlist.bdb` after `LoadBans()` on an empty file: one directory, `base`.
    const BANLIST: &[u8] = &[
        0x10, 0x00, 0x00, 0x00, 0x01, 0x04, 0x02, 0x00, 0x00, 0x27, 0x01, 0x00, 0x00, 0x00, 0x00,
        0x00, 0x00, 0x04, 0x02, 0x00, 0x00, 0x0d, 0x00, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x00,
        0xff, 0xff, 0xff, 0xff, 0x00, 0x00, 0x00, 0x00, 0x00, 0x11, 0x00, 0x00, 0x00, 0x01, 0x01,
        0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x04, 0x31, 0x3d, 0x16, 0x0b, 0x00, 0x00, 0x00,
        0x00,
    ];

    #[test]
    fn banlist_nodes() {
        assert!(is_byond_savefile(BANLIST));
        let n = nodes(BANLIST).unwrap();
        assert_eq!(n.len(), 2);
        assert_eq!(n[&1].name, b"base");
        assert_eq!(n[&1].parent, 0);
        assert!(n[&1].value.is_empty());
        assert_eq!(n[&0].parent, -1);
    }

    #[test]
    fn masks() {
        // "hello" as DreamDaemon stores it under a key.
        assert_eq!(
            unmask(
                &[0x3b, 0x46, 0x4c, 0x3d, 0x3b, 0x0b, 0x1c, 0x16],
                VALUE_SEED
            ),
            b"\x01\x05\x00hello"
        );
        assert_eq!(unmask(&[0x31, 0x3d, 0x16, 0x0b], NAME_SEED), b"base");
    }
}
