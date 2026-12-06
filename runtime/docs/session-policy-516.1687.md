# BYOND 516.1687 session policy

This note records behavior that belongs above individual packet codecs. It is
based entirely on the checked-in controlled capture/probe corpus; no BYOND
process was started for this analysis.

## Failure matrix

| Condition | Observed response |
| --- | --- |
| Handshake shorter than the required baseline | unencrypted rejection reason 5, minimum version 490 |
| Wrong initial packet type | silent close/reset |
| Empty phase-one `0x001a` | encrypted disconnect reason 6 |
| Wrong packet type while awaiting phase one | silent close/reset |
| Wrong phase-two type | encrypted disconnect reason 2 |
| Opaque bytes on correct phase-two `0x00b7` | accepted, including 256 bytes |
| Wrong/reused encrypted sequence | silent reset |
| Unknown active selector | silent reset |
| Out-of-range resource registration | encrypted disconnect reason 2 |
| Bad RUNSUB checksum | encrypted disconnect reason 11 |

Ordinary post-key reasons are a strict two-byte enum (`0` clean, `2` rejected
packet, `6` invalid initialization, `11` checksum failure); unknown values are
preserved. Pre-key rejection is a different strict six-byte structure. Its
reason `5` means that the required handshake baseline was too short and its
following `u32le` advertises minimum version 490. Both packet forms are terminal
in the pinned client. Failures listed as silent reset do not have a hidden
disconnect code and must not be encoded as one.
| Early verb or Topic during initialization | packet dropped; initialization continues |

`protocol::session::official_516_1687_failure_disposition` exposes this matrix
without conflating framing, sequencing, and semantic errors.

## Reconnection and idle behavior

Fresh handshakes succeeded after clean quit, reset, and abandoned partial-frame
connections. This proves daemon-wide state was not poisoned, but does not show
session restoration. The supported model is therefore `FreshHandshake`; no
resume token or transferable authenticated session has been identified.

Conformance tests interleave independent sessions with different initial
sequences and resource selections. A malformed resource request consumes only
its own connection's sequence (the established framed-packet rule), changes
neither client's selection, and cannot affect the peer's expected sequence. A
new reconnect state begins at `AwaitPhaseOne` with no selected resource.

Identity authorization is caller policy rather than a hardcoded captured
credential. `accept_packet_with_phase_one_verifier` strictly decodes the
target phase-one form, then invokes `ClientPhaseOneIdentityVerifier5161687`.
A policy rejection remains in `AwaitPhaseOne`, is reported as the pinned
reason-6 class, and consumes the already validated encrypted sequence.

Active `SessionAction::InvokeVerb` and `SessionAction::PromptReply` retain the
owned shared typed value and expose `resolve_reference()`. The server supplies
the declaration-derived MOB/OBJ/TURF/AREA mask and its per-connection
`ClientReferenceRegistry`; only a registered, class-compatible packed tag-3
key resolves. This is the population contract until the stock DreamDaemon
allocator path is recovered. It deliberately performs no lifecycle-reference
fallback and no label-based object lookup.
Resource-request sentinel and reserved-field invariants are validated at this
session boundary rather than relying on a later server encoder.

An initialized connection remained open for 300 seconds without an
application-level keepalive in either direction. The 300-second duration is
exposed as an observed lower bound, not as an invented timeout. No application
idle deadline is required for wire compatibility. Deployments may choose a
host-level inactivity policy independently.
The synthetic peer sent nothing after initialization and waited in one
300-second read. No server frame arrived: any frame would have completed that
read and started a fresh timeout, extending the process beyond the observed
clean first-timeout exit. Both processes remained alive at 25-second polling
increments through 300 seconds. Sanitized timing evidence is retained in
`captures/official-516.1687-idle-300s.evidence.json.txt`.

RustyDream therefore applies no application idle deadline by default: an
initialized connection remains pending until the peer closes or protocol
handling terminates it. This removes the earlier incompatible 15-second
prototype timeout. Deployments may layer a transport timeout outside the
protocol implementation without presenting it as target behavior.
`IdleTimeoutEvidence::UnknownAboveObservedLowerBound` records the exact
300-second lower bound, while `application_idle_deadline_ms_516_1687()` returns
`None`; neither API turns the observation into an official timeout.
`IDLE_DEADLINE_LAYER_516_1687` classifies any configured inactivity deadline
as `HostOperationalPolicy`.

Offline analysis of the pinned binaries closes the protocol-impact question.
`byondcore.dll` exports `SocketLib::WaitForSocketIO(long,bool)` at RVA
`0x2bab20`. Its entry stores the caller's `long` argument, builds read/write
descriptor sets, and at `0x2baca2..0x2bacc2` calls Winsock ordinal 18
(`select`) with that caller-derived timeout. A zero result exits normally; it
does not select a client, emit selector `0x0000`, or call a disconnect branch.
The same DLL imports generic clock/timer functions and Dream Seeker contains a
`pager://ready?timeout=1` string, but neither is linked to the game-session
receiver. No keepalive/heartbeat string, outer selector, per-client idle
configuration, or timeout-specific disconnect code was recovered. The exact
search boundary and addresses are retained in
`docs/idle-policy-static-516.1687.json`.

## Authentication boundary

The non-guest phase-one body is always fifty bytes in the desktop corpus and splits into
23 opaque bytes, one world-scoped `u32le`, a persistent sixteen-byte client
token parsed from 32 hexadecimal configuration characters, a non-guest
opaque byte, non-guest identity-form byte `0x16`, and five further opaque bytes. Static client control
flow selects `0x1a` after `IsGuest()`. Static tracing now proves its full
63..82-byte grammar: `ff`, canonical decimal Steam account id, `@steam\0`, and a
little-endian guest CRC before the selector. The strict codec and malformed
tests cover that serializer, but no retained genuine guest packet or live
DreamDaemon acceptance result exists. An
authentication-enabled fixture also changes a phase-two feature bit. Neither
observation assigns a defensible ckey, guest flag, credential, or reconnect
boundary. The token is therefore not labeled as an authentication credential.

## Typed handshake policy additions

The API records prior connection endings explicitly (`CleanQuit`,
`SilentReset`, `AbandonedPartialHeader`, and `AbandonedPartialPayload`) and maps
every proven case to `FreshHandshake`; this is not session resume support.

The pinned target validator requires client version 516 and minor 1687 while
allowing version-dependent extension bytes and any advertised minimum not
above 516. The server's two observed one-byte flags are exposed as typed
permanent-port and DMB-EX present/absent values, retaining unfamiliar values as
`Unknown`. In the third byte, bit `0x02` selects the pinned client's alternate
ID-width readers; the other bits remain lossless and opaque. All retained
handshakes use raw value `1`, so this feature is disabled in the corpus.
`InteractiveServerHandshake::validate_516_1687()` composes these facts for the
normal-width implementation: version must be 516, the advertised minimum
cannot exceed 516, the first two flags must be Boolean, and capability bit
`0x02` is rejected until alternate-width packet codecs exist. Other capability
bits remain lossless because the pinned reader clears only `0x02`.
The raw server capability byte in every retained successful target handshake
is `0x01`. This is exposed as an observed-profile constant, not a meaning for
bit zero. Likewise, no client capability-word bit is named: exact
`0xc0a00000` matching and bit-difference diagnostics are kept separate from
the forward-compatible target validator.

Server padding remains predicate-terminated rather than fixed-length. The
decoder accepts an explicit maximum padding-word count, with a conservative
default, so a missing terminator cannot cause unbounded scanning. It still
requires a nonempty run, exactly one final terminating word, a key contribution
between the runs, and exact plaintext exhaustion.
A generation helper consumes caller-provided candidate words only through the
first terminator and requires an explicit limit no greater than the decoder's
default maximum. Static analysis proves the stopping rules, but not an entropy
distribution requirement.
