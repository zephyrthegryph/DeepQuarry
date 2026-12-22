
// Special AI/pAI PDAs that cannot explode.
/obj/item/pda/ai
	icon_state = "NONE"
	ttone = "data"
	detonate = FALSE
	touch_silent = TRUE
	special_handling = TRUE

/obj/item/pda/ai/starting_programs()
	return list(
		new/datum/data/pda/app/main_menu,
		new/datum/data/pda/app/notekeeper,
		new/datum/data/pda/app/news,
		new/datum/data/pda/app/messenger,
		new/datum/data/pda/app/game_launcher)

/obj/item/pda/ai/proc/set_name_and_job(newname as text, newjob as text, newrank as null|text) as null
	set_owner(newname)
	set_ownjob(newjob)
	if(newrank)
		ownrank = newrank
	else
		ownrank = ownjob
	name = newname + " (" + ownjob + ")"

/// Opens the PDA for the silicon that carries it (the Use PDA command of their panels).
/obj/item/pda/ai/proc/open_for(mob/user) as null
	if(!can_use(user))
		return
	tgui_interact(user)

/obj/item/pda/ai/can_use()
	return 1

/obj/item/pda/ai/ui_static_data(datum/act/eval/A)
	. = ..()
	var/robot_theme = robot_holder_theme(src)
	if(robot_theme)
		.["theme"] = robot_theme

CAPABILITIES(/obj/item/pda/ai)
	op("ai_pda_self", in_hand(), then(PROC_REF(ai_pda_self)))

/// Old attack_self: only the clown virus honk.
/obj/item/pda/ai/proc/ai_pda_self(datum/act/op/A) as null
	if ((honkamt > 0) && (prob(60)))//For clown virus.
		honkamt--
		play_sfx(src, SFX_ITEMS_BIKEHORN, 0.6)


/obj/item/pda/ai/pai
	ttone = "assist"
	var/our_owner = null as text|null // Ref to a pAI

CAPABILITIES(/obj/item/pda/ai/pai)
	setup(PROC_REF(ai_pai_setup))

/obj/item/pda/ai/pai/proc/ai_pai_setup() as null
	if(ispAI(loc))
		set_our_owner(REF(loc))

/obj/item/pda/ai/pai/tgui_status(mob/living/silicon/pai/user, datum/tgui_state/state)
	if(!istype(user) || REF(user) != our_owner) // Only allow our pAI to interface with us
		return STATUS_CLOSE
	return ..()

/obj/item/pda/ai/shell
	spam_proof = TRUE // Since empty shells get a functional PDA.
