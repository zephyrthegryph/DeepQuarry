
/// The silk the weaver can spend; the weave buttons read it, so it is written through its setter.
/datum/trait_state/weaver/var/silk_reserve = 100 as num

/datum/trait_state/weaver
	var/silk_max_reserve = 500 as num
	var/silk_color = "#FFFFFF" as text
	var/silk_production = FALSE as num
	var/silk_generation_amount = 2 as num
	var/nutrtion_per_silk = 0.2 as num

/datum/trait_state/weaver/setup()
	if (!isliving(owner))
		return FALSE

	grant(owner, granted_verb(/mob/living/proc/weaver_control_panel), src)
	if(ishuman(owner))
		grant(owner, granted_verb(/mob/living/carbon/human/proc/enter_cocoon), src)
	return TRUE

	//Processing
/datum/trait_state/weaver/life_tick()
	if (QDELETED(owner))
		return
	process_weaver_silk()

/// The owner loses the weaver verbs.
/datum/trait_state/weaver/detach()
	revoke(owner, granted_verb(/mob/living/proc/weaver_control_panel), src)
	if(ishuman(owner))
		revoke(owner, granted_verb(/mob/living/carbon/human/proc/enter_cocoon), src)
	..()

/datum/trait_state/weaver/proc/process_weaver_silk() as null
	if(silk_reserve < silk_max_reserve && silk_production == TRUE && nutrition_of(owner) > 100)
		set_silk_reserve(min(silk_reserve + silk_generation_amount, silk_max_reserve))
		owner.adjust_nutrition(-(nutrtion_per_silk*silk_generation_amount))

/datum/trait_state/weaver/proc/silk_color_default(datum/act/op/A) as text
	return silk_color

//TGUI Weaver Panel
CAPABILITIES(/datum/trait_state/weaver)
	interface("WeaverConfig", title = "Weaver Config")
	ui_shape(silk_reserve = num(), silk_max_reserve = num(), silk_color = schema_text(), silk_production = bool(), savefile_selected = bool())
	op("new_silk_color", ui_act("new_silk_color"),
		asks(/datum/prompt/color, fields = list("question" = "Select a color you wish your silk to be!", "default" = computed(PROC_REF(silk_color_default)), "title" = "Color Selector", "timeout" = 0), step = "color"),
		then(PROC_REF(ui_act_new_silk_color)))
	op("toggle_silk_production", ui_act("toggle_silk_production"), then(PROC_REF(ui_act_toggle_silk_production)))
	op("weave_binding", ui_act("weave_binding"), needs(req(PROC_REF(weave_silk_binding)), req_conscious(), req(PROC_REF(weave_site_free))), wait(PROC_REF(weave_time)), then(PROC_REF(weave_done)))
	op("weave_floor", ui_act("weave_floor"), needs(req(PROC_REF(weave_silk_floor)), req_conscious(), req(PROC_REF(weave_site_free))), wait(PROC_REF(weave_time)), then(PROC_REF(weave_done)))
	op("weave_wall", ui_act("weave_wall"), needs(req(PROC_REF(weave_silk_wall)), req_conscious(), req(PROC_REF(weave_site_free))), wait(PROC_REF(weave_time)), then(PROC_REF(weave_done)))
	op("weave_nest", ui_act("weave_nest"), needs(req(PROC_REF(weave_silk_nest)), req_conscious(), req(PROC_REF(weave_site_free))), wait(PROC_REF(weave_time)), then(PROC_REF(weave_done)))
	op("weave_trap", ui_act("weave_trap"), needs(req(PROC_REF(weave_silk_trap)), req_conscious(), req(PROC_REF(weave_site_free))), wait(PROC_REF(weave_time)), then(PROC_REF(weave_done)))

/mob/living/proc/weaver_control_panel() as num
	set name = "Weaver Control Panel"
	set desc = "Allows you to adjust the settings of various weaver settings!"

	var/datum/trait_state/weaver/weave = get_weaver_state()
	if(!weave)
		to_chat(src, span_warning("Only a weaver can use that!"))
		return FALSE

	weave.tgui_interact(src)

/mob/living/proc/get_weaver_state() as /datum/trait_state/weaver
	return get_trait_state(/datum/trait_state/weaver)

/// /datum/trait_state/weaver's window data.
/datum/trait_state/weaver/ui_data(datum/act/eval/A)
	var/list/data = list(
		"silk_reserve" = silk_reserve,
		"silk_max_reserve" = silk_max_reserve,
		"silk_color" = silk_color,
		"silk_production" = silk_production,
		"savefile_selected" = correct_savefile_selected()
	)

	return data

/datum/trait_state/weaver/tgui_close(mob/user)
	SScharacter_setup.queue_preferences_save(user?.client?.prefs)
	. = ..()

/datum/trait_state/weaver/proc/correct_savefile_selected() as num
	return owner.client?.prefs?.default_slot == owner.mind?.loaded_from_slot

/// The colour the question was answered with becomes the silk's.
/datum/trait_state/weaver/proc/ui_act_new_silk_color(datum/act/op/A) as num
	var/datum/request/ask = A.answer
	if(ask?.value)
		set_silk_color(text_or_null(ask.value))
	SStgui.update_uis(src)
	return FALSE

/datum/trait_state/weaver/proc/ui_act_toggle_silk_production(datum/act/op/A) as num
	set_silk_production(!(silk_production))
	return FALSE

/// What each weave button costs in silk and makes, by op key.
TYPE_TABLE_DECLARE(/datum/trait_state/weaver, recipes, list( //: list(path = list(text = tuple(num, path)))
	"weave_binding" = list(50, /obj/item/clothing/suit/weaversilk_bindings),
	"weave_floor" = list(25, /obj/effect/weaversilk/floor),
	"weave_wall" = list(100, /obj/effect/weaversilk/wall),
	"weave_nest" = list(100, /obj/structure/bed/double/weaversilk_nest),
	"weave_trap" = list(250, /obj/effect/weaversilk/trap)))

/// The silk cost of the button pressed.
/datum/trait_state/weaver/proc/weave_cost(datum/act/op/A) as num
	var/list/recipe /*: tuple(num, path) */ = TYPE_TABLE_GET(src, recipes)[A.oplan.key]
	return recipe[1]

/// The thing the button pressed makes.
/datum/trait_state/weaver/proc/weave_product(datum/act/op/A) /*returns: path|null*/
	var/list/recipe /*: tuple(num, path) */ = TYPE_TABLE_GET(src, recipes)[A.oplan.key]
	return recipe[2]

/// Enough silk for a weave of `cost`; one requirement proc per button so each reads a constant cost.
/datum/trait_state/weaver/proc/weave_silk_for(cost as num) /*returns: path*/
	return cost <= silk_reserve ? null : /datum/msg/weaver/no_silk

/datum/trait_state/weaver/proc/weave_silk_binding(datum/act/op/A) /*returns: path*/
	return weave_silk_for(50)

/datum/trait_state/weaver/proc/weave_silk_floor(datum/act/op/A) /*returns: path*/
	return weave_silk_for(25)

/datum/trait_state/weaver/proc/weave_silk_wall(datum/act/op/A) /*returns: path*/
	return weave_silk_for(100)

/datum/trait_state/weaver/proc/weave_silk_nest(datum/act/op/A) /*returns: path*/
	return weave_silk_for(100)

/datum/trait_state/weaver/proc/weave_silk_trap(datum/act/op/A) /*returns: path*/
	return weave_silk_for(250)

/// The weaver stands on a turf with none of the product on it (where they stand is fixed while a weave is open: moving ends it).
/datum/trait_state/weaver/proc/weave_site_free(datum/act/op/A) /*returns: path*/
	return read_once(weave_site_text(A))

/datum/trait_state/weaver/proc/weave_site_text(datum/act/op/A) /*returns: path*/
	var/mob/M = A.actor
	if(!isturf(M?.loc))
		return /datum/msg/weaver/no_room
	if(locate_within(M.loc, weave_product(A)))
		return /datum/msg/weaver/already_there
	return null

MSG_DEF_SELF(weaver/no_silk, span_warning("You don't have enough silk to weave that!"))
MSG_DEF_SELF(weaver/no_room, span_warning("You can't weave here!"))
MSG_DEF_SELF(weaver/already_there, span_warning("You can't create another one in the same tile here!"))

/// A weave takes one second per 25 silk it costs.
/datum/trait_state/weaver/proc/weave_time(datum/act/op/A) as num
	return (weave_cost(A) / 25) SECONDS

/datum/trait_state/weaver/proc/weave_done(datum/act/op/A) as null
	set_silk_reserve(max(silk_reserve - weave_cost(A), 0))
	var/product = weave_product(A)
	var/atom/object = new product(owner.loc)
	object.set_color(silk_color)

/// Trait system: silk production.
/// One Life step per cycle while attached (doc/rewrite/archive/retirement_log.md L1).
/datum/trait_state/weaver/seq_steps(datum/sequence/seq)
	if(!istype(seq, /datum/sequence/life))
		return null
	return list(seq_step(PROC_REF(life_tick), after = list(LIFE_INPUT, "life_type_pre"), key = "life_trait_weaver"))
