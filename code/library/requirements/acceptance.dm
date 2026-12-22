MSG_DEF_SELF(slot/fits_you, "it fits you")
MSG_DEF_SELF(slot/needs_held, "needs something in hand")
MSG_DEF_SELF(slot/needs_jumpsuit, "you need a jumpsuit first")
MSG_DEF_SELF(slot/needs_both_ears, "it needs both ears free")
MSG_DEF_SELF(slot/nothing_to_attach_to, "you're not wearing anything you can attach it to")
MSG_DEF_SELF(slot/no_backpack, "you have no backpack")
MSG_DEF_SELF(slot/nowhere, "there's nowhere to put it")
MSG_DEF_SELF(slot/needs_suit, "you need a suit first")

// Native ordered acceptance requirements and their actual state dependencies.
// Requirement results are null to allow or the exact refusal reason.
/datum/entry/part/req/acceptance_leaf/holds(datum/act/op/A)
	return isnull(acceptance_reason(A))

/datum/entry/part/req/acceptance_leaf/refusal(datum/act/op/A)
	if(!isnull(arg_value("because")))
		return ..()
	return acceptance_reason(A)

/datum/entry/part/req/acceptance_leaf/proc/acceptance_reason(datum/act/op/A) /*returns: text|path|/datum/msg/instance*/
	return /datum/msg/req_failed

/proc/req_type(types, exclude = FALSE as num, because /*: text|path */ = null, fails = null as num) as /datum/entry/part
	var/list/paths = ispath(types) ? list(types) : types
	if(!islist(paths))
		CRASH("acceptance type must be a path or list of paths")
	for(var/path in paths)
		if(!ispath(path))
			CRASH("acceptance type list contains a non-type path")
	return req_fails_wrap(part_make(/datum/entry/part/req/acceptance_leaf/type, list("types" = paths.Copy(), "exclude" = exclude, "because" = because)), fails)

/datum/entry/part/req/acceptance_leaf/type
	fails = FAILS_HIDDEN // which kind of thing it is, not its state

/datum/entry/part/req/acceptance_leaf/type/acceptance_reason(datum/act/op/A)
	var/fits = FALSE
	if(A?.target)
		for(var/type in src.args["types"])
			if(istype(A.target, type))
				fits = TRUE
				break
	if(fits != !!src.args["exclude"])
		return null
	return src.args["exclude"] ? "not that kind of thing" : "only takes certain things"

/proc/fits(list/bodytypes, exclude = FALSE as num, because = null, negate = FALSE as num, fails = null as num) as /datum/entry/part
	if(!islist(bodytypes))
		CRASH("fits requires an explicit list of bodytype names")
	var/list/names = bodytypes.Copy()
	return req_fails_wrap(part_make(/datum/entry/part/req/acceptance_leaf/fit, list("bodytypes" = names, "exclude" = exclude, "because" = because, "negate" = negate)), fails)

/datum/entry/part/req/acceptance_leaf/fit/acceptance_reason(datum/act/op/A)
	var/mob/living/carbon/human/H = A?.wearer
	var/obj/item/I = A?.target
	var/list/names = src.args["bodytypes"]
	var/exclude = src.args["exclude"]
	var/fits = TRUE
	var/bodytype = "your body"
	if(istype(H) && istype(I) && H.species)
		bodytype = H.species.get_bodytype(H)
		fits = fits_bodytype(names, exclude, bodytype, I.sprite_sheets)
	if(fits != !!src.args["negate"])
		return null
	if(src.args["negate"])
		return MSG(slot/fits_you)
	if(exclude)
		return msg_reason("it doesn't fit a [bodytype]")
	if(length(names) > 3)
		return msg_reason("it isn't made for a [bodytype]")
	return msg_reason("it only fits [english_list(names, and_text = " or ")]")

// Size requirements carry an explicit numeric size-class unit.
/proc/req_max_size(size as num, unit as text, because /*: text|path */ = null, fails = null as num) as /datum/entry/part
	var/datum/property_def/D = property_registry().defs[PROP_SIZE_CLASS]
	if(!D || D.kind != PROP_KIND_MEASURE || unit != D.unit || !isnum(size))
		CRASH("acceptance size limit must use the size-class property's numeric unit")
	return req_fails_wrap(part_make(/datum/entry/part/req/acceptance_leaf/max_size, list("max_size" = size, "unit" = unit, "because" = because)), fails)

/datum/entry/part/req/acceptance_leaf/max_size
/datum/entry/part/req/acceptance_leaf/max_size/acceptance_reason(datum/act/op/A)
	if(!A?.target)
		return MSG(slot/needs_held)
	var/current = property_of(A.target, PROP_SIZE_CLASS)
	if(isnull(current))
		var/datum/property_def/D = property_registry().defs[PROP_SIZE_CLASS]
		return msg_reason("[lowertext(D.name || D.id)] unknown")
	if(current <= src.args["max_size"])
		return null
	return msg_reason("too big: [format_measure(current, PROP_UNIT_SIZE_CLASS)] > [format_measure(src.args["max_size"], PROP_UNIT_SIZE_CLASS)]")

/proc/req_tag(tag_id as text, exclude = FALSE as num, because /*: text|path */ = null, fails = null as num) as /datum/entry/part
	return req_fails_wrap(part_make(/datum/entry/part/req/acceptance_leaf/property_tag, list("tag" = tag_id, "exclude" = exclude, "because" = because)), fails)

/datum/entry/part/req/acceptance_leaf/property_tag
/datum/entry/part/req/acceptance_leaf/property_tag/acceptance_reason(datum/act/op/A)
	var/has_tag = A?.target && datum_has_tag(A.target, src.args["tag"])
	if(has_tag != !!src.args["exclude"])
		return null
	var/datum/property_def/D = property_registry().defs[src.args["tag"]]
	var/adjective = D.adjective || lowertext(D.name || D.id)
	return msg_reason(src.args["exclude"] ? "must not be [adjective]" : "must be [adjective]")

/datum/entry/part/req/acceptance_leaf/has_uniform/acceptance_reason(datum/act/op/A)
	var/mob/living/carbon/human/H = A?.wearer
	if(!ishuman(H) || H.get_equipped_item(SLOT_ID_UNIFORM) || !(SLOT_ID_UNIFORM in equip_slots_of(H)))
		return null
	return MSG(slot/needs_jumpsuit)


/datum/entry/part/req/acceptance_leaf/glove_layering/acceptance_reason(datum/act/op/A)
	var/mob/living/carbon/human/H = A?.wearer
	var/obj/item/I = A?.target
	if(!ishuman(H) || !istype(I, /obj/item/clothing/gloves))
		return null
	var/obj/item/clothing/gloves/new_gloves = I
	if(istype(H.get_equipped_item(SLOT_ID_GLOVES), /obj/item/clothing/accessory))
		var/obj/item/clothing/accessory/ring = H.get_equipped_item(SLOT_ID_GLOVES)
		if(ring.glove_level >= new_gloves.glove_level)
			return msg_reason("\the [ring] is in the way")
	else if(istype(H.get_equipped_item(SLOT_ID_GLOVES), /obj/item/clothing/gloves))
		var/obj/item/clothing/gloves/worn = H.get_equipped_item(SLOT_ID_GLOVES)
		if(worn.glove_level >= new_gloves.glove_level || worn.overgloves)
			return msg_reason("\the [worn] are in the way")
	return null


/datum/entry/part/req/acceptance_leaf/left_ear_free/acceptance_reason(datum/act/op/A)
	var/mob/living/carbon/human/H = A?.wearer
	return (ishuman(H) && H.get_equipped_item(SLOT_ID_EAR_L)) ? MSG(slot/needs_both_ears) : null


/datum/entry/part/req/acceptance_leaf/right_ear_free/acceptance_reason(datum/act/op/A)
	var/mob/living/carbon/human/H = A?.wearer
	return (ishuman(H) && H.get_equipped_item(SLOT_ID_EAR_R)) ? MSG(slot/needs_both_ears) : null


/datum/entry/part/req/acceptance_leaf/accessory_attachable/acceptance_reason(datum/act/op/A)
	var/mob/living/carbon/human/H = A?.wearer
	var/obj/item/I = A?.target
	if(ishuman(H))
		for(var/obj/item/clothing/W in H.get_worn_clothing())
			if(isnull(W.accessory_refusal(I)))
				return null
	return MSG(slot/nothing_to_attach_to)


/datum/entry/part/req/acceptance_leaf/backpack_takes/acceptance_reason(datum/act/op/A)
	var/mob/living/carbon/human/H = A?.wearer
	var/obj/item/I = A?.target
	var/obj/item/storage/backpack/B = ishuman(H) ? H.get_equipped_item(SLOT_ID_BACK) : null
	if(!istype(B))
		return MSG(slot/no_backpack)
	return ledger_refusal(I, B, CONTAINER_SLOT_STORAGE, H)

/datum/entry/part/req/acceptance_leaf/suit_storage_takes/acceptance_reason(datum/act/op/A)
	var/mob/living/carbon/human/H = A?.wearer
	var/obj/item/I = A?.target
	if(!istype(H))
		return MSG(slot/nowhere)
	var/obj/item/suit = H.get_equipped_item(SLOT_ID_SUIT)
	if(!suit)
		return MSG(slot/needs_suit)
	// Engine must distinguish absent/cleared channel from a declared unconstrained channel.
	if(!constraint_present(suit, CONSTRAINT_SUIT_STORAGE))
		return msg_reason("\the [suit] has no suit storage")
	if(istype(I, /obj/item/pda) || istype(I, /obj/item/pen))
		return null
	return constraint_refusal(suit, CONSTRAINT_SUIT_STORAGE, I, H, A.mover)

/proc/req_has_uniform(because /*: text|path */ = null, fails = null as num) as /datum/entry/part
	return req_fails_wrap(part_make(/datum/entry/part/req/acceptance_leaf/has_uniform, list("because" = because)), fails)

/proc/req_glove_layering(because /*: text|path */ = null, fails = null as num) as /datum/entry/part
	return req_fails_wrap(part_make(/datum/entry/part/req/acceptance_leaf/glove_layering, list("because" = because)), fails)

/proc/req_left_ear_free(because /*: text|path */ = null, fails = null as num) as /datum/entry/part
	return req_fails_wrap(part_make(/datum/entry/part/req/acceptance_leaf/left_ear_free, list("because" = because)), fails)

/proc/req_right_ear_free(because /*: text|path */ = null, fails = null as num) as /datum/entry/part
	return req_fails_wrap(part_make(/datum/entry/part/req/acceptance_leaf/right_ear_free, list("because" = because)), fails)

/proc/req_accessory_attachable(because /*: text|path */ = null, fails = null as num) as /datum/entry/part
	return req_fails_wrap(part_make(/datum/entry/part/req/acceptance_leaf/accessory_attachable, list("because" = because)), fails)

/proc/req_backpack_takes(because /*: text|path */ = null, fails = null as num) as /datum/entry/part
	return req_fails_wrap(part_make(/datum/entry/part/req/acceptance_leaf/backpack_takes, list("because" = because)), fails)

/proc/req_suit_storage_takes(because /*: text|path */ = null, fails = null as num) as /datum/entry/part
	return req_fails_wrap(part_make(/datum/entry/part/req/acceptance_leaf/suit_storage_takes, list("because" = because)), fails)

// Resolve only actual registered provider contracts, including contributors.
/proc/acceptance_property_read_keys(datum/thing, property as text) as /list /*returns: list(list(/obj/item|text)|list(/obj|text))*/
	return property_registry().read_keys(thing, property)

/datum/entry/part/req/acceptance_leaf/type/read_keys(datum/act/op/A)
	return null
/datum/entry/part/req/acceptance_leaf/max_size/read_keys(datum/act/op/A)
	return acceptance_property_read_keys(A?.target, PROP_SIZE_CLASS)
/datum/entry/part/req/acceptance_leaf/property_tag/read_keys(datum/act/op/A)
	return acceptance_property_read_keys(A?.target, src.args["tag"])

/proc/acceptance_species_read_keys(mob/living/carbon/human/H) as /list /*returns: list(tuple(/datum, text))*/
	. = list()
	if(!istype(H))
		return
	. += list(list(H, nameof(H.species)))
	if(H.species)
		. += H.species.acceptance_bodytype_reads(H)

/datum/entry/part/req/acceptance_leaf/fit/read_keys(datum/act/op/A)
	. = acceptance_species_read_keys(A?.wearer)
	var/datum/act_target = A?.target
	if(istype(act_target, /obj/item))
		var/obj/item/I = act_target
		. += list(list(I, nameof(I.sprite_sheets)))

/proc/acceptance_wearer_slot_reads(mob/wearer) as /list /*returns: list(list(/mob|text))*/
	return wearer ? list(list(wearer, SLOT_OCCUPANCY_KEY)) : list()

/datum/entry/part/req/acceptance_leaf/has_uniform/read_keys(datum/act/op/A)
	var/mob/living/carbon/human/H = A?.wearer
	. = acceptance_wearer_slot_reads(H)
	if(!istype(H))
		return
	. += list(list(H, nameof(H.species)))
	var/datum/species/S = H.species
	if(!S)
		return
	. += list(list(S, nameof(S.hud)))
	var/datum/hud_data/HUD = S.hud
	if(HUD)
		. += list(list(HUD, nameof(HUD.equip_slots)))

/datum/entry/part/req/acceptance_leaf/glove_layering/read_keys(datum/act/op/A)
	var/mob/living/carbon/human/H = A?.wearer
	. = acceptance_wearer_slot_reads(H)
	var/datum/act_target = A?.target
	if(istype(act_target, /obj/item/clothing/gloves))
		var/obj/item/clothing/gloves/new_gloves = act_target
		. += list(list(new_gloves, nameof(new_gloves.glove_level)))
	if(!istype(H))
		return
	var/obj/item/worn = H.get_equipped_item(SLOT_ID_GLOVES)
	if(istype(worn, /obj/item/clothing/accessory))
		var/obj/item/clothing/accessory/ring = worn
		. += list(list(ring, nameof(ring.glove_level)))
	if(istype(worn, /obj/item/clothing/gloves))
		var/obj/item/clothing/gloves/G = worn
		. += list(list(G, nameof(G.glove_level)), list(G, nameof(G.overgloves)))

/datum/entry/part/req/acceptance_leaf/left_ear_free/read_keys(datum/act/op/A)
	return acceptance_wearer_slot_reads(A?.wearer)
/datum/entry/part/req/acceptance_leaf/right_ear_free/read_keys(datum/act/op/A)
	return acceptance_wearer_slot_reads(A?.wearer)

/datum/entry/part/req/acceptance_leaf/accessory_attachable/read_keys(datum/act/op/A)
	var/mob/living/carbon/human/H = A?.wearer
	. = acceptance_wearer_slot_reads(H)
	var/datum/act_target = A?.target
	if(istype(act_target, /obj/item/clothing/accessory))
		var/obj/item/clothing/accessory/incoming = act_target
		. += list(list(incoming, nameof(incoming.slot)))
	if(!istype(H))
		return
	for(var/obj/item/clothing/W in H.get_worn_clothing())
		// Base owns_many exists in integrated_electronics/assemblies/clothing.dm:49.
		. += list(list(W, nameof(W.accessories)), list(W, nameof(W.valid_accessory_slots)), list(W, nameof(W.restricted_accessory_slots)))
		for(var/obj/item/clothing/accessory/attached in W.accessories)
			. += list(list(attached, nameof(attached.slot)))

/datum/entry/part/req/acceptance_leaf/suit_storage_takes/read_keys(datum/act/op/A)
	var/mob/living/carbon/human/H = A?.wearer
	. = acceptance_wearer_slot_reads(H)
	var/obj/item/I = A?.target
	if(!istype(H))
		return
	var/obj/item/suit = H.get_equipped_item(SLOT_ID_SUIT)
	if(suit)
		. += suit.acceptance_override_reads()
		. += constraint_read_keys(suit, CONSTRAINT_SUIT_STORAGE, I, H, A.mover)

// Backpack read_keys supplied by pure admission worker, never legacy ACT_ATTEMPT.

/datum/entry/part/req/acceptance_leaf/backpack_takes/read_keys(datum/act/op/A)
	var/mob/living/carbon/human/H = A.wearer
	var/obj/item/I = A.target
	. = acceptance_wearer_slot_reads(H)
	if(!istype(H))
		return
	var/obj/item/equipped_item = H.get_equipped_item(SLOT_ID_BACK)
	if(istype(equipped_item, /obj/item/storage/backpack))
		var/obj/item/storage/backpack/B = equipped_item
		. += ledger_read_keys(I, B, CONTAINER_SLOT_STORAGE, H)

/datum/entry/part/req/acceptance_leaf/proc/suit_clearance_reads(datum/act/op/A) as /list /*returns: list(list(/mob/living/carbon/human|text)|list(/obj/item/clothing/accessory|text)|list(/obj/item|text))*/
	. = list()
	var/mob/wearing_mob = A.wearer
	if(!istype(wearing_mob, /mob/living/carbon/human))
		return
	var/mob/living/carbon/human/H = wearing_mob
	. += list(list(H, SLOT_OCCUPANCY_KEY))
	var/obj/item/suit = H.get_equipped_item(SLOT_ID_SUIT)
	if(!suit)
		return
	. += list(list(suit, ITEM_WORN_KEY), list(suit, SLOT_OCCUPANCY_KEY))
	// The actual clearance callbacks iterate suit contents, not the accessories
	// lookup list; contents ledger covers physical insertion and removal.
	for(var/obj/item/clothing/accessory/W in suit)
		. += list(list(W, ITEM_WORN_KEY))



/// Whether clothing restricted to `bodytypes` fits `bodytype`. Custom-fitted
/// Vox, Werebeast and Teshari clothing fits only them, and Teshari and
/// Werebeasts need their own sprites for anything restricted.
/proc/fits_bodytype(list/bodytypes, exclusive, bodytype as text, list/sprite_sheets /*: list(text = /file) */) as num
	if(exclusive)
		return !(bodytype in bodytypes)
	if(bodytype in bodytypes)
		return TRUE
	if(((SPECIES_VOX in bodytypes) && bodytype != SPECIES_VOX) || ((SPECIES_WEREBEAST in bodytypes) && bodytype != SPECIES_WEREBEAST) || ((SPECIES_TESHARI in bodytypes) && bodytype != SPECIES_TESHARI))
		return FALSE
	if((bodytype == SPECIES_TESHARI || bodytype == SPECIES_WEREBEAST) && !LAZYACCESS(sprite_sheets, bodytype))
		return FALSE
	return TRUE

// Named requirements shared by the remaining custom-fit declarations.
/proc/req_wearer_ckey(required_key as text, because /*: text|path */, fails = null as num) as /datum/entry/part
	return req_fails_wrap(part_make(/datum/entry/part/req/acceptance_leaf/wearer_ckey, list("required_key" = required_key, "because" = because)), fails)

/datum/entry/part/req/acceptance_leaf/wearer_ckey
	fails = FAILS_HIDDEN // who wears it

/datum/entry/part/req/acceptance_leaf/wearer_ckey/acceptance_reason(datum/act/op/A)
	return A?.wearer?.ckey == src.args["required_key"] ? null : src.args["because"]

/datum/entry/part/req/acceptance_leaf/wearer_ckey/read_keys(datum/act/op/A)
	return A?.wearer ? list(list(A.wearer, MOB_KEY_CLIENT)) : null

/proc/req_taur_shape(shape /*: path */, because /*: text|path */, fails = null as num) as /datum/entry/part
	return req_fails_wrap(part_make(/datum/entry/part/req/acceptance_leaf/taur_shape, list("shape" = shape, "because" = because)), fails)

/datum/entry/part/req/acceptance_leaf/taur_shape/acceptance_reason(datum/act/op/A)
	var/mob/living/carbon/human/H = A?.wearer
	return istype(H) && istype(H.tail_style, src.args["shape"]) ? null : src.args["because"]

/datum/entry/part/req/acceptance_leaf/taur_shape/read_keys(datum/act/op/A)
	var/mob/living/carbon/human/H = A?.wearer
	return istype(H) ? list(list(H, nameof(H.tail_style))) : null
