# Window synchronization and rendering

## Decisions

Retain the tracked DM output graph, the window protocol, the immutable map snapshots and the ordinary Dream Seeker map. Publish authorized visual data once. Let the destination decide when and how to draw it. A preference edit must not depend on finishing a preview. Rendering, input and persistence have different completion points.

The first two sections describe implemented framework changes. The rendering section describes the target and its acceptance gates. The implementation pass records current coverage. Its data names are descriptive, not new DM forms.

## UI publication contract

- [x] Use one publication boundary for native TGUI browsers and embedded column children. Each store owns its cursor, pending commands and recovery. A new acquisition releases old work. An old child cannot send through the new one.
- [x] Resolve the receiving window in tgui.get_payload, then pass its shell id and full-answer flag through present_tgui_data. A forwarded output and its holder see the same context. Clear the context on release. A full preferences answer invalidates that shell's delivery records and can resend frames. Catalogs still building follow in a later push.
- [x] Keep generated tracked reads and phase R pushes. For another object's data use ui_watch_data and ui.watch_data. Setup watches its existing editor revision. While building a synchronous editor record, capture actual preference paths read, including indirect palette and job lookups. Keep those paths with the existing per-window delivery record. Writes invalidate just the readers, an editor action invalidates its own output too, and a slot reset invalidates all. External-state editors continue rebuilding when requested.
- [x] Apply each accepted message in events/snapshot.ts before React observes it. A normal answer replaces its data, including missing fields. Register partial maps explicitly in events/publication.ts. A map patch replaces each named entry wholesale. A sparse editor null means no answer. An ordinary value null clears the value. Never deep merge permissions or list members. Client state never crosses window generation, interface or character ownership. A structure change starts a new patch set. An announced catalog version is not delivery of that catalog.
- [x] Keep temporary intentions separate from confirmed data. dispatchOptimistic sends a normal command. An in-memory receipt follows the payload through middleware without adding JSON. Each operation owns exactly its own rollback. A refusal, cancellation, unsent action, expiry or teardown releases the edit. A commit waits for a newer data publication. Ordinary non-optimistic actions continue to use the existing receipts. No automatic replay of mutations.
- [x] Protect setup editor actions against a slot switch. Scalar edits also carry a per-key edit id. A server rejection restores server values. Loadout operations settle individually and remounting does not switch loadouts. Nested edits must copy mutable branches before validation, especially before evicting an item.
- [x] Keep background category reads in the bounded panel budget on an acquired preferences shell. Writes still pass through the ordinary limiter.

### Requirements for another UI

Start with complete ui_data answers. Use declared actions and existing generated dependencies. Add sparse delivery only when a measurement justifies it. Document identity, reset, absence and deletion semantics, and test a full recovery without prior browser state. For optimistic edits keep the component's temporary state keyed by the affected object and edit, and dispatch through the shared receipt helper. A committed command acknowledges execution, not disk persistence. A requested UI resync is always read-only.

One limitation of the current protocol is that a later data revision is a window-wide barrier. Do not predict an operation whose actual result is delayed behind a separate job. Such jobs must publish a domain completion version, as preview frames already do. Do not claim that a general command receipt means an individual editor field or background job succeeded.

### Verification

Run snapshot, navigation, column host, character setup, drag, geometry and snap tests together. Exercise back-to-back revisions without a React paint, missing middle packets, stale owners, multiple pending edits, rejected equipment changes, and resync after reuse. In the DM test world run creator_editor_delivery and preview_toggles_are_live_settings. For live testing measure input to receipt, receipt to installed data, and installed data to paint separately. Count resyncs, rejected actions, payload bytes and editor rebuilds per edit. Never record private form contents.

## Window management

- [x] Window.tsx resolves sizing for existing callers and accepts an explicit sizing option. Persistent uses a player resize or the declared dimensions. A position-only save is not a resize. Content follows measurement until manually sized. Prompt remeasures on a new acquisition. Fixed uses declared dimensions and has no resize grips. Embedded windows let the column place the frame. Responsive content uses the available frame and CSS rather than a second size writer.
- [x] Character and game settings use persistent scopes. Keep position, user size, display density and reset separate. Do not raise persistent windows to their loaded content's minimum. Clamp the displayed frame to the available monitor, preserving manual size on a later move. The reset control clears saved geometry.
- [x] Snap vertically to the main client and panel top, prefer the nearest edge and keep the dock preview and drop check on the same 16 CSS pixel seam tolerance. Discard a previous drag's late column measurement. Preserve the manual dock button.
- [ ] Verify real movement across mixed DPI monitors, grip drags, position reset, docking, undocking and opening an enlarged window on a smaller display. Validate focus after closing and reopening. Browser geometry tests cannot model all native frame offsets.

## Rendering architecture and migration proposal

### What runs today

| Path | Current responsibility | Source |
|---|---|---|
| Content and entities | Tracked state drives draw and capability layers. A simple mob chooses life state, held objects and effects. | code/engine/present/look.dm, outputs.dm, code/content/mob/living/simple_mob/appearance.dm |
| Human and clothing | body_look, worn slots, species overrides, hiding, directional tail order and cached blends. Some wounds bake by limb and can be absent until completion. Pose and size apply separately. | code/content/mob/living/carbon/human/human_look.dm, update_icons.dm |
| Synthetic | Robot draw delegates to chassis-specific look_parts and applies modules, emissives and status effects. | code/content/mob/living/silicon/robot/robot_look.dm |
| Customization | Palette links are stored separately from resolved color. Main preview dresses a mannequin, converts to iconforge jobs, then returns PNGs. Some cases flatten synchronously. Robot and pAI previews extract icons directly. Marking thumbnails can use a fixed human silhouette. | code/content/client/preferences/types/character/color_palette.dm, preview_async.dm, play_mode_preview.dm, BodyMarkingsEditor.tsx |
| Map | RuntimeAppearance stores the icon, layer references, transform, color, flags and render metadata. MapNet observes changes, interns appearances and prepares interest regions. | runtime/crates/server/src/lib.rs, runtime/crates/bworld/src/mapnet.rs, mapnet/interest.rs |
| Moving grids | Projected atoms retain source interaction identity. Grid sight, destination anchoring, mask placement and independent transforms influence which pixels appear. | runtime/crates/bworld/src/mapnet/scenery.rs, mapnet.rs |
| Delivery | The world freezes a shared MapSnapshot with 16 by 16 chunks. Each connection receives a MapFrame through a bounded mailbox. ClientMapState on Tokio workers diffs against that connection's installed state. | runtime/crates/server/src/mapfeed.rs |
| Lighting | Client planes combine floor, visibility, wall spread and character lighting. Grid copies must project masks independently of decorative transforms. | code/content/lighting/client_lighting_screen.dm, mapnet/scenery.rs |

### One appearance model with two outputs

Keep draw as the content API. Export a view of the resolved appearance tree before irreversible pixel baking. Reuse RuntimeAppearance and existing interned layer references for the world. Give TGUI a compact, authorized projection of the same tree. Do not serialize live datums or duplicate slot rules in TypeScript.

| Component | Information |
|---|---|
| Visual identity | Asset generation, visual revision, stable part id within the subject, optional parent anchor and order. Share identical definitions by content, never by player identity. |
| Geometry | Local pixel bounds, pivot, attachment point, local affine transform, directional variant and pose. Preserve negative offsets and oversize art. |
| Paint | Resource id, state, animation frame timing, movement state, color or matrix, alpha, blend, masks, inheritance/reset flags, plane and effect references. |
| Composition | Ordered underlays, base and overlays. Resolve equipment hiding, direction-specific order, mutually exclusive forms and alternate species assets on the server. |
| Instance | Subject generation, grid and transform revision, display position, direction, animation epoch. Keep gameplay state, density, ownership, permissions and source click validation server-side. |
| View | Eye, visible subjects, light channels, camera transform and clipping. No client receives concealed actors for convenience. |

A subject need not have a humanoid body or inventory. A human can supply torso, limbs, tail, markings, underclothes and worn layers. A chassis can supply shell, module, decal and emissive layers. A pAI or simple mob can supply a single directional sprite plus optional attachments. A shape change replaces the root and its anchors atomically. Missing anchors suppress dependent layers. Preview a specific part by selecting that part and its required parents from the same resolved subject. Do not invent a torso for a non-human body.

Example: changing a linked secondary color updates the resolved paint for each linked part. The client recolors cached masks immediately. An independent marking retains its own paint. Turning around selects the authored rear variant and order, so a tail can cross the clothing layer. Equipping a suit changes the slot and any newly hidden layers in one publication. A change to a workstation light updates the emissive layer and light contribution, never the workstation's identity.

### Ownership of work

1. **Simulation thread** validates actions, derives state and disclosure, resolves species and equipment rules, and freezes immutable inputs. It must never wait for a thumbnail or read pixels back from the browser. Keep hit tests tied to the same grid transform revision as the displayed instance and revalidate against current server state.
2. **Workers** resolve expensive asset preparation, masks, unavoidable blends and fallback composites from copied inputs. Reuse existing bake queues, iconforge and connection workers. Deduplicate by complete visual inputs, bound memory by bytes, prioritize visible results and cancel superseded work. No reads of live DM objects off-thread. Install only a matching subject, asset and revision. Retain the previous valid picture while a cosmetic replacement loads. Remove revoked or hidden layers immediately.
3. **Dream Seeker** draws normal world icons, animation, affine placement, colors and plane effects. Send definitions before references. Use appearance deltas for paint and transforms rather than a new bitmap on movement. The existing native map protocol does not let TGUI install a custom world shader. A custom client would be a separate project.
4. **TGUI** receives reusable sprite references and approved variants. Cache decoded sheets by asset generation. Compose only visible thumbnails on a worker canvas when supported, with a bounded main-thread fallback. Use local background changes, rotation and palette previews. Show the last complete revision until a replacement is coherent. Avoid per-edit base64 PNGs when the recipe is supported. Use a server-composited subtree when the browser cannot match an effect.

### Grids and lighting

Use grid-local tile geometry and one frame transform for artwork, lights, occlusion masks and inverse pointer mapping. Transform all four viewport corners into grid space and expand by actual overhang and interpolation travel. Choose candidates by bounds intersection. Apply the existing authoritative sight rules separately. Preserve independent turf, object and observer eligibility. Never expose contents just because their parent tile intersects the viewport. Use one consistent transform sample across a grid, with integer rounding only at the final protocol boundary. Keep a single representation of an entity during grid transfer. A move between grids swaps placement atomically, carrying facing and velocity through the basis change.

Stationary terrain can reuse chunk definitions and dirty runs. Camera movement changes interest. Grid movement changes placement, not every tile's material. Keep world light source data independent of the observer. Apply visibility before wall spread, carry exterior sky only through visible neighbors, and keep opaque fills separate from decorative transforms. Validate silhouettes, light masks, pixel offsets and click targets against the same frame.

### Migration and gates

- [ ] Record baseline CPU time for draw, map publication, diff/encode, mannequin dress, bake and PNG fallback. Measure p50/p95/max, bytes per visible edit, allocations, stale work and time to first and final paint.
- [ ] Export resolved layers for one human, one robot, one simple mob and one pAI behind a comparison mode. Reuse existing content paths. Verify full directional appearance and hit targets before enabling a new output.
- [ ] Move background changes and color previews to local composition. Then use the same subject for markings, ear channels, bodies and clothing. Compare front/back, species offsets, hidden parts, linked colors, large tails, glow, matrices and unsupported filters against reference renders.
- [ ] Replace synchronous fallback composition with bounded worker inputs where representable. Compare cancellation under rapid edits and mode changes. Do not remove the existing fallback until equivalent outputs exist.
- [ ] Profile rotating-grid costs separately. Move only pure preparation that dominates measured time onto immutable worker snapshots. Test movement, turning, docking, two observers with different sight, crossed grid boundaries, hidden tiles and light transitions.
- [ ] Roll out by output with a reversible switch. Require zero stale-owner frames, zero unauthorized reveals, correct ordering and matching interaction targets. Compare frame latency and byte cost at the same simulation rate before promotion.

## Implementation pass

- [x] Unify preview inputs and asynchronous delivery across body types.
- [x] Compose reusable visual layers in the browser and reject stale results.
- [x] Verify map transforms, lighting, interaction and disclosure gates.
- [x] Separate lobby, audio and session policy from UI transport.
- [x] Consolidate native entry points and regenerate flight bindings.
- [x] Repair lifetime, state publication and typed store findings.
- [x] Run analyzer, production build, renderer and UI checks before deployment.

- [x] Restart Southern Cross with live UI and DM watchers and verify readiness.

### December 16 coverage

Human mannequins, robots and pAIs submit directional appearances through queue_subject_preview. The browser composes backgrounds, markings and recolors. Paint requests share pending work and bounded caches. Unsupported blend groups bake locally in the native worker. Unrepresentable inputs retain synchronous fallback. Simple mobs use the existing appearance tree for inspection.

Grid publication computes inverse camera bounds for rotated scenery, keeping sight and interaction decisions server-side. Tests exercise all headings and fractional camera offsets. The targeted run passed 59 RustyDream tests with the station image, 136 frontend tests and four flight contract tests. TypeScript, generated manifests, changed-file analyzer checks and production compilation passed with seven compiler warnings.

The migration gates above remain open for comparative measurements and interactive verification. These tests do not certify visual parity across every species, a live two-observer session or a latency improvement.

RustyDream on 127.0.0.1 port 1337 dispatched 34 lobby commands after initialization. Live UI published 419 assets. The host selected 84 matching native replacements. Starlight and hooks_carry_rest use DM pending replacement lock revalidation. Cold creation stalled for 121.8 seconds.

The December 16 airborne chemistry rebuild also passed the 20 focused
RustyDream tests. The four-direction async preview comparison against
getFlatIcon found zero pixels outside the three-level per-channel
tolerance. This was a headless comparison. Live UI published 419 assets
and the DM watcher attached to the restarted station.
