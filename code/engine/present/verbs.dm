// Verb entries and granted verbs (doc/rewrite/final_api.html, section 13 "Verbs and abilities"): the one declaration of a verb a type or a capability has,
// kept in the verb store (code/engine/present/verb_store.dm), which stays the only writer of a verbs list.
//
//   CAPABILITIES(/mob/living/simple_mob/vore/wolf)
//       verb_entry(/mob/living/proc/set_size, login = TRUE)           on a mob once a player has had it (the old DECLARE_LOGIN_VERB)
//       verb_entry(/mob/living/proc/ventcrawl)                         on every instance from init (DECLARE_VERB)
//       verb_entry(/obj/item/clothing/proc/recolour_channels, when = nameof(recolourable))   while the condition holds (DECLARE_VERB_IF)
//       verb_entry(/mob/verb/toggle_gun_mode, hidden = TRUE)           never on an instance: hides what the type inherits (DECLARE_VERB_HIDE)
//
//   grant(M, granted_verb(/mob/living/proc/ventcrawl), source)         a runtime verb: on M while `source` holds it
//   grant(M, granted_verb(/mob/verb/observe, hidden = TRUE), source)   a runtime hide
//   revoke(M, granted_verb(/mob/living/proc/ventcrawl), source)
//
// A type-level entry is part of the type: applied when an instance initializes (and at Login for login = TRUE), with no per-instance store entry. A `when =`
// condition is a var (or condition tree) of the instance whose changes the change layer publishes; the entry re-evaluates on each, through a synthesized
// on_change hook, so a setter writing the var is all the type does (the old DECLARE_VERB_IF needed a verb_store_refresh() after every write; that call still
// works). An entry inside a capability is a grant: applied for as long as the capability's activation lives and gone with it, so a verb granted through a
// capability, an op's grants() or a while_slotted() ends with its source. `on = ON_SOURCE` puts the verb on the activation's source instead of its holder
// (an item's own verb, listed while a mob carries it: held_verb()); `name =` / `desc =` rename the verb (VERB_NAMED).
//
// Which panel tab a verb is listed under is the verb's own category (`set category = ...`, the VERB_CAT_* defines): the store tells the client's stat panel
// when a verb is added or removed. A verb a gameplay ability starts is an op (menu()) under "Abilities"; a verb entry is for what the client does.

/// verb_entry(path, login =, when =, hidden =, name =, desc =, on =): see the header.
/proc/verb_entry(verb_path /*: /proc */, login = FALSE as num, when /*: text|/proc|/datum/entry|num|list(json|/datum/entry|/proc) */ = null, hidden = FALSE as num, name = null as text, desc = null as text, on = ON_HOLDER as num, when_proc = null as text) as /datum/entry
	PROC_SLOT(when_proc)
	if(isnull(verb_path) || istext(verb_path))
		declare_report("verb_entry(): the first argument must be a verb or proc path, got [isnull(verb_path) ? "null" : "[verb_path]"]")
		return null
	if(hidden && (login || !isnull(when)))
		declare_report("verb_entry([verb_path]): a hidden verb has neither login nor when")
		return null
	return entry_make(ENTRY_VERB, null, list("path" = verb_path, "login" = login, "when" = cond_with_proc(when, when_proc), "hidden" = hidden, "name" = name, "desc" = desc, "on" = on))

/// The store key of a verb entry: the path, or the VERB_NAMED key when it renames the verb.
/proc/verb_entry_key(datum/entry/E) /*returns: text|/proc|path*/
	var/name = E.args["name"]
	if(isnull(name))
		return E.args["path"]
	return verb_named_key(E.args["path"], name, E.args["desc"])

// ---- type-level entries ----

/// A type's verb entries, split once: always (list of keys), login, whens (key -> condition), hidden. Shared; never written after the build.
/datum/verb_entry_set
	var/list/always //: list(/proc)
	var/list/login //: list(/proc)
	var/list/whens //: list(/proc = list(/datum/entry))
	var/list/hidden //: list(/proc = num)
	/// always, hidden and the whens' keys together, in that order, built on first use: the keys verb_entries_init() syncs. Never written after.
	var/list/sync_keys //: list(text)

GLOBAL_LIST_EMPTY(verb_entry_sets) /* type -> /datum/verb_entry_set, or null for a type with none */ //: list(path = /datum/verb_entry_set|null)

/// The verb entries of `holder`'s type (a type-level capability's included), or null when it declares none.
/proc/verb_entries_of(atom/holder) as /datum/verb_entry_set
	if(!GLOB.verb_entry_sets)
		return null // the globals are still being built
	if(holder.type in GLOB.verb_entry_sets)
		return GLOB.verb_entry_sets[holder.type]
	var/datum/type_table/T = table_of(holder)
	if(T == table_empty())
		return null // the globals are still being built: nothing is declared yet, nothing is cached
	var/datum/verb_entry_set/S
	for(var/datum/centry/C as anything in compiled_entries(T, ENTRY_VERB))
		var/datum/entry/E = C.item
		if(!S)
			S = new
		var/key = verb_entry_key(E)
		if(E.args["hidden"])
			LAZYOR(S.hidden, key)
		else if(E.args["login"])
			LAZYOR(S.login, key)
		else if(!isnull(E.args["when"]))
			LAZYSET(S.whens, key, E.args["when"])
		else
			LAZYOR(S.always, key)
	GLOB.verb_entry_sets[holder.type] = S
	return S

/// The verb store's rule for a type-level entry: FALSE when the type hides `key`, TRUE when an entry puts it on `owner` now (always; a `when` that holds; login with a
/// player), null when the type's entries say nothing (what the type inherits or another source grants stands).
/proc/verb_entries_want(atom/owner, key) as num
	var/datum/verb_entry_set/S = verb_entries_of(owner)
	if(!S)
		return null
	if(S.hidden && (key in S.hidden))
		return FALSE
	if(S.always && (key in S.always))
		return TRUE
	if(S.whens && (key in S.whens))
		return change_condition(owner, S.whens[key]) ? TRUE : null
	if(S.login && (key in S.login))
		var/mob/M = owner
		return (istype(M) && M.key) ? TRUE : null
	return null

/// Instance init: the entries that hold now are on the instance (one write), the hidden ones off.
/proc/verb_entries_init(atom/holder) as null
	var/datum/verb_entry_set/S = verb_entries_of(holder)
	if(!S)
		return
	var/list/keys = S.sync_keys
	if(isnull(keys))
		keys = list()
		keys |= S.always
		keys |= S.hidden
		if(S.whens)
			keys |= S.whens
		S.sync_keys = keys
	if(length(keys))
		verb_store_sync(holder, keys)

/// Login: the entries of login = TRUE are on the mob now that a player has it (verb_store_login() calls this).
/proc/verb_entries_login(mob/M) as null
	var/datum/verb_entry_set/S = verb_entries_of(M)
	if(S?.login)
		verb_store_sync(M, S.login)

/// The wake of a verb entry's `when =`: the condition changed value, so every conditional entry of the holder re-evaluates.
/proc/verb_entries_changed(datum/act/A) as null
	var/datum/act_holder = A.holder
	if(!istype(act_holder, /atom))
		return
	var/atom/holder = act_holder
	if(QDELETED(holder))
		return
	var/datum/verb_entry_set/S = verb_entries_of(holder)
	if(S?.whens)
		verb_store_sync(holder, S.whens)

/// The change hook of one `when =` verb entry: ANY change of its condition runs verb_entries_changed(). Built once per entry (hooks.dm asks for it).
/proc/verb_entry_hook_entry(datum/entry/E) as /datum/entry
	var/static/list/made /*: list(text = /datum/entry) */ = list()
	var/datum/entry/known = made[E.sig]
	if(!known)
		known = entry_make(ENTRY_ON_CHANGE, null, list("cond" = E.args["when"], "edge" = ANY), list(then(GLOBAL_PROC_REF(verb_entries_changed))))
		made[E.sig] = known
	return known

// ---- entries of a capability: a grant ----

/datum/entry_engine/verb_entry_grant
	kind = ENTRY_VERB

/datum/entry_engine/verb_entry_grant/validate(datum/activation/A, datum/entry/E)
	if(E.args["login"] || !isnull(E.args["when"]))
		return "verb_entry() inside a capability is a grant that ends with it: login and when are for a type's own entries (use an enclosing when() block)"
	return null

/// Where a granted verb lands: on = ON_SOURCE puts it on the activation's source (an item's own verb) while the holder has the activation, else on the
/// holder. The verb store reads the live activations (verb_activations_want()), so an activation ending takes the verb away with it.
/proc/verb_entry_target(datum/activation/A, datum/entry/E) /*returns: num|/datum*/
	return (E.args["on"] == ON_SOURCE) ? A.source : A.holder()

/datum/entry_engine/verb_entry_grant/apply(datum/activation/A, datum/entry/E, datum/centry/C)
	var/datum/target = verb_entry_target(A, E)
	if(!isdatum(target) || QDELETED(target))
		return FALSE
	verb_store_sync(target, list(verb_entry_key(E)))
	return TRUE

/datum/entry_engine/verb_entry_grant/remove(datum/activation/A, datum/entry/E)
	var/datum/target = verb_entry_target(A, E)
	if(!isdatum(target) || QDELETED(target))
		return
	verb_store_sync(target, list(verb_entry_key(E))) // the activation is already dead: the store reads the live ones

// ---- granted_verb(): a verb as a capability ----

CAPABILITY_DEF(granted_verb, CAP_GRANTED_VERB, key = verb_path, verb_path /*: /proc|null */ = null, verb_name /*: text|null */ = null, verb_desc /*: text|null */ = null, on /*: num */ = ON_HOLDER, hidden /*: num */ = FALSE)

/// grant(E, granted_verb(path), source): the verb is on E while `source` holds it (`hidden = TRUE`: off E while it holds it). It is a one-entry capability (a verb_entry), so every way a capability ends
/// ends it: revoke(), the source's deletion, lasts =, a while_slotted() scope.
/datum/capability/def/granted_verb/entries()
	return list(verb_entry(verb_path, name = verb_name, desc = verb_desc, on = on, hidden = hidden))
