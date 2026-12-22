// Organ operations: remove, insert (replace = remove then insert), reconnect.
//
// These go through the organ lifecycle (removed() / replaced()), which moves
// the organ's afflictions with it: lesions leave the body in the organ and
// come back when it's implanted again, in this body or another.

/datum/surgical_step/organ
	abstract_type = /datum/surgical_step/organ
	phase = SURGERY_PHASE_OPERATE
	priority = 3
	part_biology = BIOLOGY_ALL
	needs_full_access = TRUE
	duration = 6 SECONDS
	pain = 80
	blood_level = 2

/datum/surgical_step/organ/extract
	name = "Remove Organ"
	finds = TRUE
	book_category = "Organs"
	about = "Taking an organ out: a malignant growth, an inflamed appendix, or any organ that has to be replaced."
	allowed_tools = list(
		/obj/item/surgical/hemostat = 100,
		/obj/item/surgical/scalpel/ripper = 100,
		/obj/item/material/kitchen/utensil/fork = 50,
	)
	allowed_tool_qualities = list(TOOL_WIRECUTTER = 100)
	begin_text = "removing"
	end_text = "removes"
	fail_text = "slips, tearing"
	pain_text = "Someone's ripping out something in your %PART%!"
	// A torn organ: a laceration on the organ that was being lifted out.
	complication_kind = INJURY_CUT
	complication_amount = 15
	complication_affliction = /datum/affliction/lesion/laceration

/datum/surgical_step/organ/extract/is_needed(mob/living/user, mob/living/carbon/human/target, obj/item/organ/external/part, obj/item/tool)
	return length(removable_organs(target, part)) > 0

/datum/surgical_step/organ/extract/proc/removable_organs(mob/living/carbon/human/target, obj/item/organ/external/part) as /list /*returns: list(text = /obj/item/organ/internal)*/
	. = list()
	for(var/obj/item/organ/internal/I as anything in part.held_organs())
		if(I.owner == target)
			.[I.name] = I

/// Growths and an inflamed appendix are findings: the organs that are the problem and have to come out.
/datum/surgical_step/organ/extract/findings(mob/living/carbon/human/target, obj/item/organ/external/part, full)
	. = list()
	if(!full)
		return
	for(var/obj/item/organ/internal/I as anything in part.held_organs())
		if(I.owner != target)
			continue
		if(istype(I, /obj/item/organ/internal/malignant))
			. += list(surgical_finding_row("malignant growth", I, I, src))
		else if(istype(I, /obj/item/organ/internal/appendix))
			var/obj/item/organ/internal/appendix/A = I
			if(A.inflamed)
				. += list(surgical_finding_row("inflamed appendix", I, I, src))

/datum/surgical_step/organ/extract/target_choices(mob/living/user, mob/living/carbon/human/target, obj/item/organ/external/part, obj/item/tool)
	return removable_organs(target, part)

/datum/surgical_step/organ/extract/perform(mob/living/user, mob/living/carbon/human/target, obj/item/organ/external/part, obj/item/tool, atom/work_target)
	if(!istype(work_target, /obj/item/organ/internal))
		return
	var/obj/item/organ/internal/I = work_target
	if(I.owner != target)
		return
	log_game("SURGERY: [key_name(user)] removed [I] ([I.type]) from [key_name(target)], carrying [length(I.afflictions_here())] afflictions")
	add_attack_logs(user, target, "Surgically removed [I.name]")
	I.removed(user)
	if(ishuman(user))
		user.put_in_hands(I)

/datum/surgical_step/organ/insert
	name = "Insert Organ"
	allowed_tools = list(/obj/item/organ/internal = 100)
	duration = 4 SECONDS
	begin_text = "transplanting an organ into"
	end_text = "transplants an organ into"
	fail_text = "slips, bruising the organ against"
	pain_text = "Someone's rooting around in your %PART%!"
	complication_amount = 0

/datum/surgical_step/organ/insert/is_needed(mob/living/user, mob/living/carbon/human/target, obj/item/organ/external/part, obj/item/tool)
	if(!istype(tool, /obj/item/organ/internal))
		return FALSE
	var/obj/item/organ/internal/O = tool
	if((part.is_robotic()) && !(O.is_robotic()))
		to_chat(user, span_warning("There are only sockets and mounts inside \the [part.name]; nothing \the [O] could be seated on."))
		return SURGERY_REFUSED
	if(target.organ_in(O.organ_tag))
		to_chat(user, span_warning("There's already something sitting where \the [O] would go."))
		return SURGERY_REFUSED
	if(istype(O, /obj/item/organ/internal/malignant))
		var/obj/item/organ/internal/malignant/ML = O
		if(!(part.organ_tag in ML.surgeryAllowedSites))
			to_chat(user, span_warning("You can't find anywhere in \the [part.name] that \the [O] would fit."))
			return SURGERY_REFUSED
		return TRUE
	if(part.organ_tag != O.parent_organ)
		to_chat(user, span_warning("You can't find anywhere in \the [part.name] that \the [O] would fit."))
		return SURGERY_REFUSED
	return TRUE

/datum/surgical_step/organ/insert/perform(mob/living/user, mob/living/carbon/human/target, obj/item/organ/external/part, obj/item/tool, atom/work_target)
	if(!istype(tool, /obj/item/organ/internal))
		return
	var/obj/item/organ/internal/O = tool
	if(target.organ_in(O.organ_tag))
		return
	if(istype(O, /obj/item/organ/internal/malignant))
		O.set_parent_organ(part.organ_tag)
	user.remove_from_mob(O)
	O.replaced(target, part)
	log_game("SURGERY: [key_name(user)] implanted [O] ([O.type]) into [key_name(target)] [part], carrying [length(O.afflictions_here())] afflictions")

/// A fumbled transplant bruises the organ being inserted.
/datum/surgical_step/organ/insert/complicate(mob/living/user, mob/living/carbon/human/target, obj/item/organ/external/part, obj/item/tool, atom/work_target)
	..()
	if(istype(tool, /obj/item/organ/internal))
		var/obj/item/organ/internal/O = tool
		O.bench_damage(rand(3, 5), /datum/affliction/lesion/contusion)

/// Rejoin an organ's vessels (a printed or loosened organ is cut away).
/datum/surgical_step/organ/reconnect
	name = "Attach Organ"
	allowed_tools = list(
		/obj/item/surgical/FixOVein = 100,
		/obj/item/stack/cable_coil = 75,
	)
	begin_text = "reconnecting"
	end_text = "reconnects"
	fail_text = "slips, tearing the vessels of"
	complication_kind = INJURY_CUT
	complication_amount = 10
	complication_affliction = /datum/affliction/lesion/laceration

/datum/surgical_step/organ/reconnect/is_needed(mob/living/user, mob/living/carbon/human/target, obj/item/organ/external/part, obj/item/tool)
	for(var/obj/item/organ/internal/I as anything in part.held_organs())
		if(I.status & ORGAN_CUT_AWAY)
			return TRUE
	return FALSE

/datum/surgical_step/organ/reconnect/target_choices(mob/living/user, mob/living/carbon/human/target, obj/item/organ/external/part, obj/item/tool)
	. = list()
	for(var/obj/item/organ/internal/I as anything in part.held_organs())
		if(I.status & ORGAN_CUT_AWAY)
			.[I.name] = I

/datum/surgical_step/organ/reconnect/perform(mob/living/user, mob/living/carbon/human/target, obj/item/organ/external/part, obj/item/tool, atom/work_target)
	if(istype(work_target, /obj/item/organ/internal))
		var/obj/item/organ/internal/I = work_target
		I.set_status(I.status & ~ORGAN_CUT_AWAY)
		log_game("SURGERY: [key_name(user)] reconnected [I] in [key_name(target)]")


// --- Synthetic minds and cephalons ----------------------------------------------------------

/datum/surgical_step/organ/install_mmi
	name = "Install MMI"
	allowed_tools = list(/obj/item/mmi = 100)
	zones = list(BP_HEAD)
	pain = 0
	infection_risk = FALSE
	blood_level = 0
	begin_text = "installing a brain interface into"
	end_text = "installs a brain interface into"
	fail_text = "slips, knocking the interface against"
	complication_kind = INJURY_BLUNT
	complication_amount = 3

/datum/surgical_step/organ/install_mmi/is_needed(mob/living/user, mob/living/carbon/human/target, obj/item/organ/external/part, obj/item/tool)
	if(!istype(tool, /obj/item/mmi))
		return FALSE
	if(!(part.is_robotic()))
		to_chat(user, span_warning("Inside \the [part.name] is bone and soft tissue; there's no socket for \the [tool]."))
		return SURGERY_REFUSED
	if(!target.should_have_organ(O_BRAIN))
		to_chat(user, span_warning("You search \the [part.name], but there's no cradle for a brain anywhere in it."))
		return SURGERY_REFUSED
	if(target.organ_in(O_BRAIN))
		to_chat(user, span_warning("The brain cradle in \the [part.name] is already occupied."))
		return SURGERY_REFUSED
	return TRUE

/datum/surgical_step/organ/install_mmi/perform(mob/living/user, mob/living/carbon/human/target, obj/item/organ/external/part, obj/item/tool, atom/work_target)
	var/obj/item/mmi/M = tool
	user.drop_from_inventory(M)
	install_mmi_holder(target, M)
	var/datum/mind_host/host = get_mind_host(M)
	host?.release_mind(target, "MMI installed into [target] by [key_name(user)]")
	log_game("SURGERY: [key_name(user)] installed [M] into [key_name(target)]")
	target.pick_new_form_name(FALSE)

/datum/surgical_step/organ/install_nymph
	name = "Install Nymph"
	allowed_tools = list(/obj/item/holder/diona = 100)
	zones = list(BP_TORSO)
	pain = 0
	infection_risk = FALSE
	blood_level = 0
	begin_text = "setting a nymph into"
	end_text = "sets a nymph into"
	fail_text = "slips, knocking the nymph against"
	complication_kind = INJURY_BLUNT
	complication_amount = 3

/datum/surgical_step/organ/install_nymph/is_needed(mob/living/user, mob/living/carbon/human/target, obj/item/organ/external/part, obj/item/tool)
	if(!istype(tool, /obj/item/holder/diona))
		return FALSE
	var/obj/item/holder/diona/N = tool
	if(!N.held_mob?.client || N.held_mob.stat >= DEAD)
		to_chat(user, span_warning("\The [N] hangs limp and unresponsive in your hands."))
		return SURGERY_REFUSED
	if(!(part.is_robotic()))
		to_chat(user, span_warning("\The [part.name] is flesh and bone; there's no frame for \the [N] to take root in."))
		return SURGERY_REFUSED
	if(part.model != "Skrellian Exoskeleton")
		to_chat(user, span_warning("\The [N] shies away from the frame; it isn't built for a nymph to take root in."))
		return SURGERY_REFUSED
	if(!target.should_have_organ(O_BRAIN))
		to_chat(user, span_warning("You search \the [part.name], but there's no cradle for a cephalon anywhere in it."))
		return SURGERY_REFUSED
	if(target.organ_in(O_BRAIN))
		to_chat(user, span_warning("There's already something rooted in the frame."))
		return SURGERY_REFUSED
	return TRUE

/datum/surgical_step/organ/install_nymph/perform(mob/living/user, mob/living/carbon/human/target, obj/item/organ/external/part, obj/item/tool, atom/work_target)
	var/obj/item/holder/diona/N = tool
	new /obj/item/organ/internal/brain/cephalon(target) // takes the brain slot in its limb
	var/mob/living/carbon/alien/diona/D = N.held_mob
	user.drop_from_inventory(tool)
	if(D?.mind)
		D.mind.transfer_to(target)
		target.include_languages(D.languages)
	spent(D, user)
	// D21: through set_species() (languages, verbs, components, factors, body invalidation),
	// keeping the host body's organs.
	target.set_species(SPECIES_DIONA, keep_organs = TRUE)
	// The diona species is the one source of split and regenerate: set_species() granted them.
	log_game("SURGERY: [key_name(user)] installed a nymph into [key_name(target)]")
	target.pick_new_form_name(TRUE)

/// Let the new occupant of a synthetic body pick a name. `required`: keep
/// asking (a bounded number of times) until they do.
/mob/living/carbon/human/proc/pick_new_form_name(required = FALSE as num, attempt = 1 as num) as null
	if(QDELETED(src) || !client)
		if(required && !QDELETED(src))
			new_form_name_chosen(real_name)
		return
	open_request(src, /datum/prompt/text/new_form_name, PROC_REF(new_form_name_entered), answerer = src, default = name, required = required, attempt = attempt)

/// The name a synthetic body's new occupant picks. A cancel is another go (see new_form_name_declined()).
/datum/prompt/text/new_form_name
	name_text = TRUE
	timeout = 0
	title = "New Name"
	question = "Pick a name for your new form!"
	var/required = FALSE as num
	var/attempt = 1 as num

/// Confirms the sanitised name. No or a cancel is another go.
/datum/prompt/choice/new_form_name
	title = "Confirmation"
	buttons = TRUE
	timeout = 0
	var/clean_name //: text|null
	var/required = FALSE as num
	var/attempt = 1 as num

/datum/prompt/choice/new_form_name/prepare(datum/act/A)
	..()
	var/static/list/confirmation /*: list(text) */ = list("Cancel", "Ok")
	choices = confirmation
	question = "New name will be '[clean_name]', ok?"

/mob/living/carbon/human/proc/new_form_name_entered(datum/act/request/A) as null
	var/datum/prompt/text/new_form_name/ask = A.request
	if(!A.answer)
		if(ask.outcome == REQ_CANCELLED && isnull(ask.value))
			new_form_name_declined(ask.required, ask.attempt)
		return
	var/clean_name = sanitizeName(ask.value, allow_numbers = TRUE)
	if(!clean_name)
		return
	open_request(src, /datum/prompt/choice/new_form_name, PROC_REF(new_form_name_answered), answerer = src, clean_name = clean_name, required = ask.required, attempt = ask.attempt)

/mob/living/carbon/human/proc/new_form_name_answered(datum/act/request/A) as null
	var/datum/prompt/choice/new_form_name/ask = A.request
	if(!A.answer && !(ask.outcome == REQ_CANCELLED && isnull(ask.value)))
		return
	if(A.answer && ask.value == "Ok")
		new_form_name_chosen(ask.clean_name)
		return
	new_form_name_declined(ask.required, ask.attempt)

/// Another go, up to the limit; a required name then falls back to the current one.
/mob/living/carbon/human/proc/new_form_name_declined(required as num, attempt as num) as null
	attempt++
	if(attempt <= (required ? 10 : 3))
		pick_new_form_name(required, attempt)
	else if(required)
		new_form_name_chosen(real_name)

/mob/living/carbon/human/proc/new_form_name_chosen(new_name as text) as null
	if(!new_name)
		return
	name = sanitizeName(new_name, allow_numbers = TRUE)
	set_real_name(name)
