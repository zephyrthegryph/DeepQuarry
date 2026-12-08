// Network lane 2 mouse target probe (runtime/docs/net-threads.md "Mouse"): which atom DreamDaemon resolves a mouse command's
// header target (kind byte, u32 payload) to. A synthetic client connects once per probe and sends one Click whose params
// value names the probe ("k<kind>p<payload>"); every atom logs the Click it receives with its own ref. The world opens its
// own port (PROBE_PORT) and ends itself.
#define PROBE_PORT 17991

world
	name = "RustyDream Mouse Target Probe"
	maxx = 5
	maxy = 5
	maxz = 1
	view = 2
	turf = /turf/mt
	area = /area/mt
	mob = /mob/mt

	New()
		..()
		OpenPort(PROBE_PORT)
		new /obj/mt/a(locate(2, 3, 1))
		new /obj/mt/b(locate(4, 3, 1))
		new /mob/mt/npc(locate(3, 4, 1))
		log << "MT world.New port=[port]"
		spawn(1200)
			log << "# end"
			del(world)

	Topic(T)
		if(T == "end")
			spawn(1)
				log << "# end"
				del(world)
			return "ok"

client
	authenticate = 0
	New()
		. = ..()
		var/obj/mt/hud/H = new
		screen += H
	Click(object, location, control, params)
		world.log << "CLIENT_CLICK|[describe_args(args)]"
		if(params == "end")
			world.log << "# end"
			del(world)
		..()
	DblClick(object, location, control, params)
		world.log << "CLIENT_DBLCLICK|[describe_args(args)]"
		..()
	MouseDown(object, location, control, params)
		world.log << "CLIENT_MOUSEDOWN|[describe_args(args)]"
		..()
	MouseUp(object, location, control, params)
		world.log << "CLIENT_MOUSEUP|[describe_args(args)]"
		..()
	MouseDrop(src_object, over_object, src_location, over_location, src_control, over_control, params)
		world.log << "CLIENT_MOUSEDROP|[describe_args(args)]"
		..()
	MouseDrag(src_object, over_object, src_location, over_location, src_control, over_control, params)
		world.log << "CLIENT_MOUSEDRAG|[describe_args(args)]"
		..()
	MouseEntered(object, location, control, params)
		world.log << "CLIENT_MOUSEENTERED|[describe_args(args)]"
		..()
	MouseExited(object, location, control, params)
		world.log << "CLIENT_MOUSEEXITED|[describe_args(args)]"
		..()
	MouseMove(object, location, control, params)
		world.log << "CLIENT_MOUSEMOVE|[describe_args(args)]"
		..()
	MouseWheel(object, delta_x, delta_y, location, control, params)
		world.log << "CLIENT_MOUSEWHEEL|[describe_args(args)]"
		..()

proc/describe_args(list/L)
	var/out = ""
	for(var/i in 1 to L.len)
		var/v = L[i]
		var/t
		if(isnull(v))
			t = "null"
		else if(isnum(v))
			t = "num:[v]"
		else if(istext(v))
			t = "text:[v]"
		else
			t = "[v]@[ref(v)]"
		out += "[i]=[t];"
	return out

atom
	Click(location, control, params)
		world.log << "CLICK|src=[src]@[ref(src)]|[describe_args(args)]"
	MouseDrop(over_object, src_location, over_location, src_control, over_control, params)
		world.log << "DROP|src=[src]@[ref(src)]|[describe_args(args)]"
	MouseDrag(over_object, src_location, over_location, src_control, over_control, params)
		world.log << "DRAG|src=[src]@[ref(src)]|[describe_args(args)]"
	MouseEntered(location, control, params)
		world.log << "ENTERED|src=[src]@[ref(src)]|[describe_args(args)]"
	MouseExited(location, control, params)
		world.log << "EXITED|src=[src]@[ref(src)]|[describe_args(args)]"
	MouseMove(location, control, params)
		world.log << "MOVE|src=[src]@[ref(src)]|[describe_args(args)]"
	MouseWheel(delta_x, delta_y, location, control, params)
		world.log << "WHEEL|src=[src]@[ref(src)]|[describe_args(args)]"

turf/mt
	New()
		..()
		name = "turf [x],[y]"

area/mt
	name = "probe area"

obj/mt/a
	name = "obj A"
obj/mt/b
	name = "obj B"
obj/mt/hud
	name = "hud"
	screen_loc = "1,1"
obj/mt/carried
	name = "carried"

mob/mt
	name = "client mob"
	Login()
		..()
		loc = locate(3, 3, 1)
		new /obj/mt/carried(src)

mob/mt/npc
	name = "npc"
