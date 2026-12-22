/obj/effect/mineral
	name = "mineral vein"
	icon = 'icons/obj/mining.dmi'
	desc = "Shiny."
	mouse_opacity = 0
	density = FALSE
	anchored = TRUE
	var/ore_key as text|null
	var/image/scanner_image
	var/ore_reagent as text|null	// Reagent from pumping water near this ore.

CAPABILITIES(/obj/effect/mineral)
	setup(PROC_REF(take_ore), mapload = TRUE)

/// Takes its name and sprite from the ore of the rock it sits in; one not in a rock with ore is discarded.
/obj/effect/mineral/proc/take_ore(mapload as num) as num
	if(!istype(loc, /turf/simulated/mineral))
		return INITIALIZE_HINT_QDEL
	var/turf/simulated/mineral/min_turf = loc
	var/datum/ore/M = min_turf.mineral()
	if(!M)
		return INITIALIZE_HINT_QDEL
	name = "[M.display_name] deposit"
	set_ore_key(M.name)
	if(M.reagent)
		ore_reagent = M.reagent
	set_layer(min_turf.layer+0.1)

/obj/effect/mineral/proc/get_scan_overlay() as /image
	if(!scanner_image)
		var/datum/ore/O = GLOB.ore_data[ore_key]
		if(O)
			scanner_image = image(icon, loc = get_turf(src), icon_state = (O.scan_icon ? O.scan_icon : icon_state))
		else
			to_chat(world, "No ore data for [src]!")
	return scanner_image

/// The deposit shows its ore.
/obj/effect/mineral/draw(datum/look/look)
	..()
	if(ore_key)
		look.state("rock_[ore_key]")
