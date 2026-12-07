// Network lane 2 scene probe 2 (runtime/docs/net-threads.md): reference slots and generations (objects made and deleted in
// view), a turf changed in view, an overlay, a screen object, a client image, contents (not on the map), a sound and a stat
// panel line. Like net_scene_probe: everything happens from DM, the world opens its own port and ends itself.
#define SCENE_PORT 17991

world
	name = "RustyDream Net Scene Probe 2"
	maxx = 20
	maxy = 20
	maxz = 1
	view = 3
	turf = /turf/scene
	mob = /mob/scene

	New()
		..()
		OpenPort(SCENE_PORT)
		log << "SCENE world.New port=[port]"
		spawn(600)
			log << "SCENE cap: no client finished the scene"
			log << "# end"
			del(world)

client
	authenticate = 0

turf/scene
	name = "scene turf"

turf/scene/other
	name = "other turf"

obj/thing
	name = "thing"

obj/screen_thing
	name = "screen thing"
	screen_loc = "1,1"

mob/scene
	name = "scene mob"

/proc/scene_log(t)
	world.log << "SCENE [world.time] [t]"

mob/scene/Login()
	..()
	loc = locate(5, 5, 1)
	src << "SCENE login"
	spawn(10) run_scene()

mob/scene/Stat()
	stat("scene", "value")

mob/scene/proc/run_scene()
	var/obj/thing/A = new(locate(x + 1, y, z))
	A.name = "A"
	scene_log("A made")
	sleep(5)
	var/obj/thing/B = new(locate(x - 1, y, z))
	B.name = "B"
	scene_log("B made")
	sleep(5)
	del(A)
	scene_log("A deleted")
	sleep(5)
	var/obj/thing/C = new(locate(x, y + 1, z))
	C.name = "C"
	scene_log("C made")
	sleep(5)
	var/obj/thing/D = new(src)
	D.name = "D in contents"
	scene_log("D made in contents")
	sleep(5)
	var/turf/T = locate(x + 1, y + 1, z)
	T.name = "renamed turf"
	scene_log("turf renamed")
	sleep(5)
	new /turf/scene/other(locate(x - 1, y - 1, z))
	scene_log("turf replaced")
	sleep(5)
	C.overlays += B
	scene_log("overlay added")
	sleep(5)
	var/obj/screen_thing/S = new
	client.screen += S
	scene_log("screen added")
	sleep(5)
	var/image/I = image(null, C)
	I.name = "an image"
	client.images += I
	scene_log("image added")
	sleep(5)
	src << sound(null, channel = 3)
	scene_log("sound stop sent")
	sleep(5)
	B.loc = locate(x + 4, y, z)
	scene_log("B moved to the edge of the sent region")
	sleep(5)
	B.loc = locate(x + 7, y, z)
	scene_log("B moved out of the sent region")
	sleep(5)
	del(B)
	del(C)
	scene_log("B C deleted")
	sleep(5)
	scene_log("done")
	sleep(10)
	world.log << "# end"
	del(world)
