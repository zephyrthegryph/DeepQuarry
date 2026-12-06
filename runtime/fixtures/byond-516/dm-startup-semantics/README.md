# DM startup semantics fixtures

These fixtures separate two kinds of conformance evidence:

- `locally-asserted.json` records behavior that RustyDream may test without a
  new DreamDaemon observation. Every value is either an ordinary, unambiguous
  language operation or is already recorded by the pinned 516.1687
  `vm-semantics` oracle.
- `oracle-needed.json` inventories compatibility-sensitive cases whose result
  or ordering must not be guessed. The matching labels are emitted by
  `startup_semantics.dm`, but the JSON deliberately contains no expected
  values.

The Rust tests only audit fixture completeness and this separation. They do
not launch BYOND. To promote an oracle case, capture output from the pinned
official runtime using the repository's controlled process, preserve that
observation as a versioned artifact, and only then move the label into the
locally asserted set.

The probe focuses on startup blockers: list identity and indexing, numeric and
text natives, inherited proc calls, initialization order, and cooperative
scheduling.
