////////////////////////////////
//// Mind/body data storage system
//// for the resleeving tech
////////////////////////////////


/////// Mind-backup record ///////
/datum/transhuman/mind_record
	//User visible
	var/mindname = "!!ERROR!!" as text

	//0: Normal, 1: Might be dead, 2: Definitely dead, show on console
	var/dead_state = 0 as num
	var/last_update = 0 as num
	var/last_notification = 0 as num
	var/do_notify = TRUE as num

	//Backend
	var/ckey = "" as text
	var/id_gender = MALE
	var/datum/mind/mind_ref
	var/cryo_at = 0 as num
	var/nif_path //: path|null
	var/nif_durability as num|null
	var/list/nif_software //: list(path)
	var/list/nif_savedata = list() /* ALLOW(instance_list): d: per mind record, passed to the new NIF as its save data */ //: record(examine_msg = text|null, commlink_name = text|null, ui_theme = text|null, * = json)

	var/one_time = FALSE as num


/datum/transhuman/mind_record/New(datum/mind/mind, mob/living/carbon/human/M, add_to_db = TRUE as num, one_time = FALSE as num, database_key)
	ASSERT(mind)

	src.one_time = one_time

	//The mind!
	rel_set(src, nameof(mind_ref), mind)
	mindname = text_or_null(mind.name)
	ckey = ckey(mind.key)

	cryo_at = 0

	//Mental stuff the game doesn't keep mentally
	if(istype(M) || istype(M,/mob/living/carbon/brain/caught_soul))
		id_gender = text_or_null(M.identifying_gender)
		if(M.nif)
			nif_path = M.nif.type
			nif_durability = M.nif.durability
			var/list/nifsofts /*: list(path) */ = list()
			for(var/N in M.nif.nifsofts)
				if(N)
					var/datum/nifsoft/nifsoft = N
					nifsofts += nifsoft.type
			nif_software = nifsofts
			nif_savedata = M.nif.save_data.Copy()

	STAMP(src, last_update, CLOCK_WORLD)

	if(add_to_db)
		SStranscore.add_backup(src, database_key = database_key)

/// The character this record restores: name, flavour text, languages, OOC
/// notes and persistent traits all come from the mind's identity (by
/// reference), never from a body record.
/datum/transhuman/mind_record/proc/get_identity() as /datum/character_identity
	return mind_ref?.get_identity()

/////// Body Record ///////
// A body record holds the BODY only: species, appearance, DNA (UI/SE blocks),
// markings, size, limbs and organs. Everything about the character (name,
// flavour text, languages, OOC notes, persistent traits) lives in the
// /datum/character_identity the mind carries, and reaches a printed sleeve
// when a mind is transferred into it (bind_identity()).
/datum/transhuman/body_record
	var/datum/dna2/record/mydna

	//These may or may not be set, mostly irrelevant since it's just a body record.
	var/ckey as text|null
	var/locked as num|null
	var/changeling_locked as num|null
	var/client/client_ref
	var/datum/mind/mind_ref
	var/synthetic as num|null
	var/speciesname //: text|null
	var/bodygender //: text|null
	var/list/limb_data //: list(text = num|text)
	var/list/organ_data //: list(text = num)
	var/toocomplex //: num|null
	var/sizemult as num|null
	var/weight //: num min WEIGHT_MIN max WEIGHT_MAX default DEFAULT_MOB_WEIGHT
	var/aflags as num|null
	var/breath_type = GAS_O2 as text


CAPABILITIES(/datum/transhuman/body_record)
	per_type(nameof(organ_data), PROC_REF(build_organ_data), copy_on_write = TRUE)
	per_type(nameof(limb_data), PROC_REF(build_limb_data), copy_on_write = TRUE)
	owns_one(nameof(mydna), /datum/dna2/record)
	ref_one(nameof(mind_ref))

/datum/transhuman/body_record/New(copyfrom, add_to_db = 0 as num, ckeylock = 0 as num)
	..()
	if(istype(copyfrom, /datum/transhuman/body_record))
		init_from_br(copyfrom)
	else if(ishuman(copyfrom))
		init_from_mob(copyfrom, add_to_db, ckeylock)


// Records ask for a hard delete: there is no easy way to clear references to this in REGISTRY_MEMBERS(REGISTRY_MACHINES) etc.
/datum/transhuman/body_record
	destroy_hint = QDEL_HINT_HARDDEL

// mydna (and its dna) are owned: teardown deletes them.
/datum/transhuman/body_record/on_destroy(force as num)
	clear_limb_data()
	clear_organ_data()
	..()

/datum/transhuman/body_record/proc/init_from_mob(mob/living/carbon/human/M, add_to_db = 0 as num, ckeylock = 0 as num, database_key as text) as null
	ASSERT(!QDELETED(M))
	ASSERT(istype(M))

	//Person OOCly doesn't want people impersonating them
	set_locked(ckeylock)

	//The mob is a changeling, don't allow anyone to possess them. Not using locked as locked gives OOC notices.
	if(is_changeling(M))
		changeling_locked = TRUE

	var/datum/species/S = GLOB.all_species["[M.dna.species]"]
	if(S)
		// Force ckey locking if species is whitelisted
		if((S.spawn_flags & SPECIES_IS_WHITELISTED) || (S.spawn_flags & SPECIES_IS_RESTRICTED))
			set_locked(TRUE)

	//General stuff about them
	set_synthetic(HAS_SYNTHETIC_BIOLOGY(M))
	set_speciesname(M.bio.custom_species ? M.bio.custom_species : null)
	set_bodygender(M.gender)
	sizemult = M.size_multiplier
	weight = STATE_GET(M, bodyweight, weight)
	aflags = M.appearance_flags
	breath_type = M.species.breath_type

	//Probably should
	M.dna.check_integrity()

	//The DNA2 stuff
	rel_set(src, nameof(mydna), new /datum/dna2/record ())
	own_clear(mydna, nameof(mydna.dna), OWN_DELETE)
	rel_set(mydna, nameof(mydna.dna), M.dna.Clone())
	mydna.ckey = M.ckey
	mydna.id = copytext(md5(M.real_name), 2, 6)
	mydna.name = text_or_null(M.dna.real_name)
	mydna.types = DNA2_BUF_UI|DNA2_BUF_UE|DNA2_BUF_SE

	//My stuff
	client_ref = M.client
	ckey = M.ckey
	rel_set(src, nameof(mind_ref), M.mind)

	//External organ status. 0:gone, 1:normal, "string":manufacturer
	for(var/limb in limb_data)
		var/obj/item/organ/external/O = M.organs_by_name[limb]

		//Missing limb.
		if(!O)
			set_limb_data_at(limb, 0)

		//Has model set, is pros.
		else if(O.model)
			set_limb_data_at(limb, O.model)

		//Nothing special, present and normal.
		else
			set_limb_data_at(limb, 1)

	//Internal organ status
	for(var/org in organ_data)
		var/obj/item/organ/I = M.organ_in(org)

		//Who knows? Missing lungs maybe on synths, etc.
		if(!I)
			continue

		//This needs special handling because brains never think they are 'robotic', even posibrains
		if(org == O_BRAIN)
			switch(I.type)
				if(/obj/item/organ/internal/mmi_holder) //Assisted
					set_organ_data_at(org, 1)
				if(/obj/item/organ/internal/mmi_holder/posibrain) //Mechanical
					set_organ_data_at(org, 2)
				if(/obj/item/organ/internal/mmi_holder/robot) //Digital
					set_organ_data_at(org, 3)
				else //Anything else just give a brain to
					set_organ_data_at(org, 0)
			continue

		//Just set the data to this. 0:normal, 1:assisted, 2:mechanical, 3:digital
		set_organ_data_at(org, I.robotic)

	if(add_to_db)
		SStranscore.add_body(src, database_key = database_key)

/**
 * Make a deep copy of this record so it can be saved on a disk without modifications
 * to the original affecting the copy.
 * Just to be clear, this has nothing to do do with acutal biological cloning, body printing, resleeving,
 * or anything like that! This is the computer science concept of "cloning" a data structure!
 */
/datum/transhuman/body_record/proc/init_from_br(datum/transhuman/body_record/orig) as null
	ASSERT(!QDELETED(orig))
	ASSERT(istype(orig))
	for(var/A in vars)
		switch(A)
			if(BLACKLISTED_COPY_VARS)
				continue
			if("mydna")
				rel_set(src, nameof(mydna), orig.mydna.copy())
				continue
			if("mind_ref")
				rel_set(src, nameof(mind_ref), orig.mind_ref) // a relation view: never a raw copy
				continue
		if(islist(get_var_by_name(A)))
			var/list/L = orig.get_var_by_name(A)
			set_var_by_name(A, L.Copy())
			continue
		set_var_by_name(A, orig.get_var_by_name(A))

/**
 * Spawning a body was once left entirely up to the machine doing it, but bodies are massivley complex
 * objects, and doing it this way lead to huge amounts of copypasted code to do the same thing.
 * If you want to spawn a body from a BR, please use these...
 */

/// The core of resleeving, creates a mob based on the current record
/datum/transhuman/body_record/proc/produce_human_mob(location, is_synthfab as num, force_unlock as num, backup_name as text) as /mob/living/carbon/human
	// These are broken up into steps, otherwise the proc gets massive and hard to read.
	var/mob/living/carbon/human/H = internal_producebody(location,backup_name)
	internal_producebody_handlesleevelock(H,force_unlock)
	internal_producebody_updatelimbandorgans(H,is_synthfab)
	internal_producebody_updatednastate(H,is_synthfab)
	internal_producebody_misc(H)
	return H

/// Creates a human mob with the correct species, name, and a stable state.
/datum/transhuman/body_record/proc/internal_producebody(location,backup_name as text) as /mob/living/carbon/human
	SHOULD_NOT_OVERRIDE(TRUE)
	PRIVATE_PROC(TRUE)

	var/mob/living/carbon/human/H = new /mob/living/carbon/human(location, mydna.dna.species)
	if(!mydna.dna.real_name)
		mydna.dna.set_real_name(backup_name)
	H.set_real_name(mydna.dna.real_name)
	H.name = H.real_name
	STATE_SET(H, mob_misc, suiciding, 0)
	H.set_losebreath(0)
	rel_clear(H, nameof(H.mind))

	return H

/// Sets the new body's sleevelock status, to prevent impersonation by transfering an incorrect mind.
/datum/transhuman/body_record/proc/internal_producebody_handlesleevelock(mob/living/carbon/human/H,force_unlock as num) as null
	SHOULD_NOT_OVERRIDE(TRUE)
	PRIVATE_PROC(TRUE)
	if(locked && !force_unlock)
		if(ckey)
			STATE_SET(H, human_misc, resleeve_lock, ckey)
		else
			// Ensure even body scans without an attached ckey respect locking
			STATE_SET(H, human_misc, resleeve_lock, "@badckey")

/// Either converts limbs to robotics or prosthetic states, or removes them entirely based off record.
/datum/transhuman/body_record/proc/internal_producebody_updatelimbandorgans(mob/living/carbon/human/H,is_synthfab as num) as null
	SHOULD_NOT_OVERRIDE(TRUE)
	PRIVATE_PROC(TRUE)

	//Fix the external organs
	for(var/part in limb_data)
		var/status = limb_data[part]
		if(status == null) continue //Species doesn't have limb? Child of amputated limb?

		var/obj/item/organ/external/O = H.organs_by_name[part]
		if(!O) continue //Not an organ. Perhaps another amputation removed it already.

		if(status == 1) //Normal limbs
			continue
		else if(status == 0) //Missing limbs
			O.remove_rejuv()
		else if(status) //Anything else is a manufacturer
			if(!is_synthfab)
				O.remove_rejuv() //Don't robotize them, leave them removed so robotics can attach a part.
			else
				O.robotize(status)

	//Then the internal organs
	for(var/part in organ_data)
		var/status = organ_data[part]
		if(status == null) continue //Species doesn't have organ? Child of missing part?

		var/obj/item/organ/I = H.organ_in(part)
		if(!I) continue//Not an organ. Perhaps external conversion changed it already?

		if(status == 0) //Normal organ
			continue
		else if(status == 1) //Assisted organ
			I.mechassist()
		else if(status == 2) //Mechanical organ
			I.robotize()
		else if(status == 3) //Digital organ
			I.digitize()

/// Transfers dna data to mob, and reinits traits and appearance from it.
/// Persistent traits are the character's: they arrive with the mind.
/datum/transhuman/body_record/proc/internal_producebody_updatednastate(mob/living/carbon/human/H,is_synthfab as num) as null
	SHOULD_NOT_OVERRIDE(TRUE)
	PRIVATE_PROC(TRUE)

	//Apply DNA from record
	if(!mydna.dna) // This case should never happen, but copied from clone pod... Who knows with this codebase.
		rel_set(mydna, nameof(mydna.dna), new /datum/dna())
	own_clear(H, nameof(H.dna), OWN_DELETE)
	rel_set(H, nameof(H.dna), mydna.dna.Clone())
	STATE_SET(H, human_misc, original_player, ckey)

	//Update appearance, remake icons
	H.UpdateAppearance()
	H.sync_dna_traits(FALSE) // Traitgenes Sync traits to genetics if needed
	H.sync_organ_dna()
	H.initialize_vessel()

/datum/transhuman/body_record/proc/internal_producebody_misc(mob/living/carbon/human/H) as null
	SHOULD_NOT_OVERRIDE(TRUE)
	PRIVATE_PROC(TRUE)
	H.resize(sizemult, FALSE)
	H.set_appearance_flags(aflags)
	STATE_SET(H, bodyweight, weight, weight)
	if(speciesname)
		H.bio.custom_species = speciesname

/**
 * Specialty revival procs. Uses the BR for data, but needs to handle some weird logic for xenochi/slimes
 */
/datum/transhuman/body_record/proc/revive_xenochimera(mob/living/carbon/human/H,heal_robot_limbs as num,from_save_slot /*: /client|num */) as /mob/living/carbon/human
	// Boy this one is complex, but what do we expect when trying to heal damage and organ loss in this game!
	if(!H || QDELETED(H)) // Someone, somewhere, will call this without any safety. I feel it in my bones cappin'
		return

	// Don't unlock unwilling xenochi!
	internal_producebody_handlesleevelock(H,FALSE)

	// Reset our organs/limbs. The rebuilt body starts with a clean slate: drop
	// every affliction first so none stay pointed at the organs being replaced.
	H.body?.clear_afflictions()
	H.species.create_organs(H)
	internal_producebody_updatelimbandorgans(H, heal_robot_limbs)

	//Don't boot out anyone already in the mob.
	if(!H.client || !H.key)
		// A loose brain that hosts this body's character goes home.
		for (var/obj/item/organ/internal/brain/CH in REGISTRY_MEMBERS(REGISTRY_BRAIN_ORGANS))
			var/datum/mind_host/host = get_mind_host(CH)
			var/datum/mind/brain_mind = host?.hosted_mind()
			if(brain_mind && brain_mind.get_identity() == H.identity())
				host.release_mind(H, "regrown body reclaimed its brain")
				spent(CH, H)
				break

	// Traitgenes Disable all traits currently active, before species.produceCopy() applies them during updatednastate(). Relevant here as genetraits may not match prior dna!
	for(var/datum/gene/trait/gene in GLOB.dna_genes)
		if(gene.name in STATE_GET(H, mob_misc, active_genes))
			gene.deactivate(H)
			gene.mark_active(H, FALSE)

	internal_producebody_updatednastate(H,FALSE)
	internal_producebody_misc(H)

	// Begin actual REVIVIAL. Do NOT use revive(). That uses client prefs and allows save hacking.
	H.revival_healing_action()

	// Update record from vanity copy of slot if needed
	if(from_save_slot)
		H.client.prefs.vanity_copy_to(H,FALSE,TRUE,TRUE,FALSE,TRUE)
		for(var/category in H.all_underwear) // No undies
			H.set_hide_underwear_at(category, TRUE)
		H.underwear_edited()

	return H

CAPABILITIES(/datum/transhuman/mind_record)
	ref_one(nameof(mind_ref))

/datum/transhuman/body_record/proc/build_organ_data() as /list /*returns: list(text)*/
	return list(O_HEART, O_EYES, O_LUNGS, O_BRAIN)

/datum/transhuman/body_record/proc/build_limb_data() as /list /*returns: list(text)*/
	return list(BP_HEAD, BP_L_HAND, BP_R_HAND, BP_L_ARM, BP_R_ARM, BP_L_FOOT, BP_R_FOOT, BP_L_LEG, BP_R_LEG, BP_GROIN, BP_TORSO)
