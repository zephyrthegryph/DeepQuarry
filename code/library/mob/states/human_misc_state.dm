// human_misc: lazy owned state of /mob/living/carbon/human (storage contract, doc/rewrite/storage_contract.md). It does not exist until the first write;
// read a field with STATE_GET(M, human_misc, field), write with STATE_SET(M, human_misc, field, value), end it with human_misc_clear(M).

/datum/human_misc_state
	var/can_defib = 1 as num
	var/changeling_locked //: num|null
	var/chemical_darksight = 0 as num
	var/damage_multiplier = 1 as num
	var/environment_steady = FALSE as num
	var/gender_change_cooldown = 0 as num
	var/health_doll_key //: text|null
	var/heartbeat = 0 as num
	var/markings_len = 0 as num
	/// /mob/living/carbon/human
	var/nutrition_drained_at = 0 as num
	var/nutrition_hidden = FALSE as num
	/// / The ckey this body originally belonged to (lazy state field original_player; null for a custom sleeve).
	var/original_player //: num|text|null
	/// / Should affect how mob sprite is drawn, but currently doesn't (lazy state field pale, default 0).
	var/pale = 0 as num
	var/resleeve_lock //: num|null
	/// / A voice forced on the speaker (a symptom); unset for nearly everyone.
	var/special_voice = "" as text
	var/speech_sound_enabled = TRUE as num
	var/spit_name //: text|null
	var/spit_projectile //: path|null
	var/list/body_writing //: list(text = text)
	var/list/disability_motor_tics //: list(text)

/mob/living/carbon/human
	var/datum/human_misc_state/human_misc
