// Priorities must be in order!
/// The default priority level
#define PREFERENCE_PRIORITY_DEFAULT 1

/// The priority at which species runs, needed for external organs to apply properly.
#define PREFERENCE_PRIORITY_SPECIES 2

/**
 * Some preferences get applied directly to bodyparts (anything head_flags related right now).
 * These must apply after species, as species gaining might replace the bodyparts of the human.
 */
#define PREFERENCE_PRIORITY_BODYPARTS 3

/// The priority at which gender is determined, needed for proper randomization.
#define PREFERENCE_PRIORITY_GENDER 4

/// The priority at which body type is decided, applied after gender so we can
/// support the "use gender" option.
#define PREFERENCE_PRIORITY_BODY_TYPE 5

/// Used for preferences that rely on body setup being finalized.
#define PREFERENCE_PRORITY_LATE_BODY_TYPE 6

/// Equpping items based on preferences.
/// Should happen after species and body type to make sure it looks right.
/// Mostly redundant, but a safety net for saving/loading.
#define PREFERENCE_PRIORITY_LOADOUT 7

/// The priority at which names are decided, needed for proper randomization.
#define PREFERENCE_PRIORITY_NAMES 8

/// Preferences that aren't names, but change the name changes set by PREFERENCE_PRIORITY_NAMES.
#define PREFERENCE_PRIORITY_NAME_MODIFICATIONS 9

/// The maximum preference priority, keep this updated, but don't use it for `priority`.
#define MAX_PREFERENCE_PRIORITY PREFERENCE_PRIORITY_NAME_MODIFICATIONS

/// For choiced preferences, this key will be used to set display names in constant data.
#define CHOICED_PREFERENCE_DISPLAY_NAMES "display_names"

/// For main feature preferences, this key refers to a feature considered supplemental.
/// For instance, hair color being supplemental to hair.
#define SUPPLEMENTAL_FEATURE_KEY "supplemental_feature"

/// An assoc list list of types to instantiated `/datum/preference` instances.
/// Keeps the singletons if pref_metadata_table initialized first and already tagged them.
GLOBAL_LIST_INIT(preference_entries, preference_entries || init_preference_entries()) //: list(path = /datum/preference)

/// An assoc list of preference entries by their `savefile_key`
GLOBAL_LIST_INIT(preference_entries_by_key, init_preference_entries_by_key()) //: list(text = /datum/preference)

/proc/init_preference_entries() as /list /*returns: list(path = /datum/preference)*/
	var/list/output /*: list(path = /datum/preference) */ = list()
	for(var/datum/preference/preference_type /*: path /datum/preference */ as anything in subtypesof(/datum/preference))
		if(is_abstract(preference_type))
			continue
		output[preference_type] = new preference_type
	return output

/proc/init_preference_entries_by_key() as /list /*returns: list(text = /datum/preference)*/
	var/list/output = list()
	for(var/datum/preference/preference_type /*: path /datum/preference */ as anything in subtypesof(/datum/preference))
		if(is_abstract(preference_type))
			continue
		output[initial(preference_type.savefile_key)] = GLOB.preference_entries[preference_type]
	return output

/// Returns a flat list of preferences in order of their priority
/proc/get_preferences_in_priority_order() as /list /*returns: list(/datum/preference)*/
	var/list/preferences[MAX_PREFERENCE_PRIORITY]

	for(var/preference_type in GLOB.preference_entries)
		var/datum/preference/preference = GLOB.preference_entries[preference_type]
		LAZYADD(preferences[preference.priority], preference)

	var/list/flattened = list()
	for(var/index in 1 to MAX_PREFERENCE_PRIORITY)
		// Don't add nulls to the list if there's no preferences in a given priority level
		if(LAZYLEN(preferences[index]))
			flattened += preferences[index]
	return flattened

/// Represents an individual preference.
/datum/preference
	/// The key inside the savefile to use.
	/// This is also sent to the UI.
	/// Once you pick this, don't change it.
	var/savefile_key as text|null

	/// The category of preference, for use by the PreferencesMenu.
	/// This isn't used for anything other than as a key for UI data.
	/// It is up to the PreferencesMenu UI itself to interpret it.
	var/category = "misc" as text

	/// Do not instantiate if type matches this.
	abstract_type = /datum/preference

	/// What savefile should this preference be read from?
	/// Valid values are PREFERENCE_CHARACTER and PREFERENCE_PLAYER.
	/// See the documentation in [code/__DEFINES/preferences.dm].
	var/savefile_identifier as text|null

	/// The priority of when to apply this preference.
	/// Used for when you need to rely on another preference.
	var/priority = PREFERENCE_PRIORITY_DEFAULT as num

	/// If set, will be available to randomize, but only if the preference
	/// is for PREFERENCE_CHARACTER.
	var/can_randomize = TRUE as num

	/// A PREFERENCE_CHARACTER pref whose value also shows on the mob the player is playing right now: an
	/// edit made in character setup during the round reaches that mob at once, as a change made in game did before.
	var/applies_live = FALSE as num







/// Called on the saved input when retrieving.
/// Also called by the value sent from the user through UI. Do not trust it.
/// Input is the value inside the savefile, output is to tell other code
/// what the value is.
/// This is useful either for more optimal data saving or for migrating
/// older data.
/// Must be overridden by subtypes.
/// Can return null if no value was found.
/datum/preference/proc/pref_deserialize(input /*: json */, datum/preferences/preferences) /*returns: param(input)|num|text|list(json|path)|path*/
	SHOULD_NOT_SLEEP(TRUE)
	SHOULD_CALL_PARENT(FALSE)
	CRASH("`pref_deserialize()` was not implemented on [type]!")

/// Called on the input while saving.
/// Input is the current value, output is what to save in the savefile.
/datum/preference/proc/pref_serialize(input /*: json|path|list(path) */) /*returns: param(input)|num|text|list(json|path)|path*/
	SHOULD_NOT_SLEEP(TRUE)
	return input

/// Produce a default, potentially random value for when no value for this
/// preference is found in the savefile.
/// Either this or create_informed_default_value must be overriden by subtypes.
/datum/preference/proc/create_default_value() /*returns: json|path|list(path)*/
	SHOULD_NOT_SLEEP(TRUE)
	SHOULD_CALL_PARENT(FALSE)
	CRASH("`create_default_value()` was not implemented on [type]!")

/// Produce a default, potentially random value for when no value for this
/// preference is found in the savefile.
/// Unlike create_default_value(), will provide the preferences object if you
/// need to use it.
/// If not overriden, will call create_default_value() instead.
/datum/preference/proc/create_informed_default_value(datum/preferences/preferences) /*returns: json|path|list(path)*/
	return create_default_value()

/// Produce a random value for the purposes of character randomization.
/// Will just create a default value by default.
/datum/preference/proc/create_random_value(datum/preferences/preferences, datum/species/current_species) /*returns: json|path|list(path)*/
	return create_informed_default_value(preferences)

/// Returns whether or not a preference can be randomized.
/datum/preference/proc/is_randomizable() as num
	SHOULD_NOT_OVERRIDE(TRUE)
	return savefile_identifier == PREFERENCE_CHARACTER && can_randomize

/// Given a savefile, return either the saved data or an acceptable default.
/// This will write to the savefile if a value was not found with the new value.
/datum/preference/proc/read(list/save_data /*: list(text = json) */, datum/preferences/preferences) /*returns: json|path|list(path)*/
	SHOULD_NOT_OVERRIDE(TRUE)

	var/value

	if(!isnull(save_data))
		value = save_data[savefile_key]

	if(isnull(value))
		return null
	else
		return pref_deserialize(value, preferences)

/// Given a savefile, writes the inputted value.
/// Returns TRUE for a successful application.
/// Return FALSE if it is invalid.
/datum/preference/proc/write(list/save_data /*: list(text = json) */, value /*: json|path|list(path) */) as num
	SHOULD_NOT_OVERRIDE(TRUE)

	if(!is_valid(value))
		return FALSE

	if(!isnull(save_data))
		save_data[savefile_key] = pref_serialize(value)

	return TRUE

/// What a stored value reads as outside the character setup.
/datum/preference/proc/resolve_read(value /*: json|path|list(path) */, datum/preferences/preferences) /*returns: param(value)|text|list(json|path)*/
	return value

/// Apply this preference onto the given client.
/// Called when the savefile_identifier == PREFERENCE_PLAYER.
/datum/preference/proc/apply_to_client(client/client, value /*: json|path|list(path) */) as null
	SHOULD_NOT_SLEEP(TRUE)
	SHOULD_CALL_PARENT(FALSE)
	return

/// Fired when the preference is updated.
/// Calls apply_to_client by default, but can be overridden.
/datum/preference/proc/apply_to_client_updated(client/client, value /*: json|path|list(path) */) as null
	SHOULD_NOT_SLEEP(TRUE)
	apply_to_client(client, value)

/// Apply this preference onto the given liivng mob.
/// Calls the according procs depending on type.
/datum/preference/proc/apply_pref_to(mob/living, value /*: json|path|list(path) */) as null
	apply_to_living(living, value)
	if(isanimal(living))
		apply_to_animal(living, value)
	else if(ishuman(living))
		apply_to_human(living, value)
	else if(issilicon(living))
		apply_to_silicon(living, value)

// apply_to_X defaults were CRASH() in TG-style, forcing every PREFERENCE_CHARACTER
// pref to implement every mob-type apply hook. Our pipeline iterates ALL character prefs at
// spawn / preview, so prefs that don't target a given mob type (PAI/NIF prefs on a human,
// human prefs on a PAI) need a no-op default instead of a runtime.
/datum/preference/proc/apply_to_human(mob/living/carbon/human/target, value /*: json|path|list(path) */) as null
	SHOULD_NOT_SLEEP(TRUE)
	return

/datum/preference/proc/apply_to_silicon(mob/living/silicon/target, value /*: json|path|list(path) */) as null
	SHOULD_NOT_SLEEP(TRUE)
	return

/datum/preference/proc/apply_to_animal(mob/living/simple_mob/target, value /*: json|path|list(path) */) as null
	SHOULD_NOT_SLEEP(TRUE)
	return

/datum/preference/proc/apply_to_living(mob/living/target, value /*: json|path|list(path) */) as null
	SHOULD_NOT_SLEEP(TRUE)
	return

/// Returns which savefile to use for a given savefile identifier
/datum/preferences/proc/get_save_data_for_savefile_identifier(savefile_identifier as text) as /list /*returns: list(text = json)*/

	// Keyed on the savefile, not on client(): a prefs datum outlives its client (disconnects,
	// round-end persistence on GLOB.preferences_datums, headless loads), and gating on client()
	// made load_character() fill the cache with defaults (a random real_name, age 18, unset
	// birthday) while the save on disk still held the character.
	if(!savefile)
		if(client())
			CRASH("Attempted to get the savedata for [savefile_identifier] of [client()] without a savefile. This should have been handled by load_preferences()")
		return null

	// Both of these will cache savefiles, but only for a tick.
	// This is because storing a savefile will lock it, causing later issues down the line.
	switch (savefile_identifier)
		if(PREFERENCE_CHARACTER)
			return preview_slot_data || savefile.get_object("character[default_slot]")
		if(PREFERENCE_PLAYER)
			return savefile.get_object()
		else
			CRASH("Unknown savefile identifier [savefile_identifier]")

/// Read a /datum/preference type and return its value, palette links resolved to plain hex.
/// This will write to the savefile if a value was not found with the new value.
/datum/preferences/proc/read_preference(preference_type /*: path /datum/preference */) /*returns: json|path|list(path)*/
	var/value = read_preference_raw(preference_type)
	var/datum/preference/preference_entry = GLOB.preference_entries[preference_type]
	return preference_entry.resolve_read(value, src)

/// The stored value: what to read when the value is edited and written back, so palette links survive the write.
/datum/preferences/proc/read_preference_raw(preference_type /*: path /datum/preference */) /*returns: json|path|list(path)*/
	if(editor_read_keys && !editor_read_keys[preference_type])
		set_editor_read_keys_at(preference_type, TRUE)
	var/datum/preference/preference_entry = GLOB.preference_entries[preference_type]
	if(isnull(preference_entry))
		var/extra_info = ""

		// Current initializing subsystem is important to know because it might be a problem with
		// things running pre-assets-initialization.
		// if(!isnull(Kernel.current_initializing_subsystem))
		// 	extra_info = "Info was attempted to be retrieved while [Kernel.current_initializing_subsystem] was initializing."
		// else if(!KERNEL_RUNNING())
		// 	extra_info = "Info was attempted to be retrieved before the MC started, but not while it was actively initializing a subsystem"

		CRASH("Preference type `[preference_type]` is invalid! [extra_info]")

	if(preference_type in value_cache)
		// read-Copy for list-typed prefs. The cache holds the canonical state;
		// editors and constraints routinely call read_preference, mutate the returned
		// list, then call update_preference_by_type with the same reference. Without a
		// copy, the cache is mutated in place — every diff (`old_value != new_value`,
		// the sanitize_preferences `sanitized != current` guard, constraint diff gates)
		// compares two pointers to the same now-mutated list and silently no-ops.
		// Per-read shallow Copy() is bounded by list size (gear_list / body_markings
		// hold tens of entries) and runs only on the read path, not the hot apply path.
		var/cached = LAZYACCESS(value_cache, preference_type)
		if(islist(cached))
			var/list/L = cached
			return L.Copy()
		return cached

	var/value = preference_entry.read(get_save_data_for_savefile_identifier(preference_entry.savefile_identifier), src)
	if(isnull(value))
		value = preference_entry.create_informed_default_value(src)
		if(write_preference(preference_entry, value))
			// Return the validated value write_preference() cached: pref_deserialize
			// may have changed the raw default. Copy lists so the caller can mutate freely.
			var/stored = LAZYACCESS(value_cache, preference_type)
			if(islist(stored))
				var/list/L = stored
				return L.Copy()
			return stored
		else
			CRASH("Couldn't write the default value for [preference_type] (received [value])")
	set_value_cache_at(preference_type, value)
	if(islist(value))
		var/list/L = value
		return L.Copy()
	return value

/// Read a /datum/preference type and return its value.
/mob/proc/read_preference(preference_type /*: path /datum/preference */) /*returns: json|path|list(path)*/
	return client?.prefs?.read_preference(preference_type)

/// The player's value of a preference, or the preference's own default for a mob nobody plays (an NPC reads as a player who never changed it).
/mob/proc/preference_or_default(preference_type /*: path /datum/preference */) /*returns: json|path|list(path)*/
	var/value = read_preference(preference_type)
	if(!isnull(value))
		return value
	var/datum/preference/entry = GLOB.preference_entries[preference_type]
	return entry.create_default_value()

/// Write a /datum/preference type and return its value directly to the json.
/// Please use SScharacter_setup.queue_preferences_save(prefs) when you edit multiple at once and set direct_write to WRITE_PREF_MANUAL
/// Additionally, if you want something to be changed IN ROUND and change a pref for THAT CHARACTER'S SAVESLOT, ensure save_to_played_slot = TRUE!
/mob/proc/write_preference_directly(preference_type /*: path */, preference_value as num|text, write_mode = WRITE_PREF_INSTANT as num, save_to_played_slot as num) as num
	var/remembered_default
	if(save_to_played_slot && (mind.loaded_from_slot != client?.prefs?.default_slot))
		remembered_default = client?.prefs?.default_slot
		client?.prefs?.load_character(mind.loaded_from_slot)
	// write_preference_by_type() caches the deserialized value; don't overwrite it with the raw one.
	var/success = client?.prefs?.write_preference_by_type(preference_type, preference_value, write_mode)
	if(remembered_default)
		client?.prefs?.return_to_character_slot(src, remembered_default)
	return success

/// Set a /datum/preference entry.
/// Returns TRUE for a successful preference application.
/// Returns FALSE if it is invalid.
/datum/preferences/proc/write_preference(datum/preference/preference, preference_value /*: json|path|list(path) */) as num
	var/save_data = get_save_data_for_savefile_identifier(preference.savefile_identifier)
	var/new_value = preference.pref_deserialize(preference_value, src)
	var/changed = LAZYACCESS(value_cache, preference.type) != new_value // (a list compares by identity: always a change)
	var/success = preference.write(save_data, new_value)
	if(success)
		set_value_cache_at(preference.type, new_value)
		// The trait hook rewrites its flags on every preview render: an unchanged value leaves the editors' data alone.
		if(changed)
			note_editor_data_changed(preference.type)
	return success

/// Writes a value and saves to disk immediately
/// Used by things that need to directly write to the player savefile things that aren't "really" prefs
/datum/preferences/proc/write_preference_by_type(preference_type /*: path */, preference_value /*: json|path|list(path) */, write_mode = WRITE_PREF_NORMAL as num) as num
	var/datum/preference/preference_entry = GLOB.preference_entries[preference_type]
	if(isnull(preference_entry))
		CRASH("Preference type `[preference_type]` is invalid!")

	if(!write_preference(preference_entry, preference_entry.pref_serialize(preference_value)))
		return

	if(write_mode == WRITE_PREF_MANUAL)
		return TRUE

	// was a player_setup.save_character(save_data) call for character prefs; that
	// chain is deleted. write_preference() already wrote into the in-memory savefile cache;
	// the next savefile.save() (which queue_save / batch flush triggers) flushes to disk.
	savefile.save()
	return TRUE

/// Apply a single preference change. The flow:
///   1. validate the new value (reject if bad)
///   2. write to the in-memory cache
///   3. fan out any /datum/preference_constraint subtypes triggered by this key (they may
///      recursively call update_preference; their writes coalesce into the same batch)
///   4. apply the change to the client (for PLAYER prefs) or refresh the preview (for CHARACTER)
///   5. flush to disk at batch exit (auto-save model)
///
/// Wrap multiple unrelated updates in begin_update_batch() / end_update_batch() (or use
/// the update_many() helper) to coalesce their disk writes into a single flush.
/datum/preferences/proc/update_preference(datum/preference/preference, preference_value /*: json|path|list(path) */) as num
	if(!preference.is_accessible(src))
		return FALSE

	var/new_value = preference.pref_deserialize(preference_value, src)
	// validate(src, new_value) is the contextual gate. write() still re-checks
	// is_valid structurally. This sequencing means a forged Topic that satisfies the
	// shape but fails the entity-level rule (e.g. an unowned trait, a non-pickable gear
	// for the wearer's species) is rejected before write() ever touches the cache.
	if(!preference.validate(src, new_value))
		return FALSE
	var/success = preference.write(null, new_value)

	if(!success)
		return FALSE

	// auto-save with transactional batching. Begin batch so the constraint
	// cascade below is one flush. begin/end nest safely.
	begin_update_batch()
	// try/catch keeps batch_depth balanced even if any apply hook or constraint runtimes.
	// Without it a single runtime mid-cascade strands save_batch_depth > 0 forever — no
	// further save flush happens for this prefs datum until restart.
	// cascade_bumped records whether THIS frame incremented constraint_cascade_depth so the
	// catch below can undo exactly its own increment (try/finally style). The old handler
	// reset the counter to 0 from the inner frame, and the outer frame then decremented
	// past it — the depth went negative after any nested runtime.
	var/cascade_bumped = FALSE
	try
		// old_value is the previous cache slot. read_preference returns a Copy() for list
		// values, so the caller's mutated list (if any) is independent of the cache — the
		// cache still holds the pre-mutation reference here, which is exactly what we want
		// the constraints to see as old_value. No extra copy needed on this side.
		var/old_value = LAZYACCESS(value_cache, preference.type)

		LAZYOR(recently_updated_keys, preference.type)
		set_value_cache_at(preference.type, new_value)
		note_editor_data_changed(preference.type)
		save_batch_dirty = TRUE

		// invalidate ONLY the editor static_data cache entries that
		// declared a dependency on this pref key. Most editors have a constant
		// catalog and stay cached; species changes only drop loadout's entry,
		// play_mode changes only drop robot_chassis's, etc. The next
		// get_ui_static_data call rebuilds the missing entries inline.
		var/list/affected_editors = GLOB.editor_static_invalidators_by_key?[preference.savefile_key]
		if(islist(affected_editors))
			for(var/datum/preference_editor/editor as anything in affected_editors)
				if(islist(editor_static_cache))
					editor_static_cache?.Remove(editor.key)
				LAZYINITLIST(editor_static_versions)
				editor_static_versions[editor.key] = (editor_static_versions[editor.key] || 1) + 1
			// We dropped at least one entry; schedule a static_data push so
			// the React side picks up the rebuild. Push is deferred so it
			// runs out of update_preference's call stack and coalesces
			// multiple invalidations in the same tick.
			schedule_static_push()

		// Fan out constraints triggered by this key.
		// guard against constraint cycles. If A's `affects` overlaps B's `triggers` and
		// vice versa, the cascade would recurse forever. We refuse to recurse past a fixed depth
		// and stack_trace so the buggy constraint pair is loud, not silent.
		if(constraint_cascade_depth < PREF_CONSTRAINT_MAX_DEPTH)
			var/list/constraints /*: list(/datum/preference_constraint) */ = LAZYACCESS(GLOB.preference_constraints_by_trigger, preference.savefile_key)
			if(constraints)
				constraint_cascade_depth += 1
				cascade_bumped = TRUE
				for(var/datum/preference_constraint/constraint as anything in constraints)
					constraint.apply(src, preference.savefile_key, old_value, new_value)
				constraint_cascade_depth -= 1
				cascade_bumped = FALSE
		else
			stack_trace("preference constraint cascade exceeded depth [PREF_CONSTRAINT_MAX_DEPTH] starting from [preference.savefile_key]; likely a constraint cycle")

		// The body thumbnails (None ears and wings, Normal and Digitigrade legs) are drawn in the body's gender and skin: rebuild them.
		var/static/list/body_thumb_keys /*: list(text = num) */ = list("gender" = TRUE, "skin_color" = TRUE, "palette_primary" = TRUE, "custom_base" = TRUE)
		if(body_thumb_keys[preference.savefile_key])
			invalidate_category_cache()
			schedule_static_push()

		if(preference.savefile_identifier == PREFERENCE_PLAYER)
			preference.apply_to_client_updated(client(), read_preference(preference.type))
		else if(constraint_cascade_depth == 0 && preference_affects_preview(preference))
			// outermost call only. Constraint-triggered inner calls
			// (species_resets_hair, etc.) skip the preview; one rebuild at the
			// end captures the cumulative new state. update_preview_icon_lazy
			// renders the south frame synchronously and defers north/east/west
			// to next tick via after() — so user-perceived latency on a
			// species change is the south-only cost (~250 ms) instead of the
			// full 4-direction cost (~1 s).
			update_preview_icon_lazy()
		if(preference.applies_live && preference.savefile_identifier == PREFERENCE_CHARACTER)
			var/mob/living/playing = client()?.mob
			if(isliving(playing))
				preference.apply_pref_to(playing, read_preference(preference.type))
	catch(var/exception/e)
		report_caught_exception(e, "update_preference runtimed (key=[preference.savefile_key])")
		// Undo only this frame's increment (nested frames each unwind their own), then
		// clamp as a last-resort guard. The batch counter is decremented by
		// end_update_batch below regardless.
		if(cascade_bumped)
			constraint_cascade_depth -= 1
			cascade_bumped = FALSE
		if(constraint_cascade_depth < 0)
			report_caught_exception(EXCEPTION("constraint_cascade_depth went negative ([constraint_cascade_depth]) after runtime in [preference.savefile_key]; clamping"), "update_preference")
			constraint_cascade_depth = 0

	end_update_batch()

	return TRUE

// atomic multi-pref update. Callers (e.g., editor handle_action procs, random
// character button) wrap a series of update_preference calls in this so disk writes
// coalesce. Pass the owner, a PROC_REF on it and its arguments: update_many(src, PROC_REF(my_proc), list(arg1, arg2, ...)).
/datum/preferences/proc/update_many(datum/owner, handler as text, list/with = null) as null
	PROC_SLOT(handler)
	begin_update_batch()
	holder_call(owner, handler, with)
	end_update_batch()

/datum/preferences/proc/update_preference_by_type(preference_type /*: path */, preference_value /*: json|path|list(path) */) as num
	var/datum/preference/preference_entry = GLOB.preference_entries[preference_type]
	if(isnull(preference_entry))
		CRASH("Preference type `[preference_type]` is invalid!")

	return update_preference(preference_entry, preference_value)

/// Checks that a given value is valid.
/// Must be overriden by subtypes.
/// Any type can be passed through.
/// Pure structural check: is `value` shaped correctly for this preference, in isolation?
/// Stays context-free so it can be called from serialization paths (write(), savefile load)
/// that have no /datum/preferences handle. Subtypes override to tighten the shape.
///
/// For rules that depend on the rest of the prefs state (species-gated allowances,
/// cross-pref budgets, entity-declared whitelists), override validate() instead.
/datum/preference/proc/is_valid(value /*: json|path|list(path) */) as num|text
	SHOULD_NOT_SLEEP(TRUE)
	SHOULD_CALL_PARENT(FALSE)
	CRASH("`is_valid()` was not implemented for [type]!")

// validate(prefs, value): the contextual gate for runtime writes.
//
// is_valid stays the structural check (used by write() / serialization round-trips).
// validate is what update_preference calls: it runs is_valid first, then any per-instance
// contextual checks that need to read other prefs or consult entity-declared rules.
//
// Subtypes that need contextual validation (e.g. /datum/preference/typed_list/traits)
// override validate to walk the value and delegate per-entry checks to the entity's own
// is_*_takeable_by(prefs) method. That keeps the "is this trait legal?" rule on the trait
// itself rather than scattered across is_valid overrides on every list-shaped pref.
/datum/preference/proc/validate(datum/preferences/preferences, value /*: json|path|list(path) */) as num|text
	SHOULD_NOT_SLEEP(TRUE)
	if(is_placeholder_choice(value)) // an abstract base type's placeholder is never a saved value
		return FALSE
	return is_valid(value)

/// Returns data to be sent to users in the menu
/datum/preference/proc/compile_ui_data(mob/user, value /*: json|path|list(path) */) /*returns: json|path|list(path)*/
	SHOULD_NOT_SLEEP(TRUE)

	return pref_serialize(value)

/// Returns data compiled into the preferences JSON asset
/datum/preference/proc/compile_constant_data() as /list /*returns: list(text = json)*/
	SHOULD_NOT_SLEEP(TRUE)

	return null

/// Returns whether or not this preference is accessible.
/// If FALSE, will not show in the UI and will not be editable (by update_preference).
/datum/preference/proc/is_accessible(datum/preferences/preferences) as num
	SHOULD_CALL_PARENT(TRUE)
	SHOULD_NOT_SLEEP(TRUE)

	// if(
	// 	!isnull(relevant_mutant_bodypart)
	// 	|| !isnull(relevant_inherent_trait)
	// 	|| !isnull(relevant_external_organ)
	// 	|| !isnull(relevant_head_flag)
	// 	|| !isnull(relevant_body_markings)
	// )
	// 	var/species_type = preferences.read_preference(/datum/preference/choiced/species)

	// TODO: Restore when tgui
	// if(!should_show_on_page(preferences.current_window))
	// 	return FALSE

	return TRUE

/// A preference that is a choice of one option among a fixed set.
/// Used for preferences such as clothing.
/datum/preference/choiced
	/// If this is TRUE, an icon will be generated for every value.
	/// If you implement this, you must implement `icon_for(value)` for every possible value.
	var/should_generate_icons = FALSE as num

	/// If the preference is a main feature (PREFERENCE_CATEGORY_FEATURES or PREFERENCE_CATEGORY_CLOTHING)
	/// this is the name of the feature that will be presented.
	var/main_feature_name //: text|null

	abstract_type = /datum/preference/choiced

/// Returns a list of every possible value.
/// The first time this is called, will run `init_values()`.
/// Return value can be in the form of:
/// - A flat list of raw values, such as list(MALE, FEMALE, PLURAL).
/// - An assoc list of raw values to atoms/icons. The choices iterated by
///   pick(), membership tests and serialization are its keys, never its images.
/datum/preference/choiced/proc/get_choices() as /list /*returns: list(text|num|path)*/
	// Override `init_values()` instead.
	SHOULD_NOT_OVERRIDE(TRUE)

	return CACHED_KEY(preference_choices, type, src)

DECLARE_SHARED_CACHE(preference_choices, GLOBAL_PROC_REF(build_preference_choices), SC_NEVER) //: list(path = list(text|num|path))

/// Shared-cache builder: a choiced preference's possible values, once per type.
/proc/build_preference_choices(datum/preference/choiced/preference) as /list /*returns: list(text|num|path)*/
	var/list/values = TYPE_TABLE_GET(preference, pref_choices) || preference.init_possible_values()
	ASSERT(length(values))
	return values

/// Returns a list of every possible value, serialized.
/datum/preference/choiced/proc/get_choices_serialized() as /list /*returns: list(json|path)*/
	// Override `init_values()` instead.
	SHOULD_NOT_OVERRIDE(TRUE)

	var/list/serialized_choices = list()

	for(var/choice in get_choices())
		serialized_choices += pref_serialize(choice)

	return serialized_choices

/// A choice list that is a fixed shared table (e.g. a GLOB list): set with
/// TYPE_TABLE(/datum/preference/choiced/x, pref_choices, GLOB.y) instead of overriding
/// `init_possible_values()`. Shared and read-only.
TYPE_TABLE_DECLARE(/datum/preference/choiced, pref_choices, null) //: list(path = list(text|path))

/// Returns a list of every possible value.
/// This must be overriden by `/datum/preference/choiced` subtypes.
/// If `should_generate_icons` is TRUE, then you will also need to implement `icon_for(value)`
/// for every possible value.
/datum/preference/choiced/proc/init_possible_values() as /list /*returns: list(text)*/
	CRASH("`init_possible_values()` was not implemented for [type]!")

/// When `should_generate_icons` is TRUE, this proc is called for every value.
/// It can return either an icon or a typepath to an atom to create.
/datum/preference/choiced/proc/icon_for(value /*: text|num|path */) as null
	SHOULD_CALL_PARENT(FALSE)
	SHOULD_NOT_SLEEP(TRUE)
	CRASH("`icon_for()` was not implemented for [type], even though should_generate_icons = TRUE!")

/datum/preference/choiced/is_valid(value /*: text|num|path */)
	return value in get_choices()

/datum/preference/choiced/pref_deserialize(input /*: text|num|path */, datum/preferences/preferences)
	return sanitize_inlist(input, get_choices(), create_default_value())

/datum/preference/choiced/create_default_value()
	return pick(get_choices())

/datum/preference/choiced/compile_constant_data()
	var/list/data = list()

	var/list/choices = list()

	for(var/choice in get_choices())
		choices += choice

	data["choices"] = choices

	if(should_generate_icons)
		var/list/icons = list()

		for(var/choice in choices)
			icons[choice] = get_spritesheet_key(choice)

		data["icons"] = icons

	if(!isnull(main_feature_name))
		data["name"] = main_feature_name

	return data

/datum/preference/choiced/human
	abstract_type = /datum/preference/choiced/human

/datum/preference/choiced/human/apply_to_living(mob/living/target, value /*: text|num|path */)
	return

/datum/preference/choiced/human/apply_to_silicon(mob/living/silicon/target, value /*: text|num|path */)
	return

/datum/preference/choiced/human/apply_to_animal(mob/living/simple_mob, value /*: text|num|path */)
	return

/datum/preference/choiced/living
	abstract_type = /datum/preference/choiced/living

/datum/preference/choiced/living/apply_to_human(mob/living/carbon/human/target, value /*: text|num|path */)
	return

/datum/preference/choiced/living/apply_to_silicon(mob/living/silicon/target, value /*: text|num|path */)
	return

/datum/preference/choiced/living/apply_to_animal(mob/living/simple_mob, value /*: text|num|path */)
	return

/datum/preference/choiced/silicon
	abstract_type = /datum/preference/choiced/silicon

/datum/preference/choiced/silicon/apply_to_human(mob/living/carbon/human/target, value /*: text|num|path */)
	return

/datum/preference/choiced/silicon/apply_to_living(mob/living/target, value /*: text|num|path */)
	return

/datum/preference/choiced/silicon/apply_to_animal(mob/living/simple_mob, value /*: text|num|path */)
	return

/datum/preference/choiced/animal
	abstract_type = /datum/preference/choiced/animal

/datum/preference/choiced/animal/apply_to_human(mob/living/carbon/human/target, value /*: text|num|path */)
	return

/datum/preference/choiced/animal/apply_to_living(mob/living/target, value /*: text|num|path */)
	return

/datum/preference/choiced/animal/apply_to_silicon(mob/living/silicon/target, value /*: text|num|path */)
	return

/// A preference that represents an RGB color of something.
/// Will give the value as 6 hex digits, without a hash.
/datum/preference/color
	abstract_type = /datum/preference/color
	/// Whether this field may store a palette slot's name instead of a hex (types/character/color_palette.dm).
	var/linkable = FALSE as num

/// The slot `value` names, when this field can link to one.
/datum/preference/color/proc/linked_slot(value as text) as text
	if(!linkable || !istext(value))
		return null
	var/slot = lowertext(value)
	return color_slot_type(slot) ? slot : null

/datum/preference/color/resolve_read(value as text, datum/preferences/preferences)
	return linkable ? preferences.resolve_color_link(value) : value

/datum/preference/color/pref_deserialize(input as text, datum/preferences/preferences)
	return linked_slot(input) || sanitize_hexcolor(input)

/datum/preference/color/create_default_value()
	return random_color()

/datum/preference/color/pref_serialize(input as text)
	return linked_slot(input) || sanitize_hexcolor(input)

/datum/preference/color/is_valid(value as text)
	return linked_slot(value) || findtext(value, GLOB.is_color)

/datum/preference/color/human
	abstract_type = /datum/preference/color/human

/datum/preference/color/human/apply_to_living(mob/living/target, value as text)
	return

/datum/preference/color/human/apply_to_silicon(mob/living/silicon/target, value as text)
	return

/datum/preference/color/human/apply_to_animal(mob/living/simple_mob, value as text)
	return

/datum/preference/color/living
	abstract_type = /datum/preference/color/living

/datum/preference/color/living/apply_to_human(mob/living/carbon/human/target, value as text)
	return

/datum/preference/color/living/apply_to_silicon(mob/living/silicon/target, value as text)
	return

/datum/preference/color/living/apply_to_animal(mob/living/simple_mob, value as text)
	return

/datum/preference/color/silicon
	abstract_type = /datum/preference/color/silicon

/datum/preference/color/silicon/apply_to_human(mob/living/carbon/human/target, value as text)
	return

/datum/preference/color/silicon/apply_to_living(mob/living/target, value as text)
	return

/datum/preference/color/silicon/apply_to_animal(mob/living/simple_mob, value as text)
	return

/datum/preference/color/animal
	abstract_type = /datum/preference/color/animal

/datum/preference/color/animal/apply_to_human(mob/living/carbon/human/target, value as text)
	return

/datum/preference/color/animal/apply_to_living(mob/living/target, value as text)
	return

/datum/preference/color/animal/apply_to_silicon(mob/living/silicon/target, value as text)
	return

/// A numeric preference with a minimum and maximum value
/datum/preference/numeric
	/// The minimum value
	var/minimum as num|null

	/// The maximum value
	var/maximum as num|null

	/// The step of the number, such as 1 for integers or 0.5 for half-steps.
	var/step = 1 as num

	abstract_type = /datum/preference/numeric

/datum/preference/numeric/pref_deserialize(input as num|text, datum/preferences/preferences)
	if(istext(input)) // Sometimes TGUI will return a string instead of a number, so we take that into account.
		input = text2num(input) // Worst case, it's null, it'll just use create_default_value()
	return sanitize_float(input, minimum, maximum, step, create_default_value())

/datum/preference/numeric/pref_serialize(input as num)
	return sanitize_float(input, minimum, maximum, step, create_default_value())

/datum/preference/numeric/create_default_value()
	return rand(minimum, maximum)

/datum/preference/numeric/is_valid(value as num)
	return isnum(value) && value >= round(minimum, step) && value <= round(maximum, step)

/datum/preference/numeric/compile_constant_data()
	return list(
		"minimum" = minimum,
		"maximum" = maximum,
		"step" = step,
	)

/datum/preference/numeric/human
	abstract_type = /datum/preference/numeric/human

/datum/preference/numeric/human/apply_to_living(mob/living/target, value as num)
	return

/datum/preference/numeric/human/apply_to_silicon(mob/living/silicon/target, value as num)
	return

/datum/preference/numeric/human/apply_to_animal(mob/living/simple_mob, value as num)
	return

/datum/preference/numeric/living
	abstract_type = /datum/preference/numeric/living

/datum/preference/numeric/living/apply_to_human(mob/living/carbon/human/target, value as num)
	return

/datum/preference/numeric/living/apply_to_silicon(mob/living/silicon/target, value as num)
	return

/datum/preference/numeric/living/apply_to_animal(mob/living/simple_mob, value as num)
	return

/datum/preference/numeric/silicon
	abstract_type = /datum/preference/numeric/silicon

/datum/preference/numeric/silicon/apply_to_human(mob/living/carbon/human/target, value as num)
	return

/datum/preference/numeric/silicon/apply_to_living(mob/living/target, value as num)
	return

/datum/preference/numeric/silicon/apply_to_animal(mob/living/simple_mob, value as num)
	return

/datum/preference/numeric/animal
	abstract_type = /datum/preference/numeric/animal

/datum/preference/numeric/animal/apply_to_human(mob/living/carbon/human/target, value as num)
	return

/datum/preference/numeric/animal/apply_to_living(mob/living/target, value as num)
	return

/datum/preference/numeric/animal/apply_to_silicon(mob/living/silicon/target, value as num)
	return

/// A preference whose value is always TRUE or FALSE
/datum/preference/toggle
	abstract_type = /datum/preference/toggle

	/// The default value of the toggle, if create_default_value is not specified
	var/default_value = TRUE as num

/datum/preference/toggle/create_default_value()
	return default_value

/datum/preference/toggle/pref_deserialize(input as num|text, datum/preferences/preferences)
	return !!input

/datum/preference/toggle/is_valid(value as num)
	return value == TRUE || value == FALSE

/datum/preference/toggle/human
	abstract_type = /datum/preference/toggle/human

/datum/preference/toggle/human/apply_to_living(mob/living/target, value as num)
	return

/datum/preference/toggle/human/apply_to_silicon(mob/living/silicon/target, value as num)
	return

/datum/preference/toggle/human/apply_to_animal(mob/living/simple_mob, value as num)
	return

/datum/preference/toggle/living
	abstract_type = /datum/preference/toggle/living

/datum/preference/toggle/living/apply_to_human(mob/living/carbon/human/target, value as num)
	return

/datum/preference/toggle/living/apply_to_silicon(mob/living/silicon/target, value as num)
	return

/datum/preference/toggle/living/apply_to_animal(mob/living/simple_mob, value as num)
	return

/datum/preference/toggle/silicon
	abstract_type = /datum/preference/toggle/silicon

/datum/preference/toggle/silicon/apply_to_human(mob/living/carbon/human/target, value as num)
	return

/datum/preference/toggle/silicon/apply_to_living(mob/living/target, value as num)
	return

/datum/preference/toggle/silicon/apply_to_animal(mob/living/simple_mob, value as num)
	return

/datum/preference/toggle/animal
	abstract_type = /datum/preference/toggle/animal

/datum/preference/toggle/animal/apply_to_human(mob/living/carbon/human/target, value as num)
	return

/datum/preference/toggle/animal/apply_to_living(mob/living/target, value as num)
	return

/datum/preference/toggle/animal/apply_to_silicon(mob/living/silicon/target, value as num)
	return

/// A string-based preference accepting arbitrary string values entered by the user, with a maximum length.
/datum/preference/text
	abstract_type = /datum/preference/text

	/// What is the maximum length of the value allowed in this field?
	var/maximum_value_length = 256 as num

	/// Should we strip HTML the input or simply restrict it to the maximum_value_length?
	var/should_strip_html = TRUE as num

/// Sanitize a raw string value coming from a player (tgui_act, Topic, or savefile load).
/// Strips HTML markup when should_strip_html is set and enforces the character length cap.
/// Returns the sanitized string; always returns a text value, never null.
/// Subtypes may override to add domain-specific constraints while still calling ..().
/datum/preference/text/proc/sanitize_input(input as text) as text
	if(!istext(input))
		return ""
	return should_strip_html ? STRIP_HTML_SIMPLE(input, maximum_value_length) : copytext(input, 1, maximum_value_length)

/datum/preference/text/pref_deserialize(input as text, datum/preferences/preferences)
	return sanitize_input(input)

/datum/preference/text/create_default_value()
	return ""

/datum/preference/text/is_valid(value as text)
	return istext(value) && length(value) < maximum_value_length

/datum/preference/text/compile_constant_data()
	return list("maximum_length" = maximum_value_length)

/datum/preference/text/human
	abstract_type = /datum/preference/text/human

/datum/preference/text/human/apply_to_living(mob/living/target, value as text)
	return

/datum/preference/text/human/apply_to_silicon(mob/living/silicon/target, value as text)
	return

/datum/preference/text/human/apply_to_animal(mob/living/simple_mob, value as text)
	return

/datum/preference/text/living
	abstract_type = /datum/preference/text/living

/datum/preference/text/living/apply_to_human(mob/living/carbon/human/target, value as text)
	return

/datum/preference/text/living/apply_to_silicon(mob/living/silicon/target, value as text)
	return

/datum/preference/text/living/apply_to_animal(mob/living/simple_mob, value as text)
	return

/datum/preference/text/silicon
	abstract_type = /datum/preference/text/silicon

/datum/preference/text/silicon/apply_to_human(mob/living/carbon/human/target, value as text)
	return

/datum/preference/text/silicon/apply_to_living(mob/living/target, value as text)
	return

/datum/preference/text/silicon/apply_to_animal(mob/living/simple_mob, value as text)
	return

/datum/preference/text/animal
	abstract_type = /datum/preference/text/animal

/datum/preference/text/animal/apply_to_human(mob/living/carbon/human/target, value as text)
	return

/datum/preference/text/animal/apply_to_living(mob/living/target, value as text)
	return

/datum/preference/text/animal/apply_to_silicon(mob/living/silicon/target, value as text)
	return
