# Phase-one common-identity static boundary (516.1687)

This audit uses the pinned `byondcore.dll` version `5.0.516.1687`, size
4,481,536, SHA-256
`4FF6F320D0C63F006F9330CF2A8DDF855EE46C2D5952AAE2A0E38E2DA9AE1AA4`.
It performs no registry, credential-store, token-store, or GUI access.

## Reproducible call-flow boundary

The phase-one builder starts at VA `0x1003c550`. Re-disassemble the bounded
producer region from a separately supplied copy whose hash matches above:

```text
llvm-objdump --disassemble --start-address=0x1003c550 --stop-address=0x1003ca00 byondcore.dll
```

The builder selects outer packet `0x001a` and serializes the common 23-byte
region before the independently traced world-scoped word, parsed 16-byte
persistent token, and suffix. The common region reaches the generic encrypted
phase-one transport unchanged; framing adds the phase-one checksum/sequence
envelope but does not provide a second semantic interpretation of those 20
bytes.

The exact producer edge is now closed. At `0x1003c5d3..0x1003c5e6`, the
builder calls `0x102bc3f0` on the process-global identity/session object at
`0x1041c294`. That accessor returns the object's pointer and length fields at
`+0x44` and `+0x48`; `0x1003c6c9..0x1003c6d5` copies that byte range into the
packet. The object is zero-initialized through
`0x100012f2 -> 0x102bc290 -> 0x102bc410`.

The surrounding writer overloads remove a misleading alternative reading of
the builder: `0x102b8510` is the arbitrary `(pointer,length)` copy, whereas
`0x102b84e0` writes one byte and `0x102b8650` writes one four-byte value.
Consequently the 20-byte field belongs to the copied service buffer; the later
calls at `0x1003c707`, `0x1003c725`, and `0x1003c73f` cannot be its producer.

The bytes are populated earlier by the response parser at `0x102bc590`.
Its successful branch allocates a destination, stores its pointer/length at
`+0x44/+0x48`, and invokes the callback-driven decoder at `0x102bd910`.
Callers at `0x10038011`, `0x100382ae`, `0x1003839a`, `0x10119c11`,
`0x102c0d27`, `0x102c22bf`, and `0x102c4af6` establish that this is a shared
service-response container rather than a packet-local digest construction.
The same container has indexed identity/account strings: accessor
`0x102bc340` is used by the ckey-adjacent configuration path at
`0x1007ee04..0x1007ee38`. This proves the account-service boundary, but not a
specific account namespace or a binding between any indexed string and the
opaque proof bytes.

The caller at `0x10037f40` obtains an opaque response string through
`0x102bb960` (`0x10037fe9..0x10038011`) and passes its complete byte length to
`0x102bc590`. The response container then validates through `0x102bc6f0` at
`0x1003808a`. This closes a request/response-container boundary, but the
callee names emitted by public symbols are misleading offsets into shared
network code, and this path does not statically expose a defensible hostname,
port, HTTP route, or request tag. Generic Hub and HTTPS strings elsewhere in
the image therefore are not assigned to this proof exchange.

The decoded container is a tagged family selected by an initial ASCII byte in
the range `A` through `F` (`0x102bc5cb..0x102bc5e0`). The common decoded buffer
is callback-filled at `0x102bc68e..0x102bc6b7`; later parsing recognizes
internal record markers and indexed strings, but no stable public tag names or
proof-specific field numbers are established by the call chain. The protocol
API consequently exposes only an opaque marker-plus-20-byte verification
request and does not invent service request fields.

`0x102bc6f0` consumes `+0x44/+0x48` together with the separate
`+0x50/+0x54` field and calls `0x102bd7d0`; this is response validation. It
does not expose the upstream generator's message or key. Thus no complete
message bytes, key, challenge, salt, digest/signature algorithm, or positive
server-verifier edge is present in the traced binary path.

The stock server supplies the complementary consumer fact. Its ordinary
phase-one verifier rejects mutation of the marker or any of the 20 bytes with
reason 6, while the adjacent trailing byte is accepted. That establishes a
comparison/authorization boundary, not its positive algorithm. The retained
single-byte matrix is
`captures/phase-one-common-identity-matrix-516.1687/observation.json.txt`.

## Negative conclusions

- A 20-byte width does not prove SHA-1. No SHA-1 compression, initialization
  constants, imported hashing API, or complete SHA-1 input edge has been tied
  to this field. The DLL does contain a recognizable SHA-1 implementation
  beginning with state initialization at `0x10261040` and compression/update
  code at `0x102610d0`, but no call from the phase-one builder or its service
  buffer accessor reaches it. Its presence elsewhere in the binary is not an
  authentication data-flow edge.
- The proof is not synthesized from the visible 50-byte phase-one body: it is
  already supplied when that body is assembled.
- The accepted world-scoped word and persistent token occur later on the wire;
  their adjacency does not prove that either is a proof input.
- Retained bytes are test evidence, not credentials suitable for a server
  implementation.

The code records this as
`ServiceSuppliedOpaqueBlobNoLocalTransformProven`. Authentication remains behind
`ClientPhaseOneIdentityVerifier5161687`, allowing a deployment to use its own
identity service without the protocol library guessing or embedding an
algorithm.

## Integration classification

The unknown upstream algorithm is not a protocol implementation blocker. The
client copies a service-supplied buffer verbatim, and the server applies an
authorization decision after the complete `0x001a` form has been structurally
decoded. Neither side performs a proven packet-local transform that a compatible
codec must reproduce. Ordinary SS13 hosting may accept the structurally valid
form as opaque policy, which is RustyDream's default session path.

An authentication-enabled deployment supplies
`ClientPhaseOneIdentityVerifier5161687` and owns all information absent from the
wire grammar: service configuration, challenge/session context, account
namespace, principal mapping, expiry, and replay policy. The protocol contract
is deliberately only:

1. strictly decode the 516.1687 ordinary or guest form and preserve its bytes;
2. invoke policy only after framing, checksum, sequence, and structural checks;
3. on `Accept`, advance to phase two without deriving a principal in the codec;
4. on `RejectReasonSix`, consume the validated sequence, remain at phase one,
   send stock disconnect reason 6, and close according to server policy;
5. never treat retained captures as credentials or infer SHA-1 from width.

The machine-readable contract is
`docs/phase-one-auth-integration-516.1687.json`. Recovering BYOND's private
account-service algorithm remains an authenticity/interoperability extension,
not missing SS13 wire/runtime behavior.

The server API receives a `ClientPhaseOneIdentityRequest5161687`, exposing the
exact decoded form, the reason-6-sensitive marker/proof partition, and a
byte-identical opaque service-proof wrapper. This is a forwarding/policy
boundary, not a claim that stock DreamDaemon forwards the field: the pinned
server trace has not closed an outbound service request or local comparison
operand. Proven receiver behavior remains rejection reason 6 for mutations at
offsets 1 through 21; offset 22 is outside that boundary.
