# Network threads, input path and what already exists (feat/runtime-net-2)

Companion to `net-inventory.md`. It answers three questions: which existing code each client feature reuses (and what bworld
must supply to it), what runs off the world thread and what does not, and how fast input reaches DM.

## 1. Feature -> existing code -> what bworld supplies

The original RustyDream (`crates/protocol`, `crates/world`, `crates/engine`, `crates/server`) already holds the codecs, the
session state machine, the UI command set and most client bookkeeping; the old engine (`engine/src/live_server.rs`) drove them
from the ECS VM. bworld joins the same pieces; it adds no codec or state tracker of its own. Corrections to lane 1's inventory
are marked **corrected**.

| Feature | Existing code (reused) | What bworld supplies |
|---|---|---|
| Handshake, cipher, framing, session phases | `protocol::transport`, `server::client_lifecycle`, `server::handle_connection` | nothing (I/O side) |
| Login bootstrap, tile and area runs, appearance encoding | `server::send_login_bootstrap`, `encode_tile_appearances`, `encode_area_instances`, `encode_runtime_appearance*` | the login layout (`client.rs` `login_layout`) |
| Verbs (`0x0011`), verb input (`0x0002`) | `protocol::input::VerbInvocation`, `server` `RegisterVerb`; engine `verb_argument_descriptor`, `convert_verb_argument` | the client's verb set; the verb call (`client.rs`) |
| Movement keys | `protocol::input::MovementCommand`, `SessionAction::Movement` | `client/North()`... / `client/Move` / step (`client.rs`) |
| Mouse (`0x0002` mouse forms) **corrected**: decoded, not missing | `protocol::input::MouseCommand` (every mouse proc and slot shape), `SessionAction::Mouse`; the listener only acknowledges it (research endpoint) | Done: an event to the world thread and the game's `/client` mouse procs (section 5); drag, drop, wheel unproven |
| Keys | `protocol::input` physical key forms | routing to `/client` key verbs |
| Topic link (`0x0081`) | `SessionAction::Topic`; engine `parse_href_list` | Done: `/client/Topic`, BYOND's default `hsrc` dispatch (section 5) |
| Output, browse, winset | `server` `TargetedOutput`, `Browse`, `Winset`, `Text` | host builtins route to the client queue (lane 1) |
| `browse_rsc` | `server` `BrowseResource` and its late-resource table | Done: the host builtin (`BrowseRsc`) sends the command |
| winget | `server` `0x00a9` (the old `InterfaceQuery` is the `winexists` form) and the session's `0x00a9` `ActiveControl` | Done: `RuntimeServerCommand::Winget`, the answer pairs with the oldest query and unparks the fiber (section 10) |
| Prompts, alerts | `server` `Prompt`/`Alert` commands, `PromptReply`/`AlertReply` events; engine `prompt_input_flags`, `convert_prompt_reply`; world `prompt`/`resolve_prompt` bookkeeping | Done: the calling fiber parks until the reply (`Host::take_park`, section 6); `in list` and reference answers not yet |
| Sounds | `protocol::ui::SoundCommand` encoder, the channel tracker in `server` tests; world `SoundPlayback`/`SoundUpdate` model | Done: `RuntimeServerCommand::Sound` from the `/sound` vars (section 7) |
| Stat panel | `protocol::ui::StatPanelUpdate` (`0x006a` stat form), `SessionAction::StatPanelSelection` | running `Stat()` for each client and its rows |
| Screen objects, client images **corrected**: in protocol | `protocol::world` `ScreenUpdate`, `ClientImageAdd`, `ClientVisualStateTracker`; world `add_screen`/`add_image` | Done for `client.screen` (section 8); `client.images` not yet |
| Appearance table **corrected**: exists | world `AppearanceStore` (interning of the old world's `Appearance`). Done: one world-level table, `server::mapfeed::AppearanceTable` (append-only, shared), interned by `bworld::mapnet`; the per-login `client::AppearanceIds` is gone | the interning (`mapnet.rs`) |
| The map after login (`0x0007`, `0x0008`, `0x00f1`, `0x006a` cell) | encoders: `LifecycleMixedPacket`, `MapWorldUpdate5161687` (both corrected against DreamDaemon, section 4), `ViewportUpdate`. **No live map diff existed anywhere** (the old endpoint sent a pinned transition batch). Done: `server::mapfeed` (snapshot types, per-client slot, per-client diff on the connection task) | marks, rows, chunked snapshot, one frame per client (`mapnet.rs`) |

## 2. Threads: what is async and what is not

Only the world thread touches DM state. Off it, on the listener's tokio runtime:

- accepting, one task per connection: socket reads and writes, framing, the RUNSUB cipher, checksums, compression;
- decoding and validating every client packet (the session state machine), and the flood guard (`InputRate`): what reaches the
  world thread is a typed `RuntimeServerEvent`, never bytes;
- encoding every server command the world queues (`RuntimeServerCommand`): the world thread encodes nothing;
- resource transfer, answered by the connection task from the immutable resource catalog (`Arc<RuntimeResourceCatalog>`).

On the world thread: the DM calls each event leads to (`client/New`, verbs, `Move`, `Topic`, `Del`), and queueing commands.

Back-pressure. Every connection's command queue is counted (`ClientOutbound`); past `CLIENT_OUTBOUND_LIMIT` (8192) unsent
commands the client is dropped: its I/O task is cancelled, the socket closes and the world gets the usual disconnect
(`/client/Del`). A world `send` never blocks.

## 3. The input path

1. The connection task decodes the frame (`SessionAction`), applies the flood guard (token bucket, default 240 inputs/s,
   burst 480; an input past it is dropped and counted, reported once a second) and pushes a typed event on one channel.
2. The world thread is blocked in `recv_timeout` on that channel whenever it is idle (`Net::wait`, from `Runner::serve` and
   `Runner::pace`); an event wakes it at once. There is no poll interval: lane 1's 2 ms `poll_net` + `sleep` loop was what
   bounded its 2.5 ms verb round trip. With the port open the process runs at a 1 ms timer period (`timeBeginPeriod`), so the
   timeout side (the next tick) is also accurate to about a millisecond.
3. The event joins that connection's inbox (`net.rs` `Inbox`); a movement key behind an unanswered one replaces its direction
   (coalescing). Events are answered round-robin across connections: each client has `INPUT_BUDGET_PER_TICK` (32) inputs a tick
   ahead of everyone else; past it, its inputs are answered only when no client within budget is waiting.

Measured (`NET_CLIENTS=1,10,50,100 cargo test --profile lane -p rustydream-bworld --test net_login synthetic_clients -- --ignored
--nocapture`; probe world, loopback; each client sends 200 verbs, each waited for, and 200 movement keys, about 30x a player's
rate; the flood guard is off for it). Round trip: client writes the verb, until it has read the verb's `0x0027` output.
"Inbox to DM done": from the event reaching the world thread until its DM call returned.

| clients | verb round trip p50 / p95 / max | inbox to DM done p50 / p95 / max | world thread per input |
| --- | --- | --- | --- |
| 1 | 0.1 / 0.2 / 0.6 ms (lane 1: 2.5 / 2.6 / 4.3) | 7 / 18 / 77 us | 6.6 us |
| 10 | 0.2 / 0.4 / 0.9 ms (lane 1: 2.5 / 4.6 / 15.7) | 5 / 15 / 146 us | 2.7 us |
| 50 | 1.4 / 2.1 / 3.6 ms (lane 1: 2.6 / 3.2 / 5.5) | 4 / 38 / 1187 us | 2.8 us |
| 100 | 3.4 / 6.0 / 25.4 ms | 4 / 15 / 380 us | 3.2 us |

Under load the round trip is the 100-200 client threads of the test sharing the machine's 16 cores with the server; the world
side stays in microseconds. Flood (`flooding_client_does_not_delay_another`): one client writes 5000 verbs without waiting while
another plays; the guard drops the flood above 240/s and the other client's 50 verbs come back in p50 0.10 / p95 0.26 / max
0.36 ms.

## 4. The map stream

Code: `server/src/mapfeed.rs` (snapshot, per-client slot, diff, packet building with the protocol crate's types),
`bworld/src/mapnet.rs` (marks, rows, snapshot, frames), `server/src/lib.rs` `encode_map_output` (framing, on the connection task).

World thread, while a client is logged in: the write points mark what the map may show differently (`set_slot` of an appearance
variable of an atom on the map, `relocate`, `replace_turf`; a grown grid rebuilds). When the thread goes idle
(`Runner::idle_until`) it publishes: marked objects become rows (cell, dir, appearance id interned in the world table), only
the 16x16 chunks they touched are rebuilt, and each client's one-frame slot (`MapFeed`) gets the snapshot and its view (eye,
`client.view`). Within a tick a publish waits at least `MAP_PUBLISH_INTERVAL` (5 ms) after the last; a new tick publishes at
once. Views are read again at each tick, at a login and when the client's mob or eye was marked.

Connection task (tokio worker, one per client, in parallel): takes the newest frame, diffs it against what the client holds
(`ClientMapState`: atoms by table slot and generation, appearances described, turf grid, eye) and writes `0x0026`
descriptions, `0x00f1`, `0x0007`/`0x0008`, `0x006a`. Encoding never runs on the world thread.

Slow clients: the slot holds one frame; a newer one replaces it (counted: `MapFeed::coalesced`), so a client that reads slowly
gets the newest map, never a backlog. Commands (output, verbs) stay in the counted queue with its drop limit (section 2).

Grammar (what DreamDaemon 516.1687 sends; sources: `captures/headless-net-scene-516.1687/scene{1,2}.headless.txt` from
`fixtures/byond-516/net_scene{,2}_probe.dm` under DreamDaemon with the headless client; the receiver at `byondcore.dll` VA
0x10048890, disassembled with llvm-objdump): see the `mapfeed.rs` module doc. Settled on the way: the login mob's flag 0x40 is
"a client plays this mob" (npc 0x06, client mob 0x46); flag 0x200 is "does not face south"; the one-byte `0x006a` difference of
lane 1 is the mob's cell index; the `0x0007` common block is 22 bytes and `0x0008` section 4 is one byte (the protocol crate had
both wrong, corrected with its tests).

Proof: `net_login.rs` `login_replay_matches_dreamdaemon` (all 28 login packets equal to the official login capture, appearance
ids mapped, `0x0072`'s instance word allowed); `scene_map_matches_dreamdaemon` (every `0x0007`/`0x0008`/`0x00f1` of scene 1
equal, appearance ids by first use; allowed: DreamDaemon left out one record-less eye-move `0x0008`, and sends the `0x006a`
cell with its stat refresh, ours on each change); `scene2_map_matches_dreamdaemon` (scene 2 equal up to the overlay step:
obj slot reuse, contents not on the map, turf rename and replace as `0x00f1`). Screen objects and sounds are built since
(sections 7, 8); overlays/underlays in appearances and client images are not.

Big maps (`fixtures/byond-516/net_bigmap_probe.dm`, a 100x100x2 map with view 7, captured from DreamDaemon with the headless
client in `captures/headless-net-bigmap-516.1687/`, reduced to the region packets): the client never holds the map, only a
region around the eye, 27x27 for view 7 (the `0x003e` outer span: view, 2 x 2 overscan, 8), clamped to the map.
- `0x0061` is that region: its 0-based origin (x, y, z as three u16) and the first cell's appearance, then the runs (the
  protocol crate read the origin as part of the first appearance: every older capture had origin 0 and appearance 0). It
  comes when the eye lands on the map or changes level, after the `0x0026` of its turfs, followed by `0x0020` (the same
  cells' area instances, then the mappings of instances new to the client). Nothing while the eye is in nullspace: the
  game's lobby mob never gets turfs.
- When the padded view (radius plus 2) would leave the region, the region is centred on the eye again (both axes):
  `0x0014` carries the new origin and only the cells new to the client, row by row, and `0x0020` their areas (no mappings
  when nothing is new). Every 5 steps for view 7.
- `0x00f1` turf changes reach the client only for cells inside its region (a change out of it is not sent; the cell comes
  with the region later).
- Runs: a value, then up to 255 more as one repeat (`ffffffff` and the count less one), a single repeat written out again
  except at the end of the stream, and the value written out again after 256 cells (`tile_run_operations`).
bworld sent the whole map at login (the game: a 178 KB `0x0061` and an 89 KB `0x0020`, in large envelopes) with the first
turf's appearance id where the origin goes; a real Dream Seeker stopped after its first wingets (section 12). Now
`ClientMapState` keeps the client's `TurfRegion` and sends `0x0061`/`0x0014`/`0x0020` from the snapshot's turfs and the login
layout's areas. Test: `net_login::big_map_regions_match_dreamdaemon` (every region packet of the probe's run equal to
DreamDaemon's, appearance ids by first use: landing, 25 scrolls, a level change, one change in view and one out of it),
`wire::tests::tile_runs_match_dreamdaemon`. Not followed: bworld's default `Move()` does not refuse dense turfs (the probe's
wall columns are not dense for that reason).

Measured with the map on (same `synthetic_clients` run; every client's mob stands in the probe's 3x3 world, so every client
sees every mob: each step reaches every client; `MapStats`):

| clients | map world-thread time per 100 ms tick | publishes / frames fed in the run | coalesced frames | verb round trip p50 / p95 / max |
| --- | --- | --- | --- | --- |
| 1 | 0.58 ms (1 tick) | 21 / 4 | 0 | 0.1 / 0.4 / 2.1 ms |
| 10 | 2.6 ms | 38 / 184 | 0 | 0.3 / 0.6 / 6.8 ms |
| 50 | 8.8 ms | 140 / 5001 | 26 | 1.7 / 3.6 / 19.6 ms |
| 100 | 7.7 ms | 439 / 36891 | 75 | 7.5 / 14.8 / 30.5 ms |

Each client here sends 40 inputs a tick (30x a player), so a tick carries 4000 marked moves at 100 clients; the map cost is the
rows of what moved plus one slot store per client per publish, not the bytes sent (the 100-client run fed 36891 frames,
encoded on the workers). Without the publish interval the same run made 16 000 publishes and spent 1.7 s of world-thread time.

Fixed on the way: the connection task's active loop `select!`ed a socket read against the world's commands; a lost race
dropped the half-read frame and the stream fell out of step (a flooding client was closed the moment a map frame came). Reads
now go through `ClientFrameReader` (`read_buf`, cancellation-safe). A connection the server closes on an error is printed
(`[net] connection failed: ...`).

## 5. Mouse and links

Code: `server/src/mapfeed.rs` `ClientMapState::resolve_cid` (on the connection task), `server/src/lib.rs` `mouse_value`,
`runtime_listener.rs` `RuntimeServerEvent::Mouse`, `bworld/src/client.rs` `mouse`, `client_mouse_default`, `topic`,
`client_topic_default`; the defaults also answer a DM override's `..()` (`host.rs` `call_parent_vm`).

A mouse command (`0x0002` mouse form) names its target with a client reference (a "Cid": kind byte, u32 payload); values of
tag 0 are references in the same form (all zero is null). Probed on DreamDaemon 516.1687 with a synthetic client
(`fixtures/byond-516/mouse_target_probe.dm`, one connection per reference, the clicked atom logs its `ref()`), and read in the
client's `MouseParams::TurfCid` (`byondcore.dll` 0x1007cda0, llvm-objdump):

| kind | payload | names |
| --- | --- | --- |
| 0 | any | nothing (no proc runs) |
| 1 | `0x0008` table slot | an obj (DreamDaemon's slot is the obj's id: `[0x2000000+slot]`) |
| 2 | `0x0007` table slot | a mob (`[0x3000000+slot]`) |
| 3 | `x \| y << 16`, 0-based | the turf on the client's z |
| 4 | area instance | the area |
| 15 | `(z * maxy + y) * maxx + x` | the client's form for a turf on another z; DreamDaemon resolved none |

Kinds 5-10 resolved nothing. The connection task maps a slot back to the world key with what it sent the client, so a
reference to something the client never had is null.

Procs: operation 3 Click, 4 DblClick, 5 MouseUp, 6 MouseDown (`mouse_receiver_probe.dm`: the first three values are
`location, control, params`). Operation 8 is the pointer over an atom, and DreamDaemon keeps the hovered atom per client
(probed 2026-12-07, several commands on one connection, `rd-headless-bootstrap --then-payload-hex`): over a new atom it calls
MouseEntered with the values; over the same atom again MouseMove with the new values; over another atom MouseExited on the old
one with the values its MouseEntered got, then MouseEntered on the new one; over nothing (kind 0) MouseExited only. Every value
is passed through as an argument, whatever its count (a tag-3 reference arrived as null). Operation 9 ran nothing in any
form. The game's `/client` proc runs when it overrides it (CHOMP: `entry.dm`), else BYOND's default, which calls the atom's
proc with the client's arguments after the object; both run with `usr` the client's mob (`Vm::call_sync_as`).

Links (`0x0081`): `/client/Topic(href, href_list, hsrc)` with `hsrc = locate(href_list["src"])` (a tag or a `ref()` text,
`World::locate_ref_text`); BYOND's default calls `hsrc.Topic(href, href_list)`. Not done: a compile-time `tag` default is not
in bworld's tag registry (only a runtime `tag =` write registers), so `src=<tag>` finds such an object only after DM sets the
tag; the registry belongs to object creation (the interpreter lanes), so the test links by `ref()` text.

Phase two tells the client which mouse events to send. DreamDaemon, one probe world per overridden proc (0x003b; base word
0x8340 at offset 12):

| proc | where | 0x003b |
| --- | --- | --- |
| Click | `/client` or an atom | byte 0 = 1, flag 0x0004 |
| DblClick | `/client` or an atom | byte 1 = 1, flag 0x0008 |
| MouseUp / MouseDown / MouseDrop / MouseDrag | `/client` or an atom | bytes 14..16: 0x0020 / 0x0040 / 0x0080 / 0x0100 |
| MouseEntered or MouseExited | `/client` only | 0x0200 |
| MouseMove / MouseWheel | `/client` only | 0x8000 and a u32 after the flags (1 / 2): the 45-byte form |

An `/atom` MouseEntered, MouseExited, MouseMove or MouseWheel alone changes nothing. `World::phase_two_fields` computes the
same from the program (`WorldPhaseTwo::mouse_procs`, `mouse_extension`). The game defines `/atom/MouseEntered` and
`/atom/MouseWheel` but no `/client` hover proc, so its clients send no hover or wheel events (as with DreamDaemon).

Proof: `net_login.rs` `mouse_commands_reach_the_game` (`fixtures/byond-516/mouse_route_probe.dm`): clicks on the client's
mob, a turf, the area and two objs through kinds 1-4, a tag-0 value, `/client/Click`'s `..()` reaching the atom as the mob,
kind 0 and an unknown slot running nothing, and a link reaching `obj.Topic` through the default `hsrc` dispatch;
`protocol/tests/phase_two_mouse.rs` decodes and re-encodes DreamDaemon's 41- and 45-byte forms byte for byte.

Not proven yet: MouseDrop, MouseDrag and MouseWheel. DreamDaemon ran none of them for operations 7, 9, 0x1c, 0x1d or 0x1e
with values of text, numbers, tag-0 or tag-3 references (3 or 6 values), alone or after MouseDown and a hover on another atom
followed by MouseUp there (that ran MouseDown, MouseEntered, MouseUp only). Settling it needs a capture of a real Dream
Seeker's drag (not taken: this lane does not drive the mouse). Decision: operation 7 and 0x1e keep the stock producer's slots
(`MouseSourceAndTargetSlots`, marked in `client.rs`) so a real client's drop or wheel has a route; 0x1c and 0x1d are not
routed (a gap note). Probe: `fixtures/byond-516/mouse_target_probe.dm` and `mouse_hover_sequences.sh`.

## 6. Prompts and alerts

Code: `bvm/src/host.rs` `Host::take_park`/`park_answer`, `bvm/src/vm.rs` `Fiber::waiting` and the check at the head of
`Vm::run`, `bvm/src/simple.rs` (after a host-class opcode); `bworld/src/client.rs` `prompt_alert`, `prompt_input`,
`prompt_reply`, `prompts_closed`; `host.rs` builtins `Alert`, `Input`, `PromptCheck`.

`alert()` and `input()` to a client send the prompt (`0x0092` / `0x0062`) and park the calling fiber: the instruction pushes a
placeholder and the fiber sleeps, looking once a tick (`PARK_POLL_TICKS`) for its answer; the answer replaces the placeholder
and the proc carries on. `set waitfor = FALSE` detaches as for `sleep` (the caller gets null at once). A reply from another
connection, or for a prompt not open, is ignored; a client that leaves answers its open prompts with null. Alert answers are
the button text (empty: null; no buttons named: one "Ok"). `input()` stack: [user, message, title, default], operand 0 the
DM type mask, which is also the wire's `input_flags` (`client-packets-516.1687.md`: text 0x4, nullable text 0x84, nullable
number 0x88); a number prompt's reply is a number, text otherwise; tag 0 all zero is null.

Not done: `input() in list` (operand 2 bit 0x40; the wire sends input flags 0 and descriptor 0x4000 and the choices from an
external list source no capture has mapped) answers null at once with a gap note; reference answers (`as mob`, `as obj`)
are null (they need the connection's map references, as the mouse has). Procs with a prompt are not replaced by native
bodies (`replace.rs` `sleeping_op` now lists `Alert`; the AOT may-sleep analysis already did).

Proof: `net_login.rs` `prompts_park_until_the_reply` (`fixtures/byond-516/prompt_route_probe.dm`): an alert answered "No", a
text input "Ada", a number input 10 (the proc logs 11), a nullable input cancelled (null), each logged after its reply in order,
with input flags 0x4, 0x8, 0x84 on the wire; the `in list` input logs null.

## 7. Sounds

Code: `bworld/src/host.rs` `World::sound_command` (from `output()` when the value is a `/sound` and the receiver a client or a
client's mob), `runtime_listener.rs` `RuntimeServerCommand::Sound`, `server/src/lib.rs` (the arm and
`register_runtime_resource`, shared with `browse_rsc`).

The world builds the `0x006d` command from the `/sound` vars (`docs/ui-packets-516.1687.md` has the captured layout); the
connection task names the file by its registration index for that client (an archive resource keeps its registration, another
file is registered late as `browse_rsc` does). A file the client cannot get drops the sound with a warning; the connection
stays. Decisions: the 19-byte (pan, frequency, priority, status, environment) and 26-byte (x, y, z, falloff) forms are
exclusive on the wire, and a sound with both is sent spatial; a channel above 255 is clamped (one byte on the wire; DM allows
1024), noted.

Proof: `net_login.rs` `sounds_reach_the_client` (`fixtures/byond-516/sound_route_probe.dm` with the one-sample WAV of the
DreamDaemon captures): the repeating play on channel 7 at volume 42 is DreamDaemon's `00 00 00 00 01 00 07 6b 00` byte for
byte (resource index 0 included), the stop is DreamDaemon's `ff ff 00 00 00 00 07 ff 00`, pan -50 gives pan byte 0x41, and a
position gives the 26-byte form with 1, -2, 3, falloff 1. Not proven: what Dream Seeker plays (no audio capture here).

`client << 'file.wav'` (a sound file output without `sound()`; the game's round-start announcement) is a sound too, not text:
DreamDaemon sends the 19-byte form with channel 0, full volume and the extension bytes `01 ff ff 00000000 00 00 ff`, while
`<< sound('file.wav')` is the 9-byte form (`fixtures/byond-516/sound_file_dd.sh`). `World::sound_file_command` sends those bytes
for a resource or file whose name ends in a sound extension; `sounds_reach_the_client` checks them.

## 8. Screen objects

Code: `bworld/src/mapnet.rs` `map_screen` (read at each tick and at a login), `server/src/mapfeed.rs` (`MapFrame::screen`,
`ClientMapState::update`, `pack_screen_records`), `server/src/lib.rs` (`RuntimeAppearance::screen_loc`, `encode_map_output`);
`client.rs` `login` makes `client.screen` and `client.images` lists.

Grammar (scene 2 of `captures/headless-net-scene-516.1687`, `client.screen += S`): the screen object is described (`0x0026`,
`screen_loc` at core offset 33, flag 0x200 although it faces south), then `0x0076` adds it (record: operation 2, end offset,
control word 2 big-endian, the obj table slot u32, the generation u16, the appearance u32), then `0x0008` creates it at
position 0xffff, 0xffff, 0xffff with the usual link, direction, appearance and rectangle sections. (The earlier note read
"screen index, atom reference": they are the slot and the generation of the `0x0008` creation.) Removal is `0x0076` operation
1 (slot and the pinned trailer `00 01 00`) and the `0x0008` removal. Decision: a screen object's look is read each tick (its
vars are not marked: it is not on the map); a HUD of many objects costs one appearance read per object per tick per client,
to be marked like map atoms if it shows in the tick time.

Proof: `scene2_map_matches_dreamdaemon` now runs past the screen step: our screen appearance equals DreamDaemon's byte for
byte, and the add and creation have its shape (the slot and generation differ by one: DreamDaemon also numbers the obj in
the mob's contents, which the stream does not send; and the overlay step before it is not built). `screen_objects_reach_the_client`
(`fixtures/byond-516/screen_route_probe.dm`): two objects with `CENTER` and `1:5,2:-4` added in one `0x0076` and created at
0xffff, one removed from the screen. Not done: client images (`0x0033`/`0x0034`: the object- and mob-located selectors carry
no atom reference that the captures link to the image's `loc`), overlays.

## 9. Logout, reconnect, bans

Code: `bworld/src/client.rs` (`login`: `world/IsBanned`; `logout`), `bworld/src/host.rs` (`delete_object` of a connected
client), `bworld/src/run.rs` (`poll_net` runs the kicked logouts first), `server/src/lib.rs` (`RuntimeServerCommand::Disconnect`:
the connection task sends the clean disconnect frame and closes).

- Login asks `world/IsBanned(key, address, computer_id, null)` before the client exists; a true answer refuses the login
  (`LoginRefused`; the reason traced from the list's `message` or `reason`). DreamDaemon did not call `IsBanned` for the
  loopback synthetic client (`login_route_sequence.sh`): which logins it skips (host, guest, loopback) is unverified. Decision:
  call it for every login, since the game's bans live there.
- `del(client)` (a kick): the connection is told to close, and at the next net poll the mob's `Logout()` runs and
  `mob.client` is cleared; the client's `Del()` is not run again. The mob is read before the delete (a deleted object's vars
  read null).
- A connection that closes runs `client/Del()`, then the mob's `Logout()`, unless another live client has taken the mob
  since (a reconnect).
- Reconnect: the key's next login gets the same mob back (BYOND's default `client/New`).

Proof: `net_login` `kick_logout_and_reconnect` (`fixtures/byond-516/login_route_probe.dm`): a banned key refused; KICK,
LOGOUT, the reconnect's LOGIN with the same mob, the last LOGOUT, which is DreamDaemon's order on the same probe
(`login_route_dd.dme`, `login_route_sequence.sh`: `LOGIN|BigBadE|[0x3000000]`, `KICK`, `LOGOUT|..|[0x3000000]`,
`LOGIN|..|[0x3000000]`, `LOGOUT|..|[0x3000000]`).

## 10. winget

Code: `bworld/src/client.rs` (`World::winget`, `winget_reply`, `ClientConn::wingets`), `bworld/src/host.rs` (`WinGet`,
`WinExists`), `server/src/lib.rs` (`RuntimeServerCommand::Winget`; the session's `0x00a9` answer becomes
`RuntimeServerEvent::WingetReply` when a world is attached).

Grammar, from a real Dream Seeker 516.1687 against DreamDaemon (`fixtures/byond-516/winget_capture.sh`: DreamDaemon on
loopback 17993, `rd-proxy` on 17994, Dream Seeker started minimized and closed by the script; `rd-decrypt --full` on the capture it writes. The capture is not
committed: it holds the real client's login):
- `winget(p, control, params)`: server `0x00a9` `control NUL params NUL` and a zero u32 (a null control is empty).
- `winexists(p, control)`: server `0x00a9` `control NUL` and `00 00 00 00 00 01`.
- The answer: client `0x00a9` `text NUL` and a zero u32. No id: the answers come in the order asked. A missing control
  answers the empty text; `winexists` answers the control's type (`MAIN`).

The asking proc parks like a prompt (section 6); the answer is the text. A connection that closes answers null. An answer
with no query pending is dropped (traced). The answer is not counted by the flood guard (dropping it would leave the proc
parked forever), and the connection task keeps sending while a query is out.

Proof: `net_login` `winget_parks_until_the_answer`: our five queries equal DreamDaemon's bytes, and the world logs what
DreamDaemon logged with the real Dream Seeker (`640x440`, `pos=960%2c500;is-visible=true`, empty, `true`, `MAIN`).

## 11. Game login (FluffStation on bworld)

Tool: `runtime/tools/game_login_attempt.sh <out>` (after `tools/build/build.sh dm`; through the test_world slot). The game image
boots with the port open on loopback 17995; after `INIT_S` (300 s) a client logs in and stays `LINGER_S` (160 s): the
synthetic client (`rd-headless-bootstrap`) by default, a real Dream Seeker (minimized, closed by the script, every frame traced
with `RUSTYDREAM_PACKET_TRACE=all`) with `CLIENT=seeker`. The world ends at its own cap and prints its report.

First attempt (2026-12-08): the login reached `client/New` and failed inside it. Fixed on the way, each checked against
DreamDaemon:
- `istype(C)` with `var/client/C` was false: `/client` compiles to primitive 59 (`bvm` `is_type`; the login probe's `CLIENT`
  line).
- A client printed as `/client`; it prints its key (`obj_text`).
- `world/IsBanned()`'s `..()` was missing: the default answers null (no ban file kept).
- `call(client, "fit_viewport")` found no verb: `call(obj, "name")` and `obj.name()` also find a verb, by name or (a verb
  with `set name`) by the last segment of its path (host corpus `call_by_name_verb`).
- A `/client` made by the host did not run its own var initializers (`var/list/sent_assets = list()`): `Vm::init_object` at
  login; `client.view` starts as `world.view` (the game's `getviewsize(view)`).
- `client << 'file.ogg'` and `world << 'file.ogg'` (the round-start announcement) printed the path: they are sounds (section 7).

Result with a real Dream Seeker 516.1687 (`CLIENT=seeker`, the last run): the login completes with no runtime error on the
client path (the run's three runtime error sites are the map's, `HasBelow(z)` and two shuttle definitions, all before the
login); the chat output reaches the client ("Your connection has been verified.", the changelog notice, "Starting game...",
the mode, "Welcome to NLS Southern Cross"); the round starts; 14 wingets were answered by the client (`dpi` = `1.250000`, the
rest empty); `client.screen` holds the click catcher. 3844 resource listings (`0x00fe`), 718 appearance descriptions, 158
`0x00a8` winsets and 38 `0x0084` browse frames were sent.

Not reached (the blockers, in the order a player meets them):
1. The browser UI never reported ready: the client sent no Topic (`0x0081`) in 160 s, so the tgui chat, stat panel and lobby
   windows (all browser windows whose page calls back through `byond://` links) never initialized. The client asked for the
   resource archive (`0x000b`, `0x000d`, `0x0019`), got `0x0009`, then only answered wingets; whether it was still downloading
   the 214 MB `.rsc`, or is missing a browse/resource step, is not settled: needs a capture of the same login against
   DreamDaemon (`rd-proxy`) to compare.
2. The lobby mob is in nullspace (as on DreamDaemon), so no map was shown and nothing walked; joining the round needs the lobby
   window (blocker 1).
3. Not built: client images (`0x0033`/`0x0034`), overlays in appearances, drag/drop/wheel layouts, `input() in list`, prompt
   reference answers, the native stat panel (the game does not use it: its stat panel is a tgui window).
4. The boot itself takes about 300 s on bworld before the round can start (another lane's work).

What was seen in the Dream Seeker window is not recorded: the lane does not take screenshots (no screen access was granted),
so the check is by the frames both ways.

## 12. Browser windows (blocker 1 of section 11)

Method: the same login through `rd-proxy` against DreamDaemon and against bworld, decoded with `rd-decrypt --timeline` (both
directions in capture order; `0x00a0` large frames decoded). Tools: `runtime/tools/game_seeker_capture.sh` (`BACKEND=dd|bworld`,
the game; server 17997, proxy 17998) and `runtime/fixtures/byond-516/interface_capture.sh` (`BACKEND=dd|bworld`, the interface
probe `interface_probe.dm`: a `.dmf` skin, `client.script`, a page whose `<img>` and `<script>` come from `browse_rsc()` and
whose script calls back with `byond://?probe=page`). Dream Seeker runs minimized inside a kill-on-close job object
(`runtime/tools/run_seeker_job.ps1`), which reports any pid it cannot end. Raw captures stay out of git (they hold the
client's key).

What DreamDaemon does and bworld did not (each fixed, with its test):
- `0x00af` is the world's own interface: the `.dmf` text of `world.skin`, read from the `.rsc`, then `\0`, the hub, `00 00`.
  bworld sent the built-in default interface, so the game's skin controls (`lobby_browser`, `browseroutput`, the stat
  browser) did not exist on the client and every page sent to them was dropped. This was the blocker. Test:
  `net_login::world_interface_reaches_the_client`.
- `0x008d` carries `client.script` then `\0\n\0` (`ServerPacket::ClientScript`; `packet_dispatch.rs`).
- `0x00ef` (phase three) and `0x0072` carry `world.hub` (`RuntimeListenerOptions.world_hub`, `World::listener_hub()`).
- No `0x00fe` resource names at login: DreamDaemon names a resource only when the world `browse_rsc()`s it. bworld named all
  ~4000 resources at login; the client then selected the skin's registration and waited for metadata that never came.
- A `0x003c` selection is answered at once, in the initial phase too, with compressed metadata (`##action=load_rsc`,
  namespace `resources`); the client pulls part 1 (`0x009f`, 13 bytes) and gets the gzipped `.rsc` bundle (`0x00a0` frames
  past 64 KB). One `0x003c` may carry several registrations (the game's held 15). A DMI or PNG goes in transformed (type
  `0x86`), anything else as it is under its project path. Test: `net_login::selected_resources_arrive_as_a_bundle`.

Decision: every selection is served as a bundle. DreamDaemon serves a small single file as plain metadata (the probe's 75 B
PNG and 146 B script); the size where it switches was not measured, and the client accepts a bundle for any size (the
probe's real Dream Seeker loaded both files from bundles and called back).

The 214 MB `.rsc` is not the wait: DreamDaemon never sends it at login; a client fetches only what it selects.

Result: on the probe, a real Dream Seeker against bworld selects the PNG, loads it, runs the page's script and sends the
Topic (`TOPIC|probe=page` in the world log), as on DreamDaemon.

- `output(file, control)` sends the file, not its path: plain `0x009f` metadata (the file's type byte, its last path
  segment, `##action=output_file;window=<control>`) with no selection before it; the client pulls part 1 by the file's id
  or, when it has the file, answers `id ffffffff 01`. bworld sent the path as `0x00a7` text (the game's commandbar spy got
  the words `html/typing_indicator.html`). The session learns the ids it announced (`ConnectionState::expect_output_file`)
  and gives their requests their own actions. Tests: `net_login::output_file_reaches_the_client` (DreamDaemon's bytes for
  the probe's spy page), `resources::output_file_metadata_matches_dreamdaemon`,
  `session::tests::output_file_transfers_need_no_selection`.
- A 9-byte `0x009f` ending in 1 is "I have it" (DreamDaemon's client sends it for a cached file); only 2 ("received") was
  accepted, so a client with a cached file was disconnected. Both are accepted now (`ResourceComplete.cached`).

Replaying a recorded server stream: `rd-replay <capture> --port N [--cut N] [--drop 00fe,...]` decrypts the recording's
server frames and sends them again under a new client's key (the recorded hello, the frames before the client's `0x00b7`
after its phase one, the rest after its `0x00b7`) and prints what the client sends. A real Dream Seeker is shown a recorded
game login in seconds instead of a 300 s world boot; cutting or dropping frames finds the one a client stalls on. Replaying
DreamDaemon's game capture reproduces its client's answers (the `output_file` answer, `0x000b` with the mob ref, the
wingets, the bundle part requests).

Live game runs 2026-12-08 (after the fixes above) stopped 2 s after the client's `0x00b7`: neither side sent anything more.
The same server stream replayed with `rd-replay` (direct, on the same port, through `rd-proxy`, with the live 2.2 s delay) was
answered at once (`0x000b`, the wingets, the tgui `type=ready` Topics of `lobby_browser`, `browseroutput`,
`rpane.mediapanel`), so the frames were not the cause. The world's trace was: `connection failed: appearance references
unregistered resource index 451`. The per-connection encoder (`OutboundServerBuilder`) accepted an icon only once a `0x00fe`
had named its registration; with no names at login, the first icon-bearing appearance (a lobby screen object) ended the
connection task. DreamDaemon names no icon: a `0x000e` advertisement introduces its registrations by position (login table
then each late entry), and the builder now counts them. Tests: `appearance_resources::advertised_registrations_need_no_name`;
`net_login::world_interface_reaches_the_client` (the probe's mob has an icon nobody names: DreamDaemon's `0x000e` table, byte
for byte, and the appearance at registration 1, as in its capture). A test that attaches a `Net` by hand now uses
`World::attach_net` (as `OpenPort`), which also hands the world the catalog its appearances find icons in.

A fixture `.rsc` keeps every resource it ever held, in the order first compiled: two archives built from the same sources
order their `0x000e` tables differently unless built fresh (`interface_dd.rsc` and `interface_probe.rsc` are). The game's
table also differs from DreamDaemon's (4102 entries starting `35ee9956`, bworld 4075 starting `284fd600`); not followed yet.

Still different (no client effect seen yet): `0x0071` is the mob's ref on DreamDaemon (0 on bworld) and it comes after the
login's first winsets and `output()`; winget query ids increment on DreamDaemon (all 0 on bworld); phase-two byte 5, the
feature word and the mouse word differ; DreamDaemon's verb descriptors (`0x0011`) for the game carry a 4-byte verb id and
end `ff 00 05 00` (bworld: 2 bytes, `ff 00 04 00`). The bworld probe world did not end on `del(world)` inside
`client/Topic` (it ran to its cap).

Live game run after the map fix (2026-12-08, `game_seeker_capture.sh`, bworld): the client went on past its wingets and sent
the game's Topics (19 `0x0081`: tgui lifecycle logs, `asset_cache_confirm_arrival=3`, ping replies, `visible`), and the world
answered with tgui updates and chat. The sequence of server commands from the first `browse()` to the mediapanel page is the
same as DreamDaemon's (pages, `browse_rsc` names and advertisements, `winget`s, the asset cache verify pages, `winset`s); the
pages differ only in `documentId` (the world time). The same run against DreamDaemon with the client's cache warm gives the
same client messages, React error 299 and `bundle-not-started` included: the cached bundles run before `#react-root` is parsed
(the page's first `byond://` call, the `script-start` report from a timer, left while the body was still being parsed, which stops the parser in the WebView2: no `document` crumb, held assets released by `readystatechange`; fixed 2026-12-08, calls and sync bundles now wait for `Byond.documentParsed`). The cold-cache
DreamDaemon capture downloaded the bundles first (a `0x003c` selection, two `load_rsc` bundles of 133 and 437 KB) and its
windows reported `ready`. Still different: the client sends bworld two `0x000c` messages (`01000000`, `00000000 05000000`)
it does not send DreamDaemon.

Lobby join, first attempt (2026-12-08, `CLIENT_ARGS="--auto-browser-callbacks --tgui-act ready" game_login_attempt.sh`, the
synthetic client, bworld): the lobby's `ready` act reached `ui_act_ready` (`[net] c1 Topic "...type=act/ready..."`), the
round started ("Starting game...", the station welcome, the welcome sound), and 35 s later the world logged `Mob with client
has been deleted` (code/content/mob/mob.dm:22) with no map sent: the readied player's new mob never became the client's mob.
Not followed yet; two leads: the synthetic client answers no `winget` (each parks as a prompt, 28 of them, so a spawn path
that asks the client waits forever), and bworld's client-mob transfer at spawn (`key`/`ckey` or `client.mob` assignment)
is unproven. The synthetic client used to stop at phase two on the game ("declared 3819 initialization resources but
advertised 4075"): DreamDaemon declares 3819 and advertises 4102 for the game too, so it is now a note.

Leftover processes: Dream Seeker children 38008, 6048, 35140 (before the job was used), 259732 and 148552 (outside the job);
each refuses termination ("Access is denied", no command line, tiny memory) and is reported, not fought.
