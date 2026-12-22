// Plays a sound at its location every so often.
/obj/effect/map_effect/interval/sound_emitter
	name = "sound emitter"
	icon_state = "sound_emitter"
	// A sound or string is picked randomly each run.

	var/sound_volume = 50 as num // How loud the sound is. 0 is silent, and 100 is loudest. Please be reasonable with the volume.
	// Note that things like vacuum may affect the volume heard by other mobs.

	var/sound_frequency_variance = TRUE as num // If the sound will sound somewhat different each time.
	// If a specific frequency is desired, sound_frequency must also be set.

	var/sound_extra_range = 0 as num // Set to make sounds heard from farther away than normal.

	var/sound_fallout = 0 as num // Within the 'fallout distance', the sound stays at the same volume, otherwise it attenuates.
	// Higher numbers make the sound fade out more slowly with distance.

	var/sound_global = FALSE as num // If true, sounds will not be distorted due to the current area's 'sound environment'.
	// It DOES NOT make the sound have a constant volume or z-level wide range, despite the misleading name.

	var/sound_frequency = null /* Sets a specific custom frequency. sound_frequency_variance must be true as well. */ //: num|null
	// If sound_frequency is null, but sound_frequency_variance is true, a semi-random frequency will be chosen to the sound each time.

	var/sound_channel = 0 as num // BYOND allows a sound to play in 1 through 1024 sound channels.
	// 0 will have BYOND give it the lowest available channel, it is not recommended to change this without a good reason.

	var/sound_pressure_affected = TRUE as num // If false, people in low pressure or vacuum will hear the sound.

	var/sound_ignore_walls = TRUE as num // If false, walls will completely muffle the sound.

	var/sound_preference = null /* Player preference to check before playing this sound to them, if any. */ //: num|null

// List containing sound files or strings of sound groups.
TYPE_TABLE_DECLARE(/obj/effect/map_effect/interval/sound_emitter, sound_emitter_sounds, list(null)) //: list(path = list(/file|text|null))

/obj/effect/map_effect/interval/sound_emitter/trigger()
	playsound(
		src,
		pick(TYPE_TABLE_GET(src, sound_emitter_sounds)),
		sound_volume,
		sound_frequency_variance,
		sound_extra_range,
		sound_fallout,
		sound_global,
		sound_frequency,
		sound_channel,
		sound_pressure_affected,
		sound_ignore_walls,
		sound_preference
		)
	..()

/obj/effect/map_effect/interval/sound_emitter/thunder
	interval_lower_bound = 10 SECONDS
	interval_upper_bound = 15 SECONDS

TYPE_TABLE(/obj/effect/map_effect/interval/sound_emitter/thunder, sound_emitter_sounds, list(SFX_THUNDER))

/obj/effect/map_effect/interval/sound_emitter/geiger
	interval_lower_bound = 1 SECOND
	interval_upper_bound = 1 SECOND

TYPE_TABLE(/obj/effect/map_effect/interval/sound_emitter/geiger, sound_emitter_sounds, list('sound/items/geiger/low1.ogg', 'sound/items/geiger/low2.ogg', 'sound/items/geiger/low3.ogg', 'sound/items/geiger/low4.ogg'))

/obj/effect/map_effect/interval/sound_emitter/geiger/med

TYPE_TABLE(/obj/effect/map_effect/interval/sound_emitter/geiger/med, sound_emitter_sounds, list('sound/items/geiger/med1.ogg', 'sound/items/geiger/med2.ogg', 'sound/items/geiger/med3.ogg', 'sound/items/geiger/med4.ogg'))

/obj/effect/map_effect/interval/sound_emitter/geiger/high

TYPE_TABLE(/obj/effect/map_effect/interval/sound_emitter/geiger/high, sound_emitter_sounds, list('sound/items/geiger/high1.ogg', 'sound/items/geiger/high2.ogg', 'sound/items/geiger/high3.ogg', 'sound/items/geiger/high4.ogg'))

/obj/effect/map_effect/interval/sound_emitter/geiger/ext

TYPE_TABLE(/obj/effect/map_effect/interval/sound_emitter/geiger/ext, sound_emitter_sounds, list('sound/items/geiger/ext1.ogg', 'sound/items/geiger/ext2.ogg', 'sound/items/geiger/ext3.ogg', 'sound/items/geiger/ext4.ogg'))

/obj/effect/map_effect/interval/sound_emitter/punching
	interval_lower_bound = 5
	interval_upper_bound = 1 SECOND

TYPE_TABLE(/obj/effect/map_effect/interval/sound_emitter/punching, sound_emitter_sounds, list(SFX_PUNCH))

/obj/effect/map_effect/interval/sound_emitter/explosions
	interval_lower_bound = 5 SECONDS
	interval_upper_bound = 10 SECONDS

TYPE_TABLE(/obj/effect/map_effect/interval/sound_emitter/explosions, sound_emitter_sounds, list(SFX_EXPLOSION))

/obj/effect/map_effect/interval/sound_emitter/explosions/distant

TYPE_TABLE(/obj/effect/map_effect/interval/sound_emitter/explosions/distant, sound_emitter_sounds, list('sound/effects/explosionfar.ogg'))

/obj/effect/map_effect/interval/sound_emitter/ballistic_gunfight
	interval_lower_bound = 5
	interval_upper_bound = 2 SECONDS

TYPE_TABLE(/obj/effect/map_effect/interval/sound_emitter/ballistic_gunfight, sound_emitter_sounds, list( \
		'sound/weapons/gunshot1.ogg', \
		'sound/weapons/gunshot_deagle.ogg', \
		'sound/weapons/gunshot_generic_rifle.ogg', \
		'sound/weapons/gunshot_sniper.ogg', \
		'sound/weapons/gunshot_shotgun.ogg', \
		'sound/weapons/gunshot3.ogg', \
		'sound/weapons/gunshot_machinegun.ogg' \
		))

/obj/effect/map_effect/interval/sound_emitter/energy_gunfight
	interval_lower_bound = 5
	interval_upper_bound = 2 SECONDS


// I'm not sorry.

TYPE_TABLE(/obj/effect/map_effect/interval/sound_emitter/energy_gunfight, sound_emitter_sounds, list( \
		'sound/weapons/taser.ogg', \
		'sound/weapons/Laser.ogg', \
		'sound/weapons/eLuger.ogg', \
		'sound/weapons/laser3.ogg', \
		'sound/weapons/pulse.ogg', \
		'sound/weapons/gauss_shoot.ogg', \
		'sound/weapons/emitter.ogg' \
		))
/obj/effect/map_effect/interval/sound_emitter/clownsteps
	interval_lower_bound = 5
	interval_upper_bound = 1 SECOND

TYPE_TABLE(/obj/effect/map_effect/interval/sound_emitter/clownsteps, sound_emitter_sounds, list(SFX_CLOWNSTEP))

/obj/effect/map_effect/interval/sound_emitter/bikehorns
	interval_lower_bound = 5
	interval_upper_bound = 1 SECOND

TYPE_TABLE(/obj/effect/map_effect/interval/sound_emitter/bikehorns, sound_emitter_sounds, list('sound/items/bikehorn.ogg'))
