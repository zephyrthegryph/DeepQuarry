# RustyDream savefiles

This crate implements DM-facing savefile behavior and a versioned,
protocol-neutral persistence format. It does **not** claim to read or write
BYOND's proprietary binary savefile format. `export_text` and `import_text`
use the same tagged JSON value representation as the RustyDream container, not
BYOND's textual `ExportText` syntax. A separately evidenced codec can be added
without changing the runtime API.

See [COMPATIBILITY.md](COMPATIBILITY.md) for the audited OpenDream behavior
matrix, representable conformance surface, and exact DM/ECS integration
blockers.
