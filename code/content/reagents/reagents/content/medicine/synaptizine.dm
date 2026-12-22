/* Other medicine */

/datum/reagent/synaptizine
	treatment_tags = list(TREAT_NEURAL_REPAIR = 1.0)
	// Nerves made sensitive: pain is felt a third more strongly while it is in the blood.
	factors = alist(STAT_INCOMING_PAIN = 1.3)
	species_factors = alist(IS_DIONA = null)
	strains = alist(O_HEART = DRUG_STRAIN_MODERATE)
	name = REAGENT_SYNAPTIZINE
	id = REAGENT_ID_SYNAPTIZINE
	description = REAGENT_SYNAPTIZINE + " repairs nerve damage and shortens the time a patient is stunned or knocked down. It raises pain sensitivity, strains the heart and makes the patient jittery."
	taste_description = "bitterness"
	reagent_state = LIQUID
	dermal_absorption = 0.2
	color = "#99CCFF"
	metabolism = REM * 0.05
	mrate_static = TRUE
	overdose = REAGENTS_OVERDOSE
	scannable = SCANNABLE_BENEFICIAL
	supply_conversion_value = REFINERYEXPORT_VALUE_PROCESSED
	industrial_use = REFINERYEXPORT_REASON_DRUG

/datum/reagent/synaptizine
	immune_species_blood = SPECIES_TAG_BIT(IS_DIONA) // P2-S13
	species_strength = alist(IS_SLIME = 0.5)

/datum/reagent/synaptizine/affect_blood(mob/living/carbon/M, alien as num, removed as num)
	var/chem_effective = M.species.chem_strength_heal * species_mult(M)
	// Kept: a species-only, dose-gated regeneration burst.
	if(alien == IS_SLIME)
		if(dose >= 5) //Not effective in small doses, though it causes toxins at higher ones, it will make the regeneration for brute and burn more 'efficient' at the cost of more nutrition.
			// Species-specific dose-gated regeneration boost: mends directly.
			M.adjust_nutrition(removed * 2)
			M.mend(TREAT_TISSUE_REPAIR, 2 * removed)
			M.mend(TREAT_BURN_CARE, 1 * removed)
	M.status_adjust(STAT_DROWSY, -5)
	// Stun recovery: knockdowns wear off three times as fast while it is in the blood.
	M.status_adjust(STAT_PARALYZED, -3)
	M.status_adjust(STAT_STUNNED, -3)
	M.status_adjust(STAT_WEAKENED, -3)
	holder.remove_reagent(REAGENT_ID_MINDBREAKER, 5)
	M.status_adjust(STAT_HALLUCINATING, -10)
	M.injure(INJURY_TOXIN, 10 * removed * chem_effective, source = src) // It used to be incredibly deadly due to an oversight. Not anymore!
