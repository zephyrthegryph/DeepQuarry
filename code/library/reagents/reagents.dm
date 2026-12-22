// reagents(...) (doc/rewrite/final_api.html, section 11 "Reagents and food"; doc/rewrite/reagents.md): the holder's reagent holder and what
// it starts with. The final form of the old DECLARE_REAGENTS family (deleted), written in the type's CAPABILITIES block:
//
//   CAPABILITIES(/obj/item/reagent_containers)
//       reagents(nameof(volume))                                          // a holder as big as the type's `volume` var
//
//   CAPABILITIES(/obj/item/reagent_containers/food/snacks/donut)
//       configure(reagents(add = list(REAGENT_ID_NUTRIMENT = 3, REAGENT_ID_SUGAR = 2)))   // adds to what the type inherits
//
//   CAPABILITIES(/obj/item/extinguisher/mini)
//       configure(reagents(starts = list(REAGENT_ID_FIREFOAM = 150)))     // replaces the inherited contents
//
//   CAPABILITIES(/obj/item/thing/dry)
//       without(CAP_REAGENTS)                                             // no holder at all
//
// Params:
//   volume       units: a number, or nameof(var) read from the holder at init (a mapped or edited volume).
//   volume_proc  PROC_REF(x): a holder proc answering the units at init, in place of `volume`.
//   starts       list(REAGENT_ID_X = amount): the contents. Under configure() it REPLACES what was inherited (and drops inherited `add`s).
//   add          list(REAGENT_ID_X = amount): more contents. Under configure() it MERGES into what was inherited, amounts summing, the way
//                every DECLARE_REAGENTS line added to its parent's.
//   tint         colour the holder from its starting contents (pills, patches). Only when it starts with declared contents.
//   holder       the /datum/reagents subtype of the holder (the distillery's /datum/reagents/distilling), or nameof(var) holding it.
//   starts_from  list(nameof(id var) = amount): a reagent named by a holder var (a shower's spray, a blood pack's blood), put in first. The
//                amount is a number, nameof(var) or proc_value(PROC_REF(x)); its data is keyed by nameof(id var) in `data` (or by the id).
//   contents_from  nameof(var): a holder var holding a list(REAGENT_ID_X = amount), added after `add`. Data as for the other contents.
//   contents_proc  PROC_REF(x): a holder proc answering that list at init, in place of `contents_from` (a rolled recipe: rolls() runs before
//                this, so a proc reading a rolled var sees its value).
//   last         list(REAGENT_ID_X = amount): contents added after everything else, so they take what room the rest left (a snack's own
//                nutriment tops up after its recipe's reagents). Amounts and configure() merging as for `add`.
//   data         list(REAGENT_ID_X = data): the data the reagent is added with (a food's taste list, a culture's blood data). The value is a
//                list, nameof(var) read from the holder at init (a type's `nutriment_desc`), or proc_value(PROC_REF(x)), a holder proc
//                answering it (made per instance). Under configure() it merges per reagent id.
// An amount in `starts` or `add` may also be nameof(var) or proc_value(PROC_REF(x)) answered at init (a food's `nutriment_amt`); an amount
// of 0 or less adds nothing. Under configure() a computed amount and a number both count: their sum is added. Text is always a var name.
//
// Timing: the holder is made in the capability's preinit hook, which runs at the root of /atom/Initialize() where the old declaration table
// ran: a subtype's Initialize() sees the filled holder right after `. = ..()`, and reagent_container()'s init (later) finds it made.
// Memory: one interned definition per distinct declaration; an instance owns only its /datum/reagents.

CAPABILITY_TYPE(reagents, CAP_REAGENTS, /datum/capability/lib/reagents, key = NONE, volume /*: num|text */ = 0, starts /*: list(text|path = num)|null */ = null, add /*: list(text|path = num)|null */ = null, tint /*: num */ = FALSE, holder /*: path|text|null */ = null, starts_from /*: list(text)|null */ = null, data /*: list(text = num|text|path)|null */ = null, last /*: list(text|path = num)|null */ = null, contents_from /*: text|null */ = null, volume_proc /*: text|null */ = null, contents_proc /*: text|null */ = null)

/// Disable reuse of a single dose's inertness proof independently of multi-entry templates.
GLOBAL_VAR_INIT(reagent_single_template, TRUE) //: num|null

/datum/capability/lib/reagents
	holder_hooks = HOLDER_HOOK_PREINIT
	/// starting_template()'s answer for `template_regime`: the shared id -> amount list, or null when no template is valid. A null regime means unasked.
	var/tmp/template_cache //: list(text = num)|null
	var/tmp/template_regime as text|null
	/// The template's units: a holder smaller than this is filled add by add (each add clamps to the space left).
	var/tmp/template_total = 0 as num

/// configure(reagents(...)): `add` merges into the inherited adds (amounts sum), `starts` replaces the contents and drops inherited adds.
/datum/capability/lib/reagents/reconfigure_ctor(list/ctor, list/changes)
	for(var/name in changes)
		var/value = changes[name]
		switch(name)
			if("add", "last")
				var/list/inherited = ctor[name]
				var/list/merged = islist(inherited) ? inherited.Copy() : list()
				for(var/id in value)
					var/amount = value[id] || 1
					var/list/had = merged[id]
					if(isnull(had))
						merged[id] = amount
					else if(isnum(had) && isnum(amount))
						merged[id] = had + amount
					else
						// A computed amount (nameof() or proc_value()) and another part: keep both, summed at init.
						merged[id] = (islist(had) && !proc_value_handler(had) ? had.Copy() : list(had)) + list(amount)
				ctor[name] = merged
			if("data")
				var/list/inherited_data = ctor["data"]
				var/list/merged_data = islist(inherited_data) ? inherited_data.Copy() : list()
				for(var/id in value)
					merged_data[id] = value[id]
				ctor["data"] = merged_data
			if("starts")
				ctor["starts"] = value
				ctor -= "add"
			// A volume (or contents) given either way replaces the inherited one given the other way.
			if("volume")
				ctor["volume"] = value
				ctor -= "volume_proc"
			if("volume_proc")
				ctor["volume_proc"] = value
				ctor -= "volume"
			if("contents_from")
				ctor["contents_from"] = value
				ctor -= "contents_proc"
			if("contents_proc")
				ctor["contents_proc"] = value
				ctor -= "contents_from"
			else
				ctor[name] = value

/datum/capability/lib/reagents/on_holder_preinit(datum/act/eval/A)
	var/atom/holder = A.holder
	if(!isatom(holder))
		stack_trace("reagents(): [holder] ([holder?.type]) is not an atom; only atoms have reagents")
		return
	var/max_volume = reagents_volume_of(holder)
	var/holder_type = (istext(src.holder) && (src.holder in holder.vars)) ? holder.get_var_by_name(src.holder) : src.holder // nameof(var): the holder's own type var
	holder.create_reagents(max_volume, ispath(holder_type, /datum/reagents) ? holder_type : /datum/reagents)
	// A starting set no transformation can take (every rule needs a reagent or catalyst it lacks) settles to nothing: each add skips its settle.
	var/list/template /*: list(text = num) */ = starting_template(holder, max_volume)
	if(template)
		fill_starting(holder, template)
		return
	var/list/ids = declared_ids(holder)
	var/inert = !isnull(ids) && reagents_set_inert(holder.reagents.xform_regime(), ids)
	var/total = 0
	for(var/id_var in starts_from)
		var/id = holder.get_var_by_name(id_var)
		var/amount = reagents_amount_of(holder, starts_from[id_var])
		if(!id || amount <= 0)
			continue
		total += amount
		// The data of a reagent named by a var is keyed by that var's name (data = list(nameof(id var) = ...)), or by the id itself.
		holder.reagents.add_reagent(id, amount, (data && !isnull(data[id_var])) ? reagents_data_of(holder, id_var) : reagents_data_of(holder, id), inert)
	var/declared = FALSE
	for(var/id in starts)
		var/amount = reagents_amount_of(holder, starts[id])
		if(amount <= 0)
			continue
		total += amount
		declared = TRUE
		holder.reagents.add_reagent(id, amount, reagents_data_of(holder, id), inert)
	for(var/id in add)
		var/amount = reagents_amount_of(holder, add[id])
		if(amount <= 0)
			continue
		total += amount
		declared = TRUE
		holder.reagents.add_reagent(id, amount, reagents_data_of(holder, id), inert)
	if(contents_from || contents_proc)
		var/list/rolled = contents_proc ? call_named(holder, contents_proc) : holder.get_var_by_name(contents_from) // contents_proc: a callback field
		for(var/id in rolled)
			var/amount = reagents_amount_of(holder, rolled[id])
			if(amount <= 0)
				continue
			total += amount
			declared = TRUE
			holder.reagents.add_reagent(id, amount, reagents_data_of(holder, id), inert)
	for(var/id in last)
		var/amount = reagents_amount_of(holder, last[id])
		if(amount <= 0)
			continue
		total += amount
		declared = TRUE
		holder.reagents.add_reagent(id, amount, reagents_data_of(holder, id), inert)
	if(declared)
		tint_holder(holder)
	if(total > max_volume)
		WARNING("[holder]([holder.type]) declares more reagents ([total]) than its volume ([max_volume])")

/// The starting reagents as one ordered id -> amount list when they are the same for every holder of this declaration (numbers only: no var or
/// proc amounts, no data, no starts_from or contents_from), fit this holder's volume and settle to nothing; else null and the holder is filled
/// add by add. Worked out once per declaration and regime, and shared: fill_from_template() only reads it.
/datum/capability/lib/reagents/proc/starting_template(atom/holder, max_volume as num) as /list /*returns: list(text = num)*/
	if(starts_from || contents_from || contents_proc || data)
		return null
	var/regime = holder.reagents.xform_regime()
	if(template_regime != regime)
		build_template(regime)
	if(!template_cache || template_total > max_volume)
		return null
	// Reuse the proof of inertness for a single constant dose as well.
	// Do not drop zero-amount ids from the ordinary declaration check.
	if(length(template_cache) == 1 && (!GLOB.reagent_single_template || length(starts) + length(add) + length(last) != 1))
		return null
	return template_cache

/datum/capability/lib/reagents/proc/build_template(regime as text) as /list /*returns: list(text = num)*/
	var/list/built = list()
	var/total = 0
	for(var/list/part in list(starts, add, last))
		for(var/id in part)
			var/amount = part[id]
			if(isnull(amount))
				amount = 1
			if(!isnum(amount) || (id in built))
				return remember_template(regime, null)
			if(amount <= 0)
				continue
			built[id] = amount
			total += amount
	if(!reagents_set_inert(regime, built))
		return remember_template(regime, null)
	template_total = total
	return remember_template(regime, built)

/datum/capability/lib/reagents/proc/remember_template(regime as text, list/built /*: list(text = num) */) as /list /*returns: list(text = num)*/
	template_regime = regime
	template_cache = built
	return built || null

/// A holder filled from its declaration's template in one pass; an empty declaration starts empty (nothing added, nothing told of a change).
/datum/capability/lib/reagents/proc/fill_starting(atom/holder, list/template) as null
	if(!length(template))
		return
	if(length(template) == 1)
		// Keep the normal link, initialization, capacity check and change
		// callback. Only the repeated id scan, sort and regime lookup go.
		var/id = template[1]
		BOOT_PHASE_COUNT("reagents: single inert dose")
		holder.reagents.add_reagent(id, template[id], null, TRUE)
	else
		holder.reagents.fill_from_template(template)
	tint_holder(holder)

/// tint = TRUE: the holder takes the colour of what it was filled with.
/datum/capability/lib/reagents/proc/tint_holder(atom/holder) as null
	if(tint)
		BOOT_PHASE_BEGIN(bp_tint)
		holder.set_color(holder.reagents.get_color())
		BOOT_PHASE_END(bp_tint, "reagents: tint_holder", holder)

/// The ids this declaration puts in `holder`, or null when it takes a computed contents_from list.
/datum/capability/lib/reagents/proc/declared_ids(atom/holder) as /list /*returns: list(text)*/
	. = list()
	for(var/id_var in starts_from)
		var/id = holder.get_var_by_name(id_var)
		if(id)
			. |= id
	for(var/id in starts)
		. |= id
	for(var/id in add)
		. |= id
	if(contents_from || contents_proc)
		return null // a recipe answered at init is read once, by the add: such a holder settles after every add as it always did
	for(var/id in last)
		. |= id

/// The volume the declaration gives this holder: a number, a holder var named by nameof(), or its volume_proc's answer.
/datum/capability/lib/reagents/proc/reagents_volume_of(atom/holder) as num
	var/value = volume
	if(volume_proc)
		value = call_named(holder, volume_proc) // a callback field
	else if(istext(value))
		value = holder.get_var_by_name(value)
	return isnum(value) ? value : 0

/// One declared amount: a number (null means 1), nameof(var) or proc_value(PROC_REF(x)) read from the holder, or a list of such parts summed.
/datum/capability/lib/reagents/proc/reagents_amount_of(atom/holder, value /*: num|text|list(json)|null */) as num
	if(isnull(value))
		return 1
	var/handler = proc_value_handler(value)
	if(handler)
		value = call_named(holder, handler) // a proc_value() leaf of the declaration
	else if(islist(value))
		var/sum = 0
		for(var/part in value)
			sum += reagents_amount_of(holder, part)
		return sum
	else if(istext(value))
		value = holder.get_var_by_name(value)
	return isnum(value) ? value : 0

/// The data reagent `id` is added with: `data[id]`, a list as written, or read from the holder (nameof(var) or proc_value(PROC_REF(x))).
/datum/capability/lib/reagents/proc/reagents_data_of(atom/holder, id as text) /*returns: json|path|/datum*/
	if(!data)
		return null
	var/value = data[id]
	var/handler = proc_value_handler(value)
	if(handler)
		return call_named(holder, handler) // a proc_value() leaf of the declaration
	if(istext(value))
		return holder.get_var_by_name(value)
	return value

/// A mob that does not take what a belly made refuses a holder whose contents came from one (a dose, a drink, an injection, a feeding).
/proc/belly_liquid_refused(atom/holder, atom/target) as num
	if(!istype(target, /mob))
		return FALSE
	var/mob/M = target
	return M.refuses_belly_liquid(holder)

/// Whether this mob refuses a holder whose contents came from a belly. Nothing is a belly's before the content layer says so.
/mob/proc/refuses_belly_liquid(atom/holder) as num
	return FALSE

/// Whether no transformation of `regime` can fire on a holder holding only `ids`: every rule indexed under one of them needs a reagent or a catalyst
/// outside the set (xform_matches() asks for all of them), so the settle after each add would find nothing. Cached per regime and set.
/proc/reagents_set_inert(regime as text, list/ids /*: list(text) */) as num
	if(!length(ids))
		return TRUE
	var/list/sorted = sortList(ids.Copy())
	return CACHED(reagents_set_inert, "[regime]|[jointext(sorted, ",")]")

DECLARE_SHARED_CACHE(reagents_set_inert, GLOBAL_PROC_REF(reagents_set_inert_build), SC_NEVER) //: list(text = num)

/proc/reagents_set_inert_build(key) as num
	var/bar = findtext(key, "|")
	var/regime = copytext(key, 1, bar)
	if(isnum(text2num(regime)))
		regime = text2num(regime)
	var/list/ids /*: list(text) */ = splittext(copytext(key, bar + 1), ",")
	var/list/lookup = xform_bucket_table(MEDIUM_REAGENTS, regime)
	for(var/id in ids)
		for(var/datum/xform/X as anything in lookup[id])
			var/possible = TRUE
			for(var/need in X.reagent_takes)
				if(!(need in ids))
					possible = FALSE
					break
			if(possible)
				for(var/need in X.reagent_catalysts)
					if(!(need in ids))
						possible = FALSE
						break
			if(possible)
				return FALSE
	return TRUE
