// living_misc: lazy owned state of /mob/living (storage contract, doc/rewrite/storage_contract.md). It does not exist until the first write;
// read a field with STATE_GET(M, living_misc, field), write with STATE_SET(M, living_misc, field, value), end it with living_misc_clear(M).

/datum/living_misc_state
	/// /mob/living
	var/adminbus_eat_minerals = FALSE as num
	/// / The selection marker a mob shows the admins who picked it in buildmode, made the first time one does.
	var/image/buildmode_selected_image
	var/churn_count = 0 as num
	var/composition_reagent_quantity
	var/custom_link
	var/holder_default
	/// / The z-level whose presence lists this low-priority mob (lazy state field life_z; unset: none).
	var/life_z = 0 as num
	var/mute_entry = FALSE as num
	var/photosynthesis_boost = 0 as num
	var/pickup_active = TRUE as num
	var/revival_in_progress = FALSE as num
	var/skin_reagent
	var/summoned
	var/tf_form_holds_key = FALSE as num
	var/tod
	var/touch_reaction_flags
	var/trash_catching = FALSE as num
	var/list/faction_affiliations
	var/list/injury_trace
	var/list/pipes_shown
	var/list/temp_languages

/mob/living
	var/datum/living_misc_state/living_misc
