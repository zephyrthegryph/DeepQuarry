/mob/living/simple_mob/animal/giant_spider/broodmother
	name = "giant spider broodmother"
	desc = "Absolutely gigantic, this creature is horror itself. This one seems to have weaponized childbirth!"
	tt_desc = "X Atrax robustus gigantus maximus"
	icon = 'icons/mob/64x64.dmi'
	vis_height = 64
	icon_state = "spider_queen"
	icon_living = "spider_queen"
	icon_dead = "spider_queen_dead"

	endurance = 800

	melee_damage_lower = 25
	melee_damage_upper = 40
	attack_armor_pen = 15

	pixel_x = -16
	pixel_y = 0
	default_pixel_x = -16


	projectiletype = /obj/item/projectile/energy/spidertoxin
	projectilesound = SFX_WEAPONS_PIERCE

	var/static/list/possible_brood_types = list( //: list(path)
		/mob/living/simple_mob/animal/giant_spider/frost/broodling,
		/mob/living/simple_mob/animal/giant_spider/electric/broodling,
		/mob/living/simple_mob/animal/giant_spider/hunter/broodling,
		/mob/living/simple_mob/animal/giant_spider/lurker/broodling,
		/mob/living/simple_mob/animal/giant_spider/nurse/broodling,
		/mob/living/simple_mob/animal/giant_spider/pepper/broodling,
		/mob/living/simple_mob/animal/giant_spider/thermic/broodling,
		/mob/living/simple_mob/animal/giant_spider/tunneler/broodling,
		/mob/living/simple_mob/animal/giant_spider/webslinger/broodling,
		/mob/living/simple_mob/animal/giant_spider/broodling)

	var/static/list/possible_death_brood_types = list( //: list(path)
		/mob/living/simple_mob/animal/giant_spider/frost,
		/mob/living/simple_mob/animal/giant_spider/electric,
		/mob/living/simple_mob/animal/giant_spider/hunter,
		/mob/living/simple_mob/animal/giant_spider/lurker,
		/mob/living/simple_mob/animal/giant_spider/pepper,
		/mob/living/simple_mob/animal/giant_spider/thermic,
		/mob/living/simple_mob/animal/giant_spider/tunneler,
		/mob/living/simple_mob/animal/giant_spider/webslinger,
		/mob/living/simple_mob/animal/giant_spider/phorogenic,
		/mob/living/simple_mob/animal/giant_spider/carrier,
		/mob/living/simple_mob/animal/giant_spider)
	var/max_brood = 8 as num
	var/death_brood = 8 as num
	var/brood_per_spawn = 4 as num
	var/brood_per_launch = 2 as num
	special_attack_min_range = 0
	special_attack_max_range = 10
	special_attack_cooldown = 6 SECONDS
	poison_per_bite = 2
	poison_type = REAGENT_ID_CYANIDE

	loot_list = list(/obj/item/royal_spider_egg = 100)

/obj/item/projectile/energy/spidertoxin
	name = "concentrated spidertoxin"
	icon_state = "neurotoxin"
	damage = 35
	agony = 15

	combustion = FALSE

CAPABILITIES(/obj/item/projectile/energy/spidertoxin)
	configure(item_combat(injury_kind = INJURY_CORROSIVE))
	configure(item_combat(armor_penetration = 40))

/mob/living/simple_mob/animal/giant_spider/broodmother

/mob/living/simple_mob/animal/giant_spider/broodmother/on_death(gibbed as num)
	var/count = 0
	while(count < death_brood)
		var/broodling_type = pick(possible_death_brood_types)
		var/mob/living/simple_mob/animal/giant_spider/broodling = new broodling_type(src.loc)
		broodling.set_faction(mob_rules_of(src).faction)
		step_away(broodling, src)
		count++

	return ..()

/mob/living/simple_mob/animal/giant_spider/broodmother/proc/spawn_brood(atom/A) as null

	var/count = 0
	while(count < brood_per_spawn)
		var/broodling_type = pick(possible_brood_types)
		var/mob/living/simple_mob/animal/giant_spider/broodling = new broodling_type(src.loc)
		broodling.set_faction(mob_rules_of(src).faction)
		broodling.ai_brain?.serve(src) // sworn: it joins the mother's pack and never splits off
		step_away(broodling, src)
		count++

	act_message(src, null, null, MSG_OTHERS(span_danger("%U% releases brood from its birthing sack!")))

/mob/living/simple_mob/animal/giant_spider/broodmother/proc/launch_brood(atom/A) as null

	var/count = 0
	while(count < brood_per_launch)
		var/broodling_type = pick(possible_brood_types)
		var/mob/living/simple_mob/animal/giant_spider/broodling = new broodling_type(src.loc)
		broodling.set_faction(mob_rules_of(src).faction)
		broodling.ai_brain?.serve(src)
		step_away(broodling, src)
		broodling.throw_at(A, 10)
		count++

	act_message(src, null, null, MSG_OTHERS(span_danger("%U% launches brood from the distance!")))

/mob/living/simple_mob/animal/giant_spider/broodmother/proc/can_spawn_brood() as num
	var/brood_amount = 0
	for(var/mob/living/simple_mob/mob in exterior_seen(7, src))
		if(mob.type in possible_brood_types)
			brood_amount++
	if(brood_amount >= max_brood)
		return FALSE
	return TRUE

/mob/living/simple_mob/animal/giant_spider/broodmother/should_special_attack(atom/A)
	if(!can_spawn_brood())
		return FALSE
	return TRUE

/mob/living/simple_mob/animal/giant_spider/broodmother/do_special_attack(atom/A, stance as num|text)
	. = TRUE
	switch(stance)
		if(I_DISARM)
			spawn_brood(A)
		if(I_HURT)
			launch_brood(A)


/obj/item/royal_spider_egg
	name = "royal spider egg"
	desc = "This one is yet to be imprinted!"
	icon = 'icons/obj/egg.dmi'
	icon_state = "egg_slimeglob"


CAPABILITIES(/obj/item/royal_spider_egg)
	op("self", in_hand(),
		asks(/datum/prompt/yes_no, fields = list("title" = "Royal Spider Egg", "question" = "Are you sure you want to release the royal spiderling right now? It appears ready to imprint the moment its born.", "ask_flags" = ASK_CARRIED | ASK_CAPABLE, "timeout" = 0), step = "release", ends_on_no = TRUE),
		then(PROC_REF(interaction_self)))

/// Old attack_self: the egg is released once that is confirmed.
/obj/item/royal_spider_egg/proc/interaction_self(datum/act/op/A) as num
	if(!A.step_value("release"))
		return TRUE
	var/mob/user = A.actor
	var/atom/container_atom = user.loc
	if(istype(container_atom, /turf))
		var/turf/drop_loc = container_atom
		var/obj/effect/spider/spiderling/princess/royalty = new(drop_loc)
		royalty.faction = mob_rules_of(user).faction

		consume(src, user)

	else
		to_chat(user, "You need more space to release the egg!")
