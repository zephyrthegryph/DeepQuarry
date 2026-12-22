/obj/item/stack/material/wood
	name = MAT_WOOD + " plank"
	icon_state = "sheet-wood"
	default_type = MAT_WOOD
	strict_color_stacking = TRUE
	apply_colour = 1
	no_variants = FALSE

CAPABILITIES(/obj/item/stack/material/wood)
	configure(item_sounds(drop = SFX_ITEMS_DROP_WOODEN, pickup = SFX_ITEMS_PICKUP_WOODEN))

/obj/item/stack/material/wood/sif
	name = MAT_SIFWOOD + " plank"
	color = "#0099cc"
	default_type = MAT_SIFWOOD

/obj/item/stack/material/wood/hard
	name = MAT_HARDWOOD + " plank"
	color = "#42291a"
	default_type = MAT_HARDWOOD

CAPABILITIES(/obj/item/stack/material/wood/hard)
	configure(atom_rules(description_fluff = "Rich, lustrous hardwood, imported from offworld at moderate expense. Mostly used for luxurious furniture, and not very good for weapons or other structures."))

/obj/item/stack/material/wood/birch
	name = MAT_BIRCHWOOD + " plank"
	color = "#f6dec0"
	default_type = MAT_BIRCHWOOD

CAPABILITIES(/obj/item/stack/material/wood/birch)
	configure(atom_rules(description_fluff = "Sturdy hardwood, birch makes for beautiful furniture but also has many secondary applications. It's also an exceptionally good choice for firewood."))

/obj/item/stack/material/wood/pine
	name = MAT_PINEWOOD + " plank"
	color = "#cd9d6f"
	default_type = MAT_PINEWOOD

CAPABILITIES(/obj/item/stack/material/wood/pine)
	configure(atom_rules(description_fluff = "Planks from tall, fast-growing coniferous pine trees, dense and mostly used for construction or furnishings."))

/obj/item/stack/material/wood/oak
	name = MAT_OAKWOOD + " plank"
	color = "#674928"
	default_type = MAT_OAKWOOD

CAPABILITIES(/obj/item/stack/material/wood/oak)
	configure(atom_rules(description_fluff = "A sturdy, fairly common hardwood. A good choice for furnishings and structures. Oak barrels can be used to age alcohol, whilst oakwood chips are often used for smoking meats and cheeses."))

/obj/item/stack/material/wood/acacia
	name = MAT_ACACIAWOOD + " plank"
	color = "#b75e12"
	default_type = MAT_ACACIAWOOD

CAPABILITIES(/obj/item/stack/material/wood/acacia)
	configure(atom_rules(description_fluff = "Vibrant reddish-orange acacia makes a striking statement wherever it's used, and the bark of some acacia species is useful for tanning leather."))

/obj/item/stack/material/wood/redwood
	name = MAT_REDWOOD + " plank"
	color = "#a45a52"
	default_type = MAT_REDWOOD

CAPABILITIES(/obj/item/stack/material/wood/redwood)
	configure(atom_rules(description_fluff = "Blazing orange-red redwood planks. The trees used to make this can grow for centuries, and are often protected. This wood has been sustainably harvested from special tree nurseries, rather than chopping down ancient giants."))

/obj/item/stack/material/log
	name = MAT_LOG
	icon_state = "sheet-log"
	default_type = MAT_LOG
	no_variants = FALSE
	color = "#824B28"
	max_amount = 25
	w_class = ITEMSIZE_HUGE
	var/plank_type = /obj/item/stack/material/wood //: path

/obj/item/stack/material/log/reagents_per_sheet()
	return REAGENTS_PER_LOG

/obj/item/stack/material/log/sif
	name = MAT_SIFLOG
	default_type = MAT_SIFLOG
	color = "#0099cc"
	plank_type = /obj/item/stack/material/wood/sif

/obj/item/stack/material/log/hard
	name = MAT_HARDLOG
	default_type = MAT_HARDLOG
	color = "#6f432a"
	plank_type = /obj/item/stack/material/wood/hard

CAPABILITIES(/obj/item/stack/material/log)
	configure(item_sounds(drop = SFX_ITEMS_DROP_WOODEN, pickup = SFX_ITEMS_PICKUP_WOODEN))
	op("log_cut", item(/obj/item), when(req(PROC_REF(item_cuts))), wait(PROC_REF(cut_time)), then(PROC_REF(cut_planks_done)))

/// The held item has a cutting edge and some force.
/obj/item/stack/material/log/proc/item_cuts(datum/act/op/A) /*returns: path*/
	var/obj/item/W = A.held
	return (read_once(istype(W) && combat_of(W).force > 0 && combat_of(W).sharp && combat_of(W).edge)) ? null : MSG(req_failed)

/// A sharper, stronger blade cuts faster.
/obj/item/stack/material/log/proc/cut_time(datum/act/op/A) as num
	var/obj/item/W = A.held
	return (3 SECONDS / max(combat_of(W).force / 10, 1)) * tooling_of(W).speed

/obj/item/stack/material/log/proc/cut_planks_done(datum/act/op/A) as null
	var/mob/user = A.actor
	var/our_material_name = src.material.name
	if(!use(1))
		return
	to_chat(user, span_notice("You cut up a log into planks."))
	play_sfx(user, SFX_EFFECTS_WOODCUTTING, 0.5)
	var/obj/item/stack/material/wood/existing_wood = null
	for(var/obj/item/stack/material/wood/M in user.loc)
		if(M.material.name == our_material_name)
			existing_wood = M
			break

	var/obj/item/stack/material/wood/new_wood = new plank_type(user.loc, 2)
	if(existing_wood && new_wood.transfer_to(existing_wood))
		to_chat(user, span_notice("You add the newly-formed wood to the stack. It now contains [existing_wood.get_amount()] planks."))


/obj/item/stack/material/stick
	desc = "Wooden sticks."
	name = MAT_WOODEN_STICK
	icon_state = "sheet-stick"
	default_type = MAT_WOODEN_STICK
	strict_color_stacking = TRUE
	apply_colour = 1
	no_variants = FALSE
	pass_color = TRUE
	apply_colour = TRUE

CAPABILITIES(/obj/item/stack/material/stick)
	configure(item_sounds(drop = SFX_ITEMS_DROP_WOODEN, pickup = SFX_ITEMS_PICKUP_WOODEN))

/obj/item/stack/material/stick/reagents_per_sheet()
	return REAGENTS_PER_ROD

/obj/item/stack/material/stick/fivestack
	amount = 5
	color = "#824B28"
