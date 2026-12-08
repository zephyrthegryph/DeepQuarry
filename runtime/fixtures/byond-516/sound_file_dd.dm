// Network lane 2 (runtime/docs/net-threads.md "Sounds"): `client << 'file.wav'` against `client << sound('file.wav')` on
// DreamDaemon (sound_file_dd.sh: loopback 17996, a synthetic client, the world ends itself).
world
	name = "RustyDream Sound File Probe"
	maxx = 3
	maxy = 3
	maxz = 1
	mob = /mob/sf
	New()
		..()
		OpenPort(17996)
		log << "SF world.New port=[port]"
		spawn(300)
			log << "# end"
			del(world)

client
	authenticate = 0

mob/sf
	Login()
		..()
		spawn(5)
			src << 'sound_probe.wav'
			src << sound('sound_probe.wav')
			world << 'sound_probe.wav'
			world << sound('sound_probe.wav')
			world.log << "SOUND|sent"
			sleep(10)
			world.log << "# end"
			del(world)
