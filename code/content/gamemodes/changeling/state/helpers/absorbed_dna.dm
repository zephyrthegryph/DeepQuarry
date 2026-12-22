/datum/absorbed_dna
	var/name //: text|null
	var/speciesName //: text|null
	var/list/languages //: list(text)
	var/identifying_gender //: text|null
	var/list/flavour_texts //: list(text = text)
	var/list/genMods //: list(text|path)

/datum/absorbed_dna/var/datum/dna/dna

CAPABILITIES(/datum/absorbed_dna)
	owns_one(nameof(dna), /datum/dna)

/datum/absorbed_dna/New(newName as text, newDNA /*: /datum */, newSpecies as text, list/newLanguages /*: list(text) */, newIdentifying_Gender as text, list/newFlavour /*: list(text = text) */, list/newGenMods /*: list(text|path) */)
	..()
	name = newName
	rel_set(src, nameof(dna), newDNA)
	speciesName = newSpecies
	languages = newLanguages
	identifying_gender = newIdentifying_Gender
	flavour_texts = newFlavour ? newFlavour.Copy() : null
	genMods = newGenMods ? newGenMods.Copy() : null

