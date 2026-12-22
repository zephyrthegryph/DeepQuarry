/*
////////////////////////////
/  =--------------------=  /
/  ==  Body Markings   ==  /
/  =--------------------=  /
////////////////////////////

includes scars and tattoos
*/
/datum/sprite_accessory/marking
	name = DEVELOPER_WARNING_NAME
	icon = 'icons/mob/human_races/markings.dmi'
	do_colouration = 1 //Almost all of them have it, COLOR_ADD

	//Empty list is unrestricted. Should only restrict the ones that make NO SENSE on other species,
	//like Tajaran inner-ear coloring overlay stuff.
	//species_allowed = list()
	//This lets all races use

	//I'm leaving this in for posterity: IT DOES NOT. THE PROCS BREAK. YOU *WILL* RUNTIME THE LISTS.
	//besides, we permit all* combinations here, for the catgirls and foxgirls and all that lot
	//*the only exclusives are vox/teshari, due to the different base body shapes; stuff won't line up7

	color_blend_mode = ICON_ADD
	var/digitigrade_acceptance = MARKING_NONDIGI_ONLY as num
	var/digitigrade_icon = 'icons/mob/human_races/markings_digi.dmi'

	var/genetic = TRUE as num
	/// The picker's category: one of the MARKING_CATEGORY_* defines (MARKING_CATEGORIES lists them in the picker's order).
	/// Every marking a player can pick declares one; marking_catalog_valid checks it.
	var/category as text|null
	var/body_parts /* Lazily allocated bodyparts this covers, in organ_tag defines */ //: list(text)|null
	//Reminder: BP_L_FOOT,BP_R_FOOT,BP_L_LEG,BP_R_LEG,BP_L_ARM,BP_R_ARM,BP_L_HAND,BP_R_HAND,BP_TORSO,BP_GROIN,BP_HEAD

/// Editing a marking retains its per-instance mutable zone table.
/datum/sprite_accessory/marking/proc/body_parts_for_edit() as /list /*returns: list(text)*/
	LAZYINITLIST(body_parts)
	return body_parts

//Tattoos

/datum/sprite_accessory/marking/tat_rheart
	name = "Tattoo (Heart, Right Arm)"
	category = MARKING_CATEGORY_TATTOOS
	icon_state = "tat_rheart"
	body_parts = list(BP_R_ARM)

/datum/sprite_accessory/marking/tat_lheart
	name = "Tattoo (Heart, Left Arm)"
	category = MARKING_CATEGORY_TATTOOS
	icon_state = "tat_lheart"
	body_parts = list(BP_L_ARM)

/datum/sprite_accessory/marking/tat_hive
	name = "Tattoo (Hive, Back)"
	category = MARKING_CATEGORY_TATTOOS
	icon_state = "tat_hive"
	body_parts = list(BP_TORSO)

/datum/sprite_accessory/marking/tat_nightling
	name = "Tattoo (Nightling, Back)"
	category = MARKING_CATEGORY_TATTOOS
	icon_state = "tat_nightling"
	body_parts = list(BP_TORSO)

/datum/sprite_accessory/marking/tat_campbell_full
	name = "Tattoo (Campbell, Arms/Legs)"
	category = MARKING_CATEGORY_TATTOOS
	icon_state = "tat_campbell"
	body_parts = list (BP_R_ARM,BP_L_ARM,BP_R_LEG,BP_L_LEG)

/datum/sprite_accessory/marking/tat_zigs
	name = "Tattoo (Zigs)"
	category = MARKING_CATEGORY_TATTOOS
	icon_state = "tat_zigs"
	body_parts = list(BP_L_LEG, BP_R_LEG)

/datum/sprite_accessory/marking/tat_circle/legs
	name = "Tattoo (Circle, Legs)"
	category = MARKING_CATEGORY_TATTOOS
	icon_state = "tat_circle"
	body_parts = list(BP_R_LEG,BP_L_LEG)

/datum/sprite_accessory/marking/tat_silverburgh
	name = "Tattoo (Silverburgh, Right Leg)"
	category = MARKING_CATEGORY_TATTOOS
	icon_state = "tat_silverburgh"
	body_parts = list (BP_R_LEG)

/datum/sprite_accessory/marking/tat_silverburgh/left
	name = "Tattoo (Silverburgh, Left Leg)"
	category = MARKING_CATEGORY_TATTOOS
	icon_state = "tat_silverburgh"
	body_parts = list (BP_L_LEG)

/datum/sprite_accessory/marking/tat_tiger
	name = "Tattoo (Tiger Stripes, Body)"
	category = MARKING_CATEGORY_TATTOOS
	icon_state = "tat_tiger"
	body_parts = list(BP_L_FOOT,BP_R_FOOT,BP_L_LEG,BP_R_LEG,BP_L_ARM,BP_R_ARM,BP_L_HAND,BP_R_HAND,BP_TORSO,BP_GROIN)

//New tats

/datum/sprite_accessory/marking/tat_belly
	name = "Tattoo (Belly)"
	category = MARKING_CATEGORY_TATTOOS
	icon_state = "tat_belly"
	body_parts = list(BP_TORSO)

/datum/sprite_accessory/marking/tat_forrest_left
	name = "Tattoo (Forrest, Left Eye)"
	category = MARKING_CATEGORY_TATTOOS
	icon_state = "tat_forrest_l"
	body_parts = list(BP_HEAD)

/datum/sprite_accessory/marking/tat_forrest_right
	name = "Tattoo (Forrest, Right Eye)"
	category = MARKING_CATEGORY_TATTOOS
	icon_state = "tat_forrest_r"
	body_parts = list(BP_HEAD)

/datum/sprite_accessory/marking/tat_hunter_left
	name = "Tattoo (Hunter, Left Eye)"
	category = MARKING_CATEGORY_TATTOOS
	icon_state = "tat_hunter_l"
	body_parts = list(BP_HEAD)

/datum/sprite_accessory/marking/tat_hunter_right
	name = "Tattoo (Hunter, Right Eye)"
	category = MARKING_CATEGORY_TATTOOS
	icon_state = "tat_hunter_r"
	body_parts = list(BP_HEAD)

/datum/sprite_accessory/marking/tat_jaeger_left
	name = "Tattoo (Jaeger, Left Eye)"
	category = MARKING_CATEGORY_TATTOOS
	icon_state = "tat_jaeger_l"
	body_parts = list(BP_HEAD)

/datum/sprite_accessory/marking/tat_jaeger_right
	name = "Tattoo (Jaeger, Right Eye)"
	category = MARKING_CATEGORY_TATTOOS
	icon_state = "tat_jaeger_r"
	body_parts = list(BP_HEAD)

/datum/sprite_accessory/marking/tat_kater_left
	name = "Tattoo (Kater, Left Eye)"
	category = MARKING_CATEGORY_TATTOOS
	icon_state = "tat_kater_l"
	body_parts = list(BP_HEAD)

/datum/sprite_accessory/marking/tat_kater_right
	name = "Tattoo (Kater, Right Eye)"
	category = MARKING_CATEGORY_TATTOOS
	icon_state = "tat_kater_r"
	body_parts = list(BP_HEAD)

/datum/sprite_accessory/marking/tat_lujan_left
	name = "Tattoo (Lujan, Left Eye)"
	category = MARKING_CATEGORY_TATTOOS
	icon_state = "tat_lujan_l"
	body_parts = list(BP_HEAD)

/datum/sprite_accessory/marking/tat_lujan_right
	name = "Tattoo (Lujan, Right Eye)"
	category = MARKING_CATEGORY_TATTOOS
	icon_state = "tat_lujan_r"
	body_parts = list(BP_HEAD)

/datum/sprite_accessory/marking/tat_montana_left
	name = "Tattoo (Montana, Left Face)"
	category = MARKING_CATEGORY_TATTOOS
	icon_state = "tat_montana_l"
	body_parts = list(BP_HEAD)

/datum/sprite_accessory/marking/tat_montana_right
	name = "Tattoo (Montana, Right Face)"
	category = MARKING_CATEGORY_TATTOOS
	icon_state = "tat_montana_r"
	body_parts = list(BP_HEAD)

/datum/sprite_accessory/marking/tat_natasha_left
	name = "Tattoo (Natasha, Left Eye)"
	category = MARKING_CATEGORY_TATTOOS
	icon_state = "tat_natasha_l"
	body_parts = list(BP_HEAD)

/datum/sprite_accessory/marking/tat_natasha_right
	name = "Tattoo (Natasha, Right Eye)"
	category = MARKING_CATEGORY_TATTOOS
	icon_state = "tat_natasha_r"
	body_parts = list(BP_HEAD)

/datum/sprite_accessory/marking/tat_tamoko
	name = "Tattoo (Ta Moko, Face)"
	category = MARKING_CATEGORY_TATTOOS
	icon_state = "tat_tamoko"
	body_parts = list(BP_HEAD)

/datum/sprite_accessory/marking/tat_toshi_left
	name = "Tattoo (Toshi, Left Eye)"
	category = MARKING_CATEGORY_TATTOOS
	icon_state = "tat_toshi_l"
	body_parts = list(BP_HEAD)

/datum/sprite_accessory/marking/tat_toshi_right
	name = "Tattoo (Volgin, Right Eye)"
	category = MARKING_CATEGORY_TATTOOS
	icon_state = "tat_toshi_r"
	body_parts = list(BP_HEAD)

/datum/sprite_accessory/marking/tat_wings_back
	name = "Tattoo (Wings, Lower Back)"
	category = MARKING_CATEGORY_TATTOOS
	icon_state = "tat_wingsback"
	body_parts = list(BP_TORSO)

/datum/sprite_accessory/marking/tilaka
	name = "Tilaka"
	category = MARKING_CATEGORY_TATTOOS
	icon_state = "tilaka"
	body_parts = list(BP_HEAD)

/datum/sprite_accessory/marking/bands
	name = "Color Bands"
	category = MARKING_CATEGORY_FULL_BODY
	icon_state = "bands"
	body_parts = list(BP_L_FOOT,BP_R_FOOT,BP_L_LEG,BP_R_LEG,BP_L_ARM,BP_R_ARM,BP_L_HAND,BP_R_HAND,BP_TORSO,BP_GROIN)

/datum/sprite_accessory/marking/bandsface
	name = "Color Bands (Face)"
	category = MARKING_CATEGORY_FACE
	icon_state = "bandsface"
	body_parts = list(BP_HEAD)

/datum/sprite_accessory/marking/bandsface_human
	name = "Color Bands (Face, Human)"
	category = MARKING_CATEGORY_FACE
	icon_state = "bandshumanface"
	body_parts = list(BP_HEAD)

/datum/sprite_accessory/marking/tiger_stripes
	name = "Tiger Stripes"
	category = MARKING_CATEGORY_FULL_BODY
	icon_state = "tiger"
	body_parts = list(BP_L_FOOT,BP_R_FOOT,BP_L_LEG,BP_R_LEG,BP_L_ARM,BP_R_ARM,BP_TORSO,BP_GROIN)

/datum/sprite_accessory/marking/tigerhead
	name = "Tiger Stripes (Head, Minor)"
	category = MARKING_CATEGORY_FACE
	icon_state = "tigerhead"
	body_parts = list(BP_HEAD)

/datum/sprite_accessory/marking/tigerface
	name = "Tiger Stripes (Head, Major)"
	category = MARKING_CATEGORY_FACE
	icon_state = "tigerface"
	body_parts = list(BP_HEAD)

/datum/sprite_accessory/marking/backstripe
	name = "Back Stripe"
	category = MARKING_CATEGORY_TORSO
	icon_state = "backstripe"
	body_parts = list(BP_TORSO)

/datum/sprite_accessory/marking/bindi
	name = "Bindi"
	category = MARKING_CATEGORY_TATTOOS
	icon_state = "bindi"
	body_parts = list(BP_HEAD)

/datum/sprite_accessory/marking/blush
	name = "Blush"
	category = MARKING_CATEGORY_FACE
	icon_state= "blush"
	body_parts = list(BP_HEAD)

/datum/sprite_accessory/marking/brow_left
	name = "Brow Left"
	category = MARKING_CATEGORY_EYES
	icon_state = "brow_l"
	body_parts = list(BP_HEAD)

/datum/sprite_accessory/marking/brow_left/teshari
	name = "Brow Left (Teshari)"
	category = MARKING_CATEGORY_EYES
	icon_state = "brow_l_tesh"
	species_allowed = ACCESSORY_TESHARI

/datum/sprite_accessory/marking/brow_right
	name = "Brow Right"
	category = MARKING_CATEGORY_EYES
	icon_state = "brow_r"
	body_parts = list(BP_HEAD)

/datum/sprite_accessory/marking/brow_right/teshari
	name = "Brow Right (Teshari)"
	category = MARKING_CATEGORY_EYES
	icon_state = "brow_r_tesh"
	species_allowed = ACCESSORY_TESHARI

/datum/sprite_accessory/marking/cheekspot_left
	name = "Cheek Spot (Left Cheek)"
	category = MARKING_CATEGORY_FACE
	icon_state = "cheekspot_l"
	body_parts = list(BP_HEAD)

/datum/sprite_accessory/marking/cheekspot_right
	name = "Cheek Spot (Right Cheek)"
	category = MARKING_CATEGORY_FACE
	icon_state = "cheekspot_r"
	body_parts = list(BP_HEAD)

/datum/sprite_accessory/marking/cheshire_left
	name = "Cheshire (Left Cheek)"
	category = MARKING_CATEGORY_FACE
	icon_state = "cheshire_l"
	body_parts = list(BP_HEAD)

/datum/sprite_accessory/marking/cheshire_right
	name = "Cheshire (Right Cheek)"
	category = MARKING_CATEGORY_FACE
	icon_state = "cheshire_r"
	body_parts = list(BP_HEAD)

/datum/sprite_accessory/marking/eyestripe
	name = "Eye Stripe"
	category = MARKING_CATEGORY_EYES
	icon_state = "eyestripe"
	body_parts = list(BP_HEAD)

/datum/sprite_accessory/marking/eyestripe/teshari
	name = "Eye Stripe (Teshari)"
	category = MARKING_CATEGORY_EYES
	icon_state = "eyestripe_tesh"
	species_allowed = ACCESSORY_TESHARI

/datum/sprite_accessory/marking/eyecorner_left
	name = "Eye Corner Left"
	category = MARKING_CATEGORY_EYES
	icon_state = "eyecorner_l"
	body_parts = list(BP_HEAD)

/datum/sprite_accessory/marking/eyecorner_left/teshari
	name = "Eye Corner Left (Teshari)"
	category = MARKING_CATEGORY_EYES
	icon_state = "eyecorner_l_tesh"
	species_allowed = ACCESSORY_TESHARI

/datum/sprite_accessory/marking/eyecorner_right
	name = "Eye Corner Right"
	category = MARKING_CATEGORY_EYES
	icon_state = "eyecorner_r"
	body_parts = list(BP_HEAD)

/datum/sprite_accessory/marking/eyecorner_right/teshari
	name = "Eye Corner Right (Teshari)"
	category = MARKING_CATEGORY_EYES
	icon_state = "eyecorner_r_tesh"
	species_allowed = ACCESSORY_TESHARI

/datum/sprite_accessory/marking/fullfacepaint
	name = "Full Face Paint"
	category = MARKING_CATEGORY_TATTOOS
	icon_state = "fullface"
	body_parts = list(BP_HEAD)

/datum/sprite_accessory/marking/lips
	name = "Lips"
	category = MARKING_CATEGORY_MOUTH
	icon_state = "lips"
	body_parts = list(BP_HEAD)

/datum/sprite_accessory/marking/lowercheek_left
	name = "Lower Cheek Left"
	category = MARKING_CATEGORY_FACE
	icon_state = "lowercheek_l"
	body_parts = list(BP_HEAD)

/datum/sprite_accessory/marking/lowercheek_right
	name = "Lower Cheek Right"
	category = MARKING_CATEGORY_FACE
	icon_state = "lowercheek_r"
	body_parts = list(BP_HEAD)

/datum/sprite_accessory/marking/neck
	name = "Neck Cover"
	category = MARKING_CATEGORY_SHAPE
	icon_state = "neck"
	body_parts = list(BP_HEAD)

/datum/sprite_accessory/marking/neckthick
	name = "Neck Cover (Thick)"
	category = MARKING_CATEGORY_SHAPE
	icon_state = "neckthick"
	body_parts = list(BP_HEAD)

/datum/sprite_accessory/marking/nosestripe
	name = "Nose Stripe"
	category = MARKING_CATEGORY_MOUTH
	icon_state = "nosestripe"
	body_parts = list(BP_HEAD)

/datum/sprite_accessory/marking/nosestripe/teshari
	name = "Nose Stripe (Teshari)"
	category = MARKING_CATEGORY_MOUTH
	icon_state = "nosestripe_tesh"
	species_allowed = ACCESSORY_TESHARI

/datum/sprite_accessory/marking/nosetape
	name = "Nose Tape"
	category = MARKING_CATEGORY_BANDAGES
	icon_state = "nosetape"
	body_parts = list(BP_HEAD)
	genetic = FALSE

/datum/sprite_accessory/marking/nosetape/tesh
	name = "Nose Tape (Teshari)"
	category = MARKING_CATEGORY_BANDAGES
	icon_state = "nosetape_tesh"
	species_allowed = ACCESSORY_TESHARI

/datum/sprite_accessory/marking/scar_abdomen_left
	name = "Scar, Abdomen Left"
	category = MARKING_CATEGORY_SCARS
	icon_state = "scar_abdomen_l"
	body_parts = list(BP_GROIN)

/datum/sprite_accessory/marking/scar_abdomen_left/teshari
	name = "Scar, Abdomen Left (Teshari)"
	category = MARKING_CATEGORY_SCARS
	icon_state = "scar_abdomen_l_tesh"
	species_allowed = ACCESSORY_TESHARI

/datum/sprite_accessory/marking/scar_abdomen_right
	name = "Scar, Abdomen Right"
	category = MARKING_CATEGORY_SCARS
	icon_state = "scar_abdomen_r"
	body_parts = list(BP_GROIN)

/datum/sprite_accessory/marking/scar_abdomen_right/teshari
	name = "Scar, Abdomen Right (Teshari)"
	category = MARKING_CATEGORY_SCARS
	icon_state = "scar_abdomen_r_tesh"
	species_allowed = ACCESSORY_TESHARI

/datum/sprite_accessory/marking/scar_abdomen_small_left
	name = "Scar, Abdomen Small Left"
	category = MARKING_CATEGORY_SCARS
	icon_state = "scar_abdomensmall_l"
	body_parts = list(BP_GROIN)

/datum/sprite_accessory/marking/scar_abdomen_small_left/teshari
	name = "Scar, Abdomen Small Left (Teshari)"
	category = MARKING_CATEGORY_SCARS
	icon_state = "scar_abdomensmall_l_tesh"
	species_allowed = ACCESSORY_TESHARI

/datum/sprite_accessory/marking/scar_abdomen_small_right
	name = "Scar, Abdomen Small Right"
	category = MARKING_CATEGORY_SCARS
	icon_state = "scar_abdomensmall_r"
	body_parts = list(BP_GROIN)

/datum/sprite_accessory/marking/scar_abdomen_small_right/teshari
	name = "Scar, Abdomen Small Right (Teshari)"
	category = MARKING_CATEGORY_SCARS
	icon_state = "scar_abdomensmall_r_tesh"
	species_allowed = ACCESSORY_TESHARI

/datum/sprite_accessory/marking/scar_back_large
	name = "Scar, Back Large"
	category = MARKING_CATEGORY_SCARS
	icon_state = "scar_back_large"
	body_parts = list(BP_GROIN)

/datum/sprite_accessory/marking/scar_back_large/teshari
	name = "Scar, Back Large (Teshari)"
	category = MARKING_CATEGORY_SCARS
	icon_state = "scar_back_large_tesh"
	species_allowed = ACCESSORY_TESHARI

/datum/sprite_accessory/marking/scar_back_small
	name = "Scar, Back Small (Center)"
	category = MARKING_CATEGORY_SCARS
	icon_state = "scar_back_small"
	body_parts = list(BP_TORSO)

/datum/sprite_accessory/marking/scar_back_small/teshari
	name = "Scar, Back Small (Center, Teshari)"
	category = MARKING_CATEGORY_SCARS
	icon_state = "scar_back_small_tesh"
	species_allowed = ACCESSORY_TESHARI
	body_parts = list(BP_GROIN)

/datum/sprite_accessory/marking/scar_back_small_upper_right
	name = "Scar, Back Small (Upper Right)"
	category = MARKING_CATEGORY_SCARS
	icon_state = "scar_back_small_ur"
	body_parts = list(BP_TORSO)

/datum/sprite_accessory/marking/scar_back_small_upper_left
	name = "Scar, Back Small (Upper Left)"
	category = MARKING_CATEGORY_SCARS
	icon_state = "scar_back_small_ul"
	body_parts = list(BP_TORSO)

/datum/sprite_accessory/marking/scar_back_small_lower_right
	name = "Scar, Back Small (Lower Right)"
	category = MARKING_CATEGORY_SCARS
	icon_state = "scar_back_small_lr"
	body_parts = list(BP_TORSO)

/datum/sprite_accessory/marking/scar_back_small_lower_left
	name = "Scar, Back Small (Lower Left)"
	category = MARKING_CATEGORY_SCARS
	icon_state = "scar_back_small_ll"
	body_parts = list(BP_TORSO)

/datum/sprite_accessory/marking/scar_chest_large_left
	name = "Scar, Chest Large (Left)"
	category = MARKING_CATEGORY_SCARS
	icon_state = "scar_chest_large_l"
	body_parts = list(BP_TORSO)

/datum/sprite_accessory/marking/scar_chest_large_left/teshari
	name = "Scar, Chest Large (Left, Teshari)"
	category = MARKING_CATEGORY_SCARS
	icon_state = "scar_chest_large_l_tesh"
	species_allowed = ACCESSORY_TESHARI
	body_parts = list(BP_GROIN)

/datum/sprite_accessory/marking/scar_chest_large_right
	name = "Scar, Chest Large (Right)"
	category = MARKING_CATEGORY_SCARS
	icon_state = "scar_chest_large_r"
	body_parts = list(BP_TORSO)

/datum/sprite_accessory/marking/scar_chest_large_right/teshari
	name = "Scar, Chest Large (Right, Teshari)"
	category = MARKING_CATEGORY_SCARS
	icon_state = "scar_chest_large_r_tesh"
	species_allowed = ACCESSORY_TESHARI
	body_parts = list(BP_GROIN)

/datum/sprite_accessory/marking/scar_chest_small_left
	name = "Scar, Chest Small (Left)"
	category = MARKING_CATEGORY_SCARS
	icon_state = "scar_chest_small_l"
	body_parts = list(BP_TORSO)

/datum/sprite_accessory/marking/scar_chest_small_left/teshari
	name = "Scar, Chest Small (Left, Teshari)"
	category = MARKING_CATEGORY_SCARS
	icon_state = "scar_chest_small_l_tesh"
	species_allowed = ACCESSORY_TESHARI

/datum/sprite_accessory/marking/scar_chest_small_right
	name = "Scar, Chest Small (Right)"
	category = MARKING_CATEGORY_SCARS
	icon_state = "scar_chest_small_r"
	body_parts = list(BP_TORSO)

/datum/sprite_accessory/marking/scar_chest_small_right/teshari
	name = "Scar, Chest Small (Right, Teshari)"
	category = MARKING_CATEGORY_SCARS
	icon_state = "scar_chest_small_r_tesh"
	species_allowed = ACCESSORY_TESHARI

/datum/sprite_accessory/marking/scar_belly
	name = "Scar, Belly"
	category = MARKING_CATEGORY_SCARS
	icon_state = "scar_belly"
	body_parts = list(BP_TORSO)

/datum/sprite_accessory/marking/scar_belly/teshari
	name = "Scar, Belly (Teshari)"
	category = MARKING_CATEGORY_SCARS
	icon_state = "scar_belly_tesh"
	species_allowed = ACCESSORY_TESHARI
	body_parts = list(BP_GROIN)

/datum/sprite_accessory/marking/scar_cheek_left
	name = "Scar, Cheek (Left)"
	category = MARKING_CATEGORY_SCARS
	icon_state = "scar_cheek_l"
	body_parts = list(BP_HEAD)

/datum/sprite_accessory/marking/scar_cheek_right
	name = "Scar, Cheek (Right)"
	category = MARKING_CATEGORY_SCARS
	icon_state = "scar_cheek_r"
	body_parts = list(BP_HEAD)

/datum/sprite_accessory/marking/scar_forehead_left
	name = "Scar, Forehead (Left)"
	category = MARKING_CATEGORY_SCARS
	icon_state = "scar_forehead_l"
	body_parts = list(BP_HEAD)

/datum/sprite_accessory/marking/scar_forehead_left/teshari
	name = "Scar, Forehead (Left, Teshari)"
	category = MARKING_CATEGORY_SCARS
	icon_state = "scar_forehead_l_tesh"
	species_allowed = ACCESSORY_TESHARI

/datum/sprite_accessory/marking/scar_forehead_right
	name = "Scar, Forehead (Right)"
	category = MARKING_CATEGORY_SCARS
	icon_state = "scar_forehead_r"
	body_parts = list(BP_HEAD)

/datum/sprite_accessory/marking/scar_forehead_right/teshari
	name = "Scar, Forehead (Right, Teshari)"
	category = MARKING_CATEGORY_SCARS
	icon_state = "scar_forehead_r_tesh"
	species_allowed = ACCESSORY_TESHARI

/datum/sprite_accessory/marking/scar_chin
	name = "Scar, Chin"
	category = MARKING_CATEGORY_SCARS
	icon_state = "scar_chin"
	body_parts = list(BP_HEAD)

/datum/sprite_accessory/marking/scar_muzzle_teshari
	name = "Scar, Muzzle (Teshari)"
	category = MARKING_CATEGORY_SCARS
	icon_state = "scar_muzzle_tesh"
	species_allowed = ACCESSORY_TESHARI
	body_parts = list(BP_HEAD)

/datum/sprite_accessory/marking/scar_eye_left
	name = "Scar, Over Eye (Left)"
	category = MARKING_CATEGORY_SCARS
	icon_state = "scar_eye_l"
	body_parts = list(BP_HEAD)

/datum/sprite_accessory/marking/scar_eye_left/teshari
	name = "Scar, Over Eye (Left, Teshari)"
	category = MARKING_CATEGORY_SCARS
	icon_state = "scar_eye_l_tesh"
	species_allowed = ACCESSORY_TESHARI

/datum/sprite_accessory/marking/scar_eye_right
	name = "Scar, Over Eye (Right)"
	category = MARKING_CATEGORY_SCARS
	icon_state = "scar_eye_r"
	body_parts = list(BP_HEAD)

/datum/sprite_accessory/marking/scar_eye_right/teshari
	name = "Scar, Over Eye (Right, Teshari)"
	category = MARKING_CATEGORY_SCARS
	icon_state = "scar_eye_r_tesh"
	species_allowed = ACCESSORY_TESHARI

/datum/sprite_accessory/marking/scar_left_arm_upper
	name = "Scar, Left Arm (Upper)"
	category = MARKING_CATEGORY_SCARS
	icon_state = "scar_arm_left_u"
	body_parts = list(BP_L_ARM)

/datum/sprite_accessory/marking/scar_left_arm_upper/teshari
	name = "Scar, Left Arm (Upper, Teshari)"
	category = MARKING_CATEGORY_SCARS
	icon_state = "scar_arm_left_u_tesh"
	species_allowed = ACCESSORY_TESHARI

/datum/sprite_accessory/marking/scar_left_arm_lower
	name = "Scar, Left Arm (Lower)"
	category = MARKING_CATEGORY_SCARS
	icon_state = "scar_arm_left_l"
	body_parts = list(BP_L_ARM)

/datum/sprite_accessory/marking/scar_left_arm_lower/teshari
	name = "Scar, Left Arm (Lower, Teshari)"
	category = MARKING_CATEGORY_SCARS
	icon_state = "scar_arm_left_l_tesh"
	species_allowed = ACCESSORY_TESHARI

/datum/sprite_accessory/marking/scar_left_arm_rear
	name = "Scar, Left Arm (Rear)"
	category = MARKING_CATEGORY_SCARS
	icon_state = "scar_arm_left_rear"
	body_parts = list(BP_L_ARM)

/datum/sprite_accessory/marking/scar_left_arm_rear/teshari
	name = "Scar, Left Arm (Rear, Teshari)"
	category = MARKING_CATEGORY_SCARS
	icon_state = "scar_arm_left_rear_tesh"
	species_allowed = ACCESSORY_TESHARI

/datum/sprite_accessory/marking/scar_left_hand
	name = "Scar, Left Hand"
	category = MARKING_CATEGORY_SCARS
	icon_state = "scar_hand_left"
	body_parts = list(BP_L_HAND)

/datum/sprite_accessory/marking/scar_left_hand/teshari
	name = "Scar, Left Hand (Teshari)"
	category = MARKING_CATEGORY_SCARS
	icon_state = "scar_hand_left_tesh"
	species_allowed = ACCESSORY_TESHARI

/datum/sprite_accessory/marking/scar_right_arm_upper
	name = "Scar, Right Arm (Upper)"
	category = MARKING_CATEGORY_SCARS
	icon_state = "scar_arm_right_u"
	body_parts = list(BP_R_ARM)

/datum/sprite_accessory/marking/scar_right_arm_upper/teshari
	name = "Scar, Right Arm (Upper, Teshari)"
	category = MARKING_CATEGORY_SCARS
	icon_state = "scar_arm_right_u_tesh"
	species_allowed = ACCESSORY_TESHARI

/datum/sprite_accessory/marking/scar_right_arm_lower
	name = "Scar, Right Arm (Lower)"
	category = MARKING_CATEGORY_SCARS
	icon_state = "scar_arm_right_l"
	body_parts = list(BP_R_ARM)

/datum/sprite_accessory/marking/scar_right_arm_lower/teshari
	name = "Scar, Right Arm (Lower, Teshari)"
	category = MARKING_CATEGORY_SCARS
	icon_state = "scar_arm_right_l_tesh"
	species_allowed = ACCESSORY_TESHARI

/datum/sprite_accessory/marking/scar_right_arm_rear
	name = "Scar, Right Arm (Rear)"
	category = MARKING_CATEGORY_SCARS
	icon_state = "scar_arm_right_rear"
	body_parts = list(BP_R_ARM)

/datum/sprite_accessory/marking/scar_right_arm_rear/teshari
	name = "Scar, Right Arm (Rear, Teshari)"
	category = MARKING_CATEGORY_SCARS
	icon_state = "scar_arm_right_rear_tesh"
	species_allowed = ACCESSORY_TESHARI

/datum/sprite_accessory/marking/scar_right_hand
	name = "Scar, Right Hand"
	category = MARKING_CATEGORY_SCARS
	icon_state = "scar_hand_right"
	body_parts = list(BP_R_HAND)

/datum/sprite_accessory/marking/scar_right_hand/teshari
	name = "Scar, Right Hand (Teshari)"
	category = MARKING_CATEGORY_SCARS
	icon_state = "scar_hand_right_tesh"
	species_allowed = ACCESSORY_TESHARI

/datum/sprite_accessory/marking/scar_left_leg_upper
	name = "Scar, Left Leg (Upper)"
	category = MARKING_CATEGORY_SCARS
	icon_state = "scar_leg_left_u"
	body_parts = list(BP_L_LEG)

/datum/sprite_accessory/marking/scar_left_leg_upper/teshari
	name = "Scar, Left Leg (Upper, Teshari)"
	category = MARKING_CATEGORY_SCARS
	icon_state = "scar_leg_left_u_tesh"
	species_allowed = ACCESSORY_TESHARI

/datum/sprite_accessory/marking/scar_left_leg_lower
	name = "Scar, Left Leg (Lower)"
	category = MARKING_CATEGORY_SCARS
	icon_state = "scar_leg_left_l"
	body_parts = list(BP_L_LEG)

/datum/sprite_accessory/marking/scar_left_leg_lower/teshari
	name = "Scar, Left Leg (Lower, Teshari)"
	category = MARKING_CATEGORY_SCARS
	icon_state = "scar_leg_left_l_tesh"
	species_allowed = ACCESSORY_TESHARI

/datum/sprite_accessory/marking/scar_left_leg_rear
	name = "Scar, Left Leg (Rear)"
	category = MARKING_CATEGORY_SCARS
	icon_state = "scar_leg_left_rear"
	body_parts = list(BP_L_LEG)

/datum/sprite_accessory/marking/scar_left_leg_rear/teshari
	name = "Scar, Left Leg (Rear, Teshari)"
	category = MARKING_CATEGORY_SCARS
	icon_state = "scar_leg_left_rear_tesh"
	species_allowed = ACCESSORY_TESHARI

/datum/sprite_accessory/marking/scar_left_foot
	name = "Scar, Left Foot"
	category = MARKING_CATEGORY_SCARS
	icon_state = "scar_left_foot"
	body_parts = list(BP_L_FOOT)

/datum/sprite_accessory/marking/scar_left_foot/teshari
	name = "Scar, Left Foot (Teshari)"
	category = MARKING_CATEGORY_SCARS
	icon_state = "scar_left_foot_tesh"
	species_allowed = ACCESSORY_TESHARI

/datum/sprite_accessory/marking/scar_right_leg_upper
	name = "Scar, Right Leg (Upper)"
	category = MARKING_CATEGORY_SCARS
	icon_state = "scar_right_leg_u"
	body_parts = list(BP_R_LEG)

/datum/sprite_accessory/marking/scar_right_leg_upper/teshari
	name = "Scar, Right Leg (Upper, Teshari)"
	category = MARKING_CATEGORY_SCARS
	icon_state = "scar_right_leg_u_tesh"
	species_allowed = ACCESSORY_TESHARI

/datum/sprite_accessory/marking/scar_right_leg_lower
	name = "Scar, Right Leg (Lower)"
	category = MARKING_CATEGORY_SCARS
	icon_state = "scar_right_leg_l"
	body_parts = list(BP_R_LEG)

/datum/sprite_accessory/marking/scar_right_leg_lower/teshari
	name = "Scar, Right Leg (Lower, Teshari)"
	category = MARKING_CATEGORY_SCARS
	icon_state = "scar_right_leg_l_tesh"
	species_allowed = ACCESSORY_TESHARI

/datum/sprite_accessory/marking/scar_right_leg_rear
	name = "Scar, Right Leg (Rear)"
	category = MARKING_CATEGORY_SCARS
	icon_state = "scar_right_leg_rear"
	body_parts = list(BP_R_LEG)

/datum/sprite_accessory/marking/scar_right_leg_rear/teshari
	name = "Scar, Right Leg (Rear, Teshari)"
	category = MARKING_CATEGORY_SCARS
	icon_state = "scar_right_leg_rear_tesh"
	species_allowed = ACCESSORY_TESHARI

/datum/sprite_accessory/marking/scar_right_foot
	name = "Scar, Right Foot"
	category = MARKING_CATEGORY_SCARS
	icon_state = "scar_right_foot"
	body_parts = list(BP_R_FOOT)

/datum/sprite_accessory/marking/scar_right_foot/teshari
	name = "Scar, Right Foot (Teshari)"
	category = MARKING_CATEGORY_SCARS
	icon_state = "scar_right_foot_tesh"
	species_allowed = ACCESSORY_TESHARI

/datum/sprite_accessory/marking/skull_paint
	name = "Skull Paint"
	category = MARKING_CATEGORY_TATTOOS
	icon_state = "skull"
	body_parts = list(BP_HEAD)
	genetic = FALSE

//Heterochromia

/datum/sprite_accessory/marking/heterochromia
	name = "Heterochromia (Right Eye)"
	category = MARKING_CATEGORY_EYES
	icon_state = "heterochromia"
	body_parts = list(BP_HEAD)

//Taj/Unathi shared markings

/datum/sprite_accessory/marking/taj_paw_socks
	name = "Socks Coloration (Taj)"
	category = MARKING_CATEGORY_FULL_BODY
	icon_state = "taj_pawsocks"
	body_parts = list(BP_L_FOOT,BP_R_FOOT,BP_L_LEG,BP_R_LEG,BP_L_ARM,BP_R_ARM,BP_L_HAND,BP_R_HAND)

/datum/sprite_accessory/marking/una_paw_socks
	name = "Socks Coloration (Una)"
	category = MARKING_CATEGORY_FULL_BODY
	icon_state = "una_pawsocks"
	body_parts = list(BP_L_FOOT,BP_R_FOOT,BP_L_LEG,BP_R_LEG,BP_L_ARM,BP_R_ARM,BP_L_HAND,BP_R_HAND)

/datum/sprite_accessory/marking/paw_socks
	name = "Socks Coloration (Generic)"
	category = MARKING_CATEGORY_FULL_BODY
	icon_state = "pawsocks"
	body_parts = list(BP_L_FOOT,BP_R_FOOT,BP_L_LEG,BP_R_LEG,BP_L_ARM,BP_R_ARM,BP_L_HAND,BP_R_HAND)

/datum/sprite_accessory/marking/paw_socks_belly
	name = "Socks, Belly Coloration (Generic)"
	category = MARKING_CATEGORY_FULL_BODY
	icon_state = "pawsocksbelly"
	body_parts = list(BP_L_FOOT,BP_R_FOOT,BP_L_LEG,BP_R_LEG,BP_L_ARM,BP_R_ARM,BP_L_HAND,BP_R_HAND,BP_GROIN,BP_TORSO)

/datum/sprite_accessory/marking/belly_hands_feet
	name = "Hands, Feet, Belly Color (Minor)"
	category = MARKING_CATEGORY_FULL_BODY
	icon_state = "bellyhandsfeetsmall"
	body_parts = list(BP_L_FOOT,BP_R_FOOT,BP_L_LEG,BP_R_LEG,BP_L_ARM,BP_R_ARM,BP_L_HAND,BP_R_HAND,BP_GROIN,BP_TORSO)

/datum/sprite_accessory/marking/hands_feet_belly_full
	name = "Hands, Feet, Belly Color (Major)"
	category = MARKING_CATEGORY_FULL_BODY
	icon_state = "bellyhandsfeet"
	body_parts = list(BP_L_FOOT,BP_R_FOOT,BP_L_LEG,BP_R_LEG,BP_L_ARM,BP_R_ARM,BP_L_HAND,BP_R_HAND,BP_GROIN,BP_TORSO)

/datum/sprite_accessory/marking/hands_feet_belly_full_female
	name = "Hands, Feet, Belly Color (Major, Female)"
	category = MARKING_CATEGORY_FULL_BODY
	icon_state = "bellyhandsfeet_female"
	body_parts = list(BP_L_FOOT,BP_R_FOOT,BP_L_LEG,BP_R_LEG,BP_L_ARM,BP_R_ARM,BP_L_HAND,BP_R_HAND,BP_GROIN,BP_TORSO)

/datum/sprite_accessory/marking/patches
	name = "Color Patches"
	category = MARKING_CATEGORY_FULL_BODY
	icon_state = "patches"
	body_parts = list(BP_L_FOOT,BP_R_FOOT,BP_L_LEG,BP_R_LEG,BP_L_ARM,BP_R_ARM,BP_L_HAND,BP_R_HAND,BP_TORSO,BP_GROIN)

/datum/sprite_accessory/marking/patchesface
	name = "Color Patches (Face)"
	category = MARKING_CATEGORY_FACE
	icon_state = "patchesface"
	body_parts = list(BP_HEAD)

//Taj specific stuff
/datum/sprite_accessory/marking/taj_belly
	name = "Belly Fur (Taj)"
	category = MARKING_CATEGORY_TORSO
	icon_state = "taj_belly"
	body_parts = list(BP_TORSO,BP_GROIN)

/datum/sprite_accessory/marking/taj_bellyfull
	name = "Belly Fur Wide (Taj)"
	category = MARKING_CATEGORY_TORSO
	icon_state = "taj_bellyfull"
	body_parts = list(BP_TORSO,BP_GROIN)

/datum/sprite_accessory/marking/taj_earsout
	name = "Outer Ear (Taj)"
	category = MARKING_CATEGORY_HORNS
	icon_state = "taj_earsout"
	body_parts = list(BP_HEAD)

/datum/sprite_accessory/marking/taj_earsin
	name = "Inner Ear (Taj)"
	category = MARKING_CATEGORY_HORNS
	icon_state = "taj_earsin"
	body_parts = list(BP_HEAD)

/datum/sprite_accessory/marking/taj_nose
	name = "Nose Color (Taj)"
	category = MARKING_CATEGORY_MOUTH
	icon_state = "taj_nose"
	body_parts = list(BP_HEAD)

/datum/sprite_accessory/marking/taj_crest
	name = "Chest Fur Crest (Taj)"
	category = MARKING_CATEGORY_TORSO
	icon_state = "taj_crest"
	body_parts = list(BP_TORSO)

/datum/sprite_accessory/marking/taj_muzzle
	name = "Muzzle Color (Taj)"
	category = MARKING_CATEGORY_FACE
	icon_state = "taj_muzzle"
	body_parts = list(BP_HEAD)

/datum/sprite_accessory/marking/taj_face
	name = "Cheeks Color (Taj)"
	category = MARKING_CATEGORY_FACE
	icon_state = "taj_face"
	body_parts = list(BP_HEAD)

/datum/sprite_accessory/marking/taj_all
	name = "All Taj Head (Taj)"
	category = MARKING_CATEGORY_FACE
	icon_state = "taj_all"
	body_parts = list(BP_HEAD)

//Una specific stuff
/datum/sprite_accessory/marking/una_face
	name = "Face Color (Una)"
	category = MARKING_CATEGORY_FACE
	icon_state = "una_face"
	body_parts = list(BP_HEAD)

/datum/sprite_accessory/marking/una_facelow
	name = "Face Color Low (Una)"
	category = MARKING_CATEGORY_FACE
	icon_state = "una_facelow"
	body_parts = list(BP_HEAD)

/datum/sprite_accessory/marking/una_scutes
	name = "Scutes (Una)"
	category = MARKING_CATEGORY_TORSO
	icon_state = "una_scutes"
	body_parts = list(BP_TORSO)

//Tesh stuff.
/datum/sprite_accessory/marking/teshi_fluff
	name = "Underfluff (Teshari)"
	category = MARKING_CATEGORY_FULL_BODY
	icon_state = "teshi_fluff"
	body_parts = list(BP_HEAD, BP_TORSO, BP_GROIN, BP_R_LEG, BP_L_LEG, BP_L_FOOT, BP_R_FOOT)
	color_blend_mode = ICON_MULTIPLY
	species_allowed = ACCESSORY_TESHARI

/datum/sprite_accessory/marking/teshi_heterochromia
	name = "Heterochromia (Right Eye, Teshari)"
	category = MARKING_CATEGORY_EYES
	icon_state = "teshi_heterochromia"
	body_parts = list(BP_HEAD)
	species_allowed = ACCESSORY_TESHARI

	//Diona stuff.

/datum/sprite_accessory/marking/diona_leaves
	name = "Leaves (Diona)"
	category = MARKING_CATEGORY_FULL_BODY
	icon_state = "diona_leaves"
	body_parts = list(BP_L_FOOT, BP_R_FOOT, BP_L_LEG, BP_R_LEG, BP_L_ARM, BP_R_ARM, BP_TORSO, BP_GROIN, BP_HEAD)

/datum/sprite_accessory/marking/diona_thorns
	name = "Thorns (Diona)"
	category = MARKING_CATEGORY_FULL_BODY
	icon_state = "diona_thorns"
	body_parts =list(BP_TORSO, BP_HEAD)
	do_colouration = 0

/datum/sprite_accessory/marking/diona_flowers
	name = "Flowers (Diona)"
	category = MARKING_CATEGORY_FULL_BODY
	icon_state = "diona_flowers"
	body_parts =list(BP_TORSO, BP_HEAD)
	do_colouration = 0

/datum/sprite_accessory/marking/diona_moss
	name = "Moss (Diona)"
	category = MARKING_CATEGORY_TORSO
	icon_state = "diona_moss"
	body_parts =list(BP_TORSO)
	do_colouration = 0

/datum/sprite_accessory/marking/diona_mushroom
	name = "Mushroom (Diona)"
	category = MARKING_CATEGORY_HORNS
	icon_state = "diona_mushroom"
	body_parts =list(BP_HEAD)
	do_colouration = 0

/datum/sprite_accessory/marking/diona_antennae
	name = "Antennae (Diona)"
	category = MARKING_CATEGORY_HORNS
	icon_state = "diona_antennae"
	body_parts =list(BP_HEAD)
	do_colouration = 0

//Skrell stuff.
/datum/sprite_accessory/marking/skrell
	name = "Countershading (Skrell)"
	category = MARKING_CATEGORY_FULL_BODY
	icon_state = "skr_shade"
	body_parts = list(BP_TORSO, BP_GROIN, BP_HEAD)

/datum/sprite_accessory/marking/skrell/stripes
	name = "Poison Dart Stripes (Skrell)"
	category = MARKING_CATEGORY_FULL_BODY
	icon_state = "skr_stripes"
	body_parts = list(BP_L_LEG, BP_R_LEG, BP_L_ARM, BP_R_ARM, BP_TORSO)

//Cybernetic Augments, some species-limited due to sprite misalignment. /aug/ types are excluded from dna.
/datum/sprite_accessory/marking/aug
	name = "Augment (Backports, Back)"
	category = MARKING_CATEGORY_AUGMENTS
	icon_state = "aug_backports"
	genetic = FALSE
	body_parts = list(BP_TORSO)

/datum/sprite_accessory/marking/aug/diode
	name = "Augment (Backports Diode, Back)"
	category = MARKING_CATEGORY_AUGMENTS
	icon_state = "aug_backportsdiode"

/datum/sprite_accessory/marking/aug/backportswide
	name = "Augment (Backports Wide, Back)"
	category = MARKING_CATEGORY_AUGMENTS
	icon_state = "aug_backportswide"
	body_parts = list(BP_TORSO)

/datum/sprite_accessory/marking/aug/backportswide/diode
	name = "Augment (Backports Wide Diode, Back)"
	category = MARKING_CATEGORY_AUGMENTS
	icon_state = "aug_backportswidediode"

/datum/sprite_accessory/marking/aug/headcase
	name = "Augment (Headcase, Head)"
	category = MARKING_CATEGORY_AUGMENTS
	icon_state = "aug_headcase"
	body_parts = list(BP_HEAD)

/datum/sprite_accessory/marking/aug/skullmask
	name = "Augment (Skull Mask, Head)"
	category = MARKING_CATEGORY_AUGMENTS
	icon_state = "aug_skullmask"
	color_blend_mode = ICON_MULTIPLY
	body_parts = list(BP_HEAD)

/datum/sprite_accessory/marking/aug/headcase_light
	name = "Augment (Headcase Light, Head)"
	category = MARKING_CATEGORY_AUGMENTS
	icon_state = "aug_headcaselight"
	body_parts = list(BP_HEAD)

/datum/sprite_accessory/marking/aug/headport
	name = "Augment (Headport, Head)"
	category = MARKING_CATEGORY_AUGMENTS
	icon_state = "aug_headport"
	body_parts = list(BP_HEAD)

/datum/sprite_accessory/marking/aug/headport/diode
	name = "Augment (Headport Diode, Head)"
	category = MARKING_CATEGORY_AUGMENTS
	icon_state = "aug_headplugdiode"

/datum/sprite_accessory/marking/aug/lowerjaw
	name = "Augment (Lower Jaw, Head)"
	category = MARKING_CATEGORY_AUGMENTS
	icon_state = "aug_lowerjaw"
	body_parts = list(BP_HEAD)

/datum/sprite_accessory/marking/aug/scalpports
	name = "Augment (Scalp Ports)"
	category = MARKING_CATEGORY_AUGMENTS
	icon_state = "aug_scalpports"
	body_parts = list(BP_HEAD)

/datum/sprite_accessory/marking/aug/scalpports/vertex_left
	name = "Augment (Scalp Port, Vertex Left)"
	category = MARKING_CATEGORY_AUGMENTS
	icon_state = "aug_vertexport_l"

/datum/sprite_accessory/marking/aug/scalpports/vertex_right
	name = "Augment (Scalp Port, Vertex Right)"
	category = MARKING_CATEGORY_AUGMENTS
	icon_state = "aug_vertexport_r"

/datum/sprite_accessory/marking/aug/scalpports/occipital_left
	name = "Augment (Scalp Port, Occipital Left)"
	category = MARKING_CATEGORY_AUGMENTS
	icon_state = "aug_occipitalport_l"

/datum/sprite_accessory/marking/aug/scalpports/occipital_right
	name = "Augment (Scalp Port, Occipital Right)"
	category = MARKING_CATEGORY_AUGMENTS
	icon_state = "aug_occipitalport_r"

/datum/sprite_accessory/marking/aug/scalpportsdiode
	name = "Augment (Scalp Ports Diode)"
	category = MARKING_CATEGORY_AUGMENTS
	icon_state = "aug_scalpportsdiode"
	body_parts = list(BP_HEAD)

/datum/sprite_accessory/marking/aug/scalpportsdiode/vertex_left
	name = "Augment (Scalp Port Diode, Vertex Left)"
	category = MARKING_CATEGORY_AUGMENTS
	icon_state = "aug_vertexportdiode_l"

/datum/sprite_accessory/marking/aug/scalpportsdiode/vertex_right
	name = "Augment (Scalp Port Diode, Vertex Right)"
	category = MARKING_CATEGORY_AUGMENTS
	icon_state = "aug_vertexportdiode_r"

/datum/sprite_accessory/marking/aug/scalpportsdiode/occipital_left
	name = "Augment (Scalp Port Diode, Occipital Left)"
	category = MARKING_CATEGORY_AUGMENTS
	icon_state = "aug_occipitalportdiode_l"

/datum/sprite_accessory/marking/aug/scalpportsdiode/occipital_right
	name = "Augment (Scalp Port Diode, Occipital Right)"
	category = MARKING_CATEGORY_AUGMENTS
	icon_state = "aug_occipitalportdiode_r"

/datum/sprite_accessory/marking/aug/backside_left
	name = "Augment (Backside Left, Head)"
	category = MARKING_CATEGORY_AUGMENTS
	icon_state = "aug_backside_l"
	body_parts = list(BP_HEAD)

/datum/sprite_accessory/marking/aug/backside_left/side_diode
	name = "Augment (Backside Left Diode, Head)"
	category = MARKING_CATEGORY_AUGMENTS
	icon_state = "aug_sidediode_l"
	body_parts = list(BP_HEAD)

/datum/sprite_accessory/marking/aug/backside_right
	name = "Augment (Backside Right, Head)"
	category = MARKING_CATEGORY_AUGMENTS
	icon_state = "aug_backside_r"
	body_parts = list(BP_HEAD)

/datum/sprite_accessory/marking/aug/backside_right/side_diode
	name = "Augment (Backside Right Diode, Head)"
	category = MARKING_CATEGORY_AUGMENTS
	icon_state = "aug_sidediode_r"

/datum/sprite_accessory/marking/aug/side_deunan_left
	name = "Augment (Deunan, Side Left)"
	category = MARKING_CATEGORY_AUGMENTS
	icon_state = "aug_sidedeunan_l"
	body_parts = list(BP_HEAD)

/datum/sprite_accessory/marking/aug/side_deunan_right
	name = "Augment (Deunan, Side Right)"
	category = MARKING_CATEGORY_AUGMENTS
	icon_state = "aug_sidedeunan_r"
	body_parts = list(BP_HEAD)

/datum/sprite_accessory/marking/aug/side_kuze_left
	name = "Augment (Kuze, Side Left)"
	category = MARKING_CATEGORY_AUGMENTS
	icon_state = "aug_sidekuze_l"
	body_parts = list(BP_HEAD)

/datum/sprite_accessory/marking/aug/side_kuze_left/side_diode
	name = "Augment (Kuze Diode, Side Left)"
	category = MARKING_CATEGORY_AUGMENTS
	icon_state = "aug_sidekuzediode_l"

/datum/sprite_accessory/marking/aug/side_kuze_right
	name = "Augment (Kuze, Side Right)"
	category = MARKING_CATEGORY_AUGMENTS
	icon_state = "aug_sidekuze_r"
	body_parts = list(BP_HEAD)

/datum/sprite_accessory/marking/aug/side_kuze_right/side_diode
	name = "Augment (Kuze Diode, Side Right)"
	category = MARKING_CATEGORY_AUGMENTS
	icon_state = "aug_sidekuzediode_r"

/datum/sprite_accessory/marking/aug/side_kinzie_left
	name = "Augment (Kinzie, Side Left)"
	category = MARKING_CATEGORY_AUGMENTS
	icon_state = "aug_sidekinzie_l"
	body_parts = list(BP_HEAD)

/datum/sprite_accessory/marking/aug/side_kinzie_right
	name = "Augment (Kinzie, Side Right)"
	category = MARKING_CATEGORY_AUGMENTS
	icon_state = "aug_sidekinzie_r"
	body_parts = list(BP_HEAD)

/datum/sprite_accessory/marking/aug/side_shelly_left
	name = "Augment (Shelly, Side Left)"
	category = MARKING_CATEGORY_AUGMENTS
	icon_state = "aug_sideshelly_l"
	body_parts = list(BP_HEAD)

/datum/sprite_accessory/marking/aug/side_shelly_right
	name = "Augment (Shelly, Side Right)"
	category = MARKING_CATEGORY_AUGMENTS
	icon_state = "aug_sideshelly_r"
	body_parts = list(BP_HEAD)

/datum/sprite_accessory/marking/aug/chestports
	name = "Augment (Chest Ports)"
	category = MARKING_CATEGORY_AUGMENTS
	icon_state = "aug_chestports"
	body_parts = list(BP_TORSO)

/datum/sprite_accessory/marking/aug/chestports/teshari
	name = "Augment (Chest Ports, Teshari)"
	category = MARKING_CATEGORY_AUGMENTS
	icon_state = "aug_chestports_tesh"
	species_allowed = ACCESSORY_TESHARI

/datum/sprite_accessory/marking/aug/abdomenports
	name = "Augment (Abdomen Ports)"
	category = MARKING_CATEGORY_AUGMENTS
	icon_state = "aug_abdomenports"
	body_parts = list(BP_TORSO)

/datum/sprite_accessory/marking/aug/abdomenports/teshari
	name = "Augment (Abdomen Ports, Teshari)"
	category = MARKING_CATEGORY_AUGMENTS
	icon_state = "aug_abdomenports_tesh"
	body_parts = list(BP_GROIN)
	species_allowed = ACCESSORY_TESHARI

//bandages

/datum/sprite_accessory/marking/bandage
	name = "Bandage, Head 1"
	category = MARKING_CATEGORY_BANDAGES
	icon_state = "bandage1"
	body_parts = list(BP_HEAD)
	genetic = FALSE
	do_colouration = FALSE

/datum/sprite_accessory/marking/bandage/teshari
	name = "Bandage, Head 1 (Teshari)"
	category = MARKING_CATEGORY_BANDAGES
	icon_state = "bandage1_tesh"
	species_allowed = ACCESSORY_TESHARI

/datum/sprite_accessory/marking/bandage/head2
	name = "Bandage, Head 2"
	category = MARKING_CATEGORY_BANDAGES
	icon_state = "bandage2"

/datum/sprite_accessory/marking/bandage/head2/teshari
	name = "Bandage, Head 2 (Teshari)"
	category = MARKING_CATEGORY_BANDAGES
	icon_state = "bandage2_tesh"
	species_allowed = ACCESSORY_TESHARI

/datum/sprite_accessory/marking/bandage/head3
	name = "Bandage, Head 3"
	category = MARKING_CATEGORY_BANDAGES
	icon_state = "bandage3"

/datum/sprite_accessory/marking/bandage/head3/teshari
	name = "Bandage, Head 3 (Teshari)"
	category = MARKING_CATEGORY_BANDAGES
	icon_state = "bandage3_tesh"
	species_allowed = ACCESSORY_TESHARI

/datum/sprite_accessory/marking/bandage/torso
	name = "Bandage, Torso 1"
	category = MARKING_CATEGORY_BANDAGES
	icon_state = "bandage1"
	body_parts = list(BP_TORSO)

/datum/sprite_accessory/marking/bandage/torso/teshari
	name = "Bandage, Torso 1 (Teshari)"
	category = MARKING_CATEGORY_BANDAGES
	icon_state = "bandage1_tesh"
	species_allowed = ACCESSORY_TESHARI

/datum/sprite_accessory/marking/bandage/torso/torso2
	name = "Bandage, Torso 2"
	category = MARKING_CATEGORY_BANDAGES
	icon_state = "bandage2"

/datum/sprite_accessory/marking/bandage/torso/torso2/teshari
	name = "Bandage, Torso 2 (Teshari)"
	category = MARKING_CATEGORY_BANDAGES
	icon_state = "bandage2_tesh"
	species_allowed = ACCESSORY_TESHARI

/datum/sprite_accessory/marking/bandage/torso/torso3
	name = "Bandage, Torso 3"
	category = MARKING_CATEGORY_BANDAGES
	icon_state = "bandage3" //someone needs to make a proper torso sprite

/datum/sprite_accessory/marking/bandage/groin
	name = "Bandage, Groin 1"
	category = MARKING_CATEGORY_BANDAGES
	icon_state = "bandage1"
	body_parts = list(BP_GROIN)

/datum/sprite_accessory/marking/bandage/groin/teshari
	name = "Bandage, Groin 1 (Teshari)"
	category = MARKING_CATEGORY_BANDAGES
	icon_state = "bandage1_tesh"
	species_allowed = ACCESSORY_TESHARI

/datum/sprite_accessory/marking/bandage/groin/groin2
	name = "Bandage, Groin 2"
	category = MARKING_CATEGORY_BANDAGES
	icon_state = "bandage2"

/datum/sprite_accessory/marking/bandage/groin/groin3
	name = "Bandage, Groin 3"
	category = MARKING_CATEGORY_BANDAGES
	icon_state = "bandage3"

/datum/sprite_accessory/marking/bandage/l_arm
	name = "Bandage, Left Arm 1"
	category = MARKING_CATEGORY_BANDAGES
	icon_state = "bandage1"
	body_parts = list(BP_L_ARM)

/datum/sprite_accessory/marking/bandage/l_arm/teshari
	name = "Bandage, Left Arm 1 (Teshari)"
	category = MARKING_CATEGORY_BANDAGES
	icon_state = "bandage1_tesh"
	species_allowed = ACCESSORY_TESHARI

/datum/sprite_accessory/marking/bandage/l_arm/l_arm2
	name = "Bandage, Left Arm 2"
	category = MARKING_CATEGORY_BANDAGES
	icon_state = "bandage2"

/datum/sprite_accessory/marking/bandage/l_arm/l_arm2/teshari
	name = "Bandage, Left Arm 2 (Teshari)"
	category = MARKING_CATEGORY_BANDAGES
	icon_state = "bandage2_tesh"
	species_allowed = ACCESSORY_TESHARI

/datum/sprite_accessory/marking/bandage/l_arm/l_arm3
	name = "Bandage, Left Arm 3"
	category = MARKING_CATEGORY_BANDAGES
	icon_state = "bandage3"

/datum/sprite_accessory/marking/bandage/l_arm/l_arm3/teshari
	name = "Bandage, Left Arm 3 (Teshari)"
	category = MARKING_CATEGORY_BANDAGES
	icon_state = "bandage3_tesh"
	species_allowed = ACCESSORY_TESHARI

/datum/sprite_accessory/marking/bandage/l_hand
	name = "Bandage, Left Hand 1"
	category = MARKING_CATEGORY_BANDAGES
	icon_state = "bandage1"
	body_parts = list(BP_L_HAND)

/datum/sprite_accessory/marking/bandage/l_hand/teshari
	name = "Bandage, Left Hand 1 (Teshari)"
	category = MARKING_CATEGORY_BANDAGES
	icon_state = "bandage1_tesh"
	species_allowed = ACCESSORY_TESHARI

/datum/sprite_accessory/marking/bandage/l_hand/l_hand_2
	name = "Bandage, Left Hand 2"
	category = MARKING_CATEGORY_BANDAGES
	icon_state = "bandage2"

/datum/sprite_accessory/marking/bandage/l_hand/l_hand_2/teshari
	name = "Bandage, Left Hand 2 (Teshari)"
	category = MARKING_CATEGORY_BANDAGES
	icon_state = "bandage2_tesh"
	species_allowed = ACCESSORY_TESHARI

/datum/sprite_accessory/marking/bandage/l_hand/l_hand3
	name = "Bandage, Left Hand 3"
	category = MARKING_CATEGORY_BANDAGES
	icon_state = "bandage3"

/datum/sprite_accessory/marking/bandage/r_arm
	name = "Bandage, Right Arm 1"
	category = MARKING_CATEGORY_BANDAGES
	icon_state = "bandage1"
	body_parts = list(BP_R_ARM)

/datum/sprite_accessory/marking/bandage/r_arm/teshari
	name = "Bandage, Right Arm 1 (Teshari)"
	category = MARKING_CATEGORY_BANDAGES
	icon_state = "bandage1_tesh"
	species_allowed = ACCESSORY_TESHARI

/datum/sprite_accessory/marking/bandage/r_arm/r_arm2
	name = "Bandage, Right Arm 2"
	category = MARKING_CATEGORY_BANDAGES
	icon_state = "bandage2"

/datum/sprite_accessory/marking/bandage/r_arm/r_arm2/teshari
	name = "Bandage, Right Arm 2 (Teshari)"
	category = MARKING_CATEGORY_BANDAGES
	icon_state = "bandage2_tesh"
	species_allowed = ACCESSORY_TESHARI

/datum/sprite_accessory/marking/bandage/r_arm/r_arm3
	name = "Bandage, Right Arm 3"
	category = MARKING_CATEGORY_BANDAGES
	icon_state = "bandage3"

/datum/sprite_accessory/marking/bandage/r_arm/r_arm3/teshari
	name = "Bandage, Right Arm 3 (Teshari)"
	category = MARKING_CATEGORY_BANDAGES
	icon_state = "bandage3_tesh"
	species_allowed = ACCESSORY_TESHARI

/datum/sprite_accessory/marking/bandage/r_hand
	name = "Bandage, Right Hand 1"
	category = MARKING_CATEGORY_BANDAGES
	icon_state = "bandage1"
	body_parts = list(BP_R_HAND)

/datum/sprite_accessory/marking/bandage/r_hand/teshari
	name = "Bandage, Right Hand 1 (Teshari)"
	category = MARKING_CATEGORY_BANDAGES
	icon_state = "bandage1_tesh"
	species_allowed = ACCESSORY_TESHARI

/datum/sprite_accessory/marking/bandage/r_hand/r_hand2
	name = "Bandage, Right Hand 2"
	category = MARKING_CATEGORY_BANDAGES
	icon_state = "bandage2"

/datum/sprite_accessory/marking/bandage/r_hand/r_hand2/teshari
	name = "Bandage, Right Hand 2 (Teshari)"
	category = MARKING_CATEGORY_BANDAGES
	icon_state = "bandage2_tesh"
	species_allowed = ACCESSORY_TESHARI

/datum/sprite_accessory/marking/bandage/r_hand/r_hand3
	name = "Bandage, Right Hand 3"
	category = MARKING_CATEGORY_BANDAGES
	icon_state = "bandage3"

/datum/sprite_accessory/marking/bandage/l_leg
	name = "Bandage, Left Leg 1"
	category = MARKING_CATEGORY_BANDAGES
	icon_state = "bandage1"
	body_parts = list(BP_L_LEG)

/datum/sprite_accessory/marking/bandage/l_leg/teshari
	name = "Bandage, Left Leg 1 (Teshari)"
	category = MARKING_CATEGORY_BANDAGES
	icon_state = "bandage1_tesh"
	species_allowed = ACCESSORY_TESHARI

/datum/sprite_accessory/marking/bandage/l_leg/l_leg2
	name = "Bandage, Left Leg 2"
	category = MARKING_CATEGORY_BANDAGES
	icon_state = "bandage2"

/datum/sprite_accessory/marking/bandage/l_leg/l_leg2/teshari
	name = "Bandage, Left Leg 2 (Teshari)"
	category = MARKING_CATEGORY_BANDAGES
	icon_state = "bandage2_tesh"
	species_allowed = ACCESSORY_TESHARI

/datum/sprite_accessory/marking/bandage/l_leg/l_leg3
	name = "Bandage, Left Leg 3"
	category = MARKING_CATEGORY_BANDAGES
	icon_state = "bandage3"

/datum/sprite_accessory/marking/bandage/l_leg/l_leg3/teshari
	name = "Bandage, Left Leg 3 (Teshari)"
	category = MARKING_CATEGORY_BANDAGES
	icon_state = "bandage3_tesh"
	species_allowed = ACCESSORY_TESHARI

/datum/sprite_accessory/marking/bandage/l_foot
	name = "Bandage, Left Foot 1"
	category = MARKING_CATEGORY_BANDAGES
	icon_state = "bandage1"
	body_parts = list(BP_L_FOOT)

/datum/sprite_accessory/marking/bandage/l_foot/teshari
	name = "Bandage, Left Foot 1 (Teshari)"
	category = MARKING_CATEGORY_BANDAGES
	icon_state = "bandage1_tesh"
	species_allowed = ACCESSORY_TESHARI

/datum/sprite_accessory/marking/bandage/l_foot/l_foot_2
	name = "Bandage, Left Foot 2"
	category = MARKING_CATEGORY_BANDAGES
	icon_state = "bandage2"

/datum/sprite_accessory/marking/bandage/l_foot/l_foot_2/teshari
	name = "Bandage, Left Foot 2 (Teshari)"
	category = MARKING_CATEGORY_BANDAGES
	icon_state = "bandage2_tesh"
	species_allowed = ACCESSORY_TESHARI

/datum/sprite_accessory/marking/bandage/l_foot/l_foot_3
	name = "Bandage, Left Foot 3"
	category = MARKING_CATEGORY_BANDAGES
	icon_state = "bandage3"

/datum/sprite_accessory/marking/bandage/l_foot/l_foot_3/teshari
	name = "Bandage, Left Foot 3 (Teshari)"
	category = MARKING_CATEGORY_BANDAGES
	icon_state = "bandage3_tesh"
	species_allowed = ACCESSORY_TESHARI

/datum/sprite_accessory/marking/bandage/r_leg
	name = "Bandage, Right Leg 1"
	category = MARKING_CATEGORY_BANDAGES
	icon_state = "bandage1"
	body_parts = list(BP_R_LEG)

/datum/sprite_accessory/marking/bandage/r_leg/teshari
	name = "Bandage, Right Leg 1 (Teshari)"
	category = MARKING_CATEGORY_BANDAGES
	icon_state = "bandage1_tesh"
	species_allowed = ACCESSORY_TESHARI

/datum/sprite_accessory/marking/bandage/r_leg/r_leg2
	name = "Bandage, Right Leg 2"
	category = MARKING_CATEGORY_BANDAGES
	icon_state = "bandage2"

/datum/sprite_accessory/marking/bandage/r_leg/r_leg2/teshari
	name = "Bandage, Right Leg 2 (Teshari)"
	category = MARKING_CATEGORY_BANDAGES
	icon_state = "bandage2_tesh"
	species_allowed = ACCESSORY_TESHARI

/datum/sprite_accessory/marking/bandage/r_leg/r_leg3
	name = "Bandage, Right Leg 3"
	category = MARKING_CATEGORY_BANDAGES
	icon_state = "bandage3"

/datum/sprite_accessory/marking/bandage/r_leg/r_leg3/teshari
	name = "Bandage, Right Leg 3 (Teshari)"
	category = MARKING_CATEGORY_BANDAGES
	icon_state = "bandage3_tesh"
	species_allowed = ACCESSORY_TESHARI

/datum/sprite_accessory/marking/bandage/r_foot
	name = "Bandage, Right Foot 1"
	category = MARKING_CATEGORY_BANDAGES
	icon_state = "bandage1"
	body_parts = list(BP_R_FOOT)

/datum/sprite_accessory/marking/bandage/r_foot/teshari
	name = "Bandage, Right Foot 1 (Teshari)"
	category = MARKING_CATEGORY_BANDAGES
	icon_state = "bandage1_tesh"
	species_allowed = ACCESSORY_TESHARI

/datum/sprite_accessory/marking/bandage/r_foot/r_foot2
	name = "Bandage, Right Foot 2"
	category = MARKING_CATEGORY_BANDAGES
	icon_state = "bandage2"

/datum/sprite_accessory/marking/bandage/r_foot/r_foot2/teshari
	name = "Bandage, Right Foot 2 (Teshari)"
	category = MARKING_CATEGORY_BANDAGES
	icon_state = "bandage2_tesh"
	species_allowed = ACCESSORY_TESHARI

/datum/sprite_accessory/marking/bandage/r_foot/r_foot3
	name = "Bandage, Right Foot 3"
	category = MARKING_CATEGORY_BANDAGES
	icon_state = "bandage3"

/datum/sprite_accessory/marking/bandage/r_foot/r_foot3/teshari
	name = "Bandage, Right Foot 3 (Teshari)"
	category = MARKING_CATEGORY_BANDAGES
	icon_state = "bandage3_tesh"
	species_allowed = ACCESSORY_TESHARI

//Vox Exclusives
/datum/sprite_accessory/marking/vox
	name = "Vox Beak"
	category = MARKING_CATEGORY_BEAKS
	icon = 'icons/mob/human_races/markings_vox.dmi'
	icon_state = "vox_beak"
	species_allowed = ACCESSORY_VOX
	color_blend_mode = ICON_MULTIPLY
	body_parts = list(BP_HEAD)

/datum/sprite_accessory/marking/vox/voxclaws
	name = "Vox Claws"
	category = MARKING_CATEGORY_FULL_BODY
	icon_state = "Voxclaws"
	color_blend_mode = ICON_MULTIPLY
	body_parts = list(BP_L_FOOT,BP_R_FOOT,BP_L_HAND,BP_R_HAND)

/datum/sprite_accessory/marking/vox/vox_alt
	name = "Vox Body (Alternate)"
	category = MARKING_CATEGORY_FULL_BODY
	icon_state = "bay_vox"
	body_parts = list(BP_L_FOOT,BP_R_FOOT,BP_L_LEG,BP_R_LEG,BP_L_ARM,BP_R_ARM,BP_L_HAND,BP_R_HAND,BP_TORSO,BP_GROIN,BP_HEAD)

/datum/sprite_accessory/marking/vox/vox_alt_eyes
	name = "Vox Eyes (Alternate)"
	category = MARKING_CATEGORY_EYES
	icon_state = "bay_vox_eyes"
	body_parts = list(BP_HEAD)

/datum/sprite_accessory/marking/vox/voxscales
	name = "Vox Scales (Alternate)"
	category = MARKING_CATEGORY_FULL_BODY
	icon_state = "Voxscales"
	color_blend_mode = ICON_MULTIPLY
	body_parts = list(BP_R_ARM,BP_L_ARM,BP_R_HAND,BP_L_HAND,BP_R_LEG,BP_L_LEG,BP_R_FOOT,BP_L_FOOT)

/datum/sprite_accessory/marking/vox/dinomuzzle
	name = "Vox Dinosaur Muzzle"
	category = MARKING_CATEGORY_SNOUTS
	icon_state = "vox_muzzle"
	color_blend_mode = ICON_MULTIPLY
	body_parts = list(BP_HEAD)

/datum/sprite_accessory/marking/vr_inner_thigh
	name = "Inner Thighs"
	category = MARKING_CATEGORY_LEGS
	icon_state = "inner_thigh"
	color_blend_mode = ICON_MULTIPLY
	body_parts = list(BP_L_LEG,BP_R_LEG)

/datum/sprite_accessory/marking/vr_inner_arms
	name = "Inner Arms"
	category = MARKING_CATEGORY_ARMS
	icon_state = "inner_arm"
	color_blend_mode = ICON_MULTIPLY
	body_parts = list(BP_L_ARM,BP_R_ARM)

/datum/sprite_accessory/marking/vr_vulp_belly
	name = "Belly Fur (Vulp)"
	category = MARKING_CATEGORY_TORSO
	icon_state = "vulp_belly"
	color_blend_mode = ICON_MULTIPLY
	body_parts = list(BP_TORSO,BP_GROIN)

/datum/sprite_accessory/marking/vr_vulp_fullbelly
	name = "Full Belly Fur (Vulp)"
	category = MARKING_CATEGORY_TORSO
	icon_state = "vulp_fullbelly"
	color_blend_mode = ICON_MULTIPLY
	body_parts = list(BP_TORSO,BP_GROIN)

/datum/sprite_accessory/marking/vr_vulp_fullbellyplus
	name = "Full Wide Chest Fur (Vulp)"
	category = MARKING_CATEGORY_TORSO
	icon_state = "vulp_fullchestplus"
	color_blend_mode = ICON_MULTIPLY
	body_parts = list(BP_TORSO,BP_GROIN)

/datum/sprite_accessory/marking/vr_vulp_crest
	name = "Belly Crest (Vulp)"
	category = MARKING_CATEGORY_TORSO
	icon_state = "vulp_crest"
	color_blend_mode = ICON_MULTIPLY
	body_parts = list(BP_TORSO,BP_GROIN)

/datum/sprite_accessory/marking/vr_vulp_nose
	name = "Nose (Vulp)"
	category = MARKING_CATEGORY_MOUTH
	icon_state = "vulp_nose"
	color_blend_mode = ICON_MULTIPLY
	body_parts = list(BP_HEAD)

/datum/sprite_accessory/marking/vr_vulp_short_nose
	name = "Nose, Short (Vulp)"
	category = MARKING_CATEGORY_MOUTH
	icon_state = "vulp_short_nose"
	color_blend_mode = ICON_MULTIPLY
	body_parts = list(BP_HEAD)

/datum/sprite_accessory/marking/vr_snoutstripe
	name = "Snout Stripe (Vulp)"
	category = MARKING_CATEGORY_SNOUTS
	icon_state = "snoutstripe"
	color_blend_mode = ICON_MULTIPLY
	body_parts = list(BP_HEAD)

/datum/sprite_accessory/marking/vr_vulp_face
	name = "Face (Vulp)"
	category = MARKING_CATEGORY_FACE
	icon_state = "vulp_face"
	color_blend_mode = ICON_MULTIPLY
	body_parts = list(BP_HEAD)

/datum/sprite_accessory/marking/vr_vulp_facealt
	name = "Face, Alt. (Vulp)"
	category = MARKING_CATEGORY_FACE
	icon_state = "vulp_facealt"
	color_blend_mode = ICON_MULTIPLY
	body_parts = list(BP_HEAD)

/datum/sprite_accessory/marking/vr_vulp_earsface
	name = "Ears and Face (Vulp)"
	category = MARKING_CATEGORY_FACE
	icon_state = "vulp_earsface"
	color_blend_mode = ICON_MULTIPLY
	body_parts = list(BP_HEAD)

/datum/sprite_accessory/marking/vr_vulp_all
	name = "All Head Highlights (Vulp)"
	category = MARKING_CATEGORY_FACE
	icon_state = "vulp_all"
	color_blend_mode = ICON_MULTIPLY
	body_parts = list(BP_HEAD)

/datum/sprite_accessory/marking/vr_sergal_full
	name = "Sergal Markings"
	category = MARKING_CATEGORY_FULL_BODY
	icon_state = "sergal_full"
	color_blend_mode = ICON_MULTIPLY
	body_parts = list(BP_L_FOOT,BP_R_FOOT,BP_L_LEG,BP_R_LEG,BP_L_ARM,BP_R_ARM,BP_L_HAND,BP_R_HAND,BP_GROIN,BP_TORSO,BP_HEAD)
	//species_allowed = ACCESSORY_SERGAL			//Removing Polaris whitelits

/datum/sprite_accessory/marking/vr_sergal_full_female
	name = "Sergal Markings (Female)"
	category = MARKING_CATEGORY_FULL_BODY
	icon_state = "sergal_full_female"
	color_blend_mode = ICON_MULTIPLY
	body_parts = list(BP_L_FOOT,BP_R_FOOT,BP_L_LEG,BP_R_LEG,BP_L_ARM,BP_R_ARM,BP_L_HAND,BP_R_HAND,BP_GROIN,BP_TORSO,BP_HEAD)
	//("Sergal")

/datum/sprite_accessory/marking/vr_monoeye
	name = "Monoeye"
	category = MARKING_CATEGORY_EYES
	icon_state = "monoeye"
	body_parts = list(BP_HEAD)

/datum/sprite_accessory/marking/vr_spidereyes
	name = "Spider Eyes"
	category = MARKING_CATEGORY_EYES
	icon_state = "spidereyes"
	body_parts = list(BP_HEAD)

/datum/sprite_accessory/marking/vr_sergaleyes
	name = "Sergal Eyes"
	category = MARKING_CATEGORY_EYES
	icon_state = "eyes_sergal"
	body_parts = list(BP_HEAD)

/datum/sprite_accessory/marking/vr_closedeyes
	name = "Closed Eyes"
	category = MARKING_CATEGORY_EYES
	icon_state = "eyes_closed"
	body_parts = list(BP_HEAD)

/datum/sprite_accessory/marking/vr_brows
	name = "Eyebrows"
	category = MARKING_CATEGORY_EYES
	icon_state = "brows"
	color_blend_mode = ICON_MULTIPLY
	body_parts = list(BP_HEAD)

/datum/sprite_accessory/marking/vr_nevrean_female
	name = "Nevrean Beak (Female)"
	category = MARKING_CATEGORY_BEAKS
	icon_state = "nevrean_f"
	body_parts = list(BP_HEAD)
	color_blend_mode = ICON_MULTIPLY
	gender = FEMALE

/datum/sprite_accessory/marking/vr_nevrean_male
	name = "Nevrean Beak (Male)"
	category = MARKING_CATEGORY_BEAKS
	icon_state = "nevrean_m"
	body_parts = list(BP_HEAD)
	color_blend_mode = ICON_MULTIPLY
	gender = MALE

/datum/sprite_accessory/marking/vr_spots
	name = "Spots"
	category = MARKING_CATEGORY_FULL_BODY
	icon_state = "spots"
	body_parts = list(BP_L_FOOT,BP_R_FOOT,BP_L_LEG,BP_R_LEG,BP_L_ARM,BP_R_ARM,BP_L_HAND,BP_R_HAND,BP_GROIN,BP_TORSO)

/datum/sprite_accessory/marking/vr_shaggy_mane
	name = "Shaggy Mane/Feathers"
	category = MARKING_CATEGORY_TORSO
	icon_state = "shaggy"
	color_blend_mode = ICON_MULTIPLY
	body_parts = list(BP_TORSO)

/datum/sprite_accessory/marking/vr_jagged_teeth
	name = "Jagged Teeth"
	category = MARKING_CATEGORY_MOUTH
	icon_state = "jagged"
	body_parts = list(BP_HEAD)

/datum/sprite_accessory/marking/vr_blank_face
	name = "Blank Round Face (Use with Monster Mouth)"
	category = MARKING_CATEGORY_FACE
	icon_state = "blankface"
	color_blend_mode = ICON_MULTIPLY
	body_parts = list(BP_HEAD)

/datum/sprite_accessory/marking/vr_monster_mouth
	name = "Monster Mouth"
	category = MARKING_CATEGORY_MOUTH
	icon_state = "monster"
	body_parts = list(BP_HEAD)

/datum/sprite_accessory/marking/vr_saber_teeth
	name = "Saber Teeth"
	category = MARKING_CATEGORY_MOUTH
	icon_state = "saber"
	body_parts = list(BP_HEAD)

/datum/sprite_accessory/marking/vr_fangs
	name = "Fangs"
	category = MARKING_CATEGORY_MOUTH
	icon_state = "fangs"
	body_parts = list(BP_HEAD)

/datum/sprite_accessory/marking/vr_tusks
	name = "Tusks"
	category = MARKING_CATEGORY_MOUTH
	icon_state = "tusks"
	body_parts = list(BP_HEAD)

/datum/sprite_accessory/marking/vr_otie_face
	name = "Otie Face"
	category = MARKING_CATEGORY_FACE
	icon_state = "otieface"
	color_blend_mode = ICON_MULTIPLY
	body_parts = list(BP_HEAD)

/datum/sprite_accessory/marking/vr_otie_nose
	name = "Otie Nose"
	category = MARKING_CATEGORY_MOUTH
	icon_state = "otie_nose"
	color_blend_mode = ICON_MULTIPLY
	body_parts = list(BP_HEAD)

/datum/sprite_accessory/marking/vr_otienose_lite
	name = "Short Otie Nose"
	category = MARKING_CATEGORY_MOUTH
	icon_state = "otienose_lite"
	color_blend_mode = ICON_MULTIPLY
	body_parts = list(BP_HEAD)

/datum/sprite_accessory/marking/vr_backstripes
	name = "Back Stripes"
	category = MARKING_CATEGORY_FULL_BODY
	icon_state = "otiestripes"
	color_blend_mode = ICON_MULTIPLY
	body_parts = list(BP_TORSO,BP_HEAD)

/datum/sprite_accessory/marking/vr_belly_butt
	name = "Belly and Butt"
	category = MARKING_CATEGORY_TORSO
	icon_state = "bellyandbutt"
	color_blend_mode = ICON_MULTIPLY
	body_parts = list(BP_GROIN,BP_TORSO)

/datum/sprite_accessory/marking/vr_fingers_toes
	name = "Fingers and Toes"
	category = MARKING_CATEGORY_FULL_BODY
	icon_state = "fingerstoes"
	color_blend_mode = ICON_MULTIPLY
	body_parts = list(BP_L_FOOT,BP_R_FOOT,BP_L_HAND,BP_R_HAND)

/datum/sprite_accessory/marking/vr_otie_socks
	name = "Fingerless Socks"
	category = MARKING_CATEGORY_FULL_BODY
	icon_state = "otiesocks"
	color_blend_mode = ICON_MULTIPLY
	body_parts = list(BP_L_FOOT,BP_R_FOOT,BP_L_LEG,BP_R_LEG,BP_L_ARM,BP_R_ARM,BP_L_HAND,BP_R_HAND)

/datum/sprite_accessory/marking/vr_corvid_beak
	name = "Corvid Beak"
	category = MARKING_CATEGORY_BEAKS
	icon_state = "corvidbeak"
	color_blend_mode = ICON_MULTIPLY
	body_parts = list(BP_HEAD)

/datum/sprite_accessory/marking/vr_corvid_belly
	name = "Corvid Belly"
	category = MARKING_CATEGORY_FULL_BODY
	icon_state = "corvidbelly"
	color_blend_mode = ICON_MULTIPLY
	body_parts = list(BP_GROIN,BP_TORSO,BP_HEAD)

/datum/sprite_accessory/marking/vr_cow_body
	name = "Cow Markings"
	category = MARKING_CATEGORY_FULL_BODY
	icon_state = "cowbody"
	color_blend_mode = ICON_MULTIPLY
	body_parts = list(BP_L_FOOT,BP_R_FOOT,BP_L_LEG,BP_R_LEG,BP_L_ARM,BP_R_ARM,BP_L_HAND,BP_R_HAND,BP_GROIN,BP_TORSO,BP_HEAD)

/datum/sprite_accessory/marking/vr_cow_nose
	name = "Cow Nose"
	category = MARKING_CATEGORY_MOUTH
	icon_state = "cownose"
	color_blend_mode = ICON_MULTIPLY
	body_parts = list(BP_HEAD)

/datum/sprite_accessory/marking/vr_zmask
	name = "Eye Mask"
	category = MARKING_CATEGORY_EYES
	icon_state = "zmask"
	color_blend_mode = ICON_MULTIPLY
	body_parts = list(BP_HEAD)

/datum/sprite_accessory/marking/vr_zbody
	name = "Thick Jagged Stripes"
	category = MARKING_CATEGORY_TORSO
	icon_state = "zbody"
	color_blend_mode = ICON_MULTIPLY
	body_parts = list(BP_L_LEG,BP_R_LEG,BP_GROIN,BP_TORSO)

/datum/sprite_accessory/marking/vr_znose
	name = "Jagged Snout"
	category = MARKING_CATEGORY_SNOUTS
	icon_state = "znose"
	color_blend_mode = ICON_MULTIPLY
	body_parts = list(BP_HEAD)

/datum/sprite_accessory/marking/vr_otter_nose
	name = "Otter Nose"
	category = MARKING_CATEGORY_MOUTH
	icon_state = "otternose"
	color_blend_mode = ICON_MULTIPLY
	body_parts = list(BP_HEAD)

/datum/sprite_accessory/marking/vr_otter_face
	name = "Otter Face"
	category = MARKING_CATEGORY_FACE
	icon_state = "otterface"
	color_blend_mode = ICON_MULTIPLY
	body_parts = list(BP_HEAD)

/datum/sprite_accessory/marking/vr_deer_face
	name = "Deer Face"
	category = MARKING_CATEGORY_FACE
	icon_state = "deerface"
	color_blend_mode = ICON_MULTIPLY
	body_parts = list(BP_HEAD)

/datum/sprite_accessory/marking/vr_sharkface
	name = "Akula Snout"
	category = MARKING_CATEGORY_SNOUTS
	icon_state = "sharkface"
	color_blend_mode = ICON_MULTIPLY
	body_parts = list(BP_HEAD)

/datum/sprite_accessory/marking/vr_sheppy_face
	name = "Shepherd Snout"
	category = MARKING_CATEGORY_SNOUTS
	icon_state = "shepface"
	color_blend_mode = ICON_MULTIPLY
	body_parts = list(BP_HEAD)

/datum/sprite_accessory/marking/vr_sheppy_back
	name = "Shepherd Back"
	category = MARKING_CATEGORY_TORSO
	icon_state = "shepback"
	color_blend_mode = ICON_MULTIPLY
	body_parts = list(BP_TORSO,BP_GROIN)

/datum/sprite_accessory/marking/vr_zorren_belly_male
	name = "Zorren Male Torso"
	category = MARKING_CATEGORY_TORSO
	icon_state = "zorren_belly"
	color_blend_mode = ICON_MULTIPLY
	body_parts = list(BP_TORSO,BP_GROIN)

/datum/sprite_accessory/marking/vr_zorren_belly_female
	name = "Zorren Female Torso"
	category = MARKING_CATEGORY_TORSO
	icon_state = "zorren_belly_female"
	color_blend_mode = ICON_MULTIPLY
	body_parts = list(BP_TORSO,BP_GROIN)

/datum/sprite_accessory/marking/vr_zorren_back_patch
	name = "Zorren Back Patch"
	category = MARKING_CATEGORY_TORSO
	icon_state = "zorren_backpatch"
	color_blend_mode = ICON_MULTIPLY
	body_parts = list(BP_TORSO)

/datum/sprite_accessory/marking/vr_zorren_face_male
	name = "Zorren Male Face"
	category = MARKING_CATEGORY_FACE
	icon_state = "zorren_face"
	color_blend_mode = ICON_MULTIPLY
	body_parts = list(BP_HEAD)
	gender = MALE

/datum/sprite_accessory/marking/vr_zorren_face_female
	name = "Zorren Female Face"
	category = MARKING_CATEGORY_FACE
	icon_state = "zorren_face_female"
	color_blend_mode = ICON_MULTIPLY
	body_parts = list(BP_HEAD)
	gender = FEMALE

/datum/sprite_accessory/marking/vr_zorren_muzzle_male
	name = "Zorren Male Muzzle"
	category = MARKING_CATEGORY_SNOUTS
	icon_state = "zorren_muzzle"
	color_blend_mode = ICON_MULTIPLY
	body_parts = list(BP_HEAD)
	gender = MALE

/datum/sprite_accessory/marking/vr_zorren_muzzle_female
	name = "Zorren Female Muzzle"
	category = MARKING_CATEGORY_SNOUTS
	icon_state = "zorren_muzzle_female"
	color_blend_mode = ICON_MULTIPLY
	body_parts = list(BP_HEAD)
	gender = FEMALE

/datum/sprite_accessory/marking/vr_zorren_socks
	name = "Zorren Socks"
	category = MARKING_CATEGORY_FULL_BODY
	icon_state = "zorren_socks"
	color_blend_mode = ICON_MULTIPLY
	body_parts = list(BP_L_FOOT,BP_R_FOOT,BP_L_LEG,BP_R_LEG,BP_L_ARM,BP_R_ARM,BP_L_HAND,BP_R_HAND)

/datum/sprite_accessory/marking/vr_zorren_longsocks
	name = "Zorren Longsocks"
	category = MARKING_CATEGORY_FULL_BODY
	icon_state = "zorren_longsocks"
	color_blend_mode = ICON_MULTIPLY
	body_parts = list(BP_L_FOOT,BP_R_FOOT,BP_L_LEG,BP_R_LEG,BP_L_ARM,BP_R_ARM,BP_L_HAND,BP_R_HAND)

/datum/sprite_accessory/marking/vr_tesh_feathers
	name = "Teshari Feathers"
	category = MARKING_CATEGORY_FULL_BODY
	icon_state = "tesh-feathers"
	color_blend_mode = ICON_MULTIPLY
	body_parts = list(BP_L_FOOT,BP_R_FOOT,BP_L_HAND,BP_R_HAND)
	species_allowed = ACCESSORY_TESHARI

/datum/sprite_accessory/marking/vr_harpy_feathers
	name = "Rapala Leg Feather"
	category = MARKING_CATEGORY_LEGS
	icon_state = "harpy-feathers"
	color_blend_mode = ICON_MULTIPLY
	body_parts = list(BP_L_LEG,BP_R_LEG)

/datum/sprite_accessory/marking/vr_harpy_legs
	name = "Rapala Leg Coloring"
	category = MARKING_CATEGORY_LEGS
	icon_state = "harpy-leg"
	color_blend_mode = ICON_MULTIPLY
	body_parts = list(BP_L_FOOT,BP_R_FOOT,BP_L_LEG,BP_R_LEG)

/datum/sprite_accessory/marking/vr_chooves
	name = "Cloven Hooves"
	category = MARKING_CATEGORY_LEGS
	icon_state = "chooves"
	color_blend_mode = ICON_MULTIPLY
	body_parts = list(BP_L_FOOT,BP_R_FOOT)

/datum/sprite_accessory/marking/vr_topscars
	name = "Top Surgery Scars"
	category = MARKING_CATEGORY_SCARS
	icon_state = "topscars"
	color_blend_mode = ICON_MULTIPLY
	body_parts = list(BP_TORSO)

/datum/sprite_accessory/marking/vr_body_tonage
	name = "Body Tonage"
	category = MARKING_CATEGORY_SHAPE
	icon_state = "tonage"
	color_blend_mode = ICON_MULTIPLY
	body_parts = list(BP_TORSO)

/datum/sprite_accessory/marking/vr_body_tone
	name = "Body Toning (High Contrast)"
	category = MARKING_CATEGORY_SHAPE
	icon_state = "btone"
	body_parts = list(BP_L_FOOT,BP_R_FOOT,BP_L_LEG,BP_R_LEG,BP_L_ARM,BP_R_ARM,BP_L_HAND,BP_R_HAND,BP_GROIN,BP_TORSO)

/datum/sprite_accessory/marking/vr_gloss
	name = "Full Body Gloss"
	category = MARKING_CATEGORY_FULL_BODY
	icon_state = "gloss"
	color_blend_mode = ICON_MULTIPLY
	body_parts = list(BP_L_FOOT,BP_R_FOOT,BP_L_LEG,BP_R_LEG,BP_L_ARM,BP_R_ARM,BP_L_HAND,BP_R_HAND,BP_GROIN,BP_TORSO,BP_HEAD)

/datum/sprite_accessory/marking/bust_definition
	name = "Bust Definition"
	category = MARKING_CATEGORY_SHAPE
	icon_state = "bust_def"
	color_blend_mode = ICON_MULTIPLY
	body_parts = list(BP_TORSO)

/datum/sprite_accessory/marking/bust_definition_light
	name = "Bust Definition Translucent"
	category = MARKING_CATEGORY_SHAPE
	icon_state = "bust_def_light"
	color_blend_mode = ICON_MULTIPLY
	body_parts = list(BP_TORSO)

/datum/sprite_accessory/marking/bust_definition_outline
	name = "Bust Definition Outline Only"
	category = MARKING_CATEGORY_SHAPE
	icon_state = "bust_def_outline"
	color_blend_mode = ICON_MULTIPLY
	body_parts = list(BP_TORSO)

/datum/sprite_accessory/marking/bustier_definition
	name = "Bustier Definition"
	category = MARKING_CATEGORY_SHAPE
	icon_state = "bust_def2"
	color_blend_mode = ICON_MULTIPLY
	body_parts = list(BP_TORSO)

/datum/sprite_accessory/marking/bustier_definition_light
	name = "Bustier Definition Translucent"
	category = MARKING_CATEGORY_SHAPE
	icon_state = "bust_def2_light"
	color_blend_mode = ICON_MULTIPLY
	body_parts = list(BP_TORSO)

/datum/sprite_accessory/marking/bustier_definition_outline
	name = "Bustier Definition Outline Only"
	category = MARKING_CATEGORY_SHAPE
	icon_state = "bust_def2_outline"
	color_blend_mode = ICON_MULTIPLY
	body_parts = list(BP_TORSO)

/datum/sprite_accessory/marking/abs_definition
	name = "Abs Definition"
	category = MARKING_CATEGORY_SHAPE
	icon_state = "abs"
	color_blend_mode = ICON_MULTIPLY
	body_parts = list(BP_TORSO)

/datum/sprite_accessory/marking/bust_nips
	name = "Nipples"
	category = MARKING_CATEGORY_SHAPE
	icon_state = "nips"
	color_blend_mode = ICON_MULTIPLY
	body_parts = list(BP_TORSO)

/datum/sprite_accessory/marking/bust_nips_lower
	name = "Nipples (Lower)"
	category = MARKING_CATEGORY_SHAPE
	icon_state = "nips2"
	color_blend_mode = ICON_MULTIPLY
	body_parts = list(BP_TORSO)

/datum/sprite_accessory/marking/bust_nips_closer
	name = "Nipples (Closer)"
	category = MARKING_CATEGORY_SHAPE
	icon_state = "nips3"
	color_blend_mode = ICON_MULTIPLY
	body_parts = list(BP_TORSO)

/datum/sprite_accessory/marking/vr_eboop_panels
	name = "Eggnerd FBP Panels"
	category = MARKING_CATEGORY_SYNTHETIC
	icon_state = "eboop"
	color_blend_mode = ICON_MULTIPLY
	body_parts = list(BP_L_FOOT,BP_R_FOOT,BP_L_LEG,BP_R_LEG,BP_L_ARM,BP_R_ARM,BP_L_HAND,BP_R_HAND,BP_GROIN,BP_TORSO,BP_HEAD)

/datum/sprite_accessory/marking/vr_osocks_complete
	name = "Modular Longsocks"
	category = MARKING_CATEGORY_FULL_BODY
	icon_state = "osocks"
	color_blend_mode = ICON_MULTIPLY
	body_parts = list(BP_R_ARM,BP_R_HAND,BP_L_ARM,BP_L_HAND,BP_R_FOOT,BP_R_LEG,BP_L_FOOT,BP_L_LEG)

/datum/sprite_accessory/marking/vr_gradient
	name = "Gradient (Arms and Legs)"
	category = MARKING_CATEGORY_FULL_BODY
	icon_state = "gradient"
	color_blend_mode = ICON_MULTIPLY
	body_parts = list(BP_R_ARM,BP_R_HAND,BP_L_ARM,BP_L_HAND,BP_R_FOOT,BP_R_LEG,BP_L_FOOT,BP_L_LEG)

/datum/sprite_accessory/marking/vr_animeeyesinner
	name = "Anime Eyes Inner"
	category = MARKING_CATEGORY_EYES
	icon_state = "animeeyesinner"
	body_parts = list(BP_HEAD)

/datum/sprite_accessory/marking/vr_animeeyesouter
	name = "Anime Eyes Outer"
	category = MARKING_CATEGORY_EYES
	icon_state = "animeeyesouter"
	body_parts = list(BP_HEAD)

/datum/sprite_accessory/marking/vr_panda_eye_marks
	name = "Panda Eye Markings"
	category = MARKING_CATEGORY_EYES
	icon_state = "eyes_panda"
	body_parts = list(BP_HEAD)

/datum/sprite_accessory/marking/vr_catwomantorso
	name = "Catwoman Chest Stripes"
	category = MARKING_CATEGORY_TORSO
	icon_state = "catwomanchest"
	color_blend_mode = ICON_MULTIPLY
	body_parts = list(BP_TORSO)

/datum/sprite_accessory/marking/vr_catwomangroin
	name = "Catwoman Groin Stripes"
	category = MARKING_CATEGORY_TORSO
	icon_state = "catwomangroin"
	color_blend_mode = ICON_MULTIPLY
	body_parts = list(BP_GROIN)

/datum/sprite_accessory/marking/vr_catwoman_rleg
	name = "Catwoman Right Leg Stripes"
	category = MARKING_CATEGORY_LEGS
	icon_state = "catwomanright"
	color_blend_mode = ICON_MULTIPLY
	body_parts = list(BP_R_LEG)

/datum/sprite_accessory/marking/vr_catwoman_lleg
	name = "Catwoman Left Leg Stripes"
	category = MARKING_CATEGORY_LEGS
	icon_state = "catwomanleft"
	color_blend_mode = ICON_MULTIPLY
	body_parts = list(BP_L_LEG)

/datum/sprite_accessory/marking/vr_teshi_small_feathers
	name = "Teshari Small Wingfeathers"
	category = MARKING_CATEGORY_FULL_BODY
	icon_state = "teshi_sf"
	color_blend_mode = ICON_MULTIPLY
	body_parts = list(BP_L_FOOT,BP_R_FOOT,BP_L_HAND,BP_R_HAND,BP_TORSO)
	species_allowed = ACCESSORY_TESHARI

/datum/sprite_accessory/marking/vr_spirit_lights
	name = "Ward - Spirit FBP Lights"
	category = MARKING_CATEGORY_SYNTHETIC
	icon_state = "lights"
	color_blend_mode = ICON_MULTIPLY
	body_parts = list(BP_L_LEG,BP_R_LEG,BP_L_ARM,BP_R_ARM,BP_L_HAND,BP_R_HAND,BP_TORSO,BP_HEAD)

/datum/sprite_accessory/marking/vr_spirit_panels
	name = "Ward - Spirit FBP Panels"
	category = MARKING_CATEGORY_SYNTHETIC
	icon_state = "panels"
	color_blend_mode = ICON_MULTIPLY
	body_parts = list(BP_L_FOOT,BP_R_FOOT,BP_L_LEG,BP_R_LEG,BP_L_ARM,BP_R_ARM,BP_L_HAND,BP_R_HAND,BP_GROIN,BP_TORSO,BP_HEAD)

/datum/sprite_accessory/marking/vr_tentacle_head
	name = "Squid Head"
	category = MARKING_CATEGORY_FACE
	icon_state = "tentaclehead"
	color_blend_mode = ICON_MULTIPLY
	body_parts = list(BP_HEAD)

/datum/sprite_accessory/marking/vr_tentacle_mouth
	name = "Tentacle Mouth"
	category = MARKING_CATEGORY_MOUTH
	icon_state = "tentaclemouth"
	color_blend_mode = ICON_MULTIPLY
	body_parts = list(BP_HEAD)

/datum/sprite_accessory/marking/vr_rosette
	name = "Rosettes"
	category = MARKING_CATEGORY_FULL_BODY
	icon_state = "rosette"
	body_parts = list(BP_L_FOOT,BP_R_FOOT,BP_L_LEG,BP_R_LEG,BP_L_ARM,BP_R_ARM,BP_L_HAND,BP_R_HAND,BP_GROIN,BP_TORSO,BP_HEAD)

/datum/sprite_accessory/marking/vr_werewolf_nose
	name = "Werewolf Nose"
	category = MARKING_CATEGORY_MOUTH
	icon = 'icons/mob/species/werebeast/werebeast_markings.dmi'
	icon_state = "werewolf_nose"
	color_blend_mode = ICON_MULTIPLY
	body_parts = list(BP_HEAD)
	species_allowed = ACCESSORY_WEREBEAST

/datum/sprite_accessory/marking/vr_werewolf_face
	name = "Werewolf Face"
	category = MARKING_CATEGORY_FACE
	icon = 'icons/mob/species/werebeast/werebeast_markings.dmi'
	icon_state = "werewolf"
	color_blend_mode = ICON_MULTIPLY
	body_parts = list(BP_HEAD)
	species_allowed = ACCESSORY_WEREBEAST

/datum/sprite_accessory/marking/vr_werewolf_belly
	name = "Werewolf Belly"
	category = MARKING_CATEGORY_TORSO
	icon = 'icons/mob/species/werebeast/werebeast_markings.dmi'
	icon_state = "werewolf"
	color_blend_mode = ICON_MULTIPLY
	body_parts = list(BP_GROIN,BP_TORSO)
	species_allowed = ACCESSORY_WEREBEAST

/datum/sprite_accessory/marking/vr_werewolf_socks
	name = "Werewolf Socks"
	category = MARKING_CATEGORY_FULL_BODY
	icon = 'icons/mob/species/werebeast/werebeast_markings.dmi'
	icon_state = "werewolf"
	color_blend_mode = ICON_MULTIPLY
	body_parts = list(BP_L_FOOT,BP_R_FOOT,BP_L_LEG,BP_R_LEG,BP_L_ARM,BP_R_ARM,BP_L_HAND,BP_R_HAND)
	species_allowed = ACCESSORY_WEREBEAST

/datum/sprite_accessory/marking/vr_shadekin_snoot
	name = "Shadekin Snoot"
	category = MARKING_CATEGORY_SNOUTS
	icon_state = "shadekin-snoot"
	color_blend_mode = ICON_MULTIPLY
	body_parts = list(BP_HEAD)
	species_allowed = ACCESSORY_SHADEKIN

/datum/sprite_accessory/marking/vr_taj_nose_alt
	name = "Nose Color, Alt. (Taj)"
	category = MARKING_CATEGORY_MOUTH
	icon_state = "taj_nosealt"
	color_blend_mode = ICON_MULTIPLY
	body_parts = list(BP_HEAD)

/datum/sprite_accessory/marking/vr_talons
	name = "Talons"
	category = MARKING_CATEGORY_LEGS
	icon_state = "talons"
	color_blend_mode = ICON_MULTIPLY
	body_parts = list(BP_L_FOOT,BP_R_FOOT,BP_L_LEG,BP_R_LEG)

/datum/sprite_accessory/marking/vr_claws
	name = "Claws"
	category = MARKING_CATEGORY_ARMS
	icon_state = "claws"
	color_blend_mode = ICON_MULTIPLY
	body_parts = list(BP_L_HAND,BP_R_HAND)

/datum/sprite_accessory/marking/vr_equine_snout //Why the long face? Works best with sergal bodytype.
	name = "Equine Snout"
	category = MARKING_CATEGORY_SNOUTS
	icon_state = "donkey"
	color_blend_mode = ICON_MULTIPLY
	body_parts = list(BP_HEAD)

/datum/sprite_accessory/marking/vr_equine_nose
	name = "Equine Nose"
	category = MARKING_CATEGORY_MOUTH
	icon_state = "dnose"
	color_blend_mode = ICON_MULTIPLY
	body_parts = list(BP_HEAD)

/datum/sprite_accessory/marking/vr_bee_stripes
	name = "Bee Stripes"
	category = MARKING_CATEGORY_TORSO
	icon_state = "beestripes"
	body_parts = list(BP_TORSO,BP_GROIN)

/datum/sprite_accessory/marking/vr_vas_toes
	name = "Bug Paws (Vasilissan)"
	category = MARKING_CATEGORY_LEGS
	icon_state = "vas_toes"
	color_blend_mode = ICON_MULTIPLY
	body_parts = list(BP_L_FOOT,BP_R_FOOT)

/datum/sprite_accessory/marking/vr_vulp_skull
	name = "Vulpkanin Skull Face"
	category = MARKING_CATEGORY_FACE
	icon_state = "vulp_skull"
	color_blend_mode = ICON_MULTIPLY
	body_parts = list(BP_HEAD)

/datum/sprite_accessory/marking/vr_una_skull
	name = "Unathi Skull Face"
	category = MARKING_CATEGORY_FACE
	icon_state = "una_skull"
	color_blend_mode = ICON_MULTIPLY
	body_parts = list(BP_HEAD)

/datum/sprite_accessory/marking/vr_bellyspiral
	name = "Belly Spiral"
	category = MARKING_CATEGORY_TORSO
	icon_state = "bellyspiral"
	color_blend_mode = ICON_MULTIPLY
	body_parts = list(BP_TORSO,BP_GROIN)

/datum/sprite_accessory/marking/vr_fluffy_cuffs
	name = "Wrist Fluff"
	category = MARKING_CATEGORY_ARMS
	icon_state = "fluffy_cuffs"
	color_blend_mode = ICON_MULTIPLY
	body_parts = list(BP_L_ARM,BP_R_ARM)

/datum/sprite_accessory/marking/vr_chubby_belly
	name = "Chubby Belly"
	category = MARKING_CATEGORY_SHAPE
	icon_state = "chubby_belly"
	color_blend_mode = ICON_MULTIPLY
	body_parts = list(BP_TORSO,BP_GROIN)

/datum/sprite_accessory/marking/vr_chubby_belly_s
	name = "Smooth Chubby Belly"
	category = MARKING_CATEGORY_SHAPE
	icon_state = "chubby_belly_s"
	color_blend_mode = ICON_MULTIPLY
	body_parts = list(BP_TORSO,BP_GROIN)

/datum/sprite_accessory/marking/vr_r_belly_fluff
	name = "Belly Fluff"
	category = MARKING_CATEGORY_TORSO
	icon_state = "belly_fluff"
	color_blend_mode = ICON_MULTIPLY
	body_parts = list(BP_TORSO)

/datum/sprite_accessory/marking/vr_r_chest_fluff
	name = "Chest Fluff"
	category = MARKING_CATEGORY_TORSO
	icon_state = "chest_fluff"
	color_blend_mode = ICON_MULTIPLY
	body_parts = list(BP_TORSO)

/datum/sprite_accessory/marking/vr_tesh_skull
	name = "Teshari Skull Face"
	category = MARKING_CATEGORY_FACE
	icon_state = "teshari_skull"
	color_blend_mode = ICON_MULTIPLY
	body_parts = list(BP_HEAD)
	species_allowed = ACCESSORY_TESHARI

/datum/sprite_accessory/marking/vr_shoulder_fluff
	name = "Shoulder Fluff"
	category = MARKING_CATEGORY_ARMS
	icon_state = "shoulder_markings"
	color_blend_mode = ICON_MULTIPLY
	body_parts = list(BP_L_ARM,BP_R_ARM)

	//CitRP stuff

/datum/sprite_accessory/marking/vr_c_beast_body
	name = "Cyber Body"
	category = MARKING_CATEGORY_SYNTHETIC
	icon_state = "c_beast_body"
	color_blend_mode = ICON_MULTIPLY
	body_parts = list(BP_L_LEG,BP_R_LEG,BP_L_ARM,BP_R_ARM,BP_TORSO,BP_GROIN)

/datum/sprite_accessory/marking/vr_c_beast_plating
	name = "Cyber Plating (Use w/ Cyber Body)"
	category = MARKING_CATEGORY_SYNTHETIC
	icon_state = "c_beast_plating"
	color_blend_mode = ICON_MULTIPLY
	body_parts = list(BP_L_LEG,BP_R_LEG,BP_L_ARM,BP_R_ARM)

/datum/sprite_accessory/marking/vr_c_beast_band
	name = "Cyber Band (Use w/ Cybertech Head)"
	category = MARKING_CATEGORY_SYNTHETIC
	icon_state = "c_beast_band"
	color_blend_mode = ICON_MULTIPLY
	body_parts = list(BP_HEAD)

/datum/sprite_accessory/marking/vr_c_beast_cheek_a
	name = "Cyber Beast Cheeks A (Use A, B and C)"
	category = MARKING_CATEGORY_SYNTHETIC
	icon_state = "c_beast_a"
	color_blend_mode = ICON_MULTIPLY
	body_parts = list(BP_HEAD)

/datum/sprite_accessory/marking/vr_c_beast_cheek_b
	name = "Cyber Beast Cheeks B (Use A, B and C)"
	category = MARKING_CATEGORY_SYNTHETIC
	icon_state = "c_beast_b"
	color_blend_mode = ICON_MULTIPLY
	body_parts = list(BP_HEAD)

/datum/sprite_accessory/marking/vr_c_beast_cheek_c
	name = "Cyber Beast Cheeks C (Use A, B and C)"
	category = MARKING_CATEGORY_SYNTHETIC
	icon_state = "c_beast_c"
	color_blend_mode = ICON_MULTIPLY
	body_parts = list(BP_HEAD)

/datum/sprite_accessory/marking/vr_teshari_large_eyes
	name = "Teshari Large Eyes"
	category = MARKING_CATEGORY_EYES
	icon_state = "teshlarge_eyes"
	color_blend_mode = ICON_MULTIPLY
	body_parts = list(BP_HEAD)
	species_allowed = ACCESSORY_TESHARI

/datum/sprite_accessory/marking/vr_teshari_coat
	name = "Teshari Coat"
	category = MARKING_CATEGORY_FULL_BODY
	icon_state = "tesh_coat"
	color_blend_mode = ICON_MULTIPLY
	body_parts = list(BP_L_LEG,BP_R_LEG,BP_L_ARM,BP_R_ARM,BP_TORSO,BP_HEAD)
	species_allowed = ACCESSORY_TESHARI

/datum/sprite_accessory/marking/vr_teshari_pattern_male
	name = "Teshari Male Pattern"
	category = MARKING_CATEGORY_FULL_BODY
	icon_state = "tesh-pattern-male"
	color_blend_mode = ICON_MULTIPLY
	body_parts = list(BP_L_LEG,BP_R_LEG,BP_L_ARM,BP_R_ARM,BP_L_HAND,BP_R_HAND,BP_TORSO,BP_GROIN,BP_HEAD)
	species_allowed = ACCESSORY_TESHARI

/datum/sprite_accessory/marking/vr_teshari_pattern_female
	name = "Teshari Female Pattern"
	category = MARKING_CATEGORY_FULL_BODY
	icon_state = "tesh-pattern-fem"
	color_blend_mode = ICON_MULTIPLY
	body_parts = list(BP_L_LEG,BP_R_LEG,BP_L_HAND,BP_R_HAND,BP_TORSO,BP_GROIN,BP_HEAD)
	species_allowed = ACCESSORY_TESHARI

/datum/sprite_accessory/marking/vr_unathihood
	name = "Cobra Hood (Small)"
	category = MARKING_CATEGORY_HORNS
	icon_state = "unathihood"
	color_blend_mode = ICON_MULTIPLY
	body_parts = list(BP_HEAD)

/datum/sprite_accessory/marking/vr_unathidoublehorns
	name = "Double Unathi Horns"
	category = MARKING_CATEGORY_HORNS
	icon_state = "unathidoublehorns"
	color_blend_mode = ICON_MULTIPLY
	body_parts = list(BP_HEAD)

/datum/sprite_accessory/marking/vr_unathihorns
	name = "Unathi Horns"
	category = MARKING_CATEGORY_HORNS
	icon_state = "unathihorns"
	color_blend_mode = ICON_MULTIPLY
	body_parts = list(BP_HEAD)

/datum/sprite_accessory/marking/vr_unathiramhorns
	name = "Unathi Ram Horns"
	category = MARKING_CATEGORY_HORNS
	icon_state = "unathiramhorns"
	color_blend_mode = ICON_MULTIPLY
	body_parts = list(BP_HEAD)

/datum/sprite_accessory/marking/vr_unathishortspines
	name = "Unathi Short Spines"
	category = MARKING_CATEGORY_HORNS
	icon_state = "unathishortspines"
	color_blend_mode = ICON_MULTIPLY
	body_parts = list(BP_HEAD)

/datum/sprite_accessory/marking/vr_unathilongspines
	name = "Unathi Long Spines"
	category = MARKING_CATEGORY_HORNS
	icon_state = "unathilongspines"
	color_blend_mode = ICON_MULTIPLY
	body_parts = list(BP_HEAD)

/datum/sprite_accessory/marking/vr_unathishortfrills
	name = "Unathi Short Frills"
	category = MARKING_CATEGORY_HORNS
	icon_state = "unathishortfrills"
	color_blend_mode = ICON_MULTIPLY
	body_parts = list(BP_HEAD)

/datum/sprite_accessory/marking/vr_unathilongfrills
	name = "Unathi Long Frills"
	category = MARKING_CATEGORY_HORNS
	icon_state = "unathilongfrills"
	color_blend_mode = ICON_MULTIPLY
	body_parts = list(BP_HEAD)

/datum/sprite_accessory/marking/vr_thunderthighs
	name = "Boosted Thighs"
	category = MARKING_CATEGORY_SHAPE
	icon_state = "thunderthighs"
	color_blend_mode = ICON_MULTIPLY
	body_parts = list(BP_L_LEG,BP_R_LEG)

/datum/sprite_accessory/marking/vr_altevian_snout
	name = "Altevian Snout"
	category = MARKING_CATEGORY_SNOUTS
	icon_state = "altevian-snout"
	color_blend_mode = ICON_MULTIPLY
	body_parts = list(BP_HEAD)

/datum/sprite_accessory/marking/vr_altevian_chin
	name = "Altevian Chin"
	category = MARKING_CATEGORY_FACE
	icon_state = "altevian-chin"
	color_blend_mode = ICON_MULTIPLY
	body_parts = list(BP_HEAD)

/datum/sprite_accessory/marking/vr_altevian_nose
	name = "Altevian Nose"
	category = MARKING_CATEGORY_MOUTH
	icon_state = "altevian-nose"
	color_blend_mode = ICON_MULTIPLY
	body_parts = list(BP_HEAD)

/datum/sprite_accessory/marking/vr_altevian_fangs
	name = "Altevian Fangs"
	category = MARKING_CATEGORY_MOUTH
	icon_state = "altevian-fangs"
	color_blend_mode = ICON_MULTIPLY
	body_parts = list(BP_HEAD)

/datum/sprite_accessory/marking/vr_altevian_incisors
	name = "Altevian Incisors"
	category = MARKING_CATEGORY_MOUTH
	icon_state = "altevian-incisors"
	color_blend_mode = ICON_MULTIPLY
	body_parts = list(BP_HEAD)

/datum/sprite_accessory/marking/vr_eldritch_markings
	name = "Eldritch Markings"
	category = MARKING_CATEGORY_FULL_BODY
	icon_state = "perrinmarkings"
	color_blend_mode = ICON_MULTIPLY
	body_parts = list(BP_HEAD,BP_L_ARM,BP_L_HAND,BP_R_ARM,BP_R_HAND,BP_L_LEG,BP_L_FOOT,BP_R_LEG,BP_R_FOOT)

/datum/sprite_accessory/marking/vr_tesh_beak
	name = "Teshari Beak, Pointed"
	category = MARKING_CATEGORY_BEAKS
	icon_state = "tesh-beak"
	color_blend_mode = ICON_MULTIPLY
	body_parts = list(BP_HEAD)
	species_allowed = ACCESSORY_TESHARI

/datum/sprite_accessory/marking/vr_tesh_beak_alt
	name = "Teshari Beak, Rounded"
	category = MARKING_CATEGORY_BEAKS
	icon_state = "tesh-beak-alt"
	color_blend_mode = ICON_MULTIPLY
	body_parts = list(BP_HEAD)
	species_allowed = ACCESSORY_TESHARI

/datum/sprite_accessory/marking/vr_generic_hooves
	name = "Generic Hooves"
	category = MARKING_CATEGORY_LEGS
	icon_state = "generic_hooves"
	color_blend_mode = ICON_MULTIPLY
	body_parts = list(BP_L_FOOT,BP_R_FOOT)
	hide_body_parts = list(BP_L_FOOT,BP_R_FOOT)

/datum/sprite_accessory/marking/vr_unathi_blocky_head
	name = "Unathi Blocky Head"
	category = MARKING_CATEGORY_FACE
	icon_state = "unathi_blocky_head"
	color_blend_mode = ICON_MULTIPLY
	body_parts = list(BP_HEAD)
	hide_body_parts = list(BP_HEAD)

/datum/sprite_accessory/marking/vr_unathi_blocky_head_eyes
	name = "Unathi Blocky Head Eyes"
	category = MARKING_CATEGORY_EYES
	icon_state = "unathi_blocky_head_eyes"
	color_blend_mode = ICON_MULTIPLY
	body_parts = list(BP_HEAD)

/datum/sprite_accessory/marking/vr_manedwolf1
	name = "Maned Wolf Primary Markings"
	category = MARKING_CATEGORY_FULL_BODY
	icon_state = "manedwolf1"
	color_blend_mode = ICON_MULTIPLY
	body_parts = list(BP_HEAD,BP_TORSO,BP_R_ARM,BP_L_ARM,BP_R_HAND,BP_L_HAND,BP_R_LEG,BP_L_LEG,BP_R_FOOT,BP_L_FOOT)

/datum/sprite_accessory/marking/vr_manedwolf2
	name = "Maned Wolf Secondary Markings"
	category = MARKING_CATEGORY_FULL_BODY
	icon_state = "manedwolf2"
	color_blend_mode = ICON_MULTIPLY
	body_parts = list(BP_HEAD,BP_TORSO,BP_GROIN)

/datum/sprite_accessory/marking/vr_head_paint_front
	name = "Head Paint Front"
	category = MARKING_CATEGORY_TATTOOS
	icon_state = "paintfront"
	color_blend_mode = ICON_MULTIPLY
	body_parts = list(BP_HEAD)

/datum/sprite_accessory/marking/vr_head_paint_back
	name = "Head Paint"
	category = MARKING_CATEGORY_TATTOOS
	icon_state = "paint"
	color_blend_mode = ICON_MULTIPLY
	body_parts = list(BP_HEAD)

/datum/sprite_accessory/marking/vr_knees_to_chest
	name = "Knees to Chest"
	category = MARKING_CATEGORY_TORSO
	icon_state = "knees_to_chest"
	color_blend_mode = ICON_MULTIPLY
	body_parts = list(BP_TORSO,BP_GROIN,BP_L_LEG,BP_R_LEG)

/datum/sprite_accessory/marking/vr_sect_drone
	name = "Sect Drone Bodytype"
	category = MARKING_CATEGORY_FULL_BODY
	icon_state = "sectdrone"
	color_blend_mode = ICON_MULTIPLY
	hide_body_parts = list(BP_L_FOOT,BP_R_FOOT,BP_L_LEG,BP_R_LEG,BP_L_ARM,BP_R_ARM,BP_L_HAND,BP_R_HAND,BP_GROIN,BP_TORSO,BP_HEAD)
	body_parts = list(BP_L_FOOT,BP_R_FOOT,BP_L_LEG,BP_R_LEG,BP_L_ARM,BP_R_ARM,BP_L_HAND,BP_R_HAND,BP_GROIN,BP_TORSO,BP_HEAD)

/datum/sprite_accessory/marking/vr_sect_drone_eyes
	name = "Sect Drone Eyes"
	category = MARKING_CATEGORY_EYES
	icon_state = "sectdrone_eyes"
	color_blend_mode = ICON_MULTIPLY
	body_parts = list(BP_HEAD)

/datum/sprite_accessory/marking/vr_zaprat_cheeks
	name = "Cheek Marks"
	category = MARKING_CATEGORY_FACE
	icon_state = "zaprat_cheeks"
	color_blend_mode = ICON_MULTIPLY
	body_parts = list(BP_HEAD)

/datum/sprite_accessory/marking/vr_secbirbfeathers
	name = "Secretary Bird Feathers"
	category = MARKING_CATEGORY_HORNS
	icon_state = "secbirbfeathers"
	color_blend_mode = ICON_MULTIPLY
	body_parts = list(BP_HEAD)

/datum/sprite_accessory/marking/vr_zmaskanime
	name = "Eye Mask (Anime Eyes)"
	category = MARKING_CATEGORY_EYES
	icon_state = "zmaskanime"
	color_blend_mode = ICON_MULTIPLY
	body_parts = list(BP_HEAD)

/datum/sprite_accessory/marking/vr_birdpants
	name = "Leg Coverings (Nevrean/Rapala)"
	category = MARKING_CATEGORY_LEGS
	icon_state = "birdpants"
	color_blend_mode = ICON_MULTIPLY
	body_parts = list(BP_R_LEG, BP_L_LEG, BP_GROIN)

/datum/sprite_accessory/marking/vr_nevrean_long
	name = "Long Snout"
	category = MARKING_CATEGORY_SNOUTS
	icon_state = "nevrean_long"
	color_blend_mode = ICON_MULTIPLY
	body_parts = list(BP_HEAD)

/datum/sprite_accessory/marking/vr_heterochromia_l
	name = "Heterochromia (Left Eye)"
	category = MARKING_CATEGORY_EYES
	icon_state = "heterochromia_l"
	body_parts = list(BP_HEAD)

/datum/sprite_accessory/marking/vr_teshi_heterochromia_l
	name = "Heterochromia (Left Eye, Teshari)"
	category = MARKING_CATEGORY_EYES
	icon_state = "teshi_heterochromia_l"
	body_parts = list(BP_HEAD)
	species_allowed = ACCESSORY_TESHARI

/datum/sprite_accessory/marking/vr_nevrean_beak //that's right, its bird rework time
	name = "Nevrean Beak"
	category = MARKING_CATEGORY_BEAKS
	icon_state = "nevrean_beak"
	color_blend_mode = ICON_MULTIPLY
	body_parts = list(BP_HEAD)

/datum/sprite_accessory/marking/vr_parrot_beak
	name = "Parrot Beak (Nevrean)"
	category = MARKING_CATEGORY_BEAKS
	icon_state = "parrot_beak"
	color_blend_mode = ICON_MULTIPLY
	body_parts = list(BP_HEAD)

/datum/sprite_accessory/marking/vr_thin_beak //kiwis and hummingbirds
	name = "Thin Beak (Nevrean)"
	category = MARKING_CATEGORY_BEAKS
	icon_state = "thin_beak"
	color_blend_mode = ICON_MULTIPLY
	body_parts = list(BP_HEAD)

/datum/sprite_accessory/marking/vr_finch_beak
	name = "Finch Beak (Nevrean)"
	category = MARKING_CATEGORY_BEAKS
	icon_state = "finch_beak"
	color_blend_mode = ICON_MULTIPLY
	body_parts = list(BP_HEAD)

/datum/sprite_accessory/marking/vr_pelican_beak
	name = "Pelican Beak (Nevrean)"
	category = MARKING_CATEGORY_BEAKS
	icon_state = "pelican_beak"
	color_blend_mode = ICON_MULTIPLY
	body_parts = list(BP_HEAD)

/datum/sprite_accessory/marking/vr_pelican_beak_pouch //recolor the pouch
	name = "Pelican Beak Pouch (Nevrean)"
	category = MARKING_CATEGORY_BEAKS
	icon_state = "pelican_beak_pouch"
	color_blend_mode = ICON_MULTIPLY
	body_parts = list(BP_HEAD)

/datum/sprite_accessory/marking/vr_toucan_beak
	name = "Toucan Beak (Nevrean)"
	category = MARKING_CATEGORY_BEAKS
	icon_state = "toucan_beak"
	color_blend_mode = ICON_MULTIPLY
	body_parts = list(BP_HEAD)

/datum/sprite_accessory/marking/vr_toucan_beak_tip //recolor the tip
	name = "Toucan Beak Tip (Nevrean)"
	category = MARKING_CATEGORY_BEAKS
	icon_state = "toucan_beak_tip"
	color_blend_mode = ICON_MULTIPLY
	body_parts = list(BP_HEAD)

/datum/sprite_accessory/marking/vr_raptor_beak_small
	name = "Bird of Prey Beak, Small (Nevrean)"
	category = MARKING_CATEGORY_BEAKS
	icon_state = "raptor_beak_small"
	color_blend_mode = ICON_MULTIPLY
	body_parts = list(BP_HEAD)

/datum/sprite_accessory/marking/vr_raptor_beak_large
	name = "Bird of Prey Beak, Large (Nevrean)"
	category = MARKING_CATEGORY_BEAKS
	icon_state = "raptor_beak_large"
	color_blend_mode = ICON_MULTIPLY
	body_parts = list(BP_HEAD)

/datum/sprite_accessory/marking/vr_nev_heartface
	name = "Heart Face (Nevrean)"
	category = MARKING_CATEGORY_FACE
	icon_state = "heartface"
	color_blend_mode = ICON_MULTIPLY
	body_parts = list(BP_HEAD)

/datum/sprite_accessory/marking/vr_nev_fullhead
	name = "Full Head Recolor (Nevrean)"
	category = MARKING_CATEGORY_FACE
	icon_state = "full_head_nev"
	color_blend_mode = ICON_MULTIPLY
	body_parts = list(BP_HEAD)

/datum/sprite_accessory/marking/vr_nev_tophead
	name = "Top of the Head Recolor (Nevrean)"
	category = MARKING_CATEGORY_FACE
	icon_state = "top_head_nev"
	color_blend_mode = ICON_MULTIPLY
	body_parts = list(BP_HEAD)

/datum/sprite_accessory/marking/vr_nev_cheeks //the face ones
	name = "Bird Face Cheeks (Nevrean)"
	category = MARKING_CATEGORY_FACE
	icon_state = "cheeks_nev"
	color_blend_mode = ICON_MULTIPLY
	body_parts = list(BP_HEAD)

// Dino stuff
/datum/sprite_accessory/marking/vr_dino_horn
	name = "Dino Horn"
	category = MARKING_CATEGORY_HORNS
	icon_state = "dino_horn"
	color_blend_mode = ICON_MULTIPLY
	body_parts = list(BP_HEAD)

/datum/sprite_accessory/marking/vr_dino_plates
	name = "Stegosaurus Plates"
	category = MARKING_CATEGORY_TORSO
	icon_state = "stegoplates"
	color_blend_mode = ICON_MULTIPLY
	body_parts = list(BP_TORSO)

/datum/sprite_accessory/marking/vr_triceratops_beak
	name = "Triceratops Beak"
	category = MARKING_CATEGORY_BEAKS
	icon_state = "triceratops_beak"
	color_blend_mode = ICON_MULTIPLY
	body_parts = list(BP_HEAD)

/datum/sprite_accessory/marking/vr_triceratops_horn
	name = "Triceratops Horn"
	category = MARKING_CATEGORY_HORNS
	icon_state = "triceratops_horn"
	color_blend_mode = ICON_MULTIPLY
	body_parts = list(BP_HEAD)

/datum/sprite_accessory/marking/vr_backsail
	name = "Back Sail"
	category = MARKING_CATEGORY_TORSO
	icon_state = "backsail"
	color_blend_mode = ICON_MULTIPLY
	body_parts = list(BP_TORSO)

//Replikant-specific markings

/datum/sprite_accessory/marking/replikant
	name = DEVELOPER_WARNING_NAME

/datum/sprite_accessory/marking/replikant/replika_r_thigh
	name = "Replikant Stripe - Right Thigh"
	category = MARKING_CATEGORY_SYNTHETIC
	icon_state = "replika"
	color_blend_mode = ICON_MULTIPLY
	body_parts = list(BP_R_LEG)

/datum/sprite_accessory/marking/replikant/replika_r_knee
	name = "Replikant Stripe - Right Knee"
	category = MARKING_CATEGORY_SYNTHETIC
	icon_state = "replika"
	color_blend_mode = ICON_MULTIPLY
	body_parts = list(BP_R_FOOT)

/datum/sprite_accessory/marking/replikant/replika_l_thigh
	name = "Replikant Stripe - Left Thigh"
	category = MARKING_CATEGORY_SYNTHETIC
	icon_state = "replika"
	color_blend_mode = ICON_MULTIPLY
	body_parts = list(BP_L_LEG)

/datum/sprite_accessory/marking/replikant/replika_l_knee
	name = "Replikant Stripe - Left Knee"
	category = MARKING_CATEGORY_SYNTHETIC
	icon_state = "replika"
	color_blend_mode = ICON_MULTIPLY
	body_parts = list(BP_L_FOOT)

/datum/sprite_accessory/marking/replikant/replika_panels_body
	name = "Replikant Paneling - SynthFlesh (Body)"
	category = MARKING_CATEGORY_SYNTHETIC
	icon_state = "replika"
	color_blend_mode = ICON_MULTIPLY
	body_parts = list(BP_TORSO)

/datum/sprite_accessory/marking/replikant/replika_panels_groin
	name = "Replikant Paneling - SynthFlesh (Groin)"
	category = MARKING_CATEGORY_SYNTHETIC
	icon_state = "replika"
	color_blend_mode = ICON_MULTIPLY
	body_parts = list(BP_GROIN)

//Digitigrade markings
/datum/sprite_accessory/marking/digi
	name = DEVELOPER_WARNING_NAME
	icon = 'icons/mob/human_races/markings_digi.dmi'
	digitigrade_acceptance = MARKING_DIGITIGRADE_ONLY

/datum/sprite_accessory/marking/digi/fullleft
	name = "Digitigrade Full Leg (Left)"
	category = MARKING_CATEGORY_DIGITIGRADE
	icon_state = "full"
	color_blend_mode = ICON_MULTIPLY
	body_parts = list(BP_L_LEG,BP_L_FOOT)

/datum/sprite_accessory/marking/digi/fullright
	name = "Digitigrade Full Leg (Right)"
	category = MARKING_CATEGORY_DIGITIGRADE
	icon_state = "full"
	color_blend_mode = ICON_MULTIPLY
	body_parts = list(BP_R_LEG,BP_R_FOOT)

/datum/sprite_accessory/marking/digi/longsockleft
	name = "Digitigrade Long Socks (Left)"
	category = MARKING_CATEGORY_DIGITIGRADE
	icon_state = "longsock"
	color_blend_mode = ICON_MULTIPLY
	body_parts = list(BP_L_LEG,BP_L_FOOT)

/datum/sprite_accessory/marking/digi/longsockright
	name = "Digitigrade Long Socks (Right)"
	category = MARKING_CATEGORY_DIGITIGRADE
	icon_state = "longsock"
	color_blend_mode = ICON_MULTIPLY
	body_parts = list(BP_R_LEG,BP_R_FOOT)

/datum/sprite_accessory/marking/digi/medsockleft
	name = "Digitigrade Medium Socks (Left)"
	category = MARKING_CATEGORY_DIGITIGRADE
	icon_state = "medsock"
	color_blend_mode = ICON_MULTIPLY
	body_parts = list(BP_L_LEG,BP_L_FOOT)

/datum/sprite_accessory/marking/digi/medsockright
	name = "Digitigrade Medium Socks (Right)"
	category = MARKING_CATEGORY_DIGITIGRADE
	icon_state = "medsock"
	color_blend_mode = ICON_MULTIPLY
	body_parts = list(BP_R_LEG,BP_R_FOOT)

/datum/sprite_accessory/marking/digi/shortsockleft
	name = "Digitigrade Short Socks (Left)"
	category = MARKING_CATEGORY_DIGITIGRADE
	icon_state = "shortsock"
	color_blend_mode = ICON_MULTIPLY
	body_parts = list(BP_L_FOOT)

/datum/sprite_accessory/marking/digi/shortsockright
	name = "Digitigrade Short Socks (Right)"
	category = MARKING_CATEGORY_DIGITIGRADE
	icon_state = "shortsock"
	color_blend_mode = ICON_MULTIPLY
	body_parts = list(BP_R_FOOT)

/datum/sprite_accessory/marking/digi/toesleft
	name = "Digitigrade Toes (Left)"
	category = MARKING_CATEGORY_DIGITIGRADE
	icon_state = "toes"
	color_blend_mode = ICON_MULTIPLY
	body_parts = list(BP_L_FOOT)

/datum/sprite_accessory/marking/digi/toesright
	name = "Digitigrade Toes (Right)"
	category = MARKING_CATEGORY_DIGITIGRADE
	icon_state = "toes"
	color_blend_mode = ICON_MULTIPLY
	body_parts = list(BP_R_FOOT)

/datum/sprite_accessory/marking/digi/stripesleft
	name = "Digitigrade Stripes (Left)"
	category = MARKING_CATEGORY_DIGITIGRADE
	icon_state = "stripes"
	color_blend_mode = ICON_MULTIPLY
	body_parts = list(BP_L_LEG,BP_L_FOOT)

/datum/sprite_accessory/marking/digi/stripesright
	name = "Digitigrade Stripes (Right)"
	category = MARKING_CATEGORY_DIGITIGRADE
	icon_state = "stripes"
	color_blend_mode = ICON_MULTIPLY
	body_parts = list(BP_R_LEG,BP_R_FOOT)

/datum/sprite_accessory/marking/digi/smallspotsleft
	name = "Digitigrade Small Spots (Left)"
	category = MARKING_CATEGORY_DIGITIGRADE
	icon_state = "smallspots"
	color_blend_mode = ICON_MULTIPLY
	body_parts = list(BP_L_LEG,BP_L_FOOT)

/datum/sprite_accessory/marking/digi/smallspotsright
	name = "Digitigrade Small Spots (Right)"
	category = MARKING_CATEGORY_DIGITIGRADE
	icon_state = "smallspots"
	color_blend_mode = ICON_MULTIPLY
	body_parts = list(BP_R_LEG,BP_R_FOOT)

/datum/sprite_accessory/marking/digi/bigspotsleft
	name = "Digitigrade Big Spots (Left)"
	category = MARKING_CATEGORY_DIGITIGRADE
	icon_state = "bigspots"
	color_blend_mode = ICON_MULTIPLY
	body_parts = list(BP_L_LEG,BP_L_FOOT)

/datum/sprite_accessory/marking/digi/bigspotsright
	name = "Digitigrade Big Spots (Right)"
	category = MARKING_CATEGORY_DIGITIGRADE
	icon_state = "bigspots"
	color_blend_mode = ICON_MULTIPLY
	body_parts = list(BP_R_LEG,BP_R_FOOT)

/datum/sprite_accessory/marking/digi/inner_thigh
	name = "Digitigrade Inner Thighs"
	category = MARKING_CATEGORY_DIGITIGRADE
	icon_state = "digi_inner"
	color_blend_mode = ICON_MULTIPLY
	body_parts = list(BP_L_LEG,BP_R_LEG)

/datum/sprite_accessory/marking/digi/gradient
	name = "Digitigrade Gradient"
	category = MARKING_CATEGORY_DIGITIGRADE
	icon_state = "digigradient"
	color_blend_mode = ICON_MULTIPLY
	body_parts = list(BP_L_LEG,BP_L_FOOT,BP_R_LEG,BP_R_FOOT)

/datum/sprite_accessory/marking/digi/hooves
	name = "Digitigrade Hooves"
	category = MARKING_CATEGORY_DIGITIGRADE
	icon_state = "deerhoof"
	color_blend_mode = ICON_MULTIPLY
	body_parts = list(BP_L_FOOT,BP_R_FOOT)

/datum/sprite_accessory/marking/digi/fox
	name = "Digitigrade Fox Legs"
	category = MARKING_CATEGORY_DIGITIGRADE
	icon_state = "fox"
	color_blend_mode = ICON_MULTIPLY
	body_parts = list(BP_L_LEG,BP_L_FOOT,BP_R_LEG,BP_R_FOOT)

/datum/sprite_accessory/marking/digi/tiger
	name = "Digitigrade Tiger Legs"
	category = MARKING_CATEGORY_DIGITIGRADE
	icon_state = "tiger"
	color_blend_mode = ICON_MULTIPLY
	body_parts = list(BP_L_LEG,BP_L_FOOT,BP_R_LEG,BP_R_FOOT)

/datum/sprite_accessory/marking/digi/bonyplates
	name = "Digitigrade Bony Plates"
	category = MARKING_CATEGORY_DIGITIGRADE
	icon_state = "bonyplatesdigitigrade"
	color_blend_mode = ICON_MULTIPLY
	body_parts = list(BP_L_LEG,BP_L_FOOT,BP_R_LEG,BP_R_FOOT)

//Big Leggies!
/datum/sprite_accessory/marking/bigleggy
	name = "Big Leggies - Legs"
	category = MARKING_CATEGORY_DIGITIGRADE
	icon_state = "bigleggy"
	color_blend_mode = ICON_MULTIPLY
	body_parts = list(BP_R_LEG, BP_L_LEG)
	digitigrade_acceptance = MARKING_DIGITIGRADE_ONLY
	hide_body_parts = list(BP_R_LEG, BP_L_LEG)
	digitigrade_icon = 'icons/mob/human_races/markings.dmi'

/datum/sprite_accessory/marking/bigleggy/stanced
	name = "Big Leggies - Legs (Stanced)"
	category = MARKING_CATEGORY_DIGITIGRADE
	icon_state = "bigleggy_stanced"

/datum/sprite_accessory/marking/bigleggy/feet
	name = "Big Leggies - Feet"
	category = MARKING_CATEGORY_DIGITIGRADE
	icon_state = "bigleggy_markings"
	body_parts = list(BP_R_FOOT, BP_L_FOOT)
	hide_body_parts = list(BP_R_FOOT, BP_L_FOOT)

/datum/sprite_accessory/marking/bigleggy/feet/stanced
	name = "Big Leggies - Feet (Stanced)"
	category = MARKING_CATEGORY_DIGITIGRADE
	icon_state = "bigleggy_markings_stanced"

/datum/sprite_accessory/marking/bigleggy/feet/bird
	name = "Big Leggies - Feet (Bird)"
	category = MARKING_CATEGORY_DIGITIGRADE
	icon_state = "bigleggy_m_bird"

/datum/sprite_accessory/marking/bigleggy/feet/bird/stanced
	name = "Big Leggies - Feet (Bird, Stanced)"
	category = MARKING_CATEGORY_DIGITIGRADE
	icon_state = "bigleggy_m_bird_stanced"

//Big leggy end!

/datum/sprite_accessory/marking/moth_eyes
	name = "Moth Eyes"
	category = MARKING_CATEGORY_EYES
	icon_state = "motheyes"
	color_blend_mode = ICON_ADD
	body_parts = list(BP_HEAD)

/datum/sprite_accessory/marking/thirdeye
	name = "Third Eye (Low)"
	category = MARKING_CATEGORY_EYES
	icon_state = "thirdeye"
	body_parts = list(BP_HEAD)

/datum/sprite_accessory/marking/teshi_thirdeye
	name = "Third Eye (Low, Teshari)"
	category = MARKING_CATEGORY_EYES
	icon_state = "teshi_thirdeye"
	body_parts = list(BP_HEAD)
	species_allowed = ACCESSORY_TESHARI

/datum/sprite_accessory/marking/thirdeye_high
	name = "Third Eye (High)"
	category = MARKING_CATEGORY_EYES
	icon_state = "thirdeye_h"
	body_parts = list(BP_HEAD)

/datum/sprite_accessory/marking/teshi_thirdeye_high
	name = "Third Eye (High, Teshari)"
	category = MARKING_CATEGORY_EYES
	icon_state = "teshi_thirdeye_h"
	body_parts = list(BP_HEAD)
	species_allowed = ACCESSORY_TESHARI

/datum/sprite_accessory/marking/animeeyeshuge
	name = "Anime Eyes Bulging"
	category = MARKING_CATEGORY_EYES
	icon_state = "animeeyeshuge"
	body_parts = list(BP_HEAD)

/datum/sprite_accessory/marking/anteater_muzzle
	name = "Anteater Muzzle"
	category = MARKING_CATEGORY_SNOUTS
	icon_state = "anteater_muzzle"
	color_blend_mode = ICON_MULTIPLY
	body_parts = list(BP_HEAD)

/datum/sprite_accessory/marking/qaavos_muzzle
	name = "Qaavos Head"
	category = MARKING_CATEGORY_FACE
	icon_state = "qaavos_face"
	color_blend_mode = ICON_MULTIPLY
	body_parts = list(BP_HEAD)

/datum/sprite_accessory/marking/qaavos_eyes
	name = "Qaavos Eyes"
	category = MARKING_CATEGORY_EYES
	icon_state = "qaavos_eyes"
	color_blend_mode = ICON_MULTIPLY
	body_parts = list(BP_HEAD)

/datum/sprite_accessory/marking/gatorsnout
	name = "Gator Snout"
	category = MARKING_CATEGORY_SNOUTS
	icon_state = "gator_snout"
	color_blend_mode = ICON_MULTIPLY
	body_parts = list(BP_HEAD)

/datum/sprite_accessory/marking/sharpsnout
	name = "Sharp Snout"
	category = MARKING_CATEGORY_SNOUTS
	icon_state = "sharpsnout"
	color_blend_mode = ICON_MULTIPLY
	body_parts = list(BP_HEAD)

/datum/sprite_accessory/marking/longsnout
	name = "Long, Sharp Snout"
	category = MARKING_CATEGORY_SNOUTS
	icon_state = "longsharpsnout"
	color_blend_mode = ICON_MULTIPLY
	body_parts = list(BP_HEAD)

/datum/sprite_accessory/marking/longersnout
	name = "Longer, Sharp Snout"
	category = MARKING_CATEGORY_SNOUTS
	icon_state = "longersharpsnout"
	color_blend_mode = ICON_MULTIPLY
	body_parts = list(BP_HEAD)

/datum/sprite_accessory/marking/longerthinsnout
	name = "Longer, Thin Snout"
	category = MARKING_CATEGORY_SNOUTS
	icon_state = "longerthinsnout"
	color_blend_mode = ICON_MULTIPLY
	body_parts = list(BP_HEAD)

/datum/sprite_accessory/marking/longthinsnout
	name = "Long, Thin Snout"
	category = MARKING_CATEGORY_SNOUTS
	icon_state = "longthinsnout"
	color_blend_mode = ICON_MULTIPLY
	body_parts = list(BP_HEAD)

/datum/sprite_accessory/marking/thinsnout
	name = "Thin Snout"
	category = MARKING_CATEGORY_SNOUTS
	icon_state = "thinsnout"
	color_blend_mode = ICON_MULTIPLY
	body_parts = list(BP_HEAD)

/datum/sprite_accessory/marking/snoutteeth
	name = "Snout Teeth"
	category = MARKING_CATEGORY_SNOUTS
	icon_state = "snoutteeth"
	color_blend_mode = ICON_MULTIPLY
	body_parts = list(BP_HEAD)

/datum/sprite_accessory/marking/longsnoutteeth
	name = "Long Snout Teeth"
	category = MARKING_CATEGORY_SNOUTS
	icon_state = "longsnoutteeth"
	color_blend_mode = ICON_MULTIPLY
	body_parts = list(BP_HEAD)

/datum/sprite_accessory/marking/longersnoutteeth
	name = "Longer Snout Teeth"
	category = MARKING_CATEGORY_SNOUTS
	icon_state = "longersnoutteeth"
	color_blend_mode = ICON_MULTIPLY
	body_parts = list(BP_HEAD)

/datum/sprite_accessory/marking/longerthinsnoutlower
	name = "Longer, Thin Snout(lower)"
	category = MARKING_CATEGORY_SNOUTS
	icon_state = "lowerlongerthinsnout"
	color_blend_mode = ICON_MULTIPLY
	body_parts = list(BP_HEAD)

/datum/sprite_accessory/marking/longthinsnoutlower
	name = "Long, Thin Snout(lower)"
	category = MARKING_CATEGORY_SNOUTS
	icon_state = "lowerlongthinsnout"
	color_blend_mode = ICON_MULTIPLY
	body_parts = list(BP_HEAD)

/datum/sprite_accessory/marking/thinsnoutlower
	name = "Thin Snout(lower)"
	category = MARKING_CATEGORY_SNOUTS
	icon_state = "lowerthinsnout"
	color_blend_mode = ICON_MULTIPLY
	body_parts = list(BP_HEAD)

/datum/sprite_accessory/marking/sharpsnoutlower
	name = "Sharp Snout(lower)"
	category = MARKING_CATEGORY_SNOUTS
	icon_state = "lowersharpsnout"
	color_blend_mode = ICON_MULTIPLY
	body_parts = list(BP_HEAD)

/datum/sprite_accessory/marking/longsnoutlower
	name = "Long, Sharp Snout(lower)"
	category = MARKING_CATEGORY_SNOUTS
	icon_state = "lowerlongsharpsnout"
	color_blend_mode = ICON_MULTIPLY
	body_parts = list(BP_HEAD)

/datum/sprite_accessory/marking/longersnoutlower
	name = "Longer, Sharp Snout(lower)"
	category = MARKING_CATEGORY_SNOUTS
	icon_state = "lowerlongersharpsnout"
	color_blend_mode = ICON_MULTIPLY
	body_parts = list(BP_HEAD)

/datum/sprite_accessory/marking/snouttop
	name = "Top of Snout"
	category = MARKING_CATEGORY_SNOUTS
	icon_state = "topofsnout"
	color_blend_mode = ICON_MULTIPLY
	body_parts = list(BP_HEAD)

/datum/sprite_accessory/marking/nosering
	name = "Snout Ring (Use with Sharp Snout)"
	category = MARKING_CATEGORY_SNOUTS
	icon_state = "nosering"
	color_blend_mode = ICON_MULTIPLY
	body_parts = list(BP_HEAD)

/datum/sprite_accessory/marking/snouthorn
	name = "Snout Horn (Use with Long, Thin Snout)"
	category = MARKING_CATEGORY_SNOUTS
	icon_state = "thinsnouthorn"
	color_blend_mode = ICON_MULTIPLY
	body_parts = list(BP_HEAD)

/datum/sprite_accessory/marking/bigsoftbelly
	name = "Big Soft Belly"
	category = MARKING_CATEGORY_SHAPE
	icon_state = "bigsoftbelly"
	color_blend_mode = ICON_MULTIPLY
	body_parts = list(BP_TORSO,BP_GROIN)

/datum/sprite_accessory/marking/fluffruff
	name = "Fluffy Neck Ruff"
	category = MARKING_CATEGORY_TORSO
	icon_state = "fluffruff"
	color_blend_mode = ICON_MULTIPLY
	body_parts = list(BP_TORSO)

/datum/sprite_accessory/marking/gauntlets
	name = "Clawed Gauntlets"
	category = MARKING_CATEGORY_ARMS
	icon_state = "gauntlets"
	color_blend_mode = ICON_MULTIPLY
	body_parts = list(BP_L_ARM,BP_R_ARM,BP_L_HAND,BP_R_HAND)

/datum/sprite_accessory/marking/boneplates
	name = "Bony Leg Plates"
	category = MARKING_CATEGORY_LEGS
	icon_state = "bonyplatesplantigrade"
	color_blend_mode = ICON_MULTIPLY
	body_parts = list(BP_L_FOOT,BP_R_FOOT,BP_L_LEG,BP_R_LEG)

/datum/sprite_accessory/marking/boneplatesarms
	name = "Bony Arm Plates"
	category = MARKING_CATEGORY_ARMS
	icon_state = "bonyplateswrist"
	icon = 'icons/mob/human_races/markings.dmi'
	color_blend_mode = ICON_MULTIPLY
	body_parts = list(BP_L_ARM, BP_R_ARM)

/datum/sprite_accessory/marking/underarmpixel
	name = "Under Arms Pixels"
	category = MARKING_CATEGORY_ARMS
	icon_state = "underarmpixel"
	icon = 'icons/mob/human_races/markings.dmi'
	color_blend_mode = ICON_MULTIPLY
	body_parts = list(BP_L_ARM,BP_R_ARM)

// OAK TREE TRUNK //

/datum/sprite_accessory/marking/treeoak
	name = "Tree Trunk (Oak)"
	category = MARKING_CATEGORY_FULL_BODY
	icon_state = "tree_oak_trunk"
	color_blend_mode = ICON_MULTIPLY
	body_parts = list(BP_TORSO, BP_GROIN, BP_HEAD, BP_R_ARM, BP_R_HAND, BP_L_ARM, BP_L_HAND)
	hide_body_parts = list(BP_TORSO, BP_GROIN, BP_HEAD, BP_R_ARM, BP_R_HAND, BP_L_ARM, BP_L_HAND)

// THIN BODY SHAPE //

/datum/sprite_accessory/marking/thin1
	name = "Thin Bodytype"
	category = MARKING_CATEGORY_SHAPE
	icon_state = "thin1"
	color_blend_mode = ICON_MULTIPLY
	hide_body_parts = list(BP_L_LEG,BP_R_LEG,BP_L_ARM,BP_R_ARM,BP_GROIN,BP_TORSO,BP_L_HAND,BP_R_HAND,BP_L_FOOT,BP_R_FOOT)
	body_parts = list(BP_L_LEG,BP_R_LEG,BP_L_ARM,BP_R_ARM,BP_GROIN,BP_TORSO,BP_L_HAND,BP_R_HAND,BP_L_FOOT,BP_R_FOOT)

/datum/sprite_accessory/marking/thin2
	name = "Thinner Bodytype"
	category = MARKING_CATEGORY_SHAPE
	icon_state = "thin2"
	color_blend_mode = ICON_MULTIPLY
	hide_body_parts = list(BP_L_FOOT,BP_R_FOOT,BP_L_LEG,BP_R_LEG,BP_L_ARM,BP_R_ARM,BP_L_HAND,BP_R_HAND,BP_GROIN,BP_TORSO)
	body_parts = list(BP_L_FOOT,BP_R_FOOT,BP_L_LEG,BP_R_LEG,BP_L_ARM,BP_R_ARM,BP_L_HAND,BP_R_HAND,BP_GROIN,BP_TORSO)

/datum/sprite_accessory/marking/skeleton_full
	name = "Skeleton (Neck Down)"
	category = MARKING_CATEGORY_SHAPE
	icon_state = "skeleton"
	color_blend_mode = ICON_MULTIPLY
	hide_body_parts = list(BP_L_FOOT,BP_R_FOOT,BP_L_LEG,BP_R_LEG,BP_L_ARM,BP_R_ARM,BP_L_HAND,BP_R_HAND,BP_GROIN,BP_TORSO)
	body_parts = list(BP_L_FOOT,BP_R_FOOT,BP_L_LEG,BP_R_LEG,BP_L_ARM,BP_R_ARM,BP_L_HAND,BP_R_HAND,BP_GROIN,BP_TORSO)
	can_be_selected = FALSE

//HEAD PIECES

/datum/sprite_accessory/marking/protovisor
	name = "Protogen Visor"
	category = MARKING_CATEGORY_SYNTHETIC
	icon_state = "proto_visor"
	body_parts = list(BP_HEAD)
	color_blend_mode = ICON_MULTIPLY

/datum/sprite_accessory/marking/protovisor_gloss
	name = "Protogen Visor (Gloss)"
	category = MARKING_CATEGORY_SYNTHETIC
	icon_state = "proto_visor_gloss"
	body_parts = list(BP_HEAD)
	color_blend_mode = ICON_MULTIPLY

/datum/sprite_accessory/marking/protovisor_mouth
	name = "Protogen Visor (Mouth)"
	category = MARKING_CATEGORY_SYNTHETIC
	icon_state = "proto_visor_mouth"
	body_parts = list(BP_HEAD)
	color_blend_mode = ICON_MULTIPLY

/datum/sprite_accessory/marking/protovisor_eyes
	name = "Protogen Visor (Eyes)"
	category = MARKING_CATEGORY_SYNTHETIC
	icon_state = "proto_visor_eyes"
	body_parts = list(BP_HEAD)
	color_blend_mode = ICON_MULTIPLY

/datum/sprite_accessory/marking/protovisor_eyes_left
	name = "Protogen Visor (Eye, Left)"
	category = MARKING_CATEGORY_SYNTHETIC
	icon_state = "proto_visor_eyes_l"
	body_parts = list(BP_HEAD)
	color_blend_mode = ICON_MULTIPLY

/datum/sprite_accessory/marking/protovisor_eyes_right
	name = "Protogen Visor (Eye, Right)"
	category = MARKING_CATEGORY_SYNTHETIC
	icon_state = "proto_visor_eyes_r"
	body_parts = list(BP_HEAD)
	color_blend_mode = ICON_MULTIPLY

/datum/sprite_accessory/marking/protovisor_head
	name = "Protogen Visor (Headpiece)"
	category = MARKING_CATEGORY_SYNTHETIC
	icon_state = "proto_visor_band"
	body_parts = list(BP_HEAD)
	color_blend_mode = ICON_MULTIPLY

/datum/sprite_accessory/marking/protovisor_cheek
	name = "Protogen Visor (Cheekpiece)"
	category = MARKING_CATEGORY_SYNTHETIC
	icon_state = "proto_visor_cheek"
	body_parts = list(BP_HEAD)
	color_blend_mode = ICON_MULTIPLY

/datum/sprite_accessory/marking/skeleton_head_human
	name = "Skeleton Head (Humanoid)"
	category = MARKING_CATEGORY_SHAPE
	icon_state = "skull_human"
	body_parts = list(BP_HEAD)
	color_blend_mode = ICON_MULTIPLY
	hide_body_parts	= list(BP_HEAD)

/datum/sprite_accessory/marking/skeleton_head_snout
	name = "Skeleton Head (Snouted)"
	category = MARKING_CATEGORY_SHAPE
	icon_state = "skull_snout"
	body_parts = list(BP_HEAD)
	color_blend_mode = ICON_MULTIPLY
	hide_body_parts	= list(BP_HEAD)

/datum/sprite_accessory/marking/scug_shelter
	name = "Catslug Belly Mark, Shelter"
	category = MARKING_CATEGORY_TORSO
	icon_state = "scug_shelter"
	body_parts = list(BP_GROIN)
	color_blend_mode = ICON_MULTIPLY

/datum/sprite_accessory/marking/scug_gate
	name = "Catslug Belly Mark, Gate"
	category = MARKING_CATEGORY_TORSO
	icon_state = "scug_gate"
	body_parts = list(BP_GROIN)
	color_blend_mode = ICON_MULTIPLY

/datum/sprite_accessory/marking/scug_door
	name = "Catslug Belly Mark, Door"
	category = MARKING_CATEGORY_TORSO
	icon_state = "scug_door"
	body_parts = list(BP_GROIN)
	color_blend_mode = ICON_MULTIPLY

/datum/sprite_accessory/marking/moreeyes
	name = "More Eyes"
	category = MARKING_CATEGORY_EYES
	icon_state = "moreeyes"
	body_parts = list(BP_HEAD)
	color_blend_mode = ICON_MULTIPLY
