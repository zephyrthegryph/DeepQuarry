//Grown foods.
/obj/item/reagent_containers/food/snacks/grown

	name = "fruit"
	icon = 'icons/obj/hydroponics_products.dmi'
	icon_state = "blank"
	desc = "Nutritious! Probably."
	flags = NOCONDUCT

	var/plantname as text|null
	var/tmp/datum/seed/seed_static
	var/potency = -1 as num //: num
	special_handling = TRUE

CAPABILITIES(/obj/item/reagent_containers/food/snacks/grown)
	setup(PROC_REF(find_plant), mapload = TRUE)
	setup(PROC_REF(snacks_grown_setup))
	configure(item_worn(slots = SLOT_HOLSTER))
	configure(item_sounds(drop = SFX_ITEMS_DROP_HERB, pickup = SFX_ITEMS_PICKUP_HERB))
	param(nameof(plantname), pos = 1)
	rolls(ROLL_PIXEL, PIXEL_JITTER(5))
	configure(reagents(contents_proc = PROC_REF(seed_contents), data = list(REAGENT_ID_NUTRIMENT = proc_value(PROC_REF(seed_nutriment_taste)))))
	op("grown_squash", in_hand(), stance(I_HURT), priority(OP_PRIORITY_DEFAULT - 1), label("Squash"), then(PROC_REF(grown_squash)))
	op("grown_self", in_hand(), priority(OP_PRIORITY_DEFAULT - 2), label("Grown self"), then(PROC_REF(grown_self)))
	op("grown_item", item(/obj/item), priority(OP_PRIORITY_DEFAULT - 1), label("Grown item"), then(PROC_REF(grown_item)))
	owns_one(nameof(seed_static), on_destroy = ON_DESTROY_PRIVATE_COPY, copy_on_write = TRUE)

/// The plant is named by a constructor param, which keeps_if() cannot read (it is asked before the params apply), so this is a hint-returning hook: produce with no known plant is discarded.
/obj/item/reagent_containers/food/snacks/grown/proc/find_plant(mapload as num) as num
	if(!plantname)
		log_runtime("Plantname not provided and [src] requires it at [x],[y],[z]")
		return INITIALIZE_HINT_QDEL

	proto_set(src, nameof(seed_static), SSplants.seeds[plantname])

	if(!seed())
		log_runtime("Plant name '[plantname]' does not exist and [src] requires it at [x],[y],[z]")
		return INITIALIZE_HINT_QDEL

/obj/item/reagent_containers/food/snacks/grown/proc/snacks_grown_setup() as null
	if(!dried_type)
		dried_type = type

	name = "[seed().seed_name]"
	set_trash(seed().get_trash_type())

	potency = num_or_null(seed().get_trait(TRAIT_POTENCY))

	if(seed().chems)
		update_desc()
		if(reagents.total_volume > 0)
			set_bitesize(1+round(reagents.total_volume / 2, 1))
		if(seed().get_trait(TRAIT_STINGS))
			set_force(1)

/// The seed's chemicals at its potency (reagents(contents_from =)); glamour is never put in. Null for produce with no known plant.
/obj/item/reagent_containers/food/snacks/grown/proc/seed_contents() as /list /*returns: list(text = num)*/
	var/datum/seed/S = plantname ? SSplants.seeds[plantname] : null
	if(!S?.chems)
		return
	var/plant_potency = S.get_trait(TRAIT_POTENCY)
	. = list()
	for(var/rid in S.chems)
		var/list/reagent_data /*: list(num) */ = S.chems[rid]
		if(!LAZYLEN(reagent_data) || rid == REAGENT_ID_GLAMOUR_INVIS)
			continue
		var/rtotal = reagent_data[1]
		if(LAZYLEN(reagent_data) > 1 && plant_potency > 0)
			rtotal += round(plant_potency/reagent_data[2])
		.[rid] = max(1, rtotal)

/// The taste of the produce's nutriment: the plant's name, as strong as its nutriment.
/obj/item/reagent_containers/food/snacks/grown/proc/seed_nutriment_taste() as /list /*returns: list(text = num)*/
	var/datum/seed/S = plantname ? SSplants.seeds[plantname] : null
	var/list/contents /*: list(text = num) */ = seed_contents()
	if(!S || !contents?[REAGENT_ID_NUTRIMENT])
		return list()
	. = list()
	.[S.seed_name] = contents[REAGENT_ID_NUTRIMENT]

/obj/item/reagent_containers/food/snacks/grown/proc/update_desc() as null
	if(!seed())
		return

	if(SSplants.product_descs["[seed().uid]"])
		desc = SSplants.product_descs["[seed().uid]"]
	else
		var/list/descriptors /*: list(text) */ = list()
		if(reagents.has_reagent(REAGENT_ID_SUGAR) || reagents.has_reagent(REAGENT_ID_CHERRYJELLY) || reagents.has_reagent(REAGENT_ID_HONEY) || reagents.has_reagent(REAGENT_ID_BERRYJUICE))
			descriptors |= "sweet"
		if(reagents.has_reagent(REAGENT_ID_ANTITOXIN))
			descriptors |= "astringent"
		if(reagents.has_reagent(REAGENT_ID_FROSTOIL))
			descriptors |= "numbing"
		if(reagents.has_reagent(REAGENT_ID_NUTRIMENT))
			descriptors |= "nutritious"
		if(reagents.has_reagent(REAGENT_ID_CONDENSEDCAPSAICIN) || reagents.has_reagent(REAGENT_ID_CAPSAICIN))
			descriptors |= "spicy"
		if(reagents.has_reagent(REAGENT_ID_COCO))
			descriptors |= "bitter"
		if(reagents.has_reagent(REAGENT_ID_ORANGEJUICE) || reagents.has_reagent(REAGENT_ID_LEMONJUICE) || reagents.has_reagent(REAGENT_ID_LIMEJUICE))
			descriptors |= "sweet-sour"
		if(reagents.has_reagent(REAGENT_ID_RADIUM) || reagents.has_reagent(REAGENT_ID_URANIUM))
			descriptors |= "radioactive"
		if(reagents.has_reagent(REAGENT_ID_AMATOXIN) || reagents.has_reagent(REAGENT_ID_TOXIN))
			descriptors |= "poisonous"
		if(reagents.has_reagent(REAGENT_ID_PSILOCYBIN) || reagents.has_reagent(REAGENT_ID_BLISS) || reagents.has_reagent(REAGENT_ID_EARTHSBLOOD))
			descriptors |= "hallucinogenic"
		if(reagents.has_reagent(REAGENT_ID_BICARIDINE) || reagents.has_reagent(REAGENT_ID_EARTHSBLOOD))
			descriptors |= "medicinal"
		if(reagents.has_reagent(REAGENT_ID_GOLD) || reagents.has_reagent(REAGENT_ID_EARTHSBLOOD))
			descriptors |= "shiny"
		if(reagents.has_reagent(REAGENT_ID_LUBE))
			descriptors |= "slippery"
		if(reagents.has_reagent(REAGENT_ID_PACID) || reagents.has_reagent(REAGENT_ID_SACID))
			descriptors |= "acidic"
		if(seed().get_trait(TRAIT_JUICY))
			descriptors |= "juicy"
		if(seed().get_trait(TRAIT_STINGS))
			descriptors |= "stinging"
		if(seed().get_trait(TRAIT_TELEPORTING))
			descriptors |= "glowing"
		if(seed().get_trait(TRAIT_EXPLOSIVE))
			descriptors |= "bulbous"

		var/descriptor_num = rand(2,4)
		var/descriptor_count = descriptor_num
		desc = "A"
		while(descriptors.len && descriptor_num > 0)
			var/chosen = pick(descriptors)
			descriptors -= chosen
			desc += "[(descriptor_count>1 && descriptor_count!=descriptor_num) ? "," : "" ] [chosen]"
			descriptor_num--
		if(seed().seed_noun == "spores")
			desc += " mushroom"
		else
			desc += " fruit"
		SSplants.product_descs["[seed().uid]"] = desc
	desc += ". Delicious! Probably."

/// The fruit of its seed: the shape in the colour of the product, and the leaves in the colour of the plant.
/obj/item/reagent_containers/food/snacks/grown/draw(datum/look/look)
	..()
	if(!seed())
		return
	look.overlay(fruit_icon())

/// The drawn fruit of its seed, shared by every fruit of the same product and colours.
/obj/item/reagent_containers/food/snacks/grown/proc/fruit_icon() as /image
	var/datum/seed/S = seed()
	var/product_icon = S.get_trait(TRAIT_PRODUCT_ICON)
	var/product_colour = S.get_trait(TRAIT_PRODUCT_COLOUR)
	var/plant_colour = S.get_trait(TRAIT_PLANT_COLOUR)
	return CACHED_KEY(fruit_icons, "fruit-[product_icon]-[product_colour]-[plant_colour]", product_icon, product_colour, plant_colour)

DECLARE_SHARED_CACHE(fruit_icons, GLOBAL_PROC_REF(build_fruit_composite), SC_NEVER) //: list(text = /image)

/// Builder for fruit_icons: the shape in the colour of the product, and the leaves in the colour of the plant.
/proc/build_fruit_composite(product_icon, product_colour, plant_colour) as /image
	var/image/plant_icon = image('icons/obj/hydroponics_products.dmi', "blank")
	var/image/fruit_base = image('icons/obj/hydroponics_products.dmi', "[product_icon]-product")
	fruit_base.color = "[product_colour]"
	var/list/parts /*: list(/image) */ = list(fruit_base)
	if(icon_exists('icons/obj/hydroponics_products.dmi', "[product_icon]-leaf"))
		var/image/fruit_leaves = image('icons/obj/hydroponics_products.dmi', "[product_icon]-leaf")
		fruit_leaves.color = "[plant_colour]"
		parts += fruit_leaves
	return look_composed_image(plant_icon, parts)

/obj/item/reagent_containers/food/snacks/grown/Crossed(mob/living/M)
	if(M.is_incorporeal())
		return
	if(seed() && seed().get_trait(TRAIT_JUICY) == 2)
		if(istype(M))

			if(M?.buckled_to())
				return

			if(ishuman(M))
				var/mob/living/carbon/human/H = M
				if(H.get_equipped_item(SLOT_ID_SHOES) && worn_of(H.get_equipped_item(SLOT_ID_SHOES)).flags & NOSLIP)
					return

			M.stop_pulling()
			to_chat(M, span_notice("You slipped on the [name]!"))
			play_sfx(src, SFX_MISC_SLIP, 2, extrarange = -3)
			M.status_at_least(STAT_STUNNED, 8)
			M.status_at_least(STAT_WEAKENED, 5)
			seed().thrown_at(src,M)
			destroyed(src, M, BRUTE)
			return

/obj/item/reagent_containers/food/snacks/grown/throw_impact(atom/hit_atom)
	if(seed()) seed().thrown_at(src,hit_atom)
	..()

/// Old attackby, merged with the snacks.dm potato/sunflower override its ..() reached.
/// FALSE falls to the snack handling, as the old chain did.
/obj/item/reagent_containers/food/snacks/grown/proc/grown_item(datum/act/op/A) as num
	var/mob/user = A.actor
	var/obj/item/W = A.held

	if(seed())
		if(seed().get_trait(TRAIT_PRODUCES_POWER) && istype(W, /obj/item/stack/cable_coil))
			var/obj/item/stack/cable_coil/C = W
			if(C.use(5))
				//TODO: generalize this.
				to_chat(user, span_notice("You add some cable to the [src.name] and slide it inside the battery casing."))
				var/obj/item/cell/potato/pocell = new /obj/item/cell/potato(get_turf(user))
				if(src.loc == user && ishuman(user))
					user.put_in_hands(pocell)
				pocell.set_maxcharge(src.potency * 200)
				pocell.set_charge(pocell.maxcharge)
				consume(src, user)
				return OP_PASS

		if(combat_of(W).sharp)

			if(seed().kitchen_tag == PLANT_PUMPKIN) // Ugggh these checks are awful.
				user.show_message(span_notice("You carve a face into [src]!"), 1)
				replace_with(src, /obj/item/clothing/head/pumpkinhead)
				return OP_PASS

			if(seed().chems)

				if(combat_of(W).sharp && combat_of(W).edge && !isnull(seed().chems[REAGENT_ID_WOODPULP]))
					user.show_message(span_notice("You make planks out of \the [src]!"), 1)
					play_sfx(src, SFX_EFFECTS_WOODCUTTING, 0.5)
					var/flesh_colour = seed().get_trait(TRAIT_FLESH_COLOUR)
					if(!flesh_colour) flesh_colour = seed().get_trait(TRAIT_PRODUCT_COLOUR)
					for(var/i=0,i<2,i++)
						var/obj/item/stack/material/wood/NG = new (user.loc)
						if(flesh_colour) NG.set_color(flesh_colour)
						for (var/obj/item/stack/material/wood/G in user.loc)
							if(G == NG)
								continue
							if(G.get_amount() >= G.max_amount)
								continue
							G.attackby(NG, user)
						to_chat(user, span_filter_notice("You add the newly-formed wood to the stack. It now contains [NG.get_amount()] planks."))
					consume(src, user)
					return OP_PASS

				if(seed().kitchen_tag == PLANT_SUNFLOWERS)
					var/turf/product_turf = get_turf(src)
					if(!consume(src, user))
						return OP_PASS
					new /obj/item/reagent_containers/food/snacks/rawsunflower(product_turf)
					to_chat(user, span_notice("You remove the seeds from the flower, slightly damaging them."))
					return OP_PASS

				if(seed().kitchen_tag == PLANT_POTATO || !isnull(seed().chems[REAGENT_ID_POTATOJUICE]))
					to_chat(user, span_filter_notice("You slice \the [src] into sticks."))
					replace_with(src, /obj/item/reagent_containers/food/snacks/rawsticks)
					return OP_PASS

				if(!isnull(seed().chems[REAGENT_ID_CARROTJUICE]))
					to_chat(user, span_filter_notice("You slice \the [src] into sticks."))
					replace_with(src, /obj/item/reagent_containers/food/snacks/carrotfries)
					return OP_PASS

				if(!isnull(seed().chems[REAGENT_ID_PINEAPPLEJUICE]))
					to_chat(user, span_filter_notice("You slice \the [src] into rings."))
					replace_with(src, /obj/item/reagent_containers/food/snacks/pineapple_ring)
					return OP_PASS

				if(!isnull(seed().chems[REAGENT_ID_SOYMILK]))
					to_chat(user, span_filter_notice("You roughly chop up \the [src]."))
					replace_with(src, /obj/item/reagent_containers/food/snacks/soydope)
					return OP_PASS

				if(seed().get_trait(TRAIT_FLESH_COLOUR))
					to_chat(user, span_filter_notice("You slice up \the [src]."))
					var/slices = rand(3,5)
					var/reagents_to_transfer = round(reagents.total_volume/slices)
					for(var/i=1; i<=slices; i++)
						var/obj/item/reagent_containers/food/snacks/fruit_slice/F = new(get_turf(src),seed())
						if(reagents_to_transfer)
							reagents.trans_to_obj(F,reagents_to_transfer)
					consume(src, user)
					return OP_PASS

	// potato + knife = raw sticks
	if(seed() && seed().kitchen_tag == PLANT_POTATO && istype(W,/obj/item/material/knife))
		new /obj/item/reagent_containers/food/snacks/rawsticks(get_turf(src))
		to_chat(user, span_notice("You cut the potato."))
		consume(src, user)
		return OP_PASS
	if(seed() && seed().kitchen_tag == PLANT_SUNFLOWERS && istype(W,/obj/item/material/knife))
		var/turf/product_turf = get_turf(src)
		if(!consume(src, user))
			return OP_PASS
		new /obj/item/reagent_containers/food/snacks/rawsunflower(product_turf)
		to_chat(user, span_notice("You remove the seeds from the flower, slightly damaging them."))
		return OP_PASS
	return OP_DECLINE

/obj/item/reagent_containers/food/snacks/grown/apply_hit_effect(mob/living/target, mob/living/user, hit_zone as text)
	. = ..()

	if(seed() && seed().get_trait(TRAIT_STINGS))
		if(!reagents || reagents.total_volume <= 0)
			return
		reagents.remove_any(rand(1,3))
		seed().thrown_at(src, target)
		if(QDELETED(src))
			return
		if(prob(35))
			if(user)
				to_chat(user, span_danger("\The [src] has fallen to bits."), type = MESSAGE_TYPE_WARNING)
				user.drop_from_inventory(src)
			consume(src, user)

/// Old attack_self in combat mode: squash it on yourself.
/obj/item/reagent_containers/food/snacks/grown/proc/grown_squash(datum/act/op/A) as num
	var/mob/user = A.actor
	if(!seed())
		return OP_DECLINE

	if(istype(user.loc,/turf/space))
		return OP_DECLINE

	act_message(user, src, others = span_danger("%U% squashes %T%!"))
	seed().thrown_at(src,user)
	if(!QDELETED(src))
		consume(src, user)
	return OP_OK

/// Old attack_self.
/obj/item/reagent_containers/food/snacks/grown/proc/grown_self(datum/act/op/A) as num
	var/mob/user = A.actor
	if(!seed())
		return OP_DECLINE

	if(istype(user.loc,/turf/space))
		return OP_DECLINE

	if(seed().kitchen_tag == PLANT_GRASS)
		user.show_message(span_notice("You make a grass tile out of \the [src]!"), 1)
		var/flesh_colour = seed().get_trait(TRAIT_FLESH_COLOUR)
		if(!flesh_colour) flesh_colour = seed().get_trait(TRAIT_PRODUCT_COLOUR)
		for(var/i=0,i<2,i++)
			var/obj/item/stack/tile/grass/G = new (user.loc)
			if(flesh_colour) G.set_color(flesh_colour)
			for (var/obj/item/stack/tile/grass/NG in user.loc)
				if(G == NG)
					continue
				if(NG.get_amount() >= NG.max_amount)
					continue
				NG.attackby(G, user)
			to_chat(user, "You add the newly-formed grass to the stack. It now contains [G.get_amount()] tiles.")
		consume(src, user)
		return OP_OK

	if(seed().kitchen_tag == PLANT_CARPET)
		user.show_message(span_notice("You shape some carpet squares out of \the [src] fibers!"), 1)
		for(var/i=0,i<2,i++)
			var/obj/item/stack/tile/carpet/G = new (user.loc)
			for (var/obj/item/stack/tile/carpet/NG in user.loc)
				if(G == NG)
					continue
				if(NG.get_amount() >= NG.max_amount)
					continue
				NG.attackby(G, user)
			to_chat(user, span_filter_notice("You add the newly-formed carpet to the stack. It now contains [G.get_amount()] tiles."))
		consume(src, user)
		return OP_OK

	if(seed().get_trait(TRAIT_SPREAD) > 0)
		to_chat(user, span_notice("You plant the [src.name]."))
		new /obj/machinery/portable_atmospherics/hydroponics/soil/invisible(get_turf(user),src.seed())
		GLOB.seed_planted_shift_roundstat++
		consume(src, user)
		return OP_OK
	return OP_DECLINE

/obj/item/reagent_containers/food/snacks/grown/pickup(mob/user)
	..()
	if(!seed())
		return
	if(seed().get_trait(TRAIT_STINGS))
		var/mob/living/carbon/human/H = user
		if(istype(H) && H.get_equipped_item(SLOT_ID_GLOVES))
			return
		if(!reagents || reagents.total_volume <= 0)
			return
		reagents.remove_any(rand(1,3)) //Todo, make it actually remove the reagents the seed uses.
		var/affected = pick(BP_R_HAND,BP_L_HAND)
		seed().do_thorns(H,src,affected)
		seed().do_sting(H,src,affected)

// Predefined types for placing on the map.

/obj/item/reagent_containers/food/snacks/grown/mushroom/libertycap
	plantname = PLANT_LIBERTYCAP

/obj/item/reagent_containers/food/snacks/grown/ambrosiavulgaris
	plantname = PLANT_AMBROSIA

/obj/item/reagent_containers/food/snacks/fruit_slice
	name = "fruit slice"
	desc = "A slice of some tasty fruit."
	icon = 'icons/obj/hydroponics_misc.dmi'
	icon_state = ""

DECLARE_SHARED_CACHE_EX(fruit_icon, GLOBAL_PROC_REF(build_fruit_icon), SC_NEVER, 1024, 0) //: list(text = /image)

/// Builds a coloured fruit rind/slice overlay; the key keeps the historical rind-colour-only keying.
/proc/build_fruit_icon(fruit_icon, fruit_state, fruit_colour) as /image
	var/image/I = image(fruit_icon, fruit_state)
	I.color = fruit_colour
	return I

CAPABILITIES(/obj/item/reagent_containers/food/snacks/fruit_slice)
	setup(PROC_REF(check_slice_seed), mapload = TRUE)
	setup(PROC_REF(snacks_fruit_slice_setup))
	param(nameof(slice_seed), pos = 1)

/// The seed of the fruit the slice was cut from (its constructor param).
/obj/item/reagent_containers/food/snacks/fruit_slice/var/datum/seed/slice_seed
/// The colours the slice draws: the rind (the fruit's product colour) and the flesh.
/obj/item/reagent_containers/food/snacks/fruit_slice/var/rind_colour //: num|text|null
/obj/item/reagent_containers/food/snacks/fruit_slice/var/flesh_colour //: num|text|null

/// The seed is a constructor param, which keeps_if() cannot read (it is asked before the params apply), so this is a hint-returning hook: a slice with no seed is discarded.
/obj/item/reagent_containers/food/snacks/fruit_slice/proc/check_slice_seed(mapload as num) as num
	if(!istype(slice_seed))
		return INITIALIZE_HINT_QDEL

/obj/item/reagent_containers/food/snacks/fruit_slice/proc/snacks_fruit_slice_setup() as null
	// Need to go through and make a general image caching controller. Todo.
	var/datum/seed/S = slice_seed

	name = "[S.seed_name] slice"
	desc = "A slice of \a [S.seed_name]. Tasty, probably."
	set_drop_sound(SFX_ITEMS_DROP_HERB)
	set_pickup_sound(SFX_ITEMS_PICKUP_HERB)

	set_rind_colour(S.get_trait(TRAIT_PRODUCT_COLOUR))
	set_flesh_colour(S.get_trait(TRAIT_FLESH_COLOUR))
	if(!flesh_colour) set_flesh_colour(rind_colour)

/// The rind and the flesh of the slice, in the colours of the fruit it was cut from.
/obj/item/reagent_containers/food/snacks/fruit_slice/draw(datum/look/look)
	..()
	if(isnull(rind_colour))
		return
	look.overlay(look_cached_image("rind-[rind_colour]", icon, "fruit_rind", rind_colour))
	look.overlay(look_cached_image("slice-[rind_colour]-[flesh_colour]", icon, "fruit_slice", flesh_colour))

/// The seed (PROTO): a registered line, or this holder's own private copy.
/obj/item/reagent_containers/food/snacks/grown/proc/seed() as /datum/seed
	return seed_static
