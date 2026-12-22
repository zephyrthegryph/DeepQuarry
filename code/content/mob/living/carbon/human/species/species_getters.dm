/datum/species/proc/get_valid_shapeshifter_forms(mob/living/carbon/human/H) as /list /*returns: list(text)*/
	return list()

/datum/species/proc/get_additional_examine_text(mob/living/carbon/human/H) as text
	return

/datum/species/proc/get_tail(mob/living/carbon/human/H) as text
	return tail

/datum/species/proc/get_tail_animation(mob/living/carbon/human/H) as /icon
	return tail_animation

/datum/species/proc/get_tail_hair(mob/living/carbon/human/H) as text
	return tail_hair

/datum/species/proc/get_blood_mask(mob/living/carbon/human/H) as /icon
	return blood_mask

/datum/species/proc/get_damage_overlays(mob/living/carbon/human/H) as /icon
	return damage_overlays

/datum/species/proc/get_damage_mask(mob/living/carbon/human/H) as /icon
	return damage_mask

/datum/species/proc/get_examine_name(mob/living/carbon/human/H) as text
	return name

/datum/species/proc/get_icobase(mob/living/carbon/human/H, get_deform as num) as file
	if(base_species == name) //We don't have a custom base_species? Return the normal icobase.
		return (get_deform ? deform : icobase)
	else
		var/datum/species/S = GLOB.all_species[base_species]
		if(S) //So species can have multiple iconbases.
			return S.get_icobase(H, get_deform)
	//fallback
	return (get_deform ? deform : icobase)

/datum/species/proc/get_station_variant() as text
	return name

/datum/species/proc/get_race_key(mob/living/carbon/human/H) as num|text
	return race_key

/datum/species/proc/get_bodytype(mob/living/carbon/human/H) as text
	return name

/datum/species/proc/get_knockout_message(mob/living/carbon/human/H) as text
	return ((H && HAS_SYNTHETIC_BIOLOGY(H)) ? "encounters a hardware fault and suddenly reboots!" : knockout_message)

/datum/species/proc/get_death_message(mob/living/carbon/human/H) as text
	if(CONFIG_GET(flag/show_human_death_message))
		return ((H && HAS_SYNTHETIC_BIOLOGY(H)) ? "gives one shrill beep before falling lifeless." : death_message)
	else
		return DEATHGASP_NO_MESSAGE

/datum/species/proc/get_ssd(mob/living/carbon/human/H) as text
	if(H)
		if(H.looksSynthetic())
			return "flashing a 'system offline' light"
		else if(!H.ai_brain)
			return show_ssd
		else
			return

/datum/species/proc/get_blood_colour(mob/living/carbon/human/H) as text
	if(H)
		var/datum/robolimb/company = H.robolimb_model()
		if(company)
			return company.blood_color
		else
			return blood_color

/datum/species/proc/get_blood_name(mob/living/carbon/human/H) as text
	if(H)
		var/datum/robolimb/company = H.robolimb_model()
		if(company)
			return company.blood_name
		else
			return blood_name

/datum/species/proc/get_virus_immune(mob/living/carbon/human/H) as num
	return ((H && HAS_SYNTHETIC_BIOLOGY(H)) ? 1 : virus_immune)

/datum/species/proc/get_flesh_colour(mob/living/carbon/human/H) as text
	return ((H && HAS_SYNTHETIC_BIOLOGY(H)) ? SYNTH_FLESH_COLOUR : flesh_color)

/datum/species/proc/get_environment_discomfort(mob/living/carbon/human/H, msg_type as num|text) as num

	var/discomfort_message
	if(msg_type == ENVIRONMENT_COMFORT_MARKER_COLD && length(cold_discomfort_strings) /*&& !covered*/)
		discomfort_message = pick(cold_discomfort_strings)
	else if(msg_type == ENVIRONMENT_COMFORT_MARKER_HOT && length(heat_discomfort_strings) /*&& covered*/)
		discomfort_message = pick(heat_discomfort_strings)

	if(discomfort_message && prob(5))
		to_chat(H, span_danger(discomfort_message), type = MESSAGE_TYPE_WARNING)
	return !!discomfort_message

/datum/species/proc/get_random_name(gender as text) as text
	if(!name_language)
		if(gender == FEMALE)
			return capitalize(pick(GLOB.first_names_female)) + " " + capitalize(pick(GLOB.last_names))
		else if(gender == MALE)
			return capitalize(pick(GLOB.first_names_male)) + " " + capitalize(pick(GLOB.last_names))
		else
			return capitalize(prob(50) ? pick(GLOB.first_names_male) : pick(GLOB.first_names_female)) + " " + capitalize(pick(GLOB.last_names))

	var/datum/language/species_language = GLOB.all_languages[name_language]
	if(!species_language)
		species_language = GLOB.all_languages[default_language]
	if(!species_language)
		return "unknown"
	return species_language.get_random_name(gender)

/datum/species/proc/get_vision_flags(mob/living/carbon/human/H) as num
	return vision_flags

/datum/species/proc/get_wing_hair(mob/living/carbon/human/H) as text //I have no idea what this is even used for other than teshari, but putting it in just in case.
	return wing_hair //Since the tail has it.
/datum/species/proc/get_wing(mob/living/carbon/human/H) as text
		return wing
/datum/species/proc/get_wing_animation(mob/living/carbon/human/H) as text
	return wing_animation

/datum/species/proc/get_perfect_belly_air_type(mob/living/carbon/human/H) /*returns: path*/
	if(ideal_air_type)
		return ideal_air_type						//Whatever we want
	else
		return /datum/gas_mixture/belly_air 		//Default

/// P2-S5: this species, or the species whose body shape it wears (custom species), is micro-carried.
/datum/species/proc/is_micro_carry(mob/living/carbon/human/H) as num
	if(micro_carry)
		return TRUE
	var/datum/species/shape = GLOB.all_species[get_bodytype(H)]
	return shape && shape != src && shape.micro_carry

/// P2-S5: the nutrition alert icon style for this human: synthetic bodies use the synth icons,
/// everyone else their species' (or trait's) hunger_alert_style.
/mob/living/carbon/human/proc/hunger_alert_style() as num
	if(HAS_SYNTHETIC_BIOLOGY(src))
		return HUNGER_ALERT_SYNTH
	return species?.hunger_alert_style || HUNGER_ALERT_ORGANIC

// Native acceptance dependency hook follows the final bodytype getter.
/datum/species/proc/acceptance_bodytype_reads(mob/living/carbon/human/H, list/seen /*: list(text|path) */ = null) as /list /*returns: list(tuple(/datum, text))*/
	return list(list(src, nameof(name)))
