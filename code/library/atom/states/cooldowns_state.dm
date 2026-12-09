// cooldowns: lazy state of /atom (storage contract, doc/rewrite/storage_contract.md): a row of an engine table keyed by the holder's slot, no var on the holder.
// Each field is an END time (a cooldown: world.time + duration) or a START point on a clock (a stamp), 0 while never set. Read with STATE_PEEK(A, cooldowns, field),
// write with STATE_SET(A, cooldowns, field, value); a cooldown is ready while the field is below world.time, a stamp's age is TIME_NOW(clock, A) - field.

/datum/cooldowns_state
	parent_type = /datum/lazy_state
	/// The fields of one holder's row.
	var/breath_sound_cooldown = 0 as num
	var/chew_cooldown = 0 as num
	/// when the climb op in flight began
	var/climb_started = 0 as num
	var/cpr_time = 0 as num
	var/disarm_cooldown = 0 as num
	var/fear_sound_cooldown = 0 as num
	var/hud_full_refresh_at = 0 as num
	/// the last scheduled breath on the mob's own (bio) clock, so a breathing step woken from sleep breathes when one is due
	var/last_breath_at = 0 as num
	/// when a mover last bumped this one (doors rate-limit their bump-open by it)
	var/last_bumped = 0 as num
	/// when the client last moved this mob, for movement smoothing
	var/last_move_time = 0 as num
	var/last_special = 0 as num
	var/next_click = 0 as num
	var/next_emote = 0 as num
	var/next_emote_refresh = 0 as num
	var/next_move = 0 as num
	var/next_play_vent = 0 as num
	var/next_preyloop = 0 as num
	var/next_sonar_ping = 0 as num
	var/push_lying_cooldown = 0 as num
	var/resist_cooldown = 0 as num
	var/slip_protect = 0 as num
	var/spit_cooldown = 0 as num
	var/taste_cooldown = 0 as num
	var/taste_repeat_cooldown = 0 as num
	var/venom_milking_cd = 0 as num
	var/xylophone = 0 as num
