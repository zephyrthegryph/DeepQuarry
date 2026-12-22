// Look layers (doc/rewrite/final_api.html, section 13 "Look"): look_layer(name, when =) entries on a type or a capability. A layer is drawn while
// its condition holds, through the look builder (look.part: the icon state "<base>-<name>" when the icon has it), so a cover's open state is
// `look_layer(LOOK_COVER_OPEN, when = COVER_OPEN)` and nothing else. The condition is read when the look is drawn: a condition used for matching.
//
// A capability key that changes redraws its holder (capability_key_changed -> look_key_changed): the layers a key gates need no call after the setter.

/// look_layer(name, when = condition): the layer is part of the holder's look while the condition holds.
/proc/look_layer(layer_name as text, when = null as num|text, under = FALSE as num, list/reads /*: list(text) */ = null, when_proc = null as text) as /datum/entry
	PROC_SLOT(when_proc)
	if(!istext(layer_name) || !length(layer_name))
		declare_report("look_layer(): the first argument is the layer's name (a LOOK_* text), got [isnull(layer_name) ? "null" : "[layer_name]"]")
		return null
	return entry_make(ENTRY_LOOK_LAYER, null, list("layer" = layer_name, "when" = cond_with_proc(when, when_proc), "under" = under, "reads" = reads))

/**
 * look_glow(glow, when = condition): the holder casts a light while the condition holds (no condition: always). `glow` is a GLOW(range, power, color)
 * value, or a handler (PROC_REF / CAP_PROC) that returns one, read when the look is drawn; its reads are the handler's declared reads, so a light
 * that follows a tracked var (a lamp's colour) redraws when the var changes. A type that starts lit declares it here instead of setting
 * light_range on the type: `look_glow(GLOW(2, 1, "#ff0000"))`. A draw() that also calls look.glow() wins (the type's own draw runs after its entries).
 */
/proc/look_glow(glow, when = null as text, list/reads /*: list(text|/datum/native_read) */ = null, when_proc = null as text) as /datum/entry
	PROC_SLOT(when_proc)
	if(!islist(glow) && !istext(glow))
		declare_report("look_glow(): the first argument is a GLOW(range, power, color) or a PROC_REF returning one, got [isnull(glow) ? "null" : "[glow]"]")
		return null
	return entry_make(ENTRY_LOOK_LAYER, null, list("glow" = glow, "when" = cond_with_proc(when, when_proc), "under" = FALSE, "reads" = reads))

/datum/type_table
	/// 1 when the table has a look_layer entry, 0 when not, null before anybody asked (see look_table_has_layers).
	var/look_layers_known as num|null

/// Does the type's table (or an activation on the holder) carry a look_layer? Cached per table.
/proc/look_table_has_layers(datum/type_table/T) as num
	if(isnull(T.look_layers_known))
		T.look_layers_known = length(compiled_entries(T, ENTRY_LOOK_LAYER)) ? 1 : 0
	return T.look_layers_known

/// The names of the layers that are part of `holder`'s look now, in order, each once.
/proc/look_layers_of(datum/holder) as /list /*returns: list(text)*/
	if(!holder || QDELETED(holder))
		return list()
	return look_layer_rows_read(holder)[1]

/// One walk of the holder's look_layer() rows (its table's, then each running granted definition's): list(layer names in order, each once; the glow
/// of the last look_glow() row that holds, or null). A draw reads both from one walk, with no row record made per entry; each row is evaluated in a
/// context of its own, as look_layers_of() and look_glow_of() do.
/proc/look_layer_rows_read(datum/holder) as /list /*returns: tuple(list(text), list(num|text|list(num)|null)|null)*/
	var/list/names = list()
	var/list/glow = null
	var/datum/type_table/T = table_of(holder)
	for(var/datum/centry/C as anything in compiled_entries(T, ENTRY_LOOK_LAYER))
		glow = look_layer_row_read(holder, C.item, C.owner ? T.caps[C.owner] : null, null, C.whens, names, glow)
	for(var/datum/activation/act as anything in holder.rx?.activations)
		if(act.dead || !act.runs || T.caps[act.def.key])
			continue
		var/list/rows = act.def.look_layer_rows // read in place: the call is made only the first time a definition is seen
		if(isnull(rows))
			rows = def_look_layer_rows(act.def)
		for(var/datum/centry/C as anything in rows)
			glow = look_layer_row_read(holder, C.item, act.def, act, C.whens, names, glow)
	return list(names, glow)

/// The look_layer() rows of a definition's plan (most have none: an observe() hook, a stat contribution), kept on the interned definition so a
/// draw walks only the rows, not every entry of every grant its holder carries.
/proc/def_look_layer_rows(datum/capability/def) as /list /*returns: list(/datum/centry)*/
	var/list/rows = def.look_layer_rows
	if(isnull(rows))
		rows = list()
		for(var/datum/centry/C as anything in activation_plan(def))
			var/datum/table_item = C.item
			if(istype(table_item, /datum/entry))
				var/datum/entry/E = table_item
				if(E.kind == ENTRY_LOOK_LAYER)
					rows += C
		def.look_layer_rows = rows
	return rows

/datum/capability
	/// def_look_layer_rows(): the plan's look_layer() rows, made on first use (a definition and its plan never change once interned).
	var/tmp/list/look_layer_rows //: list(/datum/centry)

/// Reads one look_layer() row into `names` and returns the glow so far (this row's when it holds and gives one).
/proc/look_layer_row_read(datum/holder, datum/entry/E, datum/capability/def, datum/activation/act, list/whens /*: list(/datum/entry) */, list/names /*: list(text) */, list/glow) as /list /*returns: list(num|text|list(num)|null)*/
	var/source = E.args["layer"]
	var/row_glow = E.args["glow"]
	if(isnull(source) && isnull(row_glow))
		return glow
	var/datum/act/op/A = take(/datum/act/op)
	A.holder = holder // ALLOW(ownership): a pooled transient: reset on release
	A.cap = def
	A.activation = act // ALLOW(ownership): a pooled transient: reset on release
	A.target = holder
	var/holds = TRUE
	for(var/datum/entry/W as anything in whens)
		if(!op_cond(A, W.args["cond"]))
			holds = FALSE
			break
	if(holds)
		holds = op_cond(A, E.args["when"])
	if(holds)
		if(!isnull(source))
			var/list/row_names = list()
			examine_row_text(A, source, row_names) // a layer name is text, or a handler's answer (CAP_PROC / PROC_REF) in the same forms an examine line takes
			for(var/layer_name in row_names)
				names |= layer_name
		if(!isnull(row_glow))
			if(istext(row_glow))
				row_glow = op_call(A, row_glow)
			if(islist(row_glow))
				glow = row_glow
	A.release()
	return glow

/// Draws every active layer into `look` (called from /atom/proc/draw after the legacy capabilities draw theirs).
/proc/look_layers_draw(atom/holder, datum/look/look) as null
	if(!look_table_has_layers(table_of(holder)) && !length(holder.rx?.activations))
		return
	var/list/read = look_layer_rows_read(holder)
	for(var/layer_name in read[1])
		look.part(layer_name)
	if(read[2])
		look.glow(read[2])

/// The GLOW(range, power, color) the holder's look_glow() rows give now (the last row that holds wins), or null when none holds.
/proc/look_glow_of(datum/holder) as /list /*returns: list(num|text|list(num)|null)*/
	if(!holder || QDELETED(holder))
		return null
	for(var/datum/present_row/R as anything in present_rows(holder, ENTRY_LOOK_LAYER))
		var/glow = R.entry.args["glow"]
		if(isnull(glow))
			continue
		var/datum/act/op/A = present_context(holder, R, null)
		if(present_row_holds(holder, R, A))
			if(istext(glow))
				glow = op_call(A, glow)
			if(islist(glow))
				. = glow
		A.release()

/// A capability key of `holder` changed: when its look reads keys, the look is redrawn. Called from capability_key_changed().
/proc/look_key_changed(datum/holder) as null
	if(!isatom(holder) || QDELETED(holder))
		return
	if(look_table_has_layers(table_of(holder)))
		state_changed(holder)

/// How the look applies a dir to its holder; the atom layer answers with set_dir() (the atom layer in code/content/).
/atom/proc/look_set_dir(new_dir /*: num */) as null
	return

/// How the look applies a base icon_state; the atom layer answers with set_icon_state(), which publishes it (the atom layer in code/content/).
/atom/proc/look_set_icon_state(new_state) as null
	return

/// How the look applies a base icon file; the atom layer answers with set_icon(), which publishes it (the atom layer in code/content/).
/atom/proc/look_set_icon(new_icon /*: /icon|text */) as null
	return

/// How the look applies an invisibility level; the atom layer answers with set_invisibility(), which publishes it (the atom layer in code/content/).
/atom/proc/look_set_invisibility(new_invisibility /*: num */) as null
	return

/// How the look applies a colour; the atom layer answers with set_color(), which publishes it (code/domains/world_model/atom/atom_visual.dm).
/atom/proc/look_set_color(new_color) as null
	return

/// How the look applies an alpha; the atom layer answers with set_alpha(), which publishes it (code/domains/world_model/atom/atom_visual.dm).
/atom/proc/look_set_alpha(new_alpha /*: num */) as null
	return

/// How the look applies a plane; the atom layer answers with set_plane(), which publishes it (code/domains/world_model/atom/atom_visual.dm).
/atom/proc/look_set_plane(new_plane /*: num */) as null
	return

/// How the look applies a layer; the atom layer answers with set_layer(), which publishes it (code/domains/world_model/atom/atom_visual.dm).
/atom/proc/look_set_layer(new_layer /*: num */) as null
	return

/// How the look applies a ground offset; the atom layer answers with set_pixel_offset(), which publishes it (code/domains/world_model/atom/atom_visual.dm).
/atom/proc/look_set_pixel_offset(new_x /*: num */, new_y /*: num */) as null
	return
