/obj/item/reagent_containers/food/drinks/glass2
	name = "glass" // Name when empty
	var/base_name = "glass" as text // Name to put in front of drinks, i.e. "[base_name] of [contents]"
	desc = "A generic drinking glass." // Description when empty
	icon = DRINK_ICON_FILE
	var/base_icon = "square" as text // Base icon name
	volume = 30
	icon_state = "square"

	var/list/filling_states /* List of percentages full that have icons */ //: list(num)

	var/list/extras /* List of extras. Two extras maximum */ //: list(/obj/item)

	var/rim_pos //: list(num)|null


	amount_per_transfer_from_this = 5
	max_transfer_amount = 30
	min_transfer_amount = 1

	material_template = /datum/material_template/container
	material_total = 50

/obj/item/reagent_containers/food/drinks/glass2/examine(mob/M as mob)
	. = ..()

	for(var/I in extras)
		if(istype(I, /obj/item/glass_extra))
			. += "There is \a [I] in \the [src]."
		else if(istype(I, /obj/item/reagent_containers/food/snacks/fruit_slice))
			. += "There is \a [I] on the rim."
		else
			. += "There is \a [I] somewhere on the glass. Somehow."

	if(has_ice())
		. += "There is some ice floating in the drink."

	if(has_fizz())
		. += "It is fizzing slightly."

/obj/item/reagent_containers/food/drinks/glass2/proc/has_ice() as num
	if(reagents.reagent_list.len > 0)
		var/datum/reagent/R = reagents.get_master_reagent()
		if(!((R.id == REAGENT_ID_ICE) || (REAGENT_ID_ICE in R.glass_special))) // if it's not a cup of ice, and it's not already supposed to have ice in, see if the bartender's put ice in it
			if(reagents.has_reagent(REAGENT_ID_ICE, reagents.total_volume / 10)) // 10% ice by volume
				return TRUE

	return FALSE

/obj/item/reagent_containers/food/drinks/glass2/proc/has_fizz() as num
	if(reagents.reagent_list.len > 0)
		var/datum/reagent/R = reagents.get_master_reagent()
		if(!("fizz" in R.glass_special))
			var/totalfizzy = 0
			for(var/datum/reagent/re in reagents.reagent_list)
				if("fizz" in re.glass_special)
					totalfizzy += re.volume
			if(totalfizzy >= reagents.total_volume / 5) // 20% fizzy by volume
				return TRUE
	return FALSE


/obj/item/reagent_containers/food/drinks/glass2/proc/can_add_extra(obj/item/glass_extra/GE) as num
	if(!icon_exists(icon, "[base_icon]_[GE.glass_addition]left") || !icon_exists(icon, "[base_icon]_[GE.glass_addition]right"))
		return FALSE

	return TRUE

/// The glass shows what is in it (named and described by it, its filling and the ice or fizz of it beneath the glass) and what sits on its rim.
/obj/item/reagent_containers/food/drinks/glass2/draw(datum/look/look)
	..()
	look.state(base_icon)
	look.watch(reagents)
	draw_contents(look)

/// The contents of the glass: a type with its own sprite of them (the mugs, the shakers) replaces this.
/obj/item/reagent_containers/food/drinks/glass2/proc/draw_contents(datum/look/look) as null
	var/master = reagents.master_id
	if(master)
		var/datum/reagent/R = SSchemistry.ready().chemical_reagents[master]
		look.identity("[base_name] of [R.glass_name ? R.glass_name : "something"]", R.glass_desc ? R.glass_desc : initial(desc))

		var/list/under_liquid /*: list(text) */ = list()
		var/list/over_liquid /*: list(text) */ = list()

		var/amnt = 100
		var/percent = volume ? round((reagents.total_volume / volume) * 100) : 0
		for(var/k in filling_states)
			if(percent <= k)
				amnt = k
				break

		if(has_ice())
			over_liquid |= "[base_icon][amnt]_ice"

		if(has_fizz())
			over_liquid |= "[base_icon][amnt]_fizz"

		for(var/S in R.glass_special)
			if(icon_exists(icon, "[base_icon]_[S]"))
				under_liquid |= "[base_icon]_[S]"
			else if(icon_exists(icon, "[base_icon][amnt]_[S]"))
				over_liquid |= "[base_icon][amnt]_[S]"

		for(var/k in under_liquid)
			look.underlay(look_overlay_image(icon, k, layer = -3))

		look.underlay(look_overlay_image(icon, "[base_icon][amnt][R.glass_icon]", layer = -2, color = reagents.tint))

		for(var/k in over_liquid)
			look.underlay(look_overlay_image(icon, k, layer = -1))
	else
		look.identity(initial(name), initial(desc))

	var/side = "left"
	for(var/item in extras)
		if(istype(item, /obj/item/glass_extra))
			var/obj/item/glass_extra/GE = item
			look.underlay(look_overlay_image(icon, "[base_icon]_[GE.glass_addition][side]", color = GE.glass_color))
		else if(istype(item, /obj/item/reagent_containers/food/snacks/fruit_slice))
			var/fsy = rim_pos[1] - 20
			var/fsx = rim_pos[side == "left" ? 2 : 3] - 16

			var/matrix/M = matrix()
			M.Scale(0.5)
			M.Translate(fsx, fsy)
			look.underlay(look_overlay_image(of = item, transform = M))
		else continue
		side = "right"

// A glass is splashed in combat mode, and is not fed to anyone then.
CAPABILITIES(/obj/item/reagent_containers/food/drinks/glass2)
	configure(item_handling(center_x = 16, center_y = 10))
	configure(reagent_container(splash = TRUE, ingest_hostile = FALSE))
	ref_many(nameof(extras), /obj/item)
	op("hand", hand(), priority(OP_PRIORITY_DEFAULT - 1), label("Use"),
		asks(/datum/prompt/choice, fields = list("question" = "What would you like to remove from the glass?", "title" = "Removal Choice", "choices" = nameof(extras), "timeout" = 0), step = "k37", when_proc = PROC_REF(asks_extra_removal)),
		then(PROC_REF(interaction_hand)))
	op("glass2_item", item(/obj/item), priority(OP_PRIORITY_DEFAULT - 1), label("Glass2 item"), then(PROC_REF(glass2_item)))
