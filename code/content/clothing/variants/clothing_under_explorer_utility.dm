// Auto-generated. 4 variants of /obj/item/clothing/under/explorer/utility.

GLOBAL_LIST_INIT(variants_under_explorer_utility, list( //: list(text = list(text = text))
	"supply" = list("name" = "\improper explorer supply uniform", "icon_state" = "blackutility_sup", "desc" = "The utility uniform of the Explorer's association, made from biohazard resistant material. This one has silver trim and brown blazes."),
	"medical" = list("name" = "\improper explorer medical uniform", "icon_state" = "blackutility_med", "desc" = "The utility uniform of the Explorer's association, made from biohazard resistant material. This one has silver trim and blue blazes."),
	"security" = list("name" = "\improper explorer security uniform", "icon_state" = "blackutility_sec", "desc" = "The utility uniform of the Explorer's association, made from biohazard resistant material. This one has silver trim and red blazes."),
	"engineering" = list("name" = "\improper explorer engineering uniform", "icon_state" = "blackutility_eng", "desc" = "The utility uniform of the Explorer's association, made from biohazard resistant material. This one has silver trim and organge blazes."),
))

CAPABILITIES(/obj/item/clothing/under/explorer/utility)
	configure(atom_rules(armor_spec = "bio=10;rad=10"))
	variants(nameof(variant), PROC_REF(own_variant_table)) // its own rows replace the parent family's

/// The variant rows (variants(), code/engine/lifeforms/variants.dm).
/obj/item/clothing/under/explorer/utility/proc/own_variant_table() as /list /*returns: list(text = list(text = text))*/
	return GLOB.variants_under_explorer_utility
