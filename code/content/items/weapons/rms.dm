#define RMS_STEEL 1
#define RMS_GLASS 2
#define RMS_CLOTH 3
#define RMS_PLASTIC 4
#define RMS_STONE 5
#define RMS_RAND 6

GLOBAL_LIST_INIT(RMS_random_malfunction, list(/obj/item/fbp_backup_cell, //: list(path|text)
									VARIANT(/obj/item/trash/rkibble),
									/obj/item/clothing/gloves/bluespace/deluxe,
									/obj/item/flame/lighter/supermatter/syndismzippo,
									/obj/item/instrument/trumpet/spectral,
									/obj/item/storage/smolebrickcase,
									/obj/item/stack/tile/grass,
									/obj/item/stack/tile/carpet,
									/obj/item/reagent_containers/spray/waterflower,
									/obj/item/bikehorn,
									/obj/item/storage/backpack/clown,
									VARIANT(/obj/item/clothing/under/rank/clown),
									/obj/item/clothing/shoes/clown_shoes,
									/obj/item/clothing/mask/gas/clown_hat,
									/obj/item/pda/clown,
									/mob/living/simple_mob/vore/catgirl
	))

/obj/item/rms
	name = "Rapid Material Synthesizer"
	desc = "A tool that converts battery charge to materials."
	icon = 'icons/obj/tools_vr.dmi'
	icon_state = "rms"
	item_state = "rms"
	item_icons = list(
		slot_l_hand_str = 'icons/mob/items/lefthand_vr.dmi',
		slot_r_hand_str = 'icons/mob/items/righthand_vr.dmi',
	)
	w_class = ITEMSIZE_NORMAL
	MATERIAL_BULK(DEFAULT_WALL_MATERIAL, 5000)

	var/mode_index = RMS_STEEL as num //start at steel creation
	var/static/list/modes = list(RMS_STEEL, RMS_GLASS, RMS_CLOTH, RMS_PLASTIC, RMS_STONE, RMS_RAND) //: list(num)
	var/stored_charge = 0 as num
	var/max_charge = 1000000 as num //large storage, equivalent to a little over 33 GIGA batteries.
	var/charge_cost = 1000 as num
	/// Cost of 'basic' things such as glass or steel. Un-upgraded chargers charge at ~40 charge a second, meaning 15 seconds per sheet. 22.5 for 'advanced' sheets (overcharged). This becomes ~10 seconds and ~15 seconds with a heavily upgraded charger.
	var/charge_cost_basic = 1000 as num
	var/charge_cost_random = 3333 as num //Cost of 'random' things. Used by RMS_RAND. This takes ~85 seconds a sheet on a basic charger and ~33 seconds a sheet on an upgraded charger.
	var/overcharge = 0 as num
	var/overcharge_modifier = 1.5 as num //Multiplier in price for using the overcharge mode.

	var/static/image/radial_image_steel = image(icon = 'icons/mob/radial_vr.dmi', icon_state = "sheet-metal")
	var/static/image/radial_image_glass = image(icon= 'icons/mob/radial_vr.dmi', icon_state = "sheet-glass")
	var/static/image/radial_image_cloth = image(icon = 'icons/mob/radial_vr.dmi', icon_state = "sheet-cloth")
	var/static/image/radial_image_plastic = image(icon = 'icons/mob/radial_vr.dmi', icon_state = "sheet-plastic")
	var/static/image/radial_image_stone = image(icon = 'icons/mob/radial_vr.dmi', icon_state = "sheet-sandstone")
	var/static/image/radial_image_random = image(icon = 'icons/mob/radial_vr.dmi', icon_state = "sheet-random")


/// The look: the charge meter in quarters.
/obj/item/rms/draw(datum/look/look)
	..()
	look.overlay("rms_charge[max_charge ? min(round((stored_charge / max_charge) * 4), 4) : 0]")

/obj/item/rms/examine(mob/user)
	. = ..()
	. += display_resources()

/obj/item/rms/proc/display_resources() as text
	return "It currently holds [round(stored_charge/1000)]/[max_charge/1000] kW charge."

/obj/item/rms/proc/drain_battery(user /*: /mob */, battery /*: /obj/item/cell */) as null
	var/obj/item/cell/C = battery
	var/charge_needed = max_charge - stored_charge
	if(stored_charge == max_charge)
		to_chat(user, span_notice("The Rapid Material Synthesizer is full on charge!."))
	if(C.charge == 0)
		to_chat(user, span_notice("The battery has no charge."))
	else
		play_sfx(get_turf(src), SFX_MACHINES_CLICK)
		perform_op(user, src, "drain", src, ORIGIN_AI, AUTH_AI | AUTH_PHYSICAL, with = list("cell" = C, "charge_needed" = charge_needed))
	set_stored_charge(CLAMP(stored_charge, 0, max_charge))

/obj/item/rms/proc/drain_battery_timed_done(datum/act/op/A) as num
	var/user = A.actor
	var/obj/item/cell/C = A.arg("cell")
	var/charge_needed = A.arg("charge_needed")
	if(QDELETED(C))
		return OP_FAILED
	set_stored_charge(stored_charge + C.charge)
	if(C.charge > charge_needed) //We only drain what we need!
		C.use(charge_needed)
	else
		C.use(C.charge)
	to_chat(user, span_notice("You drain [C]."))
	return OP_OK

/obj/item/rms/proc/consume_resources(amount as num) as null
	set_stored_charge(stored_charge - amount)
	return

/obj/item/rms/proc/can_afford(amount as num) as num
	if(stored_charge < amount)
		return FALSE
	else
		return TRUE

/obj/item/rms/proc/use_rms(atom/A, mob/living/user) as null
	if(!overcharge)
		if(!can_afford(charge_cost))
			to_chat(user, span_notice("There is not enough charge to use this mode."))
			return
	else
		if(!can_afford(charge_cost * overcharge_modifier))
			to_chat(user, span_notice("There is not enough charge to use the overcharged mode."))
			return
	play_sfx(src.loc, SFX_MACHINES_CLICK)
	perform_op(user, src, "synthesize", src, ORIGIN_AI, AUTH_AI | AUTH_PHYSICAL, with = list("target" = A))

/obj/item/rms/proc/use_rms_timed_done(datum/act/op/op_act) as num
	var/atom/A = op_act.arg("target")
	var/mob/living/user = op_act.actor
	var/obj/product
	if(QDELETED(A))
		return OP_FAILED
	// Only deduct charge once the action actually completes, so an interrupted use refunds nothing-spent.
	if(overcharge)
		consume_resources(charge_cost * overcharge_modifier)
	else
		consume_resources(charge_cost)
	if(overcharge)
		if(prob(5)) //5% chance for malfunction
			var/thing_to_spawn = pick(GLOB.RMS_random_malfunction)
			product = variant_new(thing_to_spawn, null)
		else
			product = choose_overcharge(user)
	else
		product = choose_normal(user)

	fx_sparks(src, 5, FALSE)
	product.forceMove(get_turf(A))
	return OP_OK

/obj/item/rms/proc/choose_overcharge(mob/living/user) as /obj/item/stack
	var/final_product
	switch(mode_index)
		if(RMS_STEEL)
			final_product = new /obj/item/stack/material/plasteel
		if(RMS_GLASS)
			final_product = new /obj/item/stack/material/glass/phoronglass
		if(RMS_CLOTH)
			final_product = new /obj/item/stack/material/leather
		if(RMS_PLASTIC)
			final_product = new /obj/item/stack/material/cardboard
		if(RMS_STONE)
			final_product = new /obj/item/stack/material/marble
		if(RMS_RAND)
			final_product = randomize(user)
	return final_product

/obj/item/rms/proc/choose_normal(mob/living/user) as /obj/item/stack
	var/final_product
	switch(mode_index)
		if(RMS_STEEL)
			final_product = new /obj/item/stack/material/steel
		if(RMS_GLASS)
			final_product = new /obj/item/stack/material/glass
		if(RMS_CLOTH)
			final_product = new /obj/item/stack/material/cloth
		if(RMS_PLASTIC)
			final_product = new /obj/item/stack/material/plastic
		if(RMS_STONE)
			final_product = new /obj/item/stack/material/sandstone
		if(RMS_RAND)
			final_product = randomize(user)
	return final_product

/obj/item/rms/proc/randomize(mob/living/user) as /obj/item/stack
	var/obj/item/stack/final_product
	var/list/possible_object_paths = list()
	possible_object_paths += subtypesof(/obj/item/stack/material)
	possible_object_paths -= typesof(/obj/item/stack/material/cyborg)
	//I looked through the code for any materials that should be banned...Most of the "DO NOT EVER GIVE THESE TO ANYONE EVER" materials are only in their /datum form and the ones that have sheets spawn in as normal sheets (ex: hull datums) so...This is here in case it's needed in the future.
	var/list/banned_sheet_materials /*: list(path) */ = list(
		/obj/item/stack/material/supermatter,
		/obj/item/stack/material/glamour,
		/obj/item/stack/material/morphium,
		/obj/item/stack/material/shellchitin,
		/obj/item/stack/material/dreamscale,
		/obj/item/stack/material/crystalscale,
		/obj/item/stack/material/frostscale,
		/obj/item/stack/material/wisp,
		/obj/item/stack/material/weathered_agate
		// Include if you enable in the .dme /obj/item/stack/material/debug
		)
	possible_object_paths -= banned_sheet_materials
	var/metal_type = /obj/item/stack/material/supermatter
	for(var/x=1;x<=10;x++) //You got 10 chances to hit a metal that is NOT banned.
		var/obj/item/stack/material/picked_metal /*: path /obj/item/stack/material */ = pick(possible_object_paths) //We select
		if(picked_metal in banned_sheet_materials)
			continue
		var/datum/material/M = get_material_by_name(initial(picked_metal.default_type))
		if(!M || (M.flags & MATERIAL_NO_SYNTH))
			continue
		else
			metal_type = picked_metal
			break
	if(prob(1) && prob(1) && prob(1)) //1 in a million...Feeling lucky?
		if(prob(50))
			metal_type = /obj/item/stack/material/morphium
		else
			metal_type = /obj/item/stack/material/supermatter
		visible_message(span_giganteus(span_boldwarning("The [src] glows blazing hot for a moment before spitting out a glowing material!")))
		if(overcharge) //uh oh...
			to_chat(user, span_extramassive(span_boldwarning("The [src] heats up to the point that you are immediately vaporized!")))
			user.dust()
	final_product = new metal_type
	if(overcharge && (charge_cost_random > 0)) //We use ALL our energy in one go while overcharged! Also has a charge_cost_random sanity check in case of badmins.
		final_product.set_amount(max(1, 1+round(stored_charge/charge_cost_random)), TRUE)
		consume_resources(stored_charge)
	return final_product

//Start of attack functions

/obj/item/rms/afterattack(atom/target, mob/user, proximity as num)
	if(!proximity)
		return
	if(istype(target, /obj/item/cell)) //Check for a battery on-click
		drain_battery(user, target)
		return
	if(istype(target, /turf/simulated)) // Check for a proper area on-click to spawn items
		use_rms(target, user)
		return
	else
		to_chat(user, span_notice("Invalid target for the device."))
		return


CAPABILITIES(/obj/item/rms)
	configure(movable_motion(throw_range = 5, throw_speed = 1))
	configure(item_handling(preserve = FALSE))
	configure(item_thrown(force = 10))
	configure(item_combat(force = 7))
	op("choose_material", in_hand(), label("Choose material"), needs(req_adjacent(), req_capable(), req(PROC_REF(operator_living), because = MSG(op/not_available))),
		asks(/datum/prompt/choice/rms_material, keeps = 0), then(PROC_REF(material_chosen)))
	op("use_multitool", tool(TOOL_MULTITOOL), wait(0), then(PROC_REF(multitool_used)))
	// A battery is drained in two tenths of a second, a sheet is made in half a second; both are started from the click that reached the synthesizer.
	op("drain", ai(), takes("cell", "charge_needed"), wait(0.2 SECONDS, keeps = HELD | TARGET_PRESENT | ALIVE | STAY), then(PROC_REF(drain_battery_timed_done)))
	op("synthesize", ai(), takes("target"), wait(0.5 SECONDS, keeps = HELD | TARGET_PRESENT | ALIVE | STAY), then(PROC_REF(use_rms_timed_done)))

/obj/item/rms/proc/operator_living(datum/act/op/A) /*returns: path*/
	return (isliving(A.actor)) ? null : MSG(op/not_available)

/datum/prompt/choice/rms_material
	radial = TRUE
	tooltips = TRUE
	timeout = 0

/datum/prompt/choice/rms_material/prepare(datum/act/A)
	. = ..()
	if(istype(A, /datum/act/op))
		var/datum/act/op/asking = A
		var/datum/act_target = asking.target
		if(istype(act_target, /obj/item/rms))
			var/obj/item/rms/synthesizer = act_target
			rel_set(src, nameof(anchor), synthesizer)
			choices = list(
				"Steel" = synthesizer.radial_image_steel,
				"Glass" = synthesizer.radial_image_glass,
				"Cloth" = synthesizer.radial_image_cloth,
				"Plastic" = synthesizer.radial_image_plastic,
				"Stone" = synthesizer.radial_image_stone,
				"Random" = synthesizer.radial_image_random
			)

/obj/item/rms/proc/material_chosen(datum/act/op/A) as num
	var/datum/request/chosen = A.answer
	var/choice = chosen.value
	switch(choice)
		if("Steel")
			set_mode_index(modes.Find(RMS_STEEL))
			set_charge_cost(charge_cost_basic)
		if("Glass")
			set_mode_index(modes.Find(RMS_GLASS))
			set_charge_cost(charge_cost_basic)
		if("Cloth")
			set_mode_index(modes.Find(RMS_CLOTH))
			set_charge_cost(charge_cost_basic)
		if("Plastic")
			set_mode_index(modes.Find(RMS_PLASTIC))
			set_charge_cost(charge_cost_basic)
		if("Stone")
			set_mode_index(modes.Find(RMS_STONE))
			set_charge_cost(charge_cost_basic)
		if("Random")
			set_mode_index(modes.Find(RMS_RAND))
			set_charge_cost(charge_cost_random)
		else
			return OP_FAILED

	to_chat(A.actor, span_notice("Changed mode to '[choice]'."))
	play_sfx(src.loc, SFX_EFFECTS_POP)
	return OP_OK

/obj/item/rms/proc/multitool_used(datum/act/op/A) as num
	var/mob/user = A.actor
	overcharge = !overcharge
	if(overcharge)
		to_chat(user, span_notice("The Rapid Material Synthesizer quietly whirrs..."))
	else
		to_chat(user, span_notice("The Rapid Material Synthesizer resumes normal operation."))
	return OP_OK

#undef RMS_STEEL
#undef RMS_GLASS
#undef RMS_CLOTH
#undef RMS_PLASTIC
#undef RMS_STONE
#undef RMS_RAND
