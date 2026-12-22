/mob/living/silicon
	var/register_alarms = 1 as num
	var/datum/tgui_module/alarm_monitor/all/robot/alarm_monitor
	var/datum/tgui_module/atmos_control/robot/atmos_control
	var/datum/tgui_module/crew_manifest/robot/crew_manifest
	var/datum/tgui_module/crew_monitor/robot/crew_monitor
	var/datum/tgui_module/law_manager/robot/law_manager
	var/datum/tgui_module/power_monitor/robot/power_monitor
	var/datum/tgui_module/rcon/robot/rcon

/mob/living/silicon
	var/list/silicon_subsystems = list( /* ALLOW(instance_list): c: shared per type by per_type(..., per_type_own) in the type's CAPABILITIES block, so instances share one list */ //: list(/proc)
		/mob/living/silicon/proc/subsystem_alarm_monitor,
		/mob/living/silicon/proc/subsystem_crew_manifest,
		/mob/living/silicon/proc/subsystem_law_manager
	)

/mob/living/silicon/ai
	silicon_subsystems = list(
		/mob/living/silicon/proc/subsystem_alarm_monitor,
		/mob/living/silicon/proc/subsystem_atmos_control,
		/mob/living/silicon/proc/subsystem_crew_manifest,
		/mob/living/silicon/proc/subsystem_crew_monitor,
		/mob/living/silicon/proc/subsystem_law_manager,
		/mob/living/silicon/proc/subsystem_power_monitor,
		/mob/living/silicon/proc/subsystem_rcon
	)

/mob/living/silicon/robot/syndicate
	register_alarms = 0
	silicon_subsystems = list(/mob/living/silicon/proc/subsystem_law_manager)
	idcard_type = /obj/item/card/id/syndicate

// A silicon's subsystems are declared (owns_one(starts =) in its CAPABILITIES, silicon.dm): a decoy has none.

/********************
*	Alarm Monitor	*
********************/
/mob/living/silicon/proc/subsystem_alarm_monitor() as null

	alarm_monitor.tgui_interact(src)

/// The "show alerts" link of a silicon's own chat (the op is declared on /mob, code/modules/mob/mob_defines.dm).
/mob/living/silicon/proc/topic_showalerts(datum/act/op/A) as null
	subsystem_alarm_monitor()

/********************
*	Atmos Control	*
********************/
/mob/living/silicon/proc/subsystem_atmos_control() as null

	atmos_control.tgui_interact(src)

/********************
*	Crew Manifest	*
********************/
/mob/living/silicon/proc/subsystem_crew_manifest() as null

	crew_manifest.tgui_interact(src)

/********************
*	Crew Monitor	*
********************/
/mob/living/silicon/proc/subsystem_crew_monitor() as null

	crew_monitor.tgui_interact(src)

/****************
*	Law Manager	*
****************/
/mob/living/silicon/proc/subsystem_law_manager() as null

	law_manager.tgui_interact(src)

/********************
*	Power Monitor	*
********************/
/mob/living/silicon/proc/subsystem_power_monitor() as null

	power_monitor.tgui_interact(src)

/************
*	RCON	*
************/
/mob/living/silicon/proc/subsystem_rcon() as null

	rcon.tgui_interact(src)

/mob/living/silicon/robot
	var/datum/tgui_module/robot_ui_decals/decal_control


