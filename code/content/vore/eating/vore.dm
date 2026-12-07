
/*
 * VVVVVVVV           VVVVVVVV     OOOOOOOOO     RRRRRRRRRRRRRRRRR   EEEEEEEEEEEEEEEEEEEEEE
 * V::::::V           V::::::V   OO:::::::::OO   R::::::::::::::::R  E::::::::::::::::::::E
 * V::::::V           V::::::V OO:::::::::::::OO R::::::RRRRRR:::::R E::::::::::::::::::::E
 * V::::::V           V::::::VO:::::::OOO:::::::ORR:::::R     R:::::REE::::::EEEEEEEEE::::E
 *  V:::::V           V:::::V O::::::O   O::::::O  R::::R     R:::::R  E:::::E       EEEEEE
 *   V:::::V         V:::::V  O:::::O     O:::::O  R::::R     R:::::R  E:::::E
 *    V:::::V       V:::::V   O:::::O     O:::::O  R::::RRRRRR:::::R   E::::::EEEEEEEEEE
 *     V:::::V     V:::::V    O:::::O     O:::::O  R:::::::::::::RR    E:::::::::::::::E
 *      V:::::V   V:::::V     O:::::O     O:::::O  R::::RRRRRR:::::R   E:::::::::::::::E
 *       V:::::V V:::::V      O:::::O     O:::::O  R::::R     R:::::R  E::::::EEEEEEEEEE
 *        V:::::V:::::V       O:::::O     O:::::O  R::::R     R:::::R  E:::::E
 *         V:::::::::V        O::::::O   O::::::O  R::::R     R:::::R  E:::::E       EEEEEE
 *          V:::::::V         O:::::::OOO:::::::ORR:::::R     R:::::REE::::::EEEEEEEE:::::E
 *           V:::::V           OO:::::::::::::OO R::::::R     R:::::RE::::::::::::::::::::E
 *            V:::V              OO:::::::::OO   R::::::R     R:::::RE::::::::::::::::::::E
 *             VVV                 OOOOOOOOO     RRRRRRRR     RRRRRRREEEEEEEEEEEEEEEEEEEEEE
 *
 * -Aro <3
 */

//
// Overrides/additions to stock defines go here, as well as hooks. Sort them by
// the object they are overriding. So all /mob/living together, etc.
//
/datum/configuration
	var/items_survive_digestion = TRUE	//For configuring if the important_items survive digestion

//
// The datum type bolted onto normal preferences datums for storing Virgo stuff
//
/client
	var/datum/vore_preferences/prefs_vr

/// A character slot's saved vore settings. The consent settings and the other preferences are a /datum/record/vore_prefs (the one
/// store and the one set of defaults, code/content/vore/prefs/pref_store.dm turns it to and from the file); what is kept beside it
/// is what the mob does not hold as a preference: the bellies, the soulcatcher and the spontaneous-vore belly names.
/datum/vore_preferences
	var/datum/record/vore_prefs/prefs
	var/spont_belly_rear = null
	var/spont_belly_left = null
	var/spont_belly_right = null
	var/spont_belly_front = null
	var/autotransferable = TRUE
	var/list/soulcatcher_prefs
	var/list/belly_prefs

	//Mechanically required
	var/path
	var/slot
	var/tmp/client/client
	var/client_ckey

/datum/vore_preferences/New(client/C)
	rel_set(src, nameof(prefs), new /datum/record/vore_prefs)
	if(istype(C))
		rel_set(src, nameof(client), C)
		client_ckey = C.ckey
		load_vore()

//
//	Check if an object is capable of eating things, based on vore_organs
//
/proc/is_vore_predator(mob/living/O)
	if(isliving(O))
		if(isanimal(O)) //On-demand belly loading.
			var/mob/living/simple_mob/SM = O
			if(SM.vore_active && !SM.voremob_loaded)
				SM.init_vore(TRUE)
		if(length(O.vore_organs) > 0)
			return TRUE

	return FALSE

//
//	Belly searching for simplifying other procs
//	Mostly redundant now with belly-objects and isbelly(loc)
//
/proc/check_belly(atom/movable/A)
	return isbelly(A.loc)

//
// Save/Load Vore Preferences
//
/datum/vore_preferences/proc/load_path(ckey, slot, filename="character", ext="json")
	if(!ckey || !slot)
		return
	path = "data/player_saves/[copytext(ckey,1,2)]/[ckey]/vore/[filename][slot].[ext]"


/// Saves from before the taste and smell moved to the character settings: when the character's save has no value of its own, the
/// vore save's text becomes it, once (the vore save stops holding them the next time it is written).
/datum/vore_preferences/proc/migrate_flavor_to_character(list/json_from_file, datum/preferences/character)
	if(!character)
		return
	var/static/list/moved = list("vore_taste" = /datum/preference/text/living/vore_taste, "vore_smell" = /datum/preference/text/living/vore_smell)
	for(var/key in moved)
		var/old_text = json_from_file[key]
		if(!istext(old_text) || !length(old_text) || character.read_preference(moved[key]) != VORE_FLAVOR_DEFAULT)
			continue
		log_vore("[client_ckey]: [key] moves from the vore save to the character save of slot [slot].")
		character.update_preference_by_type(moved[key], old_text)

/datum/vore_preferences/proc/load_vore()
	if(!client() || !client_ckey)
		return FALSE //No client, how can we save?
	if(!client().prefs || !client().prefs.default_slot)
		return FALSE //Need to know what character to load!

	slot = client().prefs.default_slot

	load_path(client_ckey,slot)

	if(!path)
		return FALSE //Path couldn't be set?
	if(!fexists(path)) //Never saved before: the defaults, plus what the character's own save already held
		var/datum/record/vore_prefs/fresh = new
		pref_decode(fresh, patch_version(list(), null))
		rel_set(src, nameof(prefs), fresh)
		save_vore() //Make the file first
		return TRUE

	var/list/json_from_file = json_decode(file2text(path))
	if(!json_from_file)
		return FALSE //My concern grows

	var/version = json_from_file["version"]
	json_from_file = patch_version(json_from_file,version)
	migrate_flavor_to_character(json_from_file, client().prefs)

	var/datum/record/vore_prefs/loaded = new
	pref_decode(loaded, json_from_file)
	rel_set(src, nameof(prefs), loaded)

	belly_prefs = json_from_file["belly_prefs"]
	if(!islist(belly_prefs))
		belly_prefs = list()
	soulcatcher_prefs = json_from_file["soulcatcher_prefs"]
	if(!islist(soulcatcher_prefs))
		soulcatcher_prefs = list()
	set_spont_belly_rear(text_or_null(json_from_file["spont_belly_rear"]))
	set_spont_belly_left(text_or_null(json_from_file["spont_belly_left"]))
	set_spont_belly_front(text_or_null(json_from_file["spont_belly_front"]))
	set_spont_belly_right(text_or_null(json_from_file["spont_belly_right"]))
	autotransferable = isnull(json_from_file["autotransferable"]) ? TRUE : !!json_from_file["autotransferable"]

	if(version != VORE_VERSION)
		save_vore() // an older file is rewritten in the current format at once, so what the migration took from elsewhere is kept
	return TRUE

/datum/vore_preferences/proc/save_vore()
	if(!path)
		return FALSE

	var/list/settings_list = pref_encode(prefs)
	settings_list["version"] = VORE_VERSION
	settings_list["belly_prefs"] = (belly_prefs || list())
	settings_list["soulcatcher_prefs"] = (soulcatcher_prefs || list())
	settings_list["spont_belly_rear"] = spont_belly_rear
	settings_list["spont_belly_left"] = spont_belly_left
	settings_list["spont_belly_front"] = spont_belly_front
	settings_list["spont_belly_right"] = spont_belly_right
	settings_list["autotransferable"] = autotransferable

	//List to JSON
	var/json_to_file = json_encode(settings_list)
	if(!json_to_file)
		log_runtime("Saving: [path] failed jsonencode")
		return FALSE

	//Write it out
	rustg_file_write(json_to_file, path)

	if(!fexists(path))
		log_runtime("Saving: [path] failed file write")
		return FALSE

	return TRUE

/// The bellies and the soulcatcher of `body` become this save's belly_prefs and soulcatcher_prefs (in memory: save_vore() writes the file).
/// The one serializer of a slot's bellies: a live body's save (/mob/proc/copy_to_prefs_vr()) and the character creator's setup body
/// (/datum/preferences/proc/belly_setup_save()) both call it. A belly marked prevent_saving is left out.
/datum/vore_preferences/proc/store_bellies_of(mob/body)
	var/list/serialized = list()
	for(var/obj/belly/B as anything in body.vore_organs)
		if(B.prevent_saving) // Dont save bellies marked as unsavable.
			continue
		var/list/errors = list()
		var/list/blob = state_serialize(B, NONE, errors)
		if(!blob)
			log_state("store_bellies_of: belly [B.name] of [body] did not serialize: [jointext(errors, "; ")]")
			continue
		serialized += list(blob) //Can't add a list as an object to another list in Byond. Thanks.

	belly_prefs = serialized

	var/list/errors = list()
	soulcatcher_prefs = state_serialize(body.soulgem, NONE, errors) || list()
	if(length(errors))
		log_state("store_bellies_of: soulgem of [body] did not serialize: [jointext(errors, "; ")]")

/// The bellies this save holds, read from the saved blobs without loading them: one list(name, display_name) each, in order. A save with no
/// bellies lists the default Stomach a body loaded from it gets (load_bellies_onto()). The character creator lists a slot's bellies with it.
/datum/vore_preferences/proc/saved_belly_rows()
	var/list/rows = list()
	for(var/list/blob in belly_prefs)
		var/list/saved_vars = blob[STATE_KEY_VARS]
		var/belly_name = saved_vars?["name"]
		var/display_name = saved_vars?["display_name"]
		UNTYPED_LIST_ADD(rows, list("name" = istext(belly_name) ? belly_name : "Stomach", "display_name" = istext(display_name) ? display_name : ""))
	if(!length(rows))
		UNTYPED_LIST_ADD(rows, list("name" = "Stomach", "display_name" = ""))
	return rows

/// Replaces the bellies and the soulcatcher of `body` with this save's (what is inside the old ones is let out first). A save with no
/// bellies gives the body the default Stomach. The one loader of a slot's bellies: a live body (/mob/proc/copy_from_prefs_vr()) and the
/// character creator's setup body (/datum/preferences/proc/belly_setup_ensure()) both call it.
/datum/vore_preferences/proc/load_bellies_onto(mob/body)
	if(isliving(body))
		var/mob/living/L = body
		L.release_vore_contents(silent = TRUE)
	rel_clear(body, nameof(body.vore_organs))
	for(var/entry in belly_prefs)
		var/list/errors = list()
		if(!state_materialize(entry, body, NONE, errors))
			log_state("load_bellies_onto: a belly of [body] did not load: [jointext(errors, "; ")]")
	if(!length(body.vore_organs))
		var/obj/belly/B = new /obj/belly(body)
		set_vore_selected(body, B)
		B.immutable = TRUE
		B.name = "Stomach"
		B.desc = "It appears to be rather warm and wet. Makes sense, considering it's inside \the [body.name]."
		B.set_can_taste(TRUE)
	else
		set_vore_selected(body, body.vore_organs[1])

	if(body.soulgem)
		body.soulgem.release_mobs()
		rel_clear(body, nameof(body.soulgem), OWN_DELETE)
	if(length(soulcatcher_prefs))
		var/list/errors = list()
		rel_set(body, nameof(body.soulgem), state_materialize(soulcatcher_prefs, body, NONE, errors))
		if(!body.soulgem)
			log_state("load_bellies_onto: the soulgem of [body] did not load: [jointext(errors, "; ")]")
	if(!body.soulgem)
		rel_set(body, nameof(body.soulgem), new /obj/soulgem(body))

/// Brings an older file's settings to the current format (VORE_VERSION). Called with the version the file holds (null for a very old one).
/datum/vore_preferences/proc/patch_version(list/json_from_file, version)
	if(isnull(version) || version < 3)
		// Before version 3 a file without these keys loaded them as allowed.
		if(!isnull(version) && isnull(json_from_file["step_mechanics_pref"]))
			json_from_file["step_mechanics_pref"] = TRUE
		if(!isnull(version) && isnull(json_from_file["strip_pref"]))
			json_from_file["strip_pref"] = TRUE
		// The capture crystal and cyborg petting choices were character settings; they now live with the other consent settings.
		var/list/character = client()?.prefs?.get_save_data_for_savefile_identifier(PREFERENCE_CHARACTER)
		if(isnull(json_from_file["allow_capture_crystal"]) && islist(character) && !isnull(character["capture_crystal"]))
			json_from_file["allow_capture_crystal"] = character["capture_crystal"] ? TRUE : FALSE
		if(isnull(json_from_file["allow_borg_petting"]) && islist(character) && !isnull(character["borg_petting"]))
			json_from_file["allow_borg_petting"] = character["borg_petting"] ? TRUE : FALSE
	if(isnull(version) || version < 4)
		// Version 4 added the rule lists. An older file's on/off settings load as the setting with no rules: the keys are written empty, never guessed.
		json_from_file["pref_rules"] = null
		json_from_file["pref_global_rules"] = null
	if(!isnull(version) && version < 5)
		// Version 5 keys the allow and block lists by the player's ckey as well as the name. A version 4 name is kept as a legacy entry:
		// shown as needing re-adding, never matched (code/content/vore/prefs/pref_names.dm).
		json_from_file["pref_allow_names"] = pref_name_list_migrate(json_from_file["pref_allow_names"])
		json_from_file["pref_block_names"] = pref_name_list_migrate(json_from_file["pref_block_names"])
	return json_from_file

/// the client this refers to (a relation view: null once it is deleted).
/datum/vore_preferences/proc/client() as /client
	return client

CAPABILITIES(/datum/vore_preferences)
	owns_one(nameof(prefs), /datum/record/vore_prefs)
	ref_one(nameof(client))
