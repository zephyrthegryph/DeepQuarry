// Value schemas (doc/rewrite/final_api.html, section 4 "Value schemas (X5)"). A field's schema is its `//:` annotation (doc/rewrite/proposals/
// typed_fields.md section 11), compiled into one table by `analyze gen field_types`; schemas_build() reads it.
//
// A schema is the declared kind of a value: range, normaliser, default and persistence. One schema drives every place the value is
// checked, shown or stored, so none of them is written by hand beside a setter, an arg or a column. This file is the schema itself and the
// checks (a setter's write, a boundary's input); the places that use one are a `checked` field's setter (TRACKED_CHECKED), vars_write(), E2's arg(), E6's prompts and
// requests, and the UI-type generator, which prints schema_range_text().
//
// The kinds are written bool(), int(min, max), num(min, max, step), enum(list), flags(list), schema_text(max_len, sanitize =), schema_ref(type),
// schema_path(type), schema_msg(), list_of(schema), map_of(key, value) and row(type). BYOND owns the names text() and path(), so those two are spelled
// schema_text() and schema_path().



/// Compiled once from the declarations and never deleted in a round: a reference to one cannot pin a deleted object (relations proposal D8).
LIFECYCLE_KEEP_UNLESS_FORCED(/datum/schema)
/// One declared kind of value. Immutable once built.
/datum/schema
	var/kind as text|null
	var/min as num|null
	var/max as num|null
	var/step as num|null
	/// enum: the list of choices, or a PROC_REF text naming a holder proc that returns it.
	var/choices //: list(text|path|num|/datum = json|path|/datum|/icon)|null
	/// flags: the declared flag values.
	var/list/flag_values //: list(num)
	var/max_len as num|null
	var/sanitize = SANITIZE_NONE as num
	/// ref / path / row: the type the value must be (or descend from).
	var/type_of //: path|list(path)|null
	/// List elements, map values or extra fields in an open record.
	var/datum/schema/member
	/// one_of: candidate schemas. tuple: one schema per position.
	var/list/alternatives //: list(/datum/schema)
	/// Named record columns, keyed by the exact wire field name.
	var/list/columns //: list(text = /datum/schema)
	/// TRUE when null is also a value (a `|null` in the field's annotation).
	var/allow_null = FALSE as num
	var/datum/schema/key_schema
	var/default //: json|path|/datum|/client|null
	var/has_default = FALSE as num
	/// normalize = a holder proc name (x(datum/act/A, value)): run after validation, returns the value to store.
	var/normalize //: text|/proc|null
	var/on_invalid //: num|null
	var/reason //: msg|null
	var/persist = FALSE as num
	/// The source text the declaration macro kept ("num(0, MAX_PUMP_PRESSURE, step = 1)"), for the range text.
	var/source_text //: text|null

/proc/bool(default = null as num) as /datum/schema
	var/datum/schema/S = new
	S.kind = SCHEMA_BOOL
	S.on_invalid = ON_INVALID_REJECT
	schema_default(S, default)
	return S

/// A whole number. Bounds are optional: int() alone is any integer.
/proc/int(min = null as num, max = null as num, default = null as num) as /datum/schema
	var/datum/schema/S = new
	S.kind = SCHEMA_INT
	S.min = min
	S.max = max
	S.on_invalid = ON_INVALID_CLAMP
	schema_default(S, default)
	return S

/// A number; `step` snaps the value to a grid.
/proc/num(min = null as num, max = null as num, step = null as num, default = null as num) as /datum/schema
	var/datum/schema/S = new
	S.kind = SCHEMA_NUM
	S.min = min
	S.max = max
	S.step = step
	S.on_invalid = ON_INVALID_CLAMP
	schema_default(S, default)
	return S

/// One of a list of ids or texts. The list may be a PROC_REF text naming a holder proc that returns it, for choices known at runtime.
/proc/enum(choices /*: list(text|num|path|/datum) */, default /*: text|num|path|/datum|null */ = null) as /datum/schema
	var/datum/schema/S = new
	S.kind = SCHEMA_ENUM
	S.choices = choices
	S.on_invalid = ON_INVALID_REJECT
	schema_default(S, default)
	return S

/// A bitmask of the declared flags: at most 24 (DM numbers are exact to 24 bits).
/proc/flags(list/flag_values /*: list(num) */, default = null as num) as /datum/schema
	var/datum/schema/S = new
	S.kind = SCHEMA_FLAGS
	S.flag_values = flag_values
	S.on_invalid = ON_INVALID_REJECT
	if(length(flag_values) > 24)
		declare_report("flags(): [length(flag_values)] flags declared, at most 24 fit a DM number")
	schema_default(S, default)
	return S

/// A string no longer than max_len; sanitize = names a rule from the closed list.
/proc/schema_text(max_len = null as num, sanitize = SANITIZE_NONE as num, default = null as text) as /datum/schema
	var/datum/schema/S = new
	S.kind = SCHEMA_TEXT
	S.max_len = max_len
	S.sanitize = sanitize
	S.on_invalid = ON_INVALID_REJECT
	schema_default(S, default)
	return S

/// The thing a window's ref names: a handle_of() handle a payload carried (a number, or its text in a href), else a plain REF() text a payload still carries.
/proc/resolve_window_ref(value /*: num|text|path */) as /datum
	READS_FROM() // a ref names a thing when a choice is made, never cached
	if(isnum(value))
		return handle_get(value)
	if(!istext(value))
		return null
	var/datum/D = handle_get(value)
	if(D)
		return D
	return locate(value)

/// An entity of that type, held as a handle.
/proc/schema_ref(type /*: path|list(path)|null */, default /*: /datum|/client|list(json)|null */ = null) as /datum/schema
	var/datum/schema/S = new
	S.kind = SCHEMA_REF
	S.type_of = type
	S.on_invalid = ON_INVALID_REJECT
	schema_default(S, default)
	return S

/// A type path that descends from `type`.
/proc/schema_path(type /*: path */, default /*: path|null */ = null) as /datum/schema
	var/datum/schema/S = new
	S.kind = SCHEMA_PATH
	S.type_of = type
	S.on_invalid = ON_INVALID_REJECT
	schema_default(S, default)
	return S

/// A compiled proc or verb reference. Names used by PROC_REF() are text.
/proc/schema_callable() as /datum/schema
	var/datum/schema/S = new
	S.kind = SCHEMA_CALLABLE
	S.on_invalid = ON_INVALID_REJECT
	return S

/proc/schema_file() as /datum/schema
	var/datum/schema/S = new
	S.kind = SCHEMA_FILE
	S.on_invalid = ON_INVALID_REJECT
	return S

/// A refusal reason: null, or a /datum/msg type path (MSG(cover/closed)), or a msg_text() list for text only known at run time.
/proc/schema_msg() as /datum/schema
	var/datum/schema/S = new
	S.kind = SCHEMA_MSG
	S.type_of = /datum/msg
	S.on_invalid = ON_INVALID_REJECT
	return S

/// Any value at all, entities included: the declaration of a var that carries whatever its producer hands it (a hook's reply, a config entry's
/// number, text or list, a script's result, an asset's file until it is registered). It is the one honest spelling of "no single kind" for a var
/// that is not a long-lived holder of entities (a var that keeps an entity is a relation: ref_one(), owns_one()). The `untyped` lint accepts it
/// for a call's result and still reports an atom or datum assigned to it.
/proc/schema_any(default = null as num) as /datum/schema
	var/datum/schema/S = new
	S.kind = SCHEMA_ANY
	S.on_invalid = ON_INVALID_REJECT
	schema_default(S, default)
	return S

/// Lists, maps and open records keep a shared schema for their member values.
/proc/schema_collection(kind as text, datum/schema/member) as /datum/schema
	var/datum/schema/S = new
	S.kind = kind
	S.member = member // ALLOW(ownership): an engine record owned by its own end path (a flyweight, or a record the framework tears down)
	S.on_invalid = ON_INVALID_REJECT
	return S

/// A list whose members have the given schema.
/proc/list_of(datum/schema/member, default = null as num) as /datum/schema
	var/datum/schema/S = schema_collection(SCHEMA_LIST, member)
	schema_default(S, default)
	return S

/// An associative list whose keys and values have the given schemas.
/proc/map_of(datum/schema/key_schema, datum/schema/value_schema, default = null as num) as /datum/schema
	var/datum/schema/S = schema_collection(SCHEMA_MAP, value_schema)
	S.key_schema = key_schema // ALLOW(ownership): an engine record owned by its own end path (a flyweight, or a record the framework tears down)
	schema_default(S, default)
	return S

/// A typed record row, such as a SQL row, whose own vars carry schemas.
/proc/row(type /*: path */, default = null as num) as /datum/schema
	var/datum/schema/S = new
	S.kind = SCHEMA_ROW
	S.type_of = type
	S.on_invalid = ON_INVALID_REJECT
	schema_default(S, default)
	return S

/// JSON is a recursive data domain. A type path, live object, resource,
/// or a cycle inside an otherwise valid list must never pass this check.
/proc/schema_json() as /datum/schema
	var/datum/schema/S = new
	S.kind = SCHEMA_JSON
	S.allow_null = TRUE
	S.on_invalid = ON_INVALID_REJECT
	return S

/proc/schema_json_fits(value, list/ancestors = null) as num
	if(isnull(value) || istext(value))
		return TRUE
	if(isnum(value))
		return value == value && value > -INFINITY && value < INFINITY
	if(!islist(value))
		return FALSE
	if(!ancestors)
		ancestors = list()
	if(value in ancestors)
		return FALSE
	ancestors.Add(list(value))
	var/list/container = value
	var/valid = TRUE
	for(var/key in container)
		if(!schema_json_fits(key, ancestors) || (istext(key) && !schema_json_fits(container[key], ancestors)))
			valid = FALSE
			break
	ancestors.Cut(length(ancestors))
	return valid

/// A finite tree of ordinary lists with the same leaf domain at every level.
/proc/schema_nested(datum/schema/leaf) as /datum/schema
	return schema_collection(SCHEMA_NESTED, leaf)

/// Keep the walk off the call stack. A list on the current path is a cycle.
/// A sibling may reuse an already validated list without walking it again.
/proc/schema_nested_fits(value, datum/schema/leaf, boundary = FALSE as num) as num
	if(!islist(value) || !leaf)
		return FALSE
	var/list/path = list(value)
	var/list/positions /*: list(num) */ = list(1)
	var/list/finished = list()
	while(length(path))
		var/depth = length(path)
		var/list/current = path[depth]
		var/position = positions[depth]
		if(position > 2 * length(current))
			finished += list(current)
			path.len--
			positions.len--
			continue
		positions[depth] = position + 1
		var/item = current[(position + position % 2) / 2]
		// Odd positions visit each member. Even positions visit the value
		// attached to a key, if present. A numeric key addresses a position.
		if(!(position % 2))
			if(isnum(item) || isnull(item))
				continue
			item = current[item]
			if(isnull(item))
				continue
		if(islist(item))
			if(item in path)
				return FALSE
			if(!(item in finished))
				path += list(item)
				positions += 1
		else if(isnull(item))
			if(!leaf.allow_null)
				return FALSE
		else
			// Check leaves in place. Boundary conversions would validate a
			// replacement value while leaving the original in the caller's list.
			if(boundary && isnum(item) && (item >= INFINITY || item <= -INFINITY))
				return FALSE
			var/list/checked = schema_check(leaf, item)
			if(checked[1] == SCHEMA_REJECT || checked[1] != item)
				return FALSE
	return TRUE

/// A record is closed unless extras supplies the schema for additional text keys.
/// In an open record only, a nullable column may also be absent.
/proc/schema_record(list/columns /*: list(text = /datum/schema) */, datum/schema/extras = null) as /datum/schema
	var/datum/schema/S = schema_collection(SCHEMA_RECORD, extras)
	S.columns = columns.Copy()
	return S

/// A fixed-width positional row. Slots may use any existing schema.
/proc/schema_tuple(... /*: /datum/schema */) as /datum/schema
	var/datum/schema/S = new
	S.kind = SCHEMA_TUPLE
	S.alternatives = args.Copy()
	S.on_invalid = ON_INVALID_REJECT
	return S

/// A value that fits one of several schemas: a union of a field annotation (`//: path|text`).
/proc/schema_one_of(... /*: /datum/schema */) as /datum/schema
	var/datum/schema/S = new
	S.kind = SCHEMA_ONE_OF
	S.alternatives = args.Copy()
	S.on_invalid = ON_INVALID_REJECT
	return S

/// The schema, null also allowed (a `|null` in a field annotation).
/proc/schema_nullable(datum/schema/S) as /datum/schema
	S.allow_null = TRUE
	return S

/proc/schema_default(datum/schema/S, default /*: json|path|/datum|/client|null */) as null
	if(!isnull(default))
		S.default = default
		S.has_default = TRUE

// ---- the declarations ----

GLOBAL_LIST_EMPTY(schemas) /* type -> list(var -> /datum/schema); built on first use */ //: list(path = list(text = /datum/schema))
GLOBAL_VAR_INIT(schemas_built, FALSE) //: num|null

/// Builds the schemas from the field annotations (`//:` on a var's declaration line), compiled into one table by `analyze gen
/// field_types` (code/engine/_generated/field_types.dm): each row is list(declaring type, var name, schema, options, source text).
/proc/schemas_build() as null
	GLOB.schemas_built = TRUE
	var/list/rows /*: list(tuple(path, text, /datum/schema, record(default = json|path|/datum|/client|null)|null, text)) */ = field_type_rows()
#if defined(UNIT_TESTS) || defined(SPACEMAN_DMM)
	rows = rows + field_type_test_rows()
#endif
	for(var/list/row as anything in rows)
		var/type = row[1]
		var/var_name = row[2]
		var/datum/schema/S = row[3]
		if(!istype(S))
			declare_report("[type].[var_name]: the field annotation did not build a schema")
			continue
		S.source_text = row[5]
		schema_apply_options(S, row[4], type, var_name)
		var/list/by_var = GLOB.schemas[type]
		if(!by_var)
			by_var = list()
			GLOB.schemas[type] = by_var
		by_var[var_name] = S

/// default =, normalize =, persist =, on_invalid =, reason = of a declaration.
/proc/schema_apply_options(datum/schema/S, list/opts /*: record(default = json|path|/datum|/client|null, normalize = text|/proc|null, persist = num|null, on_invalid = num|null, reason = msg|null, * = json|path|/datum|/client|/proc) */, type /*: path */, var_name as text) as null
	for(var/name in opts)
		switch(name)
			if("default")
				S.default = opts["default"]
				S.has_default = TRUE
			if("normalize")
				S.normalize = opts["normalize"]
			if("persist")
				S.persist = !!opts["persist"]
			if("on_invalid")
				S.on_invalid = opts["on_invalid"]
			if("reason")
				S.reason = opts["reason"]
			else
				declare_report("[type].[var_name]: unknown annotation option '[name]'")
	if(S.has_default)
		var/list/problem = schema_check(S, S.default)
		if(problem[1] == SCHEMA_REJECT || problem[2])
			declare_report("[type].[var_name]: the annotation's default [S.default] does not satisfy the schema ([problem[2] || "rejected"])")

/// The schema of `type`'s var (the nearest ancestor that declares it), or null.
/proc/schema_of(type /*: path */, var_name as text) as /datum/schema
	if(!islist(GLOB?.schemas))
		return null
	if(!GLOB.schemas_built)
		schemas_build()
	var/datum/schema/found = null
	var/best = 0
	for(var/declared_type in GLOB.schemas)
		var/list/by_var /*: list(text = /datum/schema) */ = GLOB.schemas[declared_type]
		if(by_var[var_name] && ispath(type, declared_type))
			var/depth = length(splittext("[declared_type]", "/"))
			if(depth > best)
				best = depth
				found = by_var[var_name]
	return found

// ---- checking ----

/**
 * Checks `value` against S. Returns list(value to store or SCHEMA_REJECT, note) where note is null when the value was fine, or a short
 * text when it was clamped, rounded or snapped. A number outside its range is clamped (on_invalid = ON_INVALID_CLAMP) and any other
 * failure is rejected, unless on_invalid says otherwise. `boundary` is TRUE for input that arrives from a player, a UI arg or a
 * request: an int refuses a fractional number there instead of rounding it.
 */
PROC_SUMMARY(/proc/schema_check) // vars[] / call() dispatcher: the walk cannot enter it; what it reaches is declared by the handlers it dispatches
/proc/schema_check(datum/schema/S, value, boundary = FALSE as num, datum/holder = null) as /list /*returns: tuple(json|path|/datum|/client|/proc|/icon|/file|/sound|/image|/matrix|nested(num|text|path|/datum|/client|/file|/proc|/icon|null), text|null)*/
	if(S.allow_null && isnull(value))
		return list(null, null)
	switch(S.kind)
		if(SCHEMA_NESTED)
			if(!schema_nested_fits(value, S.member, boundary))
				return list(SCHEMA_REJECT, "expected an acyclic list with matching leaves")
			return list(value, null)
		if(SCHEMA_JSON)
			if(!schema_json_fits(value))
				return list(SCHEMA_REJECT, "not a JSON value")
			return list(value, null)
		if(SCHEMA_RECORD)
			if(!islist(value) || (!S.member && length(value) != length(S.columns)))
				return list(SCHEMA_REJECT, "expected a record of [length(S.columns)] fields")
			var/list/record_input = value
			var/list/record_out = list()
			var/record_note
			for(var/key in S.columns)
				if(!(key in record_input))
					var/datum/schema/column = S.columns[key]
					if(S.member && column.allow_null)
						continue
					return list(SCHEMA_REJECT, "missing field [key]")
				var/list/field_result = schema_check(S.columns[key], record_input[key], boundary, holder)
				if(field_result[1] == SCHEMA_REJECT)
					return list(SCHEMA_REJECT, "field [key]: [field_result[2]]")
				record_out[key] = field_result[1]
				record_note = record_note || field_result[2]
			if(S.member)
				for(var/key in record_input)
					if(!istext(key))
						return list(SCHEMA_REJECT, "expected a text field name")
					if(key in S.columns)
						continue
					var/list/extra_result = schema_check(S.member, record_input[key], boundary, holder)
					if(extra_result[1] == SCHEMA_REJECT)
						return list(SCHEMA_REJECT, "field [key]: [extra_result[2]]")
					record_out[key] = extra_result[1]
					record_note = record_note || extra_result[2]
			return list(record_out, record_note)
		if(SCHEMA_TUPLE)
			if(!islist(value) || length(value) != length(S.alternatives))
				return list(SCHEMA_REJECT, "expected a row of [length(S.alternatives)] values")
			var/list/tuple_input = value
			var/list/tuple_out = list()
			var/tuple_note
			for(var/position in 1 to length(S.alternatives))
				var/list/slot_result = schema_check(S.alternatives[position], tuple_input[position], boundary, holder)
				if(slot_result[1] == SCHEMA_REJECT)
					return list(SCHEMA_REJECT, "row position [position]: [slot_result[2]]")
				tuple_out.Add(list(slot_result[1]))
				tuple_note = tuple_note || slot_result[2]
			return list(tuple_out, tuple_note)
		if(SCHEMA_ONE_OF)
			var/first_reason = null
			for(var/datum/schema/alternative as anything in S.alternatives)
				var/list/fit = schema_check(alternative, value, boundary, holder)
				if(fit[1] != SCHEMA_REJECT)
					return fit
				first_reason = first_reason || fit[2]
			return list(SCHEMA_REJECT, "[value] fits none of the alternatives ([first_reason])")
		if(SCHEMA_BOOL)
			if(value == TRUE || value == FALSE)
				return list(value ? TRUE : FALSE, null)
			return list(SCHEMA_REJECT, "[value] is not a boolean")
		if(SCHEMA_INT, SCHEMA_NUM)
			if(boundary && istext(value))
				value = text2num(value) // a client sends "3" as often as 3 (the old UI_ARG_NUM read both)
			if(!isnum(value) || value != value || (boundary && (value >= INFINITY || value <= -INFINITY))) // NaN, or infinite from a player
				return list(SCHEMA_REJECT, "[value] is not a number")
			var/note = null
			var/v = value
			if(S.kind == SCHEMA_INT && v != round(v))
				if(boundary)
					return list(SCHEMA_REJECT, "[value] is not a whole number")
				v = round(v + 0.5) // an internal write rounds to the nearest whole number
				note = "rounded [value] to [v]"
			if(S.kind == SCHEMA_NUM && S.step)
				var/snapped = round(v - (S.min || 0), S.step) + (S.min || 0)
				if(snapped != v)
					note = note || "snapped [value] to [snapped]"
					v = snapped
			if(!isnull(S.min) && v < S.min)
				if(S.on_invalid == ON_INVALID_REJECT)
					return list(SCHEMA_REJECT, "[value] is below [S.min]")
				note = "clamped [value] to [S.min]"
				v = S.min
			if(!isnull(S.max) && v > S.max)
				if(S.on_invalid == ON_INVALID_REJECT)
					return list(SCHEMA_REJECT, "[value] is above [S.max]")
				note = "clamped [value] to [S.max]"
				v = S.max
			return list(v, note)
		if(SCHEMA_ENUM)
			var/list/choices = S.choices
			if(istext(choices) && holder)
				choices = call_named(holder, choices)
			if(islist(choices) && !(value in choices))
				return list(SCHEMA_REJECT, "[value] is not one of the choices")
			return list(value, null)
		if(SCHEMA_FLAGS)
			if(!isnum(value))
				return list(SCHEMA_REJECT, "[value] is not a flag mask")
			var/mask = 0
			for(var/f in S.flag_values)
				mask |= f
			if(value & ~mask)
				return list(SCHEMA_REJECT, "[value] sets undeclared flags")
			return list(value, null)
		if(SCHEMA_TEXT)
			if(boundary && isnum(value) && value == value)
				value = num2text(value, 16) // a window sends a typed-in or selected number (a handle too) for a text field: its whole-number text, never the 6-digit "1.04858e+06" form
			if(!istext(value))
				return list(SCHEMA_REJECT, "[value] is not text")
			var/t = value
			switch(S.sanitize)
				if(SANITIZE_PLAIN)
					t = sanitize(t, S.max_len || MAX_MESSAGE_LEN)
				if(SANITIZE_NAME)
					t = sanitize(t, S.max_len || MAX_NAME_LEN)
			if(S.max_len && length(t) > S.max_len)
				return list(SCHEMA_REJECT, "longer than [S.max_len] characters")
			return list(t, (t != value) ? "sanitized" : null)
		if(SCHEMA_REF)
			if(boundary && (istext(value) || isnum(value)))
				value = resolve_window_ref(value) // a window sends a ref as its handle (or a text: the entity it names (null when it names none)
			if(isnull(value) || schema_ref_fits(S, value))
				return list(value, null)
			return list(SCHEMA_REJECT, "[value] is not a [S.type_of]")
		if(SCHEMA_PATH)
			if(boundary && istext(value))
				value = text2type(value) // a window sends a type as its text
			if(ispath(value) && (!S.type_of || ispath(value, S.type_of)))
				return list(value, null)
			return list(SCHEMA_REJECT, "[value] is not a path under [S.type_of]")
		if(SCHEMA_CALLABLE)
			if(!istext(value) && !istype(value, /datum) && (findtext("[value]", "/proc/") || findtext("[value]", "/verb/")))
				return list(value, null)
			return list(SCHEMA_REJECT, "[value] is not a proc or verb reference")
		if(SCHEMA_FILE)
			if(isfile(value))
				return list(value, null)
			return list(SCHEMA_REJECT, "[value] is not a file")
		if(SCHEMA_MSG)
			if(isnull(value) || (ispath(value) && ispath(value, /datum/msg)))
				return list(value, null)
			if(islist(value))
				var/list/text_msg = value
				if(length(text_msg) && text_msg[1] == "msg_text")
					return list(value, null)
			return list(SCHEMA_REJECT, "[value] is not a message path under /datum/msg")
		if(SCHEMA_ANY)
			return list(value, null)
		if(SCHEMA_ROW)
			if(isdatum(value) && (!S.type_of || istype(value, S.type_of)))
				return list(value, null)
			return list(SCHEMA_REJECT, "[value] is not a [S.type_of] row")
		if(SCHEMA_LIST)
			if(!islist(value))
				return list(SCHEMA_REJECT, "[value] is not a list")
			var/list/in_list = value
			var/list/out = list()
			var/list_note = null
			for(var/member in in_list)
				var/list/checked = schema_check(S.member, member, boundary, holder)
				if(checked[1] == SCHEMA_REJECT)
					return list(SCHEMA_REJECT, "a member: [checked[2]]")
				out += list(checked[1])
				list_note = list_note || checked[2]
			return list(out, list_note)
		if(SCHEMA_MAP)
			if(!islist(value))
				return list(SCHEMA_REJECT, "[value] is not a list")
			var/list/in_map = value
			var/list/map_out = list()
			var/map_note = null
			for(var/k in in_map)
				var/list/checked_key = schema_check(S.key_schema, k, boundary, holder)
				if(checked_key[1] == SCHEMA_REJECT)
					return list(SCHEMA_REJECT, "a key: [checked_key[2]]")
				var/list/checked_value = schema_check(S.member, in_map[k], boundary, holder)
				if(checked_value[1] == SCHEMA_REJECT)
					return list(SCHEMA_REJECT, "a value: [checked_value[2]]")
				map_out[checked_key[1]] = checked_value[1]
				map_note = map_note || checked_key[2] || checked_value[2]
			return list(map_out, map_note)
	return list(value, null)

/// Does `value` fit a schema_ref(): a datum of the declared type, one of several types (a list of paths), or a /client or /list when the declared type is that? No type
/// declared: any datum.
/proc/schema_ref_fits(datum/schema/S, value) as num
	var/types = S.type_of
	if(isnull(types))
		return isdatum(value)
	if(islist(types))
		for(var/type in types)
			if(istype(value, type))
				return TRUE
		return FALSE
	return istype(value, types)

GLOBAL_VAR_INIT(schema_last_note, null) //: text|null
GLOBAL_LIST_EMPTY(schema_log_state) /* "[type]|[var]" -> list(last full line time, suppressed count) */ //: list(text = list(num))
GLOBAL_VAR(schema_log_capture) //: list(text)|null

/**
 * A setter's write: the value to store for `var_name` of `holder`, validated and normalised, or SCHEMA_REJECT. A number outside its
 * range was clamped (and logged); any other failure leaves the old value (logged). A var with no schema passes through.
 */
/proc/schema_write(datum/holder, var_name as text, value) /*returns: param(value)|json|path|/datum|/client|/file|/icon|/proc*/
	var/datum/schema/S = schema_of(holder.type, var_name)
	if(!S)
		return value
	var/list/checked = schema_check(S, value, FALSE, holder)
	if(checked[1] == SCHEMA_REJECT)
		schema_log(holder, var_name, "[var_name] [checked[2]]: write refused")
		return SCHEMA_REJECT
	if(checked[2])
		schema_log(holder, var_name, "[var_name] [checked[2]]")
	return schema_normalized(S, holder, checked[1])

/// Boundary input (a UI arg, a prompt answer, a request field): checked before anything reads it. Returns list(value or SCHEMA_REJECT,
/// reason text or null). An int refuses a fractional number; a number outside its range is clamped.
/proc/schema_input(datum/schema/S, value, datum/holder = null) as /list /*returns: tuple(json|path|/datum|/client|/proc|/icon|/file|/sound|/image|/matrix|nested(num|text|path|/datum|/client|/file|/proc|/icon|null), text|null)*/
	var/list/checked = schema_check(S, value, TRUE, holder)
	if(checked[1] == SCHEMA_REJECT)
		return list(SCHEMA_REJECT, checked[2])
	return list(holder ? schema_normalized(S, holder, checked[1]) : checked[1], checked[2])

/// The normalizer of the schema over a validated value (holder proc x(datum/act/A, value)).
/proc/schema_normalized(datum/schema/S, datum/holder, value) /*returns: param(value)|json|path|/datum|/client|/file|/icon|/proc*/
	if(!S.normalize || !holder)
		return value
	var/datum/act/eval/A = take(/datum/act/eval)
	A.holder = holder // ALLOW(ownership): an engine record owned by its own end path (a flyweight, or a record the framework tears down)
	. = call_named(holder, S.normalize, A, value)
	A.release()

/// Writes one line about a clamp or a refusal: the first for a (type, var) in full, then one summary per SCHEMA_LOG_INTERVAL with a count.
/proc/schema_log(datum/holder, var_name as text, message as text) as null
	var/key = "[holder.type]|[var_name]"
	var/list/state /*: list(num) */ = GLOB.schema_log_state[key]
	var/now = world.time
	if(!state)
		GLOB.schema_log_state[key] = list(now, 0)
		schema_log_line(holder, "SCHEMA: [holder.type] [message]")
		return
	if(now - state[1] >= SCHEMA_LOG_INTERVAL)
		var/count = state[2]
		state[1] = now
		state[2] = 0
		schema_log_line(holder, "SCHEMA: [holder.type] [message][count ? " ([count] more in the last [SCHEMA_LOG_INTERVAL / 10]s)" : ""]")
		return
	state[2]++

/proc/schema_log_line(datum/holder, line as text) as null
	if(islist(GLOB.schema_log_capture))
		var/list/capture /*: list(text) */ = GLOB.schema_log_capture
		capture += line
	log_world(line)
	TEST_REC_LOG(null, null, null, null, holder, line)

// ---- range text ----

/**
 * The range text of the schema of `type`'s var, as the generated UI type's doc comment spells it: "num 0..MAX_PUMP_PRESSURE step 1". It is
 * read from the source text of the declaration, so a define keeps its name instead of its value.
 */
/proc/schema_range_text(type /*: path */, var_name as text) as text
	var/datum/schema/S = schema_of(type, var_name)
	if(!S)
		return null
	return schema_describe(S)

/proc/schema_describe(datum/schema/S) as text
	var/list/arg_texts /*: list(null|text) */ = schema_source_args(S.source_text)
	switch(S.kind)
		if(SCHEMA_INT, SCHEMA_NUM)
			var/min_text = "[S.min]"
			var/max_text = "[S.max]"
			var/step_text = S.step ? "[S.step]" : null
			if(length(arg_texts))
				var/positional = 0
				for(var/t in arg_texts)
					var/at = findtext(t, "=")
					if(at)
						var/name = trim(copytext(t, 1, at))
						var/value = trim(copytext(t, at + 1))
						if(name == "step")
							step_text = value
						else if(name == "min")
							min_text = value
						else if(name == "max")
							max_text = value
					else
						positional++
						if(positional == 1)
							min_text = t
						else if(positional == 2)
							max_text = t
						else if(positional == 3 && S.kind == SCHEMA_NUM)
							step_text = t
			var/range = (isnull(S.min) && isnull(S.max)) ? "" : " [isnull(S.min) ? "" : min_text]..[isnull(S.max) ? "" : max_text]"
			return "[S.kind][range][step_text ? " step [step_text]" : ""]"
		if(SCHEMA_TEXT)
			return "text[S.max_len ? " max [S.max_len]" : ""]"
		if(SCHEMA_ENUM)
			return "enum"
		if(SCHEMA_ANY)
			return "any value"
	return S.kind

/// The top-level arguments of a declaration's source text "num(0, MAX, step = 1)": a list of trimmed argument texts, or null.
/proc/schema_source_args(source_text as text) as /list /*returns: list(null|text)*/
	if(!istext(source_text))
		return null
	var/open = findtext(source_text, "(")
	var/close = findlasttext(source_text, ")")
	if(!open || !close || close < open)
		return null
	var/inner = copytext(source_text, open + 1, close)
	var/list/out /*: list(null|text) */ = list()
	var/depth = 0
	var/start = 1
	for(var/i in 1 to length(inner))
		var/c = copytext(inner, i, i + 1)
		if(c == "(")
			depth++
		else if(c == ")")
			depth--
		else if(c == "," && depth == 0)
			out += trim(copytext(inner, start, i))
			start = i + 1
	var/last = trim(copytext(inner, start))
	if(length(last))
		out += last
	return out

// ---- the by-name writer's refusals ----

/// Every (type, var) the by-name writer has refused this round, "type:var" -> the logged line. A refusal is a bug (a declared type that does
/// not tell the truth, or a writer handing the wrong kind): the unit-test runner fails the test during which one first appears.
GLOBAL_LIST_EMPTY(by_name_refusals) //: list(text = text)

/// A generated set_var_by_name() branch refused `value` for `name` (code/engine/_generated/var_setters.dm): the value is not of the var's declared
/// kind (an object of its type, a list, a number, a text, or null). Logs the first refusal per type and var, and returns FALSE for the writer.
/proc/var_write_refused(datum/D, name as text, value) as num
	// Each (type, var) refused once already, so the log names it once (the writers retry the same values: a trait, a firemode, a decoder).
	var/key = "[D.type]:[name]"
	if(GLOB.by_name_refusals[key] && !islist(GLOB.declare_report_capture))
		return FALSE
	var/kind = "another value"
	if(isdatum(value))
		var/datum/as_datum = value
		kind = "a [as_datum.type]"
	else if(ispath(value))
		kind = "a type path"
	else if(islist(value))
		kind = "a list"
	else if(isnum(value))
		kind = "a number"
	else if(istext(value))
		kind = "a text"
	var/line = "BY-NAME WRITE: [D.type].[name] refused [value] ([kind]): not of the declared kind"
	// A test that writes wrong kinds on purpose takes the refusals as declaration reports (declare_report()'s capture), not as bugs.
	var/list/capture /*: list(text) */ = GLOB.declare_report_capture
	if(islist(capture))
		capture += line
		return FALSE
	GLOB.by_name_refusals[key] = line
	log_world(line)
	return FALSE
