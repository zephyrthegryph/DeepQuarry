/datum/asset/spritesheet_batched/sheetmaterials
	name = "sheetmaterials_batched"

/datum/asset/spritesheet_batched/sheetmaterials/create_spritesheets()
	for(var/obj/item/stack/material/M /*: path /obj/item/stack/material */ as anything in subtypesof(/obj/item/stack/material))
		if(M::exotic_no_autolathe_reprint)
			continue
		if(M::default_type in entries)
			continue

		if(!M::icon_state)
			continue

		var/append = "_3"
		if(M::no_variants)
			append = ""
		// rods inexplicably have a different format than everything else
		if(M::icon_state == "rods")
			append = "-3"

		var/datum/universal_icon/UI = uni_icon(M::icon, "[M::icon_state][append]")
		if(M.apply_colour)
			var/datum/material/material = GET_MATERIAL_REF(M::default_type)
			// Abstract/runtime stack carriers have no static material colour. They
			// cannot contribute a useful compile-time sheet icon and must not feed
			// null into iconforge during asset initialization.
			if(!material?.icon_colour)
				continue
			UI.blend_color(material.icon_colour, ICON_MULTIPLY)

		insert_icon(sanitize_css_class_name(M::default_type), UI)
