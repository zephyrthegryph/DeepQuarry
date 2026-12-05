//! A generation's patch base on disk (see `crate::variant_spill`): written before the base would be dropped, and when a full
//! build replaces it with a base of other program text; restored lazily at admission, by program text.
use super::*;
use std::path::PathBuf;

/// Restored bases dropped after their admission declined (`release_declined_restored_base`), for the tests.
static RELEASED_DECLINED_BASES: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
/// Writes of replaced bases still running (`spill_replaced`); a restore waits for them.
static PENDING: std::sync::Mutex<Vec<std::thread::JoinHandle<()>>> = std::sync::Mutex::new(Vec::new());

/// Where this variant's stored base lives, and what is known of the file.
#[derive(Default)]
pub(super) struct SpillState {
    /// Directory and key of the variant's file, set by each request of the variant (`attach_spill`).
    target: Option<(PathBuf, u128)>,
    /// What the file held when this generation last looked or wrote.
    stored: Option<crate::variant_spill::Header>,
    /// The file and image digest of the base this generation last restored (`restore_patch_base`), while that base may
    /// still be the slot's: dropping it loses nothing that file does not hold (`release_declined_restored_base`).
    restored: Option<(u128, u128)>,
}

impl RetainedGeneration {
    /// Wait for every replaced base still being written (`spill_replaced`): a one-shot process joins them before it exits.
    pub fn wait_for_spills() {
        let pending = std::mem::take(&mut *PENDING.lock().unwrap_or_else(|e| e.into_inner()));
        for handle in pending {
            let _ = handle.join();
        }
    }
    /// Tell this generation which file holds its variant's stored patch base (the directory is the cache root's spill
    /// directory, the key says which variant). Idempotent per request; looks at the file's header once per target.
    pub fn attach_spill(&self, directory: PathBuf, key: u128) {
        if !crate::variant_spill::enabled() {
            return;
        }
        let mut state = self.spill.lock().unwrap_or_else(|e| e.into_inner());
        if state.target.as_ref().is_some_and(|(known, known_key)| *known == directory && *known_key == key) {
            return;
        }
        state.stored = crate::variant_spill::peek(&directory, key);
        if let Some(header) = &state.stored {
            crate::daemon_eprintln!(
                "native variant spill: stored patch base found image={:032x} bodies={} bytes={}",
                header.dmb_hash,
                header.text_key.1,
                header.image_bytes
            );
        }
        state.target = Some((directory, key));
    }

    /// The stored base's image digest, while the base is on disk and not in memory.
    pub(super) fn stored_image_hash(&self) -> Option<u128> {
        self.spill.lock().unwrap_or_else(|e| e.into_inner()).stored.as_ref().map(|header| header.dmb_hash)
    }

    /// Write the published patch base to this variant's file, unless that file already holds this image. Returns what was
    /// written (for the log). Run before idle tiers and variant stashes drop the base.
    pub(crate) fn spill_patch_base(&self, workers: usize) -> Option<String> {
        let (directory, key) = self.spill.lock().unwrap_or_else(|e| e.into_inner()).target.clone()?;
        let slot = self
            .publication
            .with_published(|old| old.patch.lock().unwrap_or_else(|e| e.into_inner()).clone())
            .unwrap_or_else(|| self.patch.lock().unwrap_or_else(|e| e.into_inner()).clone());
        let (Some(base), Some(link), Some(image)) = (slot.base.as_ref(), slot.link.as_ref(), slot.image.as_ref()) else {
            return None;
        };
        let hash = image.rows.image().content_hash();
        // The file is read again, not taken from what this generation last saw: another compile root's session stores the same
        // variant's file (`variant_spill::key`), so the image it last saw there may have been replaced since.
        let stored = crate::variant_spill::peek(&directory, key);
        let already = stored.as_ref().is_some_and(|header| header.dmb_hash == hash);
        self.spill.lock().unwrap_or_else(|e| e.into_inner()).stored = stored;
        if already {
            return Some(format!("image {hash:032x} already stored"));
        }
        let message = match crate::variant_spill::write(&directory, key, key, base, link, slot.fields.as_ref(), image, workers) {
            Ok(written) => {
                self.spill.lock().unwrap_or_else(|e| e.into_inner()).stored = crate::variant_spill::peek(&directory, key);
                let evicted = crate::variant_spill::evict(&directory, None);
                format!(
                    "stored image {hash:032x} bodies={} {:.1} MB in {:.2}s{}{}",
                    base.text_key().1,
                    written.bytes as f64 / 1e6,
                    written.seconds,
                    if evicted.is_empty() { "" } else { "; " },
                    evicted
                )
            }
            Err(error) => format!("not stored: {error}"),
        };
        crate::daemon_eprintln!("native variant spill: {message}");
        Some(message)
    }

    /// After a whole-program compile: store its patch base to the file of its program text (`variant_spill::text_key`, which
    /// `restore_patch_base` looks up), unless that file already holds this very image. A patch writes nothing (the base it
    /// patched from serves the next body edit as well); every whole compile writes, because the text key is not the whole
    /// identity of a declaration set (two sets with the same key were seen, 2026-11-28): skipping the write when a file of the
    /// same key existed left a base admission then declined ("answers changed"), so every later edit compiled whole. Run by the
    /// daemon after its reply and by an opted-in one-shot compile before it exits, so a later process finds a base even when this
    /// one never drops its own (a crash, a kill, a reboot).
    pub(crate) fn spill_patch_base_after_whole_compile(&self, workers: usize) -> Option<String> {
        let (directory, key) = self.spill.lock().unwrap_or_else(|e| e.into_inner()).target.clone()?;
        let slot = self
            .publication
            .with_published(|old| old.patch.lock().unwrap_or_else(|e| e.into_inner()).clone())
            .unwrap_or_else(|| self.patch.lock().unwrap_or_else(|e| e.into_inner()).clone());
        let (Some(base), Some(link), Some(image)) = (slot.base.as_ref(), slot.link.as_ref(), slot.image.as_ref()) else {
            return None;
        };
        let text = base.text_key();
        let file = crate::variant_spill::text_key(key, text, base.declarations());
        let hash = image.rows.image().content_hash();
        if crate::variant_spill::peek(&directory, file).is_some_and(|header| header.dmb_hash == hash) {
            return Some(format!("image {hash:032x} already stored"));
        }
        let message = match crate::variant_spill::write(&directory, file, key, base, link, slot.fields.as_ref(), image, workers) {
            Ok(written) => {
                let evicted = crate::variant_spill::evict(&directory, None);
                format!(
                    "stored the base of this whole compile bodies={} {:.1} MB in {:.2}s{}{}",
                    text.1,
                    written.bytes as f64 / 1e6,
                    written.seconds,
                    if evicted.is_empty() { "" } else { "; " },
                    evicted
                )
            }
            Err(error) => format!("base of this whole compile not stored: {error}"),
        };
        crate::daemon_eprintln!("native variant spill: {message}");
        Some(message)
    }

    /// Store a base a full build replaced (its program text differs from the new base's), keyed by that text, on a thread
    /// of its own: the request does not wait for the write.
    pub(super) fn spill_replaced(&self, replaced: Arc<PatchSlot>) {
        let Some((directory, key)) = self.spill.lock().unwrap_or_else(|e| e.into_inner()).target.clone() else {
            return;
        };
        let (Some(base), Some(link), Some(image)) = (replaced.base.clone(), replaced.link.clone(), replaced.image.clone()) else {
            return;
        };
        let file = crate::variant_spill::text_key(key, base.text_key(), base.declarations());
        if crate::variant_spill::peek(&directory, file).is_some_and(|header| header.dmb_hash == base.dmb_hash()) {
            return;
        }
        let fields = replaced.fields.clone();
        let spawned = std::thread::Builder::new().name("dmbc-spill".into()).spawn(move || {
            let message = match crate::variant_spill::write(&directory, file, key, &base, &link, fields.as_ref(), &image, 2) {
                Ok(written) => format!(
                    "stored the replaced base bodies={} {:.1} MB in {:.2}s",
                    base.text_key().1,
                    written.bytes as f64 / 1e6,
                    written.seconds
                ),
                Err(error) => format!("replaced base not stored: {error}"),
            };
            crate::daemon_eprintln!("native variant spill: {message}");
            let _ = crate::variant_spill::evict(&directory, None);
        });
        match spawned {
            Ok(handle) => PENDING.lock().unwrap_or_else(|e| e.into_inner()).push(handle),
            Err(error) => crate::daemon_eprintln!("native variant spill: replaced base not stored: {error}"),
        }
    }

    /// Make the patch base one whose program text is the request's (`wanted`, from `OutputBase::text_key`): the live one
    /// if it is, else the variant's stored base or the stored base of that text and of the request's declaration identity
    /// (`declarations`; written when a full build replaced it or after a whole compile). A stored base of other
    /// declarations is never restored: its admission would decline (`QueryDb::prove_facts`) after decoding it. A live base
    /// of other text is stored before it is swapped out. Returns whether a base was installed.
    pub(crate) fn restore_patch_base(&self, wanted: (u128, usize), declarations: u128) -> bool {
        let Some((directory, key)) = self.spill.lock().unwrap_or_else(|e| e.into_inner()).target.clone() else {
            return false;
        };
        let live = self.patch.lock().unwrap_or_else(|e| e.into_inner()).clone();
        if live.base.as_ref().is_some_and(|base| base.text_key() == wanted) {
            return false;
        }
        // A replaced base still being written may be the one this request wants.
        let pending = std::mem::take(&mut *PENDING.lock().unwrap_or_else(|e| e.into_inner()));
        for handle in pending {
            let _ = handle.join();
        }
        let wanted_key = (wanted.0, wanted.1 as u64);
        let file = [key, crate::variant_spill::text_key(key, wanted, Some(declarations))].into_iter().find(|&file| {
            crate::variant_spill::peek(&directory, file).is_some_and(|header| {
                header.text_key == wanted_key && header.declarations.is_none_or(|stored| stored == declarations)
            })
        });
        let Some(file) = file else {
            if let Some(header) = crate::variant_spill::peek(&directory, key) {
                crate::daemon_eprintln!(
                    "native variant spill: the stored base is not this program's (text {:032x}/{} wanted {:032x}/{}, declarations {:?} wanted {:032x})",
                    header.text_key.0,
                    header.text_key.1,
                    wanted_key.0,
                    wanted_key.1,
                    header.declarations.map(|identity| format!("{identity:032x}")),
                    declarations
                );
            }
            return false;
        };
        self.install_stored(&directory, key, file, &live)
    }

    /// The declaration identities of this variant's stored bases, newest first: the trees a request of the variant with
    /// no stored base of its own program text may take as the front end's predecessor
    /// (`RetainedSemanticTree::hint_predecessors`), so that an edit relative to one of them (appended callables) patches
    /// that base (`restore_patch_base_of_tree`).
    pub(crate) fn stored_declaration_sets(&self) -> Vec<u128> {
        let Some((directory, key)) = self.spill.lock().unwrap_or_else(|e| e.into_inner()).target.clone() else {
            return Vec::new();
        };
        let mut identities = Vec::new();
        for header in crate::variant_spill::of_variant(&directory, key) {
            if let Some(identity) = header.declarations.filter(|identity| !identities.contains(identity)) {
                identities.push(identity);
            }
        }
        identities
    }

    /// Make the patch base the variant's stored base built from the tree of declaration identity `identity` (the
    /// predecessor the front end computed this request's edit from, `appended_callables().from_identity`), unless the live
    /// base already is. Returns whether a base was installed.
    pub(crate) fn restore_patch_base_of_tree(&self, identity: u128) -> bool {
        let Some((directory, key)) = self.spill.lock().unwrap_or_else(|e| e.into_inner()).target.clone() else {
            return false;
        };
        let live = self.patch.lock().unwrap_or_else(|e| e.into_inner()).clone();
        if live.base.as_ref().is_some_and(|base| base.shape.tree_identity == identity) {
            return false;
        }
        let pending = std::mem::take(&mut *PENDING.lock().unwrap_or_else(|e| e.into_inner()));
        for handle in pending {
            let _ = handle.join();
        }
        let Some(file) = crate::variant_spill::of_variant(&directory, key)
            .into_iter()
            .find(|header| header.declarations == Some(identity))
            .map(|header| header.key)
        else {
            crate::daemon_eprintln!("native variant spill: no stored base of tree {identity:032x}");
            return false;
        };
        crate::daemon_eprintln!("native variant spill: restoring the stored base of predecessor tree {identity:032x}");
        self.install_stored(&directory, key, file, &live)
    }

    /// Read `file` and install it as the patch base in place of `live` (stored first when it is a base of its own).
    fn install_stored(&self, directory: &std::path::Path, key: u128, file: u128, live: &PatchSlot) -> bool {
        let Some(header) = crate::variant_spill::peek(directory, file) else {
            return false;
        };
        let started = std::time::Instant::now();
        let restored = match crate::variant_spill::read(directory, file) {
            Ok(restored) => restored,
            Err(error) => {
                crate::daemon_eprintln!("native variant spill: stored base unreadable: {error}");
                return false;
            }
        };
        let mut slot = self.patch.lock().unwrap_or_else(|e| e.into_inner());
        if slot.base.as_ref().map(|base| base.dmb_hash()) != live.base.as_ref().map(|base| base.dmb_hash()) {
            return false;
        }
        let previous = std::mem::replace(
            &mut *slot,
            PatchSlot {
                link: Some(Arc::new(restored.link)),
                fields: restored.fields,
                base: Some(Arc::new(restored.base)),
                image: Some(Arc::new(restored.image)),
                replaced: None,
            },
        );
        drop(slot);
        if previous.base.is_some() && previous.image.is_some() && previous.link.is_some() {
            self.spill_replaced(Arc::new(previous));
        }
        {
            let mut state = self.spill.lock().unwrap_or_else(|e| e.into_inner());
            if file == key {
                state.stored = Some(header.clone());
            }
            state.restored = Some((file, header.dmb_hash));
        }
        crate::daemon_eprintln!(
            "native variant spill: restored patch base image={:032x} bodies={} {:.1} MB in {:.2}s",
            header.dmb_hash,
            header.text_key.1,
            header.image_bytes as f64 / 1e6,
            started.elapsed().as_secs_f64()
        );
        true
    }

    /// After the request declined to patch on a base this generation restored from disk: drop it from the slot now instead
    /// of holding it through the whole compile that follows (the restored base and its decoded tables are about 1 GB on the
    /// production tree, and the whole compile replaces it at publication anyway). Only a base its stored file still holds
    /// is dropped, so a later request restores the same one again; a live base (built in this process) is kept, it may
    /// exist nowhere else. The free runs on a helper thread, off the request's path.
    /// How many restored bases this process released after a declined admission (for the tests).
    #[cfg(test)]
    pub(crate) fn released_declined_bases() -> u64 {
        RELEASED_DECLINED_BASES.load(std::sync::atomic::Ordering::Relaxed)
    }
    pub(crate) fn release_declined_restored_base(&self) -> bool {
        let (target, restored) = {
            let state = self.spill.lock().unwrap_or_else(|e| e.into_inner());
            (state.target.clone(), state.restored)
        };
        let (Some((directory, _)), Some((file, hash))) = (target, restored) else {
            return false;
        };
        let mut slot = self.patch.lock().unwrap_or_else(|e| e.into_inner());
        if slot.base.as_ref().is_none_or(|base| base.dmb_hash() != hash) {
            return false;
        }
        if !crate::variant_spill::peek(&directory, file).is_some_and(|header| header.dmb_hash == hash) {
            return false;
        }
        let released = std::mem::take(&mut *slot);
        drop(slot);
        self.spill.lock().unwrap_or_else(|e| e.into_inner()).restored = None;
        RELEASED_DECLINED_BASES.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let freed = std::thread::Builder::new().name("dmbc-free-base".into()).spawn(move || drop(released));
        if let Err(error) = freed {
            crate::daemon_eprintln!("native variant spill: could not free the declined base on a helper thread: {error}");
        }
        crate::daemon_eprintln!("native variant spill: released the declined restored base image={hash:032x}");
        true
    }
}
