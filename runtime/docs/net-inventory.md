# bworld network inventory (lane feat/runtime-net-1, 2026-12-07)

What a connected client needs, family by family, against what `bworld` (the world that boots the game) can supply today.
The protocol families are the ones `compatibility-516.1687.md` marks complete. Marks:

- **in bworld**: the data exists in the world store or the image and only needs reading out.
- **accessor**: the data exists but bworld needs a new accessor, a routing hook or dirty marking to hand it to the network side.
- **missing in bworld**: bworld has no model of it yet (it must be built before the family can carry real data).
- **not in protocol**: the protocol crate has no complete grammar for it (ledger unchecked) or no capture.

The protocol/server crates hold the wire side of every row (codec, encoder, golden test); "I/O side" rows need no world data.

## Packet families

| Family (selectors) | Carries | bworld today | Mark |
|---|---|---|---|
| Handshake, RUNSUB, checksums, sequence, reset/quit, reconnect (`0x0001`, framing) | keys, sequences | nothing needed | I/O side |
| Topic/export query (`0x83`) | `world.Topic(T, addr, master, key)` text or number reply | `/world/Topic` exists in the game (`code/world/world.dm:359`); bworld can call a proc on `world` but nothing routes a query to it (`OpenPort` answers 0, `host.rs` `b"OpenPort"`) | accessor (step 1) |
| Phase one identity (`0x001a`) | opaque 50-byte proof; no key text on the wire | nothing to map it to a key: BYOND's hub validates it, we cannot. Probe fixtures set `client.authenticate = 0` | missing (needs an identity policy, see "Login identity") |
| Phase two/three, cache list, `0x006a`/`0x00cd`, `0x00b7`/`0x0019`, `0x0018` | resource count, ordering | resource count from the `.rsc` (`World::rsc_path`) | I/O side + in bworld |
| Tick/icon/view (`0x0037`, `0x00c8`, `0x003e`) | `world.tick_lag`/`fps`, `world.icon_size`, `world.view`, map size | image `WorldInfo.view_dimensions`, `icon_dimensions_format`; live values are world vars (`BI_WORLD_MAXX/Y/Z`, `tick_lag`) | accessor |
| Interface (`0x00af`, raw DMF in the bootstrap) | the skin `.dmf` text | image `WorldInfo.skin` (a `ResId`), text in the `.rsc` | accessor |
| Server information (`0x0072`) | `world.name`, status, instance word, token | `world.name`/`world.status` are world vars | accessor |
| Client mob reference (`0x0071`), eye/perspective (`0x0038`) | `client.mob`, `client.eye`, `perspective` | no `/client` object exists | missing in bworld |
| Incoming text (`0x0027`) | `output()`/`<<` to a mob or client | `Host::output` drops it ("no clients are connected", `host.rs` ~1107) | accessor (route to the client queue) |
| Verbs (`0x0011`) | index, name, desc, category, argument descriptors, membership changes | image `ProcDef.is_verb/name/desc/category/params/flags`; the `verbs` var of atoms is handled (`host.rs` ~394); no per-client verb set | accessor (client verb set from mob + client verbs) |
| Resource names, transfer (`0x00fe`, `0x003c`, `0x009f`, `0x00a0`) | resources by id from the `.rsc` | the `.rsc` path is known; the server crate already scans an `.rsc` (`RuntimeResourceCatalog`) | in bworld (I/O side answers from an immutable Arc) |
| Map size, turf/area runs (`0x0061`, `0x0020`, `0x0008`, `0x0007`) | per-cell turf appearance id, area instance, lifecycle batches | turfs and areas per cell exist (`World` map); no appearance ids | accessor + missing appearance interning |
| Appearance (`0x0026`) | interned appearance: icon resource index, state, dir, layer/plane, color, alpha, transform, overlays/underlays, filters, render strings | the vars live on each object (`APPEARANCE_VARS`, `host.rs`); bworld interns nothing, so there are no appearance ids and no "new since last tick" log | missing in bworld (new module: appearance table) |
| Movement/visibility (`0x006a`, `0x0009`, incremental moves) | what the client sees and its changes | the sight kernel (`sight.rs`, `visible_turfs`) runs on the live world only; no per-client last-sent state; no dirty chunks | accessor (sight on a snapshot) + missing (snapshot, dirty marking) |
| Screen objects, client images (`0x0076`, `0x0033`/`0x0034`) | `client.screen`, `client.images` | no `/client` object | missing in bworld |
| Stat panel (`0x006b` family, stat rows) | `Stat()`/`stat()`/`statpanel()` | no client; the game uses tgui for its stat panel (`stat_panel_window.dm`), only 3 `stat(`/`statpanel(` sites | missing (low priority for the game) |
| Browse, browse_rsc, targeted output, winset (`0x0084`, `0x00a7`, `0x00a8`) | HTML, options, control params | `WinOutput`/`WinSet`/`Browse`/`BrowseOpt`/`BrowseRsc` dropped (`host.rs` ~1893) | accessor (route to the client queue) |
| winget reply, file chooser | client round trip | not captured (ledger: "no captured `winget` reply") | not in protocol |
| Sounds (`0x006d`, `0x00f0`, play/update/stop) | `/sound` fields | `sound()` makes a `/sound` object; `<<` to a client is dropped | accessor |
| Inbound verb/command (`0x0002` command forms) | verb index + typed arguments | procs callable through `Runner::call`; no client verb table | accessor |
| Inbound Topic link (`0x0081`) | href to `client.Topic` | `/client/Topic` exists in the game; no client object | missing (client) |
| Mouse/drag (`0x0002` mouse forms) | Click/MouseDown/MouseDrop envelopes | the game overrides them on `/client` (`code/engine/kernel/entry.dm`) | not in protocol (ledger: no retained `0x0002` mouse frames) + missing (client) |
| Movement keys (`0x0002` movement macro pulses) | direction | `/client/Move` exists (`mob_movement.dm:190`); no client | missing (client) |
| Prompts/alerts (`input`, `alert` replies) | prompt id, typed value | not modelled (a prompt to a nobody-client today errors or returns null) | missing in bworld |

## `/client` at login: what the game uses

Counted on origin/master (`git grep -P`, `code/` and `interface/`). bworld today has **no `/client` object at all**: there is no
`Kind` for it, no client list, and every client-facing built-in is a counted `note:` that does nothing.

| Proc/var | Game sites (files) | Where it matters | bworld today |
|---|---:|---|---|
| `/client/New` overrides | 3 (3) | `client_procs.dm:216` (the login: session, prefs, tgui panel, winsets, `..()` runs `mob.Login`), `movement.dm`, `mediamanager.dm` | none |
| `/client/Del` | 1 (1) | `client_procs.dm:371` | none |
| `/client/Topic` | 2 (2) | `client_procs.dm:16`, `metrics_capture.dm:267` | none |
| `/world/Topic` | 1 (1) | `world.dm:359` | callable, not routed |
| `/world/IsBanned` | 1 (1) | `is_banned.dm:3`; BYOND calls it before `client/New` and refuses guests through it | callable, not routed |
| `Login()` overrides | 68 (55) | new_player, observer, living, ... | callable; nothing calls it |
| `Logout()` overrides | 11 (10) | | callable; nothing calls it |
| `/client/Move` | 2 (1) | `mob_movement.dm:190` | none |
| `/client/Click`, `MouseDown`, `MouseUp`, `MouseDrop` | 4 (1) | `entry.dm` (the one input path) | none |
| `client.mob` (and `C.mob`, `src.mob`) | 127 (62) | | `mob.client` is a listed mob var with no value |
| `.eye` | 31 (16) | | none |
| `client.view` / `view =` | 59 (33) | viewport fit | none |
| `.screen` | 41 (21) | HUD, click catcher | none |
| `.images` | 51 (23) | client images | none |
| `ckey` | 1287 (341) | everything keyed by player | `mob.ckey`/`key` are listed mob vars; no client |
| `.key` | 840 (289) | | as above |
| `.address` | 65 (19) | bans, logging | `world.address` is null; no client |
| `computer_id` | 72 (14) | bans | none |
| `byond_version` | 18 (11) | login refuses below `MIN_CLIENT_VERSION` | none |
| `byond_build` | 20 (10) | spoof check: refuses `byond_build < 1386` | none |
| `connection` | 2 in `client_procs.dm` | login returns null unless "seeker" or "web" | none |
| `winset(` | 63 (30) | three at login | dropped |
| `winget(` / `dx_winget`/`dx_winexists` | 6 (3) + login round trips | `acquire_dpi`, `asset_browser_checked` | dropped; reply not captured |
| `browse(` | 40 (29) | | dropped |
| `output(` | 70 (11) | chat | dropped |
| `browse_rsc(` | 10 (8) | asset sending | dropped |
| `sound(` | 108 (49) | | made, delivery dropped |
| `stat(`/`statpanel(` | 3 (2) | | none |
| `OpenPort(` | 6 (3) | TGS only (`code/world/tgs/`) | answers 0 |

## Login identity

The phase-one payload carries an opaque proof, not a key. DreamDaemon learns the key from BYOND's hub; we cannot validate the
proof. Any login on our server therefore needs an identity policy chosen by the operator: for the probe fixtures
(`client.authenticate = 0`) the key is `Guest-<n>` as BYOND assigns it; for a local test of the game, a configured key. This
is a decision for the user, not a protocol gap.

## Scheduling

bworld's `Runner` runs virtual time: it jumps the clock to the next wake-up and never waits in real time (`run.rs` module doc).
A server must pace ticks in real time (`world.tick_lag`) and drain the client queue at the start of each tick. That pacing is a
new run mode, not a change to the boot path.

## Where the server crate's order differs from DreamDaemon at login

`captures/official-516.1687-login.json` (the probe world `fixtures/byond-516/protocol_probe.dme`; transcript in
`official-516.1687-login-transcript.md`). After the client's `0x00b7`, DreamDaemon sends one batch: `0x0037`, `0x00c8`, `0x003e`,
`0x008d`, `0x00af`, `0x0072`, `0x0071`, then **the login's own output** (`0x0027` "PROBE login", the verb `0x0011`), then the
appearances (`0x0026`, the mob's appearance named after the key, `BigBadE`), `0x0009`, `0x0038`, the map (`0x0061`, `0x0020`,
`0x0008`, `0x0007`) and `0x006a`. So DreamDaemon runs `/client/New` and `mob/Login` between `0x0071` and the map, and the map it
sends is the world after `Login()` (the mob at 2,2).

The server crate (`handle_connection`) sends the whole bootstrap from a fixed `RuntimeWorldLayout` before the world knows the
client, and publishes the connection to the world (`InteractiveReady`) only after the client reports resource readiness. Step 2
therefore needs a login barrier inside the bootstrap: after `0x0071` the I/O task sends a connect event and waits for the world
thread to run `/client/New` and `Login`, then continues with the direct messages it produced and the map as it stands after
`Login`. The key is part of what the world needs: the capture's mob appearance carries the key `BigBadE`, which is not readable
from the phase-one bytes (see "Login identity"), so a replay needs the key supplied by the identity policy.

## Where the design does not fit the code (found by the inventory)

- **No appearance table.** The design (section 1, point 4) takes appearances as "interned and immutable once made". In bworld an
  appearance is the set of appearance vars on each object (`APPEARANCE_VARS`, `host.rs`); nothing interns them and there are no ids.
  Step 4 needs a new module that interns `(icon, icon_state, dir, layer, plane, ...)` into ids on the world thread and appends new
  ids to an `Arc`-shared log; `x.appearance` reads and writes copy vars and stay as they are.
- **Dirty marking has one write point to join.** The sight cache's write points (`sight_touch` from the slot write of `opacity`
  and `luminosity` in `Host::set_var`, `sight_touch_turf` from `relocate` and turf replacement in `world.rs`) are where chunk dirty
  marking goes; the appearance vars need the same check in the slot write (one compare of the var id against a small set).
- **Virtual time.** bworld's scheduler jumps the clock to the next wake-up (`run.rs`). With a port open the clock must follow the
  wall clock; step 1 adds that pacing to the scheduler only while a listener exists.
- **Login order.** See above: the server crate's bootstrap is world-independent; DreamDaemon interleaves `client/New`/`Login`.
- **Identity.** No key is on the wire; an operator-chosen identity policy is required (see "Login identity").
- **Topic null reply and `0x83` captures.** The tree has no DreamDaemon capture of a `0x83` query or reply (`protocol.md` cites
  community clients); the null-result form is unknown. Step 1 closes the query without a reply on null and says so.

## Step 3 (landed): what changed in the table

- Targeted output (`0x00a7`), winset (`0x00a8`), browse (`0x0084`; `browse(null, ...)` is operation 1): from the bworld host
  builtins `WinOutput`, `WinSet`, `Browse`, `BrowseOpt` to the client's queue. `output()` carries the line's newline on the wire
  (capture). Byte-equal to the two payloads the headless `ui-output` capture keeps.
- Verb input (`0x0002` registered-command form): the verb runs with `usr` the client's mob and `src` the mob (the client for a
  `/client` verb); only a verb in the mob's or the client's `verbs` runs; number and text arguments.
- Movement (`0x0002` movement form): `client/North()`... when the game defines them, else `client/Move(turf, dir)` when defined,
  else BYOND's step of the mob.
- Topic (`0x0081`): `/client/Topic(href, href_list, null)` when defined; BYOND's default (`hsrc` from `src=`) is not done.
- Session: a client that skips the `0x000c` readiness packet (no capture has one) goes active at its first input packet
  (protocol `session`); a world-login connection does not wait for readiness.
- Not done: sounds (`<< sound()` to a client is dropped with a gap note: no server command carries one yet), stat panels,
  `browse_rsc` (late resource registration), prompts (`input()`/`alert()` to a client need the interpreter to park a fiber on the
  reply), mouse input (`Click`/`MouseDrop` from `0x0002` mouse forms), key events.

## Step 2 (landed): what changed in the table

- Client mob reference (`0x0071`), eye (`0x0038`): bworld has a `/client` (`client.rs`); `client.mob`, `client.eye`, `mob.client`,
  `key`, `ckey`, `address`, `computer_id`, `byond_version`, `byond_build`, `connection` are set at login.
- Incoming text (`0x0027`): routed to the client queue. Verbs (`0x0011`): registered at login (verbs without arguments).
- Phase two (`0x003b`): from the program, except `client.authenticate`, which the image does not expose (`BWORLD_CLIENT_AUTHENTICATE`).
- Appearance (`0x0026`): interned per login into dense ids (`client::AppearanceIds`), not yet a world-level table (step 4).
- The design's "connect event" is `ClientLogin` inside the bootstrap, not `InteractiveReady` after readiness: DreamDaemon's
  stream carries the login's output before the map, so the world must log the client in before the I/O task sends the map.


## Lane 2 (feat/runtime-net-2): corrections

`net-threads.md` section 1 maps every feature to the existing protocol/world/engine/server code it reuses. Three rows above were
wrong: mouse frames are decoded (`protocol::input::MouseCommand`, `SessionAction::Mouse`; only the routing to the world is
missing), screen objects and client images have encoders and a receiver tracker (`protocol::world`), and an appearance table
exists in the old world crate (`world::appearance::AppearanceStore`). What is truly absent is the live map diff: the old
endpoint only ever sent a pinned transition batch.

Step 2 of lane 2 (the map stream): `0x0061`, `0x00f1`, `0x0007`, `0x0008`, `0x0026` and `0x006a` are now built from a per-tick
snapshot (`bworld/src/mapnet.rs`, `server/src/mapfeed.rs`); the per-login `client::AppearanceIds` is replaced by the world's
appearance table. Still missing: overlays/underlays, screen objects, client images, sounds, prompts, mouse and key routing.
