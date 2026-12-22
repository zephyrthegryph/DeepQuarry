GLOBAL_LIST_EMPTY(limb_icon_cache) /* ALLOW(cache): mutable /icon values, conditional overwrite on empty key */ //: list(text = /icon)

/// What the limb shows as an item (a dropped limb, a head on the floor): the icons of the layers it is built from, drawn over its own icon. Tracked: the draw
/// reads it, so a limb that rebuilds its icon shows the new layers with no redraw call.
/obj/item/organ/external/var/list/shown_layers //: list(/icon|/image|null)

/obj/item/organ/external/draw(datum/look/look)
	..()
	for(var/layer in shown_layers)
		look.overlay(layer)

/obj/item/organ/external/proc/compile_icon() as null
	var/list/layers /*: list(/icon) */
	// This is a kludge, only one icon has more than one generation of children though.
	for(var/obj/item/organ/external/organ as anything in slot_contents(SLOT_ID_PART_CHILD))
		if(organ.children && organ.children.len)
			for(var/obj/item/organ/external/child in organ.children)
				LAZYADD(layers, child.mob_icon)
		LAZYADD(layers, organ.mob_icon)
	set_shown_layers(layers)

/obj/item/organ/external/proc/sync_colour_to_human(mob/living/carbon/human/human) as null
	set_s_col(null)
	set_h_col(null)
	if(is_robotic())
		var/datum/robolimb/franchise = GLOB.all_robolimbs[model]
		if(!(franchise && franchise.skin_color))
			if(synth_rgb)
				set_s_col(hex2rgb(synth_rgb))
			return
	if(human.species && data.get_species_name() != human.species.name)
		return
	if(human.species.appearance_flags & HAS_SKIN_COLOR)
		set_s_col(hex2rgb(human.looks.skin_color))
	set_h_col(hex2rgb(human.looks.hair_color))

/obj/item/organ/external/proc/sync_colour_to_dna() as null
	set_s_col(null)
	set_h_col(null)
	if(is_robotic())
		var/datum/robolimb/franchise = GLOB.all_robolimbs[model]
		if(!(franchise && franchise.skin_color))
			if(synth_rgb)
				set_s_col(hex2rgb(synth_rgb))
			return
	if(data.get_species_appearance_flags() & HAS_SKIN_COLOR)
		set_s_col(data.skin_color.Copy())
	set_h_col(data.hair_color.Copy())

/obj/item/organ/external/head/sync_colour_to_human(mob/living/carbon/human/human)
	..()

	if(owner)
		var/obj/item/organ/internal/eyes/eyes = owner.organ_in(O_EYES)
		if(eyes) eyes.update_colour()

/obj/item/organ/external/head/proc/get_hair_icon() as /image
	var/image/res = image('icons/mob/human_face.dmi',"bald_s")
	var/list/face_parts /*: list(/icon) */
	//Facial hair
	if(owner.looks.facial_style)
		var/datum/sprite_accessory/facial_hair_style = GLOB.facial_hair_styles_list[owner.looks.facial_style]
		if(facial_hair_style && facial_hair_style.species_allowed && (data.get_species_bodytype(owner) in facial_hair_style.species_allowed))
			var/icon/facial_s = new/icon("icon" = facial_hair_style.icon, "icon_state" = "[facial_hair_style.icon_state]_s")
			if(facial_hair_style.do_colouration)
				facial_s.Blend(owner.looks.facial_color, facial_hair_style.color_blend_mode)
			LAZYADD(face_parts, facial_s)

	//Head hair
	if(owner.looks.hair_style)
		var/style = owner.looks.hair_style
		var/datum/sprite_accessory/hair/hair_style = GLOB.hair_styles_list[style]
		if(owner.get_equipped_item(SLOT_ID_HEAD) && (worn_of(owner.get_equipped_item(SLOT_ID_HEAD)).hides & BLOCKHEADHAIR))
			if(hair_style && !(hair_style.flags & HAIR_VERY_SHORT))
				hair_style = GLOB.hair_styles_list["Short Hair"]
		if(hair_style && (data.get_species_bodytype(owner) in hair_style.species_allowed))
			var/icon/hair_s = new/icon("icon" = hair_style.icon, "icon_state" = "[hair_style.icon_state]_s")
			var/icon/hair_s_add = new/icon("icon" = hair_style.icon_add, "icon_state" = "[hair_style.icon_state]_s")
			if(hair_style.do_colouration && islist(h_col) && h_col.len >= 3)
				hair_s.Blend(rgb(h_col[1], h_col[2], h_col[3]), ICON_MULTIPLY)
				hair_s.Blend(hair_s_add, ICON_ADD)
			LAZYADD(face_parts, hair_s)

	return look_composed_image(res, face_parts)

/// Builds the limb's picture on a body (mob_icon, icon_cache_key) and returns it. `item_layers` also writes the layers the limb shows as an item (shown_layers):
/// the body's own icon builder runs inside the human's draw, where nothing may write tracked state, so it passes FALSE; the limb gets them when it is made
/// and when it leaves the body (removed()), which is the only time they are seen.
/obj/item/organ/external/proc/get_icon(skeletal as num, can_apply_transparency = TRUE as num, item_layers = TRUE as num) as /icon
	var/digitigrade = 0
	var/list/layers /*: list(/icon) */ // what the limb shows when it is not on a body (shown_layers)
	// preferentially take digitigrade value from owner if available, THEN DNA.
	// this allows limbs to be set properly when being printed in the bioprinter without an owner
	// this also allows the preview mannequin to update properly because customisation topic calls don't call a DNA check
	var/check_digi = istype(src,/obj/item/organ/external/leg) || istype(src,/obj/item/organ/external/foot)
	if(owner)
		digitigrade = check_digi && owner.looks.digitigrade
	else if(data)
		digitigrade = check_digi && data.digitigrade

	var/should_apply_transparency = FALSE

	var/gender = "m"
	var/skip_forced_icon = skip_robo_icon || (digi_prosthetic && digitigrade)
	if(owner && owner.gender == FEMALE)
		gender = "f"

	icon_cache_key = "[icon_name]_[data.get_species_bodytype(owner)]"

	if(force_icon && !skip_forced_icon)
		var/forced_state = "[icon_name][gendered_icon ? "_[gender]" : ""]"
		mob_icon = new /icon(forced_icon_file(forced_state), forced_state)
	else
		if(!data)
			mob_icon = new /icon('icons/mob/human_races/r_human.dmi', "[icon_name][gendered_icon ? "_[gender]" : ""]")
		else

			if(!gendered_icon)
				gender = null
			else
				if(data.body_gender)
					gender = "f"
				else
					gender = "m"

			if(skeletal)
				mob_icon = new /icon('icons/mob/human_races/r_skeleton.dmi', "[icon_name][gender ? "_[gender]" : ""]")
			else if (is_robotic() && !skip_forced_icon)
				mob_icon = new /icon('icons/mob/human_races/robotic.dmi', "[icon_name][gender ? "_[gender]" : ""]")
				should_apply_transparency = TRUE
				apply_colouration(mob_icon)
			else
				if(is_hidden_by_markings())
					mob_icon = new /icon('icons/mob/human_races/r_blank.dmi', "[icon_name][gender ? "_[gender]" : ""]")
					should_apply_transparency = TRUE
				else
					//Use digi icon if digitigrade, otherwise use regular icon. Ternary operator is based.
					mob_icon = new /icon(digitigrade ? data.get_species_icodigi() : data.get_species_icobase(owner, (status & ORGAN_MUTATED)), "[icon_name][gender ? "_[gender]" : ""]")
					should_apply_transparency = TRUE
					apply_colouration(mob_icon)

	if (model && !skip_forced_icon)
		icon_cache_key += "_model_[model]"
		should_apply_transparency = TRUE
		apply_colouration(mob_icon)

	//Body markings, actually does not include head this time. Done separately above.
	if((!istype(src,/obj/item/organ/external/head) && !(force_icon && !skip_forced_icon)) || (model && owner))
		for(var/M in markings)
			if (!markings[M]["on"])
				continue
			var/datum/sprite_accessory/marking/mark_style = markings[M]["datum"]
			var/isdigitype = mark_style.digitigrade_acceptance
			if(check_digi)
				if (!(isdigitype & (digitigrade ? MARKING_DIGITIGRADE_ONLY : MARKING_NONDIGI_ONLY))) //checks flags based on which digitigrade type the limb is
					continue
			var/icon/mark_s = new/icon("icon" = digitigrade ? mark_style.digitigrade_icon : mark_style.icon, "icon_state" = "[mark_style.icon_state]-[organ_tag]")
			mark_s.Blend(markings[M]["color"], mark_style.color_blend_mode)
			LAZYADD(layers, mark_s) //So when it's not on your body, it has icons
			mob_icon.Blend(mark_s, ICON_OVERLAY) //So when it's on your body, it has icons
			icon_cache_key += "[M][markings[M]["color"]]"
	if(body_hair && islist(h_col) && h_col.len >= 3)
		var/cache_key = "[body_hair]-[icon_name]-[h_col[1]][h_col[2]][h_col[3]]"
		if(!GLOB.limb_icon_cache[cache_key])
			var/icon/I = icon(data.get_species_icobase(owner), "[icon_name]_[body_hair]")
			I.Blend(rgb(h_col[1],h_col[2],h_col[3]), ICON_MULTIPLY)
			GLOB.limb_icon_cache[cache_key] = I
		mob_icon.Blend(GLOB.limb_icon_cache[cache_key], ICON_OVERLAY)

	if(nail_polish && !(force_icon && !skip_forced_icon))
		var/icon/I = new(nail_polish.icon, nail_polish.icon_state)
		I.Blend(nail_polish.color, ICON_MULTIPLY)
		LAZYADD(layers, I)
		mob_icon.Blend(I, ICON_OVERLAY)
		icon_cache_key += "_[nail_polish.icon]_[nail_polish.icon_state]_[nail_polish.color]"

	if (transparent && !istype(src,/obj/item/organ/external/head) && can_apply_transparency && should_apply_transparency) // EDIT: transparent instead of nonsolid
		mob_icon += rgb(,,,180) //do it here so any markings become transparent as well

	if(item_layers)
		set_dir(SOUTH)
		set_icon(mob_icon)
		set_shown_layers(layers)
	return mob_icon

/// The sheet a prosthetic's `state` is drawn from: the model's own, or the generic robotic sheet when the model's sheet has no such state (a monitor head's
/// sheet holds heads only). A state missing from the sheet draws nothing at all, so the limb would be invisible.
/obj/item/organ/external/proc/forced_icon_file(state as text) /*returns: /file|/icon*/
	if(force_icon && icon_exists(force_icon, state))
		return force_icon
	return 'icons/mob/human_races/robotic.dmi'

/obj/item/organ/external/proc/apply_colouration(icon/applying) as /icon

	if(transparent)
		applying.MapColors("#4D4D4D","#969696","#1C1C1C", "#000000")
		applying.SetIntensity(1)

	else if(status & ORGAN_DEAD)
		icon_cache_key += "_dead"
		applying.ColorTone(rgb(10,50,0))
		applying.SetIntensity(0.7)

	if(s_col && s_col.len >= 3)
		// Plain robotic art is tinted, never added to: an added skin colour washes metal out to white.
		var/datum/robolimb/franchise = is_robotic() ? GLOB.all_robolimbs[model] : null
		if(data.get_species_color_mult() || (is_robotic() && !franchise?.skin_color))
			applying.Blend(rgb(s_col[1], s_col[2], s_col[3]), ICON_MULTIPLY)
			icon_cache_key += "_color_[s_col[1]]_[s_col[2]]_[s_col[3]]_[ICON_MULTIPLY]"
		else
			applying.Blend(rgb(s_col[1], s_col[2], s_col[3]), ICON_ADD)
			icon_cache_key += "_color_[s_col[1]]_[s_col[2]]_[s_col[3]]_[ICON_ADD]"

	return applying

/obj/item/organ/external/var/icon_cache_key as text|null

// Returns an image for use by the human health dolly HUD element.
// If the user has traumatic shock, it will be passed in as a minimum
// damage amount to represent the pain of the injuries involved.

// Global scope, used in code below.
GLOBAL_LIST_INIT(flesh_hud_colours, list("#02BA08","#9ECF19","#DEDE10","#FFAA00","#FF0000","#AA0000","#660000")) //: list(text)
GLOBAL_LIST_INIT(robot_hud_colours, list("#CFCFCF","#AFAFAF","#8F8F8F","#6F6F6F","#4F4F4F","#2F2F2F","#000000")) //: list(text)

/obj/item/organ/external/proc/get_damage_hud_image(min_dam_state as num, symptom_band = 0 as num) as /image

	// The greyscale base is built once per limb and kept as the composed image below (an appearance, not a raw icon in a global cache).
	// item_layers = FALSE: a HUD draw writes no tracked state.
	if(!hud_damage_image)
		var/image/temp = image(icon(get_icon(item_layers = FALSE), null, SOUTH))
		if((!is_robotic()))
			// Calculate the required colour matrix.
			var/int = data.get_species_health_hud_intensity()
			var/r = 0.30 * int
			var/g = 0.59 * int
			var/b = 0.11 * int
			temp.color = list(r, r, r, g, g, g, b, b, b)
		else if(model)
			var/datum/robolimb/R = GLOB.all_robolimbs[model]
			if(istype(R))
				var/r = 0.30 * R.health_hud_intensity
				var/g = 0.59 * R.health_hud_intensity
				var/b = 0.11 * R.health_hud_intensity
				temp.color = list(r, r, r, g, g, g, b, b, b)
		hud_damage_image = look_composed_image(image(null), list(temp))

	// Calculate the required color index.
	var/dam_state = min(1,((get_trauma() + get_burn())/max_damage))
	// Apply traumatic shock min damage state.
	if(!isnull(min_dam_state) && dam_state < min_dam_state)
		dam_state = min_dam_state
	// Apply colour and return product.
	var/list/hud_colours /*: list(text) */ = (!is_robotic()) ? GLOB.flesh_hud_colours : GLOB.robot_hud_colours
	var/damage_index = clamp(CEILING(dam_state*hud_colours.len, 1), 1, hud_colours.len)
	if(symptom_band && (is_robotic() || symptom_band > damage_index))
		hud_damage_image.color = GLOB.flesh_hud_colours[max(symptom_band, damage_index)]
	else
		hud_damage_image.color = hud_colours[damage_index]
	return hud_damage_image
