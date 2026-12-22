// Protean powers: one registry, one place that decides whether the swarm can
// act. Each power declares its cost, the forms it can be used from and whether
// it works while folded into the control cluster. The acting form is resolved
// once, in try_activate(). Hotkey verbs and the stat panel come from the registry.

#define PER_LIMB_STEEL_COST SHEET_MATERIAL_AMOUNT
#define TOTAL_REBUILD_STEEL_COST 10000

/// Builds power type -> instance. Read via GLOBAL_TABLE_GET(protean_powers).
/proc/build_protean_powers() as /list /*returns: list(path = /datum/protean_power)*/
	var/list/powers /*: list(path = /datum/protean_power) */ = list()
	for(var/power_type /*: path /datum/protean_power */ in subtypesof(/datum/protean_power))
		powers[power_type] = new power_type()
	return powers
GLOBAL_TABLE(protean_powers, GLOBAL_PROC_REF(build_protean_powers))

/// Builds every hotkey verb the registry provides; the forms component grants them.
/proc/build_protean_power_verbs() as /list /*returns: list(path)*/
	var/list/power_verbs = list()
	var/list/powers /*: list(path = /datum/protean_power) */ = GLOBAL_TABLE_GET(protean_powers)
	for(var/power_type in powers)
		var/datum/protean_power/P = powers[power_type]
		if(P.verb_path)
			power_verbs += P.verb_path
	return power_verbs
GLOBAL_TABLE(protean_power_verbs, GLOBAL_PROC_REF(build_protean_power_verbs)) //: list(text = list(/proc))

/mob/living/carbon/human/proc/activate_protean_power(power_type /*: path */) as num
	var/datum/protean_power/P = GLOBAL_TABLE_GET(protean_powers)[power_type]
	return P?.try_activate(src)

/datum/protean_power
	var/name = "power" as text
	var/desc = "" as text
	var/icon = 'icons/mob/species/protean/protean_powers.dmi'
	var/icon_state as text|null
	/// FORM_FLAG_* this power can be used from.
	var/allowed_forms = FORM_FLAG_HUMAN | FORM_FLAG_PROTEAN_BLOB as num
	/// Usable while folded into the control cluster.
	var/usable_in_rig = FALSE as num
	/// ONLY usable while folded into the control cluster.
	var/rig_only = FALSE as num
	/// Needs open space (a turf) around the character.
	var/needs_turf = FALSE as num
	/// Needs the character awake.
	var/needs_conscious = TRUE as num
	/// The hotkey verb that triggers this power.
	var/verb_path //: /proc|null
	/// Listed in the Protean stat panel.
	var/in_stat_panel = TRUE as num
	/// Stat panel button (an atom, so the panel can click it).
	var/obj/effect/protean_power_button/button

CAPABILITIES(/datum/protean_power)
	owns_one(nameof(button), /obj/effect/protean_power_button)

/datum/protean_power/New()
	..()
	if(in_stat_panel)
		rel_set(src, nameof(button), new /obj/effect/protean_power_button(null, src))


/datum/protean_power/proc/try_activate(mob/living/carbon/human/H) as num
	if(!istype(H))
		return FALSE
	var/datum/forms/protean/F = H.get_protean_forms()
	if(!F)
		to_chat(H, span_warning("You don't have a nanite swarm to do that with."))
		return FALSE
	var/refusal = use_refusal(H, F)
	if(refusal)
		to_chat(H, span_warning(refusal))
		return FALSE
	activate(H, F)
	return TRUE

/// Why `H` cannot use this power in form `F` now, or null when they can. It never prints: the player action that asked shows the reason.
/datum/protean_power/proc/use_refusal(mob/living/carbon/human/H, datum/forms/protean/F) as text
	if(F.is_dormant())
		return "You need to be repaired first before you can act!"
	if(needs_conscious && H.stat)
		return "You must be awake to do that!"
	var/folded = F.in_rig()
	if(rig_only && !folded)
		return "You need to be folded into your control cluster to do that."
	if(folded && !usable_in_rig)
		return "You can't do that while folded into your control cluster."
	if(!(F.current.form_flag & allowed_forms))
		return "You can't do that in your current form."
	if(needs_turf && !isturf(H.loc))
		return "You need more space to perform this action!"
	return null

/datum/protean_power/proc/activate(mob/living/carbon/human/H, datum/forms/protean/F) as num
	return

/obj/effect/protean_power_button
	name = "Activate"
	icon = 'icons/mob/species/protean/protean_powers.dmi'
	var/datum/protean_power/power

CAPABILITIES(/obj/effect/protean_power_button)
	click_on(PROC_REF(power_clicked))
	ref_one(nameof(power), /datum/protean_power)
	param(nameof(power), pos = 1, apply = PROC_REF(show_power))

/// Applied at init from its constructor param (param(apply =), code/engine/lifeforms/params.dm).
/obj/effect/protean_power_button/proc/show_power(datum/protean_power/new_power) as null
	if(!power)
		return
	name = power.name
	desc = power.desc
	set_icon(power.icon)
	set_icon_state(power.icon_state)

/obj/effect/protean_power_button/proc/power_clicked(datum/act/input/A) as null
	var/mob/acting_mob = A.actor
	if(!istype(acting_mob, /mob/living/carbon/human))
		return
	var/mob/living/carbon/human/H = acting_mob
	if(!power)
		return
	if(GLOB.input_router.click_is(A.params, TYPE_TABLE_GET(GLOB.input_router, shift_table), INPUT_ACTION_INSPECT))
		to_chat(H, span_notice(span_bold("[power.name]") + " - [power.desc]"))
		return
	power.try_activate(H)

// --- Form ------------------------------------------------------------------------------

/datum/protean_power/blobform
	name = "Toggle Blobform"
	desc = "Discard your shape entirely, changing to a low-energy blob. You'll consume steel to repair yourself in this form."
	icon_state = "blob"
	needs_turf = TRUE
	verb_path = /mob/living/carbon/human/proc/nano_blobform

/datum/protean_power/blobform/activate(mob/living/carbon/human/H, datum/forms/protean/F)
	if(F.is_form(/datum/form/protean_blob))
		perform_op(H, src, "blobform_to_human", null, ORIGIN_AI, AUTH_AI | AUTH_PHYSICAL, with = list("forms" = F))
		return
	if(H.get_equipped_item(SLOT_ID_HANDCUFFED))
		to_chat(H, span_warning("You can't do this while handcuffed!"))
		return
	to_chat(H, span_notice("You begin to disassociate your form."))
	perform_op(H, src, "blobform_to_blob", null, ORIGIN_AI, AUTH_AI | AUTH_PHYSICAL, with = list("forms" = F))
	return TRUE

CAPABILITIES(/datum/protean_power/blobform)
	op("blobform_to_human", ai(), needs(req_capable()), takes("forms"), wait(2 SECONDS), on_interrupt(PROC_REF(activate_blobform_failed)), then(PROC_REF(activate_blobform_done)))
	op("blobform_to_blob", ai(), needs(req_capable()), takes("forms"), wait(2 SECONDS), on_interrupt(PROC_REF(activate_blobform_failed2)), then(PROC_REF(activate_blobform_done2)))

/datum/protean_power/blobform/proc/activate_blobform_done(datum/act/op/A) as null
	var/datum/forms/protean/F = A.arg("forms")
	if(!QDELETED(F) && F.form_control_check())
		F.set_form(/datum/form/human)

/datum/protean_power/blobform/proc/activate_blobform_failed(datum/act/op/A) as null
	to_chat(A.actor, span_warning("You must remain still to reshape yourself!"))

/datum/protean_power/blobform/proc/activate_blobform_done2(datum/act/op/A) as null
	var/datum/forms/protean/F = A.arg("forms")
	if(!QDELETED(F) && F.form_control_check())
		F.set_form(/datum/form/protean_blob)

/datum/protean_power/blobform/proc/activate_blobform_failed2(datum/act/op/A) as null
	to_chat(A.actor, span_warning("You must remain still to blobform!"))

/mob/living/carbon/human/proc/nano_blobform() as null
	set name = "Toggle Blobform"
	set desc = "Switch between amorphous and humanoid forms."
	set hidden = TRUE
	activate_protean_power(/datum/protean_power/blobform)

/datum/protean_power/change_volume
	name = "Change Volume"
	desc = "Alter your size between 25% and 200%."
	icon_state = "volume"
	allowed_forms = FORM_FLAG_HUMAN | FORM_FLAG_PROTEAN_BLOB

/datum/protean_power/change_volume/activate(mob/living/carbon/human/H, datum/forms/protean/F)
	H.set_size()

/// Species inherent verb: pick which species' clothing fit (and sprites) to use.
/mob/living/carbon/human/proc/nano_change_fitting() as null
	set name = "Change Species Fit"
	set desc = "Tweak your shape to change what suits you fit into (and their sprites!)."

	if(stat)
		to_chat(src, span_warning("You must be awake and standing to perform this action!"))
		return
	open_request(src, /datum/prompt/choice, PROC_REF(nano_fitting_chosen), answerer = src, title = "Shapeshifter Body", question = "Please select a species to emulate.", choices = list(species?.vanity_base_fit) | species?.get_valid_shapeshifter_forms(), ask_flags = ASK_CONSCIOUS, timeout = 0)

/mob/living/carbon/human/proc/nano_fitting_chosen(datum/act/request/A) as null
	if(!A.answer)
		return
	if(!species)
		return
	rel_private(src, nameof(species)) // per-mob change: never mutate the shared species
	species.set_base_species(text_or_null(A.answer.value))

/datum/protean_power/hide_self
	name = "Hide Self"
	desc = "Disperse your mass into a thin veil, making a trap to snatch prey with, or simply hide."
	allowed_forms = FORM_FLAG_PROTEAN_BLOB
	needs_turf = TRUE
	in_stat_panel = FALSE
	verb_path = /mob/living/carbon/human/proc/prot_hide

/datum/protean_power/hide_self/activate(mob/living/carbon/human/H, datum/forms/protean/F)
	var/datum/form/protean_blob/B = F.blob_form()
	if(!B.hiding && H.resting)
		to_chat(H, span_warning("You can't hide while resting."))
		return
	B.set_hiding(H, !B.hiding)
	if(B.hiding || !pref_allowed(H, H, PREF_SPONT_PRED, PREF_ROLE_PRED) || !vore_selected_of(H))
		return
	// Springing the trap: engulf something standing on us.
	var/list/potentials /*: list(/mob/living) */ = H.living_mobs(0)
	potentials -= H
	if(!length(potentials))
		return
	var/mob/living/target = pick(potentials)
	if(!can_spontaneous_vore(H, target))
		return
	if(target?.buckled_to())
		var/atom/movable/_tmp_buck_18 = target?.buckled_to()
		_tmp_buck_18.unbuckle_mob(target, force = TRUE)
	vore_selected_of(H).nom_atom(target)
	to_chat(target, span_warning("\The [H] quickly engulfs you, [vore_selected_of(H).vore_verb]ing you into their [vore_selected_of(H).get_belly_name()]!"))

/mob/living/carbon/human/proc/prot_hide() as null
	set name = "Hide Self"
	set desc = "Disperses your mass into a thin veil, making a trap to snatch prey with, or simply hide."
	activate_protean_power(/datum/protean_power/hide_self)

// --- Refactory ------------------------------------------------------------------------

/datum/protean_power/reform_limb
	name = "Ref - Single Limb"
	desc = "Rebuild or replace a single limb, assuming you have 2000 steel."
	icon_state = "limb"
	needs_turf = TRUE
	verb_path = /mob/living/carbon/human/proc/nano_partswap

/datum/protean_power/reform_limb/activate(mob/living/carbon/human/H, datum/forms/protean/F)
	var/obj/item/organ/internal/nano/refactory/refactory = H.nano_get_refactory()
	if(!refactory)
		to_chat(H, span_warning("You don't have a working refactory module!"))
		return
	open_request(src, /datum/prompt/choice/protean_power, PROC_REF(limb_chosen), answerer = H, question = "Pick the bodypart to change:", title = "Refactor - One Bodypart", choices = H.species.has_limbs, power = src, form = F)

/// A protean power's pick. Re-checked on the answer: the power can still be used.
/datum/prompt/choice/protean_power
	timeout = 0
	var/datum/protean_power/power
	var/datum/forms/protean/form
	/// The limb the pick is about, for the limb refactor.
	var/limb //: text|null

CAPABILITIES(/datum/prompt/choice/protean_power)
	ref_one(nameof(power), /datum/protean_power)
	ref_one(nameof(form), /datum/forms/protean)

/datum/prompt/choice/protean_power/prepare(datum/act/A)
	..()
	var/datum/protean_power/captured_power = power
	rel_clear(src, nameof(power))
	rel_set(src, nameof(power), captured_power)
	var/datum/forms/protean/captured_form = form
	rel_clear(src, nameof(form))
	rel_set(src, nameof(form), captured_form)

/datum/prompt/choice/protean_power/recheck_extra()
	. = ..()
	if(.)
		return
	if(QDELETED(power) || QDELETED(form))
		return "can't use"
	return power.use_refusal(answerer, form)

/datum/prompt/yes_no/protean_power
	timeout = 0
	var/datum/protean_power/power
	var/datum/forms/protean/form
	var/limb //: text|null

CAPABILITIES(/datum/prompt/yes_no/protean_power)
	ref_one(nameof(power), /datum/protean_power)
	ref_one(nameof(form), /datum/forms/protean)

/datum/prompt/yes_no/protean_power/prepare(datum/act/A)
	..()
	var/datum/protean_power/captured_power = power
	rel_clear(src, nameof(power))
	rel_set(src, nameof(power), captured_power)
	var/datum/forms/protean/captured_form = form
	rel_clear(src, nameof(form))
	rel_set(src, nameof(form), captured_form)

/datum/prompt/yes_no/protean_power/recheck_extra()
	. = ..()
	if(.)
		return
	if(QDELETED(power) || QDELETED(form))
		return "can't use"
	return power.use_refusal(answerer, form)

/datum/protean_power/reform_limb/proc/limb_chosen(datum/act/request/context) as null
	var/datum/prompt/choice/protean_power/ask = context.request
	if(!context.answer || QDELETED(ask.form) || QDELETED(ask.power))
		return
	var/mob/living/carbon/human/H = ask.answerer
	var/datum/forms/protean/F = ask.form
	var/choice = ask.value
	var/obj/item/organ/internal/nano/refactory/refactory = H.nano_get_refactory()
	if(!refactory)
		return
	var/obj/item/organ/external/existing = H.organs_by_name[choice]
	if(!existing || existing.is_stump())
		regrow_limb(H, F, refactory, choice)
		return
	var/list/usable_manufacturers /*: list(text = /datum/robolimb) */ = list()
	for(var/company in GLOB.chargen_robolimbs)
		var/datum/robolimb/M = GLOB.chargen_robolimbs[company]
		if(!(choice in M.parts))
			continue
		if(H.species?.base_species in M.species_cannot_use)
			continue
		if(M.whitelisted_to && !(H.ckey in M.whitelisted_to))
			continue
		usable_manufacturers[company] = M
	if(!length(usable_manufacturers))
		return
	open_request(src, /datum/prompt/choice/protean_power, PROC_REF(manufacturer_chosen), answerer = H, question = "Which manufacturer do you wish to mimic for this limb?", title = "Manufacturer for [choice]", choices = usable_manufacturers, power = src, form = F, limb = choice)

/datum/protean_power/reform_limb/proc/manufacturer_chosen(datum/act/request/context) as null
	var/datum/prompt/choice/protean_power/ask = context.request
	if(!context.answer || QDELETED(ask.form) || QDELETED(ask.power))
		return
	var/mob/living/carbon/human/H = ask.answerer
	var/obj/item/organ/external/eo = H.organs_by_name[ask.limb]
	if(!eo)
		return
	eo.robotize(ask.value)

/datum/protean_power/reform_limb/proc/regrow_limb(mob/living/carbon/human/H, datum/forms/protean/F, obj/item/organ/internal/nano/refactory/refactory, choice) as null
	if(refactory.get_stored_material(MAT_STEEL) < PER_LIMB_STEEL_COST)
		to_chat(H, span_warning("You're missing that limb, and need to store at least [PER_LIMB_STEEL_COST] steel to regenerate it."))
		return
	open_request(src, /datum/prompt/yes_no/protean_power, PROC_REF(regrow_limb_confirmed), answerer = H, question = "That limb is missing, do you want to regenerate it in exchange for [PER_LIMB_STEEL_COST] steel?", title = "Regenerate limb?", power = src, form = F, limb = choice)

/datum/protean_power/reform_limb/proc/regrow_limb_confirmed(datum/act/request/context) as null
	var/datum/prompt/yes_no/protean_power/ask = context.request
	if(!context.answer || !ask.value || QDELETED(ask.form) || QDELETED(ask.power))
		return
	var/mob/living/carbon/human/H = ask.answerer
	var/datum/forms/protean/F = ask.form
	var/choice = ask.limb
	var/obj/item/organ/internal/nano/refactory/refactory = H.nano_get_refactory()
	if(!refactory || !refactory.use_stored_material(MAT_STEEL, PER_LIMB_STEEL_COST))
		return
	F.set_form(/datum/form/protean_blob)
	STATE_SET(H, regen, active_regen, TRUE)
	perform_op(H, src, "regrow_limb", null, ORIGIN_AI, AUTH_AI | AUTH_PHYSICAL, with = list("refactory" = refactory, "choice" = choice))
	STATE_SET(H, regen, active_regen, FALSE)

CAPABILITIES(/datum/protean_power/reform_limb)
	op("regrow_limb", ai(), needs(req_capable()), takes("refactory", "choice"), wait(5 SECONDS), on_interrupt(PROC_REF(regrow_limb_reform_limb_failed)), then(PROC_REF(regrow_limb_reform_limb_done)))

/datum/protean_power/reform_limb/proc/regrow_limb_reform_limb_done(datum/act/op/A) as null
	var/mob/living/carbon/human/H = A.actor
	var/choice = A.arg("choice")
	var/obj/item/organ/external/oldlimb = H.organs_by_name[choice]
	if(oldlimb)
		oldlimb.removed()
		replaced_by(oldlimb, H)
	var/list/limblist = H.species.has_limbs[choice]
	var/obj/item/organ/external/new_eo = species_limb_new(limblist, H) // joins onto its parent limb
	new_eo.robotize(H.synthetic ? H.synthetic.company : null)
	new_eo.sync_colour_to_human(H)

/// The steel is given back when the regrowth is interrupted.
/datum/protean_power/reform_limb/proc/regrow_limb_reform_limb_failed(datum/act/op/A) as null
	var/obj/item/organ/internal/nano/refactory/refactory = A.arg("refactory")
	if(!QDELETED(refactory))
		refactory.add_stored_material(MAT_STEEL, PER_LIMB_STEEL_COST)

/mob/living/carbon/human/proc/nano_partswap() as null
	set name = "Ref - Single Limb"
	set desc = "Allows you to replace and reshape your limbs as you see fit."
	set hidden = TRUE
	activate_protean_power(/datum/protean_power/reform_limb)

/datum/protean_power/reform_body
	name = "Total Reassembly"
	desc = "Fully repair yourself or reload your appearance from whatever character slot you have loaded."
	icon_state = "body"
	verb_path = /mob/living/carbon/human/proc/nano_regenerate

CAPABILITIES(/datum/protean_power/reform_body)
	op("rebuild", ai(), needs(req_capable()), wait(40 SECONDS), then(PROC_REF(rebuild_done)))
	op("reassemble", ai(), needs(req_capable()), takes("flavour", "oocnotes"), wait(4 SECONDS), then(PROC_REF(activate_reform_body_done3)))

/datum/protean_power/reform_body/proc/rebuild_done(datum/act/op/A) as null
	var/mob/living/carbon/human/H = A.actor
	var/obj/item/organ/internal/nano/refactory/refactory = H.nano_get_refactory()
	var/datum/body/humanoid/nanoform/B = H.body
	if(!refactory || !istype(B) || !refactory.consume_stored_material(MAT_STEEL, TOTAL_REBUILD_STEEL_COST))
		return
	var/repaired = B.total_reassembly(TOTAL_REBUILD_STEEL_COST)
	log_game("PROTEAN: [key_name(H)] rebuilt themselves with Total Reassembly ([TOTAL_REBUILD_STEEL_COST] steel, [repaired] points repaired).")

/datum/protean_power/reform_body/activate(mob/living/carbon/human/H, datum/forms/protean/F)
	var/question = {"Do you want to rebuild or reassemble yourself?
	Rebuilding will cost [TOTAL_REBUILD_STEEL_COST] steel and will rebuild all of your limbs and your cohesion, and spend the steel repairing your plating and wiring over a 40s period.
	Reassembling costs no steel and will copy the appearance data of your currently loaded save slot."}
	open_request(src, /datum/prompt/choice/protean_power, PROC_REF(reform_chosen), answerer = H, power = src, form = F, title = "Reassembly", choices = list("Rebuild", "Reassemble", "Cancel"), buttons = TRUE, question = question)

/// Whether to include flavour text / OOC notes in a reassembly; carries the flavour answer.
/datum/prompt/choice/protean_power/reassemble_include
	title = "Reassembly"
	buttons = TRUE
	var/flavour //: text|null

/datum/prompt/choice/protean_power/reassemble_include/prepare(datum/act/A)
	..()
	var/static/list/include_choices /*: list(text) */ = list("Yes", "No", "Cancel")
	choices = include_choices

/datum/protean_power/reform_body/proc/reform_chosen(datum/act/request/context) as null
	var/datum/prompt/choice/protean_power/ask = context.request
	if(!context.answer || QDELETED(ask.form) || QDELETED(ask.power))
		return
	var/mob/living/carbon/human/H = ask.answerer
	var/input = ask.value
	if(input == "Cancel")
		return
	if(input == "Rebuild")
		var/obj/item/organ/internal/nano/refactory/refactory = H.nano_get_refactory()
		if(!refactory || refactory.get_stored_material(MAT_STEEL) < TOTAL_REBUILD_STEEL_COST)
			to_chat(H, span_warning("You do not have enough steel stored for this operation."))
			return
		to_chat(H, span_notify("You begin to rebuild. You will need to remain still."))
		perform_op(H, src, "rebuild", null, ORIGIN_AI, AUTH_AI | AUTH_PHYSICAL)
		return
	open_request(src, /datum/prompt/choice/protean_power/reassemble_include, PROC_REF(reassemble_flavour_chosen), answerer = H, question = "Include Flavourtext?", power = src, form = ask.form)

/datum/protean_power/reform_body/proc/reassemble_flavour_chosen(datum/act/request/context) as null
	var/datum/prompt/choice/protean_power/reassemble_include/ask = context.request
	if(!context.answer || QDELETED(ask.form) || QDELETED(ask.power))
		return
	if(ask.value == "Cancel")
		return
	open_request(src, /datum/prompt/choice/protean_power/reassemble_include, PROC_REF(reassemble_answered), answerer = ask.answerer, question = "Include OOC notes?", power = src, form = ask.form, flavour = ask.value)

/datum/protean_power/reform_body/proc/reassemble_answered(datum/act/request/context) as null
	var/datum/prompt/choice/protean_power/reassemble_include/ask = context.request
	if(!context.answer || QDELETED(ask.form) || QDELETED(ask.power))
		return
	if(ask.value == "Cancel")
		return
	var/mob/living/carbon/human/H = ask.answerer
	var/flavour = ask.flavour
	var/oocnotes = ask.value
	to_chat(H, span_notify("You begin to reassemble. You will need to remain still."))
	act_message(H, null, MSG_SELF(span_danger("You begin to reassemble.")), MSG_OTHERS(span_notify("%U% rapidly contorts and shifts!")), chat_type = MESSAGE_TYPE_INFO)
	perform_op(H, src, "reassemble", null, ORIGIN_AI, AUTH_AI | AUTH_PHYSICAL, with = list("flavour" = flavour, "oocnotes" = oocnotes))

/datum/protean_power/reform_body/proc/activate_reform_body_done3(datum/act/op/A) as null
	var/mob/living/carbon/human/H = A.actor
	var/flavour = A.arg("flavour")
	var/oocnotes = A.arg("oocnotes")
	if(!(H.client?.prefs))
		return
	H.client.prefs.vanity_copy_to(H, FALSE, flavour == "Yes", oocnotes == "Yes", TRUE, FALSE)
	act_message(H, null, MSG_SELF(span_danger("You have reassembled.")), MSG_OTHERS(span_notify("%U% adopts a new form!")), chat_type = MESSAGE_TYPE_INFO)

/mob/living/carbon/human/proc/nano_regenerate() as null
	set name = "Total Reassembly"
	set desc = "Fully repair yourself or reload your appearance from whatever character slot you have loaded."
	set hidden = TRUE
	activate_protean_power(/datum/protean_power/reform_body)

/datum/protean_power/copy_form
	name = "Copy Form"
	desc = "If you are aggressively grabbing someone, with their consent, you can turn into a copy of them. (Without their name)."
	icon_state = "copy_form"
	verb_path = /mob/living/carbon/human/proc/nano_copy_body

/datum/protean_power/copy_form/proc/aggressive_grab_on(mob/living/carbon/human/H, mob/living/victim) as /obj/item/grab
	for(var/obj/item/grab/G in contents_of(H))
		if(G.state >= GRAB_AGGRESSIVE && (!victim || G?.grab_target() == victim))
			return G
	return null

/datum/protean_power/copy_form/activate(mob/living/carbon/human/H, datum/forms/protean/F)
	var/obj/item/grab/G = aggressive_grab_on(H)
	if(!G)
		to_chat(H, span_notice("You need to be aggressively grabbing someone before you can copy their form."))
		return
	var/mob/living/carbon/human/victim = G?.grab_target()
	if(!istype(victim))
		to_chat(H, span_warning("You can only perform this on human mobs!"))
		return
	if(!victim.client)
		to_chat(H, span_notice("The person you try this on must have a client!"))
		return
	to_chat(H, span_notice("Waiting for other person's consent."))
	var/datum/protean_copy_review/review = new
	rel_set(review, nameof(review.actor), H)
	rel_set(review, nameof(review.victim), victim)
	rel_set(review, nameof(review.power), src)
	review.start()
	return TRUE

/// The victim consents, then the protean chooses whether to copy their flavour text.
/datum/protean_copy_review
	parent_type = /datum/prompt_workflow
	var/mob/living/carbon/human/actor
	var/mob/living/carbon/human/victim
	var/datum/protean_power/copy_form/power

CAPABILITIES(/datum/protean_copy_review)
	ref_one(nameof(actor), /mob/living/carbon/human)
	ref_one(nameof(victim), /mob/living/carbon/human)
	ref_one(nameof(power), /datum/protean_power/copy_form)

/datum/prompt/yes_no/protean_copy_consent
	title = "Consent"
	timeout = 0

/datum/prompt/yes_no/protean_copy_consent/recheck_extra()
	. = ..()
	if(.)
		return
	var/datum/protean_copy_review/review = owner
	if(QDELETED(review.actor) || QDELETED(review.victim))
		return "gone"
	// A No stopped the old flow before its captured-power recheck.
	return value == FALSE ? null : review.why_not()

/datum/prompt/choice/protean_copy_flavour
	title = "Copy Form"
	timeout = 0
	buttons = TRUE

/datum/prompt/choice/protean_copy_flavour/recheck_extra()
	. = ..()
	if(.)
		return
	var/datum/protean_copy_review/review = owner
	return review.why_not()

/datum/protean_copy_review/proc/why_not() as text
	return QDELETED(actor) || QDELETED(victim) || QDELETED(power) ? "gone" : null

/datum/protean_copy_review/proc/start() as null
	if(why_not())
		retire()
		return
	var/datum/result/result = safe_call(PROC_REF(start_step))
	if(!result.ok)
		failed_step("start", result.error)

/datum/protean_copy_review/proc/start_step() as null
	open_request(src, /datum/prompt/yes_no/protean_copy_consent, PROC_REF(consent_given), answerer = victim, asker = actor, question = "Allow [actor] to copy what you look like?")

/datum/protean_copy_review/proc/failed_step(step as text, error as text) as null
	stack_trace("protean copy form step [step]: [error]")
	retire()

/datum/protean_copy_review/proc/consent_given(datum/act/request/A) as null
	var/datum/result/result = safe_call(PROC_REF(consent_given_step), A)
	if(!result.ok)
		failed_step("consent", result.error)

/datum/protean_copy_review/proc/consent_given_step(datum/act/request/A) as null
	if(QDELETED(actor) || QDELETED(victim))
		retire()
		return
	if(!A.answer || A.request.value != TRUE)
		if(isnull(A.request.value) || A.request.value == FALSE)
			to_chat(actor, span_notice("They declined your request."))
		retire()
		return
	open_request(src, /datum/prompt/choice/protean_copy_flavour, PROC_REF(flavour_chosen), answerer = actor, asker = actor, question = "Copy [victim]'s flavourtext?", choices = list("Yes", "No", "Cancel"))

/datum/protean_copy_review/proc/flavour_chosen(datum/act/request/A) as null
	var/datum/result/result = safe_call(PROC_REF(flavour_chosen_step), A)
	if(!result.ok)
		failed_step("flavour", result.error)

/datum/protean_copy_review/proc/flavour_chosen_step(datum/act/request/A) as null
	if(A.answer && A.request.value != "Cancel")
		power.copy_agreed(actor, victim, A.request.value)
	retire()

/datum/protean_power/copy_form/proc/copy_agreed(mob/living/carbon/human/H, mob/living/carbon/human/victim, input) as num
	if(!aggressive_grab_on(H, victim))
		to_chat(H, span_warning("You lost your grip on [victim]!"))
		return
	to_chat(H, span_notify("You begin to reassemble into [victim]. You will need to remain still."))
	act_message(H, victim, MSG_SELF(span_danger("You begin to reassemble into %T%.")), MSG_OTHERS(span_notify("%U% rapidly contorts and shifts!")), chat_type = MESSAGE_TYPE_INFO)
	perform_op(H, src, "copy_form", null, ORIGIN_AI, AUTH_AI | AUTH_PHYSICAL, with = list("victim" = victim, "input" = input))
	return TRUE

CAPABILITIES(/datum/protean_power/copy_form)
	op("copy_form", ai(), needs(req_capable()), takes("victim", "input"), wait(4 SECONDS), then(PROC_REF(activate_copy_form_done4)))

/datum/protean_power/copy_form/proc/activate_copy_form_done4(datum/act/op/A) as null
	var/mob/living/carbon/human/H = A.actor
	var/mob/living/carbon/human/victim = A.arg("victim")
	var/input = A.arg("input")
	if(QDELETED(victim) || !aggressive_grab_on(H, victim))
		to_chat(H, span_warning("You lost your grip on [victim]!"))
		return
	if(H.client)
		H.transform_into_other_human(victim, new /datum/human_transform_options(copy_flavour = (input == "Yes"), convert_to_prosthetics = TRUE, apply_bloodtype = FALSE))
		act_message(H, victim, MSG_SELF(span_danger("You have reassembled into %T%.")), MSG_OTHERS(span_notify("%U% adopts the form of %T%!")), chat_type = MESSAGE_TYPE_INFO)

/mob/living/carbon/human/proc/nano_copy_body() as null
	set name = "Copy Form"
	set desc = "If you are aggressively grabbing someone, with their consent, you can turn into a copy of them. (Without their name)."
	set hidden = TRUE
	activate_protean_power(/datum/protean_power/copy_form)

/datum/protean_power/metal_nom
	name = "Ref - Store Metals"
	desc = "Store the metal you're holding. Your refactory can only store steel."
	icon_state = "metal"
	verb_path = /mob/living/carbon/human/proc/nano_metalnom

/datum/protean_power/metal_nom/activate(mob/living/carbon/human/H, datum/forms/protean/F)
	var/obj/item/organ/internal/nano/refactory/refactory = H.nano_get_refactory()
	if(!refactory)
		to_chat(H, span_warning("You don't have a working refactory module!"))
		return
	var/obj/item/stack/material/matstack = H.get_active_hand()
	if(!istype(matstack))
		to_chat(H, span_warning("You aren't holding a stack of materials in your active hand!"))
		return
	var/substance = matstack.material.name
	if(!(substance in PROTEAN_EDIBLE_MATERIALS))
		to_chat(H, span_warning("You can't process [substance]!"))
		return
	open_request(src, /datum/prompt/number/protean_store, PROC_REF(store_amount_chosen), answerer = H, question = "How much do you want to store? (0-[matstack.get_amount()])", max_value = matstack.get_amount(), stack = matstack)

/// How much of the held stack to store. Re-checked on the answer: the stack is still in the
/// active hand and has that much.
/datum/prompt/number/protean_store
	timeout = 0
	step = 1
	min_value = 0
	title = "Select amount"
	var/obj/item/stack/material/stack

CAPABILITIES(/datum/prompt/number/protean_store)
	ref_one(nameof(stack), /obj/item/stack/material)

/datum/prompt/number/protean_store/prepare(datum/act/A)
	..()
	var/obj/item/stack/material/captured_stack = stack
	rel_clear(src, nameof(stack))
	rel_set(src, nameof(stack), captured_stack)

/datum/prompt/number/protean_store/recheck_extra()
	. = ..()
	if(.)
		return
	if(QDELETED(stack) || stack != answerer.get_active_hand() || value > stack.get_amount())
		return "stack changed"
	return null

/datum/protean_power/metal_nom/proc/store_amount_chosen(datum/act/request/context) as null
	var/datum/prompt/number/protean_store/ask = context.request
	if(!context.answer || QDELETED(ask.stack))
		return
	var/mob/living/carbon/human/H = ask.answerer
	var/obj/item/stack/material/matstack = ask.stack
	var/howmuch = ask.value
	var/obj/item/organ/internal/nano/refactory/refactory = H.nano_get_refactory()
	if(!howmuch || !refactory)
		return
	var/substance = matstack.material.name
	var/actually_added = refactory.add_stored_material(substance, howmuch * matstack.perunit)
	matstack.use(CEILING((actually_added / matstack.perunit), 1))
	if(actually_added && actually_added < howmuch)
		to_chat(H, span_warning("Your refactory module is now full, so only [actually_added] units were stored."))
		act_message(H, null, others = span_notice("%U% nibbles some of the [substance] right off the stack!"))
	else if(actually_added)
		to_chat(H, span_notice("You store [actually_added] units of [substance]."))
		act_message(H, null, others = span_notice("%U% devours some of the [substance] right off the stack!"))
	else
		to_chat(H, span_notice("You're completely capped out on [substance]!"))

/mob/living/carbon/human/proc/nano_metalnom() as null
	set name = "Ref - Store Metals"
	set desc = "If you're holding a stack of material, you can consume some and store it for later."
	set hidden = TRUE
	activate_protean_power(/datum/protean_power/metal_nom)

// --- Appearance ------------------------------------------------------------------------

/datum/protean_power/appearance_switch
	name = "Blob Appearance"
	desc = "Toggle your blob appearance. Also affects your worn appearance."
	icon_state = "switch"
	usable_in_rig = TRUE
	verb_path = /mob/living/carbon/human/proc/appearance_switch

/datum/protean_power/appearance_switch/activate(mob/living/carbon/human/H, datum/forms/protean/F)
	var/datum/form/protean_blob/B = F.blob_form()
	B.edit_appearance(H) // The answer procs refresh the worn appearance.

/mob/living/carbon/human/proc/appearance_switch() as null
	set name = "Switch Blob Appearance"
	set desc = "Allows a protean blob to switch its outwards appearance."
	set hidden = TRUE
	activate_protean_power(/datum/protean_power/appearance_switch)

/datum/protean_power/chest_transparency
	name = "body transparency toggle (All but head)"
	desc = "Makes everything but your head transparent!"
	icon = 'icons/obj/slimeborg/slimecore.dmi'
	icon_state = "core"
	allowed_forms = FORM_FLAG_HUMAN
	verb_path = /mob/living/carbon/human/proc/chest_transparency_toggle

/datum/protean_power/chest_transparency/activate(mob/living/carbon/human/H, datum/forms/protean/F)
	H.toggle_limb_transparency(include_head = FALSE)

/mob/living/carbon/human/proc/chest_transparency_toggle() as null
	set name = "transparency toggle (chest only)"
	activate_protean_power(/datum/protean_power/chest_transparency)

/datum/protean_power/transparency
	name = "Toggle Transparency"
	desc = "transparency toggle for your entire body"
	icon = 'icons/obj/slimeborg/slimecore.dmi'
	icon_state = "core"
	allowed_forms = FORM_FLAG_HUMAN
	verb_path = /mob/living/carbon/human/proc/transparency_toggle

/datum/protean_power/transparency/activate(mob/living/carbon/human/H, datum/forms/protean/F)
	H.toggle_limb_transparency(include_head = TRUE)

/mob/living/carbon/human/proc/transparency_toggle() as null
	set name = "Toggle Transparency"
	activate_protean_power(/datum/protean_power/transparency)

/mob/living/carbon/human/proc/toggle_limb_transparency(include_head as num) as null
	if(!COOLDOWN_FINISHED(cooldowns_view(src), last_special))
		return
	STATE_SET(src, cooldowns, last_special, world.time + (5 SECONDS))
	for(var/obj/item/organ/external/limb as anything in organs)
		if(!include_head && limb.organ_tag == BP_HEAD)
			continue
		limb.set_transparent(!limb.transparent)
	act_message(src, null, others = span_notice("%U%'s internal composition seems to change."))

/datum/protean_power/absorb_implant
	name = "Absorb Implant"
	desc = "Absorb an implant into your system."
	icon = 'icons/obj/surgery.dmi'
	icon_state = "heart-on"
	allowed_forms = FORM_FLAG_HUMAN
	verb_path = /mob/living/carbon/human/proc/absorb_implant

/datum/protean_power/absorb_implant/activate(mob/living/carbon/human/H, datum/forms/protean/F)
	if(!COOLDOWN_FINISHED(cooldowns_view(H), last_special))
		return
	STATE_SET(H, cooldowns, last_special, world.time + (5 SECONDS))
	var/obj/item/organ/internal/augment/A = H.get_active_hand()
	if(!istype(A))
		to_chat(H, span_danger("You cannot integrate this into your body."), type = MESSAGE_TYPE_WARNING)
		return
	if(!(ORGAN_NANOFORM in A.target_parent_classes))
		to_chat(H, span_danger("This implant is incompatible with our nanoform."), type = MESSAGE_TYPE_WARNING)
		return
	var/obj/item/organ/external/target_organ = H.get_organ(hud_of(H)?.zone_sel?.selecting)
	if(!istype(target_organ) || target_organ.is_stump())
		to_chat(H, span_danger("Your [target_organ] is currently unsuitable for implants."), type = MESSAGE_TYPE_WARNING)
		return
	if(target_organ.organ_tag != A.parent_organ)
		to_chat(H, span_danger("[A] does not go in [target_organ]."), type = MESSAGE_TYPE_WARNING)
		return
	if(!H.unEquip(A))
		to_chat(H, span_danger("[A] is stuck to your hand."), type = MESSAGE_TYPE_WARNING)
		return
	A.replaced(H, target_organ)
	to_chat(H, span_notice("You absorb [A] into your [target_organ]."))
	log_admin("[key_name(H)] protean self-implanted [A].")

/mob/living/carbon/human/proc/absorb_implant() as null
	set name = "Absorb Implant"
	activate_protean_power(/datum/protean_power/absorb_implant)

#undef PER_LIMB_STEEL_COST
#undef TOTAL_REBUILD_STEEL_COST

