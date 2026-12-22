/datum/find
	var/find_type = 0 as num				//random according to the digsite type
	var/excavation_required = 0 as num		//random 10 - 190
	var/view_range = 200 as num			//how close excavation has to come to show an overlay on the turf
	var/prob_delicate = 0 as num			//probability it requires an active suspension field to not insta-crumble. Set to 0 to nullify the need for suspension field.

/datum/find/New(digsite, exc_req as num)
	excavation_required = exc_req
	find_type = get_random_find_type(digsite)

/obj/item/strangerock
	name = "Strange rock"
	desc = "Seems to have some unusal strata evident throughout it."
	icon = 'icons/obj/xenoarchaeology.dmi'
	icon_state = "strange"
	var/datum/geosample/geologic_data
	w_class = ITEMSIZE_SMALL

CAPABILITIES(/obj/item/strangerock)
	owns_one(nameof(geologic_data), /datum/geosample)
	param(nameof(inside_item_type), pos = 1)
	rolls(nameof(pixel_x), range_of(-8, 8))
	rolls(nameof(pixel_y), range_of(-8, 0))
	setup(PROC_REF(fill_excavated_rock))
	op("strangerock_item", item(/obj/item), label("Use"), then(PROC_REF(strangerock_item)))
	op("use_welder", tool(TOOL_WELDER), wait(0), costs(RES_FUEL, 0), needs(req_welder_lit(), req(PROC_REF(burn_refusal))), then(PROC_REF(welder_used)))

/// The find the rock holds (its constructor param), or 0 for a research sample at most.
/obj/item/strangerock/var/inside_item_type = 0 as num

/// Select the find or sample after the rock is initialized. Keep the one d100
/// draw before the chosen child constructor: its own random draws come next.
/obj/item/strangerock/proc/fill_excavated_rock() as null
	var/d100 = rand(1,100)

	if(inside_item_type)
		switch(d100)
			if(51 to 100) //standard spawn logic 50% of the time
				new /obj/item/archaeological_find(src, inside_item_type)
			if(21 to 50) // 30% chance
				new /obj/item/research_sample/common(src)
			if(6 to 20) // 15% chance
				new /obj/item/research_sample/uncommon(src)
			if(1 to 5) // 5% chance
				new /obj/item/research_sample/rare(src)
			else	//if something went wrong, somehow, generate the usual find
				new /obj/item/archaeological_find(src, inside_item_type)
	else	//if this strange rock isn't set to generate a find for whatever reason, create a sample 75% of the time (this shouldn't happen unless the rock is mapped in or adminspawned)
		switch(d100)
			if(76 to 100)
				return
			if(21 to 75)
				new /obj/item/research_sample/common(src)
			if(6 to 20)
				new /obj/item/research_sample/uncommon(src)
			if(1 to 5)
				new /obj/item/research_sample/rare(src)
			else	//if we somehow glitched
				return	//do nothing

/obj/item/strangerock/proc/strangerock_item(datum/act/op/A) as num
	return strangerock_use(A.actor, A.held)

/// Old attackby: mine it away or sample it; anything else may crumble it (after a bag gathers it, as its ..() did first).
/// Answers OP_OK when a bag gathered it, OP_PASS otherwise.
/obj/item/strangerock/proc/strangerock_use(mob/user, obj/item/I) as num
	if(istype(I, /obj/item/pickaxe)) //Whatever, if you use a hand pick it should work just like a brush. No reason for otherwise.
		if(loc?.release_refusal(src, user))
			return OP_PASS
		var/obj/item/inside = locate_within(src, /obj/item)
		if(inside)
			inside.forceMove(get_turf(src))
			visible_message(span_info("\The [src] is mined away, revealing \the [inside]."))
		else
			visible_message(span_info("\The [src] is mined away into nothing."))
		consume(src, user)
		return OP_PASS

	if(istype(I, /obj/item/core_sampler))
		var/obj/item/core_sampler/S = I
		S.sample_item(src, user)
		return OP_PASS

	var/obj/item/storage/bag = I
	var/gathered = istype(bag) && bag.try_collect(src, user)
	if(prob(33))
		src.visible_message(span_warning("[src] crumbles away, leaving some dust and gravel behind."))
		consume(src, user)
	return gathered ? OP_OK : OP_PASS

/// The rock is burnt away only where its holder lets it go.
/obj/item/strangerock/proc/burn_refusal(datum/act/op/A) /*returns: text|path|/datum/msg*/
	return read_once(loc?.release_refusal(src, A.actor))

/obj/item/strangerock/proc/welder_used(datum/act/op/A) as num
	var/mob/user = A.actor
	var/obj/item/tool = A.held
	var/obj/item/weldingtool/welder = tool.get_welder()
	if(welder.get_fuel() < 2)
		visible_message(span_info("A few sparks fly off \the [src], but nothing else happens."))
		welder.remove_fuel(1)
		return OP_OK
	var/obj/item/inside = locate_within(src, /obj/item)
	if(inside)
		inside.forceMove(get_turf(src))
		visible_message(span_info("\The [src] burns away revealing \the [inside]."))
	else
		visible_message(span_info("\The [src] burns away into nothing."))
	welder.remove_fuel(2)
	consume(src, user)
	return OP_OK

