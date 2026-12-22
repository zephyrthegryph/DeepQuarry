/obj/item/circuitboard
	name = "circuit board"
	icon = 'icons/obj/module.dmi'
	icon_state = "id_mod"
	density = FALSE
	anchored = FALSE
	w_class = ITEMSIZE_SMALL
	MATERIAL_BULK(MAT_GLASS, 40)
	var/build_path = null //: path|null
	var/board_type = new /datum/frame/frame_types/computer //: /datum/frame|text|null
	var/list/req_components = null //: list(path = num)
	var/contain_parts = 1 as num

	/// If true, this board should be ignored during the circuitboard printing unit test, and give an examine hint that the board may be hard to get if so.
	var/hidden = FALSE as num

/// The variant rows (variants(), code/engine/lifeforms/variants.dm).
/obj/item/circuitboard/proc/variant_table() as /list /*returns: list(text = list(text = path|text|num|list(path = num)))*/
	return GLOB.variants_circuitboards

CAPABILITIES(/obj/item/circuitboard)
	variants(nameof(variant), PROC_REF(variant_table))
	configure(movable_motion(throw_range = 15, throw_speed = 3))
	configure(item_thrown(force = 5.0))
	configure(item_combat(force = 5.0))
	configure(item_sounds(drop = SFX_ITEMS_DROP_DEVICE, pickup = SFX_ITEMS_PICKUP_DEVICE))

/// board_type is a /datum/frame/frame_types instance owned only by this
/// board (or, for a few boards, a plain string) -- see the frame_type codec.
/obj/item/circuitboard/state_codecs()
	return ..() + list("board_type" = /datum/state_codec/frame_type)


//Called when the circuitboard is used to contruct a new machine.
/obj/item/circuitboard/proc/construct(obj/machinery/M, mob/user = null) as num
	if(istype(M, build_path))
		return 1
	return 0

//Called when a computer is deconstructed to produce a circuitboard.
//Only used by computers, as other machines store their circuitboard instance.
/obj/item/circuitboard/atom_deconstruct(disassembled = TRUE as num, obj/machinery/M)
	if(istype(M, build_path))
		return 1
	return 0

