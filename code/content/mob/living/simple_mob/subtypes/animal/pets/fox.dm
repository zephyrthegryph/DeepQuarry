/mob/living/simple_mob/animal/passive/fox
	name = "fox"
	desc = "It's a fox. I wonder what it says?"
	tt_desc = "Vulpes vulpes"

	icon_state = "fox2"
	icon_living = "fox2"
	icon_dead = "fox2_dead"
	icon_rest = "fox2_rest"
	icon = 'icons/mob/pets.dmi'

	movement_cooldown = -1
	see_in_dark = 6
	mob_size = MOB_SMALL //Foxes are not smaller than cats so bumping them up to small


	response_help = "scritches"
	response_disarm = "gently pushes aside"
	response_harm = "kicks"

	min_oxy = 16 			//Require atleast 16kPA oxygen
	minbodytemp = 223		//Below -50 Degrees Celcius
	maxbodytemp = 323		//Above 50 Degrees Celcius


	holder_type = /obj/item/holder/fox

	var/turns_since_scan = 0 as num

CAPABILITIES(/mob/living/simple_mob/animal/passive/fox)
	configure(mob_rules(faction = FACTION_FOX))
	configure(living_rules(say_list_type = /datum/say_list/fox))
	configure(butchery_rules(meat_type = /obj/item/reagent_containers/food/snacks/meat/fox, meat_amount = 2))

/datum/say_list/fox
	speak = list("Ack-Ack","Ack-Ack-Ack-Ackawoooo","Awoo","Tchoff")
	emote_hear = list("howls","barks","geckers",)
	emote_see = list("shakes its head", "shivers", "geckers")
	say_maybe_target = list("Yip?","Yap?")
	say_got_target = list("YAP!","YIP!")

/mob/living/simple_mob/animal/passive/fox/load_default_bellies()
	. = ..()
	var/obj/belly/B = vore_selected_of(src)
	B.name = "Stomach"
	B.desc = "Slick foxguts. Cute on the outside, slimy on the inside!"

	B.own_emote_lists()
	B.set_emote_lists_at(DM_HOLD, list(
		"The foxguts knead and churn around you harmlessly.",
		"With a loud glorp, some air shifts inside the belly.",
		"A thick drop of warm bellyslime drips onto you from above.",
		"The fox turns suddenly, causing you to shift a little.",
		"During a moment of relative silence, you can hear the fox breathing.",
		"The slimey stomach walls squeeze you lightly, then relax."))

	B.own_emote_lists()
	B.set_emote_lists_at(DM_DIGEST, list(
		"The guts knead at you, trying to work you into thick soup.",
		"You're ground on by the slimey walls, treated like a mouse.",
		"The acrid air is hard to breathe, and stings at your lungs.",
		"You can feel the acids coating you, ground in by the slick walls.",
		"The fox's stomach churns hungrily over your form, trying to take you.",
		"With a loud glorp, the stomach spills more acids onto you."))

/mob/living/simple_mob/animal/passive/fox/apply_melee_effects(atom/A)
	if(ismouse(A))
		var/mob/living/simple_mob/animal/passive/mouse/mouse = A
		if(mouse.get_endurance() < 20) // In case a badmin makes giant mice or something.
			mouse.splat()
			visible_emote(pick("bites \the [mouse]!", "toys with \the [mouse].", "chomps on \the [mouse]!"))
	else
		..()

/// A fox dragged onto a human who is not in combat mode is scooped up; any other drop is the mob's own (drop_input()).
/mob/living/simple_mob/animal/passive/fox/drop_input(datum/act/input/A)
	var/mob/living/carbon/H = A.over
	if(!istype(H) || !Adjacent(H))
		return ..()

	if(!H.combat_mode)
		get_scooped(H)
		return TRUE
	return ..()

/mob/living/simple_mob/animal/passive/fox/get_scooped(mob/living/carbon/grabber)
	if (stat >= DEAD)
		return //since the holder icon looks like a living cat
	..()

/mob/living/simple_mob/animal/passive/fox/renault/IIsAlly(mob/living/L)
	if(L == friend) // Always be pals with our special friend.
		return TRUE

	. = ..()

	if(.) // We're pals, but they might be a dirty mouse (or any other small fun to kill pest)...
		if(has_trait(L, TRAIT_AMBIENT_PEST_MOB))
			return FALSE // Cats and mice can never get along.

/// Renault only befriends one person: anyone else is ignored, and the same person is told they already are.
/mob/living/simple_mob/animal/passive/fox/renault/proc/become_friends_ready(datum/act/op/A) as text
	if(friend)
		if(friend == A.actor)
			return span_notice("\The [src] is already your friend!")
		return span_warning("\The [src] ignores you.")
	return null

/mob/living/simple_mob/animal/passive/fox/renault/proc/become_friends_op(datum/act/op/A) as null
	var/mob/living/L = A.actor
	rel_set(src, nameof(friend), L)
	face_atom(L)
	to_chat(L, span_notice("\The [src] is now your friend!"))
	visible_emote(pick("nips [friend].", "brushes against [friend].", "tugs on [friend].", "chrrrrs."))

	if((ai_brain != null))
		var/datum/ai_brain/AI = ai_brain
		AI.set_follow(friend)

/* Old fox friend AI, I'm not sure how to add the fancy "friend is dead" stuff so I'm commenting it out for someone else to figure it out, this is just baseline stuff.
//Basic friend AI
/mob/living/simple_mob/animal/passive/fox/fluff
	var/mob/living/carbon/human/friend
	var/befriend_job = null

/mob/living/simple_mob/animal/passive/fox/fluff/life_type_post_due()
	return TRUE

/mob/living/simple_mob/animal/passive/fox/fluff/life_type_post(datum/seq_frame/life/F)
	..()
	if(!F.alive() || !friend) return

	var/friend_dist = get_dist(src,friend)

	if (friend_dist <= 4)
		if(stance == STANCE_IDLE)
			if(set_follow(friend))
				handle_stance(STANCE_FOLLOW)

	if (friend_dist <= 1)
		if (friend.stat >= DEAD || friend.is_critical())
			if (prob((friend.stat < DEAD)? 50 : 15))
				var/verb = pick("yaps", "howls", "whines")
				audible_emote(pick("[verb] in distress.", "[verb] anxiously."))
		else
			if (prob(5))
				visible_emote(pick("nips [friend].",
								   "brushes against [friend].",
								   "tugs on [friend].",
								   "chrrrrs."))
	else if (friend.vitality() <= 0.5)
		if (prob(10))
			var/verb = pick("yaps", "howls", "whines")
			audible_emote("[verb] anxiously.")

/mob/living/simple_mob/animal/passive/fox/fluff/verb/friend()
	set name = "Become Friends"
	set category = VERB_CAT_IC_GAME
	set src in view(1)

	if(friend && usr == friend)
		set_dir(get_dir(src, friend))
		say("Yap!")
		return

	if (!(ishuman(usr) && befriend_job && usr.job == befriend_job))
		to_chat(usr, span_notice("[src] ignores you."))
		return

	friend = usr

	set_dir(get_dir(src, friend))
	say("Yap!")
*/

//Captain fox
/mob/living/simple_mob/animal/passive/fox/renault
	name = "Renault"
	desc = "Renault, the " + JOB_SITE_MANAGER + "'s trustworthy fox. I wonder what it says?"
	tt_desc = "Vulpes nobilis"
	//befriend_job = "Site Manager" Sebbe edit: couldn't make this work, commenting out for now.

	var/mob/living/friend = null // Our best pal, who we'll follow. awoo.

CAPABILITIES(/mob/living/simple_mob/animal/passive/fox/renault)
	op("become_friends", menu(inspect_only = TRUE, desc = "Make friends with the animal. It follows its one friend around."), label("Become Friends"), when(req_actor_kind(/mob/living)), needs(req_adjacent(), req(PROC_REF(become_friends_ready))), then(PROC_REF(become_friends_op)))
	ref_one(nameof(friend), /mob/living)
	configure(mob_movement(makes_dirt = FALSE))

/mob/living/simple_mob/animal/passive/fox/renault/load_default_bellies()
	. = ..()
	var/obj/belly/B = vore_selected_of(src)
	B.name = "Stomach"
	B.desc = "Slick foxguts. They seem somehow more regal than perhaps other foxes!"

	B.own_emote_lists()
	B.set_emote_lists_at(DM_HOLD, list(
		"Renault's stomach walls squeeze around you more tightly for a moment, before relaxing, as if testing you a bit.",
		"There's a sudden squeezing as Renault presses a forepaw against his gut over you, squeezing you against the slick walls.",
		"The 'head fox' has a stomach that seems to think you belong to it. It might be hard to argue, as it kneads at your form.",
		"If being in the captain's fox is a promotion, it might not feel like one. The belly just coats you with more thick foxslime.",
		"It doesn't seem like Renault wants to let you out. The stomach and owner possessively squeeze around you.",
		"Renault's stomach walls squeeze closer, as he belches quietly, before swallowing more air. Does he do that on purpose?"))

	B.own_emote_lists()
	B.set_emote_lists_at(DM_DIGEST, list(
		"Renault's stomach walls grind hungrily inwards, kneading acids against your form, and treating you like any other food.",
		"The captain's fox impatiently kneads and works acids against you, trying to claim your body for fuel.",
		"The walls knead in firmly, squeezing and tossing you around briefly in disorienting aggression.",
		"Renault belches, letting the remaining air grow more acrid. It burns your lungs with each breath.",
		"A thick glob of acids drip down from above, adding to the pool of caustic fluids in Renault's belly.",
		"There's a loud gurgle as the stomach declares the intent to make you a part of Renault."))

/mob/living/simple_mob/animal/passive/fox/syndicate
	name = "syndi-fox"
	desc = "It's a DASTARDLY fox! The horror! Call the shuttle!"
	tt_desc = "Vulpes malus"
	icon = 'icons/mob/pets.dmi'
	icon_state = "syndifox"
	icon_living = "syndifox"
	icon_dead = "syndifox_dead"
	icon_rest = "syndifox_rest"

	// this fox wears a hardsuit
	endurance = 100
	min_oxy = 0
	max_oxy = 0
	min_tox = 0
	max_tox = 0
	min_co2 = 0
	max_co2 = 0
	min_n2 = 0
	max_n2 = 0
	minbodytemp = 0

/mob/living/simple_mob/animal/passive/fox/beastmode
	movement_cooldown = 1

