// FluffStation preferences + loadout rewrite (commit fd3e36a673). Bay preference_setup framework deleted; /datum/gear loadout catalog relocated from code/modules/client/preference_setup/loadout/ to code/datums/gear/.
// Bracketed at file-header rather than per-hunk because the
// edits are mechanical and span the whole file; the commit SHA
// is the source of truth for per-line diff context.

/datum/gear/utility/implant
	display_name = "implant, neural assistance web"
	description = "A complex web implanted into the subject, medically in order to compensate for neurological disease."
	path = /obj/item/implant/neural
	slot = "implant"
	exploitable = 1
	sort_category = "Cyberware"
	cost = 1

/datum/gear/utility/implant/tracking
	display_name = "implant, tracking"
	description = "A simple tracking implant, designed to constantly report the subject's location. Usually implanted into those considered a security or flight risk, or for the purposes of restraining orders."
	path = /obj/item/implant/tracking/weak
	cost = 0

/datum/gear/utility/implant/generic
	display_name = "implant, generic, primary"
	description = "An implant with no obvious purpose."
	path = /obj/item/implant
	cost = 0

/datum/gear/utility/implant/generic/second
	display_name = "implant, generic, secondary"

/datum/gear/utility/implant/generic/third
	display_name = "implant, generic, tertiary"

/datum/gear/utility/implant/generic/New()
	..()
	rel_add(src, nameof(gear_tweaks), new /datum/gear_tweak/implant_location)

/datum/gear/utility/implant/eal
	display_name = "vocal synthesizer, EAL"
	description = "A surgically implanted vocal synthesizer which allows the owner to speak EAL, if they know it."
	path = /obj/item/implant/language/eal
	cost = 2
	exploitable = 0

/datum/gear/utility/implant/skrellian
	display_name = "vocal synthesizer, Skrellian"
	description = "A surgically implanted vocal synthesizer which allows the owner to speak Common Skrellian, if they know it."
	path = /obj/item/implant/language/skrellian
	cost = 2
	exploitable = 0
