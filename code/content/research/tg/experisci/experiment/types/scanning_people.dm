/// An experiment where you scan your fellow humans
/datum/experiment/scanning/people
	allowed_experimentors = list(/obj/item/experi_scanner)
	/// Number of people you need to scan
	var/required_count = 2 as num
	/// Does the scanned target need to have a mind?
	var/mind_required = FALSE as num
	/// How do we describe the people you need to scan?
	var/required_traits_desc = "" as text

/datum/experiment/scanning/people/New()
	required_atoms = list(/mob/living/carbon/human = required_count)
	return ..()

/datum/experiment/scanning/people/final_contributing_index_checks(datum/experiment_handler/experiment_handler, atom/target, typepath /*: path */, mob/user)
	. = ..()
	if(!.)
		return FALSE
	if(!ishuman(target))
		return FALSE
	return is_valid_scan_target(target, experiment_handler, user)

/// Checks that the passed mob is valid human to scan
/datum/experiment/scanning/people/proc/is_valid_scan_target(mob/living/carbon/human/check, datum/experiment_handler/experiment_handler, mob/user) as num
	SHOULD_CALL_PARENT(TRUE)
	if(!mind_required || !isnull(check.mind))
		return TRUE
	if(isliving(user))
		experiment_handler.announce_message("Subject is mindless!")
	return FALSE

/datum/experiment/scanning/people/serialize_progress_stage(atom/target /*: path /atom */, list/seen_instances /*: num|list(text)|list(path = num) */)
	return EXPERIMENT_PROG_INT("Scan unique individuals with [required_traits_desc].", \
		seen_instances.len, LAZYACCESS(required_atoms, target))
