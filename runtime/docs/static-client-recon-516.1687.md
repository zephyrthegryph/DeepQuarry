# Static client packet reconnaissance: BYOND 516.1687

This is a read-only interoperability inventory. Neither executable was run.
The evidence is limited to PE metadata, exported/imported symbol names, and
embedded identifier strings; no proprietary implementation code was copied or
decompiled.

## Exact artifacts

| Artifact | Version resource | Size | SHA-256 |
| --- | --- | ---: | --- |
| `dreamseeker.exe` | `5.0.516.1687` | 881,152 | `ABFD4412E0E22D2E91FB919BD6C1BED449AAF0A909242EA73A63DEB9F2F614FA` |
| `byondcore.dll` | `5.0.516.1687` | 4,481,536 | `4FF6F320D0C63F006F9330CF2A8DDF855EE46C2D5952AAE2A0E38E2DA9AE1AA4` |

Dream Seeker imports the relevant `DungClient` entry points from
`byondcore.dll`; the core DLL also exports those names. This matters because a
string found only in the GUI executable is not necessarily part of the wire
protocol.

## Evidence map

| Semantic surface | Static evidence | Interoperability conclusion | Confidence |
| --- | --- | --- | --- |
| Registered verbs | `GenVerbText`, `GetPlayerVerbList`, `GetPrivateVerbList`, `GetVerbList`, `ParseCommand`, `ParseUserCommand` | A registered verb has both an index-oriented wire operation (capture/public evidence) and a textual command representation inside the client. Static names do not reveal the 516 `0x0002` argument fields. | Medium |
| Command bar/macros | `ParseCommand_CIO`, `ObjectCommand_CIO`, `ExecMacro`, `ExpandCommand`, `FullExpandCommand`, `CommandEvent`, and `CommandLine`/`Enter Command` strings | Command input is normalized by a shared command subsystem before transmission. There is insufficient evidence to assign a packet type or wire encoding. | Medium |
| Mouse events | Separate `GenClickCommand`, `GenDblClickCommand`, `GenMouseDownCommand`, `GenMouseUpCommand`, `GenMouseOverCommand`, `GenMouseMoveCommand`, `GenMouseDragCommand`, `GenMouseDragMoveCommand`, `GenMouseDropCommand`, and `GenMouseWheelCommand`; `MouseParams::ParamString`, source/target parameter builders | Mouse actions are converted into commands with a shared parameter-string representation. Drag/drop receives both source and target parameter objects. This argues against assuming one distinct packet type per mouse event. Exact command text and packet body remain unknown. | High for shared command generation; low for wire layout |
| Map/object targeting | `HitCid`, `CidToRef`, `MouseSrcParams`, `MouseTrgParams`, `MouseParams::TurfCid` | Mouse commands can identify a clicked object/control and turf/pixel context. No field widths or ordering can be inferred from symbol names alone. | Medium |
| Movement/keys | `CommandEvent` plus embedded identifiers for eight compass directions and `Center`; builder-side `GetMovementMode`/`SetMovementMode` | Directional input likely enters the same command-event layer. This does **not** establish whether movement is text, a verb index, a bit field, or a dedicated packet. In particular it does not justify decoding initialization packet `0x000d` as movement. | Low |
| Browser/map links | `HandleLink`, `AuthorizeLink`, `MapTextLink`, `SetLinkStart`, and embedded `Topic` | Link processing is a distinct client entry point. A later bounded trace identifies the interactive Topic sender described below. | High for the Topic producer path |
| Prompts | `GetDefaultPromptText`, `PlayingPromptIsOn`, `UrlPromptIsOn`, `HidePromptState`, `UnhidePromptState`, plus `.prompt` | Client prompt state is explicit and supports multiple prompt classes. No response packet type or value encoding is exposed by these names. | Medium for client state; none for wire layout |

## Dispatch boundaries

A bounded call-boundary inspection corroborates the shared mouse path. After
building `MouseParams::ParamString`, the single-target generators call the same
internal dispatcher with these one-byte operation selectors:

| Generator | Internal selector |
| --- | ---: |
| Click | `3` |
| Double-click | `4` |
| Mouse up | `5` |
| Mouse down | `6` |
| Drop | `7` |
| Drag | `8` |
| Mouse over | `9` |
| Mouse move | `28` (`0x1c`) |
| Drag move | `29` (`0x1d`) |
| Mouse wheel | `30` (`0x1e`) |

Drag, drop, and drag-move use the two-parameter version of that dispatcher;
the other listed operations use its one-parameter version. These are
**client-internal event selectors, not demonstrated packet types**. Their
small values overlap known packet IDs by coincidence and must not be installed
as wire constants without a passive capture showing the outer frame.

The client's two-level event-dispatch tables at `0x10017610` and `0x10017654`
close the producer routing, not the DreamDaemon receiver semantics. Selector 9
enters a branch at `0x10016f08` which compares the current target against the
saved pair at `0x1041acdc/0x1041ace0`, updates that pair before queueing, and
therefore carries producer-side hover-transition state. Selector 28 enters the
adjacent one-target branch at `0x10016f8f`. Selector 30 enters `0x10016ffe`,
converts the first two numeric values from float to signed integers, optionally
adds a coordinate adjustment returned at `0x10017042`, and queues the wheel
record through `0x10018490`. Selectors 10 through 27 and values above 30 enter
the default/no-mouse branch. These addresses do not prove DM proc selection,
argument order, or MouseEntered/MouseExited invocation ordering on the server.

The operation-8 and operation-29 paths share DreamSeeker's outbound
two-target `MouseDrag` producer family. This is producer intent, not evidence
that DreamDaemon dispatches either word to a named DM proc. The operation word
remains significant and is retained by the wire model. Both require the
promoted fixed-header source plus the five-value two-target tail. Missing,
null-in-place-of-number, differently typed, or extra tail values fail the
canonical producer projection rather than being padded or silently truncated.
`OfficialMouseProc5161687` therefore returns `None` for operations 7, 8, and
29 until a distinct official-receiver trace or capture closes that edge.

Mouse wheel takes a distinct producer path. `GenMouseWheelCommand` at
`0x100883b0` calls `0x1002cb70`, which assigns operation selector `0x1e` and
constructs exactly five internal values: target, interface-control selector,
parameter string, horizontal wheel delta, and vertical wheel delta. The serializer promotes target to
the fixed `kind:u8 | payload:u32le` header, so the wire count is four. Target/control accept the producer's
reference/text/null alternatives; parameters are text/null; X/Y are signed
`MouseParams+0x34/+0x36` values converted to tag-1 floats. It then enters the
same queue class `0x42`, discriminator-8, outer-`0x0002` serializer.

The final two signed `MouseParams+0x34/+0x36` values are emitted as wheel delta
X/Y. No separate button/modifier scalar is emitted; platform-specific modifier
details remain in the parameter string/control. Their eventual DM argument
positions remain an official-receiver evidence gap.

### Mouse command serialization boundary

A second bounded pass followed the nine mouse generators one layer farther,
without executing either BYOND binary. The one-target generators converge at
VA `0x10029600`; drag, drop, and drag-move converge at VA `0x10029870`.
Both routines build a typed internal value tree and submit it through the same
event queue. Immediately before submission they select queue class `0x0042`
(`0x00c2` occurs in one special single-target branch). This independently
correlates the mouse path with selector `0x0042` in the server queue-message
table described below.

This is useful, but it is deliberately **not** exposed as an outer packet
codec. The constructed event contains the internal mouse operation selector,
source CID/control information, a parameter string, screen/map coordinates,
and modifier/context values. The queue serializer then wraps that value tree;
the inspected boundary does not reveal the encrypted interactive frame type.
Consequently `0x0042` is now high-confidence evidence for an internal queued
mouse-command class, and high-confidence negative evidence against treating
it as a client TCP packet type.

The two-target path preserves source and target separately before queueing.
This confirms that drag/drop cannot be represented faithfully by merely
concatenating two `ParamString` values or by reusing the one-target payload.
Field widths in the internal call boundary must not be copied into a wire
structure until the queue serializer and its outer envelope are independently
bounded.

`ParseCommand` and `ParseUserCommand` enter different internal parsers, and
`HandleLink` enters a third routine with the link text and a zero-valued mode
argument. None of these exported boundaries directly calls the mouse event
dispatcher. This weakens any claim that command-bar input, links, and mouse
events necessarily share one final wire layout even though all are described
as commands internally.

### Official desktop producers for the two uncaptured C-to-S selectors

A bounded re-audit of the pinned `byondcore.dll` resolves the producer call
graphs without executing client code. Exported `DSStat::SetCurStatPanel` at VA
`0x100875d0` validates client state, increments the byte at `DSStat+0x87`, maps
zero back to one, stores the selected `u16` panel index, obtains the panel-name
pointer, and calls the packet builder at VA `0x10041fe0`. This is the official
desktop producer for `0x006b` and independently supports the typed
`panel-index:u16le | generation:u8 | panel-name:NUL` reconstruction.

Exported `DungClient::HandleLink` at VA `0x100894c0` calls the link classifier
at VA `0x10019480`. On its Topic branch, when no external scheme/target has
been selected and a topic string exists, the classifier accepts `#` or `?` as
an optional first byte, advances past exactly that byte, and calls the
dedicated sender at VA `0x100420a0`. This is stronger retained static evidence
for the official `0x0081` producer and agrees with the independently observed
NUL-terminated Topic body. It does not replace the missing raw encrypted
desktop frame.

Neither path is an official non-GUI client facility. `byondcore.dll` exports
the methods, but it is a library whose senders dereference initialized global
`DungClient`/connection state and whose entry paths are driven by the desktop
stat and link UI. The 516.1687 installation contains no separate command-line
or headless interactive client. Calling these exports from a custom harness
would be an unofficial embedding of the GUI client's internals, not production
by an official non-GUI component. Therefore `0x006b` and `0x0081` correctly
remain the two raw C-to-S capture deficits.

The key path remains a useful negative boundary. The retained physical arrow
events pass through interface macro bindings (`North+REP`, etc.) and local dot
commands, then emit the already proven movement command body. They produce no
separate key-up record and therefore cannot justify a generic physical-key
packet, held-key bitset, or release state machine. Server-side movement is
modeled as an individual direction pulse. Unknown direction bits remain
lossless rather than being mistaken for keyboard modifier flags.

## Packet-ID results

A deeper queue-to-wire trace now corroborates the mouse outer packet ID.
`0x10029600` and `0x10029870` construct the one- and two-target value trees,
respectively. Both call `0x10015ea0`, which stores the internal queue class in
globals `0x1041ad66` and `0x1041adb4`, then submit the tree to `0x10016c80`.
That dispatcher selects the one-target handler at `0x10016d3f` for operations
3, 4, 5, 6, 9, and 28, and the two-target handler at `0x100170af` for
operations 7, 8, and 29. The handlers converge at `0x100175f6`, which calls
`0x10041240` to create an outbound queue record.

The decisive boundary is `0x100418c3..0x10041c60`. Mouse records retain `-1`
in the record field tested at `0x100418c9`; that selects the branch beginning
at `0x10041b82`. At `0x10041b8a` this branch initializes the outer write buffer
with the 16-bit value `2`, then serializes the command metadata and typed-value
array before finalizing the frame at `0x10041c60`. Mouse commands are therefore
proven to use outer C-to-S packet `0x0002`, not outer `0x0042` or `0x00c2`.
The first command word is the mouse operation, not a universal discriminator.
For example, the `8` pushed at `0x10016fc8`, copied to record word zero at
`0x10017e43`, and written at `0x10041b9f` is the drag operation. Other branches
push the other operation values.

The producer-to-array trace closes CID ordering. The one-target builder
`0x10017e40` writes the target CID before its coordinate/parameter values.
The two-target builder `0x10018490` writes the source CID first and the target
CID later, with numeric coordinate and string parameter values allowed between
them. `mouse_reference_roles` therefore identifies reference roles without
assuming adjacency.

For the one-target path, `0x10017f10..0x100180bd` proves target CID/text/null,
icon X, icon Y, packed button/modifier byte, control name, then parameter
string. The serializer promotes target into the header, leaving five tail
slots. X/Y are signed 16-bit producer inputs and
the button/modifier value is a signed byte; each is widened to a tag-1 float.
The caller `0x10029600..0x10029870` supplies the two strings separately and
removes a leading `;` from the parameter string. `OneTargetMouseSlots` is a
strict semantic projection over precisely that count and tag sequence.

The complete `0x10018490` construction sequence is source CID, source X,
source Y, target CID-or-null, target parameter string-or-null, and source
parameter string-or-null. Header promotion leaves the final five values in
the counted tail. The coordinate inputs at
stack offsets `0x14` and `0x18` are signed integers converted to float32 tag-1
values at `0x10018493..0x100184ec`; the target begins at stack offset `0x1c`,
and the two parameter pointers at `0x38` and `0x34` are emitted last. The
client-local generated-command queue branch `0x100170af..0x1001725d` consumes
the corresponding reference, number, and string families before handing
operations 7, 8, and 29 to the outbound serializer. It is not DreamDaemon's
DM-proc receiver.

An additional pinned-binary audit found both retained `MouseDrop` strings.
The direct xref to VA `0x103ac004` is at `0x100b0140`, in the compiler's
builtin/proc-name registration sequence; the second retained copy has no
direct code xref. Neither reaches the server command dispatcher. Consequently
the static evidence proves only fixed-header source plus tail
`[source_x, source_y, target_reference, target_parameters, source_parameters]`.
It does not prove how DreamDaemon converts those fields into the DM signature
`MouseDrop(over_object, src_location, over_location, src_control,
over_control, params)`, nor missing/null/extra-value behavior. An
`OfficialMouseDropArgs5161687` projection would therefore be a guessed ABI and
is intentionally not exposed until the server dispatcher is located.

A GUI-free official DreamDaemon differential now closes part of the receiving
side. With the observed kind-1/payload-0 screen CID in the fixed header, operations 3,
4, 5, and 6 invoke `Click`, `DblClick`, `MouseUp`, and `MouseDown` respectively
on that atom. For these four operations the receiver supplies the first three
decoded generic values positionally as the proc's `location`, `control`, and
`params` arguments; missing values arrive as null and later values are ignored.
A null target kind is silently ignored. A follow-up using decoded live
lifecycle table-B slots `(0, generation 2)` and `(1, generation 3)` disproved
the tempting numeric-namespace shortcut: kind 2 with raw slots and
generation-packed candidates invoked no proc, including two-target operation
7. `CidToRef` presentation kinds therefore must not be equated with the
generic tag-3 `ClientCidNamespace` merely because both use the number 2.
Synthetic command-reference values
`0x0000`, `0xbeef`, and the stock `0xffff` all reached the same target/proc,
so the field has no evidenced target-registry role, though post-proc completion
bookkeeping remains untraced. The retained evidence is
`headless-mouse-receiver-516.1687/receiver.evidence.json.txt`.

The serializer at `0x10041b9f..0x10041c3d` now bounds the mouse command record
more tightly. After outer type `0x0002`, it writes operation `u16le`, a
two-byte command-reference field, target `kind:u8 | payload:u32le`, a one-byte
typed-value count, then that many remaining internal values.
This static mouse layout must not be projected onto the independently captured
verb grammar, whose suffix and big-endian argument count remain authoritative.

`MouseCommandValues` is the offline construction boundary justified by that
trace. It accepts typed values, derives their `u8` count, serializes them with
the shared value codec, and produces the exact decrypted payload accepted by
the outer `0x0002` dispatcher. The UI-generator path proves the operation
grouping (one target for 3/4/5/6/9/28 and two targets for 7/8/29) and both
typed-value layouts. The byte and following `u32le` are the outputs of the
pinned `CidToRef` and `ValueToCid` helpers for the target. The constructor at
`0x100459e0` initializes the intervening command reference to `0xffff`, and
every traced stock producer leaves that sentinel unchanged. No mouse-specific
command-reference allocator or registry exists on this path.

The protocol API decodes this complete fixed mouse envelope and validates the
entire counted value array: truncated bodies, unknown tags, extra values, and
trailing bytes are rejected on both decode and encode. A subsequent complete trace of the
shared serializer at `0x1004ba80` bounded all of its output branches. Its nine
internal types converge on five wire tags: tag `0` writes one byte plus one
`u32le` scalar; tag `1` writes the proven `f32le`; tag `2` writes a
NUL-terminated byte string; tag `3` writes two `u16le` words plus a
NUL-terminated byte string; and tag `4` writes a NUL-terminated byte string.
Several internal types map to the same wire tag, while unsupported types are
normalized through tag 0. Static evidence does not justify semantic names for
tag 0, tag 3's words, or tag 4, so `protocol::typed_value::ClientTypedValue`
keeps those names encoding-oriented. Mouse arrays and prompt replies expose
this common bounded codec.

`mouse-command-completion-516.1687.json` records this audit as an executable
boundary. The retained mouse fixture contains zero operation-8 frames, and the
available pinned disassembly is the Dream Seeker producer/serializer path, not
a DreamDaemon semantic receiver trace. Consequently RustyDream can strictly
route an active-session mouse action and resolve its proven source/target CID
roles, but the official operation-8-to-DM mouse-proc dispatch remains explicitly
unrecovered rather than inferred from the client generator.

Deeper control-flow analysis narrows two forms. The serializer jump table at
`0x1004bc08` is indexed by the client's internal value class, not by emitted
wire tag. Its branch at `0x1004bb29` emits tag 3, calls the client reference
resolver, writes two `u16le` results, and appends the value's NUL string. The
ordinary path initializes the second word to `0xffff`; internal subtype
`0x11` can replace both words through a resolver call. The API therefore
exposes tag 3 semantically as `Reference { kind, index, label }`, without
claiming either word is the world stream's atom-reference namespace.

The exact all-zero tag-0 body is the null/empty form used by retained choice
and prompt observations, so only that combination is named `Null`; nonzero
tag-0 bodies remain opaque scalars. Tag 4 originates from a distinct internal
string-bearing class. Later live server-consumer probes prove it becomes DM
text and can select a matching external-list label, so the API names it
`AlternateText`; this does not prove which stock-client UI path produces it.
No choice-ordinal alias is invented. An explicit unresolved-reference constructor emits
the receiver-backed `0xffff` second-word sentinel without assigning a world
atom namespace to the first word.

The reciprocal paths do not strengthen those names. `DungClient::ValueToCid`
accepts a byte, `u32`, and `u16` and delegates to the same client identity
subsystem, corroborating that the tag-0/tag-3 scalars participate in
client-visible identity conversion but not proving their DM object class. On
the server side, registered-verb and prompt handling consumes the generic value
before applying the declared argument/prompt type. Thus `choice`, `list`,
`file`, and `resource` are contextual constraints, not distinct demonstrated
wire tags. Static file/resource strings elsewhere in the binary have no proven
data-flow edge to the tag-4 branch. The implementation consequently adds only
an explicit `0xffff` unresolved-reference helper and an intentionally named
alternate-text tag-4 constructor, without claiming a stock-client producer.

Prompt correlation can apply one additional contextual rule without renaming
a wire tag. A prompt whose non-null input mask contains only `MOB`, `OBJ`,
`TURF`, and/or `AREA` accepts tag 3, because those classes pass through the
proven client reference resolver. Tag 0 remains valid only when the prompt is
nullable. Mixed/anything prompts remain forward-safe. Color continues to
require the proven tag-2 string form. File, icon, sound, and external-choice
prompts remain deliberately open because their conversion paths do not
establish a unique output tag.

The stat-row tag namespace is separate from this generic-value namespace.
Pinned stat paths establish fixed 8-byte tag-1 and 10-byte tag-3 reference
records, but not stable meanings for their internal words. They therefore
remain `ReferenceType1` and `ReferenceType3`; neither is reinterpreted as the
generic tag-3 `{ kind, index, label }` record, an atom reference, or a choice
ordinal. Their strict widths and row boundaries are the highest-confidence
semantics currently available.

The shared serializer's subtype-`0x11` resolver at `0x10064a50` projects its
packed 32-bit client identifier exactly: kind is bits 24..31 and index is bits
0..11; bits 12..23 are ignored. This fixes the stock producer's packing rule,
but does not equate the client-local identifier with a world-stream atom ref.

A backward/forward correlation with lifecycle receiver section 3 reaches a
hard boundary. The tag-3 producer projects an 8-bit kind and 12-bit index from
one packed client-local word. Section 3 instead stores a secondary `u16`
reference directly into the resolved map-icon object at offset `0x64` after
stamping connection generation at `0x60`. No common allocation, registration,
lookup-table, or free callee connects those paths in the recovered call graph.
The lifecycle removal path likewise does not expose a tag-3 kind/index free.
`CLIENT_REFERENCE_BRIDGE_EVIDENCE_516_1687` records those widths, offset, and
negative edges. This rules out an automatic lifecycle bridge; it does not rule
out a separate client-visible table populated by an unrecovered path.

The direct DreamDaemon generic-value consumer confirms that contextual class
validation happens after tag decoding, but the bounded lookup trace still
enters an existing connection-owned table: its registration/allocation/free
producers and kind-number meanings are not recovered. Consequently real
population remains a server integration obligation rather than a protocol
constant. RustyDream's session action API accepts that table and the declared
class mask explicitly, making stale/missing keys null-resolution failures
without assigning stock kind numbers.
The reproducible binary call/xref audit is recorded separately in
`generic-reference-server-static-516.1687.md`.

The adjacent prompt branch at `0x100418d2..0x1004191b` independently writes
outer selector `0x0062`, one generic typed value, and the prompt correlation
id. Accordingly prompt replies now preserve unrecognized typed values while
still strictly validating the capture-proven tag-2 NUL-terminated text form.
An alert close/cancel is already representable by the proven `0x0092` grammar
as an empty selected-button string; its runtime meaning still needs a capture.

The preceding file-chooser path at `0x100416d0..0x10041831` supplies a stronger
negative boundary for file input. It adds the selected native path, opens the
file as `rb`, computes/looks up its cache identity, and either reuses an
existing handle or registers the file in the internal upload cache. The value
record used for a cache hit has internal class byte `0x0d`. It then converges
on the ordinary prompt branch above; there is no separate file-prompt reply
selector. Cache errors are reported locally as `Cannot open %s`, `Lost crc`,
and `Failed to add upload file to cache`.

The registration helper stores `FileSize` in a 32-bit internal field and uses
the client's `Byond_XYZ` resource/cache object, but this path alone does not
expose the subsequent transfer framing or a defensible wire-size limit.
`DungClient::CancelUpload` (`0x10087b10`) calls only local cancellation cleanup
and does not serialize a packet. Because the class-`0x0d` value is converted
before the shared serializer and that conversion's emitted tag has not been
closed statically, tag 4 is not promoted to file, path, or resource. A live
server-consumer file prompt converts it to DM text with `isfile()==false`,
confirming upload staging is separate. No upload/download selector is added without a
complete construction or receiver path.

No other new C-to-S packet ID or complete byte layout is corroborated by this
static pass.
Packet-number immediates are too common to associate safely without tracing or
copying implementation logic, and symbol topology alone cannot make that link.
Accordingly no movement, mouse, command, link, or prompt codec was added from
these static names alone; later headless differentials independently supplied
Topic and server-prompt codecs.

The `Unexpected dialogue input` string is at file offset `0x3a7374`
(VA `0x103a8174`) in the pinned `byondcore.dll`; its sole direct code reference
is `0x10016457`. The surrounding routine dispatches local command/dialogue
states. Its function begins at `0x10016220`, branches on leading `@` and `$`,
calls `ParseCommand_CIO` helpers, and uses a local state table at `0x10016520`.
There is no direct network-call xref; entry is through client/UI object
indirection. It does not materialize an outer
network type constant or a prompt-id serializer. This is negative evidence:
that UI-state path cannot justify probing an adjacent C-to-S selector, and the
reply type remains unknown.

The only codec added from external differential evidence remains conservative
`0x0002`: it exposes the independently varying registered-verb index while
retaining the surrounding bytes as opaque. See `client-packets-516.1687.md`.

## Consequences for capture design

Future passive captures should vary one semantic dimension at a time:

1. Command bar text versus clicking the equivalent registered verb.
2. Each mouse event on empty turf, one atom, and one interface control.
3. Drag/drop with independently changed source and target.
4. Each direction as key-down, held/repeat, and key-up.
5. A browser `?src=...` link versus an external stateless Topic request.
6. Each prompt kind with cancel, null, empty string, number, and reference.

Those experiments must remain passive or protocol-level. They must not use
keyboard/mouse injection, activate a window, or launch a visible client without
explicit authorization.

## Server-side receive-table reconnaissance

The headless server executable was also inspected without execution:

| Artifact | Version | Size | SHA-256 |
| --- | --- | ---: | --- |
| `dreamdaemon.exe` | `5.0.516.1687` | 268,800 | `D410D44CADE616CB5EF57A440A4C531EB5F6589EEB56211682D1CA6A10FF8999` |

The protocol implementation remains in the same `byondcore.dll` identified
above. Two compressed 16-bit dispatch tables were located and distinguished by
known-message correlation:

- Client receive dispatch: entry at VA `0x1003e634`, selector table
  `0x10041124`, target table `0x10040fbc`, accepted range `0x0000..0x0101`.
  Its accepted set includes known server-to-client `0x000e`, `0x0011`,
  `0x0018`, `0x0020`, `0x003e`, `0x006a`, `0x0072`, `0x0084`, `0x008d`,
  `0x00af`, `0x00cd`, `0x00ef`, and `0x00fe`; the fallback references the
  diagnostic `Unknown message received by client`. This independently
  validates the table-reading method and its direction.
- Server queue-message dispatch: entry at VA `0x102ab63f`, selector table
  `0x102ac0b4`, target table `0x102ac064`, accepted range
  `0x0000..0x00ec`. Its explicitly handled selectors are `0x0000`, `0x002b`,
  `0x0042`, `0x0043`, `0x004b`, `0x0052`, `0x0053`, `0x0058`, `0x005f`,
  `0x007b`, `0x0088`, `0x0094`, `0x0095`, `0x00a2`, `0x00a4`, `0x00bf`,
  `0x00c0`, `0x00d9`, `0x00db`, and `0x00ec`. The fallback references
  `Unknown message received (%hu,queue=%hu)`.

The second table is **not** the outer interactive-frame switch. Known outer
C-to-S types `0x0001`, `0x0002`, `0x001a`, `0x003c`, `0x009f`, and `0x00b7`
all select its unknown-message fallback, while `0x0000` happens to be accepted.
The diagnostic's explicit `queue` field and the mismatch across five known
anchors show that these selectors belong to a later/internal queued-message
layer. Relabeling `0x0042` or another accepted selector as an outer verb,
movement, or resource packet would therefore be unsound.

Confidence is high for both table boundaries and directions, and high for the
negative conclusion that the server table is not the outer wire dispatch.
Adjacent handler bodies parse several different fixed and variable value
shapes, but no outer packet ID or payload minimum can be transferred from them.
The mouse-generator correlation above now gives `0x0042` a concrete meaning at
this internal layer, while reinforcing rather than weakening that conclusion.

## Skin, menu, browser, and `winget` boundary

An offline string/symbol pass over the pinned 516.1687 `dreamseeker.exe`
(881,152 bytes) confirms that `winget`, `winset`, `winclone`, menu, macro,
browser, and control-property handling live in the client interface subsystem.
The same subsystem contains the local dot commands `.winset`, `.output`, and
`.browser`, plus decorated menu, macro, browser, and client-event classes. This
supports the existing model in which DMF menu/macro activation produces an
ordinary configured command; it is not evidence for a new outer packet type.

The receive table independently anchors the server-to-client UI selectors
already present in captures: browser content `0x0084`, targeted output
`0x00a7`, winset `0x00a8`, and interface definition `0x00af`. No distinct
client-to-server `winget`, browser-close, menu, or skin selector can be tied to
a serializer from static references alone. `byond://winget?` appears in the
top-level URL/command-line path, not beside an identifiable network writer.
Consequently the protocol library does not manufacture such packet kinds.

The `0x0084` final byte is now named an operation rather than an opaque tail:
controlled create/update probes use zero, while an empty HTML body plus one
closes the selected window. The close branch is content-sensitive: byte one
with non-empty HTML is a bounded `CloseWithContent` invalid form and cannot
mutate browser state. No additional final-byte branch could be tied to cache,
file, sizing, or close-permission handling; those remain options-string keys.
Other values remain lossless `Unknown` operations.
Both HTML and options are byte strings on the wire; the codec no longer rejects
non-UTF-8 legacy world content. `0x00af` remains raw DMF bytes followed by the
capture-invariant four-zero trailer and exposes its encoder through the UI
module.

## Exact unresolved C-to-S physical-input fields

1. The two-byte mouse command reference's producer and lifetime.
2. DM-level interpretation of target reference kind/payload namespaces.
3. Parameter-string keys carrying wheel delta and platform-specific modifier
   details beyond the fixed numeric/button fields.
4. Mouse-wheel operation selector, fixed values, and outer payload shape.
5. Any generic physical-key down/up/release packet. Retained key evidence is
   only a direction pulse produced by macro/local-command processing.
6. The tag-3 reference `kind` namespace and whether its resolved `index` is
   identical to any world atom-reference namespace.
7. The non-null choice/list representation and external choice-table
   correlation mechanism.
8. The DM-level class represented by generic string tag 4, including whether
   file/resource prompts always use it.
9. An independent mixed multi-argument verb capture confirming ordering (the
   big-endian count and generic-value codec are already bounded).

Items 7 and the DM-class portion of reference provenance are no longer SS13
wire/runtime blockers. The server retains all five value forms, resolves live
CID table references, and exposes explicit registry/class authorization.
Those remaining questions concern stock UI production and world policy, not
whether RustyDream can receive or safely dispatch the values.

`PhysicalInputEvidence` exposes movement only as a pulse and separates the
statically proven one-target and source-and-target mouse generator families.
The safe `MouseCommandValues` builder accepts only the nine proven operation
selectors; lossless `MouseCommand` decode/encode preserves unknown selectors
for analysis. `classify_verb_argument` reports proven compatibility,
incompatibility, or a specifically unresolved choice/file/descriptor
relationship, so callers can enforce
reference/number/text constraints without inventing non-null choice/file forms.
`PHYSICAL_KEY_WIRE_EVIDENCE_516_1687` deliberately reports only
`MovementMacroPulseOnly`: no generic key-down/up/release queue producer has a
proven edge to an outer selector or payload builder.
`ClientReferenceNamespaceEvidence` and `ClientTagFourEvidence` likewise stop
at the proven producer boundary: the resolver-local kind/index namespace is
not equated with world atom references, and the string-bearing tag-4 class is
not renamed to file/resource/path.
