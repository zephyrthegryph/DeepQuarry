
/obj/item/blobcore_chunk
	name = "core chunk"
	desc = "The remains of some strange life-form. It smells awful."
	icon = 'icons/mob/blob.dmi'
	icon_state = "blobcore"
	flags = OPENCONTAINER
	var/datum/blob_type/blob_type	// The blob type this dropped from.

	var/active_ability_cooldown = 20 SECONDS as num
	COOLDOWN_DECLARE(active_use_cooldown)

	var/should_tick = TRUE as num	// Incase it's a toggle. The passive every() runs while it is set.

	var/passive_ability_cooldown = 5 SECONDS as num
	COOLDOWN_DECLARE(passive_use_cooldown)

	var/can_genesis = TRUE as num	// Can the core chunk be used to grow a new blob?



CAPABILITIES(/obj/item/blobcore_chunk)
	configure(item_sounds(drop = SFX_EFFECTS_SLIME_SQUISH))
	every(2 SECONDS, then(PROC_REF(chunk_passive_step)), when = nameof(should_tick))
	reagents(120)
	owns_one(nameof(blob_type), /datum/blob_type)
	param(nameof(parent_blob_type), pos = 1, apply = PROC_REF(setup_blobtype), keep = FALSE)
	op("self", in_hand(), label("Use"), then(PROC_REF(interaction_self)))
	op("alt", hand(), ungated(), gesture(GESTURE_ALT), label("Alternate use"), then(PROC_REF(interaction_alt)))
	on_notice(/datum/notice/transformed/blob_revival, then(PROC_REF(revival_reacted)))
	on_notice(/datum/notice/transformed/blob_domination, then(PROC_REF(domination_reacted)))

/obj/item/blobcore_chunk/is_open_container()
	return 1


/// The blob type the chunk comes from (its constructor param, dropped once set up).
/obj/item/blobcore_chunk/var/tmp/datum/blob_type/parent_blob_type

/obj/item/blobcore_chunk/proc/setup_blobtype(datum/blob_type/parentblob = null) as null
	if(!parentblob)
		name = "inert [initial(name)]"

	else
		rel_set(src, nameof(blob_type), new parentblob.type)
		name = "[blob_type.name] [initial(name)]"

	if(blob_type)
		set_color(blob_type.color)

		if(blob_type.chunk_active_type == BLOB_CHUNK_CONSTANT)
			set_should_tick(TRUE)
		else if(blob_type.chunk_active_type == BLOB_CHUNK_TOGGLE)
			set_should_tick(FALSE)

		active_ability_cooldown = blob_type.chunk_active_ability_cooldown
		passive_ability_cooldown = blob_type.chunk_passive_ability_cooldown

		blob_type.chunk_setup(src)

/obj/item/blobcore_chunk/proc/call_chunk_unique(datum/act/notice/A) as null
	SHOULD_NOT_SLEEP(TRUE)
	var/datum/source = A.target
	if(blob_type)
		blob_type.chunk_unique(src, list(source))
	return

/obj/item/blobcore_chunk/proc/get_carrier(atom/target) /*returns: num|/atom*/
	var/atom/A = target ? target.loc : src

	if(isturf(A) || isarea(A))	// Something has gone horribly wrong if the second is true.
		return FALSE	// No mob is carrying us.

	if(!isliving(A))
		A = get_carrier(A)

	return A

/obj/item/blobcore_chunk/blob_act(obj/structure/blob/B)
	if(B.overmind && !blob_type)
		setup_blobtype(B.overmind.blob_type)

	return

/// Old attack_self.
/obj/item/blobcore_chunk/proc/interaction_self(datum/act/op/A) as num
	var/mob/user = A.actor
	if(blob_type && COOLDOWN_FINISHED(src, active_use_cooldown))
		COOLDOWN_START(src, active_use_cooldown, active_ability_cooldown)
		to_chat(user, span_alien("[icon2html(src, user.client)] \The [src] gesticulates."))
		blob_type.on_chunk_use(src, user)
	else
		to_chat(user, span_notice("\The [src] doesn't seem to respond."))
	return TRUE

/// Every 2 s while `should_tick`: the blob type's passive ability, on its own cooldown.
/obj/item/blobcore_chunk/proc/chunk_passive_step(datum/act/A) as null
	if(blob_type && should_tick && COOLDOWN_FINISHED(src, passive_use_cooldown))
		COOLDOWN_START(src, passive_use_cooldown, passive_ability_cooldown)
		blob_type.on_chunk_tick(src)

/// Old click_alt.
/obj/item/blobcore_chunk/proc/interaction_alt(datum/act/op/A) as num
	var/mob/living/carbon/user = A.actor
	if(blob_type && blob_type.chunk_active_type == BLOB_CHUNK_TOGGLE)
		set_should_tick(!should_tick)

		if(should_tick)
			to_chat(user, span_alien("\The [src] shudders with life."))
		else
			to_chat(user, span_alien("\The [src] stills, returning to a death-like state."))
	return TRUE

/obj/item/blobcore_chunk/proc/regen(newfaction = null as text) as num
	if(istype(blob_type))
		if(newfaction)
			blob_type.faction = newfaction

		var/obj/structure/blob/core/NC = new (get_turf(src))
		// The new overmind gets its own instance: this chunk keeps (and deletes) its own.
		var/datum/blob_type/copy = new blob_type.type
		copy.faction = blob_type.faction
		rel_set(NC.overmind, nameof(/mob/observer/blob::blob_type), copy)
		NC.overmind.blob_core().sync_overmind_look() // the core draws the copied type's colour
		return TRUE

	return FALSE

/transformation/chem/instant/blob_reconstitution

CAPABILITIES(/transformation/chem/instant/blob_reconstitution)
	configure(transformation(name = "Hostile Blob Revival", id = "blob_revival", takes = list(reagent(REAGENT_ID_PHORON, 60)), made = 1,
		holds = subject_is(/obj/item/blobcore_chunk),
		notice = /datum/notice/transformed/blob_revival))

/// Phoron revived a chunk: the chunk regrows a hostile blob (blobcore_chunk/revival_reacted()).
/datum/notice/transformed/blob_revival

/// The allied mix revived a chunk: the chunk regrows a neutral blob (blobcore_chunk/domination_reacted()).
/datum/notice/transformed/blob_domination

/// The chunk grows a new blob of `faction` (null: its own) once; a spent chunk only shifts.
/obj/item/blobcore_chunk/proc/genesis(faction = null as text) as null
	if(can_genesis && regen(faction))
		visible_message(span_notice("[src] bubbles, surrounding itself with a rapidly expanding mass of [blob_type.name]!"))
		can_genesis = FALSE
	else
		visible_message(span_warning("[src] shifts strangely, but falls still."))

/obj/item/blobcore_chunk/proc/revival_reacted(datum/act/notice/A) as null
	genesis()

/obj/item/blobcore_chunk/proc/domination_reacted(datum/act/notice/A) as null
	genesis("neutral")

/transformation/chem/instant/blob_reconstitution/domination

CAPABILITIES(/transformation/chem/instant/blob_reconstitution/domination)
	configure(transformation(name = "Allied Blob Revival", id = "blob_friend",
		takes = list(reagent(REAGENT_ID_HYDROPHORON, 40), reagent(REAGENT_ID_PERIDAXON, 20), reagent(REAGENT_ID_MUTAGEN, 20)),
		made = 1, notice = /datum/notice/transformed/blob_domination))

// The chunk owns its own blob type instance (the overmind's is deleted with the overmind).
