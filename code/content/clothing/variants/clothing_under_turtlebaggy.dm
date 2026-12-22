// Auto-generated. 11 variants of /obj/item/clothing/under/turtlebaggy.

GLOBAL_LIST_INIT(variants_under_turtlebaggy, list( //: list(text = list(text = text))
	"cream_fem" = list("name" = "feminine cream baggy turtleneck", "icon_state" = "bb_turtle_fem"),
	"purple" = list("name" = "purple baggy turtleneck", "icon_state" = "bb_turtlepur"),
	"purple_fem" = list("name" = "feminine purple baggy turtleneck", "icon_state" = "bb_turtlepur_fem"),
	"red" = list("name" = "red baggy turtleneck", "icon_state" = "bb_turtlered"),
	"red_fem" = list("name" = "feminine red baggy turtleneck", "icon_state" = "bb_turtlered_fem"),
	"blue" = list("name" = "blue baggy turtleneck", "icon_state" = "bb_turtleblu"),
	"blue_fem" = list("name" = "feminine blue baggy turtleneck", "icon_state" = "bb_turtleblu_fem"),
	"green" = list("name" = "green baggy turtleneck", "icon_state" = "bb_turtlegrn"),
	"green_fem" = list("name" = "feminine green baggy turtleneck", "icon_state" = "bb_turtlegrn_fem"),
	"black" = list("name" = "black baggy turtleneck", "icon_state" = "bb_turtleblk"),
	"black_fem" = list("name" = "feminine black baggy turtleneck", "icon_state" = "bb_turtleblk_fem"),
))

CAPABILITIES(/obj/item/clothing/under/turtlebaggy)
	configure(item_worn(covers = CHEST|ARMS))
	variants(nameof(variant), PROC_REF(own_variant_table)) // its own rows replace the parent family's

/// The variant rows (variants(), code/engine/lifeforms/variants.dm).
/obj/item/clothing/under/turtlebaggy/proc/own_variant_table() as /list /*returns: list(text = list(text = text))*/
	return GLOB.variants_under_turtlebaggy
