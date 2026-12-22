/mob/living/carbon/human
	name = "unknown"
	real_name = "unknown"
	icon = 'icons/effects/effects.dmi'	//We have an ultra-complex update icons that overlays everything, don't load some stupid random male human
	icon_state = "nothing"


	vore_fullness_ex = list("stomach" = 0, "taur belly" = 0)
	var/struggle_anim_stomach = FALSE as num
	var/struggle_anim_taur = FALSE as num

	var/embedded_flag as num|null					//To check if we've need to roll for damage on movement while an item is imbedded in us.
	var/spitting = 0 as num 					//Spitting and spitting related things. Any human based ranged attacks, be it innate or added abilities.

	var/rest_dir = 0 as num					//To lay down in a specific direction

TYPE_TABLE_DECLARE_AS(/mob/living/carbon/human, initial_species_copy, as num, FALSE)

/// A human is named by its species, for its gender (rolls(), after set_species() ran in phase 0, before the Initialize() chain).
/mob/living/carbon/human/proc/roll_species_name(datum/roller/R, target) as text
	if(target == "name")
		return real_name
	return species ? species.get_random_name(gender) : real_name

/// Every underwear category starts shown (derives(), once at init).
/mob/living/carbon/human/proc/underwear_all_shown(target) as /list /*returns: list(text = num)*/
	. = list()
	for(var/category in GLOB.global_underwear.categories_by_name)
		.[category] = FALSE

/// The species a human is made as (its constructor param, or a species subtype's own), or null for the default.
/mob/living/carbon/human/var/species_at_make as text|null // ALLOW(base_vars): the param() var that about 60 human subtypes set as their species default (human_species.dm, xenomorphs.dm); read in human init via initial(species_at_make) and applied before init by set_species

/// Its setup hook (setup() in the human's CAPABILITIES): its DNA, blood and alternate look, once its parents' init is done.
/mob/living/carbon/human/proc/finish_human_init() as null
	var/phase_started = TICK_USAGE_REAL
	var/dna_ms = 0
	var/vessel_ms = 0
	var/alt_ms = 0
	if(dna)
		dna.ready_dna(src)
		dna.real_name = real_name
		sync_dna_traits(FALSE) // Traitgenes Sync traits to genetics if needed
		sync_organ_dna()
	dna_ms = TICK_DELTA_TO_MS(TICK_USAGE_REAL - phase_started)
	phase_started = TICK_USAGE_REAL
	initialize_vessel()
	vessel_ms = TICK_DELTA_TO_MS(TICK_USAGE_REAL - phase_started)
	phase_started = TICK_USAGE_REAL

	// Chicken Stuff
	var/animal = pick("cow","chicken_brown", "chicken_black", "chicken_white", "chick", "mouse_brown", "mouse_gray", "mouse_white", "lizard", "cat2", "goose", "penguin")
	var/image/img = image('icons/mob/animal.dmi', src, animal)
	img.override = TRUE
	add_alt_appearance("animals", img, displayTo = REGISTRY_MEMBERS(REGISTRY_ALT_FARMANIMALS))
	alt_ms = TICK_DELTA_TO_MS(TICK_USAGE_REAL - phase_started)
	phase_started = TICK_USAGE_REAL
	if(TYPE_TABLE_GET(src, initial_species_copy))
		species.produceCopy(species.traits.Copy(),src,null,FALSE)
	var/copy_ms = TICK_DELTA_TO_MS(TICK_USAGE_REAL - phase_started)
	if(dna_ms + vessel_ms + alt_ms + copy_ms >= JOIN_BODY_SLOW_MS)
		log_world("JOIN_TIMING_HUMAN: finish_human_init: DNA, traits, organ DNA [round(dna_ms, 0.1)] ms, vessel [round(vessel_ms, 0.1)] ms, farm animal look [round(alt_ms, 0.1)] ms, species copy [round(copy_ms, 0.1)] ms")

REGISTRY_MEMBERSHIP(/mob/living/carbon/human, REGISTRY_HUMANS)

REGISTRY_MEMBERSHIP(/mob/living/carbon/human, REGISTRY_ALT_FARMANIMALS)

REGISTRY_MEMBERSHIP(/mob/living/carbon/human, REGISTRY_PRISONWARPED)

/mob/living/carbon/human/get_status_tab_items()
	. = ..()
	. += ""
	. += "Combat mode: [combat_mode ? "on" : "off"]"
	. += "Move Mode: [m_intent]"
	if(SSemergency_shuttle)
		var/eta_status = SSemergency_shuttle.get_status_panel_eta()
		if(eta_status)
			. += "[eta_status]"

	if (internal)
		if (!internal.air_contents)
			spent(internal)
		else
			. += "Internal Atmosphere Info: [internal.name]"
			. += "Tank Pressure: [internal.air_contents.return_pressure()]"
			. += "Distribution Pressure: [internal.distribute_pressure]"

	var/obj/item/organ/internal/xenos/plasmavessel/P = organ_in(O_PLASMA) //Xenomorphs. Mech.
	if(P)
		. += "Phoron Stored: [P.stored_plasma]/[P.max_plasma]"

	if(get_equipped_item(SLOT_ID_BACK) && istype(get_equipped_item(SLOT_ID_BACK),/obj/item/rig))
		var/obj/item/rig/suit = get_equipped_item(SLOT_ID_BACK)
		var/cell_status = "ERROR"
		if(suit.cell) cell_status = "[suit.cell.charge]/[suit.cell.maxcharge]"
		. += "Suit charge: [cell_status]"

	var/datum/changeling/comp = is_changeling(src)
	if(comp)
		. += "Chemical Storage: [comp.chem_charges]"
		. += "Genetic Damage Time: [comp.geneticdamage]"
		. += "Re-Adaptations: [comp.readapts]/[comp.max_readapts]"
	if(species)
		species.get_status_tab_items(src)

/mob/proc/RigPanel(obj/item/rig/R) as null
	if(R && !R.canremove && length(R.installed_modules))
		var/list/L /*: list(list(null|text)) */ = list()
		var/cell_status = R.cell ? "[R.cell.charge]/[R.cell.maxcharge]" : "ERROR"
		L[++L.len] = list("Suit charge: [cell_status]", null, null, null, null)
		for(var/obj/item/rig_module/module in R.installed_modules)
		{
			for(var/atom/movable/stat_rig_module/SRM in module.stat_modules)
				if(SRM.CanUse())
					L[++L.len] = list(SRM.module.interface_name,null,null,SRM.name,REF(SRM))
		}
		misc_tab_set(src, "Hardsuit Modules", L)

/mob/living/update_misc_tabs()
	..()
	if(STATE_GET(src, mob_misc, get_rig_stats))
		var/obj/item/rig/rig = get_rig()
		if(rig)
			RigPanel(rig)

/mob/living/carbon/human/update_misc_tabs()
	..()
	if(species)
		species.update_misc_tabs(src)

	if(istype(get_equipped_item(SLOT_ID_BACK),/obj/item/rig))
		var/obj/item/rig/R = get_equipped_item(SLOT_ID_BACK)
		RigPanel(R)

	else if(istype(get_equipped_item(SLOT_ID_BELT),/obj/item/rig))
		var/obj/item/rig/R = get_equipped_item(SLOT_ID_BELT)
		RigPanel(R)

/// A blast on a human (the explosion hit hook): the severity ladder below.
/mob/living/carbon/human/proc/human_blast(datum/act/hit/explosion/A) as num
	human_blast_ladder(A.packet.severity)
	return OP_OK

/mob/living/carbon/human/proc/human_blast_ladder(severity as num) as null
	if(is_incorporeal()) // Can't explode shadekin in phase
		return

	if(!blinded)
		flash_eyes()

	var/explosion_shift = src.explosion_shift
	if(explosion_shift)
		severity = CLAMP(severity + explosion_shift, 1, 4)

	severity = round(severity)

	if(severity > 3)
		return

	var/shielded = 0
	var/b_loss = null
	var/f_loss = null
	switch (severity)
		if (1.0)
			b_loss += 500
			if (!prob(injury_armor(ARMOR_BLAST, null)))
				gib()
				return
			else
				var/atom/target = get_edge_target_turf(src, get_dir(src, get_step_away(src, src)))
				throw_at(target, 200, 4)

		if (2.0)
			if (!shielded)
				b_loss += 60

			f_loss += 60

			if (prob(injury_armor(ARMOR_BLAST, null)))
				b_loss = b_loss/1.5
				f_loss = f_loss/1.5

			if (get_ear_protection() < 2)
				set_ear_damage(ear_damage + (30))
				status_adjust(STAT_DEAFENED, 120)
				deaf_loop.start() // Ear Ringing/Deafness
			if (prob(70) && !shielded)
				status_at_least(STAT_PARALYZED, 10)
				status_at_least(STAT_SLEEPING, 10)

		if(3.0)
			b_loss += 30
			if (prob(injury_armor(ARMOR_BLAST, null)))
				b_loss = b_loss/2
			if (get_ear_protection() < 2)
				set_ear_damage(ear_damage + (15))
				status_adjust(STAT_DEAFENED, 60)
				deaf_loop.start() // Ear Ringing/Deafness
			if (prob(50) && !shielded)
				status_at_least(STAT_PARALYZED, 10)
				status_at_least(STAT_SLEEPING, 10)

	// focus most of the blast on one organ
	var/obj/item/organ/external/take_blast = pick(organs)
	blast_injury(take_blast.organ_tag, b_loss * 0.9, f_loss * 0.9)

	// distribute the remaining 10% on all limbs equally
	b_loss *= 0.1
	f_loss *= 0.1

	for(var/obj/item/organ/external/temp in organs)
		switch(temp.organ_tag)
			if(BP_HEAD)
				blast_injury(temp.organ_tag, b_loss * 0.2, f_loss * 0.2)
			if(BP_TORSO)
				blast_injury(temp.organ_tag, b_loss * 0.4, f_loss * 0.4)
			else
				blast_injury(temp.organ_tag, b_loss * 0.05, f_loss * 0.05)

/// Explosive blast: concussive (blunt) and thermal (burn) injury to one part.
/mob/living/carbon/human/proc/blast_injury(zone as text, blunt as num, burn as num) as null
	injure(INJURY_BLUNT, blunt, zone)
	injure(INJURY_BURN, burn, zone)

/mob/living/carbon/human/proc/implant_loyalty(override = FALSE as num) as null // Won't override by default.
	if(!CONFIG_GET(flag/use_loyalty_implants) && !override) return // Nuh-uh.

	var/obj/item/implant/loyalty/L = new/obj/item/implant/loyalty(src)
	if(L.handle_implant(src, BP_HEAD))
		L.post_implant(src)

/mob/living/carbon/human/proc/is_loyalty_implanted() as num
	for(var/L in contents_of(src))
		if(istype(L, /obj/item/implant/loyalty))
			for(var/obj/item/organ/external/O in src.organs)
				if(L in O.implants)
					return 1
	return 0

/mob/living/carbon/human/restrained()
	if (get_equipped_item(SLOT_ID_HANDCUFFED))
		return 1
	if (istype(get_equipped_item(SLOT_ID_SUIT), /obj/item/clothing/suit/straight_jacket))
		return 1
	if (istype(get_equipped_item(SLOT_ID_SUIT), /obj/item/clothing/suit/shibari))
		var/obj/item/clothing/suit/shibari/s = get_equipped_item(SLOT_ID_SUIT)
		if(s.rope_mode == "Arms" || s.rope_mode == "Arms and Legs")
			return 1
	return 0


// called when something steps onto a human
// this handles mobs on fire - mulebot and vehicle code has been relocated to /mob/living/Crossed()
/mob/living/carbon/human/Crossed(atom/movable/AM)
	if(AM.is_incorporeal())
		return

	spreadFire(AM)

	..() // call parent because we moved behavior to parent

// Get rank from ID, ID inside PDA, PDA, ID in wallet, etc.
/mob/living/carbon/human/proc/get_authentification_rank(if_no_id = "No id" as text, if_no_job = "No job" as text) as text
	var/obj/item/equipped_item = get_equipped_item(SLOT_ID_ID)
	if(istype(equipped_item, /obj/item/pda))
		var/obj/item/pda/pda = equipped_item
		if (pda.id)
			return pda.id.rank ? pda.id.rank : if_no_job
		else
			return pda.ownrank ? pda.ownrank : if_no_job
	else
		var/obj/item/card/id/id = get_idcard()
		if(id)
			return id.rank ? id.rank : if_no_job
		else
			return if_no_id

//gets assignment from ID or ID inside PDA or PDA itself
//Useful when player do something with computers
/mob/living/carbon/human/proc/get_assignment(if_no_id = "No id" as text, if_no_job = "No job" as text) as text
	var/obj/item/equipped_item = get_equipped_item(SLOT_ID_ID)
	if(istype(equipped_item, /obj/item/pda))
		var/obj/item/pda/pda = equipped_item
		if (pda.id)
			return pda.id.assignment
		else
			return pda.ownjob ? pda.ownjob : if_no_job
	else
		var/obj/item/card/id/id = get_idcard()
		if(id)
			return id.assignment ? id.assignment : if_no_job
		else
			return if_no_id

//gets name from ID or ID inside PDA or PDA itself
//Useful when player do something with computers
/mob/living/carbon/human/proc/get_authentification_name(if_no_id = "Unknown" as text) as text
	var/obj/item/equipped_item = get_equipped_item(SLOT_ID_ID)
	if(istype(equipped_item, /obj/item/pda))
		var/obj/item/pda/pda = equipped_item
		if (pda.id)
			return pda.id.registered_name
		else
			return pda.owner ? pda.owner : if_no_id
	else
		var/obj/item/card/id/id = get_idcard()
		if(id)
			return id.registered_name
		else
			return if_no_id

//repurposed proc. Now it combines get_id_name() and get_face_name() to determine a mob's name variable. Made into a seperate proc as it'll be useful elsewhere
/mob/living/carbon/human/get_visible_name()
	var/datum/act/name_visible/shown = ACT_ATTEMPT(src, name_visible)
	if(ACT_REFUSED_BY(shown))
		return ACT_REPLY(shown)
	act_cancel(shown)

	if(get_equipped_item(SLOT_ID_MASK) && (worn_of(get_equipped_item(SLOT_ID_MASK)).hides&HIDEFACE))	//Wearing a mask which hides our face, use id-name if possible
		return get_id_name("Unknown")
	if(get_equipped_item(SLOT_ID_HEAD) && (worn_of(get_equipped_item(SLOT_ID_HEAD)).hides&HIDEFACE))
		return get_id_name("Unknown")		//Likewise for hats
	var/face_name = get_face_name()
	var/id_name = get_id_name("")
	if((face_name == "Unknown") && id_name && (id_name != face_name))
		return "[face_name] (as [id_name])"
	return face_name

//Returns "Unknown" if facially disfigured and real_name if not. Useful for setting name when polyacided or when updating a human's name variable
/mob/living/carbon/human/proc/get_face_name() as text
	var/obj/item/organ/external/head = get_organ(BP_HEAD)
	if(!head || head.disfigured || head.is_stump() || !real_name || (has_mutation(HUSK)) )	//disfigured. use id-name if possible
		return "Unknown"
	return real_name

//gets name from ID or PDA itself, ID inside PDA doesn't matter
//Useful when player is being seen by other mobs
/mob/living/carbon/human/proc/get_id_name(if_no_id = "Unknown" as text) as text
	. = if_no_id
	if(istype(get_equipped_item(SLOT_ID_ID),/obj/item/pda))
		var/obj/item/pda/P = get_equipped_item(SLOT_ID_ID)
		return P.owner ? P.owner : if_no_id
	if(get_equipped_item(SLOT_ID_ID))
		var/obj/item/card/id/I = get_equipped_item(SLOT_ID_ID).GetID()
		if(I)
			return I.registered_name
	return

//gets ID card object from special clothes slot or null.
/mob/living/carbon/human/proc/get_idcard() as /obj/item/card/id
	if(get_equipped_item(SLOT_ID_ID))
		return get_equipped_item(SLOT_ID_ID).GetID()

//Removed the horrible safety parameter. It was only being used by ninja code anyways.
//Now checks siemens_coefficient of the affected area by default
/mob/living/carbon/human/electrocute_act(shock_damage as num, obj/source, siemens_coeff = 1.0 as num, def_zone = null as text, stun = 1 as num)

	if(in_godmode(src))
		return 0

	if (!def_zone)
		def_zone = pick(BP_L_HAND, BP_R_HAND)

	if(species.siemens_coefficient == -1)
		if(GLOB.stored_shock_by_ref[handle_of(src)])
			GLOB.stored_shock_by_ref[handle_of(src)] += shock_damage
		else
			GLOB.stored_shock_by_ref[handle_of(src)] = shock_damage
		return

	var/obj/item/organ/external/affected_organ = get_organ(check_zone(def_zone))
	siemens_coeff = siemens_coeff * get_siemens_coefficient_organ(affected_organ)
	if(fire_stacks_of(src) < 0) // Water makes you more conductive.
		siemens_coeff *= 1.5

	. = ..(shock_damage, source, siemens_coeff, def_zone, stun)
	// A strong current across the chest can throw the heart into VF.
	if(. > 30 && prob(. - 20))
		induce_arrhythmia(CARDIAC_RHYTHM_VF)

// HUD record links (examine): see TYPE_TABLE_GET(src, hud_record_kinds).

/// TOPIC_REF source: everything this human wears or carries (accessories included).
/mob/living/carbon/human/proc/topic_worn_items() as /list /*returns: list(/atom)*/
	return get_all_contents()

/mob/living/carbon/human/proc/topic_lookitem(datum/act/op/A, href_lookitem /*: /obj/item */) as num
	var/obj/item/I = href_lookitem
	src.examinate(I)
	return TRUE

/mob/living/carbon/human/proc/topic_lookitem_desc_only(datum/act/op/A, href_lookitem_desc_only /*: /obj/item */) as num
	var/mob/user = A.actor
	var/obj/item/I = href_lookitem_desc_only
	if(istype(I,/obj/item/hand))
		to_chat(user,span_warning("You can't see the card faces from here."))
		return
	user.examinate(I, 1)
	return TRUE

/mob/living/carbon/human/topic_flavor_change(datum/act/op/A, href_flavor_change as text)
	var/mob/user = A.actor
	flavor_change_topic(user, href_flavor_change)
	return TRUE

/mob/living/carbon/human/proc/topic_hud_criminal(datum/act/op/A) as num
	var/mob/user = A.actor
	if(hasHUD(user, "security"))
		hud_topic_status(user, "security")
	return TRUE

/mob/living/carbon/human/proc/topic_hud_medical(datum/act/op/A) as num
	var/mob/user = A.actor
	if(hasHUD(user, "medical"))
		hud_topic_status(user, "medical")
	return TRUE

/mob/living/carbon/human/proc/topic_hud_secrecord(datum/act/op/A) as num
	var/mob/user = A.actor
	hud_record_link(user, "security", "show")
	return TRUE

/mob/living/carbon/human/proc/topic_hud_medrecord(datum/act/op/A) as num
	var/mob/user = A.actor
	hud_record_link(user, "medical", "show")
	return TRUE

/mob/living/carbon/human/proc/topic_hud_emprecord(datum/act/op/A) as num
	var/mob/user = A.actor
	hud_record_link(user, "best", "show")
	return TRUE

/mob/living/carbon/human/proc/topic_hud_seccomments(datum/act/op/A) as num
	var/mob/user = A.actor
	hud_record_link(user, "security", "comments")
	return TRUE

/mob/living/carbon/human/proc/topic_hud_medcomments(datum/act/op/A) as num
	var/mob/user = A.actor
	hud_record_link(user, "medical", "comments")
	return TRUE

/mob/living/carbon/human/proc/topic_hud_empcomments(datum/act/op/A) as num
	var/mob/user = A.actor
	hud_record_link(user, "best", "comments")
	return TRUE

/mob/living/carbon/human/proc/topic_hud_secadd(datum/act/op/A) as num
	var/mob/user = A.actor
	hud_record_link(user, "security", "add")
	return TRUE

/mob/living/carbon/human/proc/topic_hud_medadd(datum/act/op/A) as num
	var/mob/user = A.actor
	hud_record_link(user, "medical", "add")
	return TRUE

/mob/living/carbon/human/proc/topic_hud_empadd(datum/act/op/A) as num
	var/mob/user = A.actor
	hud_record_link(user, "best", "add")
	return TRUE

/// The flavor text editor's links: close it, or edit one part.
/mob/living/carbon/human/proc/flavor_change_topic(mob/user, part) as null
	switch(part)
		if("done")
			// flavor_changes is TGUI now; close via SStgui
			SStgui.close_uis(src)
		if("general")
			open_request(src, /datum/prompt/text/flavor_part, PROC_REF(flavor_part_entered), answerer = user, question = "Update the general description of your character. This will be shown regardless of clothing.", default = html_decode(LAZYACCESS(bio.flavor_texts, part)), part = part)	//Separating out OOC notes
		else
			open_request(src, /datum/prompt/text/flavor_part, PROC_REF(flavor_part_entered), answerer = user, question = "Update the flavor text for your [part].", default = html_decode(LAZYACCESS(bio.flavor_texts, part)), part = part)

// --- HUD record links (examine) --------------------------------------------------
// Each HUD reads and writes one record set. The status link edits the "status" set (the
// medical status lives on the general record), the rest the "records" set.

/// HUD type -> list(href prefix, records set, status set, title, comment length).
TYPE_TABLE_DECLARE(/mob/living/carbon/human, hud_record_kinds, list( \
		"security" = list("sec", "security", "security", "Sec. records", MAX_MESSAGE_LEN), \
		"medical" = list("med", "medical", "general", "Med. records", MAX_MESSAGE_LEN), \
		"best" = list("emp", "general", "general", "Emp. records", MAX_RECORD_LENGTH), \
	))


/// Handle a HUD record link for `hud_type`: "show" the record, its "comments", or "add" one.
/mob/living/carbon/human/proc/hud_record_link(mob/user, hud_type as text, what as text) as num
	if(!hasHUD(user, hud_type))
		return
	var/list/kind /*: list(num|text) */ = TYPE_TABLE_GET(src, hud_record_kinds)[hud_type]
	switch(what)
		if("show")
			hud_topic_show_record(user, hud_type)
		if("comments")
			hud_topic_show_comments(user, hud_type)
		if("add")
			var/datum/data/record/R = hud_find_record(kind[2])
			if(R)
				hud_ask_comment(user, R, hud_type, kind[4], kind[5])
	return TRUE

/// Our record in data core set `set_name` ("general", "security" or "medical"), matched through
/// the general record of our ID's name (else our name).
/mob/living/carbon/human/proc/hud_find_record(set_name as num|text) as /datum/data/record
	var/obj/item/card/id/I = GetIdCard()
	var/perpname = I ? I.registered_name : name
	if(!perpname)
		return null
	var/list/records /*: list(/datum/data/record) */
	switch(set_name)
		if("security")
			records = GLOB.data_core.security
		if("medical")
			records = GLOB.data_core.medical
		else
			records = GLOB.data_core.general
	for(var/datum/data/record/E in GLOB.data_core.general)
		if(E.fields["name"] != perpname)
			continue
		for(var/datum/data/record/R in records)
			if(R.fields["id"] == E.fields["id"])
				return R
	return null

/mob/living/carbon/human/proc/hud_no_record(mob/user) as null
	to_chat(user, span_filter_notice("[span_red("Unable to locate a data core entry for this person.")]"))

/// The criminal (security) or physical (medical) status picker.
/mob/living/carbon/human/proc/hud_topic_status(mob/user, hud_type as text) as null
	var/datum/data/record/R = hud_find_record(TYPE_TABLE_GET(src, hud_record_kinds)[hud_type][3])
	if(!R)
		hud_no_record(user)
		return
	if(hud_type == "security")
		open_request(src, /datum/prompt/choice/hud_status, PROC_REF(hud_criminal_status_chosen), answerer = user, question = "Specify a new criminal status for this person.", title = "Security HUD", choices = list("None", "*Arrest*", "Incarcerated", "Parolled", "Released", "Cancel"), record = R, hud_type = "security")
	else
		open_request(src, /datum/prompt/choice/hud_status, PROC_REF(hud_medical_status_chosen), answerer = user, question = "Specify a new medical status for this person.", title = "Medical HUD", choices = list("*SSD*", "*Deceased*", "Physically Unfit", "Active", "Disabled", "Cancel"), record = R, hud_type = "medical")

/// Print the record `hud_type` reads.
/mob/living/carbon/human/proc/hud_topic_show_record(mob/user, hud_type as text) as null
	var/list/kind /*: list(num|text) */ = TYPE_TABLE_GET(src, hud_record_kinds)[hud_type]
	var/datum/data/record/R = hud_find_record(kind[2])
	if(!R)
		hud_no_record(user)
		return
	var/list/text /*: list(text) */ = list()
	switch(hud_type)
		if("security")
			text += span_bold("Name:") + " [R.fields["name"]]	" + span_bold("Criminal Status:") + " [R.fields["criminal"]]"
			text += span_bold("Species:") + " [R.fields["species"]]"
			text += span_bold("Minor Crimes:") + " [R.fields["mi_crim"]]"
			text += span_bold("Details:") + " [R.fields["mi_crim_d"]]"
			text += span_bold("Major Crimes:") + " [R.fields["ma_crim"]]"
			text += span_bold("Details:") + " [R.fields["ma_crim_d"]]"
		if("medical")
			text += span_bold("Name:") + " [R.fields["name"]]	" + span_bold("Blood Type:") + " [R.fields["b_type"]]	" + span_bold("Blood Basis:") + " [R.fields["blood_reagent"]]"
			text += span_bold("Species:") + " [R.fields["species"]]"
			text += span_bold("DNA:") + " [R.fields["b_dna"]]"
			text += span_bold("Minor Disabilities:") + " [R.fields["mi_dis"]]"
			text += span_bold("Details:") + " [R.fields["mi_dis_d"]]"
			text += span_bold("Major Disabilities:") + " [R.fields["ma_dis"]]"
			text += span_bold("Details:") + " [R.fields["ma_dis_d"]]"
		else
			text += span_bold("Name:") + " [R.fields["name"]]"
			text += span_bold("Species:") + " [R.fields["species"]]"
			text += span_bold("Assignment:") + " [R.fields["real_rank"]] ([R.fields["rank"]])"
			text += span_bold("Home System:") + " [R.fields["home_system"]]"
			text += span_bold("Birthplace:") + " [R.fields["birthplace"]]"
			text += span_bold("Citizenship:") + " [R.fields["citizenship"]]"
			text += span_bold("Primary Employer:") + " [R.fields["faction"]]"
			text += span_bold("Religious Beliefs:") + " [R.fields["religion"]]"
			text += span_bold("Known Languages:") + " [R.fields["languages"]]"
	text += span_bold("Notes:") + " [R.fields["notes"]]"
	text += "<a href='byond://?src=[REF(src)];[kind[1]]recordComment=`'>\[View Comment Log\]</a>"
	to_chat(user, span_filter_notice("[jointext(text, "<br>")]"))

/// Print the comment log of the record `hud_type` reads.
/mob/living/carbon/human/proc/hud_topic_show_comments(mob/user, hud_type as text) as null
	var/list/kind /*: list(num|text) */ = TYPE_TABLE_GET(src, hud_record_kinds)[hud_type]
	var/datum/data/record/R = hud_find_record(kind[2])
	if(!R)
		hud_no_record(user)
		return
	var/counter = 1
	while(R.fields["com_[counter]"])
		to_chat(user, "[R.fields["com_[counter]"]]")
		counter++
	if(counter == 1)
		to_chat(user, span_filter_notice("No comment found."))
	to_chat(user, span_filter_notice("<a href='byond://?src=[REF(src)];[kind[1]]recordadd=`'>\[Add comment\]</a>"))

/// Editing one flavor text part. Re-checked on the answer: it's your own.
/datum/prompt/text/flavor_part
	title = "Flavor Text"
	multiline = TRUE
	timeout = 0
	var/part //: num|text|null

/datum/prompt/text/flavor_part/recheck_extra()
	if(!isnull(value) && answerer != owner)
		return "not yours"

/mob/living/carbon/human/proc/flavor_part_entered(datum/act/request/A) as null
	if(!A.answer)
		return
	return flavor_part_entered_apply(A)

/mob/living/carbon/human/proc/flavor_part_entered_apply(datum/act/request/A) as null
	var/datum/prompt/text/flavor_part/ask = A.answer
	var/msg = strip_html_simple(ask.value)
	if(msg)
		LAZYSET(bio.flavor_texts, ask.part, msg)
		open_flavor_panel(src)

/// The user's HUD of `hud_type` still works and they can act.
/mob/living/carbon/human/proc/hud_still_usable(mob/user, hud_type /*: path|text */) as num
	return !user.stat && !user.restrained() && hasHUD(user, hud_type)

/// Whoever changed a record through their HUD sees it change: their HUD re-reads what it shows (MOB_KEY_VIEW).
/mob/living/carbon/human/proc/hud_record_changed(mob/user) as null
	PUBLISH_CHANGE(user, MOB_KEY_VIEW)

/// A record status picked through a HUD on the subject. Re-checked on the answer: the HUD still works.
/datum/prompt/choice/hud_status
	timeout = 0
	var/datum/data/record/record
	var/hud_type //: path|null
	var/record_expected = FALSE as num

CAPABILITIES(/datum/prompt/choice/hud_status)
	ref_one(nameof(record), /datum/data/record)

/datum/prompt/choice/hud_status/prepare(datum/act/A)
	. = ..()
	var/datum/data/record/captured_record = record
	record_expected = !isnull(captured_record)
	rel_clear(src, nameof(record))
	if(captured_record && !QDELETED(captured_record))
		rel_set(src, nameof(record), captured_record)

/datum/prompt/choice/hud_status/recheck_extra()
	if(record_expected && QDELETED(record))
		return "gone"
	if(isnull(value))
		return
	var/mob/living/carbon/human/H = owner
	return H.hud_still_usable(answerer, hud_type) ? null : "HUD unusable"

/// A record comment added through a HUD on the subject. Re-checked on the answer: the HUD still works.
/datum/prompt/text/hud_comment
	question = "Add Comment:"
	multiline = TRUE
	timeout = 0
	var/datum/data/record/record
	var/hud_type //: path|null
	var/record_expected = FALSE as num

CAPABILITIES(/datum/prompt/text/hud_comment)
	ref_one(nameof(record), /datum/data/record)

/datum/prompt/text/hud_comment/prepare(datum/act/A)
	. = ..()
	var/datum/data/record/captured_record = record
	record_expected = !isnull(captured_record)
	rel_clear(src, nameof(record))
	if(captured_record && !QDELETED(captured_record))
		rel_set(src, nameof(record), captured_record)

/datum/prompt/text/hud_comment/recheck_extra()
	if(record_expected && QDELETED(record))
		return "gone"
	if(isnull(value))
		return
	var/mob/living/carbon/human/H = owner
	return H.hud_still_usable(answerer, hud_type) ? null : "HUD unusable"

/mob/living/carbon/human/proc/hud_criminal_status_chosen(datum/act/request/A) as null
	if(!A.answer)
		return
	return hud_criminal_status_chosen_apply(A)

/mob/living/carbon/human/proc/hud_criminal_status_chosen_apply(datum/act/request/A) as null
	var/datum/prompt/choice/hud_status/ask = A.answer
	var/setcriminal = ask.value
	var/mob/user = ask.answerer
	if(setcriminal == "Cancel")
		return
	var/datum/data/record/R = ask.record
	R.set_fields_at("criminal", setcriminal)
	flag_hud_update(WANTED_HUD)
	hud_record_changed(user)

/mob/living/carbon/human/proc/hud_medical_status_chosen(datum/act/request/A) as null
	if(!A.answer)
		return
	return hud_medical_status_chosen_apply(A)

/mob/living/carbon/human/proc/hud_medical_status_chosen_apply(datum/act/request/A) as null
	var/datum/prompt/choice/hud_status/ask = A.answer
	var/setmedical = ask.value
	var/mob/user = ask.answerer
	if(setmedical == "Cancel")
		return
	var/datum/data/record/R = ask.record
	R.set_fields_at("p_stat", setmedical)
	if(GLOB.PDA_Manifest.len)
		GLOB.PDA_Manifest.Cut()
	hud_record_changed(user)

/// Asks for a comment to add to record R through a HUD of `hud_type`.
/mob/living/carbon/human/proc/hud_ask_comment(mob/user, datum/data/record/R, hud_type as text, title as text, max_length as num) as null
	open_request(src, /datum/prompt/text/hud_comment, PROC_REF(hud_comment_entered), answerer = user, title = title, max_len = max_length, name_text = max_length && max_length <= MAX_NAME_LEN, record = R, hud_type = hud_type)

/mob/living/carbon/human/proc/hud_comment_entered(datum/act/request/A) as null
	if(!A.answer)
		return
	return hud_comment_entered_apply(A)

/mob/living/carbon/human/proc/hud_comment_entered_apply(datum/act/request/A) as null
	var/datum/prompt/text/hud_comment/ask = A.answer
	var/t1 = ask.value
	var/mob/user = ask.answerer
	if(!t1)
		return
	var/datum/data/record/R = ask.record
	var/counter = 1
	while(R.fields[text("com_[]", counter)])
		counter++
	if(ishuman(user))
		var/mob/living/carbon/human/U = user
		R.set_fields_at(text("com_[counter]"), text("Made by [U.get_authentification_name()] ([U.get_assignment()]) on [time2text(world.realtime, "DDD MMM DD hh:mm:ss")], [GLOB.game_year]<BR>[t1]"))
	if(istype(user,/mob/living/silicon/robot))
		var/mob/living/silicon/robot/U = user
		R.set_fields_at(text("com_[counter]"), text("Made by [U.name] ([U.modtype] [U.braintype]) on [time2text(world.realtime, "DDD MMM DD hh:mm:ss")], [GLOB.game_year]<BR>[t1]"))

///eyecheck()
///Returns a number between -1 to 2
/mob/living/carbon/human/eyecheck()

	var/obj/item/organ/internal/eyes/I

	if(organ_in(O_EYES)) // Eyes are fucked, not a 'weak point'.
		I = organ_in(O_EYES)
		if(I.is_broken())
			return FLASH_PROTECTION_MAJOR
	else if(!species.dispersed_eyes) // They can't be flashed if they don't have eyes, or widespread sensing surfaces.
		return FLASH_PROTECTION_MAJOR

	var/number = get_equipment_flash_protection()
	if(I)
		number = I.get_total_protection(number)
		I.additional_flash_effects(number)
	return number

/mob/living/carbon/human/flash_eyes(intensity = FLASH_PROTECTION_MODERATE as num, override_blindness_check = FALSE as num, affect_silicon = FALSE as num, visual = FALSE as num, type /*: path */ = /atom/movable/screen/fullscreen/flash)
	if(organ_in(O_EYES)) // Eyes are fucked, not a 'weak point'.
		var/obj/item/organ/internal/eyes/I = organ_in(O_EYES)
		I.additional_flash_effects(intensity)
	return ..()

#define add_clothing_protection(A)	\
	var/obj/item/clothing/C = A; \
	flash_protection += C.flash_protection; \

/mob/living/carbon/human/proc/get_equipment_flash_protection() as num
	var/flash_protection = 0

	if(istype(get_equipped_item(SLOT_ID_HEAD), /obj/item/clothing/head))
		add_clothing_protection(get_equipped_item(SLOT_ID_HEAD))
	if(istype(get_equipped_item(SLOT_ID_EYES), /obj/item/clothing/glasses))
		add_clothing_protection(get_equipped_item(SLOT_ID_EYES))
	if(istype(get_equipped_item(SLOT_ID_MASK), /obj/item/clothing/mask))
		add_clothing_protection(get_equipped_item(SLOT_ID_MASK))

	return flash_protection

#undef add_clothing_protection

//Used by various things that knock people out by applying blunt trauma to the head.
//Checks that the species has a "head" (brain containing organ) and that hit_zone refers to it.
/mob/living/carbon/human/proc/headcheck(target_zone as text, brain_tag = O_BRAIN as text) as num

	var/obj/item/organ/affecting = organ_in(brain_tag)

	target_zone = check_zone(target_zone)
	if(!affecting || affecting.parent_organ != target_zone)
		return 0

	//if the parent organ is significantly larger than the brain organ, then hitting it is not guaranteed
	var/obj/item/organ/parent = get_organ(target_zone)
	if(!parent)
		return 0

	if(parent.w_class > affecting.w_class + 1)
		return prob(100 / 2**(parent.w_class - affecting.w_class - 1))

	return 1

/mob/living/carbon/human/IsAdvancedToolUser(silent)
	if(get_feralness())
		to_chat(src, span_warning("Your primitive mind can't grasp the concept of that thing."))
		return 0
	if(species.has_fine_manipulation)
		return 1
	if(!silent)
		to_chat(src, span_warning("You don't have the dexterity to use that!"))
	return 0

/mob/living/carbon/human/abiotic(full_body = 0 as num)
	if(full_body && ((get_equipped_item(SLOT_ID_HAND_L) && !( item_rules_of(get_equipped_item(SLOT_ID_HAND_L)).abstract )) || (get_equipped_item(SLOT_ID_HAND_R) && !( item_rules_of(get_equipped_item(SLOT_ID_HAND_R)).abstract )) || (get_equipped_item(SLOT_ID_BACK) || get_equipped_item(SLOT_ID_MASK) || get_equipped_item(SLOT_ID_HEAD) || get_equipped_item(SLOT_ID_SHOES) || get_equipped_item(SLOT_ID_UNIFORM) || get_equipped_item(SLOT_ID_SUIT) || get_equipped_item(SLOT_ID_EYES) || get_equipped_item(SLOT_ID_EAR_L) || get_equipped_item(SLOT_ID_EAR_R) || get_equipped_item(SLOT_ID_GLOVES))))
		return 1

	if( (get_equipped_item(SLOT_ID_HAND_L) && !item_rules_of(get_equipped_item(SLOT_ID_HAND_L)).abstract) || (get_equipped_item(SLOT_ID_HAND_R) && !item_rules_of(get_equipped_item(SLOT_ID_HAND_R)).abstract) )
		return 1

	return 0

/mob/living/carbon/human/proc/check_dna() as null
	dna.check_integrity(src)
	return

/mob/living/carbon/human/get_species()
	if(!species)
		set_species()
	return species.name

/mob/living/carbon/human/proc/play_xylophone() as null
	if(COOLDOWN_FINISHED(cooldowns_view(src), xylophone))
		act_message(src, null, MSG_SELF(span_notice("You begin to play a spooky refrain on your ribcage.")), \
			MSG_OTHERS(span_filter_notice("[span_red("%U% begins playing %THEIR% ribcage like a xylophone. It's quite spooky.")]")), \
			MSG_BLIND(span_filter_notice("[span_red("You hear a spooky xylophone melody.")]")))
		var/song = SFX_EFFECTS_XYLOPHONE_MIX
		playsound(src, song, 50, 1, -1)
		STATE_SET(src, cooldowns, xylophone, world.time + (2 MINUTES))
	return

/mob/living/proc/check_has_mouth() as num
	return 1

/mob/living/carbon/human/check_has_mouth()
	// Todo, check stomach organ when implemented.
	var/obj/item/organ/external/head/H = get_organ(BP_HEAD)
	if(!H || !H.can_intake_reagents)
		return 0
	return 1

/// The Morph menu entry shows on a human with the morph mutation (only an admin hand grants it).
/mob/living/carbon/human/proc/morph_ready(datum/act/op/A) /*returns: path*/
	if(!has_mutation(mMorph))
		return MSG(req_silent)
	return null

/mob/living/carbon/human/proc/morph_chosen(datum/act/op/A) as num
	morph()
	return OP_OK

/// Asks for a new look: hair, facial hair and colors, each skippable.
/mob/living/carbon/human/proc/morph() as null
	if(stat!=CONSCIOUS)
		return

	if(!has_mutation(mMorph))
		return

	// Offered from the built style lists, which hold no abstract placeholder styles.
	var/list/hairs = assoc_to_keys(GLOB.hair_styles_list)
	var/list/fhairs = assoc_to_keys(GLOB.facial_hair_styles_list)

	// Every question can be skipped (cancel keeps what you have).
	var/datum/morph_review/review = new
	rel_set(review, nameof(review.actor), src)
	review.hairs = hairs
	review.fhairs = fhairs
	review.start()

/// The morph questions, one after another; each can be skipped (a cancel answers "").
/// Re-checked before every step: still conscious and still a morph.
/datum/morph_review
	parent_type = /datum/prompt_workflow
	var/mob/living/carbon/human/actor
	var/list/hairs //: list(text)
	var/list/fhairs //: list(text)
	var/facial_color //: text|null
	var/hair_color //: text|null
	var/eye_color //: text|null
	var/hair //: text|null
	var/facial //: text|null

CAPABILITIES(/datum/morph_review)
	ref_one(nameof(actor), /mob/living/carbon/human)

/datum/prompt/color/morph
	title = "Character Generation"
	timeout = 0

/datum/prompt/color/morph/recheck_extra()
	. = ..()
	if(.)
		return
	var/datum/morph_review/review = owner
	return review.why_not()

/datum/prompt/choice/morph
	title = "Character Generation"
	timeout = 0

/datum/prompt/choice/morph/recheck_extra()
	. = ..()
	if(.)
		return
	var/datum/morph_review/review = owner
	return review.why_not()

/datum/morph_review/proc/why_not() as text
	if(QDELETED(actor))
		return "gone"
	if(actor.stat != CONSCIOUS)
		return "not conscious"
	return actor.has_mutation(mMorph) ? null : "not a morph"

/datum/morph_review/proc/start() as null
	if(why_not())
		retire()
		return
	run_review_step(PROC_REF(start_step))

/datum/morph_review/proc/run_review_step(step as text, datum/act/request/A) as null
	PROC_SLOT(step)
	var/datum/result/result = safe_call(step, A)
	if(!result.ok)
		stack_trace("morph step [step]: [result.error]")
		retire()

/datum/morph_review/proc/accept_or_skip(datum/act/request/A) /*returns: num|/datum/request*/
	// Even an old cancel_answer empty string resumed and rechecked the flow.
	return !why_not() && (A.answer || (A.request.outcome == REQ_CANCELLED && isnull(A.request.value)))

/datum/morph_review/proc/start_step() as null
	open_request(src, /datum/prompt/color/morph, PROC_REF(facial_color_picked), answerer = actor, question = "Please select facial hair color.", default = actor.looks.facial_color)

/datum/morph_review/proc/facial_color_picked(datum/act/request/A) as null
	run_review_step(PROC_REF(facial_color_picked_step), A)

/datum/morph_review/proc/facial_color_picked_step(datum/act/request/A) as null
	if(!accept_or_skip(A))
		retire()
		return
	facial_color = A.answer ? text_or_null(A.request.value) : ""
	open_request(src, /datum/prompt/color/morph, PROC_REF(hair_color_picked), answerer = actor, question = "Please select hair color.", default = actor.looks.hair_color)

/datum/morph_review/proc/hair_color_picked(datum/act/request/A) as null
	run_review_step(PROC_REF(hair_color_picked_step), A)

/datum/morph_review/proc/hair_color_picked_step(datum/act/request/A) as null
	if(!accept_or_skip(A))
		retire()
		return
	hair_color = A.answer ? text_or_null(A.request.value) : ""
	open_request(src, /datum/prompt/color/morph, PROC_REF(eye_color_picked), answerer = actor, question = "Please select eye color.", default = actor.looks.eyes_color)

/datum/morph_review/proc/eye_color_picked(datum/act/request/A) as null
	run_review_step(PROC_REF(eye_color_picked_step), A)

/datum/morph_review/proc/eye_color_picked_step(datum/act/request/A) as null
	if(!accept_or_skip(A))
		retire()
		return
	eye_color = A.answer ? text_or_null(A.request.value) : ""
	open_request(src, /datum/prompt/choice/morph, PROC_REF(hair_picked), answerer = actor, question = "Please select hair style", choices = hairs)

/datum/morph_review/proc/hair_picked(datum/act/request/A) as null
	run_review_step(PROC_REF(hair_picked_step), A)

/datum/morph_review/proc/hair_picked_step(datum/act/request/A) as null
	if(!accept_or_skip(A))
		retire()
		return
	hair = A.answer ? text_or_null(A.request.value) : ""
	open_request(src, /datum/prompt/choice/morph, PROC_REF(facial_picked), answerer = actor, question = "Please select facial style", choices = fhairs)

/datum/morph_review/proc/facial_picked(datum/act/request/A) as null
	run_review_step(PROC_REF(facial_picked_step), A)

/datum/morph_review/proc/facial_picked_step(datum/act/request/A) as null
	if(!accept_or_skip(A))
		retire()
		return
	facial = A.answer ? text_or_null(A.request.value) : ""
	open_request(src, /datum/prompt/choice/morph, PROC_REF(gender_picked), answerer = actor, question = "Please select gender.", choices = list("Male", "Female", "Neutral"), buttons = TRUE)

/datum/morph_review/proc/gender_picked(datum/act/request/A) as null
	run_review_step(PROC_REF(gender_picked_step), A)

/datum/morph_review/proc/gender_picked_step(datum/act/request/A) as null
	if(accept_or_skip(A))
		actor.morph_answered(facial_color, hair_color, eye_color, hair, facial, A.answer ? A.request.value : "")
	retire()

/mob/living/carbon/human/proc/morph_answered(new_facial as text, new_hair as text, new_eyes as text, new_h_style as text, new_f_style as text, new_gender as text) as null
	if(new_facial)
		looks.set_facial_color(new_facial)
	if(new_hair)
		looks.set_hair_color(new_hair)
	if(new_eyes)
		looks.set_eyes_color(new_eyes)
	if(new_h_style)
		looks.set_hair_style(new_h_style)
	if(new_f_style)
		looks.set_facial_style(new_f_style)
	switch(new_gender)
		if("Male")
			set_gender(MALE)
		if("Female")
			set_gender(FEMALE)
		if("Neutral")
			set_gender(NEUTER)
	check_dna()
	act_message(src, null, MSG_SELF(span_notice("You change your appearance!")), \
		MSG_OTHERS(span_notice("%U% morphs and changes %THEIR% appearance!")), \
		MSG_BLIND(span_filter_notice("[span_red("Oh, god!  What the hell was that?  It sounded like flesh getting squished and bone ground into a different shape!")]")))

/mob/living/carbon/human/proc/remotesay() as null
	set name = "Project mind"

	if(stat != CONSCIOUS)
		return

	if(!(src.has_mutation(mRemotetalk)))
		return // the gene's unapply revokes its grant; any other source keeps the verb
	var/list/creatures /*: list(/mob/living/carbon) */ = list()
	for(var/mob/living/carbon/h in REGISTRY_MEMBERS(REGISTRY_MOBS))
		if(h == src) // Don't target self
			continue
		creatures += h
	open_request(src, /datum/prompt/choice/remotesay_target, PROC_REF(remotesay_target_chosen), answerer = src, choices = creatures)

/// Re-checked on the answer: conscious and still telepathic.
/datum/prompt/choice/remotesay_target
	value = null //: /mob/living/carbon|null
	title = "Project Mind"
	question = "Who do you want to project your mind to?"
	timeout = 0
	ask_flags = ASK_CONSCIOUS

/datum/prompt/choice/remotesay_target/recheck_extra()
	if(!answerer.has_mutation(mRemotetalk))
		return "not telepathic"
	if(!isnull(value))
		var/mob/selected = value
		if(!istype(selected) || QDELETED(selected))
			return "gone"

/// Captures the original recipient weakly while the speaker writes the message.
/datum/prompt/text/remotesay
	question = "What do you wish to say?"
	timeout = 0
	ask_flags = ASK_CONSCIOUS
	var/mob/recipient
	var/recipient_expected = FALSE as num

CAPABILITIES(/datum/prompt/text/remotesay)
	ref_one(nameof(recipient), /mob)

/datum/prompt/text/remotesay/prepare(datum/act/A)
	. = ..()
	var/mob/captured_recipient = recipient
	recipient_expected = !isnull(captured_recipient)
	rel_clear(src, nameof(recipient))
	if(captured_recipient && !QDELETED(captured_recipient))
		rel_set(src, nameof(recipient), captured_recipient)

/datum/prompt/text/remotesay/recheck_extra()
	if(!answerer.has_mutation(mRemotetalk))
		return "not telepathic"
	if(recipient_expected && QDELETED(recipient))
		return "gone"

/mob/living/carbon/human/proc/remotesay_target_chosen(datum/act/request/A) as null
	if(!A.answer)
		return
	return remotesay_target_apply(A)

/mob/living/carbon/human/proc/remotesay_target_apply(datum/act/request/A) as null
	var/mob/recipient = A.answer.value
	open_request(src, /datum/prompt/text/remotesay, PROC_REF(remotesay_answered), answerer = src, recipient = recipient)

/mob/living/carbon/human/proc/remotesay_answered(datum/act/request/A) as null
	if(!A.answer)
		return
	return remotesay_apply(A)

/mob/living/carbon/human/proc/remotesay_apply(datum/act/request/A) as null
	var/datum/prompt/text/remotesay/ask = A.answer
	var/mob/target = ask.recipient
	var/say = ask.value
	if(target.has_mutation(mRemotetalk))
		target.show_message(span_filter_say("[span_blue("You hear [src.real_name]'s voice: [say]")]"))
	else
		target.show_message(span_filter_say("[span_blue("You hear a voice that seems to echo around the room: [say]")]"))
	src.show_message(span_filter_say("[span_blue("You project your mind into [target.real_name]: [say]")]"))
	log_talk("(TPATH to [key_name(target)]) [say]", LOG_SAY)
	for(var/mob/observer/dead/G in REGISTRY_MEMBERS(REGISTRY_MOBS))
		G.show_message(span_filter_say(span_italics("Telepathic message from " + span_bold("[src]") + " to " + span_bold("[target]") + ": [say]")))

/mob/living/carbon/human/proc/remoteobserve() as null
	set name = "Remote View"

	if(stat != CONSCIOUS)
		return

	if(is_remote_viewing())
		reset_perspective()
		return

	var/list/mob/creatures = list()

	var/turf/current = get_turf(src) // Needs to be on station or same z to perform telepathy
	for(var/mob/living/carbon/h in REGISTRY_MEMBERS(REGISTRY_MOBS))
		var/turf/temp_turf = get_turf(h)
		if(!istype(temp_turf,/turf/)) // Nullcheck fix
			continue
		if(h == src)
			continue
		if(!((temp_turf.z in using_map.station_levels) || current.z == temp_turf.z) || h.stat!=CONSCIOUS) // Needs to be on station or same z to perform telepathy
			continue
		creatures += h

	open_request(src, /datum/prompt/choice/remoteobserve, PROC_REF(remoteobserve_chosen), answerer = src, choices = creatures)

/// Re-checked on the answer: both conscious, and not already viewing.
/datum/prompt/choice/remoteobserve
	value = null //: /mob|null
	question = "Who do you want to project your mind to?"
	timeout = 0
	ask_flags = ASK_CONSCIOUS

/datum/prompt/choice/remoteobserve/recheck_extra()
	if(isnull(value))
		return
	var/mob/target = value
	if(!istype(target) || QDELETED(target))
		return "gone"
	if(target.stat != CONSCIOUS || answerer.is_remote_viewing())
		return "can't view"

/mob/living/carbon/human/proc/remoteobserve_chosen(datum/act/request/A) as null
	if(!A.answer)
		return
	return remoteobserve_apply(A)

/mob/living/carbon/human/proc/remoteobserve_apply(datum/act/request/A) as null
	var/mob/target = A.answer.value
	begin_remote_view(/datum/remote_view/mremote_mutation, target)

/mob/living/carbon/human/get_visible_gender(mob/user, force as num)
	switch(force)
		if(VISIBLE_GENDER_FORCE_PLURAL)
			return PLURAL
		if(VISIBLE_GENDER_FORCE_IDENTIFYING)
			return get_gender()
		if(VISIBLE_GENDER_FORCE_BIOLOGICAL)
			return gender
		else
			if(((worn_of(get_equipped_item(SLOT_ID_MASK)).hides & HIDEFACE) || (worn_of(get_equipped_item(SLOT_ID_HEAD)).hides & HIDEMASK) || (worn_of(get_equipped_item(SLOT_ID_HEAD)).hides & HIDEFACE)) && (worn_of(get_equipped_item(SLOT_ID_SUIT)).hides & HIDEJUMPSUIT))
				return PLURAL
			if(species?.ambiguous_genders && user)
				if(ishuman(user))
					var/mob/living/carbon/human/human = user
					if(!istype(human.species, species))
						return PLURAL
				else if(!isobserver(user) && !issilicon(user))
					return PLURAL
			return get_gender()

/mob/living/carbon/human/proc/increase_germ_level(n as num) as null
	if(get_equipped_item(SLOT_ID_GLOVES))
		get_equipped_item(SLOT_ID_GLOVES).adjust_germ_level(n)
	else
		adjust_germ_level(n)

/mob/living/carbon/human/revive()

	if(should_have_organ(O_HEART))
		vessel.add_reagent(REAGENT_ID_BLOOD,blood_capacity()-vessel.total_volume)
		fixblood()

	species.create_organs(src) // Reset our organs/limbs.
	restore_all_organs()       // Reapply robotics/amputated status from preferences.

	if(!client || !key) //Don't boot out anyone already in the mob.
		// A loose brain that hosts this body's character goes home.
		for (var/obj/item/organ/internal/brain/H in REGISTRY_MEMBERS(REGISTRY_BRAIN_ORGANS))
			var/datum/mind_host/host = get_mind_host(H)
			var/datum/mind/brain_mind = host?.hosted_mind()
			if(brain_mind && brain_mind.get_identity() == identity())
				host.release_mind(src, "revived body reclaimed its brain")
				ended_with(H, src)
				break

	// Traitgenes Disable all traits currently active, before prefs.copy_to() is applied, as it refreshes the traits list!
	for(var/datum/gene/trait/gene in GLOB.dna_genes)
		if(gene.name in STATE_GET(src, mob_misc, active_genes))
			gene.deactivate(src)
			gene.mark_active(src, FALSE)

	// Reapply markings/appearance from prefs for player mobs
	if(client) //just to be sure
		client.prefs.copy_to(src)
		if(dna)
			dna.ResetUIFrom(src)
			sync_dna_traits(TRUE) // Traitgenes Sync traits to genetics if needed
			sync_organ_dna()
	initialize_vessel()

	set_losebreath(0)

	..()

/mob/living/carbon/human/proc/is_lung_ruptured() as num
	var/obj/item/organ/internal/lungs/L = organ_in(O_LUNGS)
	return L && L.is_bruised()

/mob/living/carbon/human/proc/rupture_lung(gradual as num) as null
	var/obj/item/organ/internal/lungs/L = organ_in(O_LUNGS)

	if(L)
		if(gradual && (L.damage < (L.min_bruised_damage-1))) //We do slow ticking damage up to 9. After 9, we rupture completely.
			injure(INJURY_PIERCE, 1, L, flags = INJURE_IGNORE_RESISTANCE | INJURE_SILENT)
		else
			L.rupture()

/*
/mob/living/carbon/human/verb/simulate()
	set name = "sim"
	set background = 1

	var/damage = tgui_input_number(src, "Wound damage","Wound damage")

	var/germs = 0
	var/tdamage = 0
	var/ticks = 0
	while (germs < 2501 && ticks < 100000 && round(damage/10)*20)
		log_misc("VIRUS TESTING: [ticks] : germs [germs] tdamage [tdamage] prob [round(damage/10)*20]")
		ticks++
		if (prob(round(damage/10)*20))
			germs++
		if (germs == 100)
			to_world("Reached stage 1 in [ticks] ticks")
		if (germs > 100)
			if (prob(10))
				damage++
				germs++
		if (germs == 1000)
			to_world("Reached stage 2 in [ticks] ticks")
		if (germs > 1000)
			damage++
			germs++
		if (germs == 2500)
			to_world("Reached stage 3 in [ticks] ticks")
	to_world("Mob took [tdamage] tox damage")
*/
//returns 1 if made bloody, returns 0 otherwise

/mob/living/carbon/human/add_blood(mob/living/carbon/human/M as mob)
	if (!..())
		return 0
	//if this blood isn't already in the list, add it
	if(istype(M))
		add_blooddna(M.dna,M)
	set_hand_blood_color(get_blood_color(src))
	grant(src, granted_verb(/mob/living/carbon/human/proc/bloody_doodle), src)
	return 1 //we applied blood to the item

/mob/living/carbon/human/proc/get_full_print() as text
	if(!dna || !dna.dna_ready)
		return
	return md5(dna.GetUniIdentity())

/mob/living/carbon/human/wash(clean_types as num)
	. = ..()

	STATE_SET(src, human_misc, body_writing, null)

	//Always do hands (or whatever's on our hands)
	if(get_equipped_item(SLOT_ID_GLOVES))
		get_equipped_item(SLOT_ID_GLOVES).wash(clean_types)
		get_equipped_item(SLOT_ID_GLOVES).set_germs(0)
	else
		STATE_SET(src, mob_misc, bloody_hands, 0)
		set_germs(0)

	if(get_equipped_item(SLOT_ID_SHOES))
		get_equipped_item(SLOT_ID_SHOES).wash(clean_types)
		get_equipped_item(SLOT_ID_SHOES).set_germs(0)
	else if(feet_blood_color || LAZYLEN(feet_blood_DNA))
		clear_feet_blood_DNA()
		set_feet_blood_DNA(null)
		set_feet_blood_color(null)


/mob/living/carbon/human/get_visible_implants(class = 0 as num)

	var/list/visible_implants /*: list(/obj/item) */ = list()
	for(var/obj/item/organ/external/organ in src.organs)
		for(var/obj/item/O in organ.implants)
			if(!istype(O,/obj/item/implant) && (O.w_class > class) && !istype(O,/obj/item/material/shard/shrapnel) && !istype(O,/obj/item/nif))
				visible_implants += O

	return(visible_implants)

/mob/living/carbon/human/embedded_needs_process()
	for(var/obj/item/organ/external/organ in src.organs)
		for(var/obj/item/O in organ.implants)
			if(!istype(O, /obj/item/implant)) //implant type items do not cause embedding effects, see handle_embedded_objects()
				return 1
	return 0

/mob/living/carbon/human/proc/handle_embedded_objects() as null

	for(var/obj/item/organ/external/organ in src.organs)
		if(organ.splinted) //Splints prevent movement.
			continue
		for(var/obj/item/O in organ.implants)
			if(!istype(O,/obj/item/implant) && prob(5)) //Moving with things stuck in you could be bad.
				// All kinds of embedded objects cause bleeding.
				if(!can_feel_pain(organ.organ_tag))
					to_chat(src, span_warning("You feel [O] moving inside your [organ.name]."))
				else
					var/msg = pick( \
						span_warning("A spike of pain jolts your [organ.name] as you bump [O] inside."), \
						span_warning("Your movement jostles [O] in your [organ.name] painfully."), \
						span_warning("Your movement jostles [O] in your [organ.name] painfully."))
					custom_pain(msg, 40)

				injure(INJURY_CUT, rand(1,3), organ.organ_tag, O)
				if(!(organ.is_robotic()) && (should_have_organ(O_HEART))) //There is no blood in protheses.
					organ.set_status(organ.status | ORGAN_BLEEDING)

MSG_DEF_SELF(human/no_pulse, span_danger("%T% has no pulse!"))

/// Counting a pulse: the target has one to count, and who counts is told that both must stay still.
/mob/living/carbon/human/proc/check_pulse_started(datum/act/op/A) /*returns: path*/
	var/mob/user = A.actor
	var/self = (user == src)
	if(!pulse)
		return MSG(human/no_pulse)
	to_chat(user, span_notice("[self ? "You have a" : "[src] has a"] pulse! Counting..."))
	to_chat(user, span_filter_notice("You must[self ? "" : " both"] remain still until counting is finished."))

/mob/living/carbon/human/proc/check_pulse_begins(datum/act/op/A) as /list /*returns: list(text)*/
	if(A.actor == src)
		return msg_text(span_filter_notice("You begin counting your pulse."), span_notice("%U% begins counting %THEIR% pulse."))
	return msg_text(span_filter_notice("You begin counting %T%'s pulse."), span_notice("%U% kneels down, puts %THEIR% hand on %T%'s wrist and begins counting %THEIR% pulse."))

/mob/living/carbon/human/proc/check_pulse_human_done(datum/act/op/A) as null
	var/mob/usr_mob = A.actor
	var/self = (usr_mob == src)
	var/message = span_notice("[self ? "Your" : "[src]'s"] pulse is [src.get_pulse(GETPULSE_HAND)].")
	to_chat(usr_mob,message)

/mob/living/carbon/human/proc/check_pulse_human_failed(datum/act/op/A) as null
	var/mob/usr_mob = A.actor
	to_chat(usr_mob, span_warning("You failed to check the pulse. Try again."))

/// `keep_organs`: change the species' facts (languages, verbs, components, factors, HUD) but
/// keep the body and organs it has, e.g. a nymph taking over a synthetic body (D21).
/mob/living/carbon/human/proc/set_species(new_species as text, keep_organs = FALSE as num) as num
	// the first species of a canonical subtype (skrell, xdrone, monkey) is its compiled one, whatever species its maker passed (was forced_initial_species)
	if(!species && initial(species_at_make))
		new_species = initial(species_at_make)

	if(!dna)
		if(!new_species)
			new_species = SPECIES_HUMAN
	else
		if(!new_species)
			new_species = dna.species
		else
			dna.species = new_species

	// No more invisible screaming wheelchairs because of set_species() typos.
	if(!GLOB.all_species[new_species])
		new_species = SPECIES_HUMAN

	var/datum/species/old_species = species
	if(species)

		if(species.name && species.name == new_species && species.name != "Custom Species")
			return
		// A protean folded into its control cluster unfolds before its swarm goes away.
		var/datum/forms/protean/protean_forms = get_protean_forms()
		if(protean_forms?.in_rig())
			protean_forms.leave_rig()
			log_game("SPECIES: [key_name(src)] unfolded from their control cluster for a species change to [new_species].")
		if(species.language)
			remove_language(species.language)
		if(species.default_language)
			remove_language(species.default_language)
		for(var/datum/language/L in species.assisted_langs)
			remove_language(L)
		// Clear out their species abilities.
		species.remove_inherent_verbs(src)
		set_holder_type(null)
		set_hunger_rate(src, DEFAULT_HUNGER_FACTOR)

	// Character setup can materialize the default body's heat store before species selection.
	var/previous_normal = normal_body_temperature()
	var/datum/species/replaced = proto_replace(src, nameof(species), GLOB.all_species[new_species])
	if(!keep_organs && !isnull(heat_body) && previous_normal != normal_body_temperature() && abs(body_temperature() - previous_normal) < 0.01)
		set_bodytemperature(normal_body_temperature())
	body?.invalidate(BODY_DIRTY_METRICS)
	PUBLISH_CHANGE(src, MOB_KEY_CONDITIONS)
	old_species?.remove_components(src, species)
	if(replaced)
		replaced_by(replaced) // the private copy proto_replace() handed back, done with now
	body?.sync_species_factors()

	if(species.language)
		add_language(species.language)

	if(species.default_language)
		add_language(species.default_language)

	if(species.icon_scale_x != DEFAULT_ICON_SCALE_X || species.icon_scale_y != DEFAULT_ICON_SCALE_Y)
		update_transform()

	if(species.base_color)
		//Apply color.
		looks.set_skin_color(species.base_color)
	else
		looks.set_skin_color(rgb(0, 0, 0))

	if(species.holder_type)
		set_holder_type(species.holder_type)

	if(!(gender in species.genders))
		set_gender(species.genders[1])

	// Swap the body plan before the organs are built so they attach to the new body.
	// On the first set_species() (before /mob/living/Initialize()) the body is
	// built here: organs attach into the plan's part slots as they are made.
	if(!keep_organs)
		set_body_type(species.body_plan)
	if(!body)
		rel_set(src, nameof(body), new body_type(src))
	else if(!keep_organs && body.type != body_type)
		log_game("BODY: [key_name(src)] body plan [body.type] -> [body_type] on species change to [species.name].")
		var/kept_nutrition = body.food_energy // the metabolism carries over to the new plan
		rel_clear(src, nameof(body))
		rel_set(src, nameof(body), new body_type(src))
		body.food_energy = kept_nutrition
		// The slot set is keyed by body plan.
		rebuild_slot_ledger()
		// So is the Life plan (physiology applies by body plan).
		recompose_life()

	species.handle_post_spawn(src)

	if(!keep_organs)
		species.create_organs(src)

	species.apply_components(src)
	// The body exists now (the first species is set before the body does): its factor sources are read.
	body?.sync_species_factors()

	set_endurance(species.total_health)
	set_hunger_rate(src, species.hunger_factor)

	set_default_pixel_x(initial(pixel_x) + species.pixel_offset_x) //For giving datum/species ways to change 64x64 sprite offsets
	set_default_pixel_y(initial(pixel_y) + species.pixel_offset_y)
	set_pixel_x(default_pixel_x)
	set_pixel_y(default_pixel_y)
	set_center_offset(species.center_offset)

	if(vessel && !keep_organs)
		initialize_vessel()
	if(keep_organs)
		body?.invalidate(BODY_DIRTY_ALL) // the same organs now answer to a new species

	// Rebuild the HUD. If they aren't logged in then login() should reinstantiate it for them.
	update_hud()

	//A slew of bits that may be affected by our species change

	if(species)
		return 1
	else
		return 0

/mob/living/carbon/human/proc/initialize_vessel() as null //This needs fixing. For some reason mob species is not immediately set in set_species.
	SHOULD_NOT_OVERRIDE(TRUE)
	make_blood()
	var/capacity = blood_capacity()
	if(vessel.total_volume < capacity)
		vessel.maximum_volume = capacity
		vessel.add_reagent(REAGENT_ID_BLOOD, capacity - vessel.total_volume)
	else if(vessel.total_volume > capacity)
		vessel.remove_reagent(REAGENT_ID_BLOOD,vessel.total_volume - capacity) //This one should stay remove_reagent to work even lack of a O_heart
	vessel.maximum_volume = capacity // the vessel holds the body's capacity, also when it was already exactly full
	fixblood()
	// Traits (only ever on the mob's private copy) may change unarmed_types; a registered species
	// built its attacks in New() and is never written here.
	if(rel_is_private(src, nameof(species)))
		species.update_attack_types()
	species.update_vore_belly_def_variant()

/mob/living/carbon/human/proc/bloody_doodle() as num
	set name = "Write in blood"
	set desc = "Use blood on your hands to write a short message on the floor or a wall, murder mystery style."

	if (src.stat)
		return

	if (usr != src)
		return 0 //something is terribly wrong

	if (!STATE_GET(src, mob_misc, bloody_hands))
		revoke(src, granted_verb(/mob/living/carbon/human/proc/bloody_doodle), src)

	if (get_equipped_item(SLOT_ID_GLOVES))
		to_chat(src, span_warning("Your [get_equipped_item(SLOT_ID_GLOVES)] are getting in the way."))
		return

	var/turf/simulated/T = src.loc
	if (!istype(T)) //to prevent doodling out of mechs and lockers
		to_chat(src, span_warning("You cannot reach the floor."))
		return

	open_request(src, /datum/prompt/choice, PROC_REF(bloody_doodle_direction_chosen), answerer = src, title = "Tile selection", question = "Which way?", choices = list("Here","North","South","East","West"), ask_flags = ASK_CONSCIOUS, timeout = 0)

/// The blood writing's message; carries the direction picked.
/datum/prompt/text/bloody_doodle
	title = "Blood writing"
	timeout = 0
	ask_flags = ASK_CONSCIOUS
	var/direction //: num|null

/// The tile `direction` of us to write on, or null (with a message) if we can't.
/mob/living/carbon/human/proc/bloody_doodle_turf(direction as num) as /turf/simulated
	var/turf/simulated/T = loc
	if (!istype(T) || get_equipped_item(SLOT_ID_GLOVES) || !STATE_GET(src, mob_misc, bloody_hands))
		to_chat(src, span_warning("You cannot reach the floor."))
		return null
	if (direction != "Here")
		T = get_step(T,text2dir(direction))
	if (!istype(T))
		to_chat(src, span_warning("You cannot doodle there."))
		return null
	var/num_doodles = 0
	for (var/obj/effect/decal/cleanable/blood/writing/W in turf_contents_of_type(T, /obj/effect/decal/cleanable/blood/writing))
		num_doodles++
	if (num_doodles > 4)
		to_chat(src, span_warning("There is no space to write on!"))
		return null
	return T

/mob/living/carbon/human/proc/bloody_doodle_direction_chosen(datum/act/request/A) as null
	if(!A.answer)
		return
	var/direction = A.answer.value
	if(!bloody_doodle_turf(direction))
		return
	var/max_length = STATE_GET(src, mob_misc, bloody_hands) * 30 //tweeter style
	open_request(src, /datum/prompt/text/bloody_doodle, PROC_REF(bloody_doodle_written), answerer = src, question = "Write a message. It cannot be longer than [max_length] characters.", direction = direction)

/mob/living/carbon/human/proc/bloody_doodle_written(datum/act/request/A) as null
	if(!A.answer)
		return
	return bloody_doodle_apply(A)

/mob/living/carbon/human/proc/bloody_doodle_apply(datum/act/request/A) as null
	var/datum/prompt/text/bloody_doodle/ask = A.answer
	var/message = text_or_null(ask.value)
	var/turf/simulated/T = bloody_doodle_turf(ask.direction)
	if(!T)
		return
	var/max_length = STATE_GET(src, mob_misc, bloody_hands) * 30
	if (message)
		var/used_blood_amount = round(length(message) / 30, 1)
		STATE_SET(src, mob_misc, bloody_hands, max(0, STATE_GET(src, mob_misc, bloody_hands) - used_blood_amount)) //use up some blood

		if (length(message) > max_length)
			message += "-"
			to_chat(src, span_warning("You ran out of blood to write with!"))

		var/obj/effect/decal/cleanable/blood/writing/W = new(T)
		W.set_basecolor((hand_blood_color) ? hand_blood_color : "#A10808")
		W.message = message
		W.add_fingerprint(src)

/// A species with a thick hide turns a needle away at times (a roll, by how hurt the limb is): TRUE when it does this time.
/mob/living/carbon/human/proc/thick_skin_holds(obj/item/organ/external/affecting) as num
	return prob(thick_skin_hold_chance(affecting))

/// The chance (0-100) that a thick hide turns a needle away at `affecting`: 0 for a species without one; wounds make it weaker.
/mob/living/carbon/human/proc/thick_skin_hold_chance(obj/item/organ/external/affecting) as num
	if(!affecting || !(species.flags & THICK_SKIN))
		return 0
	return clamp(70 - round(affecting.get_trauma() + affecting.get_burn() / 2), 0, 100)

/// `roll` = FALSE leaves out the thick-hide roll of some species (the one who asks makes it later, with thick_skin_holds()).
/mob/living/carbon/human/inject_refusal(mob/user, target_zone as text, ignore_thickness = FALSE as num, method = INJECT_METHOD_NEEDLE as num, roll = TRUE as num)
	if(!target_zone)
		if(!user)
			target_zone = pick(BP_TORSO,BP_TORSO,BP_TORSO,BP_L_LEG,BP_R_LEG,BP_L_ARM,BP_R_ARM,BP_HEAD)
		else
			target_zone = hud_of(user)?.zone_sel?.selecting

	var/obj/item/organ/external/affecting = get_organ(target_zone)
	if(!affecting)
		return "They are missing that limb."
	if(affecting.robotic == ORGAN_ROBOT && method == INJECT_METHOD_NEEDLE)
		return "That limb is robotic."
	if(affecting.robotic >= ORGAN_LIFELIKE && method == INJECT_METHOD_NEEDLE)
		return "Your needle refuses to penetrate more than a short distance..."
	if(roll && thick_skin_holds(affecting))	// Allows transplanted limbs with thick skin to maintain their resistance.
		return "Your needle fails to penetrate \the [affecting]'s thick hide..."
	if(ignore_thickness)
		return null
	var/obj/item/cover = get_equipped_item(target_zone == BP_HEAD ? SLOT_ID_HEAD : SLOT_ID_SUIT)
	if(cover && (worn_of(cover).flags & THICKMATERIAL))
		return "There is no exposed flesh or thin material [target_zone == BP_HEAD ? "on their head" : "on their body"] to inject into."
	return null

/// Which flavor entries show on this body right now. General always does. Face hides while gear covers or hides it. Body describes the general
/// look and coloration, so it hides only under head-to-toe gear: everything worn together covers every part of the body.
/mob/living/carbon/human/proc/visible_flavor_zones() as /list /*returns: list(text)*/
	. = list("general")
	var/list/coverage /*: list(num) */ = examine_coverage()
	var/list/equipment /*: list(/obj/item|null) */ = list(get_equipped_item(SLOT_ID_HEAD),get_equipped_item(SLOT_ID_MASK),get_equipped_item(SLOT_ID_EYES),get_equipped_item(SLOT_ID_UNIFORM),get_equipped_item(SLOT_ID_SUIT),get_equipped_item(SLOT_ID_GLOVES),get_equipped_item(SLOT_ID_SHOES))
	var/covered = 0
	for(var/obj/item/clothing/C in equipment)
		covered |= worn_of(C).covers
	if(!(coverage[2] & EXAMINE_SKIPFACE) && !(covered & FACE))
		. += "face"
	var/whole_body = HEAD|FACE|EYES|CHEST|ARMS|HANDS|LEGS|FEET
	if((covered & whole_body) != whole_body)
		. += "body"

/mob/living/carbon/human/print_flavor_text(shrink = 1 as num)
	bio.flavor_text = ""
	for(var/T in visible_flavor_zones())
		var/text = LAZYACCESS(bio.flavor_texts, T)
		if(text)
			bio.flavor_text = bio.flavor_text + text
			bio.flavor_text = bio.flavor_text + ("\n\n")
	if(!shrink)
		return bio.flavor_text
	else
		return ..()

/mob/living/carbon/human/has_brain()
	if(organ_in(O_BRAIN))
		var/obj/item/organ/brain = organ_in(O_BRAIN)
		if(brain && istype(brain))
			return 1
	return 0

/// Brain death, decided by the brain organ (is_brain_dead()): a resleeve is
/// required. A missing brain is not brain death (the brain may be put back).
/mob/living/carbon/human/is_brain_dead()
	if(!should_have_organ(O_BRAIN))
		return FALSE
	var/obj/item/organ/internal/brain/B = organ_in(O_BRAIN)
	return istype(B) && B.is_brain_dead()

/mob/living/carbon/human/has_eyes()
	if(organ_in(O_EYES))
		var/obj/item/organ/eyes = organ_in(O_EYES)
		if(eyes && istype(eyes) && !(eyes.status & ORGAN_CUT_AWAY))
			return 1
	return 0

/mob/living/carbon/human/has_lungs()
	if(organ_in(O_LUNGS))
		var/obj/item/organ/lungs = organ_in(O_LUNGS)
		if(lungs && istype(lungs) && !(lungs.status & ORGAN_CUT_AWAY))
			return TRUE
	return FALSE

/mob/living/carbon/human/slip(slipped_on as text, stun_duration=8 as num)
	var/list/equipment /*: list(/obj/item|null) */ = list(get_equipped_item(SLOT_ID_UNIFORM),get_equipped_item(SLOT_ID_SUIT),get_equipped_item(SLOT_ID_SHOES))
	var/footcoverage_check = FALSE
	for(var/obj/item/clothing/C in equipment)
		if(worn_of(C).covers & FEET)
			footcoverage_check = TRUE
			break
	if(lying)
		play_sfx(src, SFX_MISC_SLIP)
		drop_both_hands()
		return FALSE
	if((species.flags & NO_SLIP && !footcoverage_check) || (get_equipped_item(SLOT_ID_SHOES) && (worn_of(get_equipped_item(SLOT_ID_SHOES)).flags & NOSLIP))) //Footwear negates a species' natural traction.
		return FALSE
	if(..(slipped_on,stun_duration))
		drop_both_hands()
		return TRUE

/// A yanked object tears the limb it was in: shock, a cut, maybe bleeding inside, and the puller's hands get bloody.
/mob/living/carbon/human/yank_out_tear(obj/item/selection, mob/U)
	var/obj/item/organ/external/affected

	for(var/obj/item/organ/external/organ in organs) //Grab the organ holding the implant.
		for(var/obj/item/O in organ.implants)
			if(O == selection)
				affected = organ

	rel_remove(affected, nameof(affected.implants), selection)
	adjust_shock(20, "implant extraction")
	injure(INJURY_CUT, selection.w_class * 3, affected.organ_tag, selection, 0, null, INJURE_IGNORE_RESISTANCE) // Embedded object extraction

	if(prob(selection.w_class * 5) && (!affected.is_robotic())) //I'M SO ANEMIC I COULD JUST -DIE-.
		affected.add_wound(new /datum/affliction/wound/internal_bleeding(affected, min(selection.w_class * 5, 15)))
		affected.update_damages()
		custom_pain("Something tears wetly in your [affected] as [selection] is pulled free!", 50)

	if (ishuman(U))
		var/mob/living/carbon/human/human_user = U
		human_user.bloody_hands(src)

/// The Relocate Joint menu entry shows on a human with a dislocated joint that can be relocated (its parent is not out as well).
/mob/living/carbon/human/proc/relocate_ready(datum/act/op/A) /*returns: path*/
	for(var/obj/item/organ/external/current_limb in organs)
		if(current_limb.dislocated > 0 && !current_limb.is_parent_dislocated())
			return null
	return MSG(req_silent)

/mob/living/carbon/human/proc/relocate_chosen(datum/act/op/A) as num
	relocate_joint_start(A.actor)
	return OP_OK

/// Pop a joint back into place. Extremely painful.
/mob/living/carbon/human/proc/relocate_joint_start(mob/living/user) as num
	if(body_work_refused(user))
		return

	var/list/limbs /*: list(/obj/item/organ/external) */ = list()
	for(var/limb in organs_by_name)
		var/obj/item/organ/external/current_limb = organs_by_name[limb]
		if(current_limb && current_limb.dislocated > 0 && !current_limb.is_parent_dislocated()) //if the parent is also dislocated you will have to relocate that first
			limbs |= current_limb
	if(!length(limbs))
		to_chat(user, span_filter_notice("[src == user ? "You have" : "[src] has"] no dislocated joint that can be relocated."))
		return
	open_request(src, /datum/prompt/choice/relocate_joint, PROC_REF(relocate_joint_chosen), answerer = user, choices = limbs)
	return TRUE

/// Picking a joint on the subject. Re-checked on the answer: next to them, unrestrained, awake,
/// and the limb is still theirs and still dislocated.
/datum/prompt/choice/relocate_joint
	value = null //: /obj/item/organ/external|null
	title = "Joint Choice"
	question = "Which joint do you wish to relocate?"
	timeout = 0
	ask_flags = ASK_ADJACENT | ASK_RESTRAINED | ASK_CONSCIOUS

/datum/prompt/choice/relocate_joint/recheck_extra()
	if(isnull(value))
		return
	var/obj/item/organ/external/limb = value
	if(!istype(limb) || QDELETED(limb))
		return "gone"
	if(limb.owner != owner || limb.dislocated <= 0)
		return "not dislocated"
	return null

/mob/living/carbon/human/proc/relocate_joint_chosen(datum/act/request/A) as num
	if(!A.answer)
		return
	return relocate_joint_apply(A)

/mob/living/carbon/human/proc/relocate_joint_apply(datum/act/request/A) as num
	var/datum/prompt/choice/relocate_joint/ask = A.answer
	var/mob/U = ask.answerer
	var/obj/item/organ/external/current_limb = ask.value
	var/mob/S = src
	var/self = (U == src)
	if(self)
		to_chat(src, span_warning("You brace yourself to relocate your [current_limb.joint]..."))
	else
		to_chat(U, span_warning("You begin to relocate [S]'s [current_limb.joint]..."))

	// The subject's op: the one relocating (the actor) works on them (the holder) for three seconds, next to them.
	perform_op(U, src, "relocate_joint", null, ORIGIN_AI, AUTH_AI | AUTH_PHYSICAL, with = list("limb" = current_limb))
	return TRUE

/mob/living/carbon/human/proc/relocate_human_done(datum/act/op/A) as null
	var/mob/S = src
	var/mob/U = A.actor
	var/self = (U == src)
	var/obj/item/organ/external/current_limb = A.arg("limb")
	if(QDELETED(current_limb) || QDELETED(U))
		return

	if(self)
		to_chat(src, span_danger("You pop your [current_limb.joint] back in!"), type = MESSAGE_TYPE_INFO)
	else
		to_chat(U, span_danger("You pop [S]'s [current_limb.joint] back in!"), type = MESSAGE_TYPE_INFO)
		to_chat(S, span_danger("[U] pops your [current_limb.joint] back in!"), type = MESSAGE_TYPE_INFO)
	current_limb.relocate()

/mob/living/carbon/human/drop_from_inventory(obj/item/W, atom/target = null)
	if(W in organs)
		return FALSE
	if(isnull(target) && isdisposalpacket(src.loc))
		return remove_from_mob(W, src.loc)
	return ..()

/mob/living/carbon/human/Check_Shoegrip()
	if(get_equipped_item(SLOT_ID_SHOES) && (worn_of(get_equipped_item(SLOT_ID_SHOES)).flags & NOSLIP) && istype(get_equipped_item(SLOT_ID_SHOES), /obj/item/clothing/shoes/magboots))  //magboots + dense_object = no floating
		return 1
	if(src.flying) // Checks to see if they have wings and are src.flying.
		return 1
	return 0

//Puts the item into our active hand if possible. returns 1 on success.
/mob/living/carbon/human/put_in_active_hand(obj/item/W)
	return (hand ? put_in_l_hand(W) : put_in_r_hand(W))

//Puts the item into our inactive hand if possible. returns 1 on success.
/mob/living/carbon/human/put_in_inactive_hand(obj/item/W)
	return (hand ? put_in_r_hand(W) : put_in_l_hand(W))

/mob/living/carbon/human/put_in_hands(obj/item/W)
	if(!W)
		return 0
	if(is_in_hands(W))
		return 1
	if(put_in_active_hand(W))
		return 1
	else if(put_in_inactive_hand(W))
		return 1
	else
		return ..()

/mob/living/carbon/human/can_stand_overridden()
	if(wearing_rig()?.ai_can_move_suit(check_for_ai = 1))
		// Actually missing a leg will screw you up. Everything else can be compensated for.
		for(var/limbcheck in list(BP_L_LEG,BP_R_LEG))
			var/obj/item/organ/affecting = get_organ(limbcheck)
			if(!affecting)
				return 0
		return 1
	return 0

/mob/living/carbon/human/proc/toggle_underwear_choices(datum/act/op/A) as /list /*returns: list(/datum/category_group)*/
	return GLOB.global_underwear.categories

/// Refuses the chosen underwear category when nothing of it is worn.
/mob/living/carbon/human/proc/toggle_underwear_refusal(datum/act/op/A) as text
	var/datum/category_group/underwear/UWC = A.step_value("category")
	if(!UWC)
		return null // unanswered: the asks() step holds it
	var/datum/category_item/underwear/UWI = LAZYACCESS(all_underwear, UWC.name)
	if(!UWI || UWI.name == "None")
		return span_notice("You do not have [UWC.gender==PLURAL ? "[UWC.display_name]" : "a [UWC.display_name]"].")
	return null

/mob/living/carbon/human/proc/toggle_underwear_op(datum/act/op/A) as null
	var/datum/category_group/underwear/UWC = A.step_value("category")
	if(!UWC)
		return
	set_hide_underwear_at(UWC.name, !hide_underwear[UWC.name])
	underwear_edited()
	to_chat(src, span_notice("You [hide_underwear[UWC.name] ? "take off" : "put on"] your [UWC.display_name]."))

/mob/living/carbon/human/proc/pull_punches_op(datum/act/op/A) as null
	var/pulling = FALSE
	if(has_trait_from(src, TRAIT_NONLETHAL_BLOWS, ACTION_TRAIT))
		remove_trait(src, TRAIT_NONLETHAL_BLOWS, ACTION_TRAIT)
	else
		add_trait(src, TRAIT_NONLETHAL_BLOWS, ACTION_TRAIT)
		pulling = TRUE
	to_chat(src, span_notice("You are now [pulling ? "pulling your punches" : "not pulling your punches"]."))

/mob/living/carbon/human/should_have_organ(organ_check as text)

	var/obj/item/organ/external/affecting
	if(organ_check in list(O_HEART, O_LUNGS))
		affecting = limb_tagged(BP_TORSO)
	else if(organ_check in list(O_LIVER, O_KIDNEYS))
		affecting = limb_tagged(BP_GROIN)

	if(affecting && (affecting.is_robotic()))
		return 0
	return !!(species && species.has_organ[organ_check])

/// Checks our organs and sees if we are missing anything vital, or if it is too heavily damaged
/// Returns two values:
/// FALSE if all our vital organs are intact
/// Or the name of the organ if we are missing a vital organ / it is damaged beyond repair.
/mob/living/carbon/human/proc/check_vital_organs() as num|text
	for(var/organ_tag in species.has_organ)
		var/obj/item/organ/O /*: path /obj/item/organ */ = species.has_organ[organ_tag]
		var/name = initial(O.name)
		var/vital = initial(O.vital) //check for vital organs
		if(vital)
			O = organ_in(organ_tag)
			if(!O)
				return name
			if(istype(O, /obj/item/organ/internal/brain))
				var/obj/item/organ/internal/brain/B = O
				if(B.is_brain_dead())
					return name
			else if(O.damage >= O.max_damage)
				return name
	return FALSE

/mob/living/carbon/human/can_feel_pain(obj/item/organ/check_organ)
	if(HAS_SYNTHETIC_BIOLOGY(src))
		return 0
	if(loc?.numbs_pain_of(src))
		return FALSE
	if(src.pain_immunity)
		return 0
	if(check_organ)
		if(!istype(check_organ))
			return 0
		return check_organ.organ_can_feel_pain()
	// NO_PAIN reaches here as STAT_PAIN_IMMUNITY (species grant, humanoid factors).
	return !(species?.flags & NO_PAIN)

/mob/living/carbon/human/is_sentient()
	if(get_FBP_type() == FBP_DRONE)
		return FALSE
	return ..()

/mob/living/carbon/human/is_muzzled()
	return (get_equipped_item(SLOT_ID_MASK) && (istype(get_equipped_item(SLOT_ID_MASK), /obj/item/clothing/mask/muzzle) || istype(get_equipped_item(SLOT_ID_MASK), /obj/item/grenade)))

/mob/living/carbon/human/get_fire_icon_state()
	return species.fire_icon_state

// Called by job_controller.  Makes drones start with a permit, might be useful for other people later too.
/mob/living/carbon/human/equip_post_job()
	var/braintype = get_FBP_type()
	if(braintype == FBP_DRONE)
		var/turf/T = get_turf(src)
		var/obj/item/clothing/accessory/permit/drone/permit = new(T)
		permit.set_name(real_name)
		equip_to_appropriate_slot(permit) // If for some reason it can't find room, it'll still be on the floor.

/mob/living/carbon/human/proc/update_icon_special() as null //For things such as teshari hiding and whatnot.
	if(status_flags & HIDING) // Hiding? Carry on.
		if(stat == DEAD || has_status(STAT_PARALYZED) || has_status(STAT_WEAKENED) || has_status(STAT_STUNNED) || restrained() || src?.buckled_to() || LAZYLEN(src?.grabbed_by_list()) || has_buckled_mobs()) //stunned/knocked down by something that isn't the rest verb? Note: This was tried with INCAPACITATION_STUNNED, but that refused to work.
			reveal(null)
		else
			set_layer(HIDING_LAYER)

/// The examine portrait: the shared portrait cache's picture (rendered off the tick; until it lands the examine shows the plain icon).
/mob/living/carbon/human/examine_icon()
	var/datum/portrait/P = portrait_request(src, SOUTH)
	if(P?.picture)
		set_cached_examine_icon(src, P.picture, 50 SECONDS) // the stat panel's Examine tab reads it
	return P?.picture

/mob/living/carbon/human/proc/get_display_species() as text
	//Shows species in tooltip
	if(bio.custom_species)
		return bio.custom_species
	//Beepboops get special text if obviously beepboop
	if(looksSynthetic())
		if(gender == MALE)
			return "Android"
		else if(gender == FEMALE)
			return "Gynoid"
		else
			return "Synthetic"
	//Else species name
	if(species)
		return species.get_examine_name()
	//Else CRITICAL FAILURE!
	return ""

/mob/living/carbon/human/get_nametag_name(mob/user)
	return name //Could do fancy stuff here?

/mob/living/carbon/human/get_nametag_desc(mob/user)
	var/msg = ""
	if(hasHUD(user,"security"))
		//Try to find their name
		var/perpname
		var/obj/item/card/id/I = GetIdCard()
		if(I)
			perpname = I.registered_name
		else
			perpname = name
		//Try to find their record
		var/criminal = "None"
		if(perpname)
			var/datum/data/record/G = find_general_record("name", perpname)
			if(G)
				var/datum/data/record/S = find_security_record("id", G.fields["id"])
				if(S)
					criminal = S.fields["criminal"]
		//If it's interesting, append
		if(criminal != "None")
			msg += "([criminal]) "

	if(hasHUD(user,"medical"))
		msg += "(Health: [round(vitality() * 100)]%) "

	msg += get_display_species()
	return msg

/mob/living/carbon/human/reduce_cuff_time()
	if(istype(get_equipped_item(SLOT_ID_GLOVES), /obj/item/clothing/gloves/gauntlets/rig))
		return 2
	return ..()

/// Badly hurt: past the old soft-crit line (health <= 0), which is half
/// the body's vitality scale.
/mob/living/carbon/human/proc/is_badly_hurt() as num
	return vitality() <= 0.5

/mob/living/carbon/human/pull_damage()
	if(is_badly_hurt())
		for(var/name in organs_by_name)
			var/obj/item/organ/external/limb = organs_by_name[name]
			if(!limb)
				continue
			if((limb.is_fractured() && (!limb.splinted || ((is_in_holder(limb.splinted, limb)) && prob(30))) || limb.status & ORGAN_BLEEDING) && (injury_load(INJURY_CATEGORY_PHYSICAL) + injury_load(INJURY_CATEGORY_THERMAL) >= 100))
				return TRUE
	else
		return ..()

/mob/living/carbon/human/pull_can_damage()
	if(is_badly_hurt())
		for(var/name in organs_by_name)
			var/obj/item/organ/external/limb = organs_by_name[name]
			if(!limb)
				continue
			if((limb.is_fractured() || (limb.status & ORGAN_BLEEDING)) && (injury_load(INJURY_CATEGORY_PHYSICAL) + injury_load(INJURY_CATEGORY_THERMAL) >= 100))
				return TRUE
	else
		return ..()

// Drag damage is handled in a parent
/mob/living/carbon/human/dragged(mob/living/dragger, oldloc /*: /atom */, trigged_bleeding)
	if(..())
		if(species?.flags & NO_BLOOD)
			return
		var/blood_volume = vessel.get_reagent_amount(REAGENT_ID_BLOOD)
		if(blood_volume < blood_capacity()*species?.blood_level_fatal)
			return

		remove_blood(blood_share(1))
		if(istype(loc, /turf/simulated))
			var/turf/simulated/T = loc
			T.add_blood(src)

// Tries to turn off item-based things that let you see through walls, like mesons.
// Certain stuff like genetic xray vision is allowed to be kept on.
/mob/living/carbon/human/disable_spoiler_vision()
	// Glasses.
	if(istype(get_equipped_item(SLOT_ID_EYES), /obj/item/clothing/glasses))
		var/obj/item/clothing/glasses/goggles = get_equipped_item(SLOT_ID_EYES)
		if(goggles.active && (goggles.vision_flags & (SEE_TURFS|SEE_OBJS)))
			goggles.toggle_active(src)
			to_chat(src, span_warning("Your [goggles.name] have suddenly turned off!"))

	// RIGs.
	var/obj/item/rig/rig = get_rig()
	if(istype(rig) && rig.visor?.active && rig.visor.vision?.glasses)
		var/obj/item/clothing/glasses/rig_goggles = rig.visor.vision.glasses
		if(rig_goggles.vision_flags & (SEE_TURFS|SEE_OBJS))
			rig.visor.deactivate()
			to_chat(src, span_warning("\The [rig]'s visor has shuddenly deactivated!"))

/mob/living/carbon/human/get_mob_riding_slots()
	return list(get_equipped_item(SLOT_ID_BACK), get_equipped_item(SLOT_ID_HEAD), get_equipped_item(SLOT_ID_SUIT))

/// Flipping the resting direction needs a body that is conscious and not stunned, paralysed or weakened.
/mob/living/carbon/human/proc/flip_lying_ready(datum/act/op/A) as text
	if(stat || has_status(STAT_PARALYZED) || has_status(STAT_WEAKENED) || has_status(STAT_STUNNED))
		return span_warning("You can't do that in your current state.")
	return null

/mob/living/carbon/human/proc/flip_lying_op(datum/act/op/A) as null
	// The special-ability cooldown is a clock read no requirement may track, so it stays the effect's own check.
	if(!COOLDOWN_FINISHED(cooldowns_view(src), last_special))
		to_chat(src, span_warning("You can't do that in your current state."))
		return
	if(isnull(rest_dir))
		set_rest_dir(FALSE)
	set_rest_dir(!rest_dir)
	update_transform(TRUE)

/mob/living/carbon/human/get_digestion_nutrition_modifier()
	return species.digestion_nutrition_modifier

/mob/living/carbon/human/get_digestion_efficiency_modifier()
	return species.digestion_efficiency

/mob/living/carbon/human/proc/hide_headset_op(datum/act/op/A) as null
	set_hide_headset(!hide_headset)

/mob/living/carbon/human/proc/hide_glasses_op(datum/act/op/A) as null
	set_hide_glasses(!hide_glasses)

/mob/living/carbon/human/vv_get_dropdown()
	. = ..()
	VV_DROPDOWN_OPTION("", "---------")
	VV_DROPDOWN_OPTION(VV_HK_SET_SPECIES, "Set Species")
	VV_DROPDOWN_OPTION(VV_HK_TURN_MONKEY, "Make Monkey")
	VV_DROPDOWN_OPTION(VV_HK_TURN_ALIEN, "Make Alien")
	VV_DROPDOWN_OPTION(VK_HK_TURN_SKELETON, "Make Skeleton")
	VV_DROPDOWN_OPTION(VK_HK_TURN_AI, "Make AI")
	VV_DROPDOWN_OPTION(VK_HK_TURN_ROBOT, "Make Robot")


/mob/living/carbon/human/proc/vv_species_choices(datum/act/op/A) as /list /*returns: list(text = /datum/species)*/
	return sortTim(GLOB.all_species.Copy(), GLOBAL_PROC_REF(cmp_text_asc))

/mob/living/carbon/human/proc/vv_topic_set_species(datum/act/op/A) as null
	var/mob/user = A.actor
	var/result = A.step_value("species")
	var/newtype = GLOB.all_species[result]
	admin_ticket_log("[key_name_admin(user)] has modified the bodyparts of [src] to [result]")
	set_species(newtype)

/mob/living/carbon/human/proc/vv_topic_turn_skeleton(datum/act/op/A) as num
	var/mob/user = A.actor
	ChangeToSkeleton()
	user.client?.debug_variables(src)
	return TRUE

/mob/living/carbon/human/proc/vv_topic_turn_monkey(datum/act/op/A) as num
	var/mob/user = A.actor
	vv_confirm_transform(user, "monkey")
	return TRUE

/mob/living/carbon/human/proc/vv_topic_turn_alien(datum/act/op/A) as num
	var/mob/user = A.actor
	vv_confirm_transform(user, "alien")
	return TRUE

/mob/living/carbon/human/proc/vv_topic_turn_ai(datum/act/op/A) as num
	var/mob/user = A.actor
	vv_confirm_transform(user, "ai")
	return TRUE

/mob/living/carbon/human/proc/vv_topic_turn_robot(datum/act/op/A) as num
	var/mob/user = A.actor
	vv_confirm_transform(user, "robot")
	return TRUE

/// Asks the admin to confirm turning us into `into` ("monkey", "alien", "ai" or "robot").
/mob/living/carbon/human/proc/vv_confirm_transform(mob/user, into as text) as null
	open_request(src, /datum/prompt/choice/vv_transform, PROC_REF(vv_transform_confirmed), answerer = user, into = into)

/// An admin confirming a mob type change into `into`. Re-checked on the answer: still has R_SPAWN.
/datum/prompt/choice/vv_transform
	title = "Confirm"
	question = "Confirm mob type change?"
	choices = list("Transform", "Cancel")
	buttons = TRUE
	timeout = 0
	rights = R_SPAWN
	var/into //: path|text|null

/mob/living/carbon/human/proc/vv_transform_confirmed(datum/act/request/A) as null
	if(!A.answer || A.answer.value != "Transform")
		return
	return vv_transform_mob_apply(A)

/mob/living/carbon/human/proc/vv_transform_mob_apply(datum/act/request/A) as null
	var/datum/prompt/choice/vv_transform/ask = A.answer
	var/mob/user = ask.answerer
	switch(ask.into)
		if("monkey")
			log_admin("[key_name(user)] attempting to monkeyize [key_name(src)]")
			message_admins(span_blue("[key_name_admin(user)] attempting to monkeyize [key_name_admin(src)]"), 1)
			monkeyize()
		if("alien")
			SSadmin_verbs.dynamic_invoke_verb(user.client, /datum/admin_verb/cmd_admin_alienize, src)
		if("ai")
			message_admins(span_red("Admin [key_name_admin(user)] AIized [key_name_admin(src)]!"), 1)
			log_admin("[key_name(user)] AIized [key_name(src)]")
			AIize()
		if("robot")
			SSadmin_verbs.dynamic_invoke_verb(user.client, /datum/admin_verb/cmd_admin_robotize, src)

/mob/living/carbon/human/proc/synth_reag_toggle() as null
	set name = "Toggle Reagent Processing"
	set desc = "Toggle reagent processing as synth."
	STATE_SET(src, carbon_misc, synth_reag_processing, !STATE_GET(src, carbon_misc, synth_reag_processing))

//Formally used from a paper, gave this to everyone.
/mob/living/carbon/human/proc/create_area_ready(datum/act/op/A) as text
	return stat ? span_warning("You can't do that in your current state.") : null

/mob/living/carbon/human/proc/create_area_op(datum/act/op/A) as null
	// The special-ability cooldown is a clock read no requirement may track, so it stays the effect's own check.
	if(!COOLDOWN_FINISHED(cooldowns_view(src), last_special))
		to_chat(src, span_warning("You recently tried to create an area. Wait a while before using it again."))
		return
	STATE_SET(src, cooldowns, last_special, world.time + (2 SECONDS)) // Antispam.
	create_new_area(src)

// Each side effect is created for this human and kept only here and by its finish() timer.

/// The status step reads it (embedded objects roll damage on movement).

