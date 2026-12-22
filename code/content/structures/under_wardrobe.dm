/obj/structure/undies_wardrobe
	name = "underwear dresser"
	desc = "Holds item of clothing you shouldn't be showing off in the hallways."
	icon = 'icons/obj/closets/undies_wardrobe.dmi'
	icon_state = "wardrobe"
	density = TRUE

CAPABILITIES(/obj/structure/undies_wardrobe)
	climb()
	interface("UndiesWardrobe", title = "Underwear Dresser")
	ui_shape(categories = list_of(row(name = schema_text(), item_name = schema_text(), has_item = bool(), tweaks = list_of(row(ref = schema_text(), label = schema_text())))))
	op("remove_underwear", ui_act("remove_underwear", arg("category", schema_text(64))), then(PROC_REF(ui_act_remove_underwear)))
	op("change_underwear", ui_act("change_underwear", arg("category", schema_text(64))), needs(req(PROC_REF(wardrobe_usable))),
		asks(/datum/prompt/choice/underwear, fields = list("choices" = computed(PROC_REF(underwear_names)), "default" = computed(PROC_REF(underwear_current)), "category" = arg_of("category"), "timeout" = 0), step = "item", when_proc = PROC_REF(underwear_category_exists)),
		then(PROC_REF(ui_act_change_underwear)))
	op("tweak", ui_act("tweak", arg("category", schema_text(64)), arg("tweak", schema_text(32))), then(PROC_REF(ui_act_tweak)))
	extend(TAG_UI, needs(req(PROC_REF(user_is_human), because = MSG(undies_wardrobe/not_human))))
	extend("ui_open", needs(req(PROC_REF(can_browse))))

/// Requirement: only someone who wears underwear finds anything in here.
/obj/structure/undies_wardrobe/proc/can_browse(datum/act/op/A) /*returns: path*/
	return (wears_underwear(A.actor)) ? null : MSG(undies_wardrobe/nothing)

/// Does `M` wear underwear (a human whose species has it)?
/proc/wears_underwear(mob/living/carbon/human/H) as num
	READS_FROM() // a species is set when the body is made; the window asks again when it opens
	return istype(H) && H.species && (H.species.appearance_flags & HAS_UNDERWEAR)

MSG_DEF_SELF(undies_wardrobe/nothing, "Sadly there's nothing in here for you to wear.")

// TGUI migration. interact opens UndiesWardrobe.tsx; Topic
// handlers move to tgui_act below.
/obj/structure/undies_wardrobe/interact(mob/living/carbon/human/H)
	tgui_interact(H)

MSG_DEF_SELF(undies_wardrobe/not_human, "You can't use that.")

/// Only a human works the window.
/obj/structure/undies_wardrobe/proc/user_is_human(datum/act/op/A) /*returns: path*/
	return (ishuman(A.actor)) ? null : MSG(undies_wardrobe/not_human)

/obj/structure/undies_wardrobe/ui_data(datum/act/eval/A)
	var/mob/user = A.actor
	var/list/data /*: list(text = list(list(text = list(list(text = null|num|text))|num|text))) */ = list()
	var/list/cats /*: list(list(text = list(list(text = null|num|text))|num|text)) */ = list()
	if(!ishuman(user))
		data["categories"] = cats
		return data
	var/mob/living/carbon/human/H = user
	for(var/datum/category_group/underwear/UWC in GLOB.global_underwear.categories)
		var/datum/category_item/underwear/UWI = LAZYACCESS(H.all_underwear, UWC.name)
		var/list/tweaks /*: list(list(text = null|num|text)) */ = list()
		if(UWI)
			for(var/datum/gear_tweak/gt in UWI.tweaks)
				tweaks += list(list(
					"ref" = handle_of(gt),
					"label" = gt.get_contents(get_metadata(H, UWC.name, gt)),
				))
		cats += list(list(
			"name" = UWC.name,
			"item_name" = UWI ? UWI.name : "None",
			"has_item" = !!UWI,
			"tweaks" = tweaks,
		))
	data["categories"] = cats
	return data

/obj/structure/undies_wardrobe/proc/get_metadata(mob/living/carbon/human/H, underwear_category as text, datum/gear_tweak/gt) /*returns: json|path|/datum*/
	var/metadata = H.all_underwear_metadata[underwear_category]
	if(!metadata)
		metadata = list()
		H.set_all_underwear_metadata_at(underwear_category, metadata)
		H.underwear_edited()

	var/tweak_data = metadata["[gt]"]
	if(!tweak_data)
		tweak_data = gt.get_default()
		metadata["[gt]"] = tweak_data
	return tweak_data

/obj/structure/undies_wardrobe/proc/set_metadata(mob/living/carbon/human/H, underwear_category as text, datum/gear_tweak/gt, new_metadata) as null
	var/list/metadata = H.all_underwear_metadata[underwear_category]
	metadata["[gt]"] = new_metadata

/obj/structure/undies_wardrobe/proc/human_who_can_use_underwear(mob/living/carbon/human/H) as num
	if(!istype(H) || !H.species || !(H.species.appearance_flags & HAS_UNDERWEAR))
		return FALSE
	return TRUE

/obj/structure/undies_wardrobe/CanUseTopic(user /*: /mob */)
	if(!human_who_can_use_underwear(user))
		return STATUS_CLOSE

	return ..()

/// The choice of an item for one underwear category; `category` is the name of the category the question is about.
/datum/prompt/choice/underwear
	title = "Choose underwear"
	question = "Choose underwear:"
	var/category //: text|null

/// The wardrobe stands and the person is next to it and can still wear underwear (asked again on the answer).
/obj/structure/undies_wardrobe/proc/wardrobe_usable(datum/act/op/A) /*returns: path*/
	var/mob/M = A.actor
	return (istype(M) && !QDELETED(src) && in_range(src, M) && human_who_can_use_underwear(M)) ? null : /datum/msg/req_failed

/// The category the window named is one the wardrobe has.
/obj/structure/undies_wardrobe/proc/underwear_category_exists(datum/act/op/A) as num
	return !isnull(GLOB.global_underwear.categories_by_name[A.args["category"]])

/// The names of the items of the category the window named.
/obj/structure/undies_wardrobe/proc/underwear_names(datum/act/op/A) as /list /*returns: list(text)*/
	var/datum/category_group/underwear/UWC = GLOB.global_underwear.categories_by_name[A.args["category"]]
	var/list/names /*: list(text) */ = list()
	for(var/datum/category_item/underwear/UWI in UWC?.items)
		names += UWI.name
	return names

/// The item of that category the actor wears now.
/obj/structure/undies_wardrobe/proc/underwear_current(datum/act/op/A) as text
	var/mob/living/carbon/human/H = A.actor
	var/datum/category_item/underwear/current = LAZYACCESS(H.all_underwear, A.args["category"])
	return current?.name

/obj/structure/undies_wardrobe/proc/ui_act_remove_underwear(datum/act/op/A, category as text) as num
	var/mob/living/carbon/human/H = A.actor
	if(category in H.all_underwear)
		H.remove_all_underwear(category)
		H.underwear_edited()
	return TRUE

/// The item the question was answered with becomes the actor's underwear of the category.
/obj/structure/undies_wardrobe/proc/ui_act_change_underwear(datum/act/op/A, category as text) as num
	var/datum/prompt/choice/underwear/R = A.step_answer("item")
	if(!R)
		return TRUE
	var/mob/living/carbon/human/H = A.actor
	var/datum/request/answer = A.answer
	if(!istype(H) || !answer)
		return TRUE
	var/datum/category_group/underwear/UWC = GLOB.global_underwear.categories_by_name[category]
	var/datum/category_item/underwear/selected_underwear = UWC?.items_by_name[answer.value]
	if(!selected_underwear)
		return TRUE
	H.set_all_underwear_at(UWC.name, selected_underwear)
	H.set_hide_underwear_at(UWC.name, FALSE)
	H.underwear_edited()
	return TRUE

/obj/structure/undies_wardrobe/proc/ui_act_tweak(datum/act/op/A, category as text, tweak as text) as num
	var/mob/living/carbon/human/H = A.actor
	var/underwear = category
	if(!(underwear in H.all_underwear))
		return TRUE
	var/datum/gear_tweak/gt = ui_ref(tweak, null, /datum/gear_tweak)
	if(!gt)
		return TRUE
	gt.ask_metadata(H, get_metadata(H, underwear, gt), null, "Wardrobe Underwear Selection", src, PROC_REF(underwear_tweak_answered), new /datum/ask_sequence/gear_tweak/underwear(underwear, gt), list("usable_state" = "default"))
	return TRUE

/// An underwear gear tweak change: which underwear category and tweak it is for.
/datum/ask_sequence/gear_tweak/underwear
	var/category //: text|null
	var/datum/gear_tweak/tweak

CAPABILITIES(/datum/ask_sequence/gear_tweak/underwear)
	ref_one(nameof(tweak))

/datum/ask_sequence/gear_tweak/underwear/New(category as text, datum/gear_tweak/tweak)
	..()
	src.category = category
	rel_set(src, nameof(tweak), tweak)

/obj/structure/undies_wardrobe/proc/underwear_tweak_answered(mob/living/carbon/human/H, new_metadata, datum/ask_sequence/gear_tweak/underwear/seq) as null
	var/underwear = seq.category
	var/datum/gear_tweak/gt = seq.tweak
	if(!istype(H) || !(underwear in H.all_underwear))
		return
	set_metadata(H, underwear, gt, new_metadata)
	H.set_hide_underwear_at(underwear, FALSE)
	H.underwear_edited()
	SStgui.update_uis(src)
