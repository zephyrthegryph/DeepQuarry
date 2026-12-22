/datum/event/disease_outbreak
	var/datum/affliction/contagion/chosen_disease
	var/static/list/transmissable_symptoms = list() //: list(path)
	var/static/list/diseases_minor = list() //: list(path)
	var/static/list/diseases_moderate_major = list() //: list(path)

CAPABILITIES(/datum/event/disease_outbreak)
	owns_one(nameof(chosen_disease), /datum/affliction/contagion)

/datum/event/disease_outbreak/setup()
	if(isemptylist(diseases_minor) && isemptylist(diseases_moderate_major))
		populate_diseases()
	if(isemptylist(transmissable_symptoms))
		populate_symptoms()
	var/datum/affliction/contagion/virus /*: path /datum/affliction/contagion */
	if(prob(50))
		switch(severity)
			if(EVENT_LEVEL_MODERATE)
				virus = pick(diseases_minor)
			if(EVENT_LEVEL_MAJOR)
				virus = pick(diseases_moderate_major)
			else
				stack_trace("Disease Outbreak: Invalid Event Level [severity]. Expected: 1-2")
				virus = /datum/affliction/contagion/cold
		rel_set(src, nameof(chosen_disease), new virus)
	else
		if(severity == EVENT_LEVEL_MAJOR)
			rel_set(src, nameof(chosen_disease), create_virus(severity * pick(2,3))) //50% chance for a major disease instead of a moderate one
		else
			rel_set(src, nameof(chosen_disease), create_virus(severity * 2))

	chosen_disease.set_virus_modifiers(chosen_disease.virus_modifiers | CARRIER)

/datum/event/disease_outbreak/start()
	var/list/candidates /*: list(/mob/living/carbon/human) */ = list()
	for(var/mob/living/carbon/human/G in REGISTRY_MEMBERS(REGISTRY_HUMANS))
		if(G.mind && G.stat != DEAD && G.is_client_active(5) && !SSantag.player_is_antag(G.mind))
			var/area/A = get_area(G)
			if(!A)
				continue
			if(!(A.z in using_map.station_levels))
				continue
			if(A.flag_check(RAD_SHIELDED))
				continue
			if(isbelly(G.loc))
				continue
			if(G.species.virus_immune)
				continue
			candidates += G

	var/chosen_infect = rand(3, 5)

	while(chosen_infect)
		if(!isemptylist(candidates))
			var/mob/living/carbon/human/H = pick(candidates)
			H.force_contagion(chosen_disease)
			candidates -= H
		chosen_infect--

	if(!GLOB.archive_diseases[chosen_disease.GetDiseaseID()])
		// The event owns chosen_disease (deleted with it); the archive keeps its own copy.
		GLOB.archive_diseases[chosen_disease.GetDiseaseID()] = chosen_disease.Copy()

//Creates a virus with a harmful effect, guaranteed to be spreadable by contact or airborne
/datum/event/disease_outbreak/proc/create_virus(max_severity = 6 as num) as /datum/affliction/contagion/engineered
	var/datum/affliction/contagion/engineered/A = new /datum/affliction/contagion/engineered
	var/list/payload_symptoms /*: list(/datum/viral_trait) */ = A.GenerateSymptomsBySeverity(max_severity - 1, max_severity, 2) //Choose "Payload" symptoms
	own_clear(A, nameof(A.symptoms), OWN_DELETE)
	for(var/datum/viral_trait/payload_symptom as anything in payload_symptoms)
		rel_add(A, nameof(A.symptoms), payload_symptom)
	A.AssignProperties(A.GenerateProperties())
	var/list/symptoms_to_try /*: list(path) */ = transmissable_symptoms.Copy()
	while(length(symptoms_to_try))
		if(A.spread_text != "Blood")
			break
		if(length(A.symptoms) < VIRUS_SYMPTOM_LIMIT)	//Ensure the virus is spreadable by adding symptoms that boost transmission
			var/datum/viral_trait/TS = pick_n_take(symptoms_to_try)
			A.AddSymptom(new TS)
		else
			popleft(A.symptoms)	//We have a full symptom list but are still not transmittable. Try removing one of the "payloads"

		A.AssignProperties(A.GenerateProperties())
	A.set_name(pick(GLOB.alphabet_upper) + num2text(rand(1,9)) + pick(GLOB.alphabet_upper) + num2text(rand(1,9)) + pick("v", "V", "-" + num2text(GLOB.game_year), ""))
	A.Refresh()
	return A

/datum/event/disease_outbreak/proc/populate_diseases() as null
	for(var/candidate /*: path /datum/affliction/contagion */ in subtypesof(/datum/affliction/contagion))
		var/datum/affliction/contagion/CD = new candidate
		if(CD.disease_flags & CAN_NOT_POPULATE)
			continue
		switch(CD.danger)
			if(DISEASE_NONTHREAT, DISEASE_MINOR)
				diseases_minor += candidate
			if(DISEASE_MEDIUM, DISEASE_HARMFUL, DISEASE_DANGEROUS, DISEASE_BIOHAZARD)
				diseases_moderate_major += candidate

/datum/event/disease_outbreak/proc/populate_symptoms() as null
	for(var/candidate /*: path /datum/viral_trait */ in subtypesof(/datum/viral_trait))
		var/datum/viral_trait/CS /*: path /datum/viral_trait */ = candidate
		if(initial(CS.transmission) > 1)
			transmissable_symptoms += candidate

