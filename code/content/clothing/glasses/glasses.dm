///////////////////////////////////////////////////////////////////////
//Glasses
/*
SEE_SELF  // can see self, no matter what
SEE_MOBS  // can see all mobs, no matter what
SEE_OBJS  // can see all objs, no matter what
SEE_TURFS // can see all turfs (and areas), no matter what
SEE_PIXELS// if an object is located on an unlit area, but some of its pixels are
			// in a lit area (via pixel_x,y or smooth movement), can see those pixels
BLIND     // can't see anything
*/
///////////////////////////////////////////////////////////////////////

/obj/item/clothing/glasses
	name = DEVELOPER_WARNING_NAME
	icon = 'icons/inventory/eyes/item.dmi'
	w_class = ITEMSIZE_SMALL
	plane_slots = list(SLOT_ID_EYES)
	var/vision_flags = 0 as num
	var/darkness_view = 0 as num//Base human is 2
	var/see_invisible = -1 as num
	var/prescription = FALSE as num
	var/toggleable = 0 as num
	var/off_state = "degoggles" as text
	var/active = 1 as num
	var/activation_sound = SFX_ITEMS_GOGGLES_CHARGE as text|null
	var/tmp/atom/movable/screen/overlay
	/// The shared global HUD screen these glasses lay over the view (a /datum/global_hud var name), when overlay holds none of its own.
	var/hud_overlay as text|null
	var/list/away_planes /* Holder for disabled planes */ //: list(num)
	resistance_flags = FIRE_PROOF

	sprite_sheets = list(
		SPECIES_TESHARI 	= 'icons/inventory/eyes/mob_teshari.dmi',
		SPECIES_VOX 		= 'icons/inventory/eyes/mob_vox.dmi',
		SPECIES_WEREBEAST 	= 'icons/inventory/eyes/mob_werebeast.dmi',
		SPECIES_TAJARAN 	= 'icons/inventory/eyes/mob_tajaran.dmi',
		SPECIES_UNATHI 		= 'icons/inventory/eyes/mob_unathi.dmi',
		SPECIES_SERGAL 		= 'icons/inventory/eyes/mob_sergal.dmi',
		SPECIES_NEVREAN 	= 'icons/inventory/eyes/mob_nevrean.dmi',
		SPECIES_ZORREN_HIGH	= 'icons/inventory/eyes/mob_fox.dmi',
		SPECIES_ZORREN_FLAT	= 'icons/inventory/eyes/mob_fennec.dmi',
		SPECIES_AKULA 		= 'icons/inventory/eyes/mob_akula.dmi',
		SPECIES_VULPKANIN 	= 'icons/inventory/eyes/mob_vulpkanin.dmi',
		SPECIES_XENOCHIMERA	= 'icons/inventory/eyes/mob_tajaran.dmi'
		)
	var/glasses_layer_above = FALSE as num
	///Var for attack_self chain
	var/specialty_goggles = FALSE as num

/obj/item/clothing/glasses/proc/can_toggle(mob/living/user) as num
	if(!toggleable)
		return FALSE

	// Prevent people from just turning their goggles back on.
	if(!active && (vision_flags & (SEE_TURFS|SEE_OBJS)))
		var/area/A = get_area(src)
		if(A.flag_check(AREA_NO_SPOILERS))
			return FALSE

	return TRUE

/obj/item/clothing/glasses/proc/toggle_active(mob/living/user) as null
	if(active)
		active = FALSE
		set_icon_state(off_state)
		flash_protection = FLASH_PROTECTION_NONE
		tint = TINT_NONE
		away_planes = enables_planes
		enables_planes = null

	else
		active = TRUE
		set_icon_state(initial(icon_state))
		flash_protection = initial(flash_protection)
		tint = initial(tint)
		enables_planes = away_planes
		away_planes = null
	user.update_mob_action_buttons()
	user.recalculate_vis()
	// Tint, flash protection, sight flags and the worn overlay all changed: the sight and HUD reactions read MOB_KEY_VIEW.
	PUBLISH_CHANGE(user, MOB_KEY_VIEW)

CAPABILITIES(/obj/item/clothing/glasses)
	ref_one(nameof(overlay), /atom/movable/screen)
	configure(item_worn(slots = SLOT_EYES))
	configure(item_sounds(drop = SFX_ITEMS_DROP_ACCESSORY, pickup = SFX_ITEMS_PICKUP_ACCESSORY))
	op("glasses_toggle_self", in_hand(), priority(OP_PRIORITY_DEFAULT - 2), label("Glasses toggle self"), then(PROC_REF(glasses_toggle_self)))

/// Old attack_self: toggle the optical matrix. FALSE where the old body returned nothing.
/obj/item/clothing/glasses/proc/glasses_toggle_self(datum/act/op/A) as num
	var/mob/user = A.actor
	if(specialty_goggles)
		return OP_DECLINE
	if(toggleable)
		if(!can_toggle(user))
			to_chat(user, span_warning("You don't seem to be able to toggle \the [src] here."))
		else
			toggle_active(user)
			if(active)
				to_chat(user, span_notice("You activate the optical matrix on the [src]."))
			else
				to_chat(user, span_notice("You deactivate the optical matrix on the [src]."))
	return OP_DECLINE

/obj/item/clothing/glasses/meson
	hud_overlay = "meson"
	name = "optical meson scanner"
	desc = "Used for seeing walls, floors, and stuff through anything."
	icon_state = "meson"
	item_state_slots = list(slot_r_hand_str = "meson", slot_l_hand_str = "meson")
	toggleable = 1
	vision_flags = SEE_TURFS
	enables_planes = list(VIS_FULLBRIGHT, VIS_MESONS)

CAPABILITIES(/obj/item/clothing/glasses/meson)
	configure(item_rules(actions_types = list(/datum/action/item_action/toggle_goggles)))

/obj/item/clothing/glasses/meson/prescription
	name = "prescription mesons"
	desc = "Optical Meson Scanner with prescription lenses."
	prescription = TRUE

/obj/item/clothing/glasses/meson/aviator
	name = "engineering aviators"
	icon_state = "aviator_eng"
	off_state = "aviator"
	item_state_slots = list(slot_r_hand_str = "sunglasses", slot_l_hand_str = "sunglasses")
	activation_sound = SFX_EFFECTS_POP

CAPABILITIES(/obj/item/clothing/glasses/meson/aviator)
	configure(item_rules(actions_types = list(/datum/action/item_action/toggle_hud)))

/obj/item/clothing/glasses/meson/aviator/prescription
	name = "prescription engineering aviators"
	desc = "Engineering Aviators with prescription lenses."
	prescription = TRUE

/obj/item/clothing/glasses/hud/health/aviator
	name = "medical HUD aviators"
	desc = "Modified aviator glasses with a toggled health HUD."
	icon_state = "aviator_med"
	off_state = "aviator"
	toggleable = 1
	activation_sound = SFX_EFFECTS_POP

CAPABILITIES(/obj/item/clothing/glasses/hud/health/aviator)
	configure(item_rules(actions_types = list(/datum/action/item_action/toggle_mode)))

/obj/item/clothing/glasses/hud/health/aviator/prescription
	name = "prescription medical HUD aviators"
	desc = "Modified aviator glasses with a toggled health HUD. Comes with bonus prescription lenses."
	prescription = TRUE

/obj/item/clothing/glasses/science
	hud_overlay = "science"
	name = "Science Goggles"
	desc = "The goggles do nothing!"
	icon_state = "purple"
	item_state_slots = list(slot_r_hand_str = "glasses", slot_l_hand_str = "glasses")
	toggleable = 1

CAPABILITIES(/obj/item/clothing/glasses/science)
	configure(item_rules(actions_types = list(/datum/action/item_action/toggle_goggles)))
	configure(item_worn(flags = AIRTIGHT))

/obj/item/clothing/glasses/goggles
	name = "goggles"
	desc = "Just some plain old goggles."
	icon_state = "plaingoggles"
	item_state_slots = list(slot_r_hand_str = "glasses", slot_l_hand_str = "glasses")

CAPABILITIES(/obj/item/clothing/glasses/goggles)
	configure(item_worn(flags = AIRTIGHT, covers = EYES))

/obj/item/clothing/glasses/night
	hud_overlay = "nvg"
	name = "night vision goggles"
	desc = "You can totally see in the dark now!"
	icon_state = "night"
	item_state_slots = list(slot_r_hand_str = "glasses", slot_l_hand_str = "glasses")
	darkness_view = 7
	toggleable = 1
	off_state = "denight"
	flash_protection = FLASH_PROTECTION_REDUCED
	enables_planes = list(VIS_FULLBRIGHT)

CAPABILITIES(/obj/item/clothing/glasses/night)
	configure(item_rules(actions_types = list(/datum/action/item_action/toggle_goggles)))

/obj/item/clothing/glasses/night/vox
	name = "Alien Optics"
	flags = PHORONGUARD



/obj/item/clothing/glasses/eyepatch
	name = "eyepatch"
	desc = "Yarr."
	icon_state = "eyepatch"
	item_state_slots = list(slot_r_hand_str = "blindfold", slot_l_hand_str = "blindfold")
	var/eye = null as num|null

CAPABILITIES(/obj/item/clothing/glasses/eyepatch)
	configure(item_worn(covers = 0))
	configure(item_sounds(drop = SFX_ITEMS_DROP_GLOVES, pickup = SFX_ITEMS_PICKUP_GLOVES))
	op("eyepatch_switcheye_verb", inputs(hand(), menu(button = "Switch Eyepatch")), answers(INTENT_TOGGLE), priority(OP_PRIORITY_DEFAULT - 4), label("Switch Eyepatch"), when(carried()), then(PROC_REF(eyepatch_switcheye_verb)))

/// Old verb "Switch Eyepatch".
/obj/item/clothing/glasses/eyepatch/proc/eyepatch_switcheye_verb(datum/act/op/A) as null
	var/mob/user = A.actor
	if(!isliving(user)) return
	if(user.stat) return

	eye = !eye
	if(eye)
		set_icon_state("[icon_state]_1")
	else
		set_icon_state(initial(icon_state))

/obj/item/clothing/glasses/eyepatchwhite
	name = "eyepatch"
	desc = "A simple eyepatch made of a strip of cloth tied around the head."
	icon_state = "eyepatch_white"
	item_state_slots = list(slot_r_hand_str = "blindfold", slot_l_hand_str = "blindfold")
	var/eye = null as num|null

CAPABILITIES(/obj/item/clothing/glasses/eyepatchwhite)
	configure(item_worn(covers = 0))
	configure(item_sounds(drop = SFX_ITEMS_DROP_GLOVES, pickup = SFX_ITEMS_PICKUP_GLOVES))
	op("eyepatchwhite_switcheye_verb", inputs(hand(), menu(button = "Switch Eyepatch")), answers(INTENT_TOGGLE), priority(OP_PRIORITY_DEFAULT - 4), label("Switch Eyepatch"), when(carried()), then(PROC_REF(eyepatchwhite_switcheye_verb)))

/// Old verb "Switch Eyepatch".
/obj/item/clothing/glasses/eyepatchwhite/proc/eyepatchwhite_switcheye_verb(datum/act/op/A) as null
	var/mob/user = A.actor
	if(!isliving(user)) return
	if(user.stat) return

	eye = !eye
	if(eye)
		set_icon_state("[icon_state]_1")
	else
		set_icon_state(initial(icon_state))

/obj/item/clothing/glasses/monocle
	name = "monocle"
	desc = "Such a dapper eyepiece!"
	icon_state = "monocle"
	item_state_slots = list(slot_r_hand_str = "headset", slot_l_hand_str = "headset")

CAPABILITIES(/obj/item/clothing/glasses/monocle)
	configure(item_worn(covers = 0))

/obj/item/clothing/glasses/material
	hud_overlay = "material"
	name = "optical material scanner"
	desc = "Very confusing glasses."
	icon_state = "material"
	item_state_slots = list(slot_r_hand_str = "glasses", slot_l_hand_str = "glasses")
	toggleable = 1
	vision_flags = SEE_OBJS
	enables_planes = list(VIS_FULLBRIGHT)

CAPABILITIES(/obj/item/clothing/glasses/material)
	configure(item_rules(actions_types = list(/datum/action/item_action/toggle_goggles)))

/obj/item/clothing/glasses/material/prescription
	name = "prescription optical material scanner"
	prescription = TRUE

/obj/item/clothing/glasses/graviton
	hud_overlay = "material"
	name = "graviton goggles"
	desc = "The secrets of space travel are.. not quite yours."
	icon_state = "grav"
	item_state_slots = list(slot_r_hand_str = "glasses", slot_l_hand_str = "glasses")
	darkness_view = 5
	toggleable = 1
	off_state = "denight"
	vision_flags = SEE_OBJS | SEE_TURFS
	flash_protection = FLASH_PROTECTION_REDUCED
	enables_planes = list(VIS_FULLBRIGHT, VIS_MESONS)

CAPABILITIES(/obj/item/clothing/glasses/graviton)
	configure(item_rules(actions_types = list(/datum/action/item_action/toggle_goggles)))

/obj/item/clothing/glasses/regular
	name = "prescription glasses"
	desc = "Made by Nerd. Co."
	icon_state = "glasses"
	item_state_slots = list(slot_r_hand_str = "glasses", slot_l_hand_str = "glasses")
	prescription = TRUE

CAPABILITIES(/obj/item/clothing/glasses/regular)
	configure(item_worn(covers = 0))

/obj/item/clothing/glasses/regular/scanners
	name = "scanning goggles"
	desc = "A very oddly shaped pair of goggles with bits of wire poking out the sides. A soft humming sound emanates from it."
	icon_state = "uzenwa_sissra_1"

/obj/item/clothing/glasses/regular/hipster
	name = "prescription glasses"
	desc = "Made by Uncool. Co."
	icon_state = "hipster_glasses"

/obj/item/clothing/glasses/threedglasses
	desc = "A long time ago, people used these glasses to makes images from screens threedimensional."
	name = "3D glasses"
	icon_state = "3d"
	item_state_slots = list(slot_r_hand_str = "glasses", slot_l_hand_str = "glasses")

CAPABILITIES(/obj/item/clothing/glasses/threedglasses)
	configure(item_worn(covers = 0))

/obj/item/clothing/glasses/artist
	name = "4-D Glasses"
	desc = "You can see in every dimension, and get four times the amount of headache!"
	icon_state = "artist"
	item_state = "artist_glasses"

/obj/item/clothing/glasses/gglasses
	name = "green glasses"
	desc = "Forest green glasses, like the kind you'd wear when hatching a nasty scheme."
	icon_state = "gglasses"
	item_state_slots = list(slot_r_hand_str = "glasses", slot_l_hand_str = "glasses")

CAPABILITIES(/obj/item/clothing/glasses/gglasses)
	configure(item_worn(covers = 0))

/obj/item/clothing/glasses/regular/rimless
	name = "prescription rimless glasses"
	desc = "Sleek modern glasses with a single sculpted lens."
	icon_state = "glasses_rimless"

/obj/item/clothing/glasses/rimless
	name = "rimless glasses"
	desc = "Sleek modern glasses with a single sculpted lens."
	icon_state = "glasses_rimless"

/obj/item/clothing/glasses/regular/thin
	name = "prescription thin-rimmed glasses"
	desc = "Glasses with frames are so last century."
	icon_state = "glasses_thin"
	prescription = TRUE

/obj/item/clothing/glasses/thin
	name = "thin-rimmed glasses"
	desc = "Glasses with frames are so last century."
	icon_state = "glasses_thin"

/obj/item/clothing/glasses/sunglasses
	name = "sunglasses"
	desc = "Strangely ancient technology used to help provide rudimentary eye cover. Enhanced shielding blocks many flashes."
	icon_state = "sun"
	item_state_slots = list(slot_r_hand_str = "sunglasses", slot_l_hand_str = "sunglasses")
	darkness_view = -1
	flash_protection = FLASH_PROTECTION_MODERATE

/obj/item/clothing/glasses/sunglasses/aviator
	name = "aviators"
	desc = "A pair of designer sunglasses."
	icon_state = "aviator"

/obj/item/clothing/glasses/sunglasses/bigshot
	name = "colored glasses"
	desc = "A pair of glasses with uniquely colored lenses to make you feel like a \[BIG SHOT]."
	icon_state = "salesman"
	var/ar = 0 as num

/obj/item/clothing/glasses/sunglasses/bigshot/examine(mob/user)
	. = ..()
	. += span_notice("Alt-click to toggle modes.")

CAPABILITIES(/obj/item/clothing/glasses/sunglasses/bigshot)
	configure(atom_rules(description_fluff = "A prototype model of the AR glasses which focused on stylization and \
	functionality. The concept never caught on and was replaced with the earlier rendition of \
	the modern AR glasses. These have quite clearly seen better days as the AR function no \
	longer works, the toggle merely obscuring the users vison."))
	op("bigshot_ar_alt", hand(), ungated(), gesture(GESTURE_ALT), label("Toggle AR"), then(PROC_REF(bigshot_ar_alt)))

/// Old click_alt: toggle the AR mode. It never reached the clothing alt-click.
/obj/item/clothing/glasses/sunglasses/bigshot/proc/bigshot_ar_alt(datum/act/op/A) as num
	var/mob/user = A.actor
	if(user.canmove && !user.stat && !user.restrained())
		if(src.ar)
			src.ar = !src.ar
			set_icon_state(initial(icon_state))
			to_chat(user, "You press a small button on \the [src] and deactivate the AR mode.")
		else
			src.ar = !src.ar
			set_icon_state("[initial(icon_state)]_fzz")
			to_chat(user, "You press a small button on \the [src] and activate the AR mode.")
	return TRUE

MATERIAL_MIX(/obj/item/clothing/glasses/welding, list(MAT_STEEL = 1500, MAT_GLASS = 1000))
/obj/item/clothing/glasses/welding
	name = "welding goggles"
	desc = "Protects the eyes from welders, approved by the mad scientist association."
	icon_state = "welding-g"
	item_state_slots = list(slot_r_hand_str = "welding-g", slot_l_hand_str = "welding-g")
	var/up = 0 as num
	flash_protection = FLASH_PROTECTION_MAJOR
	tint = TINT_HEAVY
	specialty_goggles = TRUE

CAPABILITIES(/obj/item/clothing/glasses/welding)
	configure(item_rules(actions_types = list(/datum/action/item_action/flip_welding_goggles)))
	configure(item_worn(flags = AIRTIGHT))
	op("welding_goggles_flip_self", in_hand(), label("Flip"), then(PROC_REF(welding_goggles_flip_self)))
	op("welding_toggle_verb", inputs(hand(), menu(button = "Adjust welding goggles")), answers(INTENT_TOGGLE), priority(OP_PRIORITY_DEFAULT - 4), label("Adjust welding goggles"), when(carried()), then(PROC_REF(welding_toggle_verb_op)))

/// The welding_toggle_verb op: the verb's effect, as the old resolver ran it.
/obj/item/clothing/glasses/welding/proc/welding_toggle_verb_op(datum/act/op/A) as num
	welding_toggle_verb(A.actor, A.held)
	return OP_OK

/// Old attack_self.
/obj/item/clothing/glasses/welding/proc/welding_goggles_flip_self(datum/act/op/A) as null
	var/mob/user = A.actor
	welding_toggle_verb(user)

/// Old verb "Adjust welding goggles".
/obj/item/clothing/glasses/welding/proc/welding_toggle_verb(mob/user, obj/item/held) as null
	if(user.canmove && !user.stat && !user.restrained())
		if(src.up)
			src.up = !src.up
			set_flags_inv(worn_of(src).hides | (HIDEEYES))
			set_body_parts_covered(worn_of(src).covers | (EYES))
			set_icon_state(initial(icon_state))
			flash_protection = initial(flash_protection)
			tint = initial(tint)
			to_chat(user, "You flip \the [src] down to protect your eyes.")
		else
			src.up = !src.up
			set_flags_inv(worn_of(src).hides & (~HIDEEYES))
			set_body_parts_covered(worn_of(src).covers & (~EYES))
			set_icon_state("[initial(icon_state)]up")
			flash_protection = FLASH_PROTECTION_NONE
			tint = TINT_NONE
			to_chat(user, "You push \the [src] up out of your face.")
		user.update_mob_action_buttons()

/obj/item/clothing/glasses/welding/superior
	name = "superior welding goggles"
	desc = "Welding goggles made from more expensive materials, strangely smells like potatoes."
	icon_state = "rwelding-g"
	tint = TINT_MODERATE

/obj/item/clothing/glasses/sunglasses/blindfold
	name = "blindfold"
	desc = "Covers the eyes, preventing sight."
	icon_state = "blindfold"
	item_state_slots = list(slot_r_hand_str = "blindfold", slot_l_hand_str = "blindfold")
	flash_protection = FLASH_PROTECTION_MAJOR
	tint = BLIND

CAPABILITIES(/obj/item/clothing/glasses/sunglasses/blindfold)
	configure(item_worn(covers = EYES))
	configure(item_sounds(drop = SFX_ITEMS_DROP_GLOVES, pickup = SFX_ITEMS_PICKUP_GLOVES))

/obj/item/clothing/glasses/sunglasses/blindfold/whiteblindfold
	name = "white blindfold"
	desc = "A white blindfold that covers the eyes, preventing sight."
	icon_state = "blindfoldwhite"

/obj/item/clothing/glasses/sunglasses/thinblindfold
	name = "thin white blindfold"
	desc = "A thin blindfold to help protect sensitive eyes while still allowing some sight"
	icon_state = "blindfoldwhite"
	flash_protection = FLASH_PROTECTION_MODERATE //not as thick, only offers some protection
	tint = TINT_HEAVY

CAPABILITIES(/obj/item/clothing/glasses/sunglasses/thinblindfold)
	configure(item_worn(covers = EYES))

/obj/item/clothing/glasses/sunglasses/blindfold/tape
	name = "length of tape"
	desc = "It's a robust DIY blindfold!"
	icon = 'icons/obj/bureaucracy.dmi'
	icon_state = "tape_cross"
	item_state_slots = list(slot_r_hand_str = null, slot_l_hand_str = null)
	w_class = ITEMSIZE_TINY

CAPABILITIES(/obj/item/clothing/glasses/sunglasses/blindfold/tape)
	configure(item_worn(covers = EYES))

/obj/item/clothing/glasses/sunglasses/prescription
	name = "prescription sunglasses"
	prescription = TRUE

/obj/item/clothing/glasses/sunglasses/big
	desc = "Strangely ancient technology used to help provide rudimentary eye cover. Larger than average enhanced shielding blocks many flashes."
	icon_state = "bigsunglasses"

/obj/item/clothing/glasses/fakesunglasses //Sunglasses without flash immunity
	name = "stylish sunglasses"
	desc = "A pair of designer sunglasses. Doesn't seem like it'll block flashes."
	icon_state = "sun"
	item_state_slots = list(slot_r_hand_str = "sunglasses", slot_l_hand_str = "sunglasses")

/obj/item/clothing/glasses/fakesunglasses/aviator
	name = "stylish aviators"
	desc = "A pair of designer sunglasses. Doesn't seem like it'll block flashes."
	icon_state = "aviator"

/obj/item/clothing/glasses/sunglasses/sechud
	name = "\improper HUD sunglasses"
	desc = "Sunglasses with a HUD."
	icon_state = "sunSecHud"
	enables_planes = list(VIS_CH_ID,VIS_CH_WANTED,VIS_CH_IMPTRACK,VIS_CH_IMPLOYAL,VIS_CH_IMPCHEM)

/obj/item/clothing/glasses/sunglasses/sechud/tactical
	name = "tactical HUD"
	desc = "Flash-resistant goggles with inbuilt combat and security information."
	icon_state = "swatgoggles"

CAPABILITIES(/obj/item/clothing/glasses/sunglasses/sechud/tactical)
	configure(item_worn(flags = AIRTIGHT, covers = EYES))

/obj/item/clothing/glasses/sunglasses/sechud/aviator
	name = "security HUD aviators"
	desc = "Modified aviator glasses that can be switch between HUD and flash protection modes."
	icon_state = "aviator_sec"
	off_state = "aviator"
	var/on = 1 as num
	toggleable = 1
	activation_sound = SFX_EFFECTS_POP
	specialty_goggles = TRUE

CAPABILITIES(/obj/item/clothing/glasses/sunglasses/sechud/aviator)
	configure(item_rules(actions_types = list(/datum/action/item_action/toggle_mode)))
	op("aviator_mode_self", in_hand(), label("Switch mode"), then(PROC_REF(aviator_mode_self)))


/// Old attack_self.
/obj/item/clothing/glasses/sunglasses/sechud/aviator/proc/aviator_mode_self(datum/act/op/A) as null
	var/mob/user = A.actor
	if(toggleable && !user.incapacitated())
		set_on(!on)
		if(on)
			flash_protection = FLASH_PROTECTION_NONE
			enables_planes = away_planes
			away_planes = null
			to_chat(user, "You switch the [src] to HUD mode.")
		else
			flash_protection = initial(flash_protection)
			away_planes = enables_planes
			enables_planes = null
			to_chat(user, "You switch \the [src] to flash protection mode.")
		user << sound(get_sfx(activation_sound))
		user.recalculate_vis()
		user.update_mob_action_buttons()

/obj/item/clothing/glasses/sunglasses/sechud/aviator/draw(datum/look/look)
	..()
	if(on)
		look.state(initial(icon_state))
	else
		look.state(off_state)

/obj/item/clothing/glasses/sunglasses/sechud/aviator/prescription
	name = "prescription security HUD aviators"
	desc = "Modified aviator glasses that can be switch between HUD and flash protection modes. Comes with bonus prescription lenses."
	prescription = TRUE

/obj/item/clothing/glasses/sunglasses/medhud
	name = "\improper HUD sunglasses"
	desc = "Sunglasses with a HUD."
	icon_state = "sunMedHud"
	enables_planes = list(VIS_CH_STATUS,VIS_CH_HEALTH)

/obj/item/clothing/glasses/thermal
	hud_overlay = "thermal"
	name = "optical thermal scanner"
	desc = "Thermals in the shape of glasses."
	icon_state = "thermal"
	item_state_slots = list(slot_r_hand_str = "glasses", slot_l_hand_str = "glasses")
	toggleable = 1
	vision_flags = SEE_MOBS
	enables_planes = list(VIS_FULLBRIGHT, VIS_CLOAKED)
	flash_protection = FLASH_PROTECTION_REDUCED

CAPABILITIES(/obj/item/clothing/glasses/thermal)
	configure(item_rules(actions_types = list(/datum/action/item_action/toggle_goggles)))
	on_notice(/datum/notice/hit/emp, then(PROC_REF(thermal_emp_overload)))

/// A pulse overloads the scanner and blinds whoever wears it.
/obj/item/clothing/glasses/thermal/proc/thermal_emp_overload(datum/act/A) as null
	if(ishuman(src.loc))
		var/mob/living/carbon/human/M = src.loc
		to_chat(M, span_red("The Optical Thermal Scanner overloads and blinds you!"))
		if(M.get_equipped_item(SLOT_ID_EYES) == src)
			M.status_at_least(STAT_BLINDED, 3)
			M.status_set(STAT_BLURRY, 5)
			M.status_at_least(STAT_NEARSIGHTED, 2)

/obj/item/clothing/glasses/thermal/syndi	//These are now a traitor item, concealed as mesons.	-Pete
	name = "optical meson scanner"
	desc = "Used for seeing walls, floors, and stuff through anything."
	icon_state = "meson"
	item_state_slots = list(slot_r_hand_str = "meson", slot_l_hand_str = "meson")

/obj/item/clothing/glasses/thermal/plain
	toggleable = 0
	activation_sound = null

CAPABILITIES(/obj/item/clothing/glasses/thermal/plain)
	configure(item_rules(actions_types = list()))

/obj/item/clothing/glasses/thermal/plain/monocle
	name = "thermonocle"
	desc = "A monocle thermal."
	icon_state = "thermoncle"
	item_state_slots = list(slot_r_hand_str = "sunglasses", slot_l_hand_str = "sunglasses")
	toggleable = 1
	flags = NONE //doesn't protect eyes because it's a monocle, duh

CAPABILITIES(/obj/item/clothing/glasses/thermal/plain/monocle)
	configure(item_rules(actions_types = list(/datum/action/item_action/toggle_monocle)))
	configure(item_worn(covers = 0))


/obj/item/clothing/glasses/thermal/plain/eyepatch
	name = "optical thermal eyepatch"
	desc = "An eyepatch with built-in thermal optics"
	icon_state = "eyepatch"
	item_state_slots = list(slot_r_hand_str = "blindfold", slot_l_hand_str = "blindfold")
	toggleable = 1

CAPABILITIES(/obj/item/clothing/glasses/thermal/plain/eyepatch)
	configure(item_rules(actions_types = list(/datum/action/item_action/toggle_eyepatch)))
	configure(item_worn(covers = 0))

/obj/item/clothing/glasses/thermal/plain/jensen
	name = "optical thermal implants"
	desc = "A set of implantable lenses designed to augment your vision"
	icon_state = "thermalimplants"
	item_state_slots = list(slot_r_hand_str = "sunglasses", slot_l_hand_str = "sunglasses")

/obj/item/clothing/glasses/aerogelgoggles
	name = "orange goggles"
	desc = "Teshari designed lightweight goggles."
	icon_state = "orange-g"
	item_state_slots = list(slot_r_hand_str = "glasses", slot_l_hand_str = "glasses")
	var/up = 0 as num
	specialty_goggles = TRUE



CAPABILITIES(/obj/item/clothing/glasses/aerogelgoggles)
	configure(item_rules(actions_types = list(/datum/action/item_action/adjust_orange_goggles)))
	fits_as(FIT_TESHARI)
	configure(item_worn(flags = AIRTIGHT, covers = EYES))
	op("aerogel_goggles_flip_self", in_hand(), label("Flip"), then(PROC_REF(aerogel_goggles_flip_self)))
	op("aerogelgoggles_toggle_verb", inputs(hand(), menu(button = "Adjust Orange Goggles")), answers(INTENT_TOGGLE), priority(OP_PRIORITY_DEFAULT - 4), label("Adjust Orange Goggles"), when(carried()), then(PROC_REF(aerogelgoggles_toggle_verb_op)))

/// The aerogelgoggles_toggle_verb op: the verb's effect, as the old resolver ran it.
/obj/item/clothing/glasses/aerogelgoggles/proc/aerogelgoggles_toggle_verb_op(datum/act/op/A) as num
	aerogelgoggles_toggle_verb(A.actor, A.held)
	return OP_OK

/// Old attack_self.
/obj/item/clothing/glasses/aerogelgoggles/proc/aerogel_goggles_flip_self(datum/act/op/A) as null
	var/mob/user = A.actor
	aerogelgoggles_toggle_verb(user)

/// Old verb "Adjust Orange Goggles".
/obj/item/clothing/glasses/aerogelgoggles/proc/aerogelgoggles_toggle_verb(mob/user, obj/item/held) as null
	if(user.canmove && !user.stat && !user.restrained())
		if(src.up)
			src.up = !src.up
			set_flags_inv(worn_of(src).hides | (HIDEEYES))
			set_body_parts_covered(worn_of(src).covers | (EYES))
			set_icon_state(initial(icon_state))
			to_chat(user, "You flip \the [src] down to protect your eyes.")
		else
			src.up = !src.up
			set_flags_inv(worn_of(src).hides & (~HIDEEYES))
			set_body_parts_covered(worn_of(src).covers & (~EYES))
			set_icon_state("[initial(icon_state)]up")
			to_chat(user, "You push \the [src] up from in front of your eyes.")
		user.update_mob_action_buttons()

/obj/item/clothing/glasses/proc/prescribe(mob/user) as null
	prescription = !prescription

	//Look it's really not that fancy. It's not ACTUALLY unique scrip data.
	if(prescription)
		name = "[initial(name)] (pr)"
		act_message(user, src, others = "%U% replaces the lenses in %T% with a new prescription.")
	else
		name = "[initial(name)]"
		act_message(user, src, others = "%U% replaces the prescription lenses in %T% with generics.")

	play_sfx(src, SFX_ITEMS_SCREWDRIVER)

//Prescription kit
/obj/item/glasses_kit
	name = "prescription glasses kit"
	desc = "A kit containing all the needed tools and parts to develop and apply a prescription for someone."
	icon = 'icons/obj/device.dmi'
	icon_state = "modkit"
	var/scrip_loaded = 0 as num


// Five seconds with the kit on someone's eyes (it builds a prescription) or on a pair of glasses (it applies it). Used on yourself it does nothing.
CAPABILITIES(/obj/item/glasses_kit)
	op("prescribe", at_target(/obj/item/clothing/glasses), priority(OP_PRIORITY_PART), answers(INTENT_USE, INTENT_ATTACK), label("Apply prescription"),
		needs(req_adjacent(), req_is(nameof(scrip_loaded), 1, because = MSG(glasses_kit/no_prescription))), wait(5 SECONDS), then(PROC_REF(prescribed)))
	op("measure", at_target(/mob/living/carbon/human), priority(OP_PRIORITY_PART), answers(INTENT_USE, INTENT_ATTACK), label("Measure eyes"),
		needs(req_adjacent(), req(PROC_REF(not_the_user), because = MSG(glasses_kit/on_self))), starts(PROC_REF(measuring_started)), wait(5 SECONDS), then(PROC_REF(measured)))

MSG_DEF_SELF(glasses_kit/on_self, span_warning("You can't use this on yourself. Get someone to help you."))
MSG_DEF_SELF(glasses_kit/no_prescription, span_warning("You need to build a prescription from someone first! Use the kit on someone."))
MSG_DEF_SELF(glasses_kit/eyes_covered, span_warning("The person's eyes can't be covered!"))

/// Null-or-reason requirement callback: null allows, a reason refuses.
/obj/item/glasses_kit/proc/not_the_user(datum/act/op/A) /*returns: path*/
	return (A.target != A.actor) ? null : MSG(req_failed)

/// The measuring is refused (and nothing starts) while the person's eyes are covered; otherwise the person and the room are told.
/obj/item/glasses_kit/proc/measuring_started(datum/act/op/A) /*returns: path*/
	var/mob/living/carbon/human/T = A.target
	if(T.get_equipped_item(SLOT_ID_EYES) || (T.get_equipped_item(SLOT_ID_HEAD) && worn_of(T.get_equipped_item(SLOT_ID_HEAD)).hides & HIDEEYES))
		return /datum/msg/glasses_kit/eyes_covered
	act_message(T, A.actor, MSG_SELF("%T% begins measuring your eyes. Hold still!"), MSG_OTHERS("%T% begins making measurements for prescription lenses for [T]."))

/obj/item/glasses_kit/proc/prescribed(datum/act/op/A) as num
	var/obj/item/clothing/glasses/G = A.target
	if(!scrip_loaded)
		return OP_REFUSED
	G.prescribe(A.actor)
	set_scrip_loaded(0)
	return OP_OK

/obj/item/glasses_kit/proc/measured(datum/act/op/A) as num
	var/mob/living/carbon/human/T = A.target
	T.flash_eyes()
	set_scrip_loaded(1)
	act_message(T, null, MSG_SELF(span_warning("Gah, that's bright!")), MSG_OTHERS("[A.actor] finishes making prescription lenses for %U%."))
	return OP_OK

/obj/item/clothing/glasses/sunglasses/sechud/tactical

/obj/item/clothing/glasses/graviton/medgravpatch
	name = "medical graviton eyepatch"
	desc = "A graviton eyepatch with a medical overlay."
	icon_state = "medgravpatch"
	item_state_slots = list(slot_r_hand_str = "blindfold", slot_l_hand_str = "blindfold")
	off_state = "eyepatch"
	enables_planes = list(VIS_CH_STATUS,VIS_CH_HEALTH,VIS_FULLBRIGHT,VIS_MESONS)

CAPABILITIES(/obj/item/clothing/glasses/graviton/medgravpatch)
	configure(item_rules(actions_types = list(/datum/action/item_action/toggle_eyepatch)))

/obj/item/clothing/glasses/sunglasses/sechud/tactical_sec_vis
	name = "tactical AR visor"
	desc = "Special AR visor designed for security teams, protects your eyes and provides useful data. The red lights provide extra style and intimidation."
	icon_state = "tacsecvis1"
	enables_planes = list(VIS_CH_ID,VIS_CH_HEALTH_VR,VIS_CH_WANTED,VIS_CH_IMPTRACK,VIS_CH_IMPLOYAL,VIS_CH_IMPCHEM,VIS_AUGMENTED)
	flash_protection = FLASH_PROTECTION_MODERATE
	var/list/tac_sec_vis_anim //: list(text = /image)

/// The tac_sec_vis_anim table, one per type (per_type()).
/obj/item/clothing/glasses/sunglasses/sechud/tactical_sec_vis/proc/build_tac_sec_vis_anim() as /list /*returns: list(text = /image)*/
	. = list(
		"Scanning pattern 1" = image(icon = src.icon, icon_state = "tacsecvis1"),
		"Scanning pattern 2" = image(icon = src.icon, icon_state = "tacsecvis2"),
		"Scanning pattern 3" = image(icon = src.icon, icon_state = "tacsecvis3"),
		"Scanning pattern 4" = image(icon = src.icon, icon_state = "tacsecvis4"),
		)

CAPABILITIES(/obj/item/clothing/glasses/sunglasses/sechud/tactical_sec_vis)
	configure(item_rules(actions_types = list(/datum/action/item_action/hands_free/change_scanning_pattern)))
	configure(item_worn(flags = AIRTIGHT, covers = EYES))
	per_type(nameof(tac_sec_vis_anim), PROC_REF(build_tac_sec_vis_anim))
	op("tactical_sec_vis_pattern_self", in_hand(), priority(OP_PRIORITY_DEFAULT - 1), label("Scanning pattern"), asks(/datum/prompt/choice, fields = list("choices" = computed(PROC_REF(tactical_sec_vis_choices)), "radius" = 36, "radial" = TRUE, "autopick_single_option" = TRUE, "timeout" = 0), step = "pattern"), then(PROC_REF(tactical_sec_vis_pattern_self)))

/obj/item/clothing/glasses/sunglasses/sechud/tactical_sec_vis/proc/tactical_sec_vis_choices(datum/act/op/A) as /list /*returns: list(text = /image)*/
	return tac_sec_vis_anim

/// Old attack_self: the glasses toggle (the old ..()), then the chosen scanning pattern.
/obj/item/clothing/glasses/sunglasses/sechud/tactical_sec_vis/proc/tactical_sec_vis_pattern_self(datum/act/op/A) as null
	var/mob/user = A.actor
	glasses_toggle_self(A)
	if(!istype(user) || user.incapacitated())
		return

	var/choice = A.step_value("pattern")
	var/static/list/options /*: list(text = text) */ = list("Scanning pattern 1" = "tacsecvis1", "Scanning pattern 2" = "tacsecvis2", "Scanning pattern 3" = "tacsecvis3","Scanning pattern 4" ="tacsecvis4")
	if(choice && options[choice] && !user.incapacitated() && in_range(user, src))
		set_icon_state(options[choice])
		user.update_mob_action_buttons()
		to_chat(user, span_notice("Your [src] now displays [choice] ."))

/*---Tajaran-specific Eyewear---*/

/obj/item/clothing/glasses/tajblind
	name = "embroidered veil"
	desc = "An Tajaran made veil that allows the user to see while obscuring their eyes."
	icon_state = "tajblind"
	item_state = "tajblind"
	prescription = TRUE
	glasses_layer_above = TRUE

CAPABILITIES(/obj/item/clothing/glasses/tajblind)
	configure(item_worn(covers = EYES))

/obj/item/clothing/glasses/hud/health/tajblind
	name = "lightweight veil"
	desc = "An Tajaran made veil that allows the user to see while obscuring their eyes. This one has an installed medical HUD."
	icon_state = "tajblind_med"
	item_state = "tajblind_med"

CAPABILITIES(/obj/item/clothing/glasses/hud/health/tajblind)
	configure(item_worn(covers = EYES))

/obj/item/clothing/glasses/sunglasses/sechud/tajblind
	name = "sleek veil"
	desc = "An Tajaran made veil that allows the user to see while obscuring their eyes. This one has an in-built security HUD."
	icon_state = "tajblind_sec"
	item_state = "tajblind_sec"
	prescription = TRUE

CAPABILITIES(/obj/item/clothing/glasses/sunglasses/sechud/tajblind)
	configure(item_worn(covers = EYES))

/obj/item/clothing/glasses/meson/prescription/tajblind
	name = "industrial veil"
	desc = "An Tajaran made veil that allows the user to see while obscuring their eyes. This one has installed mesons."
	icon_state = "tajblind_meson"
	item_state = "tajblind_meson"
	off_state = "tajblind"

CAPABILITIES(/obj/item/clothing/glasses/meson/prescription/tajblind)
	configure(item_worn(covers = EYES))

/obj/item/clothing/glasses/material/prescription/tajblind
	name = "mining veil"
	desc = "An Tajaran made veil that allows the user to see while obscuring their eyes. This one has an installed material scanner."
	icon_state = "tajblind_meson"
	item_state = "tajblind_meson"
	off_state = "tajblind"

CAPABILITIES(/obj/item/clothing/glasses/material/prescription/tajblind)
	configure(item_worn(covers = EYES))

/obj/item/clothing/glasses/omnihud/visor/tesh
	name = "AR V-visor"
	desc = "A modified VZR-AR visor refitted for Teshari."
	icon_state = "AR_visor_tesh"
	item_state = "AR_visor_tesh"
	sprite_sheets = list(SPECIES_TESHARI = 'icons/inventory/eyes/mob_teshari.dmi')

/obj/item/clothing/glasses/darksight
	name = "voidviewer goggles"
	desc = "Cryptic goggles designed for seeing beyond the veil of normality."
	icon_state = "darksight"
	item_state = "darksight"


	toggleable = 1
	see_invisible = INVISIBILITY_SHADEKIN

CAPABILITIES(/obj/item/clothing/glasses/darksight)
	configure(item_rules(actions_types = list(/datum/action/item_action/toggle_goggles)))

//No hybridizing shadekinsight. Having it as an adminspawn is ok, but it should be specific
/obj/item/clothing/glasses/meson/darksight
	name = "optical meson scanner"
	desc = "Used for seeing walls, floors, and stuff through anything."
	icon_state = "meson"
	item_state_slots = list(slot_r_hand_str = "meson", slot_l_hand_str = "meson")
	toggleable = 1
	vision_flags = SEE_TURFS
	enables_planes = list(VIS_FULLBRIGHT, VIS_MESONS)
	see_invisible = INVISIBILITY_SHADEKIN

CAPABILITIES(/obj/item/clothing/glasses/meson/darksight)
	configure(item_rules(actions_types = list(/datum/action/item_action/toggle_goggles)))

/// the overlay this refers to (a relation view: null once it is deleted).
/obj/item/clothing/glasses/proc/overlay() as /atom/movable/screen
	if(overlay)
		return overlay
	return hud_overlay ? GLOB.global_hud.get_var_by_name(hud_overlay) : null

CAPABILITIES(/obj/item/clothing/glasses/night/vox)
	fits_as(FIT_VOX)
