# BYOND oracle probes needed

RustyDream deliberately does not guess these observable DreamDaemon semantics:

Observed in `fixtures/byond-516/vm-semantics` and covered by VM tests:

- Basic `text2num()` prefix parsing for empty, whitespace, decimal, and trailing-junk inputs.
- Associative keys participating in numeric list order and removal reindexing.
- Deleted references comparing/branching as null.
- `waitfor = FALSE` running immediately until its first yield.

Still requiring narrower probes:

- Numeric coercion of exponent forms, infinities, NaNs, signed zero, and non-ASCII whitespace.
- Equality and associative-list key identity across numbers, strings, paths, resources, and deleted refs.
- List replacement/removal ordering, numeric-key collisions, out-of-range indexing, and mutation during enumeration.
- Exact `src`/`usr` propagation through verbs, callbacks, `spawn`, `call()`, and parent calls.
- Proc override selection with duplicate definitions, verb/proc collisions, and path-qualified calls.
- Deleted datum reference truthiness, field reads/writes, delayed collection, and `Del()` reentrancy.
- Constructor/New ordering and visibility of partially initialized objects.
- `spawn(0)`, negative delays, fractional delays, `sleep(0)`, `waitfor`, and tick-lag rounding.
- Runtime-error propagation across synchronous calls, `waitfor = FALSE`, and spawned fibers.
- Scheduler ordering among sleepers, newly spawned work, client input, world ticks, and shutdown.

Each item should gain a focused DM probe and official DreamDaemon observation before its behavior is made compatibility-sensitive.
