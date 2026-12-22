MATERIAL_MIX(/obj/item/mass_spectrometer, list(MAT_STEEL = 30,MAT_GLASS = 20))
/obj/item/mass_spectrometer
	name = "mass spectrometer"
	desc = "A hand-held mass spectrometer which identifies trace chemicals in a blood sample."
	icon = 'icons/obj/device.dmi'
	icon_state = "spectrometer"
	w_class = ITEMSIZE_SMALL
	flags = OPENCONTAINER


	var/details = 0 as num
	var/recent_fail = 0 as num


/obj/item/mass_spectrometer/on_reagent_change()
	if(reagents.total_volume)
		set_icon_state(initial(icon_state) + "_s")
	else
		set_icon_state(initial(icon_state))

CAPABILITIES(/obj/item/mass_spectrometer)
	configure(movable_motion(throw_range = 20, throw_speed = 4))
	configure(item_worn(slots = SLOT_BELT))
	configure(item_thrown(force = 5))
	reagents(5)
	configure(item_sounds(pickup = SFX_ITEMS_PICKUP_DEVICE, drop = SFX_ITEMS_DROP_DEVICE))
	op("self", in_hand(), label("Use"), needs(req(PROC_REF(can_analyze_holds))), then(PROC_REF(interaction_self)))

/// Requirement: only a dexterous user can work the spectrometer.
/// Requirement: answers null to allow or a reason.
/obj/item/mass_spectrometer/proc/can_analyze_holds(datum/act/op/A) as text
	if(A.actor.stat)
		return null // the effect declines silently
	if(!A.actor.IsAdvancedToolUser())
		return "you don't have the dexterity to do this"
	return null

/// Why can_analyze_holds refuses: the legacy check's text, else the clause's own reason.
/obj/item/mass_spectrometer/proc/interaction_self(datum/act/op/A) as null
	var/mob/user = A.actor
	if (user.stat)
		return
	if(reagents.total_volume)
		var/list/blood_traces /*: list(text = text) */ = list()
		var/findings
		for(var/datum/reagent/R in reagents.reagent_list)
			if(R.id != REAGENT_ID_BLOOD)
				reagents.clear_reagents()
				to_chat(user, span_warning("The sample was contaminated! Please insert another sample"))
				return
			else
				blood_traces = params2list(R.data["trace_chem"])
				findings = R.data["lab_findings"]
		to_chat(user, sample_report(blood_traces, findings))
		reagents.clear_reagents()
	return

/obj/item/mass_spectrometer/proc/sample_report(list/traces /*: list(text = text) */, findings as text) as text
	var/list/lines /*: list(text) */ = list()
	for(var/id in traces)
		var/label = html_encode("[id]")
		lines += details ? "[label] ([text2num(traces[id])] units)" : label
	var/report = length(lines) ? "Trace chemicals: [english_list(lines)]." : "No trace chemicals detected."
	if(findings)
		report += "<br>Blood analysis: [html_encode(findings)]."
	return report

/obj/item/mass_spectrometer/adv
	name = "advanced mass spectrometer"
	icon_state = "adv_spectrometer"
	details = 1
