/obj/item/disk/botany
	name = "flora data disk"
	desc = "A small disk used for carrying data on plant genetics."
	icon = 'icons/obj/hydroponics_machines.dmi'
	icon_state = "disk"
	w_class = ITEMSIZE_TINY

	var/list/genes //: list(/datum/plantgene)
	var/genesource = "unknown" as text

CAPABILITIES(/obj/item/disk/botany)
	owns_many(nameof(genes))
	rolls(ROLL_PIXEL, PIXEL_JITTER(5))
	op("self", in_hand(), priority(OP_PRIORITY_DEFAULT - 1), asks(/datum/prompt/choice, fields = list("question" = "Are you sure you want to wipe the disk?", "title" = "Xenobotany Data", "choices" = list("No", "Yes"), "buttons" = TRUE, "timeout" = 0), step = "wipe", when_proc = PROC_REF(has_genes)), then(PROC_REF(interaction_self)))

/// A disk with gene data asks before it is wiped.
/obj/item/disk/botany/proc/has_genes(datum/act/op/A) as num
	return LAZYLEN(genes) > 0

/// Old attack_self.
/obj/item/disk/botany/proc/interaction_self(datum/act/op/A) as num
	var/mob/user = A.actor
	if(LAZYLEN(genes))
		var/choice = A.step_value("wipe")
		if(isnull(choice))
			return OP_OK
		if(src && user && genes && choice && choice == "Yes" && user.Adjacent(get_turf(src)))
			to_chat(user, span_filter_notice("You wipe the disk data."))
			name = initial(name)
			desc = initial(name)
			rel_clear(src, nameof(genes))
			set_genesource("unknown")
	return OP_OK

/obj/item/storage/box/botanydisk
	name = "flora disk box"
	desc = "A box of flora data disks, apparently."

/obj/item/storage/box/botanydisk
	starts_with = list(
		/obj/item/disk/botany = 7,
	)

/obj/machinery/botany
	icon = 'icons/obj/hydroponics_machines.dmi'
	icon_state = "hydrotray3"
	density = TRUE
	anchored = TRUE
	use_power = USE_POWER_IDLE

	var/obj/item/seeds/seed // Currently loaded seed packet.
	var/obj/item/disk/botany/loaded_disk //Currently loaded data disk.

	var/open = 0 as num
	active = 0
	var/action_time = 5 as num
	COOLDOWN_DECLARE(action_cooldown)
	var/eject_disk = 0 as num
	var/failed_task = 0 as num
	var/disk_needs_genes = 0 as num

/* Currently part upgrades do nothing
/obj/machinery/botany/RefreshParts()
	..()
*/

CAPABILITIES(/obj/machinery/botany)
	configure(machine_rules(maintenance_flags = MACHINE_MAINT_STANDARD))
	started_work(step = PROC_REF(work_step), starts = PROC_REF(step_start_condition))
	owns_one(nameof(seed), on_destroy = ON_DESTROY_SPILL)
	owns_one(nameof(loaded_disk), on_destroy = ON_DESTROY_SPILL)
	op("eject_packet", ui_act("eject_packet"), then(PROC_REF(ui_act_eject_packet)))
	op("eject_disk", ui_act("eject_disk"), then(PROC_REF(ui_act_eject_disk)))
	op("use_crowbar", tool(TOOL_CROWBAR), priority(OP_PRIORITY_DEFAULT), wait(0), then(PROC_REF(crowbar_used)))
	anchor(sfx = SFX_ITEMS_RATCHET, volume = 2, attached = MSG(anchor/secured_self), detached = MSG(anchor/unsecured_self))
	op("use_screwdriver", tool(TOOL_SCREWDRIVER), priority(OP_PRIORITY_DEFAULT), wait(0), then(PROC_REF(screwdriver_used)))
	op("open_ui_impl", hand(), ungated(), priority(OP_PRIORITY_DEFAULT - 1), label("Use"), then(PROC_REF(interaction_open_ui_impl)))
	op("load_seed", item(/obj/item/seeds), priority(OP_PRIORITY_DEFAULT - 1), label("Load seed"), needs(req(PROC_REF(botany_no_seed_holds))), then(PROC_REF(interaction_load_seed)))
	op("part_replacement_impl", item(/obj/item/storage/part_replacer), priority(OP_PRIORITY_DEFAULT - 1), label("Replace parts"), when(req(PROC_REF(botany_not_active_holds))), then(PROC_REF(interaction_part_replacement_impl)))
	op("load_disk", item(/obj/item/disk/botany), priority(OP_PRIORITY_DEFAULT - 1), label("Load disk"), needs(req(PROC_REF(botany_disk_slot_holds))), then(PROC_REF(interaction_load_disk)))
	default_parts()

/obj/machinery/botany/proc/work_step(datum/act/timer/A) as null

	if(!active) return

	if(COOLDOWN_FINISHED(src, action_cooldown))
		finished_task()

/obj/machinery/botany/proc/interaction_open_ui_impl(datum/act/op/A) as num
	tgui_interact(A.actor)
	return OP_OK

/obj/machinery/botany/proc/finished_task() as null
	set_active(0)
	if(failed_task)
		failed_task = 0
		visible_message(span_filter_notice("[icon2html(src,exterior_viewers(src))] [src] pings unhappily, flashing a red warning light."))
	else
		visible_message(span_filter_notice("[icon2html(src,exterior_viewers(src))] [src] pings happily."))

	if(eject_disk)
		eject_disk = 0
		if(loaded_disk)
			loaded_disk.forceMove(get_turf(src))
			visible_message(span_filter_notice("[icon2html(src,exterior_viewers(src))] [src] beeps and spits out [loaded_disk]."))
			rel_take(src, nameof(loaded_disk))

/// Requirement: no seed is loaded.
/obj/machinery/botany/proc/botany_no_seed_holds(datum/act/op/A) as text
	return (!seed) ? null : "there is already a seed loaded"


/// Why botany_no_seed_holds refuses.
/obj/machinery/botany/proc/interaction_load_seed(datum/act/op/A) as num
	var/mob/user = A.actor
	var/obj/item/W = A.held
	var/obj/item/seeds/S = W
	if(S.seed() && S.seed().get_trait(TRAIT_IMMUTABLE) > 0)
		to_chat(user, span_filter_notice("That seed is not compatible with our genetics technology."))
	else
		if(!move_into(src, nameof(src.seed), W, user))
			return OP_OK
		to_chat(user, span_filter_notice("You load [W] into [src]."))
	return OP_OK

/// Requirement (offered only while true): the machine is not working.
/obj/machinery/botany/proc/botany_not_active_holds(datum/act/op/A) /*returns: path*/
	return (!active) ? null : /datum/msg/req_failed

/obj/machinery/botany/proc/interaction_part_replacement_impl(datum/act/op/A) as num
	return default_part_replacement(A.actor, A.held) ? OP_OK : OP_DECLINE

/// The reason the disk cannot go in the slot, or null.
/obj/machinery/botany/proc/botany_disk_slot_reason(obj/item/disk/botany/B) as text
	if(loaded_disk)
		return "there is already a data disk loaded"
	if(length(B.genes))
		if(!disk_needs_genes)
			return "that disk already has gene data loaded"
	else
		if(disk_needs_genes)
			return "that disk does not have any gene data loaded"
	return null

/// Requirement: the held disk fits the slot.
/obj/machinery/botany/proc/botany_disk_slot_holds(datum/act/op/A) as text
	var/obj/item/disk/botany/B = A.held
	return botany_disk_slot_reason(B)


/// Why botany_disk_slot_holds refuses.
/obj/machinery/botany/proc/interaction_load_disk(datum/act/op/A) as num
	var/mob/user = A.actor
	var/obj/item/W = A.held
	if(!move_into(src, nameof(src.loaded_disk), W, user))
		return OP_OK
	to_chat(user, span_filter_notice("You load [W] into [src]."))
	return OP_OK

/obj/machinery/botany/proc/screwdriver_used(datum/act/op/A) as num
	return OP_DECLINE

/obj/machinery/botany/proc/crowbar_used(datum/act/op/A) as num
	if(active)
		return OP_OK
	return OP_DECLINE

// Allows for a trait to be extracted from a seed packet, destroying that seed.
/obj/machinery/botany/extractor
	desc = "Extracts genes from a seed packet onto a disk."
	name = "lysis-isolation centrifuge"
	icon_state = "traitcopier"

	var/tmp/datum/seed/genetics_static	// Currently scanned seed genetic structure.
	var/degradation = 0 as num     // Increments with each scan, stops allowing gene mods after a certain point.

/obj/machinery/botany/extractor/ui_data(datum/act/eval/A)
	var/list/data = list()
	data["degradation"] = degradation
	var/list/merged_1 = ui_data_obj_machinery_botany_extractor(A.actor, null, null)
	if(islist(merged_1))
		for(var/merged_key_1 in merged_1)
			data[merged_key_1] = merged_1[merged_key_1]
	return data

/// /obj/machinery/botany/extractor's window data.
/obj/machinery/botany/extractor/proc/ui_data_obj_machinery_botany_extractor(mob/user, datum/tgui/ui, datum/tgui_state/state) as /list /*returns: list(text = json)*/
	var/list/data = list()

	var/list/geneMasks /*: list(record(tag = text, mask = text)) */ = SSplants.gene_masked_list
	data["geneMasks"] = geneMasks

	data["activity"] = active

	if(loaded_disk)
		data["disk"] = 1
	else
		data["disk"] = 0

	if(seed)
		data["loaded"] = "[seed.name]"
	else
		data["loaded"] = null

	if(genetics())
		data["hasGenetics"] = 1
		data["sourceName"] = genetics().display_name
		if(!genetics().roundstart)
			data["sourceName"] += " (variety #[genetics().uid])"
	else
		data["hasGenetics"] = 0
		data["sourceName"] = null

	return data

/obj/machinery/botany/proc/ui_gate(datum/act/op/A) as num
	var/mob/user = A.actor
	add_fingerprint(user)
	return TRUE

/obj/machinery/botany/proc/ui_act_eject_packet(datum/act/op/A) as num
	if(!ui_gate(A))
		return FALSE
	if(!seed)
		return
	seed.forceMove(get_turf(src))

	if(seed.seed().name == "new line" || isnull(SSplants.seeds[seed.seed().name]))
		SSplants.register_line(seed.seed()) // the packet keeps its private copy, renamed to the line

	seed.update_seed()
	visible_message("[icon2html(src,exterior_viewers(src))] [src] beeps and spits out [seed].")

	rel_take(src, nameof(seed))
	return TRUE

/obj/machinery/botany/proc/ui_act_eject_disk(datum/act/op/A) as num
	if(!ui_gate(A))
		return FALSE
	if(!loaded_disk)
		return
	loaded_disk.forceMove(get_turf(src))
	visible_message("[icon2html(src,exterior_viewers(src))] [src] beeps and spits out [loaded_disk].")
	rel_take(src, nameof(/obj/machinery/botany::loaded_disk))
	return TRUE

/obj/machinery/botany/extractor/proc/ui_act_scan_genome(datum/act/op/A) as num
	if(!ui_gate(A))
		return FALSE
	if(!seed)
		return

	COOLDOWN_START(src, action_cooldown, action_time)
	set_active(1)

	if(seed && seed.seed())
		seed_hand_over(seed, "seed_static", src, "genetics_static") // the packet is consumed below
		set_degradation(0)

	consume(seed)
	rel_take(src, nameof(seed))
	return TRUE

/obj/machinery/botany/extractor/proc/ui_act_get_gene(datum/act/op/A, get_gene as text) as num
	if(!ui_gate(A))
		return FALSE
	if(!genetics() || !loaded_disk)
		return

	COOLDOWN_START(src, action_cooldown, action_time)
	set_active(1)

	var/datum/plantgene/P = genetics().get_gene(get_gene)
	if(!P)
		return
	rel_add(loaded_disk, nameof(/obj/item/disk/botany::genes), P) // get_gene() makes a fresh copy: the disk owns it

	loaded_disk.genesource = "[genetics().display_name]"
	if(!genetics().roundstart)
		loaded_disk.genesource += " (variety #[genetics().uid])"

	loaded_disk.name += " ([SSplants.gene_tag_masks[get_gene]], #[genetics().uid])"
	loaded_disk.desc += " The label reads \'gene [SSplants.gene_tag_masks[get_gene]], sampled from [genetics().display_name]\'."
	eject_disk = 1

	set_degradation(degradation + (rand(20,60)))
	if(degradation >= 100)
		failed_task = 1
		proto_set(src, nameof(/obj/machinery/botany/extractor::genetics_static), null)
		set_degradation(0)
	return TRUE

/obj/machinery/botany/extractor/proc/ui_act_clear_buffer(datum/act/op/A) as num
	if(!ui_gate(A))
		return FALSE
	if(!genetics())
		return
	proto_set(src, nameof(/obj/machinery/botany/extractor::genetics_static), null)
	set_degradation(0)
	return TRUE

// Fires an extracted trait into another packet of seeds with a chance
// of destroying it based on the size/complexity of the plasmid.
/obj/machinery/botany/editor
	desc = "Splices genes from a disk into a seed packet."
	name = "bioballistic delivery system"
	icon_state = "traitgun"
	disk_needs_genes = 1

CAPABILITIES(/obj/machinery/botany/editor)
	interface("BotanyEditor")
	ui_shape(activity = bool(), degradation = num(), disk = bool(), loaded = nullable(schema_text()), sourceName = nullable(schema_text()), locus = nullable(schema_text()))
	without("ui_open")
	op("apply_gene", ui_act("apply_gene"), then(PROC_REF(ui_act_apply_gene)))
	configure(machine_rules(circuit_type = VARIANT(/obj/item/circuitboard/botany_editor)))

/// /obj/machinery/botany/editor's window data.
/obj/machinery/botany/editor/ui_data(datum/act/eval/A)
	var/list/data = list()

	data["activity"] = active

	if(seed)
		data["degradation"] = seed.modified
	else
		data["degradation"] = 0

	if(loaded_disk && length(loaded_disk.genes))
		data["disk"] = 1
		data["sourceName"] = loaded_disk.genesource
		data["locus"] = ""

		for(var/datum/plantgene/P in loaded_disk.genes)
			if(data["locus"] != "") data["locus"] += ", "
			data["locus"] += "[SSplants.gene_tag_masks[P.genetype]]"

	else
		data["disk"] = 0
		data["sourceName"] = null
		data["locus"] = null

	if(seed)
		data["loaded"] = "[seed.name]"
	else
		data["loaded"] = null

	return data

/obj/machinery/botany/editor/proc/ui_act_apply_gene(datum/act/op/A) as num
	if(!ui_gate(A))
		return FALSE
	if(!loaded_disk || !seed)
		return

	COOLDOWN_START(src, action_cooldown, action_time)
	set_active(1)

	if(!isnull(SSplants.seeds[seed.seed().name]))
		var/datum/seed/modified_seed = seed.seed().diverge(1)
		if(!modified_seed) // TRAIT_IMMUTABLE: never edit the shared line
			set_active(FALSE)
			return
		proto_set(seed, nameof(/obj/effect/plant::seed_static), modified_seed)
		seed.seed_type = seed.seed().name
		seed.update_seed()

	if(prob(seed.modified))
		failed_task = 1
		seed.modified = 101

	for(var/datum/plantgene/gene in loaded_disk.genes)
		seed.seed().apply_gene(gene)
		seed.modified += rand(5,10)
	return TRUE

/// Whether its work starts at initialization (started_work(starts =)).
/obj/machinery/botany/step_start_condition()
	return active

/// The scanned seed: a registered line, or the private copy taken from a consumed packet.
/obj/machinery/botany/extractor/proc/genetics() as /datum/seed
	return genetics_static

CAPABILITIES(/obj/machinery/botany/extractor)
	owns_one(nameof(genetics_static), on_destroy = ON_DESTROY_PRIVATE_COPY)
	interface("BotanyIsolator")
	ui_shape(geneMasks = list_of(row(tag = schema_text(), mask = schema_text())), activity = bool(), degradation = num(), disk = bool(), loaded = nullable(schema_text()), hasGenetics = bool(), sourceName = nullable(schema_text()))
	without("ui_open")
	op("scan_genome", ui_act("scan_genome"), then(PROC_REF(ui_act_scan_genome)))
	op("get_gene", ui_act("get_gene", arg("get_gene", schema_text(4096))), then(PROC_REF(ui_act_get_gene)))
	op("clear_buffer", ui_act("clear_buffer"), then(PROC_REF(ui_act_clear_buffer)))
	configure(machine_rules(circuit_type = VARIANT(/obj/item/circuitboard/botany_extractor)))
