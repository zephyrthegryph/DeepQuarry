// A character keeps one saved look per kind of body: organic, robot, pAI.
//
// The kind is the play_mode pref ("human" is the organic body). The look is every pref that describes the
// body: species and its sprite base, hair, ears, tail, wings, markings, colours and palette, limbs and organs,
// blood, size, voice, age. Identity (name, gender, background, records, flavor, jobs, loadout, traits) is shared
// by every kind. A setting only one kind has (the chassis, the robot flavor text, the pAI card) is its own pref
// already and needs no store.
//
// The "body_stores" pref holds a snapshot per kind: kind -> (savefile key -> saved value). The values of the
// kind being played are the live prefs; leaving a kind snapshots them into its store and entering a kind that has
// one puts it back (constraints/body_kind_swap.dm). A kind that was never left has no store and starts from the
// values it was entered with. A save without the pref seeds the store of its current kind on load.

/// Pref groups whose prefs describe the body and so belong to the kind's look.
GLOBAL_LIST_INIT(body_kind_groups, list( //: list(text)
	"species",
	"body",
	"hair",
	"ears",
	"tail",
	"wings",
	"markings",
	"organs",
	"blood",
	"size",
	"voice",
	"demographics",
	"palette",
))

/// Body prefs that carry no group: the limb and organ choices.
GLOBAL_LIST_INIT(body_kind_ungrouped, list( //: list(path)
	/datum/preference/organ_data,
	/datum/preference/rlimb_data,
	/datum/preference/toggle/human/dirty_synth,
	/datum/preference/toggle/human/gross_meatbag,
))

/datum/preference/body_stores
	savefile_key = "body_stores"
	savefile_identifier = PREFERENCE_CHARACTER
	category = PREFERENCE_CATEGORY_MANUALLY_RENDERED
	widget = PREF_WIDGET_HIDDEN
	can_randomize = FALSE

/datum/preference/body_stores/create_default_value()
	return list()

/datum/preference/body_stores/pref_deserialize(input /*: json */, datum/preferences/preferences)
	var/list/stores = list()
	if(!islist(input))
		return stores
	var/list/saved = input
	for(var/kind in list(BODY_KIND_ORGANIC, BODY_KIND_ROBOT, BODY_KIND_PAI))
		if(islist(saved[kind]))
			stores[kind] = deep_copy_list_alt(saved[kind])
	return stores

/datum/preference/body_stores/pref_serialize(input /*: json */)
	if(!islist(input))
		return list()
	return deep_copy_list_alt(input)

/datum/preference/body_stores/is_valid(value /*: list(text = json) */)
	return islist(value)

/datum/preference/body_stores/apply_to_human(mob/living/carbon/human/target, value /*: json|path|list(path) */)
	return

/// The kind of body a play_mode pref value plays.
/proc/body_kind_of_play_mode(play_mode as num|text) as text
	switch(play_mode)
		if("robot")
			return BODY_KIND_ROBOT
		if("pai")
			return BODY_KIND_PAI
	return BODY_KIND_ORGANIC

/// The kind of body this character is set up as now.
/datum/preferences/proc/current_body_kind() as text
	return body_kind_of_play_mode(read_preference(/datum/preference/text/human/play_mode))

/// The prefs that make up a body's look.
/datum/preferences/proc/body_kind_prefs() as /list /*returns: list(/datum/preference)*/
	var/list/found /*: list(/datum/preference) */ = list()
	for(var/pref_type in GLOB.preference_entries)
		var/datum/preference/pref = GLOB.preference_entries[pref_type]
		if(pref.savefile_identifier != PREFERENCE_CHARACTER)
			continue
		if(istype(pref, /datum/preference/text/human/play_mode) || istype(pref, /datum/preference/body_stores))
			continue
		if((pref.type in GLOB.body_kind_ungrouped) || (pref.get_group(src) in GLOB.body_kind_groups))
			found += pref
	return found

/// The body's look as saved values, copied so later edits do not reach it.
/datum/preferences/proc/body_kind_snapshot() as /list /*returns: list(text = json)*/
	var/list/snapshot = list()
	for(var/datum/preference/pref as anything in body_kind_prefs())
		snapshot[pref.savefile_key] = pref.pref_serialize(read_preference_raw(pref.type))
	return deep_copy_list_alt(snapshot)

/// Puts a saved look back as the live prefs. It writes straight through, without the species constraints:
/// the look was valid together when it was saved, and re-fitting it piece by piece is what lost it.
/datum/preferences/proc/body_kind_restore(list/snapshot) as num
	var/restored = 0
	for(var/datum/preference/pref as anything in body_kind_prefs())
		if(!(pref.savefile_key in snapshot))
			continue
		var/saved = snapshot[pref.savefile_key]
		if(islist(saved))
			saved = deep_copy_list_alt(saved)
		if(write_preference(pref, saved))
			LAZYOR(recently_updated_keys, pref.type)
			restored++
	save_batch_dirty = TRUE
	invalidate_category_cache()
	return restored

/// The stored looks, a copy.
/datum/preferences/proc/body_kind_stores() as /list /*returns: list(text = json)*/
	return read_preference(/datum/preference/body_stores)

/// The kind changed: keep the look of the kind left and bring back the look of the kind entered, if it has one.
/datum/preferences/proc/swap_body_kind(old_kind as text, new_kind as text) as null
	if(old_kind == new_kind)
		return
	var/list/stores = body_kind_stores()
	stores[old_kind] = body_kind_snapshot()
	var/list/entered = stores[new_kind]
	var/restored = 0
	if(islist(entered))
		restored = body_kind_restore(entered)
	write_preference(GLOB.preference_entries[/datum/preference/body_stores], stores)
	LAZYOR(recently_updated_keys, /datum/preference/body_stores)
	save_batch_dirty = TRUE
	log_world("PREFS_BODY_SWAP: [client_ckey] slot [default_slot] [old_kind] -> [new_kind]: saved [length(stores[old_kind])] settings of the [old_kind] body, [islist(entered) ? "restored [restored] of [length(entered)] saved for the [new_kind] body" : "the [new_kind] body had no saved look, it starts from the current one"]")

/// A character saved before the kinds had stores: its look becomes the store of the kind it plays now.
/datum/preferences/proc/migrate_body_stores() as null
	var/kind = current_body_kind()
	var/list/stores = list()
	stores[kind] = body_kind_snapshot()
	write_preference(GLOB.preference_entries[/datum/preference/body_stores], stores)
	LAZYOR(recently_updated_keys, /datum/preference/body_stores)
	log_world("PREFS_BODY_MIGRATE: [client_ckey] slot [default_slot]: no per-body looks saved, the current look ([length(stores[kind])] settings) became the [kind] body's")
