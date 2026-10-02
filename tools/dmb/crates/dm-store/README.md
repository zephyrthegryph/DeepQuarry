# Compiler persistence

`dm-store` provides one namespace/key interface for compiler facts, metadata,
immutable blobs and negative read dependencies. Batch a complete compiler stage
with `read_many`; do CPU work after it returns; publish related records with one
`commit`. A witness records both present values and missing keys. Changed values,
deletions and newly created keys reject the entire commit without partial writes.

redb does not provide this crate's independent-process sharing. An OS file lock
serializes database ownership. Batches share short connection leases under that lock; the database closes
before the lock is released. Multiple processes can use the same store, but
their database operations serialize. Compilation and analysis run outside it.
No persistent process owns the database or brokers other clients.

The default redb cache is 16 MiB; `with_limits` allows 1–64 MiB. Acquisition has a
30-second default timeout and accepts an `AtomicBool` cancellation flag. Read/write batches are capped at 64,000 records and 128 MiB.
Namespace snapshots report incomplete coverage explicitly when either cap is hit. Schema checks use read transactions; initialization
alone writes the schema. Commits retain redb's durable defaults. A killed process
releases the OS lock, and the next database open uses redb's recovery mechanism.

All record payloads carry an internal SHA-256 envelope. Write encoding happens before database ownership; bounded read
verification happens while the read transaction observes the exact row. The schema rejects older or
unknown envelope formats instead of guessing.

Keys in `blob-v1` must equal the SHA-256 of their bytes. `read_blobs` checks that
identity again. Other namespaces remain opaque to the store. All processes must
use this API and the same database path; bypassing its lock is unsupported.

Focused tests cover schema incompatibility, immutable blob identity, negative
dependencies, atomic conflict rejection, restart, timeout and cancellation. The
Windows six-process test executes 48 read/commit batches containing 3,072 writes;
its initial debug run took 5.49 seconds. This is correctness and bounded-contention
evidence, not a compiler performance claim.

## Packed named records

`PackedRecords` packs record bytes into immutable SHA pages (at most1,024 rows
and8MiB per page). A36-byte locator is a checksum-protected, independent named
row in the same transactional database. A write publishes pages and locators in
one transaction; it neither reads nor rewrites a whole hash bucket. Concurrent
writers preserve unrelated names, and the last committed writer wins for the
same name. The private transaction allows64,000 named records plus up to1,024
page rows; the public Store write limit remains64,000 changes.

Locator reads use bounded windows of at most4,096 names and8MiB encoded-key
scratch. Only requested record pages are hydrated. A missing locator is a cache
miss; a corrupt locator or missing/corrupt referenced page is an error. The v3
locator namespace is reserved for this internal direct-row codec. Older bucket
and v2 locator namespaces are optional caches and are not eagerly migrated.
There is no second locator index cache: redb provides the index.

Named locator replacement does not reclaim old immutable named pages. Raw
unreferenced Store payloads can be collected through the explicit bounded
`Store::maintain_payloads` API (schema4). Durable reference-count migration
completes before deletion is enabled; writers update counts transactionally.
Maintenance never removes named records, packed pages or DAG roots. General
root/child reachability and packed-page reclamation remain open; separate
locator/page reads prohibit immediate page deletion across concurrent readers.
Freed redb pages are reusable; maintenance does not shrink the database file.

`dm-compile cache-maintain STORE.redb [STEPS]` advances at most256 rows and8MiB
per transaction, default one step. The explicit path must already exist. This
is maintenance outside the compiler hot path. Steps are capped4096; reruns
resume durable progress. Older writers reject the upgraded schema.

Packed record pages preserve caller order (last duplicate wins). Verified page
handles share an aggregate64MiB process cache. Every reuse observes the current
authenticated named head in a fresh transaction; exact payload SHA and length
must match. Cached handles avoid redundant payload copies/hash work, while
selected locator slots/keys and hydration budgets remain checked. Compact
summary records must be packed separately from large executable payloads to
avoid read amplification.

Separate processes serialize database ownership through the Store lock and
short leases; this is not simultaneous multi-writer redb access. Six-worktree
concurrency and semantic correctness have not been verified. Benchmarks and
remaining limitations are recorded in `../../DAG_MIGRATION_20261002.md`.

Packed query pages use the private pages-v2/locators-v4 storage domains. Pages of at least4KiB use an authenticated LZ4 envelope only when it saves at least12.5%; raw pages retain the ordinary row codec. The stored envelope is SHA-authenticated before decoding, and declared decoded size is checked against8MiB before allocation. All row, key, slot and requested-payload budgets remain enforced after decompression. These private storage domains rebuild previous packed accelerators; producer-level direct-record fallback remains available where implemented. Compression does not alter semantic query identities. Process page-cache accounting uses authenticated stored bytes; one bounded decode window is temporary.
