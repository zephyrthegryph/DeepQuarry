# Animation delivery audit

## Which path a sprite takes

- [x] Ordinary world objects. The host records the initial and final appearance for each DM `animate()` step. DM reads the destination immediately. The map feed resolves the current client slot, generation and appearance IDs and sends a 0x00f0 timeline. A repeated publication with the same revision and appearance keeps the client's clock running.
- [x] Serial and parallel steps. The host retains durations, delays, loops and easing. A changed base appearance rebuilds the endpoints on the current appearance with the elapsed offset. An explicit stop emits a completion record. Examples include the matrix helper in `code/library/helpers/matrices.dm` and the bounce in `code/domains/world_model/obj/objs.dm`.
- [x] Locker swing. The original CHOMP hinge uses transforms, front/back states and a layer change. `code/content/structures/crates_lockers/__closets.dm` queues that sequence and schedules one cleanup. The door is a vis_contents child folded into its owner, so RustyDream samples its poses while the client has no independent slot for it.
- [x] Airlock playback. Registered objects use a 0x00c7 binding and 0x006c one-shot. Dream Seeker reads the named DMI state locally. Keep the base icon state stable through the moving frames, then publish the latest persistent state inside the final hold. For doorint the hold spans 900–1200 ms and release is at 1100 ms. A redraw arriving after the entire clip cannot be predicted. The probe originally delayed two control redraws until 1300 ms. The corrected comparison changes them at 1000 ms and the early door at 300 ms.
- [x] Generated sheets. Keep the timed atlas fallback for unregistered resources. Its last frame and missing-state bridge have different lifetimes from a native one-shot.
- [x] Other animation mechanisms reviewed. Grid projection retains its own flight interpolation so two streams do not compete over a transform. Gameplay deadlines such as door collision changes stay authoritative. Filter parameter animation in `code/library/helpers/filters.dm` and cloak effects in `code/domains/world_model/atom/atoms_movable.dm` have no independent atom slot. The atom timeline does not implement filter parameter tweening.

## Regression checks

Run the RustyDream bworld flick tests with the built station image in BWORLD_GAME_DMB and include ignored asset tests. The registered-sheet test checks opening, closing, restart, delayed base changes and release on three sheets. Run the server mapfeed tests for packet and slot behavior and the DM locker_door_anim test for attachment and final state. The Dream Seeker comparison uses three airlocks, translation, alpha, scale and two locker panels (composed and independent).
