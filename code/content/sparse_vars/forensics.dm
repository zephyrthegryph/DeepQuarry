// Forensics-related per-atom state:
//   - forensic_was_bloodied  (FALSE/TRUE)  -- has this been bloodied
//   - forensic_blood_color   (color str)   -- color of blood it produces / is stained with
//   - forensic_data          (datum ref)   -- forensics crime datum (fingerprints, etc.),
//                                             the owned /atom/var/forensic_data (_atom.dm)
//   - forensic_fluorescent   (0/1/2)       -- UV-light state
//
// Plain saved vars on /atom: an unset var costs an instance nothing (BYOND
// stores only vars that differ from the type default), and set ones save with
// the atom's delta. blood_color has per-type defaults (synth/various species
// blood colors) in a type-default GLOB; the var is the per-instance override.

GLOBAL_LIST_INIT(blood_color_by_type, list( //: list(path = text|null)
	// Default for /atom is null. The robolimb file's per-subtype overrides
	// (robolimbs_*.dm) populate this list at world-init via the registration
	// hook below. Add explicit defaults here only for non-instance-overrideable
	// types if needed.
))

/atom
	var/forensic_was_bloodied as num|null
	/// Per-instance blood color, or null for the per-type default.
	var/forensic_blood_color as text|null
	var/forensic_fluorescent as num|null

/// Tracked: a drawn thing that shows its blood (a clothing item's stain) redraws when these change; the set_* helpers below are the writers.

// ---- Helpers (global procs to avoid /atom proc-table bloat) ----

/proc/get_was_bloodied(atom/a) as num
	return a.forensic_was_bloodied

/proc/assign_was_bloodied(atom/a, v as num) as null
	a.set_forensic_was_bloodied(v)

GLOBAL_LIST_EMPTY(_blood_color_resolved) //: list(path = text|null)

/proc/get_blood_color(atom/a) as text
	READS_FROM(a)
	if(a.forensic_blood_color != null)
		return a.forensic_blood_color
	return _resolve_typed_default(a.type, GLOB.blood_color_by_type, GLOB._blood_color_resolved, null)

/proc/assign_blood_color(atom/a, color as text) as null
	a.set_forensic_blood_color(color)

/proc/get_forensic_data(atom/a) as /datum/forensics_crime
	return a.forensic_data

/proc/assign_forensic_data(atom/a, datum/forensics_crime/fd) as null
	rel_set(a, nameof(/atom::forensic_data), fd)

/proc/get_fluorescent(atom/a) as num
	return a.forensic_fluorescent

/proc/assign_fluorescent(atom/a, v as num) as null
	a.set_forensic_fluorescent(v)

CAPABILITIES_PART(/atom, forensics)
	owns_one(nameof(forensic_data), /datum/forensics_crime)
