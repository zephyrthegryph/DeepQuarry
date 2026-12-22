/**
 * Stuff having to do with inter-round persistence.
 */

// Minds represent IC characters.
// Therefore it is the MIND we actually want to track here to find out
// what "character" a mob is.
// However right now minds don't keep track of what save file & slot they came from.
// So that is what we need to add!  Whenever a mind is initialized from a save file slot,
// we record that so we can save it back when persisting!

/datum/mind
	var/loaded_from_ckey = null as text|null
	var/loaded_from_slot = null as num|null

// Handle people leaving due to round ending.
/**
 * Prep for save: returns a preferences object if we're ready and allowed to save this mob.
 */
/proc/prep_for_persist(mob/persister) as /datum/preferences
	if(!istype(persister))
		stack_trace("Persist (P4P): Given non-mob [persister].")
		return

	// Find out of this mob is a proper mob!
	if (persister.mind && persister.mind.loaded_from_ckey)
		if(ckey(persister.mind.key) != persister.mind.loaded_from_ckey)
			warning("Persist (P4P): [persister.mind] was loaded from ckey [persister.mind.loaded_from_ckey] mismatching the current ckey [ckey(persister.mind.key)].")
			return
		// Okay this mob has a real loaded-from-savefile mind in it!
		var/datum/preferences/prefs = GLOB.preferences_datums[persister.mind.loaded_from_ckey]
		if(!prefs)
			WARNING("Persist (P4P): [persister.mind] was loaded from ckey [persister.mind.loaded_from_ckey] but no prefs datum found.")
			return

		// Okay, lets do a few checks to see if we should really save tho!
		if(!prefs.load_character(persister.mind.loaded_from_slot))
			WARNING("Persist (P4P): [persister.mind] was loaded from slot [persister.mind.loaded_from_slot] but loading prefs failed.")
			return // Failed to load character

		// For now as a safety measure we will only save if the name matches.
		var/prefs_real_name = prefs.read_preference(/datum/preference/name/real_name)
		if(prefs_real_name != persister.real_name)
			NOTICE("Persist (P4P): Skipping [persister] because ORIG:[persister.real_name] != CURR:[prefs_real_name].")
			return

		return prefs

/**
 * Called when mob despawns early (via cryopod)!
 */
/proc/persist_despawned_mob(mob/occupant) as num
	persist_interround_data(occupant)
	return 1

/// What a character keeps from one round to the next: its NIF (see persist_nif_data()). Nothing else is carried.
/proc/persist_interround_data(mob/occupant) as null
	if(!istype(occupant))
		stack_trace("Persist (PID): Given non-mob [occupant].")
		return

	var/datum/preferences/prefs = prep_for_persist(occupant)
	if(!prefs)
		WARNING("Persist (PID): Skipping [occupant] for persisting, as they have no prefs.")
		return

	if(ishuman(occupant) && occupant.stat != DEAD)
		persist_nif_data(occupant)

// Saves mob's current coloration state to prefs.
/proc/apply_coloration_to_prefs(mob/living/carbon/human/character, datum/preferences/prefs) as null
	if(!istype(character)) return
	// h_style/f_style/b_type migrated to /datum/preference.
	prefs.update_preference_by_type(/datum/preference/text/human/h_style, character.looks.hair_style)

	prefs.persist_color(/datum/preference/color/human/eyes_color, character.looks.eyes_color)
	prefs.persist_color(/datum/preference/color/human/hair_color, character.looks.hair_color)
	prefs.persist_color(/datum/preference/color/human/facial_color, character.looks.facial_color)
	prefs.persist_color(/datum/preference/color/human/skin_color, character.looks.skin_color)

	prefs.update_preference_by_type(/datum/preference/text/human/f_style, character.looks.facial_style)
	prefs.update_preference_by_type(/datum/preference/text/human/b_type, character.dna ? character.dna.b_type : DEFAULT_BLOOD_TYPE)

/**
* Persist any NIF data that needs to be persisted. It's stored in a list to make it more malleable
* towards future shenanigans such as upgradable NIFs or different types or things of that nature,
* without invoking the need for a bunch of different save file variables.
*/
/proc/persist_nif_data(mob/living/carbon/human/H) as null
	if(!istype(H))
		stack_trace("Persist (NIF): Given a nonhuman: [H]")
		return

	var/obj/item/nif/nif = H.nif

	if(nif && H.ckey != nif.owner_key)
		return

	var/slot = H?.mind?.loaded_from_slot
	if(isnull(slot))
		WARNING("Persist (NIF): [H] has no mind slot, skipping")
		return

	// NIF data now lives in the main per-character savefile alongside everything else.
	var/datum/json_savefile/savefile = new /datum/json_savefile("data/player_saves/[copytext(H.ckey,1,2)]/[H.ckey]/preferences.json")
	var/list/save_data = savefile.get_entry("character[slot]", list())

	//If they have one, and if it's not installing without an owner, because
	//Someone who joins and immediately leaves again (wrong job choice, maybe)
	//should keep it even though it was probably doing the quick-calibrate, and their
	//owner will have been pre-set during the constructor.
	var/nif_path
	var/nif_durability
	var/nif_savedata
	if(nif && !(nif.stat == NIF_INSTALLING && !nif.owner))
		nif_path = "[nif.type]"
		nif_durability = nif.durability
		nif_savedata = nif.save_data.Copy()
	else
		nif_path = null
		nif_durability = null
		nif_savedata = null

	save_data["nif_path"] = nif_path
	save_data["nif_durability"] = nif_durability
	save_data["nif_savedata"] = nif_savedata

	savefile.set_entry("character[slot]", save_data)
	savefile.save()

	// If they still have the same character loaded, invalidate the NIF cache so the next read pulls from disk.
	if(H?.client?.prefs?.default_slot == slot)
		LAZYREMOVE(H.client.prefs.value_cache, /datum/preference/nif_path)
		LAZYREMOVE(H.client.prefs.value_cache, /datum/preference/numeric/nif_durability)
		LAZYREMOVE(H.client.prefs.value_cache, /datum/preference/nif_savedata)

/hook/roundend/proc/persist_locations() as num
	for(var/mob/living/carbon/human/Player in REGISTRY_MEMBERS(REGISTRY_HUMANS))
		if(!Player.mind || isnewplayer(Player))
			continue // No mind we can do nothing, new players we care not for
		if(Player.stat == DEAD && isobserver(Player))
			var/mob/observer/dead/O = Player
			if(O.started_as_observer)
				continue // They are just a pure observer, ignore
		persist_interround_data(Player)
	return 1
