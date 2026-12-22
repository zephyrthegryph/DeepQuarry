MATERIAL_MIX(/obj/item/robotanalyzer, list(MAT_STEEL = 500, MAT_GLASS = 200))
//
//Robotic Component Analyser, basically a health analyser for robots
//
/obj/item/robotanalyzer
	name = "cyborg analyzer"
	icon = 'icons/obj/device.dmi'
	icon_state = "robotanalyzer"
	item_state = "analyzer"
	desc = "A hand-held scanner able to diagnose robotic injuries."
	w_class = ITEMSIZE_SMALL
	var/mode = 1 as num

/obj/item/robotanalyzer/attack(mob/living/M, mob/living/user, target_zone as text, attack_modifier as num)
	do_scan(M, user)
	return ITEM_INTERACT_SUCCESS

CAPABILITIES(/obj/item/robotanalyzer)
	configure(movable_motion(throw_range = 10, throw_speed = 5))
	configure(item_handling(cavity_implantable = FALSE))
	configure(item_worn(slots = SLOT_BELT))
	configure(item_thrown(force = 3))
	configure(item_sounds(pickup = SFX_ITEMS_PICKUP_DEVICE, drop = SFX_ITEMS_DROP_DEVICE))
	op("mode", hand(), gesture(GESTURE_ALT), then(PROC_REF(mode_toggled)))

/// Alt-click: switch between scanning cyborgs and scanning for upgrades.
/obj/item/robotanalyzer/proc/mode_toggled(datum/act/op/A) as null
	mode = !mode
	A.actor.show_message(span_blue("[mode ? "Toggled to cyborg analyzing mode." : "Toggled to cyborg upgrade scan mode."]"), 1)

/obj/item/robotanalyzer/proc/do_scan(atom/M, mob/living/user) as null
	if(CLUMSY_FAIL_CHANCE(user))
		to_chat(user, span_red("You try to analyze the floor's vitals!"))
		for(var/mob/O in exterior_viewers(M, null))
			O.show_message(span_red(text("[user] has analyzed the floor's vitals!")), 1)
		user.show_message(span_blue("Cyborg analyzer results for the floor: no components detected."), 1)
		return

	var/scan_type
	var/mob/living/silicon/robot/R
	var/mob/living/carbon/human/patient
	var/obj/mecha/Mecha
	if(isrobot(M))
		R = M
		scan_type = "robot"
	else if(ishuman(M))
		patient = M
		scan_type = "prosthetics"
	else if(istype(M, /obj/mecha))
		Mecha = M
		scan_type = "mecha"
	else
		to_chat(user, span_red("You can't analyze non-robotic things!"))
		return

	act_message(user, M, MSG_SELF(span_notice("You have analyzed %T%'s components.")), MSG_OTHERS(span_notice("%U% has analyzed %T%'s components.")))
	switch(scan_type)
		if("robot")
			if(mode)
				render_diagnosis(R, user)
				var/obj/item/cell/cell = R.get_cell()
				if(cell)
					var/cell_charge = round(cell.percent())
					var/cell_text
					if(cell_charge > 60)
						cell_text = span_green("[cell_charge]")
					else if (cell_charge > 30)
						cell_text = span_yellow("[cell_charge]")
					else if (cell_charge > 10)
						cell_text = span_orange("[cell_charge]")
					else if (cell_charge > 1)
						cell_text = span_red("[cell_charge]")
					else
						cell_text = span_red(span_bold("[cell_charge]"))
					user.show_message("\t Power Cell Status: [span_blue("[capitalize(cell.name)]")] at [cell_text]% charge")
				if(R.emagged && prob(5))
					user.show_message(span_red("\t ERROR: INTERNAL SYSTEMS COMPROMISED"),1)
			else
				var/obj/item/cell/cell = R.get_cell()
				user.show_message(span_blue("Upgrade Analyzing Results for [M]:"))
				if(cell)
					user.show_message("\t Power Cell Details: [span_blue("[capitalize(cell.name)]")] with a capacity of [cell.maxcharge] at [round(cell.percent())]% charge")
				var/show_title = TRUE
				for(var/datum/design_techweb/prosfab/robot_upgrade/utility/upgrade in research_techweb_designs())
					var/obj/item/borg/upgrade/utility/utility_type /*: path /obj/item/borg/upgrade/utility */ = initial(upgrade.build_path)
					var/needs_module = initial(utility_type.require_module)
					if((!R.module && needs_module) || !initial(upgrade.name) || (R.stat != DEAD && (utility_type == /obj/item/borg/upgrade/utility/restart)) || (isshell(R) && (utility_type == /obj/item/borg/upgrade/utility/rename)))
						continue
					if(show_title)
						user.show_message("\t Utility Modules, used for modifying purposes:")
						show_title = FALSE
					if(R.stat == DEAD)
						if(initial(upgrade.name) == "Emergency Restart Module")
							user.show_message(span_blue("\t\t [capitalize(initial(upgrade.name))]: [span_green("Usable")]"))
					else
						user.show_message(span_blue("\t\t [capitalize(initial(upgrade.name))]: [span_green("Usable")]"))
				show_title = TRUE
				for(var/datum/design_techweb/prosfab/robot_upgrade/basic/upgrade in research_techweb_designs())
					var/obj/item/borg/upgrade/basic/basic_type /*: path /obj/item/borg/upgrade/basic */ = initial(upgrade.build_path)
					var/needs_module = initial(basic_type.require_module)
					if((!R.module && needs_module) || !initial(upgrade.name) || R.stat == DEAD)
						continue
					if(show_title)
						user.show_message("\t Basic Modules, used for direct upgrade purposes:")
						show_title = FALSE
					show_upgrade_line(user, R, initial(upgrade.build_path), initial(upgrade.name))
				show_title = TRUE
				for(var/datum/design_techweb/prosfab/robot_upgrade/advanced/upgrade in research_techweb_designs())
					var/obj/item/borg/upgrade/advanced/advanced_type /*: path /obj/item/borg/upgrade/advanced */ = initial(upgrade.build_path)
					var/needs_module = initial(advanced_type.require_module)
					if((!R.module && needs_module) || !initial(upgrade.name) || R.stat == DEAD)
						continue
					if(show_title)
						user.show_message("\t Advanced Modules, used for module upgrade purposes:")
						show_title = FALSE
					show_upgrade_line(user, R, initial(upgrade.build_path), initial(upgrade.name))
				show_title = TRUE
				for(var/datum/design_techweb/prosfab/robot_upgrade/restricted/upgrade in research_techweb_designs())
					var/obj/item/borg/upgrade/restricted/restricted_type /*: path /obj/item/borg/upgrade/restricted */ = initial(upgrade.build_path)
					var/needs_module = initial(restricted_type.require_module)
					if((!R.module && needs_module) || !initial(upgrade.name) || !R.supports_upgrade(initial(upgrade.build_path)) || R.stat == DEAD)
						continue
					if(show_title)
						user.show_message("\t Restricted Modules, used for module upgrade purposes on specific chassis:")
						show_title = FALSE
					show_upgrade_line(user, R, initial(upgrade.build_path), initial(upgrade.name))
				show_title = TRUE
		if("prosthetics")

			render_diagnosis(patient, user)

		if("mecha")

			var/integrity = Mecha.get_integrity()/Mecha.max_integrity*100
			var/cell_charge = Mecha.get_charge()
			var/tank_pressure = Mecha.internal_tank ? round(Mecha.internal_tank.return_pressure(),0.01) : "None"
			var/tank_temperature = Mecha.internal_tank?.air_contents ? Mecha.internal_tank.air_contents.return_temperature() : "Unknown"
			var/cabin_pressure = round(Mecha.return_pressure(),0.01)

			var/output = span_notice("Analyzing Results for \the [Mecha]:") + {"<br>
				<b>Chassis Integrity: </b> [integrity]%<br>
				<b>Powercell charge: </b>[isnull(cell_charge)?"No powercell installed":"[capitalize(initial(Mecha.cell.name))] at [Mecha.cell.percent()]%"]<br>
				<b>Air source: </b>[Mecha.use_internal_tank?"Internal Airtank":"Environment"]<br>
				<b>Airtank pressure: </b>[tank_pressure]kPa<br>
				<b>Airtank temperature: </b>[tank_temperature]K|[tank_temperature - T0C]&deg;C<br>
				<b>Cabin pressure: </b>[cabin_pressure>WARNING_HIGH_PRESSURE ? span_red("[cabin_pressure]"): cabin_pressure]kPa<br>
				<b>Cabin temperature: </b> [Mecha.get_interior_temperature()]K|[Mecha.get_interior_temperature() - T0C]&deg;C<br>
				<b>DNA Lock: </b> [Mecha.dna?"Mecha.dna":"Not Found"]<br>
				"}

			to_chat(user, output)
			to_chat(user, "<hr>")
			to_chat(user, span_notice("Internal Diagnostics:"))
			for(var/slot in Mecha.internal_components)
				var/obj/item/mecha_parts/component/MC = Mecha.internal_components[slot]
				to_chat(user, "[MC? ("[slot]: [MC] " + span_notice("[round((MC.get_integrity() / MC.max_integrity) * 100, 0.1)]%") + " integrity. [MC.get_efficiency() * 100] Operational capacity.") : span_warning("[slot]: Component Not Found")]")

			to_chat(user, "<hr>")
			to_chat(user, span_notice("General Statistics:"))
			to_chat(user, span_notice("Movement Weight: [Mecha.get_step_delay()]") + "<br>")

	src.add_fingerprint(user)
	return

/// Diagnose `M` through the synthetic diagnostic bus (nanite telemetry for
/// nanoform bodies) and print the report.
/obj/item/robotanalyzer/proc/exam_profile(mob/living/M) /*returns: path*/
	if(ishuman(M))
		var/mob/living/carbon/human/H = M
		for(var/obj/item/organ/external/E as anything in H.organs)
			if(H.body.biology_of(E) == BIOLOGY_NANOFORM)
				return /datum/diagnostic_profile/nanite
		for(var/obj/item/organ/I as anything in H.internal_organ_list())
			if(H.body.biology_of(I) == BIOLOGY_NANOFORM)
				return /datum/diagnostic_profile/nanite
	return /datum/diagnostic_profile/robot_analyzer

/obj/item/robotanalyzer/proc/render_diagnosis(mob/living/M, mob/user) as null
	var/profile = exam_profile(M)
	var/datum/diagnosis/D = M.diagnose(profile)
	if(!D)
		return
	user.show_message(D.render_chat(), 1)
	log_diagnosis(user, M, D)
	spent(D, M)

/// One upgrade line of the upgrade scan, from the upgrade's own detection.
/obj/item/robotanalyzer/proc/show_upgrade_line(mob/user, mob/living/silicon/robot/R, upgrade_type /*: path|text */, upgrade_name as text) as null
	var/obj/item/borg/upgrade/proto = robot_upgrade_prototype(upgrade_type)
	if(!proto)
		return
	if(proto.host_missing(R))
		user.show_message(span_blue("\t\t [capitalize(upgrade_name)]: [span_red(span_bold("ERROR"))]"))
		return
	user.show_message(span_blue("\t\t [capitalize(upgrade_name)]: [proto.is_installed(R) ? span_green("Installed") : span_red("Missing")]"))
