/obj/item/clothing/head/helmet/space/void/zaddat
	name = "\improper Hegemony Shroud helmet"
	desc = "A Hegemony-designed utilitarian environment suit helmet, still common among the Spacer Zaddat."
	icon_state = "zaddat_hegemony"
	item_state_slots = list(slot_r_hand_str = "syndicate", slot_l_hand_str = "syndicate")

CAPABILITIES(/obj/item/clothing/head/helmet/space/void/zaddat)
	configure(atom_rules(armor_spec = "bio=100;rad=70;cold=60"))
	configure(item_worn(worn_factors = alist(STAT_ITEM_ENCUMBRANCE = 0.5)))
	fits_as(FIT_ZADDAT_PROMETHEAN)
	configure(item_worn(covers = HEAD|FACE|EYES))
	configure(item_protection(siemens = 1))


/obj/item/clothing/suit/space/void/zaddat
	name = "\improper Hegemony Shroud"
	desc = "A Hegemony environment suit, still favored by the Spacer Zaddat because of its durability and ease of manufacture."
	icon_state = "zaddat_hegemony"
	hood_type = /obj/item/clothing/head/helmet/space/void/zaddat //shrouds come with helmets built-in
	var/has_been_customized = FALSE as num

	breach_threshold = 12



MSG_DEF_SELF(zaddat/has_been_customized, "This shroud has already been customized.")

CAPABILITIES(/obj/item/clothing/suit/space/void/zaddat)
	configure(atom_rules(armor_spec = "bio=100;rad=70;cold=60"))
	configure(item_worn(worn_factors = alist(STAT_ITEM_ENCUMBRANCE = 1)))
	suit_storage(list(POCKET_GENERIC, POCKET_EMERGENCY, POCKET_ALL_TANKS))
	fits_as(FIT_ZADDAT_PROMETHEAN)
	configure(item_protection(siemens = 1))
	op("zaddat_custom_suit_verb", menu(button = "Customize Shroud"), label("Customize Shroud"), needs(carried(), req_is(nameof(has_been_customized), FALSE, because = MSG(zaddat/has_been_customized))), then(PROC_REF(zaddat_custom_suit_verb)))

/// Old verb "Customize Shroud": ask which style, then zaddat_customize() applies it.
/obj/item/clothing/suit/space/void/zaddat/proc/zaddat_custom_suit_verb(datum/act/op/A) as num
	return zaddat_customize(A.actor)

/obj/item/clothing/suit/space/void/zaddat/proc/zaddat_customize(mob/user, selected_style = null) as num
	var/mob/M = user
	if(isnull(selected_style))
		return open_style_request(user, "Suit Style")
	var/suit_style = selected_style
	switch(suit_style)
		if("Engineer")
			name = "\improper Engineer's Guild Shroud"
			base_name = "\improper Engineer's Guild Shroud"
			desc = "This rugged Shroud was created by the Xozi Engineering Guild."
			set_icon_state("zaddat_engie")
			set_item_state("zaddat_engie")
			if(hood)
				hood.name = "\improper Engineer's Guild Shroud helmet"
				hood.desc = "A Shroud helmet designed for good visibility in low-light environments."
				hood.set_icon_state("zaddat_engie")
				hood.set_item_state("zaddat_engie")
		if("Spacer")
			name = "\improper Spacer's Guild Shroud"
			base_name = "\improper Spacer's Guild Shroud"
			desc = "The blue plastic Shroud worn by members of the Zaddat Spacer's Guild."
			set_icon_state("zaddat_spacer")
			set_item_state("zaddat_spacer")
			if(hood)
				hood.name = "\improper Spacer's Guild Shroud helmet"
				hood.desc = "A cool plastic-and-glass helmet designed after popular adventure fiction."
				hood.set_icon_state("zaddat_spacer")
				hood.set_item_state("zaddat_spacer")
		if("Knight")
			name = "\improper Knight's Shroud"
			base_name = "\improper Knight's Shroud"
			desc = "This distinctive steel-plated Shroud was popularized by the Noble Guild."
			set_icon_state("zaddat_knight")
			set_item_state("zaddat_knight")
			if(hood)
				hood.name = "\improper Knight's Shroud helm"
				hood.desc = "This spaceworthy helmet was patterned after the knight's helmets used by Zaddat before their discovery by the Unathi."
				hood.set_icon_state("zaddat_knight")
				hood.set_item_state("zaddat_knight")
		if("Fashion")
			name = "\improper Avazi House Shroud"
			base_name = "\improper Avazi House Shroud"
			desc = "The designers of the Avazi Fashion House are among the most renowned in Zaddat society, and their Shroud designs second to none."
			set_icon_state("zaddat_fashion")
			set_item_state("zaddat_fashion")
			if(hood)
				hood.name = "\improper Avazi House Shroud helmet"
				hood.desc = "The Avazi Fashion House recently designed this popular Shroud helmet, designed to pleasingly frame a Zaddat's face."
				hood.set_icon_state("zaddat_fashion")
				hood.set_item_state("zaddat_fashion")
		if("Bishop")
			name = "\improper Bishop-patterned Shroud"
			base_name = "\improper Bishop-patterned Shroud"
			desc = "The bold designers of the Dzaz Fashion House chose to make this Bishop-themed Shroud design as a commentary on the symbiotic nature of Vanax and human culture. Allegedly."
			set_icon_state("zaddat_bishop")
			set_item_state("zaddat_bishop")
			if(hood)
				hood.name = "\improper Bishop-patterned Shroud helmet"
				hood.desc = "The Shroud helmet that inspired a dozen lawsuits."
				hood.set_icon_state("zaddat_bishop")
				hood.set_item_state("zaddat_bishop")
		if("Rugged")
			name = "rugged Shroud"
			base_name = "rugged Shroud"
			desc = "This Shroud was patterned after from First Contact era human voidsuits."
			set_icon_state("zaddat_rugged")
			set_item_state("zaddat_rugged")
			if(hood)
				hood.name = "rugged Shroud helmet"
				hood.desc = "Supposedly, this helmet should make humans more comfortable and familiar with the Zaddat."
				hood.set_icon_state("zaddat_rugged")
				hood.set_item_state("zaddat_rugged")
		if("Soft")
			name = "\improper soft Shroud"
			base_name = "\improper soft Shroud"
			desc = "Material and design is chosen for practical reasons, making it take as little space as possible when stowed whilst also providing reasonable comfort when worn for long periods."
			set_icon_state("zaddat_soft")
			set_item_state("zaddat_soft")
			if(hood)
				hood.name = "\improper soft Shroud hood"
				hood.desc = "Not as solid as a proper helmet, but works nonetheless."
				hood.set_icon_state("zaddat_soft")
				hood.set_item_state("zaddat_soft")

	to_chat(M, "You finish customizing your Shroud. Looking good!")
	set_has_been_customized(TRUE)
	return TRUE

//Zaddat subtypes

/obj/item/clothing/suit/space/void/zaddat/engineer
	name = "\improper Engineer's Guild Shroud"
	desc = "This rugged Shroud was created by the Xozi Engineering Guild."
	icon_state = "zaddat_engie"
	item_state = "zaddat_engie"
	hood_type = /obj/item/clothing/head/helmet/space/void/zaddat/engineer


/obj/item/clothing/head/helmet/space/void/zaddat/engineer
	name = "\improper Engineer's Guild Shroud helmet"
	desc = "A Shroud helmet designed for good visibility in low-light environments."
	icon_state = "zaddat_engie"
	item_state = "zaddat_engie"

/obj/item/clothing/suit/space/void/zaddat/security
	name = "\improper Security Knight's Shroud"
	desc = "This distinctive steel-plated Shroud was popularized by the Noble Guild."
	icon_state = "zaddat_knight"
	item_state = "zaddat_knight"
	hood_type = /obj/item/clothing/head/helmet/space/void/zaddat/security

/obj/item/clothing/head/helmet/space/void/zaddat/security
	name = "\improper Security Knight's Shroud helm"
	desc = "This spaceworthy helmet was patterned after the knight's helmets used by Zaddat before their discovery by the Unathi."
	icon_state = "zaddat_knight"
	item_state = "zaddat_knight"





/obj/item/clothing/suit/space/void/zaddat/security/zaddat_customize(mob/user, selected_style = null)
	var/mob/M = user
	if(isnull(selected_style))
		return open_style_request(user, "Select Style")
	var/suit_style = selected_style
	switch(suit_style)
		if("Spacer")
			name = "\improper Security Spacer's Guild Shroud"
			base_name = "\improper Spacer's Guild Shroud"
			desc = "The blue plastic Shroud worn by members of the Zaddat Spacer's Guild. This one has a layer of armor"
			set_icon_state("zaddat_spacer")
			set_item_state("zaddat_spacer")
			if(hood)
				hood.name = "\improper Security Spacer's Guild Shroud helmet"
				hood.desc = "A cool plastic-and-glass helmet designed after popular adventure fiction. This one has a layer of armor"
				hood.set_icon_state("zaddat_spacer")
				hood.set_item_state("zaddat_spacer")
		if("Knight")
			name = "\improper Security Knight's Shroud"
			base_name = "\improper Knight's Shroud"
			desc = "This distinctive steel-plated Shroud was popularized by the Noble Guild. This one has a layer of armor"
			set_icon_state("zaddat_knight")
			set_item_state("zaddat_knight")
			if(hood)
				hood.name = "\improper Security Knight's Shroud helm"
				hood.desc = "This spaceworthy helmet was patterned after the knight's helmets used by Zaddat before their discovery by the Unathi. This one has a layer of armor"
				hood.set_icon_state("zaddat_knight")
				hood.set_item_state("zaddat_knight")
		if("Fashion")
			name = "\improper Security Avazi House Shroud"
			base_name = "\improper Security Avazi House Shroud"
			desc = "The designers of the Avazi Fashion House are among the most renowned in Zaddat society, and their Shroud designs second to none. This one has a layer of armor"
			set_icon_state("zaddat_fashion")
			set_item_state("zaddat_fashion")
			if(hood)
				hood.name = "\improper Security Avazi House Shroud helmet"
				hood.desc = "The Avazi Fashion House recently designed this popular Shroud helmet, designed to pleasingly frame a Zaddat's face. This one has a layer of armor"
				hood.set_icon_state("zaddat_fashion")
				hood.set_item_state("zaddat_fashion")
		if("Bishop")
			name = "\improper Security Bishop-patterned Shroud"
			base_name = "\improper Bishop-patterned Shroud"
			desc = "The bold designers of the Dzaz Fashion House chose to make this Bishop-themed Shroud design as a commentary on the symbiotic nature of Vanax and human culture. Allegedly. This one has a layer of armor"
			set_icon_state("zaddat_bishop")
			set_item_state("zaddat_bishop")
			if(hood)
				hood.name = "\improper Security Bishop-patterned Shroud helmet"
				hood.desc = "The Shroud helmet that inspired a dozen lawsuits. This one has a layer of armor"
				hood.set_icon_state("zaddat_bishop")
				hood.set_item_state("zaddat_bishop")
		if("Rugged")
			name = "Security rugged Shroud"
			base_name = "rugged Shroud"
			desc = "This Shroud was patterned after from First Contact era human voidsuits. This one has a layer of armor"
			set_icon_state("zaddat_rugged")
			set_item_state("zaddat_rugged")
			if(hood)
				hood.name = "Security rugged Shroud helmet"
				hood.desc = "Supposedly, this helmet should make humans more comfortable and familiar with the Zaddat. This one has a layer of armor"
				hood.set_icon_state("zaddat_rugged")
				hood.set_item_state("zaddat_rugged")

	to_chat(M, "You finish customizing your Shroud. Looking good!")
	set_has_been_customized(TRUE)
	return TRUE


/obj/item/clothing/suit/space/void/zaddat/engineer/zaddat_customize(mob/user, selected_style = null)
	var/mob/M = user
	if(isnull(selected_style))
		return open_style_request(user, "Select Style")
	var/suit_style = selected_style
	switch(suit_style)
		if("Engineer")
			name = "\improper Rad-Plated Engineer's Guild Shroud"
			base_name = "\improper Engineer's Guild Shroud"
			desc = "This rugged Shroud was created by the Xozi Engineering Guild. It has extra radiation shielding"
			set_icon_state("zaddat_engie")
			set_item_state("zaddat_engie")
			if(hood)
				hood.name = "\improper Rad-Plated Engineer's Guild Shroud helmet"
				hood.desc = "A Shroud helmet designed for good visibility in low-light environments. It has extra radiation shielding"
				hood.set_icon_state("zaddat_engie")
				hood.set_item_state("zaddat_engie")
		if("Spacer")
			name = "\improper Rad-Plated Spacer's Guild Shroud"
			base_name = "\improper Spacer's Guild Shroud"
			desc = "The blue plastic Shroud worn by members of the Zaddat Spacer's Guild. It has extra radiation shielding"
			set_icon_state("zaddat_spacer")
			set_item_state("zaddat_spacer")
			if(hood)
				hood.name = "\improper Rad-Plated Spacer's Guild Shroud helmet"
				hood.desc = "A cool plastic-and-glass helmet designed after popular adventure fiction. It has extra radiation shielding"
				hood.set_icon_state("zaddat_spacer")
				hood.set_item_state("zaddat_spacer")
		if("Knight")
			name = "\improper Rad-Plated Knight's Shroud"
			base_name = "\improper Knight's Shroud"
			desc = "This distinctive steel-plated Shroud was popularized by the Noble Guild. It has extra radiation shielding"
			set_icon_state("zaddat_knight")
			set_item_state("zaddat_knight")
			if(hood)
				hood.name = "\improper Rad-Plated Knight's Shroud helm"
				hood.desc = "This spaceworthy helmet was patterned after the knight's helmets used by Zaddat before their discovery by the Unathi. It has extra radiation shielding"
				hood.set_icon_state("zaddat_knight")
				hood.set_item_state("zaddat_knight")
		if("Fashion")
			name = "\improper Rad-Plated Avazi House Shroud"
			base_name = "\improper Avazi House Shroud"
			desc = "The designers of the Avazi Fashion House are among the most renowned in Zaddat society, and their Shroud designs second to none. It has extra radiation shielding"
			set_icon_state("zaddat_fashion")
			set_item_state("zaddat_fashion")
			if(hood)
				hood.name = "\improper Rad-Plated Avazi House Shroud helmet"
				hood.desc = "The Avazi Fashion House recently designed this popular Shroud helmet, designed to pleasingly frame a Zaddat's face. It has extra radiation shielding"
				hood.set_icon_state("zaddat_fashion")
				hood.set_item_state("zaddat_fashion")
		if("Bishop")
			name = "\improper Rad-Plated Bishop-patterned Shroud"
			base_name = "\improper Bishop-patterned Shroud"
			desc = "The bold designers of the Dzaz Fashion House chose to make this Bishop-themed Shroud design as a commentary on the symbiotic nature of Vanax and human culture. Allegedly. It has extra radiation shielding"
			set_icon_state("zaddat_bishop")
			set_item_state("zaddat_bishop")
			if(hood)
				hood.name = "\improper Rad-Plated Bishop-patterned Shroud helmet"
				hood.desc = "The Shroud helmet that inspired a dozen lawsuits. It has extra radiation shielding"
				hood.set_icon_state("zaddat_bishop")
				hood.set_item_state("zaddat_bishop")
		if("Rugged")
			name = "rugged Rad-Plated Shroud"
			base_name = "rugged Shroud"
			desc = "This Shroud was patterned after from First Contact era human voidsuits. It has extra radiation shielding"
			set_icon_state("zaddat_rugged")
			set_item_state("zaddat_rugged")
			if(hood)
				hood.name = "rugged Rad-Plated Shroud helmet"
				hood.desc = "Supposedly, this helmet should make humans more comfortable and familiar with the Zaddat. It has extra radiation shielding"
				hood.set_icon_state("zaddat_rugged")
				hood.set_item_state("zaddat_rugged")
		if("Soft")
			name = "\improper Rad-Plated soft Shroud"
			base_name = "\improper soft Shroud"
			desc = "Material and design is chosen for practical reasons, making it take as little space as possible when stowed whilst also providing reasonable comfort when worn for long periods. It has extra radiation shielding"
			set_icon_state("zaddat_soft")
			set_item_state("zaddat_soft")
			if(hood)
				hood.name = "\improper Rad-Plated soft Shroud hood"
				hood.desc = "Not as solid as a proper helmet, but works nonetheless. It has extra radiation shielding"
				hood.set_icon_state("zaddat_soft")
				hood.set_item_state("zaddat_soft")

	to_chat(M, "You finish customizing your Shroud. Looking good!")
	set_has_been_customized(TRUE)
	return TRUE

/obj/item/clothing/suit/space/void/zaddat/proc/open_style_request(mob/user, prompt_title as text) as null
	var/original_client_ckey
	if(istype(user, /client))
		var/client/C = user
		original_client_ckey = C.ckey
		user = C.mob
	if(!ismob(user) || QDELETED(user))
		return
	open_request(src, /datum/prompt/choice/shroud_style, PROC_REF(style_chosen), answerer = user, title = prompt_title, original_client_ckey = original_client_ckey)

/obj/item/clothing/suit/space/void/zaddat/proc/style_chosen(datum/act/request/A) as null
	if(!A.answer)
		return
	apply_style_answer(A)
	SStgui.update_uis(src)

/obj/item/clothing/suit/space/void/zaddat/proc/apply_style_answer(datum/act/request/A) as num
	var/datum/prompt/choice/shroud_style/request = A.request
	var/client/responder = request.original_client_ckey ? GLOB.directory[request.original_client_ckey] : null
	var/mob/user = request.original_client_ckey ? responder?.mob : request.answerer
	return zaddat_customize(user, A.answer.value)

/datum/prompt/choice/shroud_style
	question = "Which suit style would you like?"
	timeout = 0
	choices = list("Engineer", "Spacer", "Knight", "Fashion", "Bishop", "Hegemony", "Rugged", "Soft")
	var/original_client_ckey //: text|null

/datum/prompt/choice/shroud_style/recheck_extra()
	. = ..()
	if(.)
		return
	if(original_client_ckey && !GLOB.directory[original_client_ckey])
		return "gone"
	return null

CAPABILITIES(/obj/item/clothing/suit/space/void/zaddat/engineer)
	configure(atom_rules(armor_spec = "bio=100;rad=100;cold=60"))

CAPABILITIES(/obj/item/clothing/head/helmet/space/void/zaddat/engineer)
	configure(atom_rules(armor_spec = "bio=100;rad=100;cold=60"))

CAPABILITIES(/obj/item/clothing/suit/space/void/zaddat/security)
	configure(atom_rules(armor_spec = "melee=30;bullet=20;laser=20;energy=10;bomb=10;bio=100;rad=30;cold=60"))

CAPABILITIES(/obj/item/clothing/head/helmet/space/void/zaddat/security)
	configure(atom_rules(armor_spec = "melee=30;bullet=20;laser=20;energy=10;bomb=10;bio=100;rad=30;cold=60"))
