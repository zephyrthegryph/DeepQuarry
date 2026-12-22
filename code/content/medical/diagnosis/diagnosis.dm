// /datum/diagnosis: one structured report on a patient, as seen through a
// /datum/diagnostic_profile. Built by /datum/body/proc/diagnose(); every
// scanner, monitor, HUD and examine line renders one (renderers.dm).
//
// Readings the instrument can't take, or that the body plan has no system
// for, stay null. Renderers skip nulls.

/datum/diagnosis
	/// The profile the report was taken with.
	var/datum/diagnostic_profile/profile
	/// Patient name at scan time.
	var/patient_name as text|null
	/// DIAG_STATUS_*.
	var/status = DIAG_STATUS_ALIVE as text
	/// Overall DIAG_BAND_*.
	var/band = DIAG_BAND_NONE as text
	/// Feigned death was applied to this report.
	var/fake_death = FALSE as num
	/// world.time of death, when dead (or feigning it).
	var/time_of_death as num|null

	// --- Vitals (null = not measured / no such system) ---
	var/heart_rate as num|null
	/// list(systolic, diastolic)
	var/list/blood_pressure //: list(num)
	/// SpO2, 0..100
	var/oxygenation as num|null
	var/respiratory_rate as num|null
	/// RHYTHM_* cardiac rhythm.
	var/heart_rhythm as text|null
	/// Core temperature, °C.
	var/temperature as num|null
	/// "alert", "drowsy", "unresponsive" or "none".
	var/consciousness as text|null
	/// Blood volume, % of normal.
	var/blood_percent as num|null

	/// /datum/diagnosis_finding, most severe first. Lazy.
	var/list/findings //: list(/datum/diagnosis_finding)
	/// Handheld chemical readings captured at scan time.
	var/list/reagent_report //: list(text = text)
	/// Per-part integrity: list(list("name", "kind" = DIAG_PART_*, "band", "flags" = list(...), "implants" = list(...) or null)). Lazy.
	var/list/parts //: list(list(text = json))
	/// TREAT_* -> DIAG_BAND_* urgency, when the profile gives hints. Lazy.
	var/list/hints //: list(text = num)
	/// First aid indicated by triage, deduplicated by treatment tag.
	var/list/first_aid //: list(text)
	/// HIDE_* readings a drug in the patient's blood masks on this scan (null = none). Vitals honour all of them.
	var/list/masked //: list(text)
	/// The subset of `masked` that applies to findings, parts and hints: only an instrument profile (not the naked eye) is fooled.
	var/list/finding_masks //: list(text)

CAPABILITIES(/datum/diagnosis)
	owns_many(nameof(findings))


/datum/diagnosis/proc/add_finding(datum/diagnosis_finding/F) as /datum/diagnosis_finding
	for(var/datum/diagnosis_finding/existing as anything in findings)
		if(existing.name == F.name && existing.location == F.location)
			if(_band_rank(F.band) > _band_rank(existing.band))
				existing.band = F.band
			spent(F)
			return existing
	rel_add(src, nameof(findings), F)
	return F

/// Does this scan mask the reading `key` (HIDE_*)?
/datum/diagnosis/proc/hides(key as text) as num
	return !!(masked && (key in masked))

/// Findings of `kind` (DIAG_FINDING_*), or every finding.
/datum/diagnosis/proc/findings_of(kind = null as text) as /list /*returns: list(/datum/diagnosis_finding)*/
	. = list()
	for(var/datum/diagnosis_finding/F as anything in findings)
		if(!kind || F.kind == kind)
			. += F

/// Does the report name an affliction of `affliction_type` (or a subtype)?
/datum/diagnosis/proc/has_finding_for(affliction_type /*: path */) as num
	for(var/datum/diagnosis_finding/F as anything in findings)
		if(F.source_type && ispath(F.source_type, affliction_type))
			return TRUE
	return FALSE

/// Worst band among findings.
/datum/diagnosis/proc/worst_finding_band() as text
	. = DIAG_BAND_NONE
	for(var/datum/diagnosis_finding/F as anything in findings)
		if(_band_rank(F.band) > _band_rank(.))
			. = F.band

/// Sort findings most severe first (stable within a band).
/datum/diagnosis/proc/sort_findings() as null
	if(LAZYLEN(findings) < 2)
		return
	// In place (timsort is stable): the owned list keeps its members.
	sortTim(findings, GLOBAL_PROC_REF(cmp_diagnosis_finding_severity))

/// Most severe band first.
/proc/cmp_diagnosis_finding_severity(datum/diagnosis_finding/a, datum/diagnosis_finding/b) as num
	return _band_rank(b.band) - _band_rank(a.band)

/// One finding: a condition, a lesion, a wound or a sign (a presenting
/// symptom whose cause the instrument may not see).
/datum/diagnosis_finding
	var/name as text|null
	/// DIAG_FINDING_*.
	var/kind = DIAG_FINDING_CONDITION as text
	/// DIAG_BAND_*.
	var/band = DIAG_BAND_MINOR as text
	/// Part name, when the profile localizes. Empty = systemic / unknown.
	var/location = "" as text
	/// Clinical description, when the profile describes.
	var/description as text|null
	/// "new" / "worsening" / "improving" / "stable", when the profile trends.
	var/trend as text|null
	/// Advice line, when the profile gives hints.
	var/hint as text|null
	/// Affliction typepath behind the finding (null for plan findings).
	var/source_type //: path|null

/datum/diagnosis_finding/New(name as text, kind as text, band as text, location as text, source_type /*: path */)
	..()
	src.name = name
	if(kind)
		src.kind = kind
	if(band)
		src.band = band
	src.location = location || ""
	src.source_type = source_type
