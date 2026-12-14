// typed_stores fixture: each store's expected verdict is in the comment on its line.
/obj/item

/obj/item/circuitboard

/datum/thing

/obj/machine
	var/obj/item/circuitboard/circuit
	var/list/parts
	var/list/made = list()
	var/power = 5
	var/label = "machine"

/obj/machine/proc/untyped_result()
	return new /obj/item/circuitboard

/obj/machine/proc/typed_result() as /obj/item/circuitboard
	return new /obj/item/circuitboard

/obj/machine/proc/build(obj/item/circuitboard/board, anything)
	circuit = board // proven: a typed parameter
	circuit = new /obj/item/circuitboard // proven
	circuit = null // proven
	circuit = typed_result() // proven: an `as` return
	circuit = untyped_result() // unproven: untyped proc return
	circuit = anything // unproven: untyped parameter
	if(istype(anything, /obj/item/circuitboard))
		circuit = anything // proven: narrowed by the test already there
	power = 7 // proven
	power = "high" // refused
	label = "text [power]" // proven
	parts += board // list_op: parts may be null
	made += board // proven: made starts as a list
	build(a = 1) // a named argument, not a store

/obj/machine/small
	circuit = /obj/item/circuitboard // refused: a type path in an object field
	power = 2 // proven

/obj/machine
	var/list/obj/item/spares = new() // proven: constructs /list

/obj/machine/proc/restock(obj/machine/other)
	parts = new // proven: implied /list
	other.parts = new() // proven: receiver's field declaration
	spares = new // proven: /list, not /obj/item
	parts = new /obj/item // refused: explicit type wins
