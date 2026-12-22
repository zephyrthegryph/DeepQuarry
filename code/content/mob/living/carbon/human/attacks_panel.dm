// Check Attacks — structured TGUI for default unarmed-attack selection.

/// Open panels: host key -> the panel's handle_of (a deleted panel stops resolving).
GLOBAL_ALIST_EMPTY(attacks_panels) //: alist(num|text = num|text)

/datum/attacks_panel
	var/mob/living/carbon/human/host

/datum/attacks_panel/New(mob/living/carbon/human/host_mob)
	rel_set(src, nameof(host), host_mob)

/// Phase 2: leaves the per-host panel index.
/datum/attacks_panel/lifecycle_dematerialize()
	. = ..()
	if(host)
		var/panel_key_id = handle_of(host)
		if(GLOB.attacks_panels)
			GLOB.attacks_panels -= panel_key_id

CAPABILITIES(/datum/attacks_panel)
	ref_one(nameof(host), /mob/living/carbon/human)
	interface("AttacksPanel", title = "Known Attacks", state = nameof(GLOB.tgui_always_state))
	ui_shape(default_name = nullable(schema_text()), attacks = list_of(row(ref = num(), name = schema_text(), is_default = bool())))
	op("set_default", ui_act("set_default", arg("ref", schema_ref(/datum/unarmed_attack))), then(PROC_REF(ui_act_set_default)))
	op("reset_default", ui_act("reset_default"), then(PROC_REF(ui_act_reset_default)))

/datum/attacks_panel/ui_prepare(mob/user, datum/tgui/ui)
	if(!host || user != host)
		return FALSE
	return TRUE

/// /datum/attacks_panel's window data.
/datum/attacks_panel/ui_data(datum/act/eval/A)
	var/list/data = list("default_name" = null, "attacks" = list())
	if(!host || !host.species)
		return data
	data["default_name"] = host.default_attack()?.attack_name
	var/list/rows /*: list(list(text = null|num|text)) */ = list()
	for(var/datum/unarmed_attack/u_attack in host.species.unarmed_attacks)
		rows += list(list(
			"ref" = handle_of(u_attack),
			"name" = u_attack.attack_name,
			"is_default" = (u_attack == host.default_attack()) ? TRUE : FALSE,
		))
	data["attacks"] = rows
	return data

/datum/attacks_panel/proc/ui_gate(datum/act/op/A) as num
	var/mob/user = A.actor
	if(!host || user != host)
		return FALSE
	return TRUE

/datum/attacks_panel/proc/ui_act_set_default(datum/act/op/A, ref /*: /datum/unarmed_attack */) as num
	if(!ui_gate(A))
		return FALSE
	if(!isnull(ref) && !(ref in ui_source_host_species_unarmed_attacks()))
		return FALSE
	var/datum/unarmed_attack/u_attack = ref
	if(u_attack)
		host.set_default_attack(u_attack)
		host.check_attacks()
	return TRUE

/datum/attacks_panel/proc/ui_act_reset_default(datum/act/op/A) as num
	if(!ui_gate(A))
		return FALSE
	host.set_default_attack(null)
	host.check_attacks()
	return TRUE

/// The list the UI_ARG_REF rows resolve refs in.
/datum/attacks_panel/proc/ui_source_host_species_unarmed_attacks() as /list /*returns: list(/datum/unarmed_attack)*/
	return host.species?.unarmed_attacks

// Check Attacks verb now opens a structured TGUI panel.
/mob/living/carbon/human/proc/check_attacks() as null
	var/key = handle_of(src)
	var/datum/attacks_panel/panel = handle_get(ALAZYACCESS(GLOB.attacks_panels, key))
	if(!panel)
		panel = new(src)
		GLOB.attacks_panels[key] = handle_of(panel)
	panel.tgui_interact(src)

/mob/living/carbon/human/proc/check_attacks_op(datum/act/op/A) as null
	check_attacks()
