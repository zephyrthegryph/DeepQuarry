
/proc/communications_blackout(silent = 1 as num) as null

	if(!silent)
		GLOB.command_announcement.Announce("Ionospheric anomalies detected. Temporary telecommunication failure imminent. Please contact you-BZZT", new_sound = ANNOUNCER_MSG_COMMSBLACKOUT)
	else // AIs will always know if there's a comm blackout, rogue AIs could then lie about comm blackouts in the future while they shutdown comms
		for(var/mob/living/silicon/ai/A in REGISTRY_MEMBERS(REGISTRY_PLAYERS))
			to_chat(A, span_boldwarning("<br>"))
			to_chat(A, span_boldwarning("Ionospheric anomalies detected. Temporary telecommunication failure imminent. Please contact you-BZZT"))
			to_chat(A, span_boldwarning("<br>"))
	for(var/obj/machinery/telecomms/T in REGISTRY_MEMBERS(REGISTRY_TELECOMMS))
		T.emp_act(EMP_HEAVY)
