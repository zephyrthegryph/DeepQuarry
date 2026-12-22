// Symptom library: speech presentations. Same conventions as the rest of the library (observable.dm): message tables per subtype, one symptom per stanza.

/// The patient's words run together while the condition runs: every tick keeps a little slurring on them.
/datum/affliction_symptom/slurred_speech
	exam_zone = O_MOUTH
	name = "slurred speech"
	category = "Observable"
	clinical_description = "Words run together and consonants blur; the patient is hard to understand."
	examine_line = "slurred speech"
	audiences = SYMPTOM_AUDIENCE_PATIENT | SYMPTOM_AUDIENCE_PUBLIC | SYMPTOM_AUDIENCE_SCANNER
	scanner_phrase = "slurred speech"


/datum/affliction_symptom/slurred_speech/tick(mob/living/M, datum/affliction/source)
	. = ..()
	if(!M || !source)
		return
	M.status_at_least(STAT_SLURRING, 10)
