GLOBAL_DATUM_INIT(ammo_repository, /datum/repository/ammomaterial, new)

LIFECYCLE_KEEP_UNLESS_FORCED(/datum/repository/ammomaterial)
/datum/repository/ammomaterial
	var/list/ammotypes //: list(/obj/item/ammo_casing = list(json)|null)

/datum/repository/ammomaterial/New()
	ammotypes = list()
	..()

/// `ammo_type`: an /obj/item/ammo_casing type path (the table is keyed by type).
/datum/repository/ammomaterial/proc/get_materials_from_object(ammo_type /*: /obj/item/ammo_casing */) as /list /*returns: list(json)*/

	if(!(ammo_type in ammotypes))
		LAZYADD(ammotypes, ammo_type)
		var/obj/item/ammo_casing/temp = new ammo_type
		ammotypes[ammo_type] = temp.material_totals()
		spent(temp)

	return ammotypes[ammo_type]
