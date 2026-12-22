/* Pens!
 * Contains:
 *		Pens
 *		Coloured Pens
 *		Fountain Pens
 *		Multi Pen
 *		Reagent Pens
 *		Blade Pens
 *		Sleepy Pens
 *		Parapens
 *		Chameleon Pen
 *		Crayons
 */

/*
 * Pens
 */
/obj/item/pen
	name = "pen"
	desc = "It's a normal black ink pen."
	icon = 'icons/obj/bureaucracy.dmi'
	icon_state = "pen"
	item_state = "pen"
	w_class = ITEMSIZE_TINY
	MATERIAL_BULK(MAT_STEEL, 10)
	var/colour = "black" as text	//what colour the ink is!
	pressure_resistance = 2
	var/can_click = TRUE as num

	///Var for attack_self chain
	var/special_handling = FALSE as num

CAPABILITIES(/obj/item/pen)
	configure(movable_motion(throw_range = 15, throw_speed = 7))
	configure(item_worn(slots = SLOT_BELT | SLOT_EARS))
	configure(item_thrown(force = 0))
	configure(item_sounds(drop = SFX_ITEMS_DROP_ACCESSORY, pickup = SFX_ITEMS_PICKUP_ACCESSORY))
	op("pen_click", in_hand(), priority(OP_PRIORITY_DEFAULT - 2), label("Click"), then(PROC_REF(interaction_click)))
	op("pen_click_alt", hand(), ungated(), gesture(GESTURE_ALT), priority(OP_PRIORITY_DEFAULT - 2), label("Click"), then(PROC_REF(interaction_click_alt)))

/// Old attack_self: click the pen. Specially handled pens leave it to their own self-use.
/obj/item/pen/proc/interaction_click(datum/act/op/A) as num
	var/mob/user = A.actor
	if(special_handling)
		return OP_DECLINE
	if(!user.checkClickCooldown())
		return OP_OK
	if(!can_click)
		return OP_OK
	user.setClickCooldown(1 SECOND)
	to_chat(user, span_notice("Click."))
	play_sfx(src, SFX_ITEMS_PENCLICK)
	return OP_OK

/*
 * Coloured Pens
 */
/obj/item/pen/blue
	desc = "It's a normal blue ink pen."
	icon_state = "pen_blue"
	colour = "blue"

/obj/item/pen/red
	desc = "It's a normal red ink pen."
	icon_state = "pen_red"
	colour = "red"

/*
 * Fountain Pens
 */
/obj/item/pen/fountain
	desc = "A well made fountain pen, with a faux wood body."
	icon_state = "pen_fountain"

/obj/item/pen/fountain2
	desc = "A well made fountain pen, with a faux wood body. This one has golden accents."
	icon_state = "pen_fountain"

/obj/item/pen/fountain3
	desc = "A well made expesive rosewood pen with golden accents. Very pretty."
	icon_state = "pen_fountain"

/obj/item/pen/fountain4
	desc = "A well made and expensive fountain pen. This one has silver accents."
	icon_state = "blues_fountain"

/obj/item/pen/fountain5
	desc = "A well made and expensive fountain pen. This one has gold accents."
	icon_state = "blueg_fountain"

/obj/item/pen/fountain6
	desc = "A well made and expensive fountain pen. The nib is quite sharp."
	icon_state = "command_fountain"

/obj/item/pen/fountain7
	desc = "A well made and expensive fountain pen made from gold."
	icon_state = "gold_fountain"

/obj/item/pen/fountain8
	desc = "A well made and expensive fountain pen."
	icon_state = "black_fountain"


/*
 * Multi Pen
 */
/obj/item/pen/multi
	desc = "It's a pen with multiple colors of ink!"
	var/selectedColor = 1 as num
	var/colors = list("black","blue","red") //: list(text)
	special_handling = TRUE

/// Old click_alt.
/obj/item/pen/proc/interaction_click_alt(datum/act/op/A) as num
	var/mob/user = A.actor
	if(!Adjacent(user))
		return OP_OK
	to_chat(user, span_notice("Click."))
	play_sfx(src, SFX_ITEMS_PENCLICK)
	return OP_OK

CAPABILITIES(/obj/item/pen/multi)
	op("cycle_colour", in_hand(), label("Change colour"), then(PROC_REF(interaction_cycle_colour)))

/// Old attack_self.
/obj/item/pen/multi/proc/interaction_cycle_colour(datum/act/op/A) as null
	var/mob/user = A.actor
	if(++selectedColor > 3)
		selectedColor = 1

	var/selected_color = text_or_null(colors[selectedColor])
	colour = selected_color

	if(colour == "black")
		set_icon_state("pen")
	else
		set_icon_state("pen_[colour]")

	to_chat(user, span_notice("Changed color to '[colour].'"))

/obj/item/pen/invisible
	desc = "It's an invisble pen marker."
	icon_state = "pen"
	colour = "white"

/*
 * Reagent Pens
 */

/obj/item/pen/reagent
	flags = OPENCONTAINER

CAPABILITIES(/obj/item/pen/reagent)
	reagents(30)

/obj/item/pen/reagent/attack(mob/living/M, mob/living/user, target_zone as text, attack_modifier as num)
	. = ..()

	var/refusal = M.inject_refusal(user)
	if(refusal)
		to_chat(user, span_warning(refusal))
	else
		if(reagents.total_volume)
			if(M.reagents)
				var/contained = reagents.get_reagents()
				var/trans = reagents.trans_to_mob(M, 30, CHEM_BLOOD)
				add_attack_logs(user,M,"Injected with [src.name] containing [contained], trasferred [trans] units")
				return ITEM_INTERACT_SUCCESS

/*
 * Blade Pens
 */
/obj/item/pen/blade
	desc = "It's a normal black ink pen."
	name = "pen"
	icon = 'icons/obj/bureaucracy.dmi'
	icon_state = "pen"
	item_state = "pen"
	w_class = ITEMSIZE_TINY

	var/active = 0 as num
	var/active_embed_chance = 0 as num
	var/active_force = 15 as num
	var/active_throwforce = 30 as num
	var/active_w_class = ITEMSIZE_NORMAL as num
	var/active_icon_state as text|null
	var/default_icon_state as text|null

// Its alt-click comes before the pen's own (the old EXTEND listed the child's specs first).
CAPABILITIES(/obj/item/pen/blade)
	configure(atom_rules(description_antag = "This pen can be transformed into a dangerous melee and thrown assassination weapon with an Alt-Click.\
	When active, it cannot be caught safely."))
	configure(movable_motion(throw_range = 15, throw_speed = 7))
	configure(item_worn(slots = SLOT_BELT | SLOT_EARS))
	configure(item_thrown(force = 3))
	configure(item_combat(armor_penetration = 20))
	after_init(0, then(PROC_REF(remember_icon_states)))
	op("pen_toggle_blade", hand(), ungated(), gesture(GESTURE_ALT), priority(OP_PRIORITY_DEFAULT - 1), label("Toggle blade"), then(PROC_REF(interaction_toggle_blade)))

/obj/item/pen/blade/proc/remember_icon_states(datum/act/timer/A) as null
	active_icon_state = "[icon_state]-x"
	default_icon_state = icon_state

/// Old click_alt: the pen's click, then the blade toggles.
/obj/item/pen/blade/proc/interaction_toggle_blade(datum/act/op/A) as num
	var/mob/user = A.actor
	interaction_click_alt(A)
	if(active)
		deactivate(user)
	else
		activate(user)

	to_chat(user, span_notice("You [active ? "de" : ""]activate \the [src]'s blade."))
	return OP_OK

/obj/item/pen/blade/proc/activate(mob/living/user) as null
	if(active)
		return
	active = 1
	set_icon_state(active_icon_state)
	set_embed_chance(active_embed_chance)
	set_force(active_force)
	set_throwforce(active_throwforce)
	set_sharp(TRUE)
	set_edge(TRUE)
	set_w_class(active_w_class)
	play_sfx(src, SFX_WEAPONS_SABERON, 0.3)
	set_injury_kind(INJURY_CUT)
	set_injury_kinds(alist(INJURY_BURN = 1/3, INJURY_CUT = 2/3))
	set_catchable(FALSE)

	set_attack_verb(combat_of(src).attack_verbs | list("slashed", "cut", "shredded", "stabbed"))

/obj/item/pen/blade/proc/deactivate(mob/living/user) as null
	if(!active)
		return
	play_sfx(src, SFX_WEAPONS_SABEROFF, 0.3)
	active = 0
	set_icon_state(default_icon_state)
	set_embed_chance(combat_of_type(type).embed_chance)
	set_force(combat_of_type(type).force)
	set_throwforce(thrown_of_type(type).force)
	set_sharp(combat_of_type(type).sharp)
	set_edge(combat_of_type(type).edge)
	set_w_class(initial(w_class))
	set_injury_kind(combat_of_type(type).injury_kind)
	set_injury_kinds(null)
	set_catchable(TRUE)

/obj/item/pen/blade/blue
	desc = "It's a normal blue ink pen."
	icon_state = "pen_blue"
	colour = "blue"

/obj/item/pen/blade/red
	desc = "It's a normal red ink pen."
	icon_state = "pen_red"
	colour = "red"

/obj/item/pen/blade/fountain
	desc = "A well made fountain pen, with a faux wood body."
	icon_state = "pen_fountain"

/*
 * Sleepy Pens
 */
/obj/item/pen/reagent/sleepy
	desc = "It's a black ink pen with a sharp point and a carefully engraved \"Waffle Co.\""

CAPABILITIES(/obj/item/pen/reagent/sleepy)
	configure(reagents(add = list(REAGENT_ID_CHLORALHYDRATE = 22)))


/*
 * Parapens
 */
/obj/item/pen/reagent/paralysis

CAPABILITIES(/obj/item/pen/reagent/paralysis)
	configure(reagents(add = list(REAGENT_ID_ZOMBIEPOWDER = 5, REAGENT_ID_CRYPTOBIOLIN = 10)))

/*
 * Chameleon Pen
 */
/obj/item/pen/chameleon
	var/signature = "" as text
	special_handling = TRUE

// Its self-use comes before the pen's own click (the old EXTEND listed the child's specs first).
CAPABILITIES(/obj/item/pen/chameleon)
	op("pen_signature", in_hand(), priority(OP_PRIORITY_DEFAULT - 1), label("Set signature"), then(PROC_REF(interaction_signature)))
	op("pen_colour", menu(button = "Change Pen Colour"), label("Change Pen Colour"), needs(carried()), then(PROC_REF(chameleon_pen_colour_op)))

/// Old attack_self.
/obj/item/pen/chameleon/proc/interaction_signature(datum/act/op/A) as num
	paperwork_signature_stage(A.actor, A.held)
	return OP_OK

/// The Change Pen Colour menu entry.
/obj/item/pen/chameleon/proc/chameleon_pen_colour_op(datum/act/op/A) as num
	chameleon_pen_verb_colour(A.actor)
	return OP_OK

/obj/item/pen/chameleon/proc/paperwork_signature_stage(mob/user, obj/item/held, paperwork_answer as text, paperwork_answer_ready = FALSE as num) as num
	/*
	// Limit signatures to official crew members
	var/personnel_list[] = list()
	for(var/datum/data/record/t in GLOB.data_core.locked) //Look in data core locked.
		personnel_list.Add(t.fields["name"])
	personnel_list.Add("Anonymous")

	var/new_signature = tgui_input_list(user, "Enter new signature pattern.", "New Signature", personnel_list)
	if(new_signature)
		signature = new_signature
	*/
	if(!paperwork_answer_ready)
		open_request(src, /datum/prompt/text/paperwork_review, PROC_REF(paperwork_signature_answered), answerer = user, paperwork_operator = user, paperwork_held = held, question = "Enter new signature. Leave blank for 'Anonymous'", title = "New Signature", default = signature)
		return TRUE
	var/_answer_k301 = text_or_null(paperwork_answer)
	if(isnull(_answer_k301))
		return TRUE
	signature = _answer_k301

/obj/item/pen/proc/get_signature(mob/user) as text
	return (user && user.real_name) ? user.real_name : "Anonymous"

/obj/item/pen/chameleon/get_signature(mob/user)
	return signature ? signature : "Anonymous"

/// Old Change Pen Colour verb.
/obj/item/pen/chameleon/proc/chameleon_pen_verb_colour(mob/user, obj/item/held) as null
	return paperwork_ink_stage(user, held)

/obj/item/pen/chameleon/proc/paperwork_ink_stage(mob/user, obj/item/held, paperwork_answer, paperwork_answer_ready = FALSE as num) as null
	var/list/possible_colours /*: list(text) */ = list ("Yellow", "Green", "Pink", "Blue", "Orange", "Cyan", "Red", "Invisible", "Black")
	if(!paperwork_answer_ready)
		open_request(src, /datum/prompt/choice/paperwork_review, PROC_REF(paperwork_ink_answered), answerer = user, paperwork_operator = user, paperwork_held = held, question = "Pick new colour.", title = "Pen Colour", choices = possible_colours)
		return
	var/selected_type = paperwork_answer
	if(isnull(selected_type))
		return

	if(selected_type)
		switch(selected_type)
			if("Yellow")
				colour = COLOR_YELLOW
			if("Green")
				colour = COLOR_LIME
			if("Pink")
				colour = COLOR_PINK
			if("Blue")
				colour = COLOR_BLUE
			if("Orange")
				colour = COLOR_ORANGE
			if("Cyan")
				colour = COLOR_CYAN
			if("Red")
				colour = COLOR_RED
			if("Invisible")
				colour = COLOR_WHITE
			else
				colour = COLOR_BLACK
		to_chat(user, span_info("You select the [lowertext(selected_type)] ink container."))


/*
 * Crayons
 */
/obj/item/pen/crayon
	name = "crayon"
	desc = "A colourful crayon. Please refrain from eating it or putting it in your nose."
	icon = 'icons/obj/crayons.dmi'
	icon_state = "crayonred"
	w_class = ITEMSIZE_TINY
	colour = "#FF0000" //RGB
	var/shadeColour = "#220000" as text //RGB
	var/uses = 30 as num //0 for unlimited uses
	var/instant = 0 as num
	var/colourName = "red" as text //for updateIcon purposes
	can_click = FALSE
	special_handling = TRUE

/obj/item/pen/crayon/proc/prefix_colour_name() as null
	name = "[colourName] [name]"

/obj/item/pen/crayon/marker
	name = "marker"
	desc = "A chisel-tip permanent marker. Hopefully non-toxic."
	icon_state = "markerred"


//Adminspawn item for hunters who're doing kidnaps during events
/obj/item/pen/autostun
	desc = "A well made and expensive fountain pen. This one has gold accents."
	icon_state = "blueg_fountain"
	var/stun_duration = 10 as num

/obj/item/pen/autostun/attack(mob/living/M, mob/living/user, target_zone as text, attack_modifier as num)

	if(!istype(M))
		return ITEM_INTERACT_FAILURE
	M.status_at_least(STAT_STUNNED, stun_duration)
	return ITEM_INTERACT_SUCCESS

/obj/item/pen/autostun/paralyse
	desc = "A well made and expensive fountain pen. This one has gold accents."

/obj/item/pen/autostun/paralyse/attack(mob/living/M, mob/living/user, target_zone as text, attack_modifier as num)

	if(!istype(M))
		return ITEM_INTERACT_FAILURE
	M.status_at_least(STAT_PARALYZED, stun_duration)
	return ITEM_INTERACT_SUCCESS

/obj/item/pen/autostun/weaken
	desc = "A well made and expensive fountain pen. This one has gold accents."

/obj/item/pen/autostun/weaken/attack(mob/living/M, mob/living/user, target_zone as text, attack_modifier as num)

	if(!istype(M))
		return ITEM_INTERACT_FAILURE
	M.status_at_least(STAT_WEAKENED, stun_duration)
	return ITEM_INTERACT_SUCCESS

/obj/item/pen/chameleon/proc/paperwork_signature_answered(datum/act/request/A) as num
	if(!A.answer)
		return
	. = paperwork_signature_apply(A)
	SStgui.update_uis(src)

/obj/item/pen/chameleon/proc/paperwork_signature_apply(datum/act/request/A) as num
	var/datum/prompt/text/paperwork_review/ask = A.answer
	return paperwork_signature_stage(ask.paperwork_operator, ask.paperwork_held, ask.value, TRUE)

/obj/item/pen/chameleon/proc/paperwork_ink_answered(datum/act/request/A) as null
	if(!A.answer)
		return
	. = paperwork_ink_apply(A)
	SStgui.update_uis(src)

/obj/item/pen/chameleon/proc/paperwork_ink_apply(datum/act/request/A) as null
	var/datum/prompt/choice/paperwork_review/ask = A.answer
	return paperwork_ink_stage(ask.paperwork_operator, ask.paperwork_held, ask.value, TRUE)

/datum/prompt/text/paperwork_review
	timeout = 0
	var/mob/paperwork_operator
	var/obj/item/paperwork_held
	var/paperwork_operator_expected = FALSE as num
	var/paperwork_held_expected = FALSE as num

CAPABILITIES(/datum/prompt/text/paperwork_review)
	ref_one(nameof(paperwork_operator), /mob)
	ref_one(nameof(paperwork_held), /obj/item)

/datum/prompt/text/paperwork_review/prepare(datum/act/A)
	. = ..()
	var/mob/captured_operator = paperwork_operator
	var/obj/item/captured_held = paperwork_held
	paperwork_operator_expected = !isnull(captured_operator)
	paperwork_held_expected = !isnull(captured_held)
	rel_clear(src, nameof(paperwork_operator))
	rel_clear(src, nameof(paperwork_held))
	if(captured_operator && !QDELETED(captured_operator))
		rel_set(src, nameof(paperwork_operator), captured_operator)
	if(captured_held && !QDELETED(captured_held))
		rel_set(src, nameof(paperwork_held), captured_held)

/datum/prompt/text/paperwork_review/recheck_extra()
	if((paperwork_operator_expected && QDELETED(paperwork_operator)) || (paperwork_held_expected && QDELETED(paperwork_held)))
		return "gone"

/datum/prompt/choice/paperwork_review
	timeout = 0
	var/mob/paperwork_operator
	var/obj/item/paperwork_held
	var/paperwork_operator_expected = FALSE as num
	var/paperwork_held_expected = FALSE as num

CAPABILITIES(/datum/prompt/choice/paperwork_review)
	ref_one(nameof(paperwork_operator), /mob)
	ref_one(nameof(paperwork_held), /obj/item)

/datum/prompt/choice/paperwork_review/prepare(datum/act/A)
	. = ..()
	var/mob/captured_operator = paperwork_operator
	var/obj/item/captured_held = paperwork_held
	paperwork_operator_expected = !isnull(captured_operator)
	paperwork_held_expected = !isnull(captured_held)
	rel_clear(src, nameof(paperwork_operator))
	rel_clear(src, nameof(paperwork_held))
	if(captured_operator && !QDELETED(captured_operator))
		rel_set(src, nameof(paperwork_operator), captured_operator)
	if(captured_held && !QDELETED(captured_held))
		rel_set(src, nameof(paperwork_held), captured_held)

/datum/prompt/choice/paperwork_review/recheck_extra()
	if((paperwork_operator_expected && QDELETED(paperwork_operator)) || (paperwork_held_expected && QDELETED(paperwork_held)))
		return "gone"
