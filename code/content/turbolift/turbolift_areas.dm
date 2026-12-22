// Used for creating the exchange areas.
/area/turbolift
	name = "Turbolift"
	base_turf = /turf/simulated/open
	requires_power = 0
	sound_env = SMALL_ENCLOSED

	var/lift_floor_label = null as text|null
	var/lift_floor_name = null as text|null
	var/lift_announce_str = "Ding!" as text
	var/arrival_sound = SFX_MACHINES_DING as text
	var/delay_time as num|null
