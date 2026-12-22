/obj/machinery/contraband_scanner
	name = "contraband scanner"
	gender = PLURAL
	icon = 'icons/obj/atm_fieldgen.dmi'
	icon_state = "arfg_off"
	desc = "A simple scanner that analyzes those who pass over it, and sounds an alarm if it detects any items that are programmed into its contraband list."
	anchored = TRUE
	opacity = FALSE
	density = FALSE
	use_power = USE_POWER_IDLE

	var/deep_scan = TRUE as num		//check more than just their hands/pockets?
	var/contraband_count = 0 as num	//how many items have we detected? only one actually needs to be found to set off the alarm
	var/area_lockdown 	= TRUE as num	//do we set off the fire alarm for our area when triggered?
	var/close_blastdoors 	= TRUE as num	//close all blast doors in the area when triggered?
	var/power_fields	= TRUE as num	//do we activate all ARFs when triggered? use w/ impassable fieldgens. requires area_lockdown = TRUE to do anything.

	COOLDOWN_DECLARE(trigger_cooldown)	//retrigger lockout, started with the cooldown below for sanity reasons
	var/cooldown		= 15 SECONDS as num	//minimum time between retriggers, so people can't spam trigger the scanner to be obnoxious
	var/auto_cancel		= TRUE as num	//automatically cancel alarm states after a delay? same duration as the cooldown for sanity
	var/trigger_message	=	"The contraband scanner has been tripped!" as text
	var/trigger_sound	=	SFX_MACHINES_AIRALARM as text	//sound that plays when we're set off

	var/static/list/contraband = list(/obj/item/melee,/obj/item/gun,/obj/item/material) //: list(path)

CAPABILITIES(/obj/machinery/contraband_scanner)
	configure(uses_power(channel = EQUIP, idle = 10, active = 250))

/obj/machinery/contraband_scanner/Crossed(mob/living/M as mob)
	if(M.is_incorporeal())
		return
	if(isliving(M))
		var/area/A = src.loc.loc
		if(COOLDOWN_TIMELEFT(src, trigger_cooldown))
			return
		for(var/obj/O in contents_of(M))
			if(is_type_in_list(O,contraband))
				contraband_count++
			if(deep_scan)
				for(var/obj/O2 in contents_of(O))	//one layer deep is fine for now I think
					if(is_type_in_list(O2,contraband))
						contraband_count++
		if(contraband_count && COOLDOWN_FINISHED(src, trigger_cooldown))
			visible_message(span_danger(trigger_message), chat_type = MESSAGE_TYPE_WARNING)
			playsound(src, trigger_sound, 25, 0, 4, volume_channel = VOLUME_CHANNEL_ALARMS)
			for(var/obj/machinery/contraband_scanner/CS in area_contents_of_type(A, /obj/machinery/contraband_scanner))
				COOLDOWN_START(CS, trigger_cooldown, CS.cooldown)	//set everyone's trigger time at once, to cut down on spam
				CS.contraband_count = 0		//clear all our contraband counts too
			if(area_lockdown)
				if(close_blastdoors)
					for(var/obj/machinery/door/blast/B in area_contents_of_type(A, /obj/machinery/door/blast))
						if(!B.density)
							B.close()
				if(power_fields)
					A.arfgs_activate()
				if(auto_cancel)
					after(src, cooldown, PROC_REF(auto_cancel_lockdown), with = list(A))

	..()

/obj/machinery/contraband_scanner/proc/auto_cancel_lockdown(area/A) as null
	if(close_blastdoors)
		for(var/obj/machinery/door/blast/B in area_contents_of_type(A, /obj/machinery/door/blast))
			if(B.density)
				B.open()
	if(power_fields)
		A.arfgs_deactivate()
