// Network lane 2 (runtime/docs/net-threads.md "Sounds"): the world a bworld test hears. The mob plays the one-sample WAV the
// DreamDaemon sound captures used, stops it, and plays it with a pan and at a position.
world
	name = "RustyDream Sound Route Probe"
	maxx = 3
	maxy = 3
	maxz = 1
	turf = /turf/sr
	mob = /mob/sr

client
	authenticate = 0

turf/sr

mob/sr
	Login()
		..()
		loc = locate(2, 2, 1)
		spawn(1)
			src << sound('sound_probe.wav', 1, 0, 7, 42)
			src << sound(null, channel = 7)
			var/sound/S = sound('sound_probe.wav')
			S.channel = 3
			S.pan = -50
			src << S
			var/sound/P = sound('sound_probe.wav')
			P.channel = 4
			P.x = 1
			P.y = -2
			P.z = 3
			src << P
			src << 'sound_probe.wav'
			world << 'sound_probe.wav'
			world.log << "SOUND|sent"
