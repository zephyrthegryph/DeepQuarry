// The following procs are used to grab players for mobs produced by a seed (mostly for dionaea).
/datum/seed/proc/handle_living_product(mob/living/host) as null

	if(!host || !istype(host) || ai_mob_product) return

	if(apply_color_to_mob)
		host.set_color(trait_values[TRAIT_PRODUCT_COLOUR])

	var/datum/ghosttrap/plant/P = get_ghost_trap("living plant")
	P.request_player(host, "Someone is harvesting [display_name]. ")

	after(src, 7.5 SECONDS, PROC_REF(living_product_unclaimed), with = list(host))

/datum/seed/proc/living_product_unclaimed(mob/living/host) as null
	if(QDELETED(host))
		return
	if(!host.ckey && !host.client)
		host.death()  // This seems redundant, but a lot of mobs don't
		host.set_stat(DEAD) // handle death() properly. Better safe than etc.
		act_message(host, null, others = span_danger("%U% is malformed and unable to survive. It expires pitifully, leaving behind some seeds."), chat_type = MESSAGE_TYPE_WARNING)

		var/total_yield = rand(1,3)
		for(var/j = 0;j<=total_yield;j++)
			var/obj/item/seeds/S = new(get_turf(host))
			S.set_seed_type(name)
			S.update_seed()
