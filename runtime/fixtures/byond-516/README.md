# BYOND 516.1687 protocol fixtures

`protocol_probe.dme` is intentionally tiny. Each later protocol experiment
should add one isolated action or field and identify it in the capture manifest.
It disables account authentication so local captures do not contain reusable
BYOND credentials.

`resource_probe.dme` uses a uniquely named harmless text resource with
`browse_rsc()` and opens a minimal browser window. Increment the resource name
instead of deleting the user's global BYOND cache when a guaranteed cache miss
is needed.

`distinct_dmi_order_ab.dme` and `distinct_dmi_order_ba.dme` contain the same
two byte-distinct icon resources but reverse both compile-time use and
`browse_rsc()` order. They pin the relationship among compiler cache IDs,
`0x00fe` registration indices, and `0x0026` icon resource indices.

`map_probe_2x1.dme`, `map_probe_1x2.dme`, and `appearance_probe.dme` are
single-variable differential fixtures for the map/appearance bootstrap. They
are compatible with the GUI-free `rd-headless-bootstrap` synthetic client.
Compile them with BYOND 516.1687, start DreamDaemon hidden on a loopback port,
then run:

```text
cargo run -p rustydream-conformance --bin rd-headless-bootstrap -- 127.0.0.1:PORT
```

The tool performs encrypted initialization and prints decrypted server packet
bodies. It has no Dream Seeker, keyboard, mouse, or window-focus integration.

For repeatable differential runs against an already-running loopback server,
build the conformance binaries and use the manifest-driven batch runner:

```text
cargo build -p rustydream-conformance --bins
cargo run -p rustydream-conformance --bin rd-headless-batch -- \
  fixtures/byond-516/headless-batch.example.json --dry-run
cargo run -p rustydream-conformance --bin rd-headless-batch -- \
  fixtures/byond-516/headless-batch.example.json
```

`rd-headless-batch` only starts the sibling `rd-headless-bootstrap` executable,
accepts loopback targets, runs cases sequentially, supplies no stdin, and saves
separate stdout/stderr transcripts plus a JSON summary. It never starts or
controls DreamDaemon or DreamSeeker. Use `--dry-run` before every changed
manifest. A batch assumes the fixture world can accept a fresh connection for
each case; use separate manifests when a world has persistent experimental
state.

`verb_args_probe.dme` isolates zero-, text-, numeric-, nullable-, defaulted-,
choice-list-, and two-argument verb registrations.
`rd-headless-bootstrap --invoke-verb INDEX` can invoke the zero-argument form
with a six-byte `0x0002` body. Ending there also exercises omission and DM
defaulting for the nullable/defaulted forms. Non-null argument serialization is
deliberately still treated as unknown; raw differential bodies can be sent with
`--invoke-payload-hex`.

`prompt_probe.dme` issues one delayed nullable text `input()` after login and
prints the returned value. It is intended for headless server-packet and reply
differentials; it does not require a GUI client.

`extended_transport_probe.dme` registers the already-built synthetic-client
binary as a deliberately large `browse_rsc()` resource. Requesting it with
`rd-headless-bootstrap --request-resource ID --download-transfer PATH` forces
stock DreamDaemon's `0x00a0` extended envelope without starting Dream Seeker.
The checked-in sanitized observation retains only exact outer headers and
decoded lengths; transferred executable bytes are not retained.

`filter_type_matrix_probe.dme` assigns each accepted 516 filter name alone at
five-tick intervals. It is intended for the GUI-free synthetic client and
retains the resulting decrypted `0x0026` matrix under
`captures/headless-filter-type-matrix-516.1687`.

`filter_constraint_probe.dme` varies representative finite float and flag
inputs for blur, outline, wave, and ripple. Its GUI-free retained differential
is under `captures/headless-filter-constraints-516.1687`.

`appearance_constraint_probe.dme` covers overflow/non-finite filter production
and uncommon appearance numeric assignments. Its retained GUI-free stream and
compiler conclusions are under `captures/headless-appearance-nonfinite-516.1687`.
