// base_vars wave 2: item handling (the item_handling() trait) and the object, item, machine, atom, movable and mob scratch state that became
// lazy state fields. Behaviour must be as it was: a slot reads as the default the var had, a write of null clears it back to that default, and the
// per-type numbers of an item are what the type declared.

#if defined(UNIT_TESTS) || defined(SPACEMAN_DMM)

/// The per-type values of the item_handling() trait, the run-time copy of one instance, and the range the jitter roll reads.
/datum/unit_test/item_handling_trait

/datum/unit_test/item_handling_trait/Run()
	var/turf/T = containment_floor()
	var/datum/type_trait/item_handling/base = handling_of_type(/obj/item)
	TEST_ASSERT_EQUAL(base.center_x, 16, "an item balances at 16, 16 unless its type says otherwise")
	TEST_ASSERT_EQUAL(base.center_y, 16, "on both axes")
	TEST_ASSERT_EQUAL(base.randpixel, 6, "and scatters over 6 pixels")
	TEST_ASSERT_EQUAL(base.preserve, 0, "it is not preserved in cryo")
	TEST_ASSERT_EQUAL(base.no_attack_log, 0, "it writes attack logs")
	TEST_ASSERT_EQUAL(base.no_random_knockdown, FALSE, "and may knock people down at random")

	var/datum/type_trait/item_handling/casing = handling_of_type(/obj/item/ammo_casing)
	TEST_ASSERT_EQUAL(casing.randpixel, 10, "a casing scatters over 10 pixels")
	TEST_ASSERT_EQUAL(casing.preserve, 1, "and is preserved in cryo")
	var/datum/type_trait/item_handling/stack = handling_of_type(/obj/item/stack)
	TEST_ASSERT_EQUAL(stack.randpixel, 7, "a stack scatters over 7 pixels")
	TEST_ASSERT_EQUAL(stack.center_x, 0, "and has no balance point")
	TEST_ASSERT_EQUAL(stack.center_y, 0, "on either axis")
	var/datum/type_trait/item_handling/fragment = handling_of_type(/obj/item/projectile/bullet/pellet/fragment)
	TEST_ASSERT_EQUAL(fragment.no_attack_log, 1, "a fragment writes no attack log")
	TEST_ASSERT_EQUAL(fragment.randpixel, 6, "and keeps every other value of its parent")

	var/obj/item/ammo_casing/shell = allocate(/obj/item/ammo_casing, T)
	TEST_ASSERT_EQUAL(handling_of(shell).preserve, 1, "an instance reads its type's value")
	TEST_ASSERT_EQUAL(shell.randpixel_range(), 10, "the range of its jitter is the trait's")
	var/obj/item/ammo_casing/other = allocate(/obj/item/ammo_casing, T)
	shell.set_randpixel(3)
	TEST_ASSERT_EQUAL(shell.randpixel_range(), 3, "a run-time write changes that instance")
	TEST_ASSERT_EQUAL(other.randpixel_range(), 10, "and no other")
	TEST_ASSERT_EQUAL(handling_of_type(/obj/item/ammo_casing).randpixel, 10, "nor the type's declaration")
	TEST_ASSERT_EQUAL(handling_of(shell).preserve, 1, "the copy keeps the values it did not change")

	shell.set_center_of_mass_x(5)
	shell.set_center_of_mass_y(7)
	TEST_ASSERT_EQUAL(handling_of(shell).center_x, 5, "the balance point is writable at run time")
	TEST_ASSERT_EQUAL(handling_of(shell).center_y, 7, "on both axes")

/// A jitter roll declared with PIXEL_JITTER(PROC_REF(randpixel_range)) scatters within the item's own range.
/datum/unit_test/item_handling_jitter

/datum/unit_test/item_handling_jitter/Run()
	var/turf/T = containment_floor()
	var/obj/item/ammo_casing/shell = allocate(/obj/item/ammo_casing, T)
	TEST_ASSERT(abs(shell.pixel_x) <= 10 && abs(shell.pixel_y) <= 10, "a casing is scattered within its 10 pixels, got [shell.pixel_x], [shell.pixel_y]")
	var/obj/item/stack/material/steel/sheet = allocate(/obj/item/stack/material/steel, T)
	TEST_ASSERT(abs(sheet.pixel_x) <= 7 && abs(sheet.pixel_y) <= 7, "a stack is scattered within its 7 pixels, got [sheet.pixel_x], [sheet.pixel_y]")

/// A lazy state field reads as the default its var had, a value is kept, and a null write clears it back to the default.
/datum/unit_test/base_vars_wave2_defaults

/datum/unit_test/base_vars_wave2_defaults/Run()
	var/turf/T = containment_floor()
	var/obj/item/pen/P = allocate(/obj/item/pen, T)
	TEST_ASSERT_EQUAL(STATE_PEEK(P, item_misc, trash_eatable), TRUE, "an item can be eaten as trash until it is marked otherwise")
	STATE_SET(P, item_misc, trash_eatable, FALSE)
	TEST_ASSERT_EQUAL(STATE_PEEK(P, item_misc, trash_eatable), FALSE, "a write of FALSE is kept")
	STATE_SET(P, item_misc, trash_eatable, TRUE)
	TEST_ASSERT_EQUAL(STATE_PEEK(P, item_misc, trash_eatable), TRUE, "a write of null reads back the default")
	TEST_ASSERT_EQUAL(STATE_PEEK(P, item_misc, d_mult_old), 1, "the digest multiplier starts at 1")
	TEST_ASSERT_EQUAL(STATE_PEEK(P, item_material, mat_toxicity), 0, "a material emission starts at 0")
	TEST_ASSERT(isnull(STATE_PEEK(P, item_clean, cleanname)), "a clean name starts unset")
	STATE_SET(P, item_clean, cleanname, "pen")
	STATE_SET(P, item_clean, cleandesc, "a pen")
	TEST_ASSERT_EQUAL(STATE_PEEK(P, item_clean, cleanname), "pen", "and keeps what it is given")
	TEST_ASSERT_EQUAL(STATE_PEEK(P, item_clean, cleandesc), "a pen", "likewise the clean description")
	STATE_SET(P, item_clean, cleanname, null)
	STATE_SET(P, item_clean, cleandesc, null)
	TEST_ASSERT_NULL(item_clean_peek(P), "and the state goes with the last field")

	TEST_ASSERT_EQUAL(STATE_PEEK(P, economy, economic_export_value), 0, "an object has no export value until one is set")
	TEST_ASSERT_EQUAL(STATE_PEEK(P, economy, economic_producer_account), 0, "no producer account")
	TEST_ASSERT_EQUAL(STATE_PEEK(P, economy, economic_sale_invoice_id), 0, "and no sale invoice")
	TEST_ASSERT(isnull(STATE_PEEK(P, economy, economic_department)), "and no department")
	STATE_SET(P, economy, economic_export_value, 12)
	TEST_ASSERT_EQUAL(STATE_PEEK(P, economy, economic_export_value), 12, "an export value is kept")

	TEST_ASSERT_EQUAL(STATE_PEEK(P, obj_misc, micro_accepted_scale), 0.5, "a structure lets micros through at half size")
	TEST_ASSERT_EQUAL(STATE_PEEK(P, obj_misc, debris_amount), 1, "an object leaves one debris")
	TEST_ASSERT_EQUAL(STATE_PEEK(P, obj_misc, being_shocked), FALSE, "an object is not being shocked")

/// The atom transform keeps its parts in slots and applies them as before.
/datum/unit_test/base_vars_wave2_transform

/datum/unit_test/base_vars_wave2_transform/Run()
	var/turf/T = containment_floor()
	var/obj/item/pen/P = allocate(/obj/item/pen, T)
	TEST_ASSERT(isnull(STATE_PEEK(P, tf_xform, tf_scale_x)), "an atom starts without a base transform scale")
	P.SetTransform(scale = 2, rotation = 90)
	TEST_ASSERT_EQUAL(STATE_PEEK(P, tf_xform, tf_scale_x), 2, "a scale sets the width")
	TEST_ASSERT_EQUAL(STATE_PEEK(P, tf_xform, tf_scale_y), 2, "and the height")
	TEST_ASSERT_EQUAL(STATE_PEEK(P, tf_xform, tf_rotation), 90, "and the rotation is kept")
	P.SetTransform(offset_x = 4)
	TEST_ASSERT_EQUAL(STATE_PEEK(P, tf_xform, tf_scale_x), 2, "a later call keeps the scale it did not change")
	TEST_ASSERT_EQUAL(STATE_PEEK(P, tf_xform, tf_offset_x), 4, "and takes the new offset")
	P.ClearTransform()
	TEST_ASSERT(isnull(STATE_PEEK(P, tf_xform, tf_scale_x)) && isnull(STATE_PEEK(P, tf_xform, tf_rotation)) && isnull(STATE_PEEK(P, tf_xform, tf_offset_x)), "clearing resets every part")
	TEST_ASSERT_NULL(tf_xform_peek(P), "and leaves no state behind")

/// Burning keeps its fuel and why it ended in slots, and the fire goes out when the fuel runs out.
/datum/unit_test/base_vars_wave2_burning

/datum/unit_test/base_vars_wave2_burning/Run()
	var/turf/T = containment_floor()
	// The finder returns the first litter-free floor, which earlier tests move around the map (a nitrogen-only room or a vented floor is
	// one): a fire needs the oxygen of an ordinary room to end by running out of fuel. containment_floor() snapshotted the air, so it
	// is put back after the test.
	atmos_test_fill_standard_air(T)
	var/obj/item/paper/sheet = allocate(/obj/item/paper, T)
	TEST_ASSERT_EQUAL(STATE_PEEK(sheet, fire_fx, burn_fuel), 0, "an object holds no fuel before it burns")
	TEST_ASSERT(sheet.start_burning(), "paper catches fire")
	TEST_ASSERT(STATE_PEEK(sheet, fire_fx, burn_fuel) > 0, "and holds the fuel its integrity gives")
	TEST_ASSERT(!isnull(STATE_PEEK(sheet, fire_fx, burn_overlay)), "and shows the fire overlay")
	STATE_SET(sheet, fire_fx, burn_fuel, 1)
	sheet.burning_step(10)
	TEST_ASSERT(!sheet.is_burning(), "it goes out when the fuel runs out")
	TEST_ASSERT_EQUAL(STATE_PEEK(sheet, fire_fx, burn_ended_by), BURN_ENDED_FUEL, "and says why")
	TEST_ASSERT(isnull(STATE_PEEK(sheet, fire_fx, burn_overlay)), "and the overlay goes with it")

/// Mob scratch state: defaults, the AFK pair, the touch reaction bit flags and the suicide counter.
/datum/unit_test/base_vars_wave2_mob

/datum/unit_test/base_vars_wave2_mob/Run()
	var/mob/living/carbon/human/H = allocate(/mob/living/carbon/human, containment_floor())
	TEST_ASSERT_EQUAL(STATE_GET(H, omen, omen_luck), 1, "an unlucky soul starts at one luck")
	TEST_ASSERT_EQUAL(STATE_GET(H, omen, omen_vorish), TRUE, "and vore omens")
	TEST_ASSERT_EQUAL(STATE_GET(H, living_misc, pickup_active), TRUE, "a mob picks up micros by default")
	TEST_ASSERT_EQUAL(STATE_GET(H, vore_fx, liquidbelly_visuals), TRUE, "and shows liquidbelly overlays")
	TEST_ASSERT_EQUAL(STATE_GET(H, trait_injection, trait_injection_amount), 5, "a trait injection is 5 units")
	TEST_ASSERT_EQUAL(STATE_GET(H, regen, active_regen_delay), 300, "and regeneration waits 300")
	TEST_ASSERT_EQUAL(STATE_GET(H, omen, omen_incidents), INFINITY, "an omen has no incident limit")
	STATE_SET(H, living_misc, pickup_active, FALSE)
	TEST_ASSERT_EQUAL(STATE_GET(H, living_misc, pickup_active), FALSE, "turning pickup off is kept")
	STATE_SET(H, living_misc, pickup_active, TRUE)
	TEST_ASSERT_EQUAL(STATE_GET(H, living_misc, pickup_active), TRUE, "and clearing it restores the default")

	TEST_ASSERT(isnull(STATE_GET(H, living_misc, touch_reaction_flags)), "no touch reaction flags are set")
	STATE_SET(H, living_misc, touch_reaction_flags, STATE_GET(H, living_misc, touch_reaction_flags) | SPECIES_TRAIT_THORNS)
	TEST_ASSERT(STATE_GET(H, living_misc, touch_reaction_flags) & SPECIES_TRAIT_THORNS, "a flag is set")
	STATE_SET(H, living_misc, touch_reaction_flags, STATE_GET(H, living_misc, touch_reaction_flags) & (~SPECIES_TRAIT_THORNS))
	TEST_ASSERT(!(STATE_GET(H, living_misc, touch_reaction_flags) & SPECIES_TRAIT_THORNS), "and cleared")

	TEST_ASSERT_EQUAL(STATE_GET(H, connection, away_from_keyboard), FALSE, "a mob is at its keyboard")
	H.toggle_afk()
	TEST_ASSERT_EQUAL(STATE_GET(H, connection, away_from_keyboard), TRUE, "the AFK verb marks it away")
	TEST_ASSERT_EQUAL(STATE_GET(H, connection, manual_afk), TRUE, "by hand")
	H.toggle_afk()
	TEST_ASSERT_EQUAL(STATE_GET(H, connection, away_from_keyboard), FALSE, "and brings it back")
	TEST_ASSERT_EQUAL(STATE_GET(H, connection, manual_afk), FALSE, "clearing both")

	TEST_ASSERT_EQUAL(STATE_GET(H, mob_misc, suiciding), 0, "a mob is not suiciding")
	STATE_SET(H, mob_misc, suiciding, 1)
	TEST_ASSERT(STATE_GET(H, mob_misc, suiciding), "until it does")

/// A machine has its power setup done after init (read from its init flag) and keeps its diagnostic wake counter in a slot.
/datum/unit_test/base_vars_wave2_machine

/datum/unit_test/base_vars_wave2_machine/Run()
	var/turf/T = containment_floor()
	var/obj/machinery/light_switch/M = allocate(/obj/machinery/light_switch, T)
	TEST_ASSERT(M.power_started(), "a machine has its power setup done after init")
	TEST_ASSERT_EQUAL(STATE_PEEK(M, machinery_misc, gas_dependency_wake_count), 0, "and has woken for no gas change")

/// The object, machine, mob and atom traits (obj_rules, machine_usage, mob_nature, atom_shielding) hold what their vars held.
/datum/unit_test/base_vars_wave2_type_traits

/datum/unit_test/base_vars_wave2_type_traits/Run()
	var/datum/type_trait/obj_rules/rules = rules_of_type(/obj)
	TEST_ASSERT_EQUAL(rules.tk_reach, TRUE, "telekinesis reaches an object by default")
	TEST_ASSERT_EQUAL(rules.redgate_allowed, TRUE, "an object may go through the redgate")
	TEST_ASSERT_EQUAL(rules.micro_target, FALSE, "and is not a micro target")
	TEST_ASSERT_EQUAL(rules.surgery_cleanliness, 0, "no surgery surface is clean")
	TEST_ASSERT(isnull(rules.sellable_type), "and nothing is sellable")

	var/datum/type_trait/machine_usage/usage = usage_of_type(/obj/machinery)
	TEST_ASSERT_EQUAL(usage.click_volume, 40, "a machine clicks at 40")
	TEST_ASSERT_EQUAL(usage.interact_offline, 0, "it needs power to be used")
	TEST_ASSERT_EQUAL(usage.wrench_time, 0, "wrenching it is immediate")
	TEST_ASSERT_EQUAL(usage.weld_time, 2 SECONDS, "and welding takes two seconds")
	var/turf/T = containment_floor()
	var/obj/machinery/light_switch/M = allocate(/obj/machinery/light_switch, T)
	TEST_ASSERT_EQUAL(usage_of(M).click_volume, 40, "an instance reads its type's value")
	M.set_clickvol(10)
	TEST_ASSERT_EQUAL(usage_of(M).click_volume, 10, "and its own once written")
	TEST_ASSERT_EQUAL(usage_of_type(/obj/machinery).click_volume, 40, "without touching the type")

	var/datum/type_trait/mob_nature/mob_default = nature_of_type(/mob/living)
	TEST_ASSERT_EQUAL(mob_default.can_pain_emote, TRUE, "a mob cries out in pain")
	TEST_ASSERT_EQUAL(mob_default.name_the_meat, TRUE, "names its meat")
	TEST_ASSERT_EQUAL(mob_default.drops_organs, TRUE, "drops organs when butchered")
	TEST_ASSERT_EQUAL(mob_default.gib_on_butchery, FALSE, "and is not gibbed by it")
	TEST_ASSERT_EQUAL(mob_default.no_vore, FALSE, "it can vore")
	TEST_ASSERT_EQUAL(mob_default.belly_size, 1, "with a full size belly")
	var/datum/type_trait/mob_nature/bot = nature_of_type(/mob/living/bot)
	TEST_ASSERT_EQUAL(bot.can_pain_emote, FALSE, "a bot does not cry out")
	TEST_ASSERT_EQUAL(bot.no_vore, TRUE, "and cannot vore")
	TEST_ASSERT_EQUAL(bot.belly_size, 1, "but keeps every other value")
	var/mob/living/carbon/human/H = allocate(/mob/living/carbon/human, T)
	H.set_no_vore(TRUE)
	TEST_ASSERT_EQUAL(nature_of(H).no_vore, TRUE, "a mob's own write is read back")
	TEST_ASSERT_EQUAL(nature_of_type(/mob/living/carbon/human).no_vore, FALSE, "and is not the type's")

	var/datum/type_trait/atom_shielding/atom_default = shielding_of_type(/atom)
	TEST_ASSERT_EQUAL(atom_default.deflection, 0, "no atom ignores damage")
	TEST_ASSERT_EQUAL(atom_default.damage_wear, "scrapes and dents", "damage wears it into scrapes and dents")
	TEST_ASSERT_EQUAL(atom_default.announce_bands, FALSE, "it does not announce damage bands")
	TEST_ASSERT(isnull(atom_default.rad_material), "and shields no radiation")

	TEST_ASSERT_EQUAL(handling_of_type(/obj/item).cavity_implantable, TRUE, "an item can be implanted in a cavity")
	TEST_ASSERT_EQUAL(handling_of_type(/obj/item/tool).cavity_implantable, FALSE, "a tool cannot")
	TEST_ASSERT_EQUAL(handling_of_type(/obj/item/gun).zoom_name, "scope", "a gun zooms as a scope")

/// A slot that used to be a saved var rides beside the delta, so a serialized and materialized item keeps it, and an untouched item adds nothing.
/datum/unit_test/base_vars_wave2_state

/datum/unit_test/base_vars_wave2_state/Run()
	var/turf/T = containment_floor()
	var/list/errors = list()
	var/obj/item/pen/plain = allocate(/obj/item/pen, T)
	var/list/plain_blob = state_serialize(plain, STATE_FULL, errors)
	TEST_ASSERT_NOTNULL(plain_blob, "an untouched pen serializes: [jointext(errors, "; ")]")
	TEST_ASSERT_NULL(plain_blob[STATE_KEY_EXTRA], "and adds no extra state")

	var/obj/item/pen/marked = allocate(/obj/item/pen, T)
	STATE_SET(marked, item_clean, cleanname, "pen")
	STATE_SET(marked, item_clean, cleandesc, "a pen")
	STATE_SET(marked, economy, economic_export_value, 12)
	STATE_SET(marked, item_misc, digest_stage, 2)
	STATE_SET(marked, item_misc, trash_eatable, FALSE)
	STATE_SET(marked, tf_xform, tf_scale_x, 2)
	STATE_SET(marked, item_misc, d_mult_old, 1) // the default: not state
	STATE_SET(marked, fire_fx, burn_fuel, 0) // likewise
	errors = list()
	var/list/blob = state_serialize(marked, STATE_FULL, errors)
	TEST_ASSERT_NOTNULL(blob, "a pen with slots set serializes: [jointext(errors, "; ")]")
	var/list/extra = blob[STATE_KEY_EXTRA]
	TEST_ASSERT_NOTNULL(extra, "its slots ride beside the delta")
	TEST_ASSERT_EQUAL(length(extra), 6, "one entry for each slot off its default, got [length(extra)]")
	for(var/pass in 1 to 2)
		var/list/source = pass == 1 ? blob : json_decode(json_encode(blob))
		errors = list()
		var/obj/item/pen/copy = state_materialize(source, T, STATE_FULL, errors)
		TEST_ASSERT_NOTNULL(copy, "[pass == 2 ? "through JSON: " : ""]it materializes: [jointext(errors, "; ")]")
		TEST_ASSERT_EQUAL(STATE_PEEK(copy, item_clean, cleanname), "pen", "the clean name comes back")
		TEST_ASSERT_EQUAL(STATE_PEEK(copy, item_clean, cleandesc), "a pen", "and the clean description")
		TEST_ASSERT_EQUAL(STATE_PEEK(copy, economy, economic_export_value), 12, "and the export value")
		TEST_ASSERT_EQUAL(STATE_PEEK(copy, item_misc, digest_stage), 2, "and the digest stage")
		TEST_ASSERT_EQUAL(STATE_PEEK(copy, item_misc, trash_eatable), FALSE, "and the trash flag")
		TEST_ASSERT_EQUAL(STATE_PEEK(copy, tf_xform, tf_scale_x), 2, "and the transform scale")
		TEST_ASSERT(!(STATE_PEEK(copy, item_misc, d_mult_old) != 1), "a slot at its default is not carried")
		qdel(copy)

	// Applying a blob to an object that has other slots clears them, as applying a delta resets the vars.
	var/obj/item/pen/target = allocate(/obj/item/pen, T)
	STATE_SET(target, item_clean, oldname, "old")
	TEST_ASSERT(state_apply(target, blob, STATE_FULL, errors), "the blob applies to a pen that has a slot of its own: [jointext(errors, "; ")]")
	TEST_ASSERT(isnull(STATE_PEEK(target, item_clean, oldname)), "and its own slot is gone")
	TEST_ASSERT_EQUAL(STATE_PEEK(target, item_clean, cleanname), "pen", "while the blob's are set")

#endif

/// Input from the player ends AFK at once, a hand-set mark included, and takes the indicator down.
/datum/unit_test/afk_cleared_by_input

/datum/unit_test/afk_cleared_by_input/Run()
	var/mob/living/carbon/human/H = allocate(/mob/living/carbon/human)
	var/turf/target = get_step(H, NORTH)
	H.toggle_afk()
	TEST_ASSERT_EQUAL(STATE_GET(H, connection, away_from_keyboard), TRUE, "marked away by hand")
	TEST_ASSERT(H.get_status_indicator("afk"), "the indicator shows")
	input_submit(new /datum/input_event/click(H, target, null, null, "left=1"))
	TEST_ASSERT_EQUAL(STATE_GET(H, connection, away_from_keyboard), FALSE, "a click brings it back")
	TEST_ASSERT_EQUAL(STATE_GET(H, connection, manual_afk), FALSE, "and drops the hand mark")
	TEST_ASSERT(!H.get_status_indicator("afk"), "and the indicator is gone")
	H.toggle_afk()
	H.input_activity()
	TEST_ASSERT_EQUAL(STATE_GET(H, connection, away_from_keyboard), FALSE, "a step (input_activity) does the same")
	TEST_ASSERT(!H.get_status_indicator("afk"), "with no indicator")
