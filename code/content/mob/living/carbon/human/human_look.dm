// The human's look: one draw(look) over the body, the looks profile record, the worn and held items, the furry accessories and the
// body's own states. Nothing calls a redraw: equipping, a limb's damage, a style or colour change, a tail starting to wag all publish
// what they wrote, and the engine runs the draw again.
//
// Layer order is the order of the *_LAYER defines (code/defines/base/update_icons.dm): every layer is an image at BODY_LAYER + its index,
// so the body sits under the uniform, the tail as seen from the south sits under the uniform and over it from the north
// (get_tail_layer()), and the hands sit over everything worn.
//
// The images are shared: a layer whose inputs did not change is the same cached icon or image, so its change key is the same and the
// look is not applied again. Icons composed with Blend() are cached by the text of every input (human_look_icon()), never rebuilt per draw.
//
// look_layers() is also what other code reads when it wants the human's layers (a gargoyle's statue, a voodoo doll, a ghost's copy).

/// Set while an organ (the voltaic cyberheart) wraps the body in lightning.
/mob/living/carbon/human
	var/shock_aura = FALSE as num

/mob/living/carbon/human/draw(datum/look/look)
	..()
	look_hud_images(look)
	look.overlay(look_appearance('icons/effects/effects.dmi', "lightning"), when = shock_aura)
	look.overlay(pose_indicator, when = !!pose_indicator)
	if(!species)
		return
	if(bake_landed < 0)
		return // never: reading it is how a bake landing draws the human again
	var/list/body /*: tuple(/icon, /image) */ = body_look(look)
	if(body)
		look.set_icon(body[1])
	// A protean form that is not a body (a blob, a beast) shows its own appearance instead of the body's layers.
	var/datum/forms/forms = character_forms
	if(forms && has_trait(src, TRAIT_FORM_HIDES_BODY))
		look.watch(forms)
		for(var/form_overlay in forms.form_overlays)
			look.overlay(form_overlay)
		return
	var/list/layers = look_layers(look, body)
	for(var/index in 1 to TOTAL_LAYERS)
		var/entry = layers[index]
		if(islist(entry))
			for(var/part in entry)
				look.overlay(part)
		else if(entry)
			look.overlay(entry)
	look_body_effects(look, body)

/// The human's layers as a list of TOTAL_LAYERS entries (an image, a list of images, or null), indexed by the *_LAYER defines. `look`
/// is the draw's builder (null for a reader outside a draw): the items read are watched through it.
/mob/living/carbon/human/proc/look_layers(datum/look/look, list/body_image /*: tuple(/icon, list(/image)|/image) */) as /list /*returns: list(/image|list(/image|/mutable_appearance|null)|null)*/
	. = new /list(TOTAL_LAYERS)
	var/datum/look/drawing = look // null for a reader outside a draw: a bake it needs is then asked for at once
	if(!look)
		look = new /datum/look
	if(!species)
		return
	if(!body_image)
		body_image = body_look(look)
	if(body_image)
		.[BODYPARTS_LAYER] = body_image[2]
	.[MUTATIONS_LAYER] = mutations_look()
	.[SKIN_LAYER] = species.skin_look(src)
	.[BLOOD_LAYER] = blood_look()
	.[MOB_DAM_LAYER] = damage_look(drawing)
	.[SURGERY_LAYER] = surgery_look(look)
	.[UNDERWEAR_LAYER] = underwear_look()
	var/list/hair /*: tuple(/image|null, /image|null, list(/mutable_appearance)) */ = hair_look(look)
	.[HAIR_LAYER] = hair[1]
	.[HAIR_ACCESSORY_LAYER] = hair[2]
	.[EYES_LAYER] = eyes_look(look)
	var/list/tail /*: list(tuple(num, /image|null|list(/mutable_appearance))) */ = tail_look(drawing)
	var/list/blockers = list() // the emissive blockers and glows of the body, hair, tail, wings and bellies: overlays of the mob itself, never nested in a group
	blockers += body_glow_look(look)
	var/list/eye_glow /*: list(/mutable_appearance|null) */ = eyes_glow_look(look)
	if(eye_glow)
		blockers += eye_glow
	blockers += hair[3]
	for(var/list/tail_part as anything in tail)
		if(tail_part[1] == ACCESSORY_BLOCKER_LAYER)
			blockers += tail_part[2]
		else
			.[tail_part[1]] = tail_part[2]
	.[WING_LAYER] = wing_look(FALSE)
	blockers += wing_blockers(FALSE)
	blockers += wing_glow_look(FALSE)
	if(wing_style?.multi_dir)
		.[WING_LOWER_LAYER] = wing_look(TRUE)
		blockers += wing_blockers(TRUE)
		blockers += wing_glow_look(TRUE)
	.[VORE_BELLY_LAYER] = vore_belly_look()
	blockers += vore_belly_blockers()
	.[VORE_TAIL_LAYER] = vore_tail_look()
	blockers += vore_tail_blockers()
	if(length(blockers))
		.[ACCESSORY_BLOCKER_LAYER] = blockers
	.[MODIFIER_EFFECTS_LAYER] = modifier_look()
	.[FIRE_LAYER] = fire_look()
	.[MOB_WATER_LAYER] = water_look()
	worn_look(., look, length(tail) > 0)


/// The human's layers as one flat list of images (look_layers()), less the layer indices in `discarded`.
/mob/living/carbon/human/proc/look_layer_images(list/discarded /*: list(num) */) as /list /*returns: list(/image|/mutable_appearance|null)*/
	. = list()
	var/list/layers /*: list(/image|list(/image|/mutable_appearance|null)|null) */ = look_layers()
	for(var/index in 1 to TOTAL_LAYERS)
		if(discarded && (index in discarded))
			continue
		var/entry = layers[index]
		if(islist(entry))
			. += entry
		else if(entry)
			. += entry


/// The underwear lists (what is worn, its tweaks, what is hidden) are edited in place: the editor says so, and the draw follows.
/mob/living/carbon/human/proc/underwear_edited() as null
	tracked_changed(src, nameof(all_underwear))
	tracked_changed(src, nameof(all_underwear_metadata))
	tracked_changed(src, nameof(hide_underwear))

/// The appearance flags the human's own overlays carry (the eyes, the bellies): the mob's, which lose PIXEL_SCALE for a fuzzy sprite.
/mob/living/carbon/human/proc/overlay_flags() as num
	return fuzzy ? (initial(appearance_flags) & ~PIXEL_SCALE) : initial(appearance_flags)

/// A layer image built in one call (a draw writes no image's members): `state` of `icon`, at `layer`, tinted and faded.
/proc/human_layer_image(icon /*: /file|/icon */, state as text, layer = FLOAT_LAYER as num, plane = FLOAT_PLANE as num, alpha = 255 as num, color /*: text|list(num)|null */ = null, flags = null as num) as /image
	READS_FROM()
	var/image/I = image(icon = icon, icon_state = state, layer = layer)
	I.plane = plane
	I.alpha = alpha
	if(!isnull(color))
		I.color = color
	if(!isnull(flags))
		I.appearance_flags = flags
	return I

// ---- the cache ----

/// Icons composed from a human's inputs, by the text of every input. Built once and kept: a body, a hair style, a tail in one colour.
DECLARE_SHARED_CACHE(human_look_icons, GLOBAL_PROC_REF(build_human_look_icon), SC_NEVER) //: list(text = /icon)

/// The cached value for `key`: built by `builder` (a proc of H) from `args` on the first ask. Every input of the builder is in the key.
/mob/living/carbon/human/proc/human_look_icon(key as text, builder as text, ... /*: json|/file|/icon|/image|list(/image) */) /*returns: method(builder)*/
	return CACHED_KEY(human_look_icons, key, src, builder, args.Copy(3))

/// Cost counters of the look cache (the trace and the tests): builds run (a miss), the /icon operations they made (human_icon_op()), the time they took,
/// the dearest build's time and the last HUMAN_LOOK_TRACE_MAX builds with what each cost. A draw is an output and writes no log, so the trace is read
/// from here (human_look_stats_line()).
GLOBAL_VAR_INIT(human_look_builds, 0) //: num|null
GLOBAL_VAR_INIT(human_look_icon_ops, 0) //: num|null
GLOBAL_VAR_INIT(human_look_build_ms, 0) //: num|null
GLOBAL_VAR_INIT(human_look_worst_ms, 0) //: num|null
GLOBAL_LIST_EMPTY(human_look_recent) //: list(text)

#define HUMAN_LOOK_TRACE_MAX 40

/// A cache builder that is about to do `count` /icon operations (Blend, Insert, MapColors, a new icon from a file) says so, so a draw's pixel work is counted.
/proc/human_icon_op(count = 1 as num) as null
	GLOB.human_look_icon_ops += count

/// The trace of the look cache: what was built, what it cost, and the last builds.
/proc/human_look_stats_line() as text
	return "human look: [GLOB.human_look_builds] builds, [GLOB.human_look_icon_ops] icon operations, [round(GLOB.human_look_build_ms, 0.1)] ms, worst [round(GLOB.human_look_worst_ms, 0.1)] ms; [human_bake_stats_line()]; last: [jointext(GLOB.human_look_recent, "; ")]"

/proc/build_human_look_icon(mob/living/carbon/human/H, builder as text, list/builder_args /*: list(json|/file|/icon|/image|list(/image)) */) /*returns: call(H,builder)*/
	var/started = TICK_USAGE_REAL
	var/ops_before = GLOB.human_look_icon_ops
	. = call_named_list(H, builder, builder_args)
	var/ms = TICK_DELTA_TO_MS(TICK_USAGE_REAL - started)
	GLOB.human_look_builds++
	GLOB.human_look_build_ms += ms
	if(ms > GLOB.human_look_worst_ms)
		GLOB.human_look_worst_ms = ms
	var/log_line = "[builder] [round(ms, 0.1)]ms [GLOB.human_look_icon_ops - ops_before]ops [builder_args.Join(",")]"
	LAZYADD(GLOB.human_look_recent, log_line)
	if(length(GLOB.human_look_recent) > HUMAN_LOOK_TRACE_MAX)
		GLOB.human_look_recent.Cut(1, 2)

// ---- the body ----

/// Whether `part` is hidden by the tail (or, for `clothing_only`, by a marking): its sprite or its clothing is not drawn. Clothing only means the
/// check hides clothing, not the limb itself.
/mob/living/carbon/human/proc/limb_hidden(obj/item/organ/external/part, clothing_only = FALSE as num) as num
	if(tail_style && tail_style.hide_body_parts && (part.organ_tag in tail_style.hide_body_parts))
		return 1
	if(clothing_only && LAZYLEN(part.markings))
		for(var/M in part.markings)
			if(!part.markings[M]["on"]) //If the marking is off, the limb isn't hidden by it.
				continue
			var/datum/sprite_accessory/marking/mark = part.markings[M]["datum"]
			if(mark.hide_body_parts && (part.organ_tag in mark.hide_body_parts))
				return 1

/// The eyes organ in whichever attached limb holds it (the head, for nearly every body), or null. Each limb's organ slot is read through the
/// draw, so an eye taken out or put in redraws the human, and the eyes found are watched.
/mob/living/carbon/human/proc/eyes_organ(datum/look/look) as /obj/item/organ/internal/eyes
	for(var/obj/item/organ/external/E as anything in organs)
		for(var/obj/item/organ/internal/eyes/eyes in look.things_in(E, SLOT_ID_PART_ORGANS, /obj/item/organ/internal/eyes))
			if(eyes.organ_tag == O_EYES)
				return eyes
	return null

/// The body: list(the mob's icon, the body image), or null when nothing is drawn.
/mob/living/carbon/human/proc/body_look(datum/look/look) as /list /*returns: tuple(/icon, /image)*/
	var/husk = has_mutation(HUSK)
	var/fat = has_mutation(FAT)
	var/hulk = has_mutation(HULK)
	var/skeleton = has_mutation(SKELETON)
	var/list/key_result /*: tuple(text, num) */ = body_icon_key(look)
	var/icon_key = "[key_result[1]][husk ? 1 : 0][fat ? 1 : 0][hulk ? 1 : 0][skeleton ? 1 : 0]"
	var/template = species.icon_template ? species.icon_template : 'icons/mob/human.dmi'
	return human_look_icon("layered_body|[template]|[icon_key]|[body_dirs_bake_token(look, skeleton, key_result[2])]", PROC_REF(build_layered_body_look), template, hulk, skeleton, husk, key_result[2])

/// The body icon cache key from the species, skin, eyes and every visible part, and whether every part is transparent: list(key, whole icon
/// transparent).
/mob/living/carbon/human/proc/body_icon_key(datum/look/look) as /list /*returns: tuple(text, num)*/
	var/icon_key = "[species.get_race_key(src)][looks.skin_color]" // the parts carry the body's gender (their data's body_gender)
	icon_key += looks.lip_style ? "[looks.lip_style]" : "nolips"
	var/obj/item/organ/internal/eyes/eyes = eyes_organ(look)
	if(eyes)
		icon_key += "[eyes.eye_rgb()]"
	else
		icon_key += "[looks.eyes_color]-none"
	var/obj/item/organ/external/head/head = limb_tagged(BP_HEAD)
	if(head && !istype(head, /obj/item/organ/external/stump))
		icon_key += "[head.eye_icon_location][head.eye_icon][head.eyes_over_markings]"

	var/wholeicontransparent = TRUE
	for(var/organ_tag in species.has_limbs)
		var/obj/item/organ/external/part = limb_tagged(organ_tag)
		if(isnull(part) || part.is_stump() || limb_hidden(part)) //Allowing tails to prevent bodyparts rendering, granting more spriter freedom for taur/digitigrade stuff.
			icon_key += "0"
			continue
		wholeicontransparent &&= part.transparent
		icon_key += body_part_icon_key(part)
	return list(icon_key, wholeicontransparent)

/// One visible part's share of the body icon key: species, colours, markings, polish and state (1 normal, 2 robotic, 3 necrotic),
/// transparency, taur clip and digitigrade legs.
/mob/living/carbon/human/proc/body_part_icon_key(obj/item/organ/external/part) as text
	. = "[part.data.get_species_race_key(src)][part.data.body_gender]"
	if(length(part.s_col) >= 3)
		. += "[rgb(part.s_col[1],part.s_col[2],part.s_col[3])]"
	if(part.body_hair && length(part.h_col) >= 3)
		. += "[rgb(part.h_col[1],part.h_col[2],part.h_col[3])]"
		. += species.color_mult ? "[ICON_MULTIPLY]" : "[ICON_ADD]"
	else
		. += "#000000"
	for(var/M in part.markings)
		if(part.markings[M]["on"])
			. += "[M][part.markings[M]["color"]]"
	if(part.nail_polish)
		. += "_[part.nail_polish.icon]_[part.nail_polish.icon_state]_[part.nail_polish.color]"
	if(part.is_robotic())
		. += "2[part.model ? "-[part.model]": ""]"
	else if(part.status & ORGAN_DEAD)
		. += "3"
	else
		. += "1"
	if(part.force_icon) //A prosthetic's sprite is picked by the body's gender.
		. += "[gender]"
	if(part.transparent) //For better slime limbs. Avoids using solid var due to limb dropping.
		. += "_t"
	if(istype(tail_style, /datum/sprite_accessory/tail/taur) && tail_style.clip_mask)
		. += tail_style.clip_mask_state
	if(looks.digitigrade && (part.organ_tag in list(BP_R_LEG, BP_L_LEG, BP_R_FOOT, BP_L_FOOT)))
		. += "_digi"

/// Whether a taur tail's lower half stands in for the legs (the tail has a clip mask).
/mob/living/carbon/human/proc/body_taur_cuts() /*returns: num|/icon*/
	return istype(tail_style, /datum/sprite_accessory/tail/taur) && tail_style.clip_mask

/// A taur tail's leg "cookie cutter" (preserved areas inverted): list(icon, x offset, y offset), or null.
/mob/living/carbon/human/proc/body_taur_cutter() as /list /*returns: list(/icon|num)*/
	if(!body_taur_cuts())
		return null
	var/icon/Cutter = new(icon = (tail_style.clip_mask_icon ? tail_style.clip_mask_icon : tail_style.icon), icon_state = tail_style.clip_mask_state)
	Cutter.Blend("#000000", ICON_MULTIPLY)	// Make it all black.
	Cutter.SwapColor("#00000000", "#FFFFFFFF")	// Everywhere empty, make white.
	Cutter.SwapColor("#000000FF", "#00000000")	// Everywhere black, make empty.
	Cutter.Blend("#000000", ICON_MULTIPLY)	// Black again.
	return list(Cutter, tail_style.offset_x, tail_style.offset_y)

/// The emissive glow of the body: each visible limb's sprite at the skin colour's level and each marking at its own, as overlays of the mob itself (empty when nothing
/// glows). A taur's cut legs are left out (their sprite is cut to the body the taur stands in for). A far limb glows through the body: its level is the body's.
/mob/living/carbon/human/proc/body_glow_look(datum/look/look) as /list /*returns: list(/mutable_appearance)*/
	var/glowing = looks.skin_glow > 0
	var/marking_key = ""
	for(var/obj/item/organ/external/part in organs)
		for(var/marking in part.markings)
			var/glow = part.markings[marking]["glow"]
			if(glow && part.markings[marking]["on"])
				glowing = TRUE
				marking_key += "[part.organ_tag][marking][glow],"
	if(!glowing)
		return list()
	var/skeleton = has_mutation(SKELETON)
	var/list/key_result /*: tuple(text, num) */ = body_icon_key(look)
	return human_look_icon("body_glow|[key_result[1]]|[skeleton]|[looks.skin_glow]|[marking_key]", PROC_REF(build_body_glow_look), skeleton)

/// A cache builder (body_glow_look()): the glow overlays of every visible limb.
/mob/living/carbon/human/proc/build_body_glow_look(skeleton as num) as /list /*returns: list(/mutable_appearance)*/
	var/list/parts = list()
	var/list/levels = list()
	var/cut = body_taur_cuts()
	for(var/obj/item/organ/external/part in organs)
		if(part.is_stump() || limb_hidden(part))
			continue
		if(cut && (part.organ_tag in list(BP_L_LEG, BP_R_LEG, BP_L_FOOT, BP_R_FOOT)))
			continue
		part.layered_glow_parts(skeleton, looks.skin_glow, parts, levels)
	return human_glow_overlays(parts, levels)

/// What the body look does besides drawing: a taur or a long tail moves the whole mob (its offsets are the mob's), a rideable taur is mountable,
/// and a shadekin recomputes what its body changes. Effects run once the look is applied, outside the draw.
/mob/living/carbon/human/proc/look_body_effects(datum/look/look, list/body /*: tuple(/icon, list(/image)|/image) */) as null
	if(tail_style && body)
		look.effect(PROC_REF(look_effect_tail_offsets), tail_style.mob_offset_x, tail_style.mob_offset_y, (tail_style.can_loaf && !is_shifted) ? (resting ? -tail_style.loaf_offset * size_multiplier : null) : null)
	var/datum/sprite_accessory/tail/taur/taurtype = tail_style
	look.effect_if(istype(taurtype) && taurtype.can_ride && !tail_hidden, PROC_REF(look_effect_taur_mount))
	look.effect_if(species.component_requires_late_recalc, PROC_REF(look_effect_shadekin_recalc))

/mob/living/carbon/human/proc/look_effect_tail_offsets(offset_x as num, offset_y as num, loaf_y as num) as null
	// A body refresh can change the anchor while a manual shift is active.
	var/shift_x = is_shifted ? pixel_x - default_pixel_x : 0
	var/shift_y = is_shifted ? pixel_y - default_pixel_y : 0
	set_default_pixel_x(offset_x)
	set_default_pixel_y(offset_y)
	set_pixel_x(offset_x + shift_x)
	set_pixel_y(isnull(loaf_y) ? offset_y + shift_y : loaf_y)

/mob/living/carbon/human/proc/look_effect_taur_mount() as null
	if(riding_datum)
		return
	rel_set(src, nameof(riding_datum), new /datum/riding/taur(src))
	grant(src, granted_verb(/mob/living/carbon/human/proc/taur_mount), src)
	grant(src, granted_verb(/mob/living/proc/toggle_rider_reins), src)

/mob/living/carbon/human/proc/look_effect_shadekin_recalc() as null
	var/datum/shadekin/SK = get_shadekin_state()
	SK?.recalc_values()

/// A body that picks its body type draws the base species' eyes, unless the head keeps its own (eye_icon_override). Set when the head joins
/// and when the species changes, never by the draw.
/mob/living/carbon/human/proc/sync_head_eye_icon() as null
	var/obj/item/organ/external/head/head = limb_tagged(BP_HEAD)
	if(!istype(head) || head.eye_icon_override || species.selects_bodytype == SELECTS_BODYTYPE_FALSE)
		return
	var/list/headtype = GLOB.all_species[species.base_species]?.has_limbs[BP_HEAD]
	if(!headtype?["path"])
		return
	head.set_eye_icon(species_head_eye_icon(headtype))
	head.set_eye_icon_location(species_head_eye_icon_location(headtype))

/obj/item/organ/external/head/joined_body(mob/living/M)
	..()
	if(istype(M, /mob/living/carbon/human))
		var/mob/living/carbon/human/H = M
		if(H.species)
			H.sync_head_eye_icon()

/// Torso, groin and head prostheses (ORGAN_ROBOT or ORGAN_LIFELIKE): the parts that run hot.
/mob/living/carbon/human/proc/robobody_count() as num
	. = 0
	for(var/organ_tag in list(BP_HEAD, BP_TORSO, BP_GROIN))
		var/obj/item/organ/external/part = limb_tagged(organ_tag)
		if(part && !part.is_stump() && (part.robotic == ORGAN_ROBOT || part.robotic == ORGAN_LIFELIKE))
			.++

// ---- the body's own layers ----

/mob/living/carbon/human/proc/mutations_look() as /image
	if(!has_mutation(LASER_EYES))
		return null
	return human_look_icon("laser_eyes", PROC_REF(build_laser_eyes_look))

/mob/living/carbon/human/proc/build_laser_eyes_look() as /image
	return look_composed_image(image(icon = 'icons/effects/genetics.dmi', layer = BODY_LAYER + MUTATIONS_LAYER), list("lasereyes_s"))

/// The species' skin overlay (most species have none).
/datum/species/proc/skin_look(mob/living/carbon/human/H) as null
	return null

/mob/living/carbon/human/proc/blood_look() as /list /*returns: list(/image|null)*/
	var/bloody_hands = forensic_data?.get_blooddna()
	if(!bloody_hands && !feet_blood_DNA)
		return null
	. = list()
	if(LAZYLEN(bloody_hands))
		. += human_layer_image(species.get_blood_mask(src), "bloodyhands", BODY_LAYER + BLOOD_LAYER, color = hand_blood_color)
	if(feet_blood_DNA)
		. += human_layer_image(looks.digitigrade ? 'icons/mob/human_races/masks/blood_digitigrade.dmi' : species.get_blood_mask(src), "shoeblood", BODY_LAYER + BLOOD_LAYER, color = feet_blood_color)

/// The wound overlay of every damaged, visible limb: each limb's wound picture is its own bake (human_bake.dm, key: damage state, limb, sheets, blood), so one
/// wound changing bakes one limb, and a limb still baking is left out of the layer until its picture lands. A bake that failed is built the old way.
/mob/living/carbon/human/proc/damage_look(datum/look/look) as /image
	var/list/parts /*: list(text) */ = list()
	for(var/obj/item/organ/external/O in organs)
		look?.watch(O)
		if(isnull(O) || O.is_stump() || limb_hidden(O) || O.damage_state == "00")
			continue
		parts += "[O.damage_state]/[O.icon_name]"
	if(!length(parts))
		return null
	var/blood_colour = species.get_blood_colour(src)
	var/bodytype = species.get_bodytype(src)
	var/overlay_file = species.get_damage_overlays(src)
	var/mask_file = species.get_damage_mask(src)
	var/base = "damage|[overlay_file]|[mask_file]|[blood_colour]|[bodytype]"
	// What is shown: each limb's picture once baked (r), or built the old way once its bake failed (f). Part of the key, so the layer is built again as bakes land.
	var/list/shown /*: list(text) */ = list()
	var/list/states /*: list(text) */ = list()
	for(var/part in parts)
		var/got = human_baked(look, "[base]|[part]", PROC_REF(damage_sprite), list(overlay_file, mask_file, blood_colour, part))
		if(got == HUMAN_BAKE_FAILED)
			shown += part
			states += "f"
		else if(got)
			shown += part
			states += "r"
	if(!length(shown))
		return null
	return human_look_icon("[base]|[jointext(shown, ";")]|[jointext(states, "")]", PROC_REF(build_damage_look), shown, states, base, blood_colour)

/// The wound layer of `shown` limbs (`states`: r baked, f built here): the species' damage sheet with a picture over it per limb. A cache builder (damage_look()).
/mob/living/carbon/human/proc/build_damage_look(list/shown /*: list(text|null) */, list/states /*: list(text|null) */, base as text, blood_colour as text) as /image
	var/list/damage /*: list(/icon|/image|null) */ = list()
	for(var/i in 1 to length(shown))
		if(states[i] == "r")
			damage += image(icon = GLOB.human_baker.baked["[base]|[shown[i]]"], icon_state = HUMAN_BAKE_STATE)
		else
			damage += build_damage_part(shown[i], blood_colour)
	return look_composed_image(image(icon = species.damage_overlays, icon_state = "00", layer = BODY_LAYER + MOB_DAM_LAYER), damage)

/// One limb's wound picture the old way (a bake that failed, and what the bakes are measured against): `part` is "<damage state>/<limb icon name>".
/mob/living/carbon/human/proc/build_damage_part(part as text, blood_colour as text) as /icon
	human_icon_op(3)
	var/list/bits /*: list(text) */ = splittext(part, "/")
	var/icon/DI = icon(species.get_damage_overlays(src), bits[1])			// the damage icon for whole human
	DI.Blend(icon(species.get_damage_mask(src), bits[2]), ICON_MULTIPLY)	// mask with this organ's pixels
	DI.Blend(blood_colour, ICON_MULTIPLY)
	return DI

/mob/living/carbon/human/proc/surgery_look(datum/look/look) as /list /*returns: list(/image)*/
	. = null
	for(var/obj/item/organ/external/E in organs)
		look?.watch(E)
		if(E.open)
			LAZYADD(., human_layer_image('icons/mob/surgery.dmi', "[E.icon_name][round(E.open)]", BODY_LAYER + SURGERY_LAYER))

/mob/living/carbon/human/proc/underwear_look() as /list /*returns: list(/image)*/
	if(!(species.appearance_flags & HAS_UNDERWEAR))
		return null
	. = list()
	for(var/category in all_underwear)
		if(hide_underwear[category])
			continue
		var/datum/category_item/underwear/UWI = LAZYACCESS(all_underwear, category)
		var/image/wear = UWI.generate_image(all_underwear_metadata[category], layer = BODY_LAYER + UNDERWEAR_LAYER, digitigrade = looks.digitigrade)
		if(wear)
			. += wear

/// Hair, facial hair and ears as one image, and the hair accessory: list(hair, accessory). Masks and helmets that block hair hide them.
/mob/living/carbon/human/proc/hair_look(datum/look/look) as /list /*returns: tuple(/image|null, /image|null, list(/mutable_appearance))*/
	. = list(null, null, list())
	var/obj/item/organ/external/head/head_organ = limb_tagged(BP_HEAD)
	if(!head_organ || head_organ.is_stump())
		return
	var/obj/item/head_item = get_equipped_item(SLOT_ID_HEAD)
	var/obj/item/mask_item = get_equipped_item(SLOT_ID_MASK)
	look?.watch(head_item)
	look?.watch(mask_item)
	if((head_item && (worn_of(head_item).hides & BLOCKHAIR)) || (mask_item && (worn_of(mask_item).hides & BLOCKHAIR)))
		return
	var/block_head_hair = head_item && (worn_of(head_item).hides & BLOCKHEADHAIR)
	var/bodytype = species.get_bodytype(src)

	var/facial_key = ""
	if(looks.facial_style)
		var/datum/sprite_accessory/facial_hair_style = GLOB.facial_hair_styles_list[looks.facial_style]
		if(facial_hair_style && facial_hair_style.species_allowed && (bodytype in facial_hair_style.species_allowed))
			facial_key = "[looks.facial_style]|[looks.facial_color]"
	var/hair_key = ""
	if(looks.hair_style)
		var/datum/sprite_accessory/hair/hair_style = GLOB.hair_styles_list[looks.hair_style]
		var/hair_name = looks.hair_style
		if(block_head_hair && hair_style && !(hair_style.flags & HAIR_VERY_SHORT))
			hair_name = "Short Hair"
			hair_style = GLOB.hair_styles_list[hair_name]
		if(hair_style && (bodytype in hair_style.species_allowed))
			hair_key = "[hair_name]|[looks.hair_color]|[looks.grad_style]|[looks.grad_color]"
	var/ears_key = ears_look_key(block_head_hair)
	.[1] = human_look_icon("hair|[facial_key]|[hair_key]|[ears_key]|[head_organ.transparent]|[head_organ.head_offset]", PROC_REF(build_hair_look), facial_key, hair_key, block_head_hair, head_organ.transparent, head_organ.head_offset)
	var/glow_key = "[looks.hair_glow]|[looks.facial_glow]|[looks.ears_glow]|[looks.ears_glow2]|[looks.ears_glow3]|[looks.ears2_glow]|[looks.ears2_glow2]|[looks.ears2_glow3]"
	if(glow_key != "0|0|0|0|0|0|0|0")
		.[3] = human_look_icon("hair_glow|[facial_key]|[hair_key]|[ears_key]|[head_organ.transparent]|[head_organ.head_offset]|[glow_key]", PROC_REF(build_hair_glow_look), facial_key, hair_key, block_head_hair, head_organ.transparent, head_organ.head_offset)

/// The hair, facial hair and ears as one group of tinted layers (the client draws them over each other), or null when there is none. A cache builder (hair_look()).
/mob/living/carbon/human/proc/build_hair_look(facial_key as text, hair_key as text, block_head_hair as num, transparent as num, head_offset as num) as /image
	var/list/face /*: list(/image|null) */ = list()
	if(length(facial_key))
		var/datum/sprite_accessory/facial_hair_style = GLOB.facial_hair_styles_list[looks.facial_style]
		face += human_part(facial_hair_style.icon, "[facial_hair_style.icon_state]_s", facial_hair_style.do_colouration ? looks.facial_color : null, facial_hair_style.color_blend_mode)
	if(length(hair_key))
		face += hair_style_parts(GLOB.hair_styles_list[splittext(hair_key, "|")[1]])
	var/list/shown = transparent ? list(human_part_group(face, alpha = 120)) : face
	shown += ears_parts(block_head_hair)
	if(!length(shown))
		return null
	return human_part_group(shown, BODY_LAYER + HAIR_LAYER, pixel_y = head_offset)

/// The scalp hair in the human's colour. A style with a shading sheet adds it on (BLEND_ADD); a gradient is drawn only where the hair is (an inset layer of a group of its own).
/mob/living/carbon/human/proc/hair_style_parts(datum/sprite_accessory/hair/hair_style) as /list /*returns: list(/image|null)*/
	var/state = "[hair_style.icon_state]_s"
	if(!hair_style.do_colouration)
		return list(human_part(hair_style.icon, state))
	var/list/parts /*: list(/image|null) */ = list(human_part(hair_style.icon, state, looks.hair_color))
	if(icon_exists(hair_style.icon_add, state))
		var/image/shading = human_part(hair_style.icon_add, state)
		shading.blend_mode = BLEND_ADD
		parts += shading
	var/grad_state = hair_gradient_state(looks.grad_style)
	if(!grad_state || grad_state == "none")
		return parts
	var/image/gradient = human_part('icons/mob/hair_gradients.dmi', grad_state, looks.grad_color)
	gradient.blend_mode = BLEND_INSET_OVERLAY
	parts += gradient
	return list(human_part_group(parts, together = TRUE))

/// The chosen ears and secondary ears in their colours, and the emissive blockers of the ears that block light. Nothing when the head item hides them.
/mob/living/carbon/human/proc/ears_parts(block_head_hair as num) as /list /*returns: list(/image|null)*/
	. = list()
	if(block_head_hair)
		return
	var/list/blockers = list()
	if(ear_style)
		. += ear_style_parts(ear_style, list(looks.ears_color, looks.ears_color2, looks.ears_color3), looks.ears_alpha, blockers)
	if(ear_secondary_style)
		var/list/colours /*: list(text) */ = list(LAZYACCESS(ear_secondary_colors, 1) || looks.ears_color, LAZYACCESS(ear_secondary_colors, 2) || looks.ears_color2, LAZYACCESS(ear_secondary_colors, 3) || looks.ears_color3) // unset: the first ear's colour
		. += ear_style_parts(ear_secondary_style, colours, looks.ears_alpha2, blockers)
	if(ear_style?.em_block || ear_secondary_style?.em_block)
		. += blockers

/// One ear style's layers: its sprite in the first colour (when it takes colour) and its two extra overlays in the others, faded as one picture. Its blockers go to `blockers`.
/mob/living/carbon/human/proc/ear_style_parts(datum/sprite_accessory/ears/style, list/colours /*: list(text) */, alpha as num, list/blockers /*: list(/image) */) as /list /*returns: list(/image|null)*/
	var/list/parts /*: list(/image|null) */ = list(human_part(initial(style.icon), initial(style.icon_state), style.do_colouration ? colours[1] : null, style.color_blend_mode))
	if(style.extra_overlay)
		parts += human_part(initial(style.icon), style.extra_overlay, colours[2], style.color_blend_mode)
	if(style.extra_overlay2)
		parts += human_part(initial(style.icon), style.extra_overlay2, colours[3], style.color_blend_mode)
	blockers += human_em_blocks(parts, alpha)
	if(alpha < 255)
		return list(human_part_group(parts, alpha = alpha))
	return parts

/// The text of every input of the ears overlay (get_ears_overlay()).
/mob/living/carbon/human/proc/ears_look_key(block_head_hair as num) as text
	if(block_head_hair)
		return ""
	. = ""
	if(ear_style)
		. += "[ear_style.type]|[looks.ears_color]|[looks.ears_color2]|[looks.ears_color3]|[looks.ears_alpha]"
	if(ear_secondary_style)
		. += "|2|[ear_secondary_style.type]|[jointext(ear_secondary_colors || list(), ",")]|[looks.ears_color]|[looks.ears_color2]|[looks.ears_color3]|[looks.ears_alpha2]"

/// The hair, facial hair and ears as emissive glow (a list of the mob's own overlays, empty when none of them glows). A cache builder (hair_look()).
/mob/living/carbon/human/proc/build_hair_glow_look(facial_key as text, hair_key as text, block_head_hair as num, transparent as num, head_offset as num) as /list /*returns: list(/mutable_appearance)*/
	var/list/parts /*: list(/image|null) */ = list()
	var/list/levels /*: list(num) */ = list()
	var/fade = transparent ? 120 / 255 : 1 // a see-through head's hair is faded as the hair is
	if(length(facial_key) && looks.facial_glow)
		var/datum/sprite_accessory/facial_hair_style = GLOB.facial_hair_styles_list[looks.facial_style]
		parts += human_part(facial_hair_style.icon, "[facial_hair_style.icon_state]_s")
		levels += looks.facial_glow * fade
	if(length(hair_key) && looks.hair_glow)
		var/datum/sprite_accessory/hair/hair_style = GLOB.hair_styles_list[splittext(hair_key, "|")[1]]
		parts += human_part(hair_style.icon, "[hair_style.icon_state]_s")
		levels += looks.hair_glow * fade
	if(!block_head_hair)
		if(ear_style)
			ear_glow_parts(ear_style, list(looks.ears_glow, looks.ears_glow2, looks.ears_glow3), looks.ears_alpha, parts, levels)
		if(ear_secondary_style)
			ear_glow_parts(ear_secondary_style, list(looks.ears2_glow, looks.ears2_glow2, looks.ears2_glow3), looks.ears_alpha2, parts, levels)
	return human_glow_overlays(parts, levels, 0, head_offset)

/// One ear style's sprite and its two extra overlays with their glow levels (each faded by the ears' opacity), added to `parts` and `levels`.
/mob/living/carbon/human/proc/ear_glow_parts(datum/sprite_accessory/ears/style, list/glows /*: list(num) */, alpha as num, list/parts /*: list(/image) */, list/levels /*: list(num) */) as null
	var/list/states /*: list(null|text) */ = list(initial(style.icon_state), style.extra_overlay, style.extra_overlay2)
	for(var/i in 1 to length(states))
		if(!states[i] || !glows[i])
			continue
		parts += human_part(initial(style.icon), states[i])
		levels += glows[i] * alpha / 255

/// The head the eyes are drawn on, or null when they glow nowhere: no glow level, a head or mask item that hides the eyes, a species with no eyes, no head or a stump.
/mob/living/carbon/human/proc/glowing_eyes_head() as /obj/item/organ/external/head
	if(!looks.eyes_glow)
		return null
	var/obj/item/head_item = get_equipped_item(SLOT_ID_HEAD)
	var/obj/item/mask_item = get_equipped_item(SLOT_ID_MASK)
	if((!should_have_organ(O_EYES) && !species.dispersed_eyes) || (head_item && (worn_of(head_item).hides & BLOCKHAIR)) || (mask_item && (worn_of(mask_item).hides & BLOCKHAIR)))
		return null
	var/obj/item/organ/external/head/head_organ = limb_tagged(BP_HEAD)
	if(!head_organ || head_organ.is_stump() || !head_organ.eye_icon)
		return null
	return head_organ

/// The colour the body would not draw the eyes in: the eye colour for a species whose eyes are not an organ and whose head icon is not coloured, else null.
/mob/living/carbon/human/proc/eyes_tint(obj/item/organ/external/head/head_organ) as text
	if(species.dispersed_eyes && !findtext(head_organ.eye_icon, regex("-colored")))
		return looks.eyes_color
	return null

/// The eyes the body draws none of: a species whose eyes are not an organ draws no eyes of its own, so a glowing character's eyes are drawn here, in the eye colour,
/// in the mob's picture. Plain eyes are drawn by the head itself. The glow is not here (eyes_glow_look()): an emissive overlay inside the picture is taken into its buffer.
/mob/living/carbon/human/proc/eyes_look(datum/look/look) as /image
	var/obj/item/organ/external/head/head_organ = glowing_eyes_head()
	if(!head_organ)
		return null
	var/tint = eyes_tint(head_organ)
	if(!tint)
		return null
	return human_look_icon("eyes|[head_organ.eye_icon_location]|[head_organ.eye_icon]|[tint]|[head_organ.transparent]|[overlay_flags()]", PROC_REF(build_eyes_look), head_organ.eye_icon_location, head_organ.eye_icon, tint, head_organ.transparent, overlay_flags())

/// The glow of the eyes: the head's eye sprite again on the emissive plane at the eye colour's level (looks.eyes_glow), so the eyes show in the dark. A list of the
/// mob's own overlays, kept apart from its picture like the other glows (the blockers list of look_layers()).
/mob/living/carbon/human/proc/eyes_glow_look(datum/look/look) as /list /*returns: list(/mutable_appearance|null)*/
	var/obj/item/organ/external/head/head_organ = glowing_eyes_head()
	if(!head_organ)
		return null
	return human_look_icon("eyes_glow|[head_organ.eye_icon_location]|[head_organ.eye_icon]|[head_organ.transparent]|[looks.eyes_glow]", PROC_REF(build_eyes_glow_look), head_organ.eye_icon_location, head_organ.eye_icon, head_organ.transparent, looks.eyes_glow)

/// The eyes in `tint` on the body, for a body that draws none. A cache builder (eyes_look()).
/mob/living/carbon/human/proc/build_eyes_look(location /*: /file */, state as text, tint as text, transparent as num, flags as num) as /image
	return human_layer_image(location, state, alpha = transparent ? 180 : 255, color = human_tint(tint, ICON_ADD), flags = flags)

/// The glowing eyes: the head's eye sprite on the emissive plane at `level`. A cache builder (eyes_glow_look()).
/mob/living/carbon/human/proc/build_eyes_glow_look(location /*: /icon */, state as text, transparent as num, level as num) as /list /*returns: list(/mutable_appearance|null)*/
	. = list()
	. += emissive_appearance(location, state, EMISSIVE_MOB_LAYER, glow_level_alpha(transparent ? level * 180 / 255 : level), KEEP_APART)

/mob/living/carbon/human/proc/modifier_look() as /list /*returns: list(/image)*/
	return body_effect_overlays()

/mob/living/carbon/human/proc/fire_look() as /image
	if(!stat_value(src, STAT_ON_FIRE))
		return null
	return human_layer_image('icons/mob/OnFire.dmi', get_fire_icon_state(), BODY_LAYER + FIRE_LAYER)

/// Standing in water (or the stardog's fur): the legs are drawn sunk in it.
/mob/living/carbon/human/proc/water_look() as /image
	if(lying || !water_depth)
		return null
	if(water_depth == WATER_DEPTH_FUR)
		return human_layer_image('icons/turf/fur.dmi', "submerged", BODY_LAYER + MOB_WATER_LAYER, color = water_color)
	return human_layer_image('icons/mob/submerged.dmi', "human_swimming_[water_depth]", BODY_LAYER + MOB_WATER_LAYER, color = water_color)

// ---- the tail, wings and bellies ----

/// The facings in which the tail sits under the clothing (TAIL_LOWER_LAYER): south, east and west unless the tail sprite names others.
/// Facing the rest it hangs over the uniform (TAIL_UPPER_LAYER), over the back of the pants; a taur's is then over the wings too (TAIL_OVER_WING_LAYER).
/mob/living/carbon/human/proc/tail_lower_dirs() as /list /*returns: list(num)*/
	return tail_style ? tail_style.lower_layer_dirs : list(SOUTH, EAST, WEST)

/// The layer the tail shows on while facing as the human does now.
/mob/living/carbon/human/proc/get_tail_layer() as num
	return (dir in tail_lower_dirs()) ? TAIL_LOWER_LAYER : TAIL_UPPER_LAYER

/// The tail: a list of list(layer, image), empty for none. The tail is drawn twice, once on each tail layer, each copy keeping only the frames of
/// the facings it shows in (tail_part()): BYOND picks the frame for the dir, so turning round needs no redraw (the draw reads no dir).
/mob/living/carbon/human/proc/tail_look(datum/look/look) as /list /*returns: list(tuple(num, /image|null|list(/mutable_appearance)))*/
	. = list()
	if(istype(tail_style, /datum/sprite_accessory/tail/invisible))
		return
	if(tail_style?.clip_mask_state)
		var/image/clipped = get_tail_image(BODY_LAYER + (istaurtail(tail_style) ? TAIL_OVER_WING_LAYER : TAIL_UPPER_LAYER), null, look) // one copy over the uniform (and a taur's over the wings): the clip mask handles every facing
		if(clipped)
			. += list(list(TAIL_UPPER_LAYER, clipped))
			. += list(list(ACCESSORY_BLOCKER_LAYER, get_tail_blockers(null, look)))
			. += list(list(ACCESSORY_BLOCKER_LAYER, get_tail_glow(null, look)))
		return
	var/list/lower_dirs /*: list(num) */ = tail_lower_dirs()
	var/list/upper_dirs /*: list(num) */ = GLOB.cardinal - lower_dirs
	for(var/tail_layer in list(TAIL_LOWER_LAYER, TAIL_UPPER_LAYER))
		var/list/dirs /*: list(num) */ = tail_layer == TAIL_LOWER_LAYER ? lower_dirs : upper_dirs
		if(!length(dirs))
			continue
		// A taur's lower body stands in front of the wings when it shows over the body (facing north); the copy under the body stays under it.
		var/image/tail_image = get_tail_image(BODY_LAYER + ((tail_layer == TAIL_UPPER_LAYER && istaurtail(tail_style)) ? TAIL_OVER_WING_LAYER : tail_layer), dirs, look)
		if(tail_image)
			. += list(list(tail_layer, tail_image))
			. += list(list(ACCESSORY_BLOCKER_LAYER, get_tail_blockers(dirs, look)))
			. += list(list(ACCESSORY_BLOCKER_LAYER, get_tail_glow(dirs, look)))
	if(length(.))
		return
	var/species_tail = species.get_tail(src) // Species tail icon_state prefix.
	var/obj/item/suit = get_equipped_item(SLOT_ID_SUIT)
	if(!species_tail || (suit && (worn_of(suit).hides & HIDETAIL)))
		return
	var/obj/item/organ/external/chest = limb_tagged(BP_TORSO)
	var/state = "[species_tail]_s"
	if(species.get_tail_animation(src))
		state = (stat == DEAD) ? "[species_tail]_static" : (tail_anim_state || "[species_tail]_idle[tail_idle_variant()]")
	var/hair_state = species.get_tail_hair(src)
	var/mode = species.color_mult ? ICON_MULTIPLY : ICON_ADD
	var/alpha = chest?.transparent ? 180 : 255
	for(var/tail_layer in list(TAIL_LOWER_LAYER, TAIL_UPPER_LAYER))
		var/list/dirs /*: list(num) */ = tail_layer == TAIL_LOWER_LAYER ? lower_dirs : upper_dirs
		if(!length(dirs))
			continue
		var/baked = tail_bake_token(dirs, species_tail_specs(state, hair_state), look)
		. += list(list(tail_layer, human_look_icon("tail_species|[species.get_race_key(src)]|[state]|[hair_state]|[species_tail]|[looks.skin_color]|[looks.hair_color]|[mode]|[alpha]|[tail_layer]|[jointext(dirs, ",")]|[baked]", PROC_REF(build_species_tail_image), state, hair_state, mode, alpha, tail_layer, dirs)))

/// The sheet the species' own tail is drawn from.
/mob/living/carbon/human/proc/species_tail_file() /*returns: /file|/icon*/
	var/tail_file = species.get_tail_animation(src)
	if(!tail_file && species.icobase_tail)
		tail_file = species.icobase // Allow override of file for non-animated tails
	return tail_file || 'icons/effects/species.dmi'

/// The sheets and states the species tail in `state` is drawn from: list(list(file, state)), the tail itself and its hair overlay.
/mob/living/carbon/human/proc/species_tail_specs(state as text, hair_state as text) as /list /*returns: list(tuple(/file|/icon, text))*/
	. = list(list(species_tail_file(), state))
	if(hair_state)
		. += list(list('icons/effects/species.dmi', "[species.get_tail(src)]_[hair_state]"))

/// The species tail in `state` (tinted like the skin, with its hair overlay in the hair colour), on `tail_layer`, drawn only facing `dirs`. A cache builder (tail_look()).
/mob/living/carbon/human/proc/build_species_tail_image(state as text, hair_state as text, mode as num, alpha as num, tail_layer as num, list/dirs /*: list(num) */) as /image
	var/list/parts /*: list(/image|null) */ = list(tail_part(species_tail_file(), state, dirs, looks.skin_color, mode))
	if(hair_state)
		parts += tail_part('icons/effects/species.dmi', "[species.get_tail(src)]_[hair_state]", dirs, looks.hair_color, mode)
	return human_accessory_image(parts, BODY_LAYER + tail_layer, alpha)

/// One part of a tail: `state` of `file` tinted, drawn only facing `dirs` (every facing when null). A part that shows in some facings only reads a static icon
/// of those frames (the same for every colour of it): baked off the main thread (human_bake.dm), so the part is left out until the bake lands (the cache key of
/// the tail names that: tail_bake_token()), and built the old way (icon_keep_dirs()) if the bake failed.
/mob/living/carbon/human/proc/tail_part(file /*: /file|/icon|text */, state as text, list/dirs /*: list(num) */, colour as text, mode as num) as /image
	if(length(dirs) && length(dirs) < length(GLOB.cardinal))
		var/got = human_bake_get("tail_dirs|[file]|[state]|[jointext(dirs, ",")]") // asked for by the tail's cache key (tail_bake_token())
		if(got == HUMAN_BAKE_FAILED)
			return human_part(human_look_icon("tail_dirs|[file]|[state]|[jointext(dirs, ",")]", PROC_REF(build_tail_dirs), file, state, dirs), "", colour, mode)
		if(!got)
			return null // still baking: the tail is drawn again when it lands
		return human_part(got, HUMAN_BAKE_STATE, colour, mode)
	return human_part(file, state, colour, mode)

/// Where the baked facings of `specs` (list(list(file, state))) stand, one letter each (r ready, f failed, p pending), asking for those not asked yet. Part of
/// the tail's cache key, so the tail is built again when a bake lands. Empty for a tail drawn in every facing.
/mob/living/carbon/human/proc/tail_bake_token(list/dirs /*: list(num) */, list/specs /*: list(tuple(/file|/icon, text)) */, datum/look/look) as text
	. = ""
	if(!length(dirs) || length(dirs) >= length(GLOB.cardinal))
		return
	for(var/list/spec as anything in specs)
		var/got = human_baked(look, "tail_dirs|[spec[1]]|[spec[2]]|[jointext(dirs, ",")]", PROC_REF(tail_dirs_sprite), list(spec[1], spec[2], dirs))
		. += got == HUMAN_BAKE_FAILED ? "f" : (got ? "r" : "p")

/// The synchronous build of a tail part's facings, for a bake that failed.
/mob/living/carbon/human/proc/build_tail_dirs(file /*: /file|/icon */, state as text, list/dirs /*: list(num) */) as /icon
	human_icon_op(2 + length(dirs))
	return icon_keep_dirs(icon(file, state), dirs)

/// `I` (one state, any frames) with only its `dirs` facings drawn, the others blank. An overlay made from it shows only while its holder faces one
/// of `dirs`, so a draw that layers a part by facing needs no redraw when the holder turns.
/proc/icon_keep_dirs(icon/I, list/dirs /*: list(num) */) as /icon
	var/icon/kept = icon('icons/mob/human.dmi', "blank")
	for(var/facing in dirs)
		kept.Insert(icon(I, dir = facing), dir = facing)
	return kept

/// Which of the ten idle loops (`<tail>_idle0` to `<tail>_idle9`, same frames at shifted delays) this human's animated species tail
/// plays until an emote picks another: fixed per mob, so a crowd does not wag in step, and the same on every redraw.
/mob/living/carbon/human/proc/tail_idle_variant() as num
	return hex2num(copytext(md5("\ref[src]"), 1, 3)) % 10

/// A custom or prosthetic tail's image at `layer`, or null.
/// `dirs`: only those facings are drawn (tail_part()); null draws every facing.
/mob/living/carbon/human/proc/get_tail_image(layer = FLOAT_LAYER as num, list/dirs /*: list(num) */ = null, datum/look/look = null) as /image
	var/obj/item/suit = get_equipped_item(SLOT_ID_SUIT)
	if(!tail_style || (suit && (worn_of(suit).hides & HIDETAIL) && !istaurtail(tail_style)) || tail_hidden)
		return null
	var/loaf = tail_style.can_loaf && resting
	var/wag = !!(wagging && tail_style.ani_state)
	return human_look_icon("tail|[tail_style.type]|[loaf]|[wag]|[looks.tail_color]|[looks.tail_color2]|[looks.tail_color3]|[looks.tail_alpha]|[layer]|[dirs ? jointext(dirs, ",") : "all"]|[tail_bake_token(dirs, tail_style_specs(loaf, wag), look)]", PROC_REF(build_tail_image), loaf, wag, layer, dirs)

/// The sheet and states a custom tail is drawn from: list(list(file, state)), the tail and its extra overlays.
/mob/living/carbon/human/proc/tail_style_specs(loaf as num, wag as num) as /list /*returns: list(list(/icon|text))*/
	var/tail_file = loaf ? tail_style.icon_loaf : tail_style.icon
	. = list(list(tail_file, wag ? tail_style.ani_state : tail_style.icon_state))
	if(tail_style.extra_overlay)
		. += list(list(tail_file, wag ? tail_style.extra_overlay_w : tail_style.extra_overlay))
	if(tail_style.extra_overlay2)
		. += list(list(tail_file, wag ? tail_style.extra_overlay2_w : tail_style.extra_overlay2))

/// The tail's parts (the sprite, then the two extra overlays), tinted, drawn only facing `dirs`.
/mob/living/carbon/human/proc/tail_style_parts(loaf as num, wag as num, list/dirs /*: list(num) */) as /list /*returns: list(/image|null)*/
	var/tail_file = loaf ? tail_style.icon_loaf : tail_style.icon
	var/mode = tail_style.color_blend_mode
	var/list/parts /*: list(/image|null) */ = list(tail_part(tail_file, wag ? tail_style.ani_state : tail_style.icon_state, dirs, tail_style.do_colouration ? looks.tail_color : null, mode))
	if(tail_style.extra_overlay)
		parts += tail_part(tail_file, wag ? tail_style.extra_overlay_w : tail_style.extra_overlay, dirs, looks.tail_color2, mode)
	if(tail_style.extra_overlay2)
		parts += tail_part(tail_file, wag ? tail_style.extra_overlay2_w : tail_style.extra_overlay2, dirs, looks.tail_color3, mode)
	return parts

/// The tail as tinted parts (the sprite, then the two extra overlays). A cache builder (get_tail_image()).
/mob/living/carbon/human/proc/build_tail_image(loaf as num, wag as num, layer as num, list/dirs /*: list(num) */) as /image
	var/offset = istaurtail(tail_style) || islongtail(tail_style)
	return human_accessory_image(tail_style_parts(loaf, wag, dirs), layer, looks.tail_alpha, offset ? tail_style.offset_x : 0, offset ? tail_style.offset_y : 0)

/// The emissive blockers of the tail's copy drawn facing `dirs` (a list of the mob's own overlays; empty for a tail that lets light through, or none drawn).
/mob/living/carbon/human/proc/get_tail_blockers(list/dirs /*: list(num) */ = null, datum/look/look = null) as /list /*returns: list(/mutable_appearance)*/
	var/obj/item/suit = get_equipped_item(SLOT_ID_SUIT)
	if(!tail_style?.em_block || (suit && (worn_of(suit).hides & HIDETAIL) && !istaurtail(tail_style)) || tail_hidden)
		return list()
	var/loaf = tail_style.can_loaf && resting
	var/wag = !!(wagging && tail_style.ani_state)
	return human_look_icon("tail_em|[tail_style.type]|[loaf]|[wag]|[dirs ? jointext(dirs, ",") : "all"]|[tail_bake_token(dirs, tail_style_specs(loaf, wag), look)]", PROC_REF(build_tail_blockers), loaf, wag, dirs)

/// A cache builder (get_tail_blockers()): the shape of each part of the tail, where the tail is.
/mob/living/carbon/human/proc/build_tail_blockers(loaf as num, wag as num, list/dirs /*: list(num) */) as /list /*returns: list(/mutable_appearance)*/
	var/offset = istaurtail(tail_style) || islongtail(tail_style)
	return human_accessory_blockers(tail_style_parts(loaf, wag, dirs), offset ? tail_style.offset_x : 0, offset ? tail_style.offset_y : 0)

/// The tail's emissive glow facing `dirs` (a list of the mob's own overlays; empty for a tail that does not glow, or none drawn).
/mob/living/carbon/human/proc/get_tail_glow(list/dirs /*: list(num) */ = null, datum/look/look = null) as /list /*returns: list(/mutable_appearance)*/
	if(!(looks.tail_glow || looks.tail_glow2 || looks.tail_glow3))
		return list()
	var/obj/item/suit = get_equipped_item(SLOT_ID_SUIT)
	if(!tail_style || (suit && (worn_of(suit).hides & HIDETAIL) && !istaurtail(tail_style)) || tail_hidden)
		return list()
	var/loaf = tail_style.can_loaf && resting
	var/wag = !!(wagging && tail_style.ani_state)
	return human_look_icon("tail_glow|[tail_style.type]|[loaf]|[wag]|[looks.tail_glow]|[looks.tail_glow2]|[looks.tail_glow3]|[looks.tail_alpha]|[dirs ? jointext(dirs, ",") : "all"]|[tail_bake_token(dirs, tail_style_specs(loaf, wag), look)]", PROC_REF(build_tail_glow), loaf, wag, dirs)

/// A cache builder (get_tail_glow()): the sprite of the tail and of its two extra overlays at each colour channel's level, faded as the tail is.
/mob/living/carbon/human/proc/build_tail_glow(loaf as num, wag as num, list/dirs /*: list(num) */) as /list /*returns: list(/mutable_appearance)*/
	var/tail_file = loaf ? tail_style.icon_loaf : tail_style.icon
	var/mode = tail_style.color_blend_mode
	var/list/states /*: list(null|text) */ = list(wag ? tail_style.ani_state : tail_style.icon_state, tail_style.extra_overlay ? (wag ? tail_style.extra_overlay_w : tail_style.extra_overlay) : null, tail_style.extra_overlay2 ? (wag ? tail_style.extra_overlay2_w : tail_style.extra_overlay2) : null)
	var/list/glows /*: list(num) */ = list(looks.tail_glow, looks.tail_glow2, looks.tail_glow3)
	var/list/parts /*: list(/image) */ = list()
	var/list/levels /*: list(num) */ = list()
	for(var/i in 1 to length(states))
		if(!states[i] || !glows[i])
			continue
		var/image/part = tail_part(tail_file, states[i], dirs, null, mode)
		if(!part) // the facings are still baking: left out until they land
			continue
		parts += part
		levels += glows[i] * looks.tail_alpha / 255
	var/offset = istaurtail(tail_style) || islongtail(tail_style)
	return human_glow_overlays(parts, levels, offset ? tail_style.offset_x : 0, offset ? tail_style.offset_y : 0)

/// The wings (`under_layer`: the half drawn behind the body, for wings drawn in two halves), or null.
/mob/living/carbon/human/proc/wing_look(under_layer as num) as /image
	var/layer = BODY_LAYER + (under_layer ? WING_LOWER_LAYER : WING_LAYER)
	var/obj/item/suit = get_equipped_item(SLOT_ID_SUIT)
	if(!wing_style || (suit && (worn_of(suit).hides & HIDETAIL)) || wings_hidden)
		return null
	var/flap = flapping && wing_style.ani_state
	return human_look_icon("wing|[wing_style.type]|[under_layer]|[flap]|[looks.wing_color]|[looks.wing_color2]|[looks.wing_color3]|[looks.wing_alpha]|[layer]", PROC_REF(build_wing_image), under_layer, flap, layer)

/// The wings as tinted parts. A cache builder (wing_look()).
/mob/living/carbon/human/proc/build_wing_image(under_layer as num, flap as num, layer as num) as /image
	return human_accessory_image(wing_style_parts(under_layer, flap), layer, looks.wing_alpha, -wing_style.wing_offset, 0)

/// The wings' parts (the sprite, then the two extra overlays), tinted.
/mob/living/carbon/human/proc/wing_style_parts(under_layer as num, flap as num) as /list /*returns: list(/image|null)*/
	var/wing_state = flap ? wing_style.ani_state : wing_style.icon_state
	if(wing_style.multi_dir)
		wing_state += "_[under_layer ? "back" : "front"]"
	var/mode = wing_style.color_blend_mode
	var/list/parts /*: list(/image|null) */ = list(human_part(wing_style.icon, wing_state, wing_style.do_colouration ? looks.wing_color : null, mode))
	if(wing_style.extra_overlay)
		parts += human_part(wing_style.icon, wing_style.extra_overlay, looks.wing_color2, mode)
	if(wing_style.extra_overlay2)
		parts += human_part(wing_style.icon, wing_style.ani_state ? wing_style.extra_overlay2_w : wing_style.extra_overlay2, looks.wing_color3, mode)
	return parts

/// The emissive blockers of the wings (`under_layer`: the half drawn behind the body): a list of the mob's own overlays, empty for wings that let light through or none drawn.
/mob/living/carbon/human/proc/wing_blockers(under_layer as num) as /list /*returns: list(/mutable_appearance)*/
	var/obj/item/suit = get_equipped_item(SLOT_ID_SUIT)
	if(!wing_style?.em_block || (suit && (worn_of(suit).hides & HIDETAIL)) || wings_hidden)
		return list()
	var/flap = flapping && wing_style.ani_state
	return human_look_icon("wing_em|[wing_style.type]|[under_layer]|[flap]|[looks.wing_alpha]", PROC_REF(build_wing_blockers), under_layer, flap)

/// A cache builder (wing_blockers()): the shape of each part of the wings.
/mob/living/carbon/human/proc/build_wing_blockers(under_layer as num, flap as num) as /list /*returns: list(/mutable_appearance)*/
	return human_accessory_blockers(wing_style_parts(under_layer, flap), -wing_style.wing_offset, 0, looks.wing_alpha)

/// The emissive glow of the wings (`under_layer`: the half drawn behind the body): a list of the mob's own overlays, empty for wings that do not glow or none drawn.
/mob/living/carbon/human/proc/wing_glow_look(under_layer as num) as /list /*returns: list(/mutable_appearance)*/
	if(!(looks.wing_glow || looks.wing_glow2 || looks.wing_glow3))
		return list()
	var/obj/item/suit = get_equipped_item(SLOT_ID_SUIT)
	if(!wing_style || (suit && (worn_of(suit).hides & HIDETAIL)) || wings_hidden)
		return list()
	var/flap = flapping && wing_style.ani_state
	return human_look_icon("wing_glow|[wing_style.type]|[under_layer]|[flap]|[looks.wing_glow]|[looks.wing_glow2]|[looks.wing_glow3]|[looks.wing_alpha]", PROC_REF(build_wing_glow), under_layer, flap)

/// A cache builder (wing_glow_look()): the wings' sprite and its two extra overlays at each colour channel's level, faded as the wings are.
/mob/living/carbon/human/proc/build_wing_glow(under_layer as num, flap as num) as /list /*returns: list(/mutable_appearance)*/
	var/wing_state = flap ? wing_style.ani_state : wing_style.icon_state
	if(wing_style.multi_dir)
		wing_state += "_[under_layer ? "back" : "front"]"
	var/list/states /*: list(null|text) */ = list(wing_state, wing_style.extra_overlay, wing_style.extra_overlay2 ? (wing_style.ani_state ? wing_style.extra_overlay2_w : wing_style.extra_overlay2) : null)
	var/list/glows /*: list(num) */ = list(looks.wing_glow, looks.wing_glow2, looks.wing_glow3)
	var/list/parts /*: list(/image|null) */ = list()
	var/list/levels /*: list(num) */ = list()
	for(var/i in 1 to length(states))
		if(!states[i] || !glows[i])
			continue
		parts += human_part(wing_style.icon, states[i])
		levels += glows[i] * looks.wing_alpha / 255
	return human_glow_overlays(parts, levels, -wing_style.wing_offset, 0)

/// The ears overlay: the prosthetic's, or the chosen ears and secondary ears in their colours. The voodoo doll draws the ears from it; the human draws them as layers (ears_parts()).
/mob/living/carbon/human/proc/get_ears_overlay(block_head_hair as num) as /icon
	var/icon/rendered
	if(ear_style && !block_head_hair)
		var/icon/ears_s = new/icon("icon" = initial(ear_style.icon), "icon_state" = initial(ear_style.icon_state))
		if(ear_style.do_colouration)
			ears_s.Blend(src.looks.ears_color, ear_style.color_blend_mode)
		if(ear_style.extra_overlay)
			var/icon/overlay = new/icon("icon" = initial(ear_style.icon), "icon_state" = ear_style.extra_overlay)
			overlay.Blend(src.looks.ears_color2, ear_style.color_blend_mode)
			ears_s.Blend(overlay, ICON_OVERLAY)
		if(ear_style.extra_overlay2) //MORE COLOURS IS BETTERER
			var/icon/overlay = new/icon("icon" = initial(ear_style.icon), "icon_state" = ear_style.extra_overlay2)
			overlay.Blend(src.looks.ears_color3, ear_style.color_blend_mode)
			ears_s.Blend(overlay, ICON_OVERLAY)
		rendered = ears_s
		rendered += rgb(,,,src.looks.ears_alpha)

	if(ear_secondary_style && !block_head_hair)
		var/icon/ears_s = new/icon("icon" = initial(ear_secondary_style.icon), "icon_state" = initial(ear_secondary_style.icon_state))
		if(ear_secondary_style.do_colouration)
			var/color = LAZYACCESS(ear_secondary_colors, 1) || looks.ears_color // unset: the first ear's colour
			if(color)
				ears_s.Blend(color, ear_secondary_style.color_blend_mode)
		if(ear_secondary_style.extra_overlay)
			var/icon/overlay = new/icon("icon" = initial(ear_secondary_style.icon), "icon_state" = ear_secondary_style.extra_overlay)
			var/color = LAZYACCESS(ear_secondary_colors, 2) || looks.ears_color2 // unset: the first ear's colour
			if(color)
				overlay.Blend(color, ear_secondary_style.color_blend_mode)
			ears_s.Blend(overlay, ICON_OVERLAY)
		if(ear_secondary_style.extra_overlay2) //MORE COLOURS IS BETTERER
			var/icon/overlay = new/icon("icon" = initial(ear_secondary_style.icon), "icon_state" = ear_secondary_style.extra_overlay2)
			var/color = LAZYACCESS(ear_secondary_colors, 3) || looks.ears_color3 // unset: the first ear's colour
			if(color)
				overlay.Blend(color, ear_secondary_style.color_blend_mode)
			ears_s.Blend(overlay, ICON_OVERLAY)
		ears_s += rgb(,,,src.looks.ears_alpha2)
		if(!rendered)
			rendered = ears_s
		else
			rendered.Blend(ears_s, ICON_OVERLAY)
	return rendered

/mob/living/carbon/human/proc/vore_belly_look() as /image
	var/obj/item/suit = get_equipped_item(SLOT_ID_SUIT)
	if(suit && (worn_of(suit).hides & HIDETAIL))
		return null
	var/state = "[species.vore_belly_default_variant]Belly[vore_fullness_ex["stomach"]][struggle_anim_stomach ? "" : " idle"]"
	var/colour = vore_prefs.vore_sprite_color["stomach"]
	var/multiply = vore_prefs.vore_sprite_multiply["stomach"]
	return human_look_icon("vore_belly|[state]|[colour]|[multiply]|[overlay_flags()]", PROC_REF(build_vore_belly), 'icons/mob/vore/Bellies.dmi', state, colour, multiply, 0, TRUE, BODY_LAYER + VORE_BELLY_LAYER, overlay_flags())

/mob/living/carbon/human/proc/vore_tail_look() as /image
	if(!tail_style || !istaurtail(tail_style) || !tail_style.vore_tail_sprite_variant)
		return null
	var/vs_fullness = vore_fullness_ex["taur belly"]
	var/loaf_alt = lying && tail_style.belly_variant_when_loaf
	var/fullness_icons = min(tail_style.fullness_icons, vs_fullness)
	var/state = "Taur[tail_style.vore_tail_sprite_variant]-Belly-[fullness_icons][loaf_alt ? " loaf" : (struggle_anim_taur ? "" : " idle")]"
	var/colour = vore_prefs.vore_sprite_color["taur belly"]
	var/multiply = vore_prefs.vore_sprite_multiply["taur belly"]
	return human_look_icon("vore_tail|[tail_style.bellies_icon_path]|[state]|[colour]|[multiply]|[tail_style.em_block]|[overlay_flags()]", PROC_REF(build_vore_belly), tail_style.bellies_icon_path, state, colour, multiply, -16, tail_style.em_block, BODY_LAYER + VORE_TAIL_LAYER, overlay_flags())

/mob/living/carbon/human/proc/build_vore_belly(file /*: /file|/icon */, state as text, colour /*: text|null */, multiply as num, offset_x as num, em_block as num, layer as num, flags as num) as /image
	var/image/belly = human_part(file, state, colour, multiply ? ICON_MULTIPLY : ICON_ADD)
	belly.appearance_flags = flags
	return human_accessory_image(list(belly), layer, 255, offset_x, 0)

/// The emissive blockers of the stomach bellies: a list of the mob's own overlays.
/mob/living/carbon/human/proc/vore_belly_blockers() as /list /*returns: list(/mutable_appearance)*/
	var/obj/item/suit = get_equipped_item(SLOT_ID_SUIT)
	if(suit && (worn_of(suit).hides & HIDETAIL))
		return list()
	var/state = "[species.vore_belly_default_variant]Belly[vore_fullness_ex["stomach"]][struggle_anim_stomach ? "" : " idle"]"
	return human_look_icon("vore_belly_em|[state]", PROC_REF(build_vore_blockers), 'icons/mob/vore/Bellies.dmi', state, 0)

/// The emissive blockers of a taur's belly: a list of the mob's own overlays.
/mob/living/carbon/human/proc/vore_tail_blockers() as /list /*returns: list(/mutable_appearance)*/
	if(!tail_style || !istaurtail(tail_style) || !tail_style.vore_tail_sprite_variant || !tail_style.em_block)
		return list()
	var/vs_fullness = vore_fullness_ex["taur belly"]
	var/loaf_alt = lying && tail_style.belly_variant_when_loaf
	var/fullness_icons = min(tail_style.fullness_icons, vs_fullness)
	var/state = "Taur[tail_style.vore_tail_sprite_variant]-Belly-[fullness_icons][loaf_alt ? " loaf" : (struggle_anim_taur ? "" : " idle")]"
	return human_look_icon("vore_tail_em|[tail_style.bellies_icon_path]|[state]", PROC_REF(build_vore_blockers), tail_style.bellies_icon_path, state, -16)

/// A cache builder (vore_belly_blockers(), vore_tail_blockers()): the shape of the belly sprite `state`.
/mob/living/carbon/human/proc/build_vore_blockers(file /*: /file|/icon */, state as text, offset_x as num) as /list /*returns: list(/mutable_appearance)*/
	return human_accessory_blockers(list(human_part(file, state)), offset_x, 0)

// ---- what is worn and held ----

/// Each worn and held item's layer, into `layers`. `tail_rendered`: a tail is drawn at TAIL_LOWER_LAYER or TAIL_UPPER_LAYER (a taur's clip mask
/// then cuts the suit).
/mob/living/carbon/human/proc/worn_look(list/layers /*: list(/image|list(/image|/mutable_appearance|null)|null) */, datum/look/look, tail_rendered as num) as null
	var/body_type = worn_bodytype()
	var/obj/item/uniform = worn_item(look, SLOT_ID_UNIFORM)
	var/obj/item/suit = worn_item(look, SLOT_ID_SUIT)
	var/obj/item/head = worn_item(look, SLOT_ID_HEAD)
	var/obj/item/mask = worn_item(look, SLOT_ID_MASK)
	var/suit_hides = suit ? worn_of(suit).hides : NONE
	var/head_hides = head ? worn_of(head).hides : NONE
	var/mask_hides = mask ? worn_of(mask).hides : NONE

	// Uniform: a suit that hides the jumpsuit hides it (a hardsuit does not).
	if(uniform && !((suit_hides & HIDEJUMPSUIT) && !istype(suit, /obj/item/clothing/suit/space/rig)))
		var/obj/item/clothing/under/under = uniform
		var/uniform_sprite = (istype(under) && !isnull(under.update_icon_define)) ? under.update_icon_define : INV_W_UNIFORM_DEF_ICON
		var/icon/c_mask = tail_style?.clip_mask
		var/obj/item/clothing/suit/S = suit
		if(c_mask && ((suit_hides & HIDETAIL) || (istype(S) && S.taurized))) // Reasons to not mask: a suit that hides the tail, or a taurized suit.
			c_mask = null
		layers[UNIFORM_LAYER] = uniform.make_worn_icon(wearer = src, body_type = body_type, slot_name = slot_w_uniform_str, default_icon = uniform_sprite, default_layer = UNIFORM_LAYER, clip_mask = c_mask)

	// ID: only when the uniform shows it.
	var/obj/item/id = worn_item(look, SLOT_ID_ID)
	var/obj/item/clothing/under/id_under = uniform
	if(id && istype(id_under) && id_under.displays_id)
		layers[ID_LAYER] = id.make_worn_icon(wearer = src, body_type = body_type, slot_name = slot_wear_id_str, default_icon = INV_WEAR_ID_DEF_ICON, default_layer = ID_LAYER)

	var/obj/item/gloves = worn_item(look, SLOT_ID_GLOVES)
	if(gloves)
		layers[GLOVES_LAYER] = gloves.make_worn_icon(wearer = src, body_type = body_type, slot_name = slot_gloves_str, default_icon = INV_GLOVES_DEF_ICON, default_layer = GLOVES_LAYER)

	var/obj/item/glasses = worn_item(look, SLOT_ID_EYES)
	if(glasses && !hide_glasses)
		var/obj/item/clothing/glasses/our_glasses = glasses
		var/glasses_layer = (istype(our_glasses) && our_glasses.glasses_layer_above) ? GLASSES_LAYER_ALT : GLASSES_LAYER
		layers[glasses_layer] = glasses.make_worn_icon(wearer = src, body_type = body_type, slot_name = slot_glasses_str, default_icon = INV_EYES_DEF_ICON, default_layer = glasses_layer)

	layers[EARS_LAYER] = ears_worn_look(look, head_hides, mask_hides)
	var/list/shoes /*: tuple(num, /image|null) */ = shoes_worn_look(look, body_type, suit_hides, uniform ? worn_of(uniform).hides : NONE)
	layers[SHOES_LAYER] = null
	if(shoes)
		layers[shoes[1]] = shoes[2]

	var/obj/item/suit_storage = worn_item(look, SLOT_ID_SUIT_STORAGE)
	if(suit_storage)
		//Basically has no variety in slot icon choices at all. WHY SPECIES ONLY??
		var/t_state = suit_storage.item_state || suit_storage.icon_state
		layers[SUIT_STORE_LAYER] = human_layer_image(species.suit_storage_icon, t_state, BODY_LAYER + SUIT_STORE_LAYER)

	if(head)
		layers[HEAD_LAYER] = head.make_worn_icon(wearer = src, body_type = body_type, slot_name = slot_head_str, default_icon = INV_HEAD_DEF_ICON, default_layer = HEAD_LAYER)

	var/obj/item/belt = worn_item(look, SLOT_ID_BELT)
	if(belt)
		var/obj/item/storage/belt/ubelt = belt
		var/belt_layer = (istype(ubelt) && ubelt.show_above_suit) ? BELT_LAYER_ALT : BELT_LAYER
		layers[belt_layer] = belt.make_worn_icon(wearer = src, body_type = body_type, slot_name = slot_belt_str, default_icon = INV_BELT_DEF_ICON, default_layer = belt_layer, clip_mask = tail_style?.clip_mask)

	if(suit)
		var/obj/item/clothing/suit/clothing_suit = suit
		var/suit_sprite = (istype(clothing_suit) && !isnull(clothing_suit.update_icon_define)) ? clothing_suit.update_icon_define : INV_SUIT_DEF_ICON
		var/icon/c_mask = null
		if(tail_rendered && tail_style?.clip_mask && !(istype(clothing_suit) && clothing_suit.taurized)) //Clip the lower half of the suit off using the tail's clip mask for taurs since taur bodies aren't hidden.
			c_mask = tail_style.clip_mask
		layers[SUIT_LAYER] = suit.make_worn_icon(wearer = src, body_type = body_type, slot_name = slot_wear_suit_str, default_icon = suit_sprite, default_layer = SUIT_LAYER, clip_mask = c_mask)

	if(mask && !(head_hides & HIDEMASK))
		layers[FACEMASK_LAYER] = mask.make_worn_icon(wearer = src, body_type = body_type, slot_name = slot_wear_mask_str, default_icon = INV_MASK_DEF_ICON, default_layer = FACEMASK_LAYER)

	var/obj/item/back = worn_item(look, SLOT_ID_BACK)
	if(back)
		var/icon/c_mask = tail_style?.clip_mask
		if(c_mask && (istype(back, /obj/item/storage/backpack/saddlebag) || istype(back, /obj/item/storage/backpack/saddlebag_common)))
			c_mask = null
		layers[BACK_LAYER] = back.make_worn_icon(wearer = src, body_type = body_type, slot_name = slot_back_str, default_icon = INV_BACK_DEF_ICON, default_layer = BACK_LAYER, clip_mask = c_mask)

	var/obj/item/cuffs = worn_item(look, SLOT_ID_HANDCUFFED)
	if(cuffs)
		layers[HANDCUFF_LAYER] = cuffs.make_worn_icon(wearer = src, body_type = body_type, slot_name = slot_handcuffed_str, default_icon = INV_HCUFF_DEF_ICON, default_layer = HANDCUFF_LAYER)
	var/obj/item/legcuffs = worn_item(look, SLOT_ID_LEGCUFFED)
	if(legcuffs)
		layers[LEGCUFF_LAYER] = legcuffs.make_worn_icon(wearer = src, body_type = body_type, slot_name = slot_legcuffed_str, default_icon = INV_LCUFF_DEF_ICON, default_layer = LEGCUFF_LAYER)

	var/obj/item/right = worn_item(look, SLOT_ID_HAND_R)
	if(right)
		layers[R_HAND_LAYER] = right.make_worn_icon(wearer = src, body_type = body_type, inhands = TRUE, slot_name = slot_r_hand_str, default_icon = INV_R_HAND_DEF_ICON, default_layer = R_HAND_LAYER)
	var/obj/item/left = worn_item(look, SLOT_ID_HAND_L)
	if(left)
		layers[L_HAND_LAYER] = left.make_worn_icon(wearer = src, body_type = body_type, inhands = TRUE, slot_name = slot_l_hand_str, default_icon = INV_L_HAND_DEF_ICON, default_layer = L_HAND_LAYER)

/// The item in `slot`, watched by the draw: its own changes (a visor flipped, a light on, an accessory clipped on) and its look redraw the wearer.
/// An item whose own draw composes the wearer's look (the voodoo doll in a hand) is not followed through its look: each would redraw the other for good.
/mob/living/carbon/human/proc/worn_item(datum/look/look, slot as text) as /obj/item
	var/obj/item/I = get_equipped_item(slot)
	if(I && look)
		look.watch_worn(I)
		look.watch_look_unless_composing(I, src)
	return I

/// Both ears' items, unless the head or mask blocks the ears or headsets are hidden.
/mob/living/carbon/human/proc/ears_worn_look(datum/look/look, head_hides as num, mask_hides as num) as /list /*returns: list(/image|null)*/
	if((head_hides | mask_hides) & (BLOCKHAIR | BLOCKHEADHAIR))
		return null //Ears are blocked (by hair being blocked, overloaded)
	. = list()
	for(var/slot in list(SLOT_ID_EAR_L, SLOT_ID_EAR_R))
		var/obj/item/ear = worn_item(look, slot)
		if(!ear || (hide_headset && istype(ear, /obj/item/radio/headset)))
			continue
		. += ear.make_worn_icon(wearer = src, body_type = species.get_bodytype(src), slot_name = (slot == SLOT_ID_EAR_L ? slot_l_ear_str : slot_r_ear_str), default_icon = INV_EARS_DEF_ICON, default_layer = EARS_LAYER)

/// The shoes as list(layer, image), or null: hidden by a suit or uniform that hides shoes, or by a tail that hides the feet.
/mob/living/carbon/human/proc/shoes_worn_look(datum/look/look, body_type as text, suit_hides as num, uniform_hides as num) as /list /*returns: tuple(num, /image|null)*/
	var/obj/item/shoe_item = worn_item(look, SLOT_ID_SHOES)
	if(!shoe_item || (suit_hides & HIDESHOES) || (uniform_hides & HIDESHOES))
		return null //Either nothing to draw, or it'd be hidden.
	for(var/f in list(BP_L_FOOT, BP_R_FOOT))
		var/obj/item/organ/external/foot/foot = limb_tagged(f)
		if(istype(foot) && limb_hidden(foot, clothing_only = TRUE)) //If either foot is hidden by the tail, don't render footwear.
			return null
	var/obj/item/clothing/shoes/shoe = shoe_item
	var/shoe_sprite = (istype(shoe) && !isnull(shoe.update_icon_define)) ? shoe.update_icon_define : INV_FEET_DEF_ICON
	var/shoe_layer = (istype(shoe) && shoe.shoes_under_pants == 1) ? SHOES_LAYER_ALT : SHOES_LAYER
	return list(shoe_layer, shoe_item.make_worn_icon(wearer = src, body_type = body_type, slot_name = slot_shoes_str, default_icon = shoe_sprite, default_layer = shoe_layer))

/// The bodytype worn sprites are drawn for.
/mob/living/carbon/human/proc/worn_bodytype() as text
	return species.get_bodytype(src)

/// How deep the mob stands in water and the water's colour, kept as tracked state: the turfs, buckles and vehicles that change it call
/// refresh_submersion() (it was update_water(), which redrew the overlay by hand). A hovering, flying, buckled or incorporeal mob, or one on a
/// catwalk, is not in the water.
/mob/living
	var/water_depth = 0 //: num|text
	var/water_color //: text|list(num)|null


/mob/living/proc/refresh_submersion() as null
	var/depth /*: num|text */ = 0
	var/colour = null
	if(istype(loc, /turf/simulated/floor/outdoors/fur) && ishuman(src))
		depth = WATER_DEPTH_FUR
		colour = loc.color
	else if(!(buckled_to() || get_hovering(src) || src.flying || is_incorporeal() || locate_within(loc, /obj/structure/catwalk)))
		var/atom/current_location = loc
		if(istype(current_location, /turf/simulated/floor/water))
			var/turf/simulated/floor/water/T = current_location
			depth = T.depth
			colour = T.watercolor || T.color
	set_water_depth(depth)
	set_water_color(colour)
