/obj/structure/closet/crate/secure/lootsafe
	name = "secure safe"
	desc = "A huge chunk of metal with a dial embedded in it. Fine print on the dial reads \"Scarborough Arms - 2 tumbler safe, guaranteed thermite resistant, explosion resistant, and assistant resistant.\""
	icon = 'icons/obj/structures.dmi' //I should coder sprite something but for now using normal safe
	icon_state = "safe"
	anchored = TRUE
	density = TRUE
	max_integrity = 500 //Cause in heavy defended areas and thermite resistaint
	locked = 1
	var/hackguard = 10 as num

// A safe takes the emag only while it is locked: one that is open spends no charge. The sequencer may open it, call a drone, or do nothing.
CAPABILITIES(/obj/structure/closet/crate/secure/lootsafe)
	extend("emag.use", needs(req_is(LOCK_LOCKED, because = MSG(emag/already))))
	extend("emag.subvert", needs(req_is(LOCK_LOCKED, because = MSG(emag/already))))

/obj/structure/closet/crate/secure/lootsafe/on_emag(datum/act/op/A)
	var/mob/user = A.actor
	if(prob(60 - hackguard))
		to_chat(user, span_notice("The safe unlocks!"))
		force_lock(FALSE)
	else if(prob(15 + hackguard))
		to_chat(user, span_notice("The safe buzzes as a security drone is teleported in!"))
		new /mob/living/simple_mob/mechanical/combat_drone (src.loc) //if I ever make security stun drones remind me to replace this with those
	else
		to_chat(user, span_notice("The safe buzzes but the security systems don't trigger."))
	return OP_OK

//Loot for lootsafes
/obj/structure/closet/crate/secure/lootsafe/proc/generate_loot() as null
	var/lootvalue = 0
	while(lootvalue <= 15) //if the initial generation gives you less than 10 points of stuff, add more stuff
		//pick a thing to add to the crate - the format is "list(filepath, value) = weight,"
		var/choice = list()
		choice = pickweight(list(
			list(/obj/item/spacecash/c500, 3) = 5,
			list(/obj/item/spacecash/c200, 3) = 5,
			list(/obj/item/spacecash/c100, 3) = 5,
			list(/obj/item/spacecash/c50, 3) = 5,
			list(/obj/item/spacecash/c20, 3) = 5,
			list(pick(/obj/item/multitool/alien,
				/obj/item/stack/cable_coil/alien,
				/obj/item/tool/crowbar/alien,
				/obj/item/tool/screwdriver/alien,
				/obj/item/weldingtool/alien,
				/obj/item/tool/wirecutters/alien,
				/obj/item/tool/wrench/alien), 3) = 10,
			list(/obj/item/seeds/random, 3) = 10,
			list(pick(subtypesof(/obj/item/storage/firstaid)), 3) = 15,
			list(/obj/item/grenade/flashbang/clusterbang, 3) = 10,
			list(pick(subtypesof(/obj/item/stock_parts) - /obj/item/stock_parts/subspace), 3) = 5,
			list(/obj/item/rig/ch/precursor, 3) = 5,
			list(/obj/item/rig/combat, 3) = 15,
			list(/obj/item/rig/merc, 3) = 10,
			list(/obj/item/rig/internalaffairs, 3) = 10,
			list(/obj/item/rig/baymed, 3) = 10,
			list(/obj/item/gun/energy/vepr/plasma, 3) = 5,
			list(/obj/item/gun/energy/laser/vepr, 3) = 5,
			list(/obj/item/gun/projectile/automatic/l6_saw, 3) = 10,
			list(/obj/item/gun/projectile/automatic/tommygun, 3) = 10,
			list(/obj/item/holosign_creator/combifan, 3) = 15,
			list(/obj/item/rcd, 3) = 15,
			list(/obj/item/gun/energy/medigun, 3) = 10,
			list(/obj/item/gun/energy/sickshot, 3) = 5,
			list(/obj/item/slime_extract/purple, 3) = 10,
			list(/obj/item/slime_extract/bluespace, 3) = 10,
			list(/obj/item/slime_extract/blue, 3) = 10,
			list(/obj/item/slime_extract/red, 3) = 10,
			list(/obj/item/slime_extract/emerald, 3) = 10,
			list(/obj/item/slime_extract/cerulean, 3) = 10,
			list(/obj/item/slime_extract/ruby, 3) = 10,
			list(/obj/item/slime_extract/green, 3) = 10,
			list(/obj/item/slime_extract/pink, 3) = 10,
			list(/obj/item/slime_extract/oil, 3) = 10,
			list(/obj/item/slime_extract/dark_blue, 3) = 10,
			list(/obj/item/slime_extract/dark_purple, 3) = 10,
			list(/obj/item/clothing/glasses/omni, 3) = 10,
			list(/obj/item/clothing/glasses/thermal, 3) = 10,
			list(/obj/item/clothing/glasses/night, 3) = 15,
			list(/obj/item/stack/material/void_opal, 3) = 5,
			list(/obj/item/inducer/syndicate, 3) = 10,
			list(/obj/item/melee/energy/axe, 3) = 10,
			list(/obj/item/rig_module/chem_dispenser/ninja, 3) = 10,
			list(/obj/item/rig_module/vision/multi, 3) = 5,
			list(/obj/item/rig_module/mounted/energy_blade, 3) = 5,
			list(/obj/item/perfect_tele, 3) = 15
			))
		var/path = choice[1]
		var/value = choice[2]
		new path(src)
		lootvalue += value

// The Deca-code lock of the coded safes (numberlock, devillock): the code is `codelen` unique characters, `attempts` wrong guesses blow the safe up, and a
// multitool reads how close the last guess was (bulls and cows). A coded safe has no ID lock: a hand or any held thing asks for the code.
/obj/structure/closet/crate/secure/lootsafe
	var/list/code //: list(text)
	var/list/lastattempt //: list(text)
	var/attempts = 10 as num
	var/codelen = 5 as num

MSG_DEF_SELF(lootsafe/locked_with_code, "The crate is locked with a Deca-code lock.")

/// The characters a code is made of, each used once.
TYPE_TABLE_DECLARE(/obj/structure/closet/crate/secure/lootsafe, code_alphabet, list("1", "2", "3", "4", "5", "6", "7", "8", "9", "0"))
TYPE_TABLE(/obj/structure/closet/crate/secure/lootsafe/devillock, code_alphabet, list("1", "2", "3", "4", "5", "6", "7", "8", "9", "0", "A", "B", "C", "D", "E", "F", "G", "H", "I", "J", "K", "L", "M", "N", "O", "P", "Q", "R", "S", "T", "U", "V", "W", "X", "Y", "Z"))

/// Makes the code.
/obj/structure/closet/crate/secure/lootsafe/proc/make_code() as null
	var/list/digits = TYPE_TABLE_COPY(src, code_alphabet)
	for(var/i in 1 to codelen)
		var/next_digit = pick(digits)
		LAZYADD(code, next_digit)
		digits -= code[length(code)]

/obj/structure/closet/crate/secure/lootsafe/proc/code_question(datum/act/A) as text
	return "Enter [codelen] digits. All digits must be unique."

/// A guess was typed in: bad ones are left alone, a right one unlocks, a wrong one costs an attempt (the last one blows the safe up).
/obj/structure/closet/crate/secure/lootsafe/proc/code_entered(datum/act/op/A) as num
	var/mob/user = A.actor
	var/datum/request/R = A.answer
	var/input = R?.value
	var/list/sanitised /*: list(num) */ = list()
	var/sanitycheck = 1
	for(var/i=1,i<=length(input),i++) //put the guess into a list
		sanitised += text2num(copytext(input,i,i+1))
	for(var/i=1,i<=(length(input)-1),i++) //compare each digit in the guess to all those following it
		for(var/j=(i+1),j<=length(input),j++)
			if(sanitised[i] == sanitised[j])
				sanitycheck = null //if a digit is repeated, reject the input

	if(input == null || sanitycheck == null || length(input) != codelen)
		to_chat(user, span_notice("You leave the crate alone."))
	else if(check_input(input))
		to_chat(user, span_notice("The crate unlocks!"))
		play_sfx(src, SFX_MACHINES_LOCKRESET)
		force_lock(FALSE)
	else
		visible_message(span_warning("A red light on \the [src]'s control panel flashes briefly."))
		attempts--
		if (attempts == 0)
			to_chat(user, span_danger("The crate's anti-tamper system activates!"), type = MESSAGE_TYPE_WARNING)
			var/turf/T = get_turf(src.loc)
			explosion(T, 0, 0, 1, 2)
			spent(src)
	return OP_OK

/obj/structure/closet/crate/secure/lootsafe/proc/check_input(input) as num
	if(length(input) != codelen)
		return 0

	. = 1
	LAZYCLEARLIST(lastattempt)
	for(var/i in 1 to codelen)
		var/guesschar = copytext(input, i, i+1)
		LAZYADD(lastattempt, guesschar)
		if(guesschar != code[i])
			. = 0

/// A multitool reads the lock.
/obj/structure/closet/crate/secure/lootsafe/proc/code_analysed(datum/act/op/A) as num
	var/mob/user = A.actor
	// Greetings Urist McProfessor, how about a nice game of cows and bulls?
	to_chat(user, span_notice("DECA-CODE LOCK ANALYSIS:"))
	if (attempts == 1)
		to_chat(user, span_warning("* Anti-Tamper system will activate on the next failed access attempt."))
	else
		to_chat(user, span_notice("* Anti-Tamper system will activate after [src.attempts] failed access attempts."))
	if(length(lastattempt))
		var/bulls = 0
		var/cows = 0

		var/list/code_contents /*: list(text) */ = code.Copy()
		for(var/i in 1 to codelen)
			if(LAZYACCESS(lastattempt, i) == code[i])
				++bulls
			else if(LAZYACCESS(lastattempt, i) in code_contents)
				++cows
			code_contents -= LAZYACCESS(lastattempt, i)
		var/previousattempt = null //convert back to string for readback
		for(var/i in 1 to codelen)
			previousattempt = addtext(previousattempt, LAZYACCESS(lastattempt, i))
		to_chat(user, span_notice("Last code attempt, [previousattempt], had [bulls] correct digits at correct positions and [cows] correct digits at incorrect positions."))
	return OP_OK

/obj/structure/closet/crate/secure/lootsafe/numberlock
	desc = "A huge chunk of metal with a keypad embedded in it. Fine print above the keypad reads, Guaranteed thermite resistant, explosion resistant, and assistant resistant.\""

CAPABILITIES(/obj/structure/closet/crate/secure/lootsafe/numberlock)
	setup(TYPE_PROC_REF(/obj/structure/closet/crate/secure/lootsafe, prepare_code_and_loot))
	without("lock.toggle")
	without("lock.toggle_worn")
	without("lock_with_item")
	op("enter_code", inputs(hand(), item(/obj/item)), label("Enter code"), when(LOCK_LOCKED), when(not(nameof(opened))), priority(OP_PRIORITY_NORMAL + 1),
		begins(MSG(lootsafe/locked_with_code)), asks(/datum/prompt/text, fields = list("question" = computed(PROC_REF(code_question)), "title" = "Deca-Code Lock")), then(PROC_REF(code_entered)))
	op("analyse", tool(TOOL_MULTITOOL), label("Analyse the lock"), when(LOCK_LOCKED), priority(OP_PRIORITY_PART + 5), wait(0), then(PROC_REF(code_analysed)))

/obj/structure/closet/crate/secure/lootsafe/numberlock/extraguard
	hackguard = 20

/obj/structure/closet/crate/secure/lootsafe/numberlock/weak
	hackguard = 5
	codelen = 3


//Currently Admeme things but due to chatter I have ideas on how to expand this later
//Concept is you either A) go and get the keycard, or B) brute force.
/obj/structure/closet/crate/secure/lootsafe/devillock
	desc = "A huge chunk of metal with a keyboard imprinted in it.\""
	hackguard = 45
	req_access = list(150)
	attempts = 100
	codelen = 10

CAPABILITIES(/obj/structure/closet/crate/secure/lootsafe/devillock)
	setup(TYPE_PROC_REF(/obj/structure/closet/crate/secure/lootsafe, prepare_code_and_loot))
	without("lock.toggle")
	without("lock.toggle_worn")
	without("lock_with_item")
	op("enter_code", inputs(hand(), item(/obj/item)), label("Enter code"), when(LOCK_LOCKED), when(not(nameof(opened))), priority(OP_PRIORITY_NORMAL + 1),
		begins(MSG(lootsafe/locked_with_code)), asks(/datum/prompt/text, fields = list("question" = computed(PROC_REF(code_question)), "title" = "Deca-Code Lock")), then(PROC_REF(code_entered)))
	op("analyse", tool(TOOL_MULTITOOL), label("Analyse the lock"), when(LOCK_LOCKED), priority(OP_PRIORITY_PART + 5), wait(0), then(PROC_REF(code_analysed)))

/obj/item/card/id/bosskey
	name = "Strange ID"
	desc = "A golden card which seems unnatural in nature."
	icon_state = "gold-id"
	item_state = "gold_id"
	access = list(150)


/obj/structure/closet/crate/secure/lootsafe/proc/prepare_code_and_loot() as null
	make_code()
	generate_loot()
