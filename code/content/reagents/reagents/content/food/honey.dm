/datum/reagent/nutriment/honey
	name = REAGENT_HONEY
	id = REAGENT_ID_HONEY
	description = "A golden yellow syrup, loaded with sugary sweetness."
	taste_description = "sweetness"
	nutriment_factor = 10
	color = "#FFFF00"
	cup_prefix = REAGENT_ID_HONEY

/datum/reagent/nutriment/honey/affect_ingest(mob/living/carbon/M, alien as num, removed as num)
	..()

	var/effective_dose = felt_dose()

	sugar_sedation(M, effective_dose)
