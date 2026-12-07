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
| Mouse (`0x0002` mouse forms) **corrected**: decoded, not missing | `protocol::input::MouseCommand` (every mouse proc and slot shape), `SessionAction::Mouse`; the listener only acknowledges it (research endpoint) | an event to the world thread and the call into the game's `/client` mouse procs (`code/engine/kernel/entry.dm`) |
| Keys | `protocol::input` physical key forms | routing to `/client` key verbs |
| Topic link (`0x0081`) | `SessionAction::Topic`; engine `parse_href_list` | `/client/Topic`, BYOND's default `hsrc` dispatch |
| Output, browse, winset | `server` `TargetedOutput`, `Browse`, `Winset`, `Text` | host builtins route to the client queue (lane 1) |
| `browse_rsc` | `server` `BrowseResource` and its late-resource table | the host builtin (`BrowseRsc`) to the command |
| winget | `server` `InterfaceQuery` (`0x00a7` control query) and the `0x00a9` browser-control reply in the session | the call that waits for the reply (a parked fiber) |
| Prompts, alerts | `server` `Prompt`/`Alert` commands, `PromptReply`/`AlertReply` events; engine `prompt_input_flags`, `convert_prompt_reply`; world `prompt`/`resolve_prompt` bookkeeping | parking the calling fiber until the reply (bvm hook) |
| Sounds | `protocol::ui::SoundCommand` encoder, the channel tracker in `server` tests; world `SoundPlayback`/`SoundUpdate` model | a `/sound` to a client becomes a command (no `RuntimeServerCommand` carries a sound yet) |
| Stat panel | `protocol::ui::StatPanelUpdate` (`0x006a` stat form), `SessionAction::StatPanelSelection` | running `Stat()` for each client and its rows |
| Screen objects, client images **corrected**: in protocol | `protocol::world` `ScreenUpdate`, `ClientImageAdd`, `ClientVisualStateTracker`; world `add_screen`/`add_image` | watching `client.screen` / `client.images` |
| Appearance table **corrected**: exists | world `AppearanceStore` (interning of the old world's `Appearance`); bworld interns `RuntimeAppearance` per login (`client::AppearanceIds`) | one world-level table (step: the map) |
| The map after login (`0x0007`, `0x0008`, `0x00f1`, stat `0x006a`) | encoders and the receiver model: `LifecycleMixedPacket`, `MapWorldUpdate5161687`, `WorldStreamState` (decode/validate). **No live map diff exists anywhere**: the old endpoint sent a pinned transition batch (`send_pinned_live_transition_batch`) | the snapshot, the per-client diff and its worker pool (new) |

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
