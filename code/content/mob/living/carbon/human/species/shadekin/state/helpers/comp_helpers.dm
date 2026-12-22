///Returns the shadekin state datum of the given mob (null if not shadekin)
/mob/living/proc/get_shadekin_state() as /datum/shadekin
	return shadekin

///Handles the shadekin's HUD updates.
/datum/shadekin/proc/update_shadekin_hud() as null
	var/turf/T = get_turf(owner)
	if(hud_of(owner)?.shadekin_display)
		var/l_icon = 0
		var/e_icon = 0

		hud_of(owner)?.shadekin_display?.invisibility = INVISIBILITY_NONE
		if(T)
			var/brightness = T.get_lumcount() //Brightness in 0.0 to 1.0
			var/darkness = 1-brightness //Invert
			switch(darkness)
				if(0.80 to 1.00)
					l_icon = 0
				if(0.60 to 0.80)
					l_icon = 1
				if(0.40 to 0.60)
					l_icon = 2
				if(0.20 to 0.40)
					l_icon = 3
				if(0.00 to 0.20)
					l_icon = 4

		switch(shadekin_get_energy())
			if(0 to 24)
				e_icon = 0
			if(25 to 49)
				e_icon = 1
			if(50 to 74)
				e_icon = 2
			if(75 to 99)
				e_icon = 3
			if(100 to INFINITY)
				e_icon = 4

		hud_of(owner)?.shadekin_display?.icon_state = "shadekin-[l_icon]-[e_icon]"
	return

///For simplekin or those that have a pre-defined eye color
/datum/shadekin/proc/set_eye_energy() as null
	if(!eye_color_influences_energy)
		return
	switch(eye_color)
		//Blue has constant, steady (slow) regen and ignores darkness.
		if(BLUE_EYES)
			set_light_and_darkness(0.75,0.75)
			nutrition_conversion_scaling = 0.5
		if(RED_EYES)
			set_light_and_darkness(-0.5,0.5)
			nutrition_conversion_scaling = 2
		if(PURPLE_EYES)
			set_light_and_darkness(-0.5,1)
			nutrition_conversion_scaling = 1
		if(YELLOW_EYES)
			set_light_and_darkness(-2,3)
			nutrition_conversion_scaling = 0.5
		if(GREEN_EYES)
			set_light_and_darkness(0.125,2)
			nutrition_conversion_scaling = 0.5
		if(ORANGE_EYES)
			set_light_and_darkness(-0.25,0.75)
			nutrition_conversion_scaling = 1.5

///Sets our eye color.
/datum/shadekin/proc/set_shadekin_eyecolor() as num
	if(!ishuman(owner))
		return eye_color //revert to default if we're not a human

	var/mob/living/carbon/human/H = owner
	var/eyecolor_rgb = H.looks.eyes_color

	var/list/hsv_color /*: list(num) */ = rgb2num(eyecolor_rgb, COLORSPACE_HSV)
	var/eyecolor_hue = hsv_color[1]
	var/eyecolor_sat = hsv_color[2]
	var/eyecolor_val = hsv_color[3]

	//First, clamp the saturation/value to prevent black/grey/white eyes
	if(eyecolor_sat < 10)
		eyecolor_sat = 10
	if(eyecolor_val < 40)
		eyecolor_val = 40

	eyecolor_rgb = rgb(eyecolor_hue, eyecolor_sat, eyecolor_val, space=COLORSPACE_HSV)

	var/list/rgb_color /*: list(num) */ = rgb2num(eyecolor_rgb)
	H.looks.set_eyes_color(rgb(rgb_color[1], rgb_color[2], rgb_color[3]))

	//Now determine what color we fall into.
	switch(eyecolor_hue)
		if(0 to 20)
			eye_color = RED_EYES
		if(21 to 50)
			eye_color = ORANGE_EYES
		if(51 to 70)
			eye_color = YELLOW_EYES
		if(71 to 160)
			eye_color = GREEN_EYES
		if(161 to 260)
			eye_color = BLUE_EYES
		if(261 to 340)
			eye_color = PURPLE_EYES
		if(341 to 360)
			eye_color = RED_EYES
	return eye_color

//wait, it's all light?
///Allows setting the light and darkness gain.
///@Args: light_gain, dark_gain
/datum/shadekin/proc/set_light_and_darkness(light_gain as num, dark_gain as num) as null
	if(light_gain)
		energy_light = light_gain
	if(dark_gain)
		energy_dark = dark_gain


//ENERGY HELPERS

/// Returns the shadekin's current energy.
/// Returns max_energy if dark_energy_infinite is set to TRUE.
/datum/shadekin/proc/shadekin_get_energy() as num
	if(dark_energy_infinite)
		return max_dark_energy
	return dark_energy

/// Returns the shadekin's maximum energy.
/datum/shadekin/proc/shadekin_get_max_energy() as num
	return max_dark_energy

///Sets the shadekin's energy TO the given value.
/datum/shadekin/proc/shadekin_set_energy(new_energy as num) as null
	if(!isnum(new_energy))
		return
	set_dark_energy(CLAMP(new_energy, 0, max_dark_energy))

///Sets the shadekin's maximum energy.
/datum/shadekin/proc/shadekin_set_max_energy(new_max_energy) as null
	if(!isnum(new_max_energy))
		return //No.
	set_max_dark_energy(new_max_energy)

///Adjusts the shadekin's energy by the given amount.
/datum/shadekin/proc/shadekin_adjust_energy(amount as num) as null
	if(!isnum(amount))
		return //No
	shadekin_set_energy(dark_energy + amount)

/datum/shadekin/proc/handle_nutrition_conversion(current_gains as num) as num
	if(!nutrition_energy_conversion)
		return current_gains
	if(shadekin_get_energy() == 100 && current_gains > 0)
		owner.adjust_nutrition(current_gains * 5 * nutrition_conversion_scaling)
		return current_gains

	if(shadekin_get_energy() < 50 && nutrition_of(owner) > 500)
		owner.adjust_nutrition(-(nutrition_conversion_scaling * 50))
		current_gains += nutrition_conversion_scaling
	return current_gains

/datum/shadekin/proc/attack_dephase(turf/T = null, atom/dephaser) as num
	// no assigned dephase-target, just use our own
	if(!T)
		T = get_turf(owner)

	if(!in_phase || doing_phase)
		return FALSE

	// make sure it's possible to be dephased (and we're in phase)
	if(!T || !T.CanPass(owner,T))
		return FALSE


	log_admin("[key_name_admin(owner)] was stunned out of phase at [T.x],[T.y],[T.z] by [dephaser.name], last touched by [dephaser.forensic_data?.get_lastprint()].")
	message_admins("[key_name_admin(owner)] was stunned out of phase at [T.x],[T.y],[T.z] by [dephaser.name], last touched by [dephaser.forensic_data?.get_lastprint()]. (<A href='byond://?_src_=holder;[HREF_TOKEN_PLACEHOLDER];adminplayerobservecoodjump=1;X=[T.x];Y=[T.y];Z=[T.z]'>JMP</a>)", 1)
	// start the dephase
	owner.phase_in(T, src)
	shadekin_adjust_energy(-20) // loss of energy for the interception
	// apply a little extra stun for good measure
	owner.status_at_least(STAT_WEAKENED, 3)

/mob/living/carbon/human/is_incorporeal()
	var/datum/shadekin/SK = get_shadekin_state()
	if(SK && SK.in_phase) //Shadekin
		return TRUE
	return ..()

///Proc that takes in special considerations, such as 'no abilities in VR' and the such
///Returns TRUE if we try to do something forbidden
/datum/shadekin/proc/special_considerations(allow_vr) as num
	if(!allow_vr && istype(get_area(owner), /area/vr))
		to_chat(owner, span_danger("The VR systems cannot comprehend this power! This is useless to you!"), type = MESSAGE_TYPE_WARNING)
		return TRUE
	return FALSE

///Gets late-load preferences for the shadekin datum. Used when it is applied post-spawn (manual add).
/datum/shadekin/proc/lateload_pref_data() as null
	if(owner.client)
		set_flicker_color(owner.read_preference(/datum/preference/color/living/flicker_color))
		set_flicker_time(num_or_null(owner.read_preference(/datum/preference/numeric/living/flicker_time)))
		set_flicker_break_chance(num_or_null(owner.read_preference(/datum/preference/numeric/living/flicker_break_chance)))
		set_flicker_distance(num_or_null(owner.read_preference(/datum/preference/numeric/living/flicker_distance)))
		set_no_retreat(num_or_null(owner.read_preference(/datum/preference/toggle/living/dark_retreat_toggle)))
		set_nutrition_energy_conversion(num_or_null(owner.read_preference(/datum/preference/toggle/living/shadekin_nutrition_conversion)))
		set_hide_voice_in_phase(owner.read_preference(/datum/preference/toggle/living/shadekin_hide_voice_in_phase))
