/*
 * The state serializer (doc/rewrite/state.md sections 2-5). The public API and
 * the blob format are described in schema.dm; this file is the engine.
 *
 * One /datum/state_context runs one serialize, materialize or apply call. It
 * holds the flags, the errors, and the child IDs of the subtree: "" is the
 * root, "2" its second content, "2.1" that content's first content.
 */

/// Per-type schema, built from the first instance serialized and cached.
/datum/state_schema
	var/type_path //: path|null
	/// Saved var names, in the order BYOND lists them.
	var/list/saved_vars //: list(text)
	/// var name -> codec path, from state_codecs().
	var/list/codecs //: list(text = /proc|/datum)

GLOBAL_LIST_EMPTY(state_schemas) //: list(path = /datum/state_schema)

/// Built-in vars of every datum; none is saved.
GLOBAL_LIST_INIT(state_datum_builtin_vars, list("type", "parent_type", "vars", "tag")) //: list(text)

/// Built-in vars of atoms. Only STATE_BUILTIN_SAVED of them are part of a schema.
GLOBAL_LIST_INIT(state_builtin_vars, list( //: list(text)
	"type", "parent_type", "vars", "tag", "loc", "locs", "x", "y", "z", "contents",
	"verbs", "overlays", "underlays", "vis_contents", "vis_locs", "vis_flags", "appearance",
	"appearance_flags", "filters", "particles", "transform", "render_source", "render_target",
	"blend_mode", "layer", "plane", "luminosity", "infra_luminosity", "mouse_opacity",
	"mouse_over_pointer", "mouse_drag_pointer", "mouse_drop_pointer", "mouse_drop_zone",
	"screen_loc", "suffix", "text", "icon_w", "icon_z", "maptext_width", "maptext_height",
	"maptext_x", "maptext_y", "animate_movement", "bound_x", "bound_y", "bound_width",
	"bound_height", "glide_size", "step_size", "step_x", "step_y", "override", "ckey", "key",
	"client", "group", "see_in_dark", "see_infrared", "see_invisible", "sight",
	"name", "desc", "icon", "icon_state", "dir", "color", "alpha", "pixel_x", "pixel_y",
	"pixel_w", "pixel_z", "density", "opacity", "invisibility", "visibility", "gender", "maptext",
))

/// The names of the vars a datum's per_type() entries bind (engine/lifeforms/per_type.dm): derived from the type, not instance state.
/proc/state_derived_vars(datum/D) as /list /*returns: list(text)*/
	var/datum/lifeform_plan/P = lifeform_plan_of(D)
	if(!P?.per_types)
		return null
	. = list()
	for(var/datum/centry/C as anything in P.per_types)
		var/datum/entry/E = C.item
		. += E.args["var"]

/proc/state_schema_for(datum/D) as /datum/state_schema
	var/datum/state_schema/schema = GLOB.state_schemas[D.type]
	if(schema)
		return schema
	schema = new
	schema.type_path = D.type
	schema.saved_vars = list()
	var/static/list/builtin_saved /*: list(text) */ = STATE_BUILTIN_SAVED
	var/list/builtins /*: list(text) */ = isatom(D) ? GLOB.state_builtin_vars : GLOB.state_datum_builtin_vars
	// A per_type() var is derived: preinit binds the type's one shared table into every instance, so it is never saved (its values, like the
	// radial images of a mask, have no codec and would be overwritten on materialize anyway).
	var/list/derived = state_derived_vars(D)
	for(var/name in D.vars)
		if((name in builtins) && !(name in builtin_saved))
			continue
		if(name in derived)
			continue
		if(!D.saved_var_by_name(name))
			continue
		LAZYADD(schema.saved_vars, name)
	// Capability bits moved out of atom vars; retain the original saved key and blob format.
	if(isatom(D))
		LAZYADD(schema.saved_vars, OP_KEY_CAP_STATE)
	schema.codecs = D.state_codecs()
	GLOB.state_schemas[D.type] = schema
	return schema

/// Canonical form: assoc keys sorted, recursively. Numbers are left alone: state_canonical()
/// prints them with json_encode(), whose six significant digits are the normal form (the
/// same precision a blob keeps through JSON). Rounding them here first would round twice,
/// so a value near a digit boundary (1.7266451 -> 1.726645 -> "1.72664") would canonicalize
/// differently from its own JSON round trip ("1.72665").
/proc/state_canonicalize(value /*: json */) /*returns: json*/
	if(!islist(value))
		return value
	var/list/L = value
	if(!state_list_is_assoc(L))
		. = list()
		for(var/item in L)
			. += list(state_canonicalize(item))
		return .
	var/list/keys /*: list(text) */ = list()
	for(var/key in L)
		keys += "[key]"
	sortTim(keys, GLOBAL_PROC_REF(cmp_text_asc))
	. = list()
	for(var/key in keys)
		.[key] = state_canonicalize(L[key])

/// TRUE if the list has at least one non-number key with an associated value.
/proc/state_list_is_assoc(list/L /*: nested(num|text|path|/datum|/file|/icon|null) */) as num
	for(var/key in L)
		if(isnum(key))
			continue
		if(!isnull(L[key]))
			return TRUE
	return FALSE

/datum/state_context
	var/flags = NONE as num
	/// Reasons the call failed; null when it succeeded.
	var/list/errors //: list(text)
	/// Serialize: the datum's handle -> child ID for every atom in the subtree.
	var/alist/ids //: alist(num|text = text)
	/// Materialize: child ID -> the atom's handle.
	var/list/by_id //: list(text = null|num|text)
	/// Materialize: list(target, blob) pairs whose vars are applied once the tree exists.
	var/list/pending //: list(list(json|path|/datum))

/datum/state_context/New(flags as num)
	..()
	src.flags = flags

/datum/state_context/proc/refuse(reason as text) as null
	LAZYADD(errors, reason)

// ---------------------------------------------------------------------------
// Serialize
// ---------------------------------------------------------------------------

/datum/state_context/proc/serialize_root(datum/D) as /list /*returns: record(vars = list(text = json)|null, * = json)*/
	if(!istype(D) || QDELETED(D))
		refuse("[D] is not a live datum")
		return null
	ids = alist()
	ids[handle_of(D)] = ""
	if((flags & STATE_CONTENTS) && isatom(D))
		assign_ids(D, "")
	. = serialize_datum(D, flags)
	if(errors)
		return null

/datum/state_context/proc/assign_ids(atom/A, prefix as text) as null
	var/index = 0
	for(var/atom/movable/child as anything in state_children(A))
		index++
		var/id = prefix == "" ? "[index]" : "[prefix].[index]"
		ids[handle_of(child)] = id
		assign_ids(child, id)

/// Serializes one datum: type, version, delta, and (per flags) contents.
/datum/state_context/proc/serialize_datum(datum/D, flags as num) as /list /*returns: record(vars = list(text = json)|null, * = json)*/
	if(ismob(D))
		refuse("[D.type] is a mob; mobs stay real")
		return null
	var/refusal = D.state_refusal()
	if(refusal)
		refuse("[D.type] [refusal]")
		return null
	var/datum/state_schema/schema = state_schema_for(D)
	var/list/blob = list()
	blob[STATE_KEY_TYPE] = "[D.type]"
	blob[STATE_KEY_VERSION] = D.state_version
	var/datum/ledger/L
	if((flags & STATE_CONTENTS) && isatom(D))
		var/atom/resolving = D
		L = resolving.containment_ledger()
	var/list/delta = encode_delta(D, schema)
	if(length(delta))
		blob[STATE_KEY_VARS] = delta
	if(istype(D, /obj))
		var/obj/holder = D
		var/list/extra = holder.state_extra()
		if(length(extra))
			var/list/encoded_extra = list()
			for(var/name in extra)
				encoded_extra[name] = encode_value(extra[name], "[D.type].extra.[name]")
			blob[STATE_KEY_EXTRA] = encoded_extra
	if((flags & STATE_CONTENTS) && isatom(D))
		var/atom/A = D
		var/list/children = list()
		for(var/atom/movable/child as anything in state_children(A))
			var/list/child_blob = serialize_datum(child, flags)
			if(!child_blob)
				return null
			var/list/record = L?.entries[slot_known(child)]
			if(record && record[LEDGER_E_SLOT] != L.default_id)
				child_blob[STATE_KEY_SLOT] = record[LEDGER_E_SLOT]
			children += list(child_blob)
		blob[STATE_KEY_CONTENTS] = children
	return errors ? null : blob

/datum/state_context/proc/encode_delta(datum/D, datum/state_schema/schema) as /list /*returns: list(text = json)*/
	var/list/delta = list()
	var/list/excluded = D.state_exclude()
	var/list/variant = D.state_variant_baseline()
	for(var/name in schema.saved_vars)
		if(name in excluded)
			continue
		if(isatom(D) && name == OP_KEY_CAP_STATE)
			var/atom/holder = D
			var/bits = capability_bits(holder)
			if(bits && !(variant && (name in variant) && variant[name] == bits))
				delta[name] = bits
			continue
		var/value = D.get_var_by_name(name)
		if(variant && (name in variant) && variant[name] == value)
			continue
		var/codec_path = schema.codecs[name]
		if(!codec_path && !islist(value) && value == D.initial_var_by_name(name))
			continue
		if(!codec_path && (isdatum(value) || islist(value)))
			codec_path = state_ownership_codec(D, name, value)
		var/encoded
		if(codec_path)
			var/default = D.initial_var_by_name(name)
			if(value == default)
				continue
			var/datum/state_codec/codec = state_codec(codec_path)
			encoded = codec.encode(D, name, value, src)
			// A codec may drop runtime parts of a value, leaving the default.
			if(!islist(encoded) && encoded == default)
				continue
		else
			encoded = encode_value(value, "[D.type].[name]")
		delta[name] = encoded
	return delta

/// Encodes one value. `where` names the var for error messages.
/datum/state_context/proc/encode_value(value /*: json|path|/datum|/file|/icon */, where as text) /*returns: json*/
	if(isnull(value))
		return null
	if(isnum(value))
		return value
	if(istext(value))
		return value
	if(ispath(value))
		return list(STATE_WRAP_PATH = "[value]")
	if(islist(value))
		return encode_list(value, where)
	if(isfile(value))
		// A dynamically generated icon/mutable_appearance (e.g. a composited
		// sprite stack) has no .rsc path, "[value]" is "", and decode's
		// file("") does not round-trip back to it (C5); treat it as unset,
		// same as what decode would give back anyway.
		var/rsc_path = "[value]"
		if(!length(rsc_path))
			return null
		// A repacked icon restored from its icons/gen/ copy (decode below) saves as its source
		// path again, so a round trip gives back the same state.
		if(findtext(rsc_path, "icons/gen/") == 1)
			rsc_path = copytext(rsc_path, length("icons/gen/") + 1)
		return list(STATE_WRAP_RESOURCE = rsc_path)
	if(isdatum(value))
		var/value_handle = ids && handle_of(value)
		if(value_handle && (value_handle in ids))
			return list(STATE_WRAP_CHILD = ids[value_handle])
		var/list/registry /*: list(text) */ = state_registry_id(value)
		if(registry)
			return list(STATE_WRAP_REGISTRY = registry)
		var/datum/ref = value
		refuse("[where] refers to [ref.type], which has no codec")
		return null
	refuse("[where] holds [value], which cannot be encoded")
	return null

/datum/state_context/proc/encode_list(list/L /*: nested(num|text|path|/datum|/file|/icon|null) */, where as text) as /list /*returns: list(json)|list(text = json)*/
	if(!state_list_is_assoc(L))
		. = list()
		for(var/item in L)
			. += list(encode_value(item, where))
		return .
	var/text_keys = TRUE
	for(var/key in L)
		if(!istext(key))
			text_keys = FALSE
			break
	if(text_keys)
		. = list()
		for(var/key in L)
			var/out_key = copytext(key, 1, 2) == STATE_ESCAPE ? "[STATE_ESCAPE][key]" : key
			.[out_key] = encode_value(L[key], where)
		return .
	var/list/pairs = list()
	for(var/key in L)
		pairs += list(list(encode_value(key, where), encode_value(isnum(key) ? null : L[key], where)))
	return list(STATE_WRAP_PAIRS = pairs)

/// The concrete registries publish singleton identity through this engine-owned interface.
GLOBAL_DATUM(state_registry_adapter, /datum/state_registry_adapter)

LIFECYCLE_KEEP_UNLESS_FORCED(/datum/state_registry_adapter)
/datum/state_registry_adapter

/datum/state_registry_adapter/proc/identity(datum/D) as /list /*returns: list(text)*/
	return null

/datum/state_registry_adapter/proc/lookup(list/registry) as /datum
	return null

/proc/state_registry_id(datum/D) as /list /*returns: list(text)*/
	return state_registry_adapter().identity(D)

/proc/state_registry_lookup(list/registry) as /datum
	return state_registry_adapter().lookup(registry)

// ---------------------------------------------------------------------------
// Materialize and apply
// ---------------------------------------------------------------------------

/// Upgrades a blob in place to the current format and its type's current
/// version. Returns the (possibly new) type path, or null to drop the blob.
/datum/state_context/proc/migrate_blob(list/blob /*: list(text = json) */) /*returns: path|null*/
	if(!islist(blob) || !blob[STATE_KEY_TYPE])
		refuse("blob has no type")
		return null
	// Legacy flat blobs (the pre-L1 /datum/proc/serialize()): every key but "type" is a var.
	if(isnull(blob[STATE_KEY_VERSION]) && isnull(blob[STATE_KEY_VARS]))
		var/list/flat = list()
		for(var/key in blob)
			if(key != STATE_KEY_TYPE)
				flat[key] = blob[key]
		for(var/key in flat)
			blob -= key
		blob[STATE_KEY_VARS] = flat
		blob[STATE_KEY_VERSION] = STATE_VERSION_LEGACY
	var/type_text = blob[STATE_KEY_TYPE]
	if(!istext(type_text))
		refuse("blob type must be a text path")
		return null
	var/path
	if(type_text in GLOB.state_type_migrations)
		path = GLOB.state_type_migrations[type_text]
		if(!path)
			return null
		blob[STATE_KEY_TYPE] = "[path]"
	else
		path = text2type(type_text)
	if(!path)
		refuse("unknown type [type_text] and no migration for it")
		return null
	return path

/datum/state_context/proc/materialize_root(list/blob /*: list(text = json) */, loc /*: /atom */) as /datum
	by_id = list()
	pending = list()
	var/datum/D = create_tree(blob, loc, "")
	if(!D)
		return null
	finish_tree()
	if(errors)
		spent(D)
		return null
	return D

/datum/state_context/proc/apply_root(datum/D, list/blob /*: list(text = json) */) as num
	by_id = list()
	pending = list()
	var/path = migrate_blob(blob)
	if(!path)
		return FALSE
	if(path != D.type)
		refuse("blob is a [path], target is a [D.type]")
		return FALSE
	by_id[""] = handle_of(D)
	LAZYADD(pending, list(list(D, blob)))
	if(isatom(D))
		create_children(D, blob, "")
	finish_tree()
	return !errors

/// Creates the object for `blob` and, recursively, its contents. Vars are applied later.
/datum/state_context/proc/create_tree(list/blob /*: list(text = json) */, loc /*: /atom */, id as text) as /datum
	var/path = migrate_blob(blob)
	if(!path)
		return null
	var/datum/D = ispath(path, /atom) ? new path(loc) : new path
	by_id[id] = handle_of(D)
	LAZYADD(pending, list(list(D, blob)))
	if(isatom(D))
		create_children(D, blob, id)
	return D

/// Replaces the atom's current contents (made by Initialize) with the blob's.
/datum/state_context/proc/create_children(atom/A, list/blob /*: list(text = json) */, id as text) as null
	if(!(flags & STATE_CONTENTS) || !islist(blob[STATE_KEY_CONTENTS]))
		return
	// Deleting a removed thing can spill its own contents into A (a uniform's
	// an owns_many() relation drops its attached tie), so repeat until nothing
	// Initialize made is left; the blob's children are not created yet.
	var/list/removed /*: list(/atom/movable) */ = list()
	var/list/batch /*: list(/atom/movable) */
	do
		batch = list()
		for(var/atom/movable/existing as anything in contents_of(A))
			if(ismob(existing) || QDELETED(existing))
				continue
			batch += existing
		removed += batch
		for(var/atom/movable/existing as anything in batch)
			spent(existing)
	while(length(batch))
	// Vars still pointing at the removed contents were set by Initialize; the
	// delta sets them again if the saved object had them.
	if(length(removed))
		for(var/name in A.vars)
			var/value = A.get_var_by_name(name)
			if(isdatum(value) && (value in removed))
				A.set_var_by_name(name, null)
	var/index = 0
	for(var/list/child_blob as anything in blob[STATE_KEY_CONTENTS])
		index++
		var/child_id = id == "" ? "[index]" : "[id].[index]"
		var/atom/movable/child = create_tree(child_blob, A, child_id)
		var/slot = child_blob[STATE_KEY_SLOT]
		if(slot && child && child.loc == A)
			var/datum/ledger/L = ledger_probe(A)
			if(L?.def_by_id(slot) && L.entries[slot_known(child)])
				L.reslot(child, slot)
			else
				refuse("[A.type] has no slot [slot]")

/// Applies vars (and legacy component blobs) everywhere, then runs state_post_apply() children first.
/datum/state_context/proc/finish_tree() as null
	for(var/list/entry as anything in pending)
		apply_vars(entry[1], entry[2])
		if(flags & STATE_COMPONENTS)
			apply_legacy_components(entry[1], entry[2])
	for(var/i = length(pending), i >= 1, i--)
		var/list/entry = pending[i]
		var/datum/D = entry[1]
		D.state_post_apply(entry[2], flags)

/// Resets D.name to `default` through the ownership accessors when the var has an ownership kind.
/// FALSE when it has none (a plain scalar the caller resets itself).
/proc/state_reset_owned_var(datum/D, name as text, default) as num
	var/list/entry = own_table_of(D).entries[name]
	switch(entry?[OWNE_KIND])
		if(OWNK_OWN)
			rel_clear(D, name)
		if(OWNK_REL)
			rel_clear(D, name)
		if(OWNK_PROTO)
			proto_set(D, name, default)
		if(OWNK_SHARED)
			shared_set(D, name, default)
		else
			return FALSE
	return TRUE

/datum/state_context/proc/apply_vars(datum/D, list/blob /*: list(text = json) */) as null
	var/list/saved = blob[STATE_KEY_VARS] || list()
	var/from_version = blob[STATE_KEY_VERSION]
	if(isnull(from_version))
		from_version = STATE_VERSION_DEFAULT
	if(from_version != D.state_version)
		D.state_migrate(saved, from_version)
	D.state_pre_apply(saved, flags)
	var/datum/state_schema/schema = state_schema_for(D)
	// The delta is the difference from initial(), so every other saved scalar
	// goes back to its default: Initialize() may have rolled something else.
	var/list/excluded = D.state_exclude()
	var/list/variant = D.state_variant_baseline()
	for(var/name in schema.saved_vars)
		if((name in saved) || (name in excluded) || (name in variant) || schema.codecs[name])
			continue
		if(isatom(D) && name == OP_KEY_CAP_STATE)
			var/atom/holder = D
			var/datum/capability_runtime/runtime = capability_runtime_peek(holder)
			if(runtime)
				runtime.bits = 0
			continue
		var/value = D.get_var_by_name(name)
		if(islist(value))
			continue
		var/default = D.initial_var_by_name(name)
		if(value == default || islist(default))
			continue
		// A var with an ownership kind goes back through its accessor: a raw reset would leave
		// an owned child stamped to D (an orphan) or a relation's reverse index behind.
		if(state_reset_owned_var(D, name, default))
			continue
		D.set_var_by_name(name, default)
	for(var/name in saved)
		// Older blobs included the computed boolean alias. Writing it can
		// also collapse an exact invisibility level to 1.
		if(isatom(D) && name == "visibility")
			continue
		if(!(name in schema.saved_vars))
			// The pre-L1 loader ignored keys it did not save; keep doing that for legacy blobs.
			if(from_version != STATE_VERSION_LEGACY)
				refuse("[D.type] has no saved var [name]; add a state_migrate() step")
			continue
		if(isatom(D) && name == OP_KEY_CAP_STATE)
			var/atom/holder = D
			var/datum/capability_runtime/runtime = capability_runtime(holder)
			if(!runtime.set_var_by_name(nameof(/datum/capability_runtime::bits), decode_value(saved[name])))
				refuse("[D.type].[name]: the saved value does not fit the capability flags")
			continue
		var/codec_path = schema.codecs[name] || state_ownership_decode_codec(D, name, saved[name])
		if(codec_path)
			var/datum/state_codec/codec = state_codec(codec_path)
			codec.decode(D, name, saved[name], src)
		else
			if(!D.set_var_by_name(name, decode_value(saved[name])))
				refuse("[D.type].[name]: the saved value does not fit the var's declared type")
	if(istype(D, /obj))
		var/obj/holder = D
		var/list/encoded_extra = blob[STATE_KEY_EXTRA]
		var/list/extra
		if(length(encoded_extra))
			extra = list()
			for(var/name in encoded_extra)
				extra[name] = decode_value(encoded_extra[name])
		holder.state_apply_extra(extra)

/// Blobs written before components went away carried per-instance component
/// state (STATE_KEY_COMPONENTS). Their saved vars now live on the holder itself
/// (GLOB.state_legacy_component_vars); anything else is refused.
/datum/state_context/proc/apply_legacy_components(datum/D, list/blob /*: list(text = json) */) as null
	for(var/list/component_blob as anything in blob[STATE_KEY_COMPONENTS])
		var/component_type = component_blob[STATE_KEY_TYPE]
		var/list/var_map = GLOB.state_legacy_component_vars[component_type]
		if(!var_map)
			refuse("[D.type] has legacy component [component_type], which no longer exists")
			continue
		var/datum/state_schema/schema = state_schema_for(D)
		var/list/saved = component_blob[STATE_KEY_VARS] || list()
		for(var/name in saved)
			var/target = var_map[name]
			if(!target || !(target in D.vars))
				refuse("[D.type] cannot take legacy [component_type] var [name]")
				continue
			var/codec_path = schema.codecs[target]
			if(codec_path)
				var/datum/state_codec/codec = state_codec(codec_path)
				codec.decode(D, target, saved[name], src)
			else
				D.set_var_by_name(target, decode_value(saved[name]))

/// The ownership codec for a saved value with no codec of its own: from the var's declaration,
/// or from the shape the ownership codecs write (state_ownership_codec()).
/proc/state_ownership_decode_codec(datum/D, var_name as text, encoded) /*returns: path*/
	var/list/entry = own_table_of(D).entries[var_name]
	switch(entry?[OWNE_KIND])
		if(OWNK_OWN)
			return /datum/state_codec/owned
		if(OWNK_PROTO)
			return /datum/state_codec/proto
		if(OWNK_REL)
			return /datum/state_codec/relation
	if(!islist(encoded))
		return null
	var/list/L = encoded
	if(!isnull(L[STATE_WRAP_OWNED]))
		return /datum/state_codec/owned
	if(!isnull(L["#private"]))
		return /datum/state_codec/proto
	if(!isnull(L["#views"]))
		return /datum/state_codec/relation
	return null

/// Applies a nested blob onto an existing datum (the owned codec reusing a child).
/datum/state_context/proc/apply_datum(datum/D, list/blob /*: list(text = json) */) as null
	if(!migrate_blob(blob))
		return
	apply_vars(D, blob)
	D.state_post_apply(blob, NONE)

/// A datum from a nested blob (the owned codec): new, then its vars.
/datum/state_context/proc/materialize_datum(list/blob /*: list(text = json) */) as /datum
	var/path = migrate_blob(blob)
	if(!path)
		return null
	var/datum/D = new path
	apply_vars(D, blob)
	D.state_post_apply(blob, NONE)
	return D

/datum/state_context/proc/decode_value(value /*: json */) /*returns: json|path|/datum|/file|/icon*/
	if(!islist(value))
		return value
	var/list/L = value
	if(length(L) == 1)
		var/key = L[1]
		if(istext(key) && copytext(key, 1, 2) == STATE_ESCAPE && copytext(key, 2, 3) != STATE_ESCAPE)
			var/inner = L[key]
			switch(key)
				if(STATE_WRAP_PATH)
					return text2type(inner)
				if(STATE_WRAP_CHILD)
					if(!(inner in by_id))
						refuse("child [inner] is not in the subtree")
						return null
					return handle_get(by_id[inner])
				if(STATE_WRAP_REGISTRY)
					var/found = state_registry_lookup(inner)
					if(!found)
						refuse("registry entry [json_encode(inner)] is gone")
					return found
				if(STATE_WRAP_RESOURCE)
					// A repacked .dmi exists on disk only under icons/gen/ (the build's icon repack):
					// file() of its source path would give back nothing.
					return file(resolve_icon_dmi_path(inner))
				if(STATE_WRAP_PAIRS)
					. = list()
					for(var/list/pair as anything in inner)
						var/pair_key = decode_value(pair[1])
						if(isnull(pair[2]))
							. += list(pair_key)
						else
							.[pair_key] = decode_value(pair[2])
					return .
				if(STATE_WRAP_OWNED)
					return materialize_datum(inner)
	if(!state_list_is_assoc(L))
		. = list()
		for(var/item in L)
			. += list(decode_value(item))
		return .
	. = list()
	for(var/key in L)
		var/out_key = copytext(key, 1, 3) == "[STATE_ESCAPE][STATE_ESCAPE]" ? copytext(key, 2) : key
		.[out_key] = decode_value(L[key])

/// Children in child-ID order. A holder with slots numbers them in its
/// ledger's order (slots in declaration order, each in insertion order), so a
/// child's ID doesn't depend on unrelated contents order.
/proc/state_children(atom/A) as /list /*returns: list(/atom|num)*/
	// Peek only: a holder that was never used still has no ledger, and reading
	// its children for serialization must not be what creates one.
	var/datum/ledger/L = ledger_peek(A)
	return L ? L.ordered() : A.contents

/proc/state_registry_adapter() as /datum/state_registry_adapter
	if(!GLOB.state_registry_adapter)
		GLOB.state_registry_adapter = new /datum/state_registry_adapter
	return GLOB.state_registry_adapter
