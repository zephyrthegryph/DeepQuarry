// Auto-generated. 4 variants of /obj/item/clothing/under/teshari/smock/dress.

GLOBAL_LIST_INIT(variants_under_teshari_smock_dress, list( //: list(text = list(text = text))
	"science" = list("name" = "small research dress", "icon_state" = "tesh_dress_science"),
	"security" = list("name" = "small security dress", "icon_state" = "tesh_dress_security"),
	"engine" = list("name" = "small engineering dress", "icon_state" = "tesh_dress_engine"),
	"medical" = list("name" = "small medical dress", "icon_state" = "tesh_dress_medical"),
))

CAPABILITIES(/obj/item/clothing/under/teshari/smock/dress)
	variants(nameof(variant), PROC_REF(family_variant_table)) // its own rows replace the parent family's

/// The variant rows (variants(), code/engine/lifeforms/variants.dm).
/obj/item/clothing/under/teshari/smock/dress/proc/family_variant_table() as /list /*returns: list(text = list(text = text))*/
	return GLOB.variants_under_teshari_smock_dress
