////////////////////NOTHOLOSIGN///////////////////////////////////////
/obj/machinery/neonsign
	name = "neon sign"
	desc = "Small wall-mounted electronic sign"
	icon = 'icons/obj/neonsigns.dmi'
	icon_state = "sign_off"
	layer = ABOVE_WINDOW_LAYER
	plane = MOB_PLANE
	use_power = USE_POWER_IDLE
	anchored = TRUE
	var/lit = 0 as num
	var/id = null as text|null
	var/on_icon = "sign_on" as text
	var/off_icon = "sign_off" as text
	var/signlight = "#E9E4AF" as text

CAPABILITIES(/obj/machinery/neonsign)
	configure(uses_power(idle = 2, active = 4))

/obj/machinery/neonsign/proc/toggle() as null
	if(!operable())
		return
	set_lit(!lit)
	set_use_power(lit ? USE_POWER_ACTIVE : USE_POWER_IDLE)

/obj/machinery/neonsign/draw(datum/look/look)
	..()
	if(!lit)
		look.state(off_icon)
		look.glow(GLOW_OFF)
	else
		look.state(on_icon)
		look.glow(2, 0.25, signlight)

/obj/machinery/neonsign/power_change()
	. = ..()
	if(power_lost())
		set_lit(0)
		set_use_power(USE_POWER_OFF)


/obj/machinery/neonsign/cafe
	name = "cafe neon sign"
	desc = "Small wall-mounted electronic sign. This one reads CAFE."
	icon_state = "cafesign_off"
	on_icon = "cafesign_on"
	off_icon = "cafesign_off"
	signlight = "#DFA571"

////////////////////SWITCH///////////////////////////////////////

/obj/machinery/button/neonsign
	name = "sign switch"
	desc = "A remote control switch for neon sign."
	icon = 'icons/obj/power.dmi'
	icon_state = "crema_switch"

CAPABILITIES(/obj/machinery/button/neonsign)
	ref_many(nameof(controlled_signs), /obj/machinery/neonsign, by = nameof(id))
	op("toggle", hand(), priority(OP_PRIORITY_DEFAULT), label("Toggle"), then(PROC_REF(interaction_toggle)))

/// Neon signs sharing our id (keyed).
/obj/machinery/button/neonsign/var/list/obj/machinery/neonsign/controlled_signs

/obj/machinery/button/neonsign/proc/interaction_toggle(datum/act/op/A) as num
	var/mob/user = A.actor
	add_fingerprint(user)

	use_power(5)

	set_active(!active)
	set_icon_state("light[active]")

	for(var/obj/machinery/neonsign/M as anything in controlled_signs)
		M.toggle()
	return TRUE
