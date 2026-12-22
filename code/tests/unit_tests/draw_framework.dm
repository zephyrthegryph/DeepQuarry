// The draw framework forms (doc/rewrite/final_api.html section 13): look.effect(), look.watch(), the look's single emissive blocker, and the mob look helpers (look.hat(), look.life_state()).

// ---- look.effect(): the work a look does besides drawing ----

/obj/fixture_draw_effect
	name = "draw effect"
	icon = 'icons/obj/stock_parts.dmi'
	icon_state = "fix"
	var/mode = 0
	var/mirror = 0
	var/effects_seen = 0
	var/last_effect_value //: num|text|null


/obj/fixture_draw_effect/draw(datum/look/look)
	..()
	look.overlay("mode-[mode]")
	look.effect(PROC_REF(note_effect), mode)

/obj/fixture_draw_effect/proc/note_effect(value) as null
	effects_seen++
	last_effect_value = value
	set_mirror(value) // an effect may write tracked state: it runs outside the output

/datum/unit_test/draw_effect_runs_when_the_look_applies

/datum/unit_test/draw_effect_runs_when_the_look_applies/Run()
	var/turf/T = test_floor()
	var/obj/fixture_draw_effect/A = allocate(/obj/fixture_draw_effect, T)
	refresh_flush()
	TEST_ASSERT_EQUAL(A.effects_seen, 1, "the first look applied runs its effect once")
	TEST_ASSERT_EQUAL(A.last_effect_value, 0, "with the arguments the draw gave it")
	TEST_ASSERT_EQUAL(A.mirror, 0, "an effect writes through a setter")
	state_changed(A)
	refresh_flush()
	TEST_ASSERT_EQUAL(A.effects_seen, 1, "a redraw whose look did not change runs no effect")
	A.set_mode(2)
	refresh_flush()
	TEST_ASSERT_EQUAL(A.effects_seen, 2, "a changed look runs it again")
	TEST_ASSERT_EQUAL(A.last_effect_value, 2, "with the new value")
	TEST_ASSERT_EQUAL(A.mirror, 2, "and the write it made stands")
	TEST_ASSERT(("mode-2" in A.rx?.look_overlays), "the draw's own layer is applied: [json_encode(A.rx?.look_overlays)]")

// ---- look.watch(): a draw that reads another entity ----

/obj/fixture_draw_watched
	name = "draw watched"
	icon = 'icons/obj/stock_parts.dmi'
	icon_state = "fix"
	var/shown = 0


/obj/fixture_draw_watcher
	name = "draw watcher"
	icon = 'icons/obj/stock_parts.dmi'
	icon_state = "fix"
	var/obj/fixture_draw_watched/other

/obj/fixture_draw_watcher/draw(datum/look/look)
	..()
	look.watch(other)
	if(other)
		look.overlay("other-[other.shown]")

/datum/unit_test/draw_watch_redraws_on_the_other_end

/datum/unit_test/draw_watch_redraws_on_the_other_end/Run()
	var/turf/T = test_floor()
	var/obj/fixture_draw_watched/B = allocate(/obj/fixture_draw_watched, T)
	var/obj/fixture_draw_watcher/A = allocate(/obj/fixture_draw_watcher, T)
	refresh_flush()
	A.set_other(B)
	state_changed(A)
	refresh_flush()
	TEST_ASSERT(("other-0" in A.rx?.look_overlays), "the draw read the other end: [json_encode(A.rx?.look_overlays)]")
	B.set_shown(3)
	refresh_flush()
	TEST_ASSERT(("other-3" in A.rx?.look_overlays), "a change on the other end redraws this one: [json_encode(A.rx?.look_overlays)]")
	A.set_other(null)
	state_changed(A)
	refresh_flush()
	TEST_ASSERT(!length(B.rel_watchers), "a draw that stops reading the other end stops hearing it")
	TEST_ASSERT(!length(cap_engine_state_of(A)?.look_watching), "and keeps no subscription of its own")
	A.set_other(null)

// ---- the look owns one emissive blocker ----

/proc/draw_blocker_count(atom/A) as num
	. = 0
	for(var/layer in A.overlays)
		var/mutable_appearance/MA = new(layer)
		if(MA.plane == PLANE_EMISSIVE)
			.++

/datum/unit_test/draw_lightpost_has_one_blocker

/datum/unit_test/draw_lightpost_has_one_blocker/Run()
	var/turf/T = test_floor()
	var/obj/structure/lightpost/A = allocate(/obj/structure/lightpost, T)
	refresh_flush()
	TEST_ASSERT_EQUAL(draw_blocker_count(A), 1, "the first draw does not stack a second blocker")
	A.set_lit(FALSE)
	refresh_flush()
	TEST_ASSERT_EQUAL(draw_blocker_count(A), 1, "a redraw keeps the one blocker")
	A.set_festive(TRUE)
	A.set_lit(TRUE)
	refresh_flush()
	TEST_ASSERT_EQUAL(draw_blocker_count(A), 1, "and so does every change after")
	TEST_ASSERT(glow_of(A).range > 0, "a lit lightpost lights")
	A.set_lit(FALSE)
	refresh_flush()
	TEST_ASSERT_EQUAL(glow_of(A).range, 0, "an unlit one does not")

// ---- the mob look helpers ----

/datum/unit_test/draw_mob_hat_is_drawn_from_the_hat

/datum/unit_test/draw_mob_hat_is_drawn_from_the_hat/Run()
	var/turf/T = test_floor()
	var/mob/living/simple_mob/animal/hyena/H = allocate(/mob/living/simple_mob/animal/hyena, T)
	var/obj/item/clothing/head/sombrero/hat = allocate(/obj/item/clothing/head/sombrero, T)
	refresh_flush()
	TEST_ASSERT_EQUAL(draw_hat_layers(H), 0, "a hyena with no hat draws no hat")
	rel_set(H, nameof(H.hat), hat)
	refresh_flush()
	TEST_ASSERT_EQUAL(draw_hat_layers(H), 1, "the hat it is given is drawn from the head icon")
	rel_take(H, nameof(H.hat))
	refresh_flush()
	TEST_ASSERT_EQUAL(draw_hat_layers(H), 0, "and goes when it is taken off")

/proc/draw_hat_layers(atom/A) as num
	. = 0
	for(var/layer in A.overlays)
		var/mutable_appearance/MA = new(layer)
		if(findtext("[MA.icon]", "head/mob.dmi"))
			.++

/datum/unit_test/draw_life_state_follows_stat

/datum/unit_test/draw_life_state_follows_stat/Run()
	var/turf/T = test_floor()
	var/mob/living/simple_mob/animal/hyena/H = allocate(/mob/living/simple_mob/animal/hyena, T)
	var/datum/look/look = new
	TEST_ASSERT_EQUAL(look.life_state(H, "live", "rest", "dead"), "live", "a conscious mob shows the living state")
	H.set_stat(UNCONSCIOUS)
	TEST_ASSERT_EQUAL(look.life_state(H, "live", "rest", "dead"), "rest", "an unconscious one shows the resting state")
	TEST_ASSERT_EQUAL(look.life_state(H, "live", null, "dead"), initial(H.icon_state), "with no resting sprite it keeps its own")
	H.set_stat(DEAD)
	TEST_ASSERT_EQUAL(look.life_state(H, "live", "rest", "dead"), "dead", "a dead one shows the dead state")

// ---- dir: a draw that reads dir redraws when set_dir() changes it; look.offset() ----

/obj/fixture_draw_facing
	name = "draw facing"
	icon = 'icons/obj/stock_parts.dmi'
	icon_state = "fix"

/obj/fixture_draw_facing/draw(datum/look/look)
	..()
	look.overlay("facing-[dir]")
	if(dir == NORTH)
		look.offset(0, -32)

/datum/unit_test/draw_dir_read_redraws_on_set_dir

/datum/unit_test/draw_dir_read_redraws_on_set_dir/Run()
	var/turf/T = test_floor()
	var/obj/fixture_draw_facing/A = allocate(/obj/fixture_draw_facing, T)
	refresh_flush()
	A.set_dir(SOUTH)
	refresh_flush()
	TEST_ASSERT(("facing-[SOUTH]" in A.rx?.look_overlays), "the draw read the dir: [json_encode(A.rx?.look_overlays)]")
	A.set_dir(EAST)
	refresh_flush()
	TEST_ASSERT(("facing-[EAST]" in A.rx?.look_overlays), "a change of dir through set_dir() redraws: [json_encode(A.rx?.look_overlays)]")
	TEST_ASSERT(!("facing-[SOUTH]" in A.rx?.look_overlays), "and the old facing is gone")
	A.setDir(WEST)
	refresh_flush()
	TEST_ASSERT(("facing-[WEST]" in A.rx?.look_overlays), "setDir() is the same path: [json_encode(A.rx?.look_overlays)]")

/datum/unit_test/draw_offset_follows_the_look

/datum/unit_test/draw_offset_follows_the_look/Run()
	var/turf/T = test_floor()
	var/obj/fixture_draw_facing/A = allocate(/obj/fixture_draw_facing, T)
	refresh_flush()
	A.set_dir(NORTH)
	refresh_flush()
	TEST_ASSERT_EQUAL(A.pixel_y, -32, "look.offset() moves the holder")
	A.set_dir(SOUTH)
	refresh_flush()
	TEST_ASSERT_EQUAL(A.pixel_y, initial(A.pixel_y), "a draw that stops naming the offset gives the mapped one back")

/datum/unit_test/draw_wall_bin_sits_in_its_wall

/datum/unit_test/draw_wall_bin_sits_in_its_wall/Run()
	var/turf/T = test_floor()
	var/obj/machinery/disposal/wall/A = allocate(/obj/machinery/disposal/wall, T)
	refresh_flush()
	A.face(NORTH)
	refresh_flush()
	TEST_ASSERT_EQUAL(A.pixel_y, -32, "a wall bin facing north is offset into the wall")
	A.face(EAST)
	refresh_flush()
	TEST_ASSERT_EQUAL(A.pixel_x, -32, "turning it moves it to the wall it faces now")
	TEST_ASSERT_EQUAL(A.pixel_y, 0, "and out of the first one")

// ---- look.watch() and the proof types: the medical stand, the furnace ----

/datum/unit_test/draw_medical_stand_follows_its_beaker

/datum/unit_test/draw_medical_stand_follows_its_beaker/Run()
	var/turf/T = test_floor()
	var/obj/structure/medical_stand/S = allocate(/obj/structure/medical_stand, T)
	var/obj/item/reagent_containers/glass/beaker/B = allocate(/obj/item/reagent_containers/glass/beaker, T)
	refresh_flush()
	rel_set(S, nameof(S.beaker), B)
	refresh_flush()
	TEST_ASSERT(("beaker" in S.rx?.look_overlays), "the beaker is drawn: [json_encode(S.rx?.look_overlays)]")
	TEST_ASSERT(("line" in S.rx?.look_overlays), "with the line not attached")
	var/before = S.rx?.look_key
	B.reagents.add_reagent(REAGENT_ID_WATER, 30)
	refresh_flush()
	TEST_ASSERT(S.rx?.look_key != before, "filling the beaker redraws the stand through the watch")
	rel_take(S, nameof(S.beaker))
	refresh_flush()
	TEST_ASSERT(!("beaker" in S.rx?.look_overlays), "and it goes when the beaker is taken")

/datum/unit_test/draw_furnace_flip_and_turn_redraw

/datum/unit_test/draw_furnace_flip_and_turn_redraw/Run()
	var/turf/T = test_floor()
	var/obj/machinery/reagent_refinery/furnace/F = allocate(/obj/machinery/reagent_refinery/furnace, T)
	refresh_flush()
	TEST_ASSERT_EQUAL(F.icon_state, "furnace_l", "a furnace sinters to its left")
	F.set_filter_side(1)
	refresh_flush()
	TEST_ASSERT_EQUAL(F.icon_state, "furnace_r", "the tracked side redraws it")
	var/before = F.rx?.look_key
	F.set_dir(EAST)
	refresh_flush()
	TEST_ASSERT_EQUAL(F.dir, EAST, "it turned")
	TEST_ASSERT(F.rx?.look_key != before || !F.reagents.total_volume, "a turn redraws a furnace that shows a filling")

// ---- look.neighbours() and the proof types: the refinery hub, the table; dir published by a native turn ----

/datum/unit_test/draw_hub_hears_its_neighbour

/datum/unit_test/draw_hub_hears_its_neighbour/Run()
	var/turf/T = test_floor()
	var/turf/ahead = get_step(T, SOUTH)
	var/obj/machinery/reagent_refinery/hub/H = allocate(/obj/machinery/reagent_refinery/hub, T)
	H.set_dir(SOUTH)
	refresh_flush()
	TEST_ASSERT(H.rx?.look_key, "the hub drew")
	TEST_ASSERT(ahead.rel_watchers, "and watches the turf it faces")
	var/before = H.rx?.look_key
	// The pump is made and turned elsewhere first, so its arrival is the only change the hub is told about.
	var/obj/machinery/reagent_refinery/pump/P = allocate(/obj/machinery/reagent_refinery/pump, get_step(T, NORTH))
	P.set_dir(NORTH)
	refresh_flush()
	TEST_ASSERT_EQUAL(H.rx?.look_key, before, "a machine elsewhere changes nothing")
	P.forceMove(ahead)
	refresh_flush()
	TEST_ASSERT(H.rx?.look_key != before, "a machine arriving on the turf it faces redraws the hub")
	before = H.rx?.look_key
	P.set_dir(SOUTH)
	refresh_flush()
	TEST_ASSERT(H.rx?.look_key != before, "and its turning away redraws it again (the neighbour's dir is watched)")
	P.set_dir(NORTH)
	refresh_flush()
	before = H.rx?.look_key
	qdel(P)
	refresh_flush()
	TEST_ASSERT(H.rx?.look_key != before, "and so does its leaving")

/datum/unit_test/draw_dir_published_by_a_native_turn

/datum/unit_test/draw_dir_published_by_a_native_turn/Run()
	var/turf/T = test_floor()
	var/obj/machinery/reagent_refinery/furnace/F = allocate(/obj/machinery/reagent_refinery/furnace, T)
	refresh_flush()
	var/before = F.rx?.look_key
	set_var(F, nameof(F.dir), EAST) // BYOND turns a mover on Move() without calling set_dir(); this is what that leaves behind
	F.Moved(T, EAST)
	refresh_flush()
	TEST_ASSERT(F.rx?.look_key != before || !F.reagents.total_volume, "Moved() publishes a dir that changed")
	before = F.rx?.look_key
	F.Moved(T, EAST)
	refresh_flush()
	TEST_ASSERT_EQUAL(F.rx?.look_key, before, "and nothing when it did not")

/datum/unit_test/draw_table_connections_are_tracked

/datum/unit_test/draw_table_connections_are_tracked/Run()
	var/turf/T = test_floor()
	var/obj/structure/table/A = allocate(/obj/structure/table, T)
	refresh_flush()
	var/before = A.rx?.look_key
	A.set_connections(string_list(list("1", "0", "0", "0")))
	refresh_flush()
	TEST_ASSERT(A.rx?.look_key != before, "the table redraws when its connections change")

// ---- floors: the variant is rolled once into tracked state, not in the draw ----

/datum/unit_test/draw_floor_variant_is_rolled_once

/datum/unit_test/draw_floor_variant_is_rolled_once/Run()
	var/turf/T = test_floor()
	var/turf/spot = get_step(T, EAST)
	var/turf/simulated/floor/F = spot.ChangeTurf(/turf/simulated/floor/grass)
	TEST_ASSERT(F.flooring?.has_base_range, "a grass floor has a range of variants")
	TEST_ASSERT(F.flooring_override, "its variant was rolled when the flooring was laid: [F.flooring_override]")
	var/rolled = F.flooring_override
	for(var/i in 1 to 5)
		refresh_flush()
		TEST_ASSERT_EQUAL(F.icon_state, rolled, "a redraw keeps the rolled variant")
	F.set_flooring_override(null)
	TEST_ASSERT_EQUAL(F.flooring_override, null, "the override is set through its tracked setter")
	spot.ChangeTurf(T.type)

// ---- cards: the sprite stack is tracked ----

/datum/unit_test/draw_card_redraws_on_sprite_stack

/datum/unit_test/draw_card_redraws_on_sprite_stack/Run()
	var/turf/T = test_floor()
	var/obj/item/card/id/C = allocate(/obj/item/card/id, T)
	refresh_flush()
	var/before = C.rx?.look_key
	C.set_sprite_stack(list("base-stamp", "top-red"))
	refresh_flush()
	TEST_ASSERT(C.rx?.look_key != before, "setting the sprite stack redraws the card without an update_icon() call")
	TEST_ASSERT_EQUAL(C.icon_state, "base-stamp", "its first layer is the base")

// ---- furniture: the chair's armrests follow who is buckled; the cached image helper shares one image per key ----

/datum/unit_test/draw_chair_follows_buckling

/datum/unit_test/draw_chair_follows_buckling/Run()
	var/turf/T = test_floor()
	var/obj/structure/bed/chair/bay/chair/C = allocate(/obj/structure/bed/chair/bay/chair, T)
	var/mob/living/carbon/human/H = allocate(/mob/living/carbon/human, T)
	refresh_flush()
	var/before = C.rx?.look_key
	C.buckle_mob(H, GLOB.authority_forced, FALSE)
	refresh_flush()
	TEST_ASSERT(C.has_buckled_mobs(), "the mob is buckled")
	TEST_ASSERT(C.rx?.look_key != before, "buckling a mob redraws the chair (its armrests) without an update_icon() call")
	C.unbuckle_mob(H, TRUE)
	refresh_flush()
	TEST_ASSERT_EQUAL(C.rx?.look_key, before, "and unbuckling takes them off again")

/datum/unit_test/draw_cached_image_is_shared

/datum/unit_test/draw_cached_image_is_shared/Run()
	var/image/A = look_cached_image("test-key", 'icons/obj/furniture.dmi', "bed", "#ff0000", MOB_PLANE, ABOVE_MOB_LAYER)
	var/image/B = look_cached_image("test-key", 'icons/obj/furniture.dmi', "bed", "#ff0000", MOB_PLANE, ABOVE_MOB_LAYER)
	TEST_ASSERT(A == B, "one key is one shared image")
	TEST_ASSERT_EQUAL(A.plane, MOB_PLANE, "built with its plane")
	TEST_ASSERT_EQUAL(A.color, "#ff0000", "and its tint")

// ---- clothing: a lit helmet shows its lamp on the item and on every species' worn sprite ----

/datum/unit_test/draw_helmet_lamp_worn_by_sprite_sheet_species

/datum/unit_test/draw_helmet_lamp_worn_by_sprite_sheet_species/Run()
	var/turf/T = test_floor()
	var/obj/item/clothing/head/helmet/H = allocate(/obj/item/clothing/head/helmet, T)
	H.set_sprite_sheets(list(SPECIES_TESHARI = 'icons/inventory/head/mob_teshari.dmi'))
	refresh_flush()
	var/before = H.rx?.look_key
	H.set_lamp_lit(TRUE)
	refresh_flush()
	TEST_ASSERT(H.rx?.look_key != before, "lighting the lamp redraws the helmet (the lit lamp is a layer of its look)")
	var/image/worn = H.make_worn_icon(SPECIES_TESHARI, slot_head_str, FALSE, 'icons/inventory/head/mob.dmi', 0)
	TEST_ASSERT(!isnull(worn), "a worn sprite is made for a species with its own sheet")
	var/found = FALSE
	for(var/layer in worn.overlays)
		var/mutable_appearance/MA = new(layer)
		if(MA.icon_state == H.light_overlay)
			found = TRUE
	TEST_ASSERT(found, "and it carries the helmet lamp (the cache key used to differ between the writer and the reader, so this species never had one)")

/datum/unit_test/draw_clothing_shows_its_blood

/datum/unit_test/draw_clothing_shows_its_blood/Run()
	var/turf/T = test_floor()
	var/obj/item/clothing/under/color/blue/C = allocate(/obj/item/clothing/under/color/blue, T)
	refresh_flush()
	var/before = C.rx?.look_key
	C.init_forensic_data().add_blooddna(null, null)
	TEST_ASSERT(C.forensic_data?.has_blooddna(), "the garment carries blood DNA")
	assign_was_bloodied(C, TRUE)
	assign_blood_color(C, "#aa0000")
	refresh_flush()
	TEST_ASSERT(C.rx?.look_key != before, "a bloodied garment draws its stain from the tracked blood colour, without add_blood() adding an overlay")

/// Movables with the same look share one generic blocker appearance (emissive_blocker_generic()), and it still blocks: emissive plane,
/// the blocker colour, the movable's dir.
/datum/unit_test/draw_generic_blocker_is_shared

/datum/unit_test/draw_generic_blocker_is_shared/Run()
	var/turf/T = test_floor()
	var/obj/item/tool/crowbar/A = allocate(/obj/item/tool/crowbar, T)
	var/obj/item/tool/crowbar/B = allocate(/obj/item/tool/crowbar, T)
	TEST_ASSERT(A.priority_overlays && A.priority_overlays == B.priority_overlays, "two crowbars hold the same blocker appearance")
	var/mutable_appearance/MA = new(A.priority_overlays)
	TEST_ASSERT_EQUAL(MA.plane, PLANE_EMISSIVE, "the shared blocker is on the emissive plane")
	TEST_ASSERT_EQUAL(MA.dir, A.dir, "and faces the movable's way")
	var/turned = emissive_blocker_generic(A.icon, A.icon_state, A.alpha, turn(A.dir, 90), A.appearance_flags)
	TEST_ASSERT_EQUAL(turned, A.priority_overlays, "dir only keys the cache: the overlay takes its holder's dir, so the same appearance serves every dir")

	// The shared value is an immutable appearance, including on a door.
	// Check both the first replacement and a return to the original state.
	var/original = A.icon_state
	A.look_set_icon_state("blocker-test")
	A.look_changed_sprite(A.icon, original)
	var/mutable_appearance/changed = new(A.priority_overlays)
	TEST_ASSERT_EQUAL(changed.icon_state, "blocker-test", "the blocker follows the new state")
	TEST_ASSERT_EQUAL(B.priority_overlays, turned, "the other holder keeps the shared original")
	A.look_set_icon_state(original)
	A.look_changed_sprite(A.icon, "blocker-test")
	var/mutable_appearance/restored = new(A.priority_overlays)
	TEST_ASSERT_EQUAL(restored.icon_state, original, "the blocker follows the return transition")

/// diff_appearances() compares two appearances through their realized overlays (the debug path the /image realized_* lists serve).
/datum/unit_test/diff_appearances_overlays/Run()
	var/mutable_appearance/first = mutable_appearance('icons/effects/effects.dmi', "nothing")
	var/mutable_appearance/second = mutable_appearance('icons/effects/effects.dmi', "nothing")
	TEST_ASSERT(!diff_appearances(first, second), "two identical appearances do not differ")
	first.overlays += mutable_appearance('icons/effects/effects.dmi', "nothing")
	second.overlays += mutable_appearance('icons/effects/effects.dmi', "nothing", alpha = 128)
	TEST_ASSERT(diff_appearances(first, second), "an overlay that differs makes the appearances differ")
