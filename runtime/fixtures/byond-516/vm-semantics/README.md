# VM semantics oracle

This world records small, label-oriented observations from official BYOND
516.1687. `expected.json` is machine-readable and must only be changed from
`pending_official_run` using output produced by that exact runtime.

The probe covers conservative coercion boundaries, ordered/associative list
mutation, datum deletion, and scheduler ordering for `spawn(0)`, `sleep(0)`,
and `waitfor = FALSE`.
