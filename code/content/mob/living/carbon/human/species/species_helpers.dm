GLOBAL_ALIST_EMPTY(stored_shock_by_ref) //: alist(num|text = num)

/mob/living/proc/apply_stored_shock_to(mob/living/target) as null
	if(GLOB.stored_shock_by_ref[handle_of(src)])
		target.electrocute_act(GLOB.stored_shock_by_ref[handle_of(src)]*0.9, src)
		GLOB.stored_shock_by_ref[handle_of(src)] = 0
