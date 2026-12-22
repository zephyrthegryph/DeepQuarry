/obj/item/uv_light
	name = "\improper UV light"
	desc = "A small handheld black light."
	icon = 'icons/obj/device.dmi'
	icon_state = "uv_off"
	w_class = ITEMSIZE_SMALL
	item_state = "electronic"
	MATERIAL_BULK(MAT_STEEL, 150)

	/// Scanned atom handle text -> the invisibility it had before the scan.
	var/list/scanned //: list(text = num)
	/// Scanned atom handle text -> the alpha it had before the scan.
	var/list/stored_alpha //: list(text = num)
	var/list/reset_objects //: list(/obj/item)

	var/range = 3 as num
	var/step_alpha = 50 as num

/obj/item/uv_light/var/on = FALSE as num

CAPABILITIES(/obj/item/uv_light)
	configure(item_rules(actions_types = list(/datum/action/item_action/toggle_uv_light)))
	configure(item_worn(slots = SLOT_BELT))
	configure(item_sounds(pickup = SFX_ITEMS_PICKUP_DEVICE, drop = SFX_ITEMS_DROP_DEVICE))
	op("self", in_hand(), then(PROC_REF(interaction_self)))
	every(2 SECONDS, then(PROC_REF(uv_light_step)), when = nameof(on))
	ref_many(nameof(reset_objects))

/// Old attack_self.
/obj/item/uv_light/proc/interaction_self(datum/act/op/A) as num
	set_on(!on)
	if(on)
		set_glow(src, GLOW(range, 2, "#007fff"))
		set_icon_state("uv_on")
	else
		set_glow(src, GLOW(0, null, null))
		clear_last_scan()
		set_icon_state("uv_off")
	return TRUE

/obj/item/uv_light/proc/clear_last_scan() as null
	if(length(scanned))
		for(var/object_handle in scanned)
			var/atom/O = handle_get(object_handle) // a deleted atom stops resolving
			if(!O)
				continue
			O.set_invisibility(LAZYACCESS(scanned, object_handle))
			if(get_fluorescent(O) == 2) assign_fluorescent(O, 1)
		clear_scanned()
	if(length(stored_alpha))
		for(var/object_handle in stored_alpha)
			var/atom/O = handle_get(object_handle)
			if(!O)
				continue
			O.set_alpha(LAZYACCESS(stored_alpha, object_handle))
			if(get_fluorescent(O) == 2) assign_fluorescent(O, 1)
		LAZYCLEARLIST(stored_alpha)
	if(length(reset_objects))
		for(var/obj/item/I in reset_objects)
			if(get_fluorescent(I) == 2) assign_fluorescent(I, 1)
		rel_clear(src, nameof(reset_objects))

/obj/item/uv_light/proc/uv_light_step(datum/act/timer/tick) as null
	clear_last_scan()
	if(on)
		step_alpha = round(255/range)
		var/turf/origin = get_turf(src)
		if(!origin)
			return
		for(var/turf/T in exterior_range(range, origin))
			var/use_alpha = 255 - (step_alpha * exterior_dist(origin, T))
			for(var/atom/A in contents_of(T))
				if(get_fluorescent(A) == 1)
					assign_fluorescent(A, 2) //To prevent light crosstalk.
					if(A.invisibility)
						set_scanned_at("[handle_text(handle_of(A))]", A.invisibility)
						A.set_invisibility(INVISIBILITY_NONE)
						LAZYSET(stored_alpha, "[handle_text(handle_of(A))]", A.alpha)
						A.set_alpha(use_alpha)
					if(istype(A, /obj/item))
						var/obj/item/O = A
						if(get_was_bloodied(O))
							rel_add(src, nameof(reset_objects), O) // its look draws the glow while the light scans it (fluorescent 2): /obj/item/draw()
