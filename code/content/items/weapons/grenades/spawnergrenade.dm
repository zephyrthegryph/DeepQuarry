/obj/item/grenade/spawnergrenade
	desc = "It is set to detonate in 5 seconds. It will unleash an unspecified anomaly into the vicinity."
	name = "delivery grenade"
	icon = 'icons/obj/grenade.dmi'
	icon_state = "delivery"
	item_state = "flashbang"
	var/banglet = 0 as num
	var/spawner_type = null /* must be an object path */ //: path|null
	var/deliveryamt = 1 as num // amount of type to deliver
	var/flash = TRUE as num //Will the grenade flash on detonation?

// Detonate now just handles the two loops that query for people in lockers and people who can see it.
/obj/item/grenade/spawnergrenade/detonate()

	if(spawner_type && deliveryamt)
		// Make a quick flash
		var/turf/T = get_turf(src)
		play_sfx(src, SFX_EFFECTS_PHASEIN)
		if(flash)
			for(var/mob/living/carbon/human/M in exterior_viewers(T, null))
				if(M.eyecheck() <= 0)
					M.flash_eyes()

		// Spawn some hostile syndicate critters
		for(var/i=1, i<=deliveryamt, i++)
			var/atom/movable/x = new spawner_type(T)
			if(prob(50))
				for(var/j = 1, j <= rand(1, 3), j++)
					step(x, pick(NORTH,SOUTH,EAST,WEST))
	consume(src)
	return

/obj/item/grenade/spawnergrenade/manhacks
	name = "manhack delivery grenade"
	spawner_type = /mob/living/simple_mob/mechanical/viscerator
	deliveryamt = 5

/obj/item/grenade/spawnergrenade/manhacks/mercenary
	spawner_type = /mob/living/simple_mob/mechanical/viscerator/mercenary

/obj/item/grenade/spawnergrenade/manhacks/station
	desc = "It is set to detonate in 5 seconds. It will deploy three weaponized survey drones."
	deliveryamt = 3
	spawner_type = /mob/living/simple_mob/mechanical/viscerator/station

/obj/item/grenade/spawnergrenade/ward
	name = "sentry delivery grenade"
	desc = "It is set to detonate in 5 seconds. It will deploy a single thermal-optic sentry drone."
	spawner_type = /mob/living/simple_mob/mechanical/ward/monitor/crew
	deliveryamt = 1

/obj/item/grenade/spawnergrenade/spesscarp
	name = "carp delivery grenade"
	spawner_type = /mob/living/simple_mob/animal/space/carp
	deliveryamt = 5

/obj/item/grenade/spawnergrenade/spider
	name = "spider delivery grenade"
	spawner_type = /mob/living/simple_mob/animal/giant_spider/hunter
	deliveryamt = 3

//Sometimes you just need a sudden influx of spiders.
/obj/item/grenade/spawnergrenade/manhacks/station/locked
	desc = "It is set to detonate in 5 seconds. It will deploy three weaponized survey drones. This one has a safety interlock that prevents release if used while in proximity to the facility."
	req_access = list(ACCESS_ARMORY) //for toggling safety
	var/locked = 1 as num

/obj/item/grenade/spawnergrenade/manhacks/station/locked/detonate()
	if(locked)
		var/turf/T = get_turf(src)
		if(T.z in using_map.station_levels)
			set_icon_state(initial(icon_state))
			active = 0
			return 0
	return ..()

CAPABILITIES(/obj/item/grenade/spawnergrenade/manhacks/station/locked)
	op("item", item(/obj/item), label("Use"), then(PROC_REF(interaction_item)))
	emag(then(PROC_REF(on_emag)), repeatable = TRUE, powered = FALSE)

/// Old attackby.
/obj/item/grenade/spawnergrenade/manhacks/station/locked/proc/interaction_item(datum/act/op/A) as num
	var/mob/user = A.actor
	var/obj/item/I = A.held
	var/obj/item/card/id/id = I.GetID()
	if(istype(id))
		if(check_access(id))
			locked = !locked
			to_chat(user, span_warning("You [locked ? "enable" : "disable"] the safety lock on \the [src]."))
		else
			to_chat(user, span_warning("Access denied."))
		act_message(user, src, others = span_notice("%U% swipes \the [I] against %T%."))
	else
		return OP_DECLINE
	return OP_PASS

/obj/item/grenade/spawnergrenade/manhacks/station/locked/proc/on_emag(datum/act/op/A) as num
	var/mob/user = A.actor
	locked = !locked
	to_chat(user, span_warning("You [locked ? "enable" : "disable"] the safety lock on \the [src]!"))
	return OP_OK

// Generic creature spawner grenades for loadout.
/obj/item/grenade/spawnergrenade/loadout
	name = "Creature Container (Cat)"
	desc = "It is set to detonate in 5 seconds. It will release a cat won from the grenade!"
	icon = 'icons/obj/casino.dmi'
	icon_state = "generic_delivery"
	flash = FALSE
