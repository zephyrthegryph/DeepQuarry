/datum/sprite_accessory/marking/ch/anthrovirus_ra
	name = "Anthro Virus (Right Arm)"
	category = MARKING_CATEGORY_ARMS
	icon_state = "anthrovirus"
	color_blend_mode = ICON_MULTIPLY
	body_parts = list(BP_R_ARM,BP_R_HAND)
	hide_body_parts = list(BP_R_ARM,BP_R_HAND)

/datum/sprite_accessory/marking/ch/anthrovirus_la
	name = "Anthro Virus (Left Arm)"
	category = MARKING_CATEGORY_ARMS
	icon_state = "anthrovirus"
	color_blend_mode = ICON_MULTIPLY
	body_parts = list(BP_L_ARM,BP_L_HAND)
	hide_body_parts = list(BP_L_ARM,BP_L_HAND)

/datum/sprite_accessory/marking/ch/anthrovirus_rl
	name = "Anthro Virus (Right Leg)"
	category = MARKING_CATEGORY_LEGS
	icon_state = "anthrovirus"
	color_blend_mode = ICON_MULTIPLY
	body_parts = list(BP_R_LEG)
	hide_body_parts = list(BP_R_LEG)

/datum/sprite_accessory/marking/ch/anthrovirus_ll
	name = "Anthro Virus (Left Leg)"
	category = MARKING_CATEGORY_LEGS
	icon_state = "anthrovirus"
	color_blend_mode = ICON_MULTIPLY
	body_parts = list(BP_L_LEG)
	hide_body_parts = list(BP_L_LEG)

/datum/sprite_accessory/marking/ch/anthrovirus_rf
	name = "Anthro Virus (Right Foot)"
	category = MARKING_CATEGORY_LEGS
	icon_state = "anthrovirus"
	color_blend_mode = ICON_MULTIPLY
	body_parts = list(BP_R_FOOT)
	hide_body_parts = list(BP_R_FOOT)

/datum/sprite_accessory/marking/ch/anthrovirus_lf
	name = "Anthro Virus (Left Foot)"
	category = MARKING_CATEGORY_LEGS
	icon_state = "anthrovirus"
	color_blend_mode = ICON_MULTIPLY
	body_parts = list(BP_L_FOOT)
	hide_body_parts = list(BP_L_FOOT)

/datum/sprite_accessory/marking/ch/anthrovirus_t
	name = "Anthro Virus (Torso)"
	category = MARKING_CATEGORY_TORSO
	icon_state = "anthrovirus"
	color_blend_mode = ICON_MULTIPLY
	body_parts = list(BP_TORSO,BP_GROIN)
	hide_body_parts = list(BP_TORSO,BP_GROIN)

/datum/sprite_accessory/marking/ch/anthrovirus_h
	name = "Anthro Virus (Head)"
	category = MARKING_CATEGORY_FACE
	icon_state = "anthrovirus"
	body_parts = list(BP_HEAD)
	color_blend_mode = ICON_MULTIPLY
	hide_body_parts	= list(BP_HEAD)

/datum/sprite_accessory/marking/ch/virus_ra
	name = "Bacteriophage (Right Arm)"
	category = MARKING_CATEGORY_ARMS
	icon_state = "virus"
	color_blend_mode = ICON_MULTIPLY
	body_parts = list(BP_R_ARM,BP_R_HAND)
	hide_body_parts = list(BP_R_ARM,BP_R_HAND)

/datum/sprite_accessory/marking/ch/virus_la
	name = "Bacteriophage (Left Arm)"
	category = MARKING_CATEGORY_ARMS
	icon_state = "virus"
	color_blend_mode = ICON_MULTIPLY
	body_parts = list(BP_L_ARM,BP_L_HAND)
	hide_body_parts = list(BP_L_ARM,BP_L_HAND)

/datum/sprite_accessory/marking/ch/virus_rl
	name = "Bacteriophage (Right Leg)"
	category = MARKING_CATEGORY_LEGS
	icon_state = "virus"
	color_blend_mode = ICON_MULTIPLY
	body_parts = list(BP_R_LEG,BP_R_FOOT)
	hide_body_parts = list(BP_R_LEG,BP_R_FOOT)

/datum/sprite_accessory/marking/ch/virus_ll
	name = "Bacteriophage (Left Leg)"
	category = MARKING_CATEGORY_LEGS
	icon_state = "virus"
	color_blend_mode = ICON_MULTIPLY
	body_parts = list(BP_L_LEG,BP_L_FOOT)
	hide_body_parts = list(BP_L_LEG,BP_L_FOOT)

/datum/sprite_accessory/marking/ch/virus_t
	name = "Bacteriophage (Torso)"
	category = MARKING_CATEGORY_TORSO
	icon_state = "virus"
	color_blend_mode = ICON_MULTIPLY
	body_parts = list(BP_TORSO)
	hide_body_parts = list(BP_TORSO,BP_GROIN)

/datum/sprite_accessory/marking/ch/virus_g
	name = "Bacteriophage (Groin)"
	category = MARKING_CATEGORY_TORSO
	icon_state = "virusgroin" //this is separate so that the groin region can be hidden by the torso.
	color_blend_mode = ICON_MULTIPLY
	body_parts = list(BP_GROIN)
	//hide_body_parts = list(BP_GROIN) this IS pretty low, even for the groin body part.

/datum/sprite_accessory/marking/ch/virus_h
	name = "Bacteriophage (Head)"
	category = MARKING_CATEGORY_FACE
	icon_state = "virus"
	body_parts = list(BP_HEAD)
	color_blend_mode = ICON_MULTIPLY
	hide_body_parts	= list(BP_HEAD)

/datum/sprite_accessory/marking/ch/tyranid
	name = "Tyranid Body (Use with Armor)"
	category = MARKING_CATEGORY_FULL_BODY
	icon_state = "tyranid"
	color_blend_mode = ICON_MULTIPLY
	hide_body_parts = list(BP_L_FOOT,BP_R_FOOT,BP_L_LEG,BP_R_LEG,BP_L_ARM,BP_R_ARM,BP_L_HAND,BP_R_HAND,BP_GROIN,BP_TORSO,BP_HEAD)
	body_parts = list(BP_L_FOOT,BP_R_FOOT,BP_L_LEG,BP_R_LEG,BP_L_ARM,BP_R_ARM,BP_L_HAND,BP_R_HAND,BP_GROIN,BP_TORSO,BP_HEAD)

/datum/sprite_accessory/marking/ch/tyranid_armor
	name = "Tyranid Body (Armor)"
	category = MARKING_CATEGORY_FULL_BODY
	icon_state = "tyranidarmor"
	color_blend_mode = ICON_MULTIPLY
	hide_body_parts = list(BP_L_FOOT,BP_R_FOOT,BP_L_LEG,BP_R_LEG,BP_L_ARM,BP_R_ARM,BP_L_HAND,BP_R_HAND,BP_GROIN,BP_TORSO,BP_HEAD)
	body_parts = list(BP_L_LEG,BP_R_LEG,BP_L_ARM,BP_R_ARM,BP_L_HAND,BP_R_HAND,BP_TORSO,BP_HEAD)

/datum/sprite_accessory/marking/ch/thickneck
	name = "Thick Neck"
	category = MARKING_CATEGORY_SHAPE
	icon_state = "thickneck"
	body_parts = list(BP_HEAD)
	color_blend_mode = ICON_MULTIPLY

/datum/sprite_accessory/marking/ch/thickerneck
	name = "Thicker Neck"
	category = MARKING_CATEGORY_SHAPE
	icon_state = "thickerneck"
	body_parts = list(BP_HEAD)
	color_blend_mode = ICON_MULTIPLY

/datum/sprite_accessory/marking/ch/thickthroat
	name = "Thick Throat"
	category = MARKING_CATEGORY_SHAPE
	icon_state = "thickthroat"
	body_parts = list(BP_HEAD)
	color_blend_mode = ICON_MULTIPLY

/datum/sprite_accessory/marking/ch/fangs2
	name = "Forward Fangs"
	category = MARKING_CATEGORY_MOUTH
	icon_state = "fangs2"
	body_parts = list(BP_HEAD)
	color_blend_mode = ICON_MULTIPLY

/datum/sprite_accessory/marking/ch/fangs3
	name = "Further Forward Fangs"
	category = MARKING_CATEGORY_MOUTH
	icon_state = "fangs3"
	body_parts = list(BP_HEAD)
	color_blend_mode = ICON_MULTIPLY

/datum/sprite_accessory/marking/ch/normeyes
	name = "Normal Eyes"
	category = MARKING_CATEGORY_EYES
	icon_state = "normeyes"
	body_parts = list(BP_HEAD)
	color_blend_mode = ICON_MULTIPLY

/datum/sprite_accessory/marking/ch/bignostrils
	name = "Big Nostrils"
	category = MARKING_CATEGORY_MOUTH
	icon_state = "bignostrils"
	body_parts = list(BP_HEAD)
	color_blend_mode = ICON_MULTIPLY

/datum/sprite_accessory/marking/ch/breasts
	name = "Breasts"
	category = MARKING_CATEGORY_SHAPE
	icon_state = "breasts"
	body_parts = list(BP_TORSO)
	color_blend_mode = ICON_MULTIPLY

/datum/sprite_accessory/marking/ch/breasts/smooth
	name = "Smooth Breasts"
	category = MARKING_CATEGORY_SHAPE
	icon_state = "breasts_smooth"

/datum/sprite_accessory/marking/ch/breasts/reptile
	name = "Reptile Breasts"
	category = MARKING_CATEGORY_SHAPE
	icon_state = "breasts_reptile"

/datum/sprite_accessory/marking/ch/firstdragon_upperjaw
	name = "Dragon Upper Jaw 1"
	category = MARKING_CATEGORY_SNOUTS
	icon_state = "firstdragon_upperjaw"
	body_parts = list(BP_HEAD)
	color_blend_mode = ICON_MULTIPLY


/datum/sprite_accessory/marking/ch/firstdragon_lowerjaw
	name = "Dragon Lower Jaw 1"
	category = MARKING_CATEGORY_SNOUTS
	icon_state = "firstdragon_lowerjaw"
	body_parts = list(BP_HEAD)
	color_blend_mode = ICON_MULTIPLY

/datum/sprite_accessory/marking/ch/scaled_belly
	name = "Scaled Belly"
	category = MARKING_CATEGORY_TORSO
	icon_state = "scaled_belly"
	body_parts = list(BP_TORSO,BP_GROIN,BP_L_LEG,BP_R_LEG)
	color_blend_mode = ICON_MULTIPLY
	digitigrade_acceptance = MARKING_ALL_LEGS
	digitigrade_icon = 'icons/mob/human_races/markings_ch.dmi'


/datum/sprite_accessory/marking/ch/trex_upperjaw
	name = "T-Rex Upper Jaw"
	category = MARKING_CATEGORY_SNOUTS
	icon_state = "trex_upperjaw"
	body_parts = list(BP_HEAD)
	color_blend_mode = ICON_MULTIPLY

/datum/sprite_accessory/marking/ch/trex_lowerjaw
	name = "T-Rex Lower Jaw"
	category = MARKING_CATEGORY_SNOUTS
	icon_state = "trex_lowerjaw"
	body_parts = list(BP_HEAD)
	color_blend_mode = ICON_MULTIPLY

/datum/sprite_accessory/marking/ch/crocodile_upperjaw
	name = "Crocodile Upper Jaw"
	category = MARKING_CATEGORY_SNOUTS
	icon_state = "crocodile_upperjaw"
	body_parts = list(BP_HEAD)
	color_blend_mode = ICON_MULTIPLY

/datum/sprite_accessory/marking/ch/crocodile_lowerjaw
	name = "Crocodile Lower Jaw"
	category = MARKING_CATEGORY_SNOUTS
	icon_state = "crocodile_lowerjaw"
	body_parts = list(BP_HEAD)
	color_blend_mode = ICON_MULTIPLY


/datum/sprite_accessory/marking/ch/crocodile_neck
	name = "Crocodile Neck"
	category = MARKING_CATEGORY_SHAPE
	icon_state = "crocodile_neck"
	body_parts = list(BP_HEAD)
	color_blend_mode = ICON_MULTIPLY

/datum/sprite_accessory/marking/ch/bovine_snout
	name = "Bovine Snout"
	category = MARKING_CATEGORY_SNOUTS
	icon_state = "bovine_snout"
	body_parts = list(BP_HEAD)
	color_blend_mode = ICON_MULTIPLY

/datum/sprite_accessory/marking/ch/bovine_nose
	name = "Bovine Nose"
	category = MARKING_CATEGORY_MOUTH
	icon_state = "bovine_nose"
	body_parts = list(BP_HEAD)
	color_blend_mode = ICON_MULTIPLY

/datum/sprite_accessory/marking/ch/horse_head
	name = "Horse Snout"
	category = MARKING_CATEGORY_SNOUTS
	icon_state = "horse_head"
	body_parts = list(BP_HEAD)
	color_blend_mode = ICON_MULTIPLY

/datum/sprite_accessory/marking/ch/horse_muzzle
	name = "Horse Muzzle"
	category = MARKING_CATEGORY_SNOUTS
	icon_state = "horse_muzzle"
	body_parts = list(BP_HEAD)
	color_blend_mode = ICON_MULTIPLY

/datum/sprite_accessory/marking/ch/horse_eyes
	name = "Horse Eyes"
	category = MARKING_CATEGORY_EYES
	icon_state = "horse_eyes"
	body_parts = list(BP_HEAD)
	color_blend_mode = ICON_MULTIPLY

/datum/sprite_accessory/marking/ch/horse_fringe
	name = "Horse Fringe"
	category = MARKING_CATEGORY_HORNS
	icon_state = "horse_fringe"
	body_parts = list(BP_HEAD)
	color_blend_mode = ICON_MULTIPLY

/datum/sprite_accessory/marking/ch/smallchubbybelly
	name = "Chubby Belly, Small"
	category = MARKING_CATEGORY_SHAPE
	icon_state = "smallchubbybelly"
	body_parts = list(BP_TORSO,BP_GROIN,BP_L_HAND,BP_R_HAND)
	color_blend_mode = ICON_MULTIPLY

/datum/sprite_accessory/marking/ch/six_pack
	name = "Six Pack"
	category = MARKING_CATEGORY_SHAPE
	icon_state = "six_pack"
	hide_body_parts = list(BP_L_LEG,BP_R_LEG,BP_GROIN)
	body_parts = list(BP_TORSO,BP_GROIN)
	color_blend_mode = ICON_MULTIPLY

/datum/sprite_accessory/marking/ch/hippo_upperjaw
	name = "Hippo Upper Jaw"
	category = MARKING_CATEGORY_SNOUTS
	icon_state = "hippo_upperjaw"
	body_parts = list(BP_HEAD)
	color_blend_mode = ICON_MULTIPLY

/datum/sprite_accessory/marking/ch/hippo_lowerjaw
	name = "Hippo Lower Jaw"
	category = MARKING_CATEGORY_SNOUTS
	icon_state = "hippo_lowerjaw"
	body_parts = list(BP_HEAD)
	color_blend_mode = ICON_MULTIPLY


/datum/sprite_accessory/marking/ch/sloog_head
	name = "Sloog Head"
	category = MARKING_CATEGORY_FACE
	icon = 'icons/mob/human_races/sprite_accessories/sloog.dmi'
	icon_state = "sloog"
	body_parts = list(BP_HEAD)
	color_blend_mode = ICON_MULTIPLY
	// placed in seperate dmi till normal one is functional.


/// NEW XENOMORPH SPRITE_ACCESSORIES - Basesprites borrowed from Citadel and tidied up by Makkinindorn, should blend a bit more nicely. ///

/datum/sprite_accessory/marking/ch/xenomorph // This is just here to create an easy-to-follow typepath.
	icon = 'icons/mob/human_races/markings_ch.dmi'
	color_blend_mode = ICON_MULTIPLY
	species_allowed = ACCESSORY_XENO_MARKINGS // Anyone can use these.

// LIMBS //

/datum/sprite_accessory/marking/ch/xenomorph/xeno_r_arm
	name = "Xenomorph Right Arm"
	category = MARKING_CATEGORY_ARMS
	icon_state = "xeno"
	body_parts = list(BP_R_ARM)

/datum/sprite_accessory/marking/ch/xenomorph/xeno_l_arm
	name = "Xenomorph Left Arm"
	category = MARKING_CATEGORY_ARMS
	icon_state = "xeno"
	body_parts = list(BP_L_ARM)

/datum/sprite_accessory/marking/ch/xenomorph/xeno_r_leg
	name = "Xenomorph Right Leg"
	category = MARKING_CATEGORY_LEGS
	icon_state = "xeno"
	body_parts = list(BP_R_LEG)

/datum/sprite_accessory/marking/ch/xenomorph/xeno_l_leg
	name = "Xenomorph Left Leg"
	category = MARKING_CATEGORY_LEGS
	icon_state = "xeno"
	body_parts = list(BP_L_LEG)

/datum/sprite_accessory/marking/ch/xenomorph/xeno_r_hand
	name = "Xenomorph Right Hand"
	category = MARKING_CATEGORY_ARMS
	icon_state = "xeno"
	body_parts = list(BP_R_HAND)

/datum/sprite_accessory/marking/ch/xenomorph/xeno_l_hand
	name = "Xenomorph Left Hand"
	category = MARKING_CATEGORY_ARMS
	icon_state = "xeno"
	body_parts = list(BP_L_HAND)

// DIGI LEGS //

/datum/sprite_accessory/marking/ch/xenomorph/digi_legs
	name = "Xenomorph Legs (Digitigrade)"
	category = MARKING_CATEGORY_DIGITIGRADE
	icon = 'icons/mob/human_races/markings_digi.dmi'
	icon_state = "xeno_digi"
	digitigrade_acceptance = MARKING_DIGITIGRADE_ONLY
	body_parts = list(BP_R_LEG, BP_L_LEG) //This needs BP_L_FOOT AND BP_R_FOOT added to it but the sprite has to be split for that. And it's an upstream .dmi. So you will have to fix it upstream.
	hide_body_parts = list(BP_L_LEG, BP_L_FOOT, BP_R_LEG, BP_R_FOOT)

// TORSOS //

/datum/sprite_accessory/marking/ch/xenomorph/xeno_chest_m
	name = "Xenomorph Chest (Male)"
	category = MARKING_CATEGORY_TORSO
	icon_state = "xeno"
	body_parts = list(BP_TORSO)

/datum/sprite_accessory/marking/ch/xenomorph/xeno_chest_f
	name = "Xenomorph Chest (Female)"
	category = MARKING_CATEGORY_TORSO
	icon_state = "xeno_f"
	body_parts = list(BP_TORSO)

// HEADS //

/datum/sprite_accessory/marking/ch/xenomorph/xeno_headcrest_standard
	name = "Xenomorph Headcrest (Drone)"
	category = MARKING_CATEGORY_HORNS
	icon_state = "xeno_drone"
	body_parts = list(BP_HEAD)
	hide_body_parts = list(BP_HEAD)

/datum/sprite_accessory/marking/ch/xenomorph/xeno_headcrest_royal
	name = "Xenomorph Headcrest (Royal)"
	category = MARKING_CATEGORY_HORNS
	icon_state = "xeno_royal"
	body_parts = list(BP_HEAD)
	hide_body_parts = list(BP_HEAD)

/datum/sprite_accessory/marking/ch/xenomorph/xeno_headcrest_warrior
	name = "Xenomorph Headcrest (Warrior)"
	category = MARKING_CATEGORY_HORNS
	icon_state = "xeno_warrior"
	body_parts = list(BP_HEAD)
	hide_body_parts = list(BP_HEAD)

/datum/sprite_accessory/marking/ch/xenomorph/xeno_headcrest_hollywood
	name = "Xenomorph Headcrest (Hollywood)"
	category = MARKING_CATEGORY_HORNS
	icon_state = "xeno_hollywood"
	body_parts = list(BP_HEAD)
	hide_body_parts = list(BP_HEAD)

/datum/sprite_accessory/marking/ch/xenomorph/xeno_headcrest_queen
	name = "Xenomorph Headcrest (Queen)"
	category = MARKING_CATEGORY_HORNS
	icon_state = "xeno_queen"
	body_parts = list(BP_HEAD)
	hide_body_parts = list(BP_HEAD)

/datum/sprite_accessory/marking/ch/xenomorph/xeno_headcrest_queen_striped
	name = "Xenomorph Headcrest (Queen, Striped)"
	category = MARKING_CATEGORY_HORNS
	icon_state = "xeno_queen_striped"
	body_parts = list(BP_HEAD)
	hide_body_parts = list(BP_HEAD)

// TEETH //

/datum/sprite_accessory/marking/ch/xenomorph/xeno_teeth
	name = "Xenomorph Teeth (Standard)"
	category = MARKING_CATEGORY_MOUTH
	icon_state = "xeno_teeth"
	body_parts = list(BP_HEAD)

/datum/sprite_accessory/marking/ch/xenomorph/xeno_teeth_queen
	name = "Xenomorph Teeth (Queen)"
	category = MARKING_CATEGORY_MOUTH
	icon_state = "xeno_teeth_queen"
	body_parts = list(BP_HEAD)

// WHISKIES //

/datum/sprite_accessory/marking/ch/mole_whiskers
	name = "Mole Whiskers"
	category = MARKING_CATEGORY_MOUTH
	icon_state = "molewhiskers"
	body_parts = list(BP_HEAD)
	color_blend_mode = ICON_MULTIPLY

// SNOOT //

/datum/sprite_accessory/marking/ch/vulp_lips
	name = "Lips (Vulp)"
	category = MARKING_CATEGORY_MOUTH
	icon_state = "vulp_lips"
	body_parts = list(BP_HEAD)
	color_blend_mode = ICON_MULTIPLY

// SHROOM //

/datum/sprite_accessory/marking/ch/shroomhead
	name = "Mushroom Head (Base)"
	category = MARKING_CATEGORY_HORNS
	icon_state = "mushroom_head"
	body_parts = list(BP_HEAD)
	color_blend_mode = ICON_MULTIPLY

// SHROOM UNDER //

/datum/sprite_accessory/marking/ch/shroomhead_under
	name = "Mushroom Head (Under)"
	category = MARKING_CATEGORY_HORNS
	icon_state = "mushroom_head_under"
	body_parts = list(BP_HEAD)
	color_blend_mode = ICON_MULTIPLY

// SHROOM TOP //

/datum/sprite_accessory/marking/ch/shroomhead_top
	name = "Mushroom Head (Top)"
	category = MARKING_CATEGORY_HORNS
	icon_state = "mushroom_head_top"
	body_parts = list(BP_HEAD)
	color_blend_mode = ICON_MULTIPLY

// SHROOM SPOTS //

/datum/sprite_accessory/marking/ch/shroomhead_spots
	name = "Mushroom Head (Spots)"
	category = MARKING_CATEGORY_HORNS
	icon_state = "mushroom_head_spots"
	body_parts = list(BP_HEAD)
	color_blend_mode = ICON_MULTIPLY

//Plating based on the YR3 synth chassis, by popular demand
/datum/sprite_accessory/marking/ch/yr3_plating
	name = "YR3 Plating"
	category = MARKING_CATEGORY_SYNTHETIC
	icon_state = "yr3_plating"
	body_parts = list(BP_TORSO, BP_HEAD, BP_L_ARM, BP_R_ARM, BP_L_HAND, BP_R_HAND, BP_L_LEG, BP_R_LEG, BP_L_FOOT, BP_R_FOOT)
	color_blend_mode = ICON_MULTIPLY
	digitigrade_acceptance = MARKING_ALL_LEGS
	digitigrade_icon = 'icons/mob/human_races/markings_ch.dmi'

/datum/sprite_accessory/marking/ch/yr3_stripes
	name = "YR3 Stripes"
	category = MARKING_CATEGORY_SYNTHETIC
	icon_state = "yr3_stripes"
	body_parts = list(BP_HEAD, BP_L_ARM, BP_R_ARM, BP_L_LEG, BP_R_LEG)
	color_blend_mode = ICON_MULTIPLY
	digitigrade_acceptance = MARKING_ALL_LEGS
	digitigrade_icon = 'icons/mob/human_races/markings_ch.dmi'

/datum/sprite_accessory/marking/ch/yr3_groin_plating
	name = "YR3 Groin Plating"
	category = MARKING_CATEGORY_SYNTHETIC
	icon_state = "yr3_groin_plating"
	body_parts = list(BP_TORSO, BP_GROIN)
	color_blend_mode = ICON_MULTIPLY

/datum/sprite_accessory/marking/ch/yr3_sleek_plating
	name = "Sleek YR3 Plating"
	category = MARKING_CATEGORY_SYNTHETIC
	icon_state = "yr3_sleek_plating"
	body_parts = BP_ALL
	color_blend_mode = ICON_MULTIPLY

/datum/sprite_accessory/marking/ch/yr3_lights
	name = "Sleek YR3 Lights"
	category = MARKING_CATEGORY_SYNTHETIC
	icon_state = "yr3_sleek_lights"
	body_parts = list(BP_HEAD, BP_TORSO, BP_L_ARM, BP_R_ARM, BP_L_LEG, BP_R_LEG)
	color_blend_mode = ICON_MULTIPLY
	digitigrade_acceptance = MARKING_ALL_LEGS
	digitigrade_icon = 'icons/mob/human_races/markings_ch.dmi'

/datum/sprite_accessory/marking/ch/yr3_shoulder
	name = "YR3 Shoulderpads"
	category = MARKING_CATEGORY_SYNTHETIC
	icon_state = "yr3_shoulder"
	body_parts = list(BP_L_ARM, BP_R_ARM)
	color_blend_mode = ICON_MULTIPLY

/datum/sprite_accessory/marking/ch/yr3_proto_frame
	name = "YR3 Proto Headframe"
	category = MARKING_CATEGORY_SYNTHETIC
	icon_state = "yr3_proto_frame"
	body_parts = list(BP_HEAD)
	color_blend_mode = ICON_MULTIPLY

/datum/sprite_accessory/marking/ch/yr3_proto_neck
	name = "YR3 Proto Neck Fur"
	category = MARKING_CATEGORY_SYNTHETIC
	icon_state = "yr3_proto_neck"
	body_parts = list(BP_HEAD, BP_TORSO)
	color_blend_mode = ICON_MULTIPLY

/datum/sprite_accessory/marking/ch/yr3_proto_fur
	name = "YR3 Proto Fur"
	category = MARKING_CATEGORY_SYNTHETIC
	icon_state = "yr3_proto"
	body_parts = list(BP_TORSO, BP_HEAD, BP_L_ARM, BP_R_ARM, BP_L_HAND, BP_R_HAND, BP_L_LEG, BP_R_LEG, BP_L_FOOT, BP_R_FOOT)
	color_blend_mode = ICON_MULTIPLY
	digitigrade_acceptance = MARKING_ALL_LEGS
	digitigrade_icon = 'icons/mob/human_races/markings_ch.dmi'

//Caution symbols!
/datum/sprite_accessory/marking/ch/hazard_sign
	name = "Hazard Sign (Chest)"
	category = MARKING_CATEGORY_TATTOOS
	icon_state = "hazard_sign"
	do_colouration = FALSE
	body_parts = list(BP_TORSO)

/datum/sprite_accessory/marking/ch/hazard_sign/l_leg
	name = "Hazard Sign (Left Thigh)"
	category = MARKING_CATEGORY_TATTOOS
	body_parts = list(BP_L_LEG)

/datum/sprite_accessory/marking/ch/hazard_sign/r_leg
	name = "Hazard Sign (Right Thigh)"
	category = MARKING_CATEGORY_TATTOOS
	body_parts = list(BP_R_LEG)

/datum/sprite_accessory/marking/ch/hazard_sign/butt
	name = "Hazard Sign (Butt)"
	category = MARKING_CATEGORY_TATTOOS
	body_parts = list(BP_GROIN)

/datum/sprite_accessory/marking/ch/hazard_sign/leftbelly
	name = "Hazard Sign (Left Side of Belly)"
	category = MARKING_CATEGORY_TATTOOS
	icon_state = "hazard_sign_belly_left"

/datum/sprite_accessory/marking/ch/hazard_sign/rightbelly
	name = "Hazard Sign (Right Side of Belly)"
	category = MARKING_CATEGORY_TATTOOS
	icon_state = "hazard_sign_belly_right"

/datum/sprite_accessory/marking/ch/hazard_sign_exclamation
	name = "Large Hazard Exclamation Mark"
	category = MARKING_CATEGORY_TATTOOS
	icon_state = "hazard_exclamation"
	color_blend_mode = ICON_MULTIPLY
	body_parts = list(BP_TORSO)

/datum/sprite_accessory/marking/ch/hazard_sign_triangle
	name = "Large Hazard Triangle"
	category = MARKING_CATEGORY_TATTOOS
	icon_state = "hazard_triangle"
	color_blend_mode = ICON_MULTIPLY
	body_parts = list(BP_TORSO)
