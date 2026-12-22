// Raw measurements are shared by diagnosis reports and single-purpose instruments.
// Keep jitter at the handheld readout boundary. Never jitter an absent signal.
/proc/_jitter(amount as num) as num
	return (rand() * 2 - 1) * amount

/datum/body/proc/reads_flat() as num
	return owner.is_dead() || (owner.status_flags & FAKEDEATH)

/datum/body/proc/pulse_band() as num
	var/rate = measured_pulse()
	if(!rate)
		return PULSE_NONE
	if(rate < 60)
		return PULSE_SLOW
	if(rate <= 90)
		return PULSE_NORM
	if(rate <= 120)
		return PULSE_FAST
	return rate >= 150 ? PULSE_THREADY : PULSE_2FAST

/datum/body/proc/measured_pulse(flat = reads_flat() as num) as num|null
	var/rate = heart_rate()
	if(isnull(rate))
		return null
	var/mob/living/carbon/human/H = owner
	if(flat || (istype(H) && !H.has_cardiac_output()))
		return 0
	return round(rate)

/datum/body/proc/measured_pressure(flat = reads_flat() as num) as /list /*returns: list(num)*/
	var/list/bp /*: list(num) */ = blood_pressure()
	if(!bp)
		return null
	if(!measured_pulse(flat))
		return list(0, 0)
	return list(round(bp[1]), round(bp[2]))

/datum/body/proc/measured_saturation(flat = reads_flat() as num) as num|null
	var/sat = oxygenation()
	if(isnull(sat))
		return null
	return flat ? 0 : round(sat)

/datum/body/proc/measured_breaths(flat = reads_flat() as num) as num|null
	var/rate = respiratory_rate()
	if(isnull(rate))
		return null
	var/mob/living/carbon/human/H = owner
	if(flat || (istype(H) && (H.breath_blocked() || H.losebreath() > 0) && !is_supported(STAT_RESP_DRIVE)))
		return 0
	return round(rate)

/datum/body/proc/measured_temperature(masked as num) as num
	var/mob/living/carbon/human/H = owner
	var/kelvin = masked ? (istype(H) ? H.normal_body_temperature() : BODYTEMP_NORMAL) : owner.body_temperature()
	return round((kelvin - T0C) * 10) / 10

/mob/living/carbon/human/proc/get_temperature_reading_c() as num
	return body.measured_temperature(reading_hidden(HIDE_FEVER))

/mob/living/carbon/human/proc/get_pulse_reading_bpm() as num
	var/rate = body.measured_pulse()
	return rate ? max(1, round(rate + _jitter(3))) : rate

/mob/living/carbon/human/proc/get_bp_reading() as /list /*returns: list(num)*/
	var/list/bp /*: list(num) */ = body.measured_pressure()
	return bp && bp[1] ? bp : null

/mob/living/carbon/human/proc/get_o2_sat_reading() as num
	return body.measured_saturation()

/mob/living/carbon/human/proc/get_respiratory_rate() as num
	return body.measured_breaths()

/// Use the measured rate even when oxygen reserves are still normal.
/datum/body/proc/breathing_quality() as text
	var/rate = measured_breaths()
	if(!rate)
		return "none"
	var/saturation = measured_saturation()
	if(!isnull(saturation) && saturation < 85)
		return "erratic"
	if(rate > 20)
		return "rapid"
	if(rate < 10)
		return "slow"
	return !isnull(saturation) && saturation < 93 ? "shallow" : "normal"

/mob/living/carbon/human/proc/medical_temperature_band(kelvin as num) as num
	if(kelvin < medical_cold_limit())
		if(kelvin < species.cold_level_3)
			return -3
		return kelvin < species.cold_level_2 ? -2 : -1
	if(kelvin > medical_heat_limit())
		if(kelvin > species.heat_level_3)
			return 3
		return kelvin > species.heat_level_2 ? 2 : 1
	return 0
