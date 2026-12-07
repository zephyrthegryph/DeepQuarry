//! Files, savefiles, icons and filters: the host values that are not objects of an image type.
//!
//! `file("path")` is an interned object (two calls with one path give one value, so a file works as a list key).
//! A savefile is an in-memory tree: nothing is written to disk, and an existing file is refused by name, because
//! BYOND's binary savefile format is not read here. An icon is the metadata of a `.dmi` (size, states) plus its
//! PNG bytes; resource bytes come from the sibling `.rsc` of the program (what DreamDaemon does), else from the
//! resource's path on disk. Pixel operations on an icon are not implemented and fail by name.

use std::collections::{BTreeMap, HashMap};
use std::io::{BufRead, Read, Seek, SeekFrom};
use std::path::PathBuf;
use std::sync::Arc;

use rustydream_bvm::{ObjId, Value};
use rustydream_resources::runtime::{ResourceLimits, parse_dmi};

use crate::world::{Kind, Obj, World};

pub struct Savefile {
    pub path: Vec<u8>,
    /// Entries by absolute path (`/base/key`): `S[key]` resolves its key against `cd`.
    pub data: BTreeMap<Vec<u8>, Value>,
    /// Directories made by `cd` or by an entry added to `dir`, absolute (`/` is always there).
    pub dirs: std::collections::BTreeSet<Vec<u8>>,
    /// `S.cd`: the current directory, absolute.
    pub cd: Vec<u8>,
    /// The list last handed out as `S.dir`: its id, the directory it lists and its items then. An item the program added
    /// to it since is made a directory, one it removed is deleted, at the next `cd`, `dir` or index of the savefile.
    pub dir_list: Option<(rustydream_bvm::ListId, Vec<u8>, Vec<Vec<u8>>)>,
    /// When each node path was first made (by a write or a `cd`), for `ExportText`, which lists nodes in that order (host
    /// corpus `savefile_export_text`); `dir` sorts instead. A node loaded from a file has no entry and exports after them.
    pub made: HashMap<Vec<u8>, u32>,
}

/// `icon(file, state)` keeps that state under an empty name (host corpus `isicon_kinds`: `icon_states()` lists "" and
/// `GetPixel(x, y, "a")` is null); its sheet position is kept so its images still decode.
fn unname_states(d: &mut IconData) {
    for st in d.states.iter_mut() {
        if st.sheet.is_none() {
            st.sheet = d.sheet.as_ref().and_then(|sh| {
                sh.iter().position(|s| s.name == st.name && s.directions == st.directions && s.frames == st.frames && s.movement == st.movement)
            });
        }
        st.name.clear();
    }
}

/// `path` resolved against the directory `cwd`: absolute when it starts with `/`; `.` and `..` are followed.
pub fn savefile_path(cwd: &[u8], path: &[u8]) -> Vec<u8> {
    let mut parts: Vec<&[u8]> = Vec::new();
    let base: &[u8] = if path.first() == Some(&b'/') { b"" } else { cwd };
    for part in base.split(|b| *b == b'/').chain(path.split(|b| *b == b'/')) {
        match part {
            b"" | b"." => {}
            b".." => {
                parts.pop();
            }
            p => parts.push(p),
        }
    }
    let mut out = Vec::new();
    for p in &parts {
        out.push(b'/');
        out.extend_from_slice(p);
    }
    if out.is_empty() {
        out.push(b'/');
    }
    out
}

/// The parent directory of an absolute savefile path and the last name in it.
fn savefile_split(path: &[u8]) -> (&[u8], &[u8]) {
    match path.iter().rposition(|b| *b == b'/') {
        Some(0) => (b"/", &path[1..]),
        Some(i) => (&path[..i], &path[i + 1..]),
        None => (b"/", path),
    }
}

impl Savefile {
    pub fn new(path: Vec<u8>) -> Savefile {
        let mut dirs = std::collections::BTreeSet::new();
        dirs.insert(b"/".to_vec());
        Savefile { path, data: BTreeMap::new(), dirs, cd: b"/".to_vec(), dir_list: None, made: HashMap::new() }
    }

    /// Make `dir` and every directory above it.
    pub fn make_dir(&mut self, dir: &[u8]) {
        self.note_made(dir);
        let mut at = dir.to_vec();
        while at != b"/" && self.dirs.insert(at.clone()) {
            at = savefile_split(&at).0.to_vec();
        }
    }

    /// Record `path` and every node above it as made now, unless already made (parents first).
    pub fn note_made(&mut self, path: &[u8]) {
        let mut at = Vec::new();
        for part in path.split(|b| *b == b'/').filter(|p| !p.is_empty()) {
            at.push(b'/');
            at.extend_from_slice(part);
            if !self.made.contains_key(&at) {
                let n = self.made.len() as u32;
                self.made.insert(at.clone(), n);
            }
        }
    }

    /// Delete `dir`, everything under it and its own value.
    pub fn remove_dir(&mut self, dir: &[u8]) {
        let mut under = dir.to_vec();
        under.push(b'/');
        self.dirs.retain(|d| d != dir && !d.starts_with(&under));
        self.data.retain(|k, _| k != dir && !k.starts_with(&under));
    }

    /// The names directly under `dir`: its directories and its keys, shortest first, then by bytes (DreamDaemon's order:
    /// host corpus `savefile_dir_order`).
    pub fn children(&self, dir: &[u8]) -> Vec<Vec<u8>> {
        let mut out: Vec<Vec<u8>> = self
            .dirs
            .iter()
            .map(Vec::as_slice)
            .chain(self.data.keys().map(Vec::as_slice))
            .filter_map(|p| {
                // A key below `dir` names the first directory on its way (`S["d/x"] << v` makes `d`).
                let rest = if dir == b"/" { p.strip_prefix(b"/")? } else { p.strip_prefix(dir)?.strip_prefix(b"/")? };
                let first = rest.split(|b| *b == b'/').next()?;
                (!first.is_empty()).then(|| first.to_vec())
            })
            .collect();
        out.sort_by(|a, b| a.len().cmp(&b.len()).then_with(|| a.cmp(b)));
        out.dedup();
        out
    }
}

#[derive(Clone, Debug)]
pub struct IconState {
    pub name: String,
    /// Where the state's images sit in the icon's PNG sheet (`IconData::sheet` index), kept when `icon(file, state)` renames it.
    pub sheet: Option<usize>,
    pub directions: u32,
    pub frames: u32,
    pub movement: bool,
}

#[derive(Clone, Debug)]
pub struct IconData {
    pub width: u32,
    pub height: u32,
    pub states: Vec<IconState>,
    /// The PNG the icon was read from: the pixels are decoded from it on the first pixel operation (icons.rs).
    pub png: Option<Arc<Vec<u8>>>,
    /// Every state of the PNG's sheet in its order (`states` may hold only some of them): where a state's frames sit.
    pub sheet: Option<Arc<Vec<IconState>>>,
    /// The pixels, per state of `states`: `directions * frames` images in the DMI order (frame-major), once decoded or made.
    pub pixels: Option<Vec<Vec<rustydream_resources::icon::IconImage>>>,
}

/// Where each `(id, kind)` resource of the `.rsc` sits: `(data offset, declared size)`.
pub struct RscIndex {
    path: PathBuf,
    at: HashMap<(u32, u8), (u64, usize)>,
}

impl RscIndex {
    /// One pass over the archive reading only entry headers (the 220 MB of asset bytes are skipped).
    pub fn build(path: PathBuf) -> Result<Self, String> {
        let file = std::fs::File::open(&path).map_err(|e| format!("{}: {e}", path.display()))?;
        let mut r = std::io::BufReader::with_capacity(1 << 20, file);
        let mut at = HashMap::new();
        loop {
            let mut head = [0u8; 5];
            match r.read(&mut head[..1]) {
                Ok(0) => break,
                Ok(_) => {}
                Err(e) => return Err(e.to_string()),
            }
            r.read_exact(&mut head[1..]).map_err(|e| e.to_string())?;
            let len = u32::from_le_bytes(head[..4].try_into().unwrap()) as usize;
            let wrapper = head[4];
            if wrapper != 1 {
                r.seek_relative(len as i64).map_err(|e| e.to_string())?;
                continue;
            }
            let mut h = [0u8; 17];
            r.read_exact(&mut h).map_err(|e| e.to_string())?;
            let kind = h[0];
            let id = u32::from_le_bytes(h[1..5].try_into().unwrap());
            let declared = u32::from_le_bytes(h[13..17].try_into().unwrap()) as usize;
            let mut name = Vec::new();
            r.read_until(0, &mut name).map_err(|e| e.to_string())?;
            let data_at = r.stream_position().map_err(|e| e.to_string())?;
            let used = 17 + name.len();
            let rest = len.saturating_sub(used);
            at.entry((id, kind)).or_insert((data_at, declared.min(rest)));
            r.seek_relative(rest as i64).map_err(|e| e.to_string())?;
        }
        Ok(Self { path, at })
    }

    pub fn read(&self, id: u32, kind: u8) -> Result<Option<Vec<u8>>, String> {
        let Some(&(offset, size)) = self.at.get(&(id, kind)) else { return Ok(None) };
        let mut f = std::fs::File::open(&self.path).map_err(|e| e.to_string())?;
        f.seek(SeekFrom::Start(offset)).map_err(|e| e.to_string())?;
        let mut buf = vec![0u8; size];
        f.read_exact(&mut buf).map_err(|e| e.to_string())?;
        Ok(Some(buf))
    }
}

pub fn path_text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

impl World {
    pub(crate) fn push_obj(&mut self, kind: Kind) -> ObjId {
        self.obj_gen += 1;
        if let Some(d) = self.digest.as_mut() {
            d.note_created(ObjId(self.objects.len() as u32));
        }
        self.objects.push(Obj {
            kind,
            ty: None,
            base: Arc::from(Vec::new()),
            own: Vec::new(),
            pre: u32::MAX,
            extra: Vec::new(),
            loc: None,
            contents: Vec::new(),
            contents_list: None,
            vars_list: None,
            pos: [0; 3],
            deleted: false,
            freed: false,
            tagged: false,
        });
        ObjId((self.objects.len() - 1) as u32)
    }

    /// `file("path")`: one object per path.
    pub fn file_object(&mut self, path: &[u8]) -> ObjId {
        if let Some(o) = self.files.get(path) {
            return *o;
        }
        let o = self.push_obj(Kind::File(path.to_vec()));
        self.files.insert(path.to_vec(), o);
        o
    }

    /// The index in `dyn_res` of a resource `fcopy_rsc()` added at run time.
    pub(crate) fn dyn_res_of(&self, r: rustydream_image::ResId) -> Option<usize> {
        r.index().checked_sub(self.image.resources.len()).filter(|i| *i < self.dyn_res.len())
    }

    /// `fcopy_rsc(path)` of a file the .rsc does not hold: its bytes become a new cache entry (the file may be deleted
    /// after; `/datum/asset/json/register` does). The same path and bytes give the same entry.
    pub(crate) fn add_dyn_res(&mut self, path: &[u8]) -> Result<rustydream_image::ResId, String> {
        let p = path_text(path);
        let bytes = std::fs::read(&p).map_err(|e| format!("fcopy_rsc(\"{p}\"): {e}"))?;
        Ok(self.add_dyn_res_bytes(path, bytes))
    }

    /// A run-time cache entry named `name` holding `bytes` (the same name and bytes give the same entry).
    pub(crate) fn add_dyn_res_bytes(&mut self, path: &[u8], bytes: Vec<u8>) -> rustydream_image::ResId {
        use std::hash::{Hash, Hasher};
        let mut h = std::collections::hash_map::DefaultHasher::new();
        path.hash(&mut h);
        bytes.hash(&mut h);
        let key = h.finish();
        let found = self.dyn_res_index.get(&key).and_then(|c| {
            c.iter().copied().find(|&i| self.dyn_res[i].0 == path && self.dyn_res[i].1.as_slice() == bytes.as_slice())
        });
        let i = match found {
            Some(i) => i,
            None => {
                self.dyn_res.push((path.to_vec(), Arc::new(bytes)));
                let i = self.dyn_res.len() - 1;
                self.dyn_res_index.entry(key).or_default().push(i);
                i
            }
        };
        rustydream_image::ResId((self.image.resources.len() + i) as u32)
    }

    /// An icon value or an /icon object as a cache resource: an unnamed entry holding it as a DMI, the same entry for the same
    /// images (host corpus `filter_icon_resource`: a filter's icon and `fcopy_rsc(icon)` are such an entry).
    pub(crate) fn icon_resource(&mut self, v: &Value) -> Result<rustydream_image::ResId, String> {
        let i = self.icon_index(v)?;
        let bytes = self.icon_dmi_bytes(i)?;
        Ok(self.add_dyn_res_bytes(b"", bytes))
    }

    /// The path a text or a `file()` value names.
    pub fn path_of(&self, v: &Value) -> Option<Vec<u8>> {
        match v {
            Value::Str(s) => Some(s.to_vec()),
            Value::Obj(o) => match &self.obj(*o).kind {
                Kind::File(p) => Some(p.clone()),
                _ => None,
            },
            Value::Res(r) => match self.dyn_res_of(*r) {
                Some(i) => Some(self.dyn_res[i].0.clone()),
                None => self.image.resources.get(r.index()).and_then(|d| d.path).map(|p| self.image.string(p).to_vec()),
            },
            _ => None,
        }
    }

    /// `new /file(path)` and `new /savefile(path)`.
    pub fn new_file_prim(&mut self, prim: u8, args: &[Value]) -> Result<Option<Value>, String> {
        match prim {
            39 => {
                let Some(p) = args.first().and_then(|a| self.path_of(a)) else {
                    return Err("file(): the argument is not a path".into());
                };
                Ok(Some(Value::Obj(self.file_object(&p))))
            }
            36 => {
                let path = match args.first() {
                    Some(v) => self.path_of(v).ok_or("savefile(): the argument is not a path")?,
                    None => Vec::new(),
                };
                let mut sf = Savefile::new(path.clone());
                // A path this world already opened: what was written to it so far (savefiles stay in memory, so a second
                // `new /savefile(path)` reads the first one's writes, as DreamDaemon's reads the file).
                let open = if path.is_empty() { None } else { self.savefiles.iter().rposition(|s| s.path == path) };
                if let Some(k) = open {
                    sf.dirs = self.savefiles[k].dirs.clone();
                    sf.data = self.savefiles[k].data.clone();
                    sf.made = self.savefiles[k].made.clone();
                    for v in sf.data.values() {
                        self.lists.rc.inc(v);
                    }
                } else if !path.is_empty() {
                    let p = path_text(&path);
                    let bytes = std::fs::read(&p).unwrap_or_default();
                    if !bytes.is_empty() {
                        // A savefile DreamDaemon wrote (savefile_byond.rs): its directories and values are read; what the
                        // program writes after stays in memory.
                        if !crate::savefile_byond::is_byond_savefile(&bytes) {
                            return Err(format!("savefile `{p}` exists and is not a savefile DreamDaemon wrote (no 16-byte header)"));
                        }
                        let (dirs, data) = self.read_byond_savefile(&bytes).map_err(|e| format!("savefile `{p}`: {e}"))?;
                        for v in data.values() {
                            self.lists.rc.inc(v);
                        }
                        sf.dirs = dirs;
                        sf.data = data;
                    }
                }
                self.gap("note: savefile is in memory only (nothing is written to disk)");
                self.savefiles.push(sf);
                let id = self.savefiles.len() - 1;
                Ok(Some(Value::Obj(self.push_obj(Kind::Savefile(id)))))
            }
            _ => Ok(None),
        }
    }

    /// Whether a savefile this world opened at `path` is still held in memory (it exists as a file on DreamDaemon).
    pub fn savefile_open_at(&self, path: &[u8]) -> bool {
        self.savefiles.iter().any(|s| !s.path.is_empty() && s.path == path)
    }

    /// `fdel(path)`: the in-memory savefiles at `path` (or under it, for a directory path ending in `/`) stop naming it, so a
    /// later `new /savefile(path)` starts empty. A handle still held keeps its data. Returns whether any was there.
    pub fn savefile_forget(&mut self, path: &[u8]) -> bool {
        let dir = path.ends_with(b"/");
        let mut any = false;
        for s in self.savefiles.iter_mut() {
            if !s.path.is_empty() && (s.path == path || (dir && s.path.starts_with(path))) {
                s.path = Vec::new();
                any = true;
            }
        }
        any
    }

    /// `savefile[key]`: a node that `>>` reads and `<<` writes.
    pub fn savefile_index(&mut self, sf: &Value, key: &Value) -> Result<Value, String> {
        let Value::Obj(o) = sf else { return Err("index of a value that is not a savefile".into()) };
        let Kind::Savefile(id) = self.obj(*o).kind else { return Err("index of an object that is not a savefile".into()) };
        let key = match key {
            Value::Str(s) => s.to_vec(),
            Value::Num(n) => rustydream_bvm::format_number(*n).into_bytes(),
            other => return Err(format!("savefile index by a {}", other.kind_name())),
        };
        self.savefile_sync_dir(id);
        let key = savefile_path(&self.savefiles[id].cd, &key);
        Ok(Value::Obj(self.push_obj(Kind::SavefileNode(id, key))))
    }

    /// Apply what the program did to the last `S.dir` list it was given (see [`Savefile::dir_list`]).
    pub fn savefile_sync_dir(&mut self, id: usize) {
        let Some((list, at, before)) = self.savefiles[id].dir_list.take() else { return };
        let name = |v: &Value| match v {
            Value::Str(s) => Some(s.to_vec()),
            Value::Num(n) => Some(rustydream_bvm::format_number(*n).into_bytes()),
            _ => None,
        };
        let now: Vec<Vec<u8>> = self.lists.get(list).map(|l| l.items.iter().filter_map(name).collect()).unwrap_or_default();
        let sf = &mut self.savefiles[id];
        for n in now.iter().filter(|n| !before.contains(n)) {
            sf.make_dir(&savefile_path(&at, n));
        }
        for n in before.iter().filter(|n| !now.contains(n)) {
            sf.remove_dir(&savefile_path(&at, n));
        }
        sf.dir_list = Some((list, at, now));
    }

    /// `S.cd`, `S.dir`; other savefile variables are not modelled.
    pub fn savefile_get(&mut self, id: usize, name: &[u8]) -> Option<Value> {
        self.savefile_sync_dir(id);
        match name {
            b"cd" => Some(Value::bytes(&self.savefiles[id].cd)),
            b"dir" => {
                let cd = self.savefiles[id].cd.clone();
                let names = self.savefiles[id].children(&cd);
                let items: Vec<Value> = names.iter().map(|n| Value::bytes(n)).collect();
                let list = match self.savefiles[id].dir_list.as_ref().map(|d| d.0).filter(|l| self.lists.get(*l).is_some()) {
                    Some(l) => {
                        if let Some(mut dl) = self.lists.get_mut(l) {
                            dl.set_all(rustydream_bvm::DmList::from_items(items));
                        }
                        l
                    }
                    None => {
                        // The savefile keeps the `dir` list it hands out.
                        let l = self.lists.alloc_items(items);
                        self.lists.rc.inc_list(l);
                        l
                    }
                };
                self.savefiles[id].dir_list = Some((list, cd, names));
                Some(Value::List(list))
            }
            _ => None,
        }
    }

    /// `S.cd = path`: moves to the directory, made if missing (BYOND makes it).
    pub fn savefile_set(&mut self, id: usize, name: &[u8], v: &Value) -> bool {
        self.savefile_sync_dir(id);
        match (name, v) {
            (b"cd", Value::Str(p)) => {
                let sf = &mut self.savefiles[id];
                let to = savefile_path(&sf.cd, p);
                sf.make_dir(&to);
                sf.cd = to;
                true
            }
            _ => false,
        }
    }

    pub fn savefile_read(&mut self, node: &Value) -> Result<Value, String> {
        let Value::Obj(o) = node else { return Err("read of a value that is not a savefile node".into()) };
        // `S >> v`: the value of the current directory itself (`S << v` wrote it; ExportText shows it as `. = value`).
        if let Kind::Savefile(id) = self.obj(*o).kind {
            self.savefile_sync_dir(id);
            let sf = &self.savefiles[id];
            return Ok(sf.data.get(&sf.cd).cloned().unwrap_or(Value::Null));
        }
        let Kind::SavefileNode(id, key) = self.obj(*o).kind.clone() else { return Err("read of an object that is not a savefile node".into()) };
        Ok(self.savefiles[id].data.get(&key).cloned().unwrap_or(Value::Null))
    }

    /// `node << value`, or `S << value`: the current directory's own value (interim_player_notes_delete_actor; host corpus
    /// `savefile_flush_exists`).
    pub fn savefile_write(&mut self, node: ObjId, value: &Value) -> bool {
        if let Kind::Savefile(id) = self.obj(node).kind {
            self.savefile_sync_dir(id);
            let cd = self.savefiles[id].cd.clone();
            self.savefiles[id].note_made(&cd);
            self.lists.rc.inc(value);
            if let Some(old) = self.savefiles[id].data.insert(cd, value.clone()) {
                self.lists.rc.dec(&old);
            }
            return true;
        }
        let Kind::SavefileNode(id, key) = self.obj(node).kind.clone() else { return false };
        self.savefiles[id].note_made(&key);
        // The savefile holds what was written (a counted place: a list written and dropped by the writer is still there for a
        // later read; host corpus `savefile_flush_exists`).
        self.lists.rc.inc(value);
        if let Some(old) = self.savefiles[id].data.insert(key, value.clone()) {
            self.lists.rc.dec(&old);
        }
        true
    }

    /// The bytes of a resource value or a path: the `.rsc` first, else the file on disk.
    pub fn resource_bytes(&mut self, v: &Value) -> Result<Vec<u8>, String> {
        if let Value::Res(r) = v {
            if let Some(i) = self.dyn_res_of(*r) {
                return Ok(self.dyn_res[i].1.as_ref().clone());
            }
            let def = self.image.resources.get(r.index()).ok_or_else(|| format!("resource {} is not in the image", r.0))?.clone();
            if self.rsc.is_none() {
                if let Some(p) = self.rsc_path.clone().filter(|p| p.exists()) {
                    self.rsc = Some(RscIndex::build(p)?);
                }
            }
            if let Some(rsc) = &self.rsc {
                if let Some(b) = rsc.read(def.id, def.kind)? {
                    return Ok(b);
                }
            }
            let named = def.path.map(|p| self.image.text(p));
            if let Some(p) = &named {
                if let Ok(b) = std::fs::read(p) {
                    return Ok(b);
                }
            }
            return Err(format!("resource {} ({}) has no bytes: not in the .rsc and not on disk", def.id, named.unwrap_or_default()));
        }
        // An icon value or an /icon object: its images as a DMI (`fcopy(icon, "x.png")`: the spritesheets' stripped copies).
        if let Value::Obj(o) = v {
            if !matches!(self.obj(*o).kind, Kind::File(_)) {
                let i = self.icon_index(v)?;
                return self.icon_dmi_bytes(i);
            }
        }
        let path = self.path_of(v).ok_or("not a file or resource")?;
        let p = path_text(&path);
        std::fs::read(&p).map_err(|e| format!("{p}: {e}"))
    }

    pub(crate) fn icon_from_bytes(&self, bytes: Vec<u8>, only_state: Option<&[u8]>) -> Result<IconData, String> {
        let (width, height) = png_size(&bytes).ok_or("icon(): the file is not a PNG")?;
        let mut data = icon_data_of(bytes, width, height);
        if let Some(want) = only_state {
            let want = String::from_utf8_lossy(want).into_owned();
            data.states.retain(|s| s.name == want);
        }
        Ok(data)
    }

    /// `icon(file, icon_state, dir, frame, moving)`.
    pub fn icon_new(&mut self, args: &[Value]) -> Result<Value, String> {
        let arg = |i: usize| args.get(i).cloned().unwrap_or(Value::Null);
        let mut src = arg(0);
        // `icon(I)` of an /icon object reads the icon it holds.
        if let Value::Obj(o) = &src {
            if matches!(self.obj(*o).kind, Kind::Real) {
                let id = self.names.builtin.icon;
                src = rustydream_bvm::Host::get_var(self, *o, rustydream_bvm::Name { id, text: b"icon" })?;
            }
        }
        if let Value::Obj(o) = &src {
            if let Kind::Icon(i) = self.obj(*o).kind {
                let mut d = self.icons[i].clone();
                if let Value::Str(st) = arg(1) {
                    let want = path_text(&st);
                    let keep: Vec<bool> = d.states.iter().map(|s| s.name == want).collect();
                    if let Some(px) = d.pixels.as_mut() {
                        let mut k = keep.iter();
                        px.retain(|_| *k.next().unwrap_or(&false));
                    }
                    let mut k = keep.iter();
                    d.states.retain(|_| *k.next().unwrap_or(&false));
                    unname_states(&mut d);
                }
                self.icons.push(d);
                let id = self.icons.len() - 1;
                if let Some(dir) = arg(2).as_num().filter(|d| *d != 0.0) {
                    self.icon_pick_dir(id, dir as i32)?;
                }
                if let Some(frame) = arg(3).as_num().filter(|f| *f >= 1.0) {
                    self.icon_pick_frame(id, frame as u32)?;
                }
                return Ok(Value::Obj(self.push_obj(Kind::Icon(id))));
            }
        }
        let state = match arg(1) {
            Value::Str(s) => Some(s.to_vec()),
            _ => None,
        };
        if !arg(4).is_null() {
            self.gap("icon(): the moving argument is not applied");
        }
        let data = if src.is_null() {
            IconData { width: 0, height: 0, states: Vec::new(), png: None, sheet: None, pixels: Some(Vec::new()) }
        } else {
            // One parse per compiled resource (the closets build thousands of icons from a few sheets).
            let full = match &src {
                Value::Res(r) => match self.icon_cache.get(&r.0) {
                    Some(d) => d.clone(),
                    None => {
                        let bytes = self.resource_bytes(&src)?;
                        let d = self.icon_from_bytes(bytes, None)?;
                        self.icon_cache.insert(r.0, d.clone());
                        d
                    }
                },
                _ => {
                    let bytes = self.resource_bytes(&src)?;
                    self.icon_from_bytes(bytes, None)?
                }
            };
            let mut d = full;
            if let Some(want) = state.as_deref() {
                let want = String::from_utf8_lossy(want).into_owned();
                for (k, st) in d.states.iter_mut().enumerate() {
                    st.sheet.get_or_insert(k);
                }
                d.states.retain(|s| s.name == want);
                unname_states(&mut d);
            }
            d
        };
        self.icons.push(data);
        let id = self.icons.len() - 1;
        if let Some(dir) = arg(2).as_num().filter(|d| *d != 0.0) {
            self.icon_pick_dir(id, dir as i32)?;
        }
        if let Some(frame) = arg(3).as_num().filter(|f| *f >= 1.0) {
            self.icon_pick_frame(id, frame as u32)?;
        }
        Ok(Value::Obj(self.push_obj(Kind::Icon(id))))
    }

    fn icon_of(&mut self, v: &Value) -> Result<&IconData, String> {
        let i = self.icon_index(v)?;
        Ok(&self.icons[i])
    }

    /// `icon_states(icon, mode)`: mode 0 lists each name once, mode 1 every state (a movement state again).
    pub fn icon_states(&mut self, icon: &Value, mode: i32) -> Result<Value, String> {
        // `icon_states('file.dmi')` (a resource or file name) reads the file's states.
        if matches!(icon, Value::Res(_) | Value::Str(_)) {
            let made = self.icon_new(std::slice::from_ref(icon))?;
            return self.icon_states(&made, mode);
        }
        // An /image is not an icon: DreamDaemon's "bad icon" (host corpus `icon_states_image`).
        if let Value::Obj(o) = icon {
            if self.roots.image.is_some_and(|i| self.is_type(*o, Some(i))) {
                return Err("bad icon".into());
            }
        }
        let names: Vec<Value> = {
            let d = self.icon_of(icon)?;
            let mut seen = std::collections::HashSet::new();
            d.states.iter().filter(|s| mode == 1 || seen.insert(s.name.clone())).map(|s| Value::text(&s.name)).collect()
        };
        Ok(Value::List(self.lists.alloc_items(names)))
    }

    /// `icon.Width()` (which = 1) and `icon.Height()` (2).
    pub fn icon_size(&mut self, icon: &Value, which: i32) -> Result<Value, String> {
        let d = self.icon_of(icon)?;
        Ok(Value::Num(if which == 2 { d.height } else { d.width } as f32))
    }

    /// `filter(type = "outline", ...)`: the named parameters, kept as given.
    pub fn filter_new(&mut self, list: &Value) -> Result<Value, String> {
        let Value::List(l) = list else { return Err("filter(): not an argument list".into()) };
        let mut params = Vec::new();
        if let Some(list) = self.lists.get(*l) {
            for (i, k) in list.items.iter().enumerate() {
                match (k, list.assoc.as_ref().map(|a| a[i].clone())) {
                    (Value::Str(s), Some(v)) => params.push((s.to_vec(), v)),
                    _ => return Err("filter(): an argument without a name".into()),
                }
            }
        }
        // An icon argument is held as a cache resource (host corpus `filter_icon_resource`).
        for k in 0..params.len() {
            let v = params[k].1.clone();
            if params[k].0 == b"icon" && matches!(&v, Value::Obj(o) if !matches!(self.obj(*o).kind, Kind::File(_))) && self.icon_index(&v).is_ok() {
                params[k].1 = Value::Res(self.icon_resource(&v)?);
            }
        }
        // A filter holds its parameters (it is never freed: a pseudo-object).
        for (_, v) in &params {
            self.lists.rc.inc(v);
        }
        Ok(Value::Obj(self.push_obj(Kind::Filter(params))))
    }
}

/// The metadata of a PNG (a DMI, or a plain PNG as one nameless state); pixels are decoded later.
fn icon_data_of(bytes: Vec<u8>, width: u32, height: u32) -> IconData {
    let states: Vec<IconState> = match parse_dmi(&bytes, ResourceLimits::default()) {
        Ok(m) => {
            let states: Vec<IconState> =
                m.states.iter().map(|s| IconState { name: s.name.clone(), sheet: None, directions: s.directions, frames: s.frames, movement: s.movement }).collect();
            return IconData {
                width: m.width.unwrap_or(width),
                height: m.height.unwrap_or(height),
                sheet: Some(Arc::new(states.clone())),
                states,
                png: Some(Arc::new(bytes)),
                pixels: None,
            };
        }
        Err(_) => vec![IconState { name: String::new(), sheet: None, directions: 1, frames: 1, movement: false }],
    };
    IconData { width, height, sheet: Some(Arc::new(states.clone())), states, png: Some(Arc::new(bytes)), pixels: None }
}

fn png_size(b: &[u8]) -> Option<(u32, u32)> {
    if b.get(..8)? != b"\x89PNG\r\n\x1a\n" || b.get(12..16)? != b"IHDR" {
        return None;
    }
    Some((u32::from_be_bytes(b.get(16..20)?.try_into().ok()?), u32::from_be_bytes(b.get(20..24)?.try_into().ok()?)))
}

#[cfg(test)]
mod savefile_dir_tests {
    use super::{Savefile, savefile_path};

    #[test]
    fn paths_resolve_against_cd() {
        assert_eq!(savefile_path(b"/", b"base"), b"/base");
        assert_eq!(savefile_path(b"/base", b"k"), b"/base/k");
        assert_eq!(savefile_path(b"/base", b".."), b"/");
        assert_eq!(savefile_path(b"/base", b"/other/./x"), b"/other/x");
        assert_eq!(savefile_path(b"/", b".."), b"/");
    }

    #[test]
    fn dirs_and_keys_list_as_children() {
        let mut sf = Savefile::new(Vec::new());
        assert!(sf.children(b"/").is_empty());
        sf.make_dir(b"/base/sub");
        sf.data.insert(b"/base/k".to_vec(), rustydream_bvm::Value::Num(5.0));
        assert_eq!(sf.children(b"/"), vec![b"base".to_vec()]);
        assert_eq!(sf.children(b"/base"), vec![b"k".to_vec(), b"sub".to_vec()]);
        sf.remove_dir(b"/base");
        assert!(sf.children(b"/").is_empty() && sf.data.is_empty());
    }
}

/// Standard base64 with padding, unwrapped (savefile `ExportText` file data).
fn base64_encode(bytes: &[u8]) -> String {
    const T: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for c in bytes.chunks(3) {
        let n = (u32::from(c[0]) << 16) | (u32::from(*c.get(1).unwrap_or(&0)) << 8) | u32::from(*c.get(2).unwrap_or(&0));
        for k in 0..4 {
            if k <= c.len() {
                out.push(T[((n >> (18 - 6 * k)) & 63) as usize] as char);
            } else {
                out.push('=');
            }
        }
    }
    out
}

/// CRC-32 (IEEE, reflected, as zlib): the `crc32=` of an exported file.
fn crc32(bytes: &[u8]) -> u32 {
    let mut c = !0u32;
    for b in bytes {
        c ^= u32::from(*b);
        for _ in 0..8 {
            c = if c & 1 != 0 { (c >> 1) ^ 0xEDB8_8320 } else { c >> 1 };
        }
    }
    !c
}

impl World {
    /// `S.ExportText(path)`: the savefile text form of the node at `path` (default `S.cd`). A key exports as `. = value`, the
    /// root (`"/"`) as an empty first line and its children unindented; a directory's children follow it one tab deeper. An
    /// icon value is an object node `.0` beside it (`type = /icon`, `icon = filedata(...)`) with its DMI bytes in base64
    /// (host corpus `savefile_export_text`; `icon2base64` cuts the base64 out of this text).
    pub fn savefile_export_text(&mut self, id: usize, path: Option<&Value>) -> Result<Value, String> {
        let cd = self.savefiles[id].cd.clone();
        let at = match path {
            Some(Value::Str(p)) => savefile_path(&cd, p),
            None | Some(Value::Null) => cd,
            Some(other) => return Err(format!("ExportText() of a {} path", other.kind_name())),
        };
        let mut out = String::new();
        let mut objects = 0usize;
        let root = at == b"/";
        let top = self.savefiles[id].data.get(&at).cloned();
        let mut extra = Vec::new();
        out.push_str(if root { "" } else { "." });
        if let Some(v) = top {
            out.push_str(" = ");
            let t = self.export_value(&v, &mut objects, &mut extra);
            out.push_str(&t);
        }
        out.push('\n');
        self.export_children(id, &at, if root { 0 } else { 1 }, &mut out, &mut objects);
        for (name, body) in extra {
            out.push_str(&name);
            out.push('\n');
            out.push_str(&body);
        }
        Ok(Value::text(&out))
    }

    fn export_children(&mut self, id: usize, dir: &[u8], depth: usize, out: &mut String, objects: &mut usize) {
        let full = |child: &[u8]| {
            let mut path = dir.to_vec();
            if path != b"/" {
                path.push(b'/');
            }
            path.extend_from_slice(child);
            path
        };
        let mut kids = self.savefiles[id].children(dir);
        let made = &self.savefiles[id].made;
        kids.sort_by_key(|c| made.get(&full(c)).copied().unwrap_or(u32::MAX));
        for child in kids {
            let path = full(&child);
            let tabs = "\t".repeat(depth);
            out.push_str(&tabs);
            out.push_str(&String::from_utf8_lossy(&child));
            let mut extra = Vec::new();
            if let Some(v) = self.savefiles[id].data.get(&path).cloned() {
                out.push_str(" = ");
                let t = self.export_value(&v, objects, &mut extra);
                out.push_str(&t);
            }
            out.push('\n');
            self.export_children(id, &path, depth + 1, out, objects);
            for (name, body) in extra {
                out.push_str(&tabs);
                out.push_str(&name);
                out.push('\n');
                for line in body.lines() {
                    out.push_str(&tabs);
                    out.push_str(line);
                    out.push('\n');
                }
            }
        }
    }

    /// One value in savefile text. An icon adds its object node to `extra` (name, body lines one tab deep).
    fn export_value(&mut self, v: &Value, objects: &mut usize, extra: &mut Vec<(String, String)>) -> String {
        match v {
            Value::Null => "null".into(),
            Value::Num(n) => rustydream_bvm::format_number(*n),
            Value::Str(s) => {
                let mut t = String::from("\"");
                for ch in String::from_utf8_lossy(s).chars() {
                    match ch {
                        '"' => t.push_str("\\\""),
                        '\\' => t.push_str("\\\\"),
                        '\n' => t.push_str("\\n"),
                        c => t.push(c),
                    }
                }
                t.push('"');
                t
            }
            Value::Type { ty, .. } => String::from_utf8_lossy(self.image.string(self.image.types[ty.index()].path)).into_owned(),
            Value::Obj(_) if self.icon_index(v).is_ok() => {
                let Ok(i) = self.icon_index(v) else { return "null".into() };
                let bytes = match self.icon_dmi_bytes(i) {
                    Ok(b) => b,
                    Err(e) => {
                        self.gap(format!("ExportText of an icon: {e}"));
                        return "null".into();
                    }
                };
                let name = format!(".{}", *objects);
                *objects += 1;
                let body = format!(
                    "\ttype = /icon\n\ticon = filedata(\"name=;ext=.dmi;length={};crc32=0x{:08x};encoding=base64\",{{\"\n{}\n\"}})\n",
                    bytes.len(),
                    crc32(&bytes),
                    base64_encode(&bytes)
                );
                extra.push((name.clone(), body));
                format!("object(\"{name}\")")
            }
            other => {
                self.gap(format!("ExportText of a {} value is not implemented (null)", other.kind_name()));
                "null".into()
            }
        }
    }
}
