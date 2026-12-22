/obj/belly/proc/put_in_egg(atom/movable/M, message=0 as num) as null
	var/mob/living/carbon/human/O = owner

	// The egg is the owner's species' own (the plain egg when the species has none).
	var/species_egg = O.species?.name
	if(!(species_egg in GLOB.tf_vore_egg_types))
		species_egg = "Egg"
	var/egg_path = GLOB.tf_vore_egg_types[species_egg]
	var/egg_name = "[species_egg] egg"

	var/obj/structure/closet/secure_closet/egg/egg = new egg_path(src)
	M.forceMove(egg)
	egg.name = egg_name
	if(message)
		to_chat(M, span_vnotice("You lose sensation of your body, feeling only the warmth around you as you're encased in an egg."))
		to_chat(O, span_vnotice("Your body shifts as you encase [M] in an egg."))
