# BYOND 516.1687 guest phase-one validation

This directory contains a GUI-free synthetic-client matrix against a hidden,
explicitly tracked DreamDaemon 516.1687 running `protocol_probe.dmb` on
loopback. `summary.json` is the batch result; each case has its own stdout and
stderr transcript. The launched daemon was stopped by its exact PID after the
matrix.

The non-guest control completed initialization. Every guest case received
initialization rejection `type=0x0000 len=2 hex=0600`. Cases cover Steam IDs
0, 1, 123456789, and `u64::MAX`, arbitrary CRCs 0, 1, and `ffffffff`, plus
CRC-32/MPEG-2 values derived from both lowercase and uppercase spellings of
the baseline persistent token. Static analysis subsequently showed that the
target server's virtual guest-policy method returns false, explaining why all
guest cases reject before the CRC variants can be distinguished. Even where a
server permits guests, a separate server-held authentication/certificate path
follows the structural phase-one parse.

The matrix manifest is `fixtures/byond-516/guest-phase-one-matrix.json`.
