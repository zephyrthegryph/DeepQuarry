/obj/machinery/appliance/mixer/cereal
	name = "cereal maker"
	desc = "Now with Dann O's available!"
	icon = 'icons/obj/cooking_machines.dmi'
	icon_state = "cereal_off"
	cook_type = "cerealized"
	on_icon = "cereal_on"
	off_icon = "cereal_off"
	appliancetype = CEREALMAKER
	var/datum/looping_sound/cerealmaker/cerealmaker_loop

	output_options = list(
		"Cereal" = /obj/item/reagent_containers/food/snacks/variable/cereal
	)

CAPABILITIES(/obj/machinery/appliance/mixer/cereal)
	owns_one(nameof(cerealmaker_loop), /datum/looping_sound/cerealmaker, starts = /datum/looping_sound/cerealmaker)
	op("part_replace", item(/obj/item), label("Use"), then(PROC_REF(appliance_interaction_part_replace)))
	configure(machine_rules(circuit_type = VARIANT(/obj/item/circuitboard/cerealmaker)))



/// The cereal maker hums while it is on, beside the mixer's own sound.
/obj/machinery/appliance/mixer/cereal/loop_sync(datum/act/A)
	..()
	if(!has_condition())
		cerealmaker_loop?.start(src)
	else
		cerealmaker_loop?.stop(src)

/obj/machinery/appliance/mixer/cereal/combination_cook(datum/cooking_item/CI)

	var/list/images /*: list(text = /image) */ = list()
	var/num = 0
	for(var/obj/item/I in CI.container())
		if (istype(I, /obj/item/reagent_containers/food/snacks/variable/cereal))
			//Images of cereal boxes on cereal boxes is dumb
			continue

		var/image/food_image = look_composed_image(image(I.icon, I.icon_state), I.overlays)
		food_image.color = I.color
		food_image.transform *= 0.7 - (num * 0.05)
		food_image.pixel_x = rand(-2,2)
		food_image.pixel_y = rand(-3,5)

		if (!images[I.icon_state])
			images[I.icon_state] = food_image
			num++

		if (num > 3)
			continue

	var/obj/item/reagent_containers/food/snacks/result = ..()

	result.set_color(result.filling_color)
	if(istype(result, /obj/item/reagent_containers/food/snacks/variable/cereal))
		var/obj/item/reagent_containers/food/snacks/variable/cereal/box = result
		var/list/shown /*: list(/image) */ = list()
		for(var/i in images)
			shown += images[i]
		box.set_box_images(shown)

