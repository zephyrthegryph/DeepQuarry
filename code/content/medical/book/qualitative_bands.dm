// FluffStation Medical Reference — qualitative-band translators.
//
// Maps raw numeric tunables (progression rates, per-tick cure / worsen
// strengths, cascade chances, symptom-pool weights) onto short
// human-readable bands the book and other UI layers render verbatim.
// Also exposes the reagent-id -> display-name / description helpers,
// kept here because they're cross-cutting translators rather than
// book-specific.

/proc/describe_progression(rate as num) as text
	if(rate < -0.05)
		return "self-resolving"
	if(rate <= 0.05)
		return "stable until treated"
	if(rate < 1.0)
		return "slow progression"
	if(rate < 2.0)
		return "steady progression"
	return "rapid progression"

/proc/describe_cure_strength(per_tick as num) as text
	if(per_tick >= 1.0)
		return "strong"
	if(per_tick >= 0.4)
		return "moderate"
	return "mild"

/proc/describe_worsen_strength(per_tick as num) as text
	if(per_tick >= 1.0)
		return "severe aggravation"
	if(per_tick >= 0.4)
		return "moderate aggravation"
	return "mild aggravation"

/proc/describe_cascade_chance(pct as num) as text
	if(pct >= 70)
		return "very likely"
	if(pct >= 40)
		return "likely"
	if(pct >= 20)
		return "uncommon"
	return "rare"

/proc/describe_symptom_frequency(weight as num) as text
	if(weight >= 80)
		return "almost always present"
	if(weight >= 50)
		return "often present"
	if(weight >= 25)
		return "sometimes present"
	return "rarely present"

/proc/reagent_display_name(reagent_id as text) as text
	if(!SSchemistry.ready().chemical_reagents)
		return reagent_id
	var/datum/reagent/R = SSchemistry.ready().chemical_reagents[reagent_id]
	if(R?.name)
		return R.name
	return reagent_id

/proc/reagent_description(reagent_id) as text
	if(!SSchemistry.ready().chemical_reagents)
		return ""
	var/datum/reagent/R = SSchemistry.ready().chemical_reagents[reagent_id]
	return R?.description || ""

/// The band of a drug's organ-strain rate (DRUG_STRAIN_* in code/defines/content/drug_profile.dm).
/proc/describe_strain(rate as num) as text
	if(rate >= DRUG_STRAIN_HEAVY)
		return "heavy"
	if(rate >= DRUG_STRAIN_MODERATE)
		return "moderate"
	return "mild"

/// How a chem interaction changes one drug's treatment (`interferes_with` multiplier): verb and the resulting strength.
/proc/describe_interference(multiplier as num) as text
	if(multiplier <= 0)
		return "cancels"
	if(multiplier < 1)
		return "weakens"
	if(multiplier > 1)
		return "potentiates"
	return "does not change"

/// "40% strength" / "no effect" for an `interferes_with` multiplier.
/proc/describe_interference_strength(multiplier as num) as text
	if(multiplier <= 0)
		return "no effect"
	return "[round(multiplier * 100)]% strength"
