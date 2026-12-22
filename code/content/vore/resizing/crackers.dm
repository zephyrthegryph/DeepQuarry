//A bluespace cracker item that can be pulled between two characters.
//The winner of the pull has an effect applied to them.
//Crackers do already exist, but these ones are a more memey scene item.

#define SHRINKING_CRACKER "shrinking"
#define GROWING_CRACKER "growing"
#define DRUGGED_CRACKER "drugged"
#define INVISIBLE_CRACKER "invisibility"
#define FALLING_CRACKER "knockdown"
#define TELEPORTING_CRACKER "teleport"
#define WEALTHY_CRACKER "wealth"

/obj/item/cracker
	name = "bluespace cracker" //I have no idea why this was called shrink ray when this increased and decreased size.
	desc = "A celebratory little game with a bluespace twist! Pull it between two people until it snaps, and the person who recieves the larger end gets a prize!"
	icon = 'icons/obj/crackers.dmi'
	icon_state = "blue"
	item_icons = list(
		slot_l_hand_str = 'icons/mob/items/lefthand_cracker.dmi',
		slot_r_hand_str = 'icons/mob/items/righthand_cracker.dmi',
		)
	item_state = "blue"
	var/rigged = 0 as num //So that they can be rigged by varedits to go one way or the other. positive values mean holder always wins, negative values mean target always wins.
	var/prize as text|null //What prize we have loaded
	var/joke as text|null //What joke we have loaded

CAPABILITIES(/obj/item/cracker)
	rolls(nameof(prize), PROC_REF(roll_prize))
	rolls(nameof(joke), pick_one(list("When is a boat just like snow? When it's adrift.",
		"What happens to naughty elves? Santa gives them the sack.",
		"What do you call an old snowman? Water.",
		"Why has Santa been banned from sooty chimneys? Carbon footprints.",
		"What goes down but doesn't come up? A yo.",
		"What's green and fuzzy, has four legs and would kill you if it fell from a tree? A pool table.",
		"Why did the blind man fall into the well? Because he couldn't see that well.",
		"What did the pirate get on his report card? Seven Cs",
		"What do you call a fish with no eyes? Fsh",
		"How do you make an egg roll? You push it.",
		"What do you call a deer with no eyes? NO EYED DEER!",
		"What's red, and smells like blue paint? Red paint.",
		"Where do cows go to dance? A meat ball.",
		"What do you call a person who steals all your toenail clippings? A cliptoemaniac.",
		"What's brown and sticky? A stick.",
		"What's the best way to kill a circus? Go for the juggler.",
		"What do you call a cow with no legs? Ground Beef.",
		"Why'd the scarecrow win the Nobel prize? He was outstanding in his field.")))
	rolls(nameof(icon_state), PROC_REF(roll_look))

/// What it holds (rolled; the cracker kinds are defines local to this file). A themed subtype keeps its compiled prize.
/obj/item/cracker/proc/roll_prize(datum/roller/R) as text
	if(prize)
		return prize
	return R.choose(list(SHRINKING_CRACKER,GROWING_CRACKER,DRUGGED_CRACKER,INVISIBLE_CRACKER,FALLING_CRACKER,TELEPORTING_CRACKER,WEALTHY_CRACKER))

/// Rolled before init (rolls(), code/engine/lifeforms/rolls.dm): what the old Initialize() drew from the world RNG.
/obj/item/cracker/proc/roll_look(datum/roller/R) as text
	var/style = R.choose(list("blue","green","yellow","red","heart","hazard"))
	set_item_state(style)
	return style

/obj/item/cracker/attack(mob/living/M, mob/living/user, target_zone as text, attack_modifier as num)
	if(!istype(M, /mob/living/carbon/human))
		return ITEM_INTERACT_FAILURE
	var/mob/living/carbon/human/target = M
	if(target.stat)
		return ITEM_INTERACT_FAILURE
	if(target == user)
		to_chat(user, span_notice("You can't pull \the [src] by yourself, that would just be sad!"))
		return ITEM_INTERACT_FAILURE
	open_request(src, /datum/prompt/choice/cracker_pull, PROC_REF(cracker_pull_answered), answerer = target, subject = user, question = "\The [user] is offering to pull \the [src] with you, do you want to pull it?")
	to_chat(user, span_notice("You offer \the [src] to \the [target] to pull and wait to see how whether they do."))
	return ITEM_INTERACT_SUCCESS

/obj/item/cracker/proc/pull_cracker(mob/living/user, mob/living/carbon/human/target) as num
	var/mob/living/carbon/human/winner
	var/mob/living/carbon/human/loser
	if(!rigged)
		if(prob(50))
			winner = user
			loser = target
		else
			winner = target
			loser = user
	else
		if(rigged > 0)
			winner = user
			loser = target
		else
			winner = target
			loser = user
	if(has_trait(loser, TRAIT_UNLUCKY) && prob(66))
		if(prize in list(SHRINKING_CRACKER, GROWING_CRACKER, DRUGGED_CRACKER, FALLING_CRACKER, TELEPORTING_CRACKER)) //If we're unlucky and the prize is bad, chance for us to get it!
			var/former_winner = winner
			winner = loser
			loser = former_winner

	var/spawnloc = get_turf(winner)

	act_message(winner, null, MSG_SELF(span_notice("You win the cracker prize!")), MSG_OTHERS(span_notice("%U% wins the cracker prize!")))
	switch(prize)
		if(SHRINKING_CRACKER)
			winner.resize(0.25, allow_stripping = TRUE)
			act_message(winner, null, others = span_bold("%U%") + " shrinks suddenly!")
		if(GROWING_CRACKER)
			winner.resize(2)
			act_message(winner, null, others = span_bold("%U%") + " grows in height suddenly.")
		if(DRUGGED_CRACKER)
			winner.status_at_least(STAT_DRUGGED, 50)
		if(INVISIBLE_CRACKER)
			if(!get_cloaked(winner))
				act_message(winner, null, others = span_bold("%U%") + " vanishes from sight.")
				winner.cloak()
			after(winner, 1 MINUTE, TYPE_PROC_REF(/mob/living, glamour_cloak_expires))
		if(FALLING_CRACKER)
			act_message(winner, null, others = span_bold("%U%") + " is suddenly knocked to the ground.")
			winner.status_set(STAT_WEAKENED, max(winner.status_units(STAT_WEAKENED),50))
		if(TELEPORTING_CRACKER)
			if(can_spontaneous_vore(loser, winner))
				act_message(winner, null, others = span_bold("%U%") + " is teleported to somewhere nearby...")
				var/T = get_turf(winner)
				play_sfx(T, SFX_SPARKS)
				anim(T,winner,'icons/mob/mob.dmi',,"phaseout",,winner.dir)
				vore_selected_of(loser).nom_atom(winner)
		if(WEALTHY_CRACKER)
			new /obj/random/cash/huge(spawnloc)
			new /obj/random/cash/huge(spawnloc)
			act_message(winner, null, others = span_bold("%U%") + " has a whole load of cash fall at their feet!")

	play_sfx(user, SFX_EFFECTS_SNAP)
	user.drop_item(src)
	new /obj/random/toy(spawnloc)
	new /obj/item/clothing/head/paper_crown(spawnloc)
	var/obj/item/paper/cracker_joke/J = new(spawnloc)
	J.set_info(joke)
	consume(src, user)
	return ITEM_INTERACT_SUCCESS

/obj/item/cracker/shrinking
	name = "shrinking bluespace cracker"
	prize = SHRINKING_CRACKER

/obj/item/cracker/growing
	name = "growing bluespace cracker"
	prize = GROWING_CRACKER

/obj/item/cracker/invisibility
	name = "cloaking bluespace cracker"
	prize = INVISIBLE_CRACKER

/obj/item/cracker/drugged
	name = "psychedelic bluespace cracker"
	prize = GROWING_CRACKER

/obj/item/cracker/knockover
	name = "forceful bluespace cracker"
	prize = FALLING_CRACKER

/obj/item/cracker/vore
	name = "teleporting bluespace cracker"
	prize = TELEPORTING_CRACKER

/obj/item/cracker/money
	name = "fortuitous bluespace cracker"
	prize = WEALTHY_CRACKER

/obj/item/clothing/head/paper_crown
	name = "paper crown"
	icon_state = "paper_crown_blue"
	item_state = "paper_crown_blue"
	item_icons = list(slot_head_str = 'icons/inventory/head/mob.dmi')
	desc = "A paper crown so thin that you can see through it."

CAPABILITIES(/obj/item/clothing/head/paper_crown)
	configure(atom_rules(armor_spec = ""))
	configure(item_worn(hides = 0, covers = 0))
	rolls(nameof(icon_state), PROC_REF(roll_look))

/// Rolled before init (rolls(), code/engine/lifeforms/rolls.dm): what the old Initialize() drew from the world RNG.
/obj/item/clothing/head/paper_crown/proc/roll_look(datum/roller/R) as text
	var/style = R.choose(list("paper_crown_blue","paper_crown_green","paper_crown_yellow","paper_crown_red","paper_crown_pink"))
	set_item_state(style)
	return style

/obj/item/paper/cracker_joke
	name = "joke"
	icon_state = "joke"

/// The joke keeps its mapped state.
/obj/item/paper/cracker_joke/look_parts(datum/look/look)
	return

#undef SHRINKING_CRACKER
#undef GROWING_CRACKER
#undef DRUGGED_CRACKER
#undef INVISIBLE_CRACKER
#undef FALLING_CRACKER
#undef TELEPORTING_CRACKER
#undef WEALTHY_CRACKER

/datum/prompt/choice/cracker_pull
	choices = list("Yes", "No")
	buttons = TRUE
	title = "Pull Cracker"
	timeout = 0
	recheck_on_open = TRUE

/datum/prompt/choice/cracker_pull/recheck_extra()
	var/mob/living/user = subject
	var/mob/living/carbon/human/target = answerer
	if(QDELETED(owner) || QDELETED(user) || QDELETED(target))
		return "gone"
	if(isnull(value))
		return null
	if(!istype(target) || target.stat || target == user)
		return "cracker target"
	if(value == "Yes" && user.get_active_hand() != owner)
		return "cracker not held"
	return null

/obj/item/cracker/proc/cracker_pull_answered(datum/act/request/A) as null
	if(isnull(A.request.value) || A.request.last_error == "gone")
		return
	var/mob/living/user = A.request.subject
	var/mob/living/carbon/human/target = A.request.answerer
	SStgui.update_uis(src)
	if(A.answer)
		if(A.answer.value == "No")
			to_chat(user, span_notice("\The [target] chose not to pull \the [src]!"))
		else
			pull_cracker(user, target)
	else if(A.request.last_error == "cracker not held")
		to_chat(user, span_notice("\The [src] is no longer in-hand!"))
		to_chat(target, span_notice("\The [src] is no longer in-hand!"))
