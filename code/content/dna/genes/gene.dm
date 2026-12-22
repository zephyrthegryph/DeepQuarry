LIFECYCLE_KEEP_UNLESS_FORCED(/datum/gene)
/datum/gene // Traitgenes Removed /dna/ from path... WHY WAS THIS A SUBTYPE OF DNA!? It's taking a huge struct and making 50 of them at startup, growing with every new var and list stuffed in /datum/dna - Willbird
	// Display name
	var/name="BASE GENE" as text

	// Probably won't get used but why the fuck not
	var/desc="Oh god who knows what this does." as text

	// Set in initialize()!
	//  What gene activates this?
	var/block=0 as num

	// Any of a number of GENE_ flags.
	var/flags=0 as num

/**
* Is the gene active in this mob's DNA?
*/
/datum/gene/proc/is_active(mob/M) as num
	return (name in STATE_GET(M, mob_misc, active_genes))

/// Records that this gene is switched on (or off) in `M`: the names of a mob's switched-on genes are its lazy state field active_genes.
/datum/gene/proc/mark_active(mob/M, active as num) as null
	var/list/names = STATE_GET(M, mob_misc, active_genes)
	if(active)
		if(!names)
			names = list()
			STATE_SET(M, mob_misc, active_genes, names)
		names |= name
		return
	if(!names)
		return
	names -= name
	if(!length(names))
		STATE_SET(M, mob_misc, active_genes, null)

// Return 1 if we can activate.
// HANDLE MUTCHK_FORCED HERE!
/datum/gene/proc/can_activate(mob/M, mut_flags) as num
	return 0

// Called when the gene activates.  Do your magic here.
/datum/gene/proc/activate(mob/M, connected /*: /obj/machinery/dna_scannernew */, mut_flags as num) as null
	return

/**
* Called when the gene deactivates.  Undo your magic here.
* Only called when the block is deactivated.
*/
/datum/gene/proc/deactivate(mob/M, connected /*: /obj/machinery/dna_scannernew */, mut_flags as num) as null
	return

/////////////////////
// TRAIT GENES
//
// Activate traits with a message when enabled
// IMPORTANT - in 99% of situations you should NOT need to edit gene code when adding a new traitgene. Genes only handle the on/off state of traits, traits control the changes and behaviors!
// Just keep pretending genecode doesn't exist and you should be fine. Traitgenes were made with that in mind, and are not intended to be something you need to edit every time you add a traitgene.
// Traitgenes only require that your trait has both an apply() and unapply() if it does anything like adding verbs. Otherwise, you don't even need to add trait exceptions. traitgenes handle it automatically.
// You probably shouldn't mark traits as traitgenes if they are custom species only, species locked, or species banned traits however... - Willbird
/////////////////////

/datum/gene/trait
	desc="Gene linked to a trait."
	var/datum/trait/linked_trait = null // Internal use, do not assign.
	var/list/conflict_traits /* Lazy. Cache known traits that don't work with this one, instead of doing it all at once, or EVERY time we do a mutation check */ //: list(path)


// Use these when displaying info to players
/datum/gene/trait/proc/get_name() as text
	if(linked_trait)
		return linked_trait.name
	return name

/datum/gene/trait/proc/get_desc() as text
	if(linked_trait)
		return linked_trait.desc
	return desc

/datum/gene/trait/can_activate(mob/M,mut_flags)
	return TRUE // We don't do probability checks for trait genes, due to the spiderweb of logic they are with conflicting genes. Check has_conflicts() for how conflicting traits are handled.

/**
 * Behold the CONFLICT-O-TRON. Checks for trait conflicts the same way code\modules\client\preference_setup\vore\07_traits.dm does,
 * and then caches the results. Cause traits can't change conflicts mid-round. Unless that changes someday, god help us all if so.
 * You do not need to add any unique exceptions here, check trait code instead if you want to handle conflicts and forced exceptions.
 * They already handle it. This just uses the same system. - Willbird
 *
 * quick_scan = FALSE, will do a deep conflict check. Checking every trait in the list, and not just failing out at the first one that conflicts.
 *
 * Recommended way to write has_conflict calls:
 * ```
 * has_conflict(traits_to_check = list(trait_path))
 * ```
 */
/datum/gene/trait/proc/has_conflict(list/traits_to_check /*: list(path /datum/trait = /datum/trait) */, quick_scan = TRUE as num) as num
	var/has_conflict = FALSE
	var/path = linked_trait.type
	for(var/P in traits_to_check)
		// don't get triggered by self
		if(P == path)
			continue

		// Quickscan time
		if(quick_scan)
			if(P in conflict_traits)
				return TRUE
			continue

		// check trait if not. CONFLICT-O-TRON ENGAGE
		if(check_trait_conflict(linked_trait, GLOB.all_traits[P]))
			LAZYOR(conflict_traits, P)
			has_conflict = TRUE
			continue

	return has_conflict

/datum/gene/trait/activate(mob/M, connected /*: /obj/machinery/dna_scannernew */, mut_flags as num)
	if(linked_trait && ishuman(M))
		var/mob/living/carbon/human/H = M
		if(H.species) // Lets avoid runtime assertions
			// Add trait
			if(linked_trait.type in H.species.traits)
				return
			// Mutate the mob's own copy, never the shared species prototype.
			var/datum/species/S = rel_private(H, nameof(H.species))
			linked_trait.apply(S, H, S.traits[linked_trait.type])
			S.traits.Add(linked_trait.type)
			if(!(linked_trait.type in H.dna.species_traits)) // Set species traits too
				LAZYADD(H.dna.species_traits, linked_trait.type)
			// message player with change
			if(!(mut_flags & MUTCHK_HIDEMSG))
				linked_trait.send_message( H, TRUE)

/datum/gene/trait/deactivate(mob/M, connected /*: /obj/machinery/dna_scannernew */, mut_flags as num)
	if(linked_trait && ishuman(M))
		var/mob/living/carbon/human/H = M
		if(H.species) // Lets avoid runtime assertions
			// Remove trait
			if(!(linked_trait.type in H.species.traits))
				return
			// Mutate the mob's own copy, never the shared species prototype.
			var/datum/species/S = rel_private(H, nameof(H.species))
			linked_trait.unapply(S, H, S.traits[linked_trait.type])
			linked_trait.remove(S) // Does nothing, but may as well call it because it exists and has a place now
			S.traits.Remove(linked_trait.type)
			if(linked_trait.type in H.dna.species_traits) // Clear species traits too
				LAZYREMOVE(H.dna.species_traits, linked_trait.type)
			// message player with change
			if(!(mut_flags & MUTCHK_HIDEMSG))
				linked_trait.send_message( H, FALSE)
