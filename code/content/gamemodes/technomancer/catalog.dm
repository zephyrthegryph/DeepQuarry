#define ALL_SPELLS "All"

GLOBAL_LIST_INIT(all_technomancer_spells, subtypesof(/datum/technomancer/spell)) //: list(path)
GLOBAL_LIST_INIT(all_technomancer_equipment, subtypesof(/datum/technomancer/equipment)) //: list(path)
GLOBAL_LIST_INIT(all_technomancer_consumables, subtypesof(/datum/technomancer/consumable)) //: list(path)
GLOBAL_LIST_INIT(all_technomancer_assistance, subtypesof(/datum/technomancer/assistance)) //: list(path)

/datum/technomancer
	var/name = "technomancer thing" as text
	var/desc = "If you can see this, something broke." as text
	var/cost = 100 as num
	var/hidden = 0 as num
	var/obj_path = null //: path|null
	var/ability_icon_state = null as text|null

/datum/technomancer/spell
	var/category = ALL_SPELLS as text
	var/enhancement_desc = null as text|null
	var/spell_power_desc = null as text|null

/obj/item/technomancer_catalog
	name = "catalog"
	desc = "A \"book\" featuring a holographic display, metal cover, and miniaturized teleportation device, allowing the user to \
	requisition various things from... wherever they came from."
	icon = 'icons/obj/storage.dmi'
	icon_state ="scientology" //placeholder
	w_class = ITEMSIZE_SMALL
	var/budget = 1000 as num
	var/max_budget = 1000 as num
	var/mob/living/carbon/human/owner = null
	var/list/spell_instances //: list(/datum/technomancer/spell)
	var/list/equipment_instances //: list(/datum/technomancer/equipment)
	var/list/consumable_instances //: list(/datum/technomancer/consumable)
	var/list/assistance_instances //: list(/datum/technomancer/assistance)
	var/tab = 4 as num // Info tab, so new players can read it before doing anything.
	var/spell_tab = ALL_SPELLS as text
	var/universal = FALSE as num // Allows non-technomancers to use this catalog

CAPABILITIES(/obj/item/technomancer_catalog)
	setup(PROC_REF(set_up))
	ref_one(nameof(owner))
	configure(item_worn(slots = SLOT_BELT))
	owns_many(nameof(assistance_instances))
	owns_many(nameof(consumable_instances))
	owns_many(nameof(equipment_instances))
	owns_many(nameof(spell_instances))
	interface("TechnomancerCatalog", title = "Catalog")
	ui_shape(tab = int(), spell_tab = schema_text(), budget = num(), max_budget = num(), spell_categories = list_of(schema_text()), spells = list_of(row(name = schema_text(), desc = schema_text(), cost = num(), spell_power_desc = schema_text(), enhancement_desc = schema_text(), category = schema_text(), hidden = bool())), equipment = list_of(row(name = schema_text(), desc = schema_text(), cost = num())), consumables = list_of(row(name = schema_text(), desc = schema_text(), cost = num())), assistance = list_of(row(name = schema_text(), desc = schema_text(), cost = num())))
	without("ui_open")
	op("tab_choice", ui_act("tab_choice", arg("tab", num())), needs(req_capable(), req(PROC_REF(owner_refusal))), then(PROC_REF(ui_act_tab_choice)))
	op("spell_category", ui_act("spell_category", arg("category", schema_text(4096))), needs(req_capable(), req(PROC_REF(owner_refusal))), then(PROC_REF(ui_act_spell_category)))
	op("spell_choice", ui_act("spell_choice", arg("name", schema_text(4096))), needs(req_capable(), req(PROC_REF(owner_refusal))), then(PROC_REF(ui_act_spell_choice)))
	op("item_choice", ui_act("item_choice", arg("name", schema_text(4096))), needs(req_capable(), req(PROC_REF(owner_refusal))), then(PROC_REF(ui_act_item_choice)))
	op("refund_functions", ui_act("refund_functions"), needs(req_capable(), req(PROC_REF(owner_refusal))), then(PROC_REF(ui_act_refund_functions)))
	op("self", in_hand(), label("Use"), then(PROC_REF(interaction_self)))
	op("item", item(/obj/item), label("Use"), needs(req(PROC_REF(can_refund_holds))), then(PROC_REF(interaction_item)))

/obj/item/technomancer_catalog/apprentice
	name = "apprentice's catalog"
	budget = 700
	max_budget = 700

/obj/item/technomancer_catalog/universal
	name = "universal catalog"
	desc = "A catalog to be used with the 'Universal Core', its contents shamelessly \
	copied by an unknown designer from some group of 'technomancers' or another.<br>\
	The back of the book has " + span_italics("'Export Edition'") + " stamped on it."
	budget = 700
	max_budget = 700
	universal = TRUE

// Proc: bind_to_owner()
// Parameters: 1 (new_owner - mob that the book is trying to bind to)
// Description: Links the catalog to hopefully the technomancer, so that only they can access it.
/obj/item/technomancer_catalog/proc/bind_to_owner(mob/living/carbon/human/new_owner) as null
	if(!owner && (antag_technomancers().is_antagonist(new_owner.mind) || universal)) // Universal catalogs
		rel_set(src, nameof(owner), new_owner)

// Proc: New()
// Parameters: 0
// Description: Sets up the catalog, as shown below.
// Proc: set_up()
// Parameters: 0
// Description: Instantiates all the catalog datums for everything that can be bought.
/obj/item/technomancer_catalog/proc/set_up() as null
	if(!length(spell_instances))
		for(var/S in GLOB.all_technomancer_spells)
			rel_add(src, nameof(spell_instances), new S())
	if(!length(equipment_instances))
		for(var/E in GLOB.all_technomancer_equipment)
			rel_add(src, nameof(equipment_instances), new E())
	if(!length(consumable_instances))
		for(var/C in GLOB.all_technomancer_consumables)
			rel_add(src, nameof(consumable_instances), new C())
	if(!length(assistance_instances))
		for(var/A in GLOB.all_technomancer_assistance)
			rel_add(src, nameof(assistance_instances), new A())

/obj/item/technomancer_catalog/apprentice/set_up()
	..()
	for(var/datum/technomancer/assistance/apprentice/A in assistance_instances)
		rel_remove(src, nameof(assistance_instances), A)

// Proc: show_categories()
// Parameters: 1 (category - the category link to display)
// Description: Shows an href link to go to a spell subcategory if the category is not already selected, otherwise is bold, to reduce
// code duplicating.
// TGUI migration: full structured data, no embedded
// byond:// hrefs. All actions dispatched via tgui_act.

/// Old attack_self.
/obj/item/technomancer_catalog/proc/interaction_self(datum/act/op/A) as num
	var/mob/user = A.actor
	if(!user)
		return TRUE
	if(owner && user != owner)
		to_chat(user, span_danger("\The [src] knows that you're not the original owner, and has locked you out of it!"), type = MESSAGE_TYPE_WARNING)
		return TRUE
	else if(!owner)
		bind_to_owner(user)
	user.set_machine(src)
	tgui_interact(user)
	return TRUE

/obj/item/technomancer_catalog/ui_data(datum/act/eval/A)
	var/list/data = list()
	data["tab"] = tab
	data["spell_tab"] = spell_tab
	data["budget"] = budget
	data["max_budget"] = max_budget
	var/list/merged_1 /*: list(text = list(list(text = num|text))|list(text)) */ = ui_data_obj_item_technomancer_catalog(A.actor, null, null)
	if(islist(merged_1))
		for(var/merged_key_1 in merged_1)
			data[merged_key_1] = merged_1[merged_key_1]
	return data

/// /obj/item/technomancer_catalog's window data.
/obj/item/technomancer_catalog/proc/ui_data_obj_item_technomancer_catalog(mob/user, datum/tgui/ui, datum/tgui_state/state) as /list /*returns: list(text = list(list(text = num|text))|list(text))*/
	var/list/data /*: list(text = list(list(text = num|text))|list(text)) */ = list()
	data["spell_categories"] = list(ALL_SPELLS, OFFENSIVE_SPELLS, DEFENSIVE_SPELLS, UTILITY_SPELLS, SUPPORT_SPELLS)
	var/list/spells /*: list(list(text = num|text)) */ = list()
	for(var/datum/technomancer/spell/s in spell_instances)
		spells += list(list(
			"name" = s.name,
			"desc" = s.desc,
			"cost" = s.cost,
			"spell_power_desc" = s.spell_power_desc || "",
			"enhancement_desc" = s.enhancement_desc || "",
			"category" = s.category,
			"hidden" = !!s.hidden,
		))
	data["spells"] = spells
	var/list/equipment /*: list(list(text = num|text)) */ = list()
	for(var/datum/technomancer/equipment/e in equipment_instances)
		equipment += list(list("name" = e.name, "desc" = e.desc, "cost" = e.cost))
	data["equipment"] = equipment
	var/list/consumables /*: list(list(text = num|text)) */ = list()
	for(var/datum/technomancer/consumable/c in consumable_instances)
		consumables += list(list("name" = c.name, "desc" = c.desc, "cost" = c.cost))
	data["consumables"] = consumables
	var/list/assistance /*: list(list(text = num|text)) */ = list()
	for(var/datum/technomancer/assistance/a in assistance_instances)
		assistance += list(list("name" = a.name, "desc" = a.desc, "cost" = a.cost))
	data["assistance"] = assistance
	return data

/// The catalog's window buttons answer only its owner, a human holding it or standing next to it on the floor.
/obj/item/technomancer_catalog/proc/owner_refusal(datum/act/op/A) /*returns: text|path*/
	var/mob/acting_mob = A.actor
	if(!istype(acting_mob, /mob/living/carbon/human))
		return /datum/msg/req_silent
	var/mob/living/carbon/human/H = acting_mob
	if(H != owner)
		return "\The [src] won't allow you to do that, as you don't own \the [src]!"
	if(loc != H && !(in_range(src, H) && isturf(loc)))
		return /datum/msg/req_silent
	return null

/// Every window button of the catalog runs this first: the owner is now using it.
/obj/item/technomancer_catalog/proc/ui_gate(datum/act/op/A) as num
	var/mob/user = A.actor
	user.set_machine(src)
	return TRUE

/obj/item/technomancer_catalog/proc/ui_act_tab_choice(datum/act/op/A, tab_arg as num) as num
	if(!ui_gate(A))
		return FALSE
	set_tab(tab_arg)
	return TRUE

/obj/item/technomancer_catalog/proc/ui_act_spell_category(datum/act/op/A, category as text) as num
	if(!ui_gate(A))
		return FALSE
	set_spell_tab(category)
	return TRUE

/obj/item/technomancer_catalog/proc/ui_act_spell_choice(datum/act/op/A, name as text) as num
	var/mob/user = A.actor
	if(!ui_gate(A))
		return FALSE
	var/mob/living/carbon/human/H = user
	H.set_machine(src)
	var/datum/technomancer/new_spell = null
	for(var/datum/technomancer/spell/s in spell_instances)
		if(s.name == name)
			new_spell = s
			break
	var/obj/item/technomancer_core/core = null
	if(istype(H.get_equipped_item(SLOT_ID_BACK), /obj/item/technomancer_core))
		core = H.get_equipped_item(SLOT_ID_BACK)
	if(new_spell && core)
		if(new_spell.cost <= budget)
			if(!core.has_spell(new_spell))
				set_budget(budget - new_spell.cost)
				to_chat(H, span_notice("You have just bought [new_spell.name]."))
				core.add_spell(new_spell.obj_path, new_spell.name, new_spell.ability_icon_state)
			else
				to_chat(H, span_danger("You already have [new_spell.name]!"), type = MESSAGE_TYPE_WARNING)
		else
			to_chat(H, span_danger("You can't afford that!"), type = MESSAGE_TYPE_WARNING)
	return TRUE

/obj/item/technomancer_catalog/proc/ui_act_item_choice(datum/act/op/A, name as text) as num
	var/mob/user = A.actor
	if(!ui_gate(A))
		return FALSE
	var/mob/living/carbon/human/H = user
	H.set_machine(src)
	var/datum/technomancer/desired = null
	for(var/datum/technomancer/o in equipment_instances + consumable_instances + assistance_instances)
		if(o.name == name)
			desired = o
			break
	if(desired)
		if(desired.cost <= budget)
			set_budget(budget - desired.cost)
			to_chat(H, span_notice("You have just bought \a [desired.name]."))
			var/obj/O = new desired.obj_path(get_turf(H))
			registry_join(REGISTRY_TECHNOMANCER_BELONGINGS, O)
		else
			to_chat(H, span_danger("You can't afford that!"), type = MESSAGE_TYPE_WARNING)
	return TRUE

/obj/item/technomancer_catalog/proc/ui_act_refund_functions(datum/act/op/A) as num
	var/mob/user = A.actor
	if(!ui_gate(A))
		return FALSE
	var/mob/living/carbon/human/H = user
	H.set_machine(src)
	var/turf/T = get_turf(H)
	if(T && isPlayerLevel(T.z))
		to_chat(H, span_danger("You can only refund at your base, it's too late now!"), type = MESSAGE_TYPE_WARNING)
		return TRUE
	var/obj/item/technomancer_core/core = null
	if(istype(H.get_equipped_item(SLOT_ID_BACK), /obj/item/technomancer_core))
		core = H.get_equipped_item(SLOT_ID_BACK)
	if(core)
		for(var/obj/spellbutton/spell in core.spells)
			for(var/datum/technomancer/spell/spell_datum in spell_instances)
				if(spell_datum.obj_path == spell.spellpath)
					set_budget(budget + spell_datum.cost)
					core.remove_spell(spell)
					break
	return TRUE

/// Requirement: refunds only happen at the base.
/obj/item/technomancer_catalog/proc/can_refund(mob/user, atom/target, obj/item/held) as num|text
	var/turf/T = get_turf(user)
	if(T && isPlayerLevel(T.z))
		return "you can only refund at your base, it's too late now"
	return TRUE

/// Old attackby.
/// Requirement: answers null to allow or a reason.
/obj/item/technomancer_catalog/proc/can_refund_holds(datum/act/op/A) /*returns: text|path|/datum/msg*/
	var/answer = can_refund(A.actor, src, A.held)
	if(!istext(answer) && answer)
		return null
	return req_refusal_value(answer, /datum/msg/req_failed)

/// Why can_refund_holds refuses: the legacy check's text, else the clause's own reason.
/obj/item/technomancer_catalog/proc/interaction_item(datum/act/op/A) as num
	var/mob/user = A.actor
	var/atom/movable/AM = A.held
	for(var/datum/technomancer/equipment/E in equipment_instances + assistance_instances)
		if(AM.type == E.obj_path) // We got a match.
			if(budget + E.cost > max_budget)
				to_chat(user, span_warning("\The [src] will not allow you to overflow your maximum budget by refunding that."))
				return OP_PASS
			else
				set_budget(budget + E.cost)
				to_chat(user, span_notice("You've refunded \the [AM]."))

				// We sadly need to do special stuff here or else people who refund cores with spells will lose points permanently.
				if(istype(AM, /obj/item/technomancer_core))
					var/obj/item/technomancer_core/core = AM
					for(var/obj/spellbutton/spell in core.spells)
						for(var/datum/technomancer/spell/spell_datum in spell_instances)
							if(spell_datum.obj_path == spell.spellpath)
								set_budget(budget + spell_datum.cost)
								to_chat(user, span_notice("[spell.name] was inside \the [core], and was refunded."))
								core.remove_spell(spell)
								break
				consumed(AM, src)
				return OP_PASS
	to_chat(user, span_warning("\The [src] is unable to refund \the [AM]."))
	return OP_PASS

#undef ALL_SPELLS
