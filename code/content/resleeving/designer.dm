// Little define makes it cleaner to read the tripple color values out of mobs.
#define MENU_MAIN "Main"
#define MENU_BODYRECORDS "Body Records"
#define MENU_STOCKRECORDS "Stock Records"
#define MENU_SPECIFICRECORD "Specific Record"
#define MENU_OOCNOTES "OOC Notes"

/obj/machinery/computer/transhuman/designer
	name = "body design console"
	icon = 'icons/obj/computer.dmi'
	icon_keyboard = "med_key"
	icon_screen = "explosive"
	req_access = list(ACCESS_MEDICAL) // Used for loading people's designs
	var/datum/tgui_module/appearance_changer/body_designer/designer_gui
	var/obj/item/disk/body_record/disk = null
	var/selected_record = FALSE as num

	// Resleeving database this machine interacts with. Blank for default database
	// Needs a matching /datum/transcore_db with key defined in code
	var/db_key //: text|null
	var/tmp/datum/transcore_db/our_db_static	// These persist all round and are never destroyed, just keep a hard ref

CAPABILITIES(/obj/machinery/computer/transhuman/designer)
	configure(atom_rules(catalogue_data = list(/datum/category_item/catalogue/technology/resleeving)))
	setup(PROC_REF(connect_initial_database))
	configure(light_glow(color = "#315ab4"))
	owns_one(nameof(disk), on_destroy = ON_DESTROY_SPILL)
	owns_one(nameof(designer_gui), /datum/tgui_module/appearance_changer/body_designer)
	op("body_designer_insert_disk", item(/obj/item/disk/body_record), priority(OP_PRIORITY_DEFAULT - 1), label("Insert disk"), then(PROC_REF(body_designer_interaction_insert_disk)))
	op("body_designer_hand", hand(), ungated(), priority(OP_PRIORITY_DEFAULT - 1), then(PROC_REF(body_designer_interaction_hand)))
	configure(machine_rules(circuit_type = VARIANT(/obj/item/circuitboard/body_designer)))

/obj/machinery/computer/transhuman/designer/proc/connect_initial_database() as null
	set_our_db_static(SStranscore.db_by_key(db_key))


/obj/machinery/computer/transhuman/designer/dismantle()
	if(disk)
		disk.forceMove(get_turf(src))
		rel_take(src, nameof(disk))
	. = ..()

/// Old attackby.
/obj/machinery/computer/transhuman/designer/proc/body_designer_interaction_insert_disk(datum/act/op/A) as num
	var/mob/user = A.actor
	var/obj/item/W = A.held
	if(!move_into(src, nameof(src.disk), W, user))
		return OP_PASS
	to_chat(user, span_notice("You insert \the [W] into \the [src]."))
	SStgui.update_uis(src)
	return OP_PASS

/// Old attack_hand.
/obj/machinery/computer/transhuman/designer/proc/body_designer_interaction_hand(datum/act/op/A) as num
	var/mob/user = A.actor
	. = OP_OK
	add_fingerprint(user)
	if(!operable())
		return
	if(!designer_gui)
		rel_set(src, nameof(designer_gui), new /datum/tgui_module/appearance_changer/body_designer(src, null))
		rel_set(designer_gui, nameof(designer_gui.linked_body_design_console), src)
		designer_gui.jiggle_map()
	if(!designer_gui.owner())
		designer_gui.make_fake_owner()
		set_selected_record(FALSE)
	designer_gui.tgui_interact(user)

// Disk for manually moving body records between the designer and sleever console etc.
/obj/item/disk/body_record
	name = "Body Design Disk"
	desc = "It has a small label: \n\
	\"Portable Body Record Storage Disk. \n\
	Insert into resleeving control console\""
	icon = 'icons/obj/discs_vr.dmi'
	icon_state = "data-green"
	item_state = "card-id"
	w_class = ITEMSIZE_SMALL
	var/datum/transhuman/body_record/stored = null

CAPABILITIES(/obj/item/disk/body_record)
	owns_one(nameof(stored), /datum/transhuman/body_record)

/*
 *	Diskette Box
 */

/obj/item/storage/box/body_record_disk
	name = "body record disk box"
	desc = "A box of body record disks, apparently."
	icon_state = "disk_kit"

/obj/item/storage/box/body_record_disk
	starts_with = list(
		/obj/item/disk/body_record = 8,
	)

#undef MENU_MAIN
#undef MENU_BODYRECORDS
#undef MENU_STOCKRECORDS
#undef MENU_SPECIFICRECORD
#undef MENU_OOCNOTES


/// ref_one(): a shared definition/flyweight, held strongly and never cleared.
/obj/machinery/computer/transhuman/designer/proc/our_db() as /datum/transcore_db
	return our_db_static
