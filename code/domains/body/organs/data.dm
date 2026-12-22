// Data written to each organ on creation for appearance and blood, this WAS originally done by sending the full dna datum.
// However sending the whole dna datum through Clone() is extremely expensive, and a memory leak if its a hardref instead.
/datum/organ_data
	/// A relation view (untyped on purpose: it names either the registered species prototype,
	/// which never dies, or a mob's private copy, which it drops when that copy is deleted).
	VAR_PRIVATE/species //: /datum/species|null
	// Species currently uses a cache system, if the species datum deletes, these are used as fallbacks for the last obtained state from the species datum
	// In the future, transforming species need to be refactored to not need this, as it's the only thing holding it back from proper isolation.

	// Species
	VAR_PRIVATE/list/cached_species_vars //: record(name = text, race_key = num|text, bodytype = text, icobase = /file, flags = num, appearance_flags = num, health_hud_intensity = num, color_mult = num, mob_size = num, flesh_colour = text, blood_colour = text, icodigi = /file)

	// Dna
	var/unique_enzymes as text|null
	var/b_type as text|null
	var/body_gender as num|null
	var/digitigrade as num|null
	var/list/skin_color //: list(num)
	var/list/hair_color //: list(num)

/datum/organ_data/proc/setup_from_dna(datum/dna/dna) as null
	SHOULD_NOT_OVERRIDE(TRUE)
	// Prosfab uses default dna to get vars, lets respect that still
	var/self_clear = FALSE
	if(!dna)
		dna = new()
		dna.ResetUI()
		self_clear = TRUE

	// Setup cached dna data, as storing the entire DNA cloned is horrifically laggy
	b_type = dna.b_type
	unique_enzymes = dna.unique_enzymes
	set_body_gender(dna.GetUIState(DNA_UI_GENDER))
	// RGB blocks are consecutive. Each organ owns its copies, including after a transplant.
	skin_color = dna.UI.Copy(DNA_UI_SKIN_R, DNA_UI_SKIN_B + 1)
	hair_color = dna.UI.Copy(DNA_UI_HAIR_R, DNA_UI_HAIR_B + 1)
	digitigrade = dna.digitigrade

	// Cleanup for synthfab default dna
	if(self_clear)
		spent(dna)

/datum/organ_data/proc/setup_from_species(datum/species/S) as null // This needs a full rework, but can't be done unless all of transformating species code is refactored
	SHOULD_NOT_OVERRIDE(TRUE)
	rel_set(src, nameof(species), S)

// All accessed vars need to be cached during read.
// Get data from species, if this fails use cached data
#define SETUP_SPECIES_CHECK(p, x) \
	var/datum/species/SP = species; \
	if (SP) { \
		LAZYSET(cached_species_vars, p, x); \
	} \
	return cached_species_vars?[p];

/datum/organ_data/proc/get_species_name() as text
	SHOULD_NOT_OVERRIDE(TRUE)
	SETUP_SPECIES_CHECK("name",SP.name)

/datum/organ_data/proc/get_species_race_key(owner /*: /mob/living/carbon/human */) as num|text
	SHOULD_NOT_OVERRIDE(TRUE)
	SETUP_SPECIES_CHECK("race_key",SP.get_race_key(owner))

/datum/organ_data/proc/get_species_bodytype(mob/living/carbon/human/H) as text
	SHOULD_NOT_OVERRIDE(TRUE)
	SETUP_SPECIES_CHECK("bodytype",SP.get_bodytype(H))

/datum/organ_data/proc/get_species_icobase(mob/living/carbon/human/H, get_deform as num) as file
	SHOULD_NOT_OVERRIDE(TRUE)
	SETUP_SPECIES_CHECK("icobase",SP.get_icobase(H,get_deform))

/datum/organ_data/proc/get_species_flags() as num
	SHOULD_NOT_OVERRIDE(TRUE)
	SETUP_SPECIES_CHECK("flags",SP.flags)

/datum/organ_data/proc/get_species_appearance_flags() as num
	SHOULD_NOT_OVERRIDE(TRUE)
	SETUP_SPECIES_CHECK("appearance_flags",SP.appearance_flags)

/datum/organ_data/proc/get_species_health_hud_intensity() as num
	SHOULD_NOT_OVERRIDE(TRUE)
	SETUP_SPECIES_CHECK("health_hud_intensity",SP.health_hud_intensity)

/datum/organ_data/proc/get_species_color_mult() as num
	SHOULD_NOT_OVERRIDE(TRUE)
	SETUP_SPECIES_CHECK("color_mult",SP.color_mult)

/datum/organ_data/proc/get_species_mob_size() as num
	SHOULD_NOT_OVERRIDE(TRUE)
	SETUP_SPECIES_CHECK("mob_size",SP.mob_size)

/datum/organ_data/proc/get_species_flesh_colour(owner /*: /mob/living/carbon/human */) as text
	SHOULD_NOT_OVERRIDE(TRUE)
	SETUP_SPECIES_CHECK("flesh_colour",SP.get_flesh_colour(owner) || "#C80000")

/datum/organ_data/proc/get_species_blood_colour(owner /*: /mob/living/carbon/human */) as text
	SHOULD_NOT_OVERRIDE(TRUE)
	SETUP_SPECIES_CHECK("blood_colour",SP.get_blood_colour(owner) || "#C80000")

/datum/organ_data/proc/get_species_icodigi() as file
	SHOULD_NOT_OVERRIDE(TRUE)
	SETUP_SPECIES_CHECK("icodigi",SP.icodigi)

#undef SETUP_SPECIES_CHECK

CAPABILITIES(/datum/organ_data)
	ref_one(nameof(species))
