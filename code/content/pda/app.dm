// Base class for anything that can show up on home screen
/datum/data/pda
	var/icon = "tasks" as text		//options comes from http://fontawesome.io/icons/
	var/notify_icon = "exclamation-circle" as text
	var/notify_silent = 0 as num
	var/hidden = 0 as num				// program not displayed in main menu
	var/category = "General" as text	// the category to list it in on the main menu
	var/tmp/obj/item/pda/pda	// if this is null, and the app is running code, something's gone wrong


/datum/data/pda/proc/start() as num
	return

/datum/data/pda/proc/stop() as null
	return

/datum/data/pda/proc/notify(message as text, blink = 1 as num) as null
	if(message)
		//Search for holder of the PDA.
		var/mob/living/L = null
		if(pda().loc && isliving(pda().loc))
			L = pda().loc
		//Maybe they are a pAI!
		else
			L = get(pda(), /mob/living/silicon)

		if(L)
			to_chat(L, "[icon2html(pda(),L.client)] [message]")
			SStgui.update_user_uis(L, pda()) // Update the receiving user's PDA UI so that they can see the new message

	if(!notify_silent)
		pda().play_ringtone()

	if(blink && !(src in pda().notifying_programs))
		rel_add(pda(), nameof(/obj/item/pda::notifying_programs), src)

/datum/data/pda/proc/unnotify() as null
	if(src in pda().notifying_programs)
		rel_remove(pda(), nameof(/obj/item/pda::notifying_programs), src)

// An app has a button on the home screen and its own UI
/datum/data/pda/app
	name = "App"
	size = 3
	var/title = null as text|null	// what is displayed in the title bar when this is the current app
	var/template = "" as text
	var/update = PDA_APP_UPDATE as num
	var/has_back = 0 as num

/datum/data/pda/app/tgui_host(mob/user)
	return pda() || src

/datum/data/pda/app/New()
	if(!title)
		title = name

/datum/data/pda/app/start()
	if(pda().current_app())
		pda().current_app().stop()
	rel_set(pda(), nameof(/obj/item/pda::current_app), src)
	return 1

/datum/data/pda/app/proc/update_ui(mob/user, list/data /*: list(text = json) */) as /list /*returns: list(text = json)*/

// Utilities just have a button on the home screen, but custom code when clicked
/datum/data/pda/utility
	name = "Utility"
	icon = "gear"
	size = 1
	category = "Utilities"

/datum/data/pda/utility/scanmode
	var/base_name as text|null
	category = "Scanners"

/datum/data/pda/utility/scanmode/New(obj/item/cartridge/C)
	..(C)
	name = "Enable [base_name]"

/datum/data/pda/utility/scanmode/start()
	if(pda().scanmode())
		pda().scanmode().set_name("Enable [pda().scanmode().base_name]")

	if(pda().scanmode() == src)
		rel_clear(pda(), nameof(/obj/item/pda::scanmode))
	else
		rel_set(pda(), nameof(/obj/item/pda::scanmode), src)
		set_name("Disable [base_name]")

	pda().update_shortcuts()
	return 1

/datum/data/pda/utility/scanmode/proc/scan_mob(mob/living/C, mob/living/user) as null

/datum/data/pda/utility/scanmode/proc/scan_atom(atom/A, mob/user) as null

/// If this is null, and the app is running code, something's gone wrong (a relation view: null once that is deleted).
/datum/data/pda/proc/pda() as /obj/item/pda
	return pda

CAPABILITIES(/datum/data/pda)
	ref_one(nameof(pda))
