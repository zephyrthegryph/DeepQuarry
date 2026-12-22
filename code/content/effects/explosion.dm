//These are intended to be placed via buildmode for rapid deployment of explosions.

/obj/effect/instantboom //Parent is more like a welder bomb
	var/devastation = 0 as num
	var/heavyboom = 1 as num
	var/lightboom = 2 as num
	var/flash = 3 as num
	icon = null

/obj/effect/instantboom/small //Small and will somewhat harm people without causing severe hull damage.
	devastation = 0
	heavyboom = 0
	lightboom = 3
	flash = 0

/obj/effect/instantboom/small/wide
	lightboom = 5

/obj/effect/instantboom/medium //Will cause hull damage and severely harm people at the epicenter. No gib
	devastation = 0
	heavyboom = 3
	lightboom = 5
	flash = 6

/obj/effect/instantboom/large //Like getting hit directly with artillery
	devastation = 2
	heavyboom = 4
	lightboom = 6
	flash = 8

/obj/effect/instantboom/large/concentrated //heavyboom damage in smaller area, perfect 5x5 size
	devastation = 1
	heavyboom = 3
	lightboom = 3
	flash = 3

/obj/effect/instantboom/large/wide //Same as large but more collateral
	lightboom = 9
	flash = 10

/obj/effect/instantboom/maxcap //Will delete departments, spam at your own risk
	devastation = 4
	heavyboom = 7
	lightboom = 14
	flash = 14

/obj/effect/instantboom/mininuke //lol
	devastation = 5
	heavyboom = 10
	lightboom = 20
	flash = 25

/obj/effect/instantboom/harmless //Just the noise
	devastation = 0
	heavyboom = 0
	lightboom = 0
	flash = 0

/obj/effect/instantboom/bluespace_atrillery //Fuck that one person in paticular
	devastation = 1
	heavyboom = 0
	lightboom = 0
	flash = 0

CAPABILITIES(/obj/effect/instantboom)
	map_resolver(GLOBAL_PROC_REF(resolve_instantboom), reads = list("devastation", "flash", "heavyboom", "lightboom"))

/// The map resolver of instant explosions: the explosion, where it was placed.
/proc/resolve_instantboom(atom/loc, path /*: path */, list/varedits /*: record(devastation = num|null, heavyboom = num|null, lightboom = num|null, flash = num|null) */) as num
	var/obj/effect/instantboom/P /*: path /obj/effect/instantboom */ = path
	explosion(get_turf(loc), MAP_VAR(P, varedits, devastation), MAP_VAR(P, varedits, heavyboom), MAP_VAR(P, varedits, lightboom), MAP_VAR(P, varedits, flash))
	return TRUE
