// Diagnosis renderers. Every device renders the same /datum/diagnosis; the
// profile it was taken with already decided what is in it.
//
//   render_chat()      HTML for chat (analyzers, cyborg analyzer, admin scan)
//                      and printouts
//   report_data()      list for the TGUI (body scanner, operating computer,
//                      kiosk, sleepers); matches tgui/.../common/Diagnosis.tsx
//   examine_lines()    short lines for examine text
//   hud_status()       "dead" / "critical" / "ill" / "healthy" for HUD icons
//   sensor_status()    coarse suit-sensor status for the crew monitor

/// Human-readable label for a treatment mechanism.
/proc/treatment_tag_label(tag as text) as text
	var/static/list/labels /*: list(text = text) */ = list(
		TREAT_HEMOSTATIC = "hemostatic (stop bleeding)",
		TREAT_TISSUE_REPAIR = "soft-tissue repair",
		TREAT_BONE_REPAIR = "bone repair",
		TREAT_BURN_CARE = "burn care",
		TREAT_ANTIMICROBIAL = "antimicrobial",
		TREAT_ANTITOXIN = "antitoxin",
		TREAT_OXYGENATION = "oxygenation",
		TREAT_NEURAL_REPAIR = "neural repair",
		TREAT_CARDIAC = "cardiac repair",
		TREAT_RESPIRATORY = "respiratory repair",
		TREAT_HEPATORENAL = "hepatorenal repair",
		TREAT_OCULAR = "ocular repair",
		TREAT_ANTIRADIATION = "anti-radiation",
		TREAT_GENETIC_REPAIR = "genetic repair",
		TREAT_THERMOREGULATION = "thermoregulation",
		TREAT_BLOOD_RESTORE = "blood restoration",
		TREAT_CIRCULATORY = "circulatory support",
		TREAT_ANALGESIC = "analgesia",
		TREAT_STIMULANT = "stimulant",
		TREAT_PLATING_REPAIR = "plating repair",
		TREAT_WIRING_REPAIR = "wiring repair",
		TREAT_SYSTEM_RESTORE = "system restore",
		TREAT_COOLANT = "coolant",
		TREAT_CALIBRATION = "recalibration",
		TREAT_SURGICAL_REPAIR = "surgical repair",
		TREAT_RESECTION = "surgical resection",
		TREAT_AIRWAY = "airway management",
		TREAT_DECOMPRESSION = "chest decompression",
		TREAT_DEFIBRILLATION = "defibrillation",
		TREAT_CHEST_COMPRESSION = "chest compressions",
		TREAT_VASOPRESSOR = "vasopressor",
		TREAT_DIGESTIVE = "digestive repair",
		TREAT_ANTIEMETIC = "antiemetic",
		TREAT_HYDRATION = "rehydration",
		TREAT_ANTICONVULSANT = "anticonvulsant",
		TREAT_OPIOID_ANTAGONIST = "opioid antagonist",
		TREAT_BURN_DEEP = "deep burn care",
		TREAT_ANTIEDEMA = "anti-edema",
		TREAT_SOULMEND = "soul mending",
	)
	return labels[tag] || tag

/proc/_diag_band_span(band as text, text as text) as text
	switch(band)
		if(DIAG_BAND_CRITICAL)
			return span_danger(span_bold(text))
		if(DIAG_BAND_SEVERE)
			return span_danger(text)
		if(DIAG_BAND_MODERATE)
			return span_warning(text)
	return span_notice(text)


// --- Chat ------------------------------------------------------------------------

/datum/diagnosis/proc/render_chat() as text
	// Retain the structured clinical report for instruments with detailed views.
	var/brief = istype(profile, /datum/diagnostic_profile/health_analyzer) || istype(profile, /datum/diagnostic_profile/robot_analyzer) || istype(profile, /datum/diagnostic_profile/nanite)
	var/list/lines = list()
	var/status_text
	switch(status)
		if(DIAG_STATUS_DEAD)
			status_text = span_danger("deceased")
		if(DIAG_STATUS_CRITICAL)
			status_text = span_danger("critical")
		else
			status_text = _diag_band_span(band, band == DIAG_BAND_NONE ? "stable" : "[band] distress")
	lines += span_notice("[capitalize(profile.name)] results for [patient_name]: [status_text]")
	var/vitals_text = render_vitals_text()
	if(vitals_text)
		lines += span_notice(vitals_text)
	if(time_of_death && status == DIAG_STATUS_DEAD)
		lines += span_notice("Time of death: [worldtime2stationtime(time_of_death)]")
	var/summary_count = length(lines)
	for(var/datum/diagnosis_finding/F as anything in findings)
		var/text = capitalize(F.name)
		if(F.location)
			text += " ([F.location])"
		if(F.kind != DIAG_FINDING_SIGN)
			text += " - [F.band]"
		if(F.trend)
			text += ", [F.trend]"
		lines += _diag_band_span(F.band, text)
		if(!brief && F.description)
			lines += span_italics(span_notice("&emsp;[F.description]"))
		if(!brief && F.hint)
			lines += span_notice("&emsp;[F.hint]")
	for(var/list/part in parts)
		if(part["band"] == DIAG_BAND_NONE && !length(part["flags"]))
			continue
		var/list/flags = part["flags"]
		lines += _diag_band_span(part["band"], "[capitalize(part["name"])]: [part["band"]][length(flags) ? " \[[flags.Join(", ")]\]" : ""]")
	if(length(reagent_report))
		lines += reagent_report
	if(length(lines) == summary_count && status == DIAG_STATUS_ALIVE && band == DIAG_BAND_NONE && !LAZYLEN(hints))
		lines += span_notice("No abnormalities detected on this scan.")
	if(!brief && LAZYLEN(hints))
		var/list/wanted /*: list(text) */ = list()
		for(var/tag in hints)
			wanted += "[treatment_tag_label(tag)] ([hints[tag]])"
		lines += span_notice("Responds to: [wanted.Join(", ")].")
	return lines.Join("<br>")

/// What an ECG readout calls a RHYTHM_*.
/proc/heart_rhythm_label(rhythm as text) as text
	switch(rhythm)
		if(RHYTHM_SINUS)
			return "normal sinus rhythm"
		if(RHYTHM_POST_ARREST)
			return "sinus rhythm (post-arrest)"
		if(RHYTHM_TACHY)
			return "irregular tachycardia"
		if(RHYTHM_VFIB)
			return "ventricular fibrillation - SHOCKABLE"
		if(RHYTHM_ASYSTOLE)
			return "asystole - not shockable"
	return "unknown"

/// One line of vitals, or null when nothing was measured.
/datum/diagnosis/proc/render_vitals_text() as text
	var/list/readings /*: list(text) */ = list()
	if(!isnull(heart_rate))
		readings += "HR [heart_rate] bpm"
	if(blood_pressure)
		readings += "BP [blood_pressure[1]]/[blood_pressure[2]]"
	if(!isnull(oxygenation))
		readings += "SpO2 [oxygenation]%"
	if(!isnull(respiratory_rate))
		readings += "RR [respiratory_rate]/min"
	if(heart_rhythm)
		readings += "rhythm: [heart_rhythm_label(heart_rhythm)]"
	if(!isnull(temperature))
		readings += "T [temperature]&deg;C"
	if(consciousness)
		readings += "consciousness: [consciousness]"
	if(!isnull(blood_percent))
		readings += "blood volume [blood_percent]%"
	return length(readings) ? readings.Join(" | ") : null


// --- TGUI ------------------------------------------------------------------------

UI_SCHEMA(diagnosis_report, row(status = enum(list("alive", "critical", "dead")), band = enum(list("uninjured", "minor", "moderate", "severe", "critical")), vitals = row(heartRate = nullable(num()), bloodPressure = nullable(list_of(num())), oxygenation = nullable(num()), respiratoryRate = nullable(num()), heartRhythm = nullable(enum(list("sinus", "post_arrest", "tachy", "vfib", "asystole"))), temperature = nullable(num()), consciousness = nullable(schema_text()), bloodPercent = nullable(num())), findings = list_of(row(name = schema_text(), kind = enum(list("condition", "sign", "lesion", "wound")), band = enum(list("uninjured", "minor", "moderate", "severe", "critical")), location = schema_text(), description = nullable(schema_text()), trend = nullable(enum(list("new", "worsening", "improving", "stable"))), hint = nullable(schema_text()))), parts = list_of(row(name = schema_text(), kind = nullable(enum(list("external", "internal"))), band = enum(list("uninjured", "minor", "moderate", "severe", "critical")), flags = list_of(schema_text()), implants = nullable(list_of(schema_text())))), hints = list_of(row(tag = schema_text(), label = schema_text(), band = enum(list("uninjured", "minor", "moderate", "severe", "critical"))))))

/datum/diagnosis/proc/report_data() as /list /*returns: list(text = json)*/
	var/list/finding_data /*: list(list(text = text)) */ = list()
	for(var/datum/diagnosis_finding/F as anything in findings)
		finding_data += list(list(
			"name" = F.name,
			"kind" = F.kind,
			"band" = F.band,
			"location" = F.location,
			"description" = F.description,
			"trend" = F.trend,
			"hint" = F.hint,
		))
	var/list/part_data = list()
	for(var/list/P as anything in parts) // every key the shape names, so a part a producer wrote short still reads whole
		part_data += list(list("name" = P["name"], "kind" = P["kind"], "band" = P["band"], "flags" = P["flags"] || list(), "implants" = P["implants"]))
	var/list/hint_data /*: list(list(text = null|num|text)) */ = list()
	for(var/tag in hints)
		hint_data += list(list("tag" = tag, "label" = treatment_tag_label(tag), "band" = hints[tag]))
	return list(
		"status" = status,
		"band" = band,
		"vitals" = list(
			"heartRate" = heart_rate,
			"bloodPressure" = blood_pressure,
			"oxygenation" = oxygenation,
			"respiratoryRate" = respiratory_rate,
			"heartRhythm" = heart_rhythm,
			"temperature" = temperature,
			"consciousness" = consciousness,
			"bloodPercent" = blood_percent,
		),
		"findings" = finding_data,
		"parts" = part_data,
		"hints" = hint_data,
	)


// --- Examine ---------------------------------------------------------------------

/// Lines for examine text: what the naked eye sees (visible wounds and signs).
/datum/diagnosis/proc/examine_lines() as /list /*returns: list(text)*/
	. = list()
	for(var/datum/diagnosis_finding/F as anything in findings)
		if(F.kind == DIAG_FINDING_SIGN)
			. += F.name


// --- HUD / sensors -------------------------------------------------------------------

/// Medical HUD status: "dead", "critical", "ill" or "healthy".
/datum/diagnosis/proc/hud_status() as text
	switch(status)
		if(DIAG_STATUS_DEAD)
			return "dead"
		if(DIAG_STATUS_CRITICAL)
			return "critical"
	return _band_rank(band) >= _band_rank(DIAG_BAND_SEVERE) ? "ill" : "healthy"

/// Coarse suit-sensor status from vitality and criticality alone.
/proc/sensor_status(mob/living/L) as text
	if(L.is_dead())
		return DIAG_STATUS_DEAD
	if(L.is_critical())
		return DIAG_STATUS_CRITICAL
	return qualitative_vitality_band(L.vitality())

/// Examine lines for a machine chassis (cyborgs, AI cores): what the naked eye
/// sees of its structural and thermal load.
/proc/machine_examine_lines(mob/living/L) as /list /*returns: list(text)*/
	. = list()
	var/datum/diagnosis/D = L.diagnose(/datum/diagnostic_profile/glance)
	var/dent = DIAG_BAND_NONE
	var/char = DIAG_BAND_NONE
	for(var/datum/diagnosis_finding/F as anything in D?.findings)
		if(ispath(F.source_type, /datum/affliction/load/trauma) && _band_rank(F.band) > _band_rank(dent))
			dent = F.band
		else if(ispath(F.source_type, /datum/affliction/load/burn) && _band_rank(F.band) > _band_rank(char))
			char = F.band
	spent(D, L)
	if(dent != DIAG_BAND_NONE)
		. += _band_rank(dent) >= _band_rank(DIAG_BAND_SEVERE) ? span_boldwarning("It looks severely dented!") : span_warning("It looks slightly dented.")
	if(char != DIAG_BAND_NONE)
		. += _band_rank(char) >= _band_rank(DIAG_BAND_SEVERE) ? span_boldwarning("It looks severely burnt and heat-warped!") : span_warning("It looks slightly charred.")
