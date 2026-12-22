/**
 * divides a list of materials uniformly among all contents of the target_object recursively
 * Used to set materials of printed items with their design cost by taking into consideration their already existing materials
 * e.g. if 12 iron is to be divided uniformly among 2 objects A, B who's current iron contents are 3 & 7
 * Then first we normalize those values i.e. find their weights to decide who gets an higher share of iron
 * total_sum = 3 + 7 = 10, A = 3/10 = 0.3, B = 7/10 = 0.7
 * Then we finally multiply those weights with the user value of 12 we get
 * A = 0.3 * 12 = 3.6, B = 0.7 * 12 = 8.4 i.e. 3.6 + 8.4 = 12!!
 * Off course we round the values so we don't have to deal with floating point materials so the actual value
 * ends being less but that's not an issue
 * Arguments
 *
 * * [custom_materials][list] - the list of materials to set for the object
 * * multiplier - multiplier passed to set_custom_materials
 * * [target_object][atom] - the target object who's custom materials we are trying to modify

 */
/proc/split_materials_uniformly(list/custom_materials /*: list(/datum/material = num) */, multiplier as num, obj/item/target_object) as null
	if(GLOB.fab_trace)
		log_world("FAB: [target_object] is recorded as made of [fab_matter_text(custom_materials, multiplier)] (what its design cost)")
	if(!length(target_object.contents)) //most common case where the object is just 1 thing
		target_object.set_custom_materials(custom_materials, multiplier)
		return

	//Step 1: Get recursive contents of all objects, only filter obj cause that what's material container accepts
	var/list/reccursive_contents /*: list(/atom) */ = target_object.get_all_contents_type(/obj/item)

	//Step 2: find the sum of each material type per object and record their amounts into an 2D list
	var/list/material_map_sum = list()
	var/list/material_map_amounts = list()
	// a stack's matter is per unit and breaking it down returns it times its amount, so it takes its share as a whole and records it per unit
	var/list/unit_counts /*: list(null|num) */ = list()
	for(var/obj/item/object as anything in reccursive_contents)
		var/units = breakdown_units(object)
		unit_counts += units
		var/list/item_materials = object.material_totals()
		for(var/mat as anything in custom_materials)
			var/mat_amount = 1 //no materials mean we assign this default amount
			if(length(item_materials))
				mat_amount = item_materials[mat] || 1 //if this object doesn't have our material type then assign a default value of 1
			mat_amount *= units

			//record the sum of mats for normalizing
			material_map_sum[mat] += mat_amount
			//record the material amount for each item into an 2D list
			var/list/mat_list_per_item = material_map_amounts[mat]
			if(isnull(mat_list_per_item))
				material_map_amounts[mat] = list(mat_amount)
			else
				mat_list_per_item += mat_amount

	//Step 3: normalize & scale material_map_amounts with material_map_sum
	for(var/mat as anything in material_map_amounts)
		var/mat_sum = material_map_sum[mat]
		var/list/mat_per_item = material_map_amounts[mat]
		for(var/i in 1 to mat_per_item.len)
			mat_per_item[i] = (mat_per_item[i] / mat_sum) * custom_materials[mat]

	//Step 4 flatten the 2D list and assign the final values to each atom
	var/index = 1
	for(var/obj/item/object as anything in reccursive_contents)
		var/list/final_material_list = list()
		for(var/mat as anything in material_map_amounts)
			var/list/mat_per_item = material_map_amounts[mat]
			final_material_list[mat] = mat_per_item[index] / unit_counts[index]
		object.set_custom_materials(final_material_list, multiplier)
		index += 1
