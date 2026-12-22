// Engine-declared interfaces for downstream presentation and native delivery.

/// Establish the stateless framework interfaces at boot, after globals are available.
/// Getters remain safe for earlier callers and retain any provider they already created.
/proc/engine_prepare_interfaces() as null
	materialization_host()
	native_watch_provider()
	transfer_feedback_provider()
	time_scheduler_factory()
	operation_compatibility()
	transfer_outputs()
	input_compatibility()
	containment_slot_factory()
	state_construction()
	state_registry_adapter()
	property_environment()

/datum/time_scheduler/proc/drain_presentation() as num
	return TRUE

/// Whether the presentation lane takes a larger share of the pass now (the boot's first draws, before anyone is in the map). Content answers.
/datum/time_scheduler/proc/presentation_boosted() as num
	return FALSE

/datum/native_watch/proc/bind_native() as num
	return 0

/datum/native_watch/proc/unbind_native(handle) as null
	return

LIFECYCLE_KEEP_UNLESS_FORCED(/datum/native_watch_provider)
/datum/native_watch_provider

GLOBAL_DATUM(native_watch_provider, /datum/native_watch_provider)

/proc/native_watch_provider() as /datum/native_watch_provider
	if(!GLOB.native_watch_provider)
		GLOB.native_watch_provider = new /datum/native_watch_provider
	return GLOB.native_watch_provider

/datum/native_watch_provider/proc/lookup(handle) as /datum
	return null

/atom/movable/proc/place_starting_occupant(atom/holder) as num
	return FALSE

LIFECYCLE_KEEP_UNLESS_FORCED(/datum/transfer_feedback_provider)
/datum/transfer_feedback_provider

GLOBAL_DATUM(transfer_feedback_provider, /datum/transfer_feedback_provider)

/proc/transfer_feedback_provider() as /datum/transfer_feedback_provider
	if(!GLOB.transfer_feedback_provider)
		GLOB.transfer_feedback_provider = new /datum/transfer_feedback_provider
	return GLOB.transfer_feedback_provider

/datum/transfer_feedback_provider/proc/send(mob/actor, datum/holder, datum/item, reason as text, raw = FALSE as num) as null
	return
