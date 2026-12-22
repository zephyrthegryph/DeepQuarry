// Carriers are not too dangerous on their own, but they create more spiders when dying.

/datum/category_item/catalogue/fauna/giant_spider/carrier_spider
	name = "Giant Spider - Carrier"
	desc = "This specific spider has been catalogued as 'Carrier', \
	and it belongs to the 'Nurse' caste. \
	<br><br>\
	The spider has a beige and red appearance, with bright green eyes. \
	Inside the spider are a large number of younger spiders and spiderlings, hence \
	the Carrier classification. \
	If the host dies, they will be able to exit the body and survive independently, \
	unless the host dies catastrophically."
	value = CATALOGUER_REWARD_MEDIUM

/mob/living/simple_mob/animal/giant_spider/carrier
	desc = "Furry, beige, and red, it makes you shudder to look at it. This one has luminous green eyes."

	icon_state = "carrier"
	icon_living = "carrier"
	icon_dead = "carrier_dead"

	endurance = 100

	melee_damage_lower = 8
	melee_damage_upper = 25

	poison_per_bite = 3
	poison_type = REAGENT_ID_CHLORALHYDRATE

	movement_cooldown = 2

	player_msg = "Upon dying, you will release a swarm of spiderlings or young hunter spiders.<br>\
	If a spider emerges, you will be placed in control of it."

	var/spiderling_count = 0 as num
	var/spiderling_type = /obj/effect/spider/spiderling //: path
	var/swarmling_type = /mob/living/simple_mob/animal/giant_spider/hunter //: path
	var/swarmling_prob = 10 as num // Odds that a spiderling will be a swarmling instead.

// It carries five to ten spiderlings, and is a size bigger.
CAPABILITIES(/mob/living/simple_mob/animal/giant_spider/carrier)
	configure(atom_rules(catalogue_data = list(/datum/category_item/catalogue/fauna/giant_spider/carrier_spider)))
	rolls(nameof(spiderling_count), range_of(5, 10))

/mob/living/simple_mob/animal/giant_spider/carrier
	icon_scale_x = 1.2
	icon_scale_y = 1.2

/mob/living/simple_mob/animal/giant_spider/carrier/on_death(gibbed as num)
	act_message(src, null, null, MSG_OTHERS(span_warning("%U%'s abdomen splits as it rolls over, spiderlings crawling from the wound.")))
	after(src, 0.1 SECONDS, PROC_REF(burst_into_spiderlings))
	return ..()

// Note that this isn't required for the 'scan all spiders' entry since its essentially a meme.
/datum/category_item/catalogue/fauna/giant_spider/recursive_carrier_spider
	name = "Giant Spider - Recursive Carrier"
	desc = "<font face='comic sans ms'>It's Carriers all the way down.</font>"
	value = CATALOGUER_REWARD_MEDIUM

/mob/living/simple_mob/animal/giant_spider/carrier/recursive
	desc = "Furry, beige, and red, it makes you shudder to look at it. This one has luminous green eyes. \
	You have a distinctly <font face='comic sans ms'>bad</font> feeling about this."

	swarmling_type = /mob/living/simple_mob/animal/giant_spider/carrier/recursive

CAPABILITIES(/mob/living/simple_mob/animal/giant_spider/carrier/recursive)
	configure(atom_rules(catalogue_data = list(/datum/category_item/catalogue/fauna/giant_spider/recursive_carrier_spider)))

/mob/living/simple_mob/animal/giant_spider/carrier/event

/mob/living/simple_mob/animal/giant_spider/carrier/proc/burst_into_spiderlings() as null
	var/list/new_spiders /*: list(/mob/living/simple_mob/animal/giant_spider) */ = list()
	for(var/i = 1 to spiderling_count)
		if(prob(swarmling_prob) && src)
			var/mob/living/simple_mob/animal/giant_spider/swarmling = new swarmling_type(src.loc)
			var/swarm_health = FLOOR(swarmling.endurance * 0.4, 1)
			var/swarm_dam_lower = FLOOR(melee_damage_lower * 0.4, 1)
			var/swarm_dam_upper = FLOOR(melee_damage_upper * 0.4, 1)
			swarmling.name = "spiderling"
			swarmling.set_endurance(swarm_health)
			swarmling.set_melee_damage_lower(swarm_dam_lower)
			swarmling.set_melee_damage_upper(swarm_dam_upper)
			swarmling.set_faction(mob_rules_of(src).faction)
			swarmling.ai_brain?.serve(src) // sworn: it joins its carrier's pack and never splits off
			swarmling.adjust_scale(0.75)
			new_spiders += swarmling
		else if(src)
			var/obj/effect/spider/spiderling/child = new spiderling_type(src.loc)
			child.skitter()
		else // We might've gibbed or got deleted.
			break
	// Transfer our player to their new body, if RNG provided one.
	if(new_spiders.len && client)
		var/mob/living/simple_mob/animal/giant_spider/new_body = pick(new_spiders)
		move_player(src, new_body, "carrier spider burst into spiderlings")
