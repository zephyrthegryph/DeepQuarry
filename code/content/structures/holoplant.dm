/obj/machinery/holoplant
	name = "holoplant"
	desc = "One of those Ward-Takahashi holoplants! Give your space a bit of the comfort of being outdoors, by buying this blue buddy. A rugged case guarantees that your flower will outlive you, and variety of plant types won't let you to get bored along the way!"
	icon = 'icons/obj/holoplants.dmi'
	icon_state = "holopot"
	anchored = TRUE
	var/interference = FALSE as num
	var/icon/plant = null
	/// The projection is out for a moment while something walks through it.
	var/plant_flickered_out = FALSE as num

/obj/machinery/holoplant/proc/init_activate(datum/act/timer/A) as null
	activate()


/// Old attack_hand: switch the projection on or off (not while it flickers).
/obj/machinery/holoplant/proc/interaction_toggle(datum/act/op/A) as num
	var/mob/living/user = A.actor
	if(!istype(user) || interference)
		return OP_OK

	if(!plant)
		activate()
	else
		deactivate()
	return OP_OK

/// Anchored or loosened (the machine's wrench), the projection goes out.
/obj/machinery/holoplant/proc/anchoring_changed(datum/act/A) as null
	deactivate()

/// The look: the projected plant, unless it is flickering out.
/obj/machinery/holoplant/draw(datum/look/look)
	..()
	if(plant && !plant_flickered_out)
		look.overlay(look_overlay_image(plant))

/obj/machinery/holoplant/proc/activate() as null
	if(!anchored || !operable())
		return

	set_plant(prepare_icon(emagged() ? "emagged" : null))
	set_plant_flickered_out(FALSE)
	set_glow(src, GLOW(2, null, null))
	set_use_power(USE_POWER_ACTIVE)

/obj/machinery/holoplant/proc/deactivate() as null
	set_plant(null)
	set_plant_flickered_out(FALSE)
	set_glow(src, GLOW(0, null, null))
	set_use_power(USE_POWER_OFF)

/obj/machinery/holoplant/power_change()
	. = ..()
	if(power_lost())
		deactivate()
	else
		activate()

/obj/machinery/holoplant/proc/flicker() as null
	interference = TRUE
	flicker_step(1)

/obj/machinery/holoplant/proc/flicker_step(n as num) as null
	if(n % 2)
		set_plant_flickered_out(TRUE)
		set_glow(src, GLOW(0, null, null))
	else
		set_plant_flickered_out(FALSE)
		set_glow(src, GLOW(2, null, null))
	if(n >= 4)
		interference = FALSE
		return
	after(src, rand(0.2 SECONDS, 0.4 SECONDS), PROC_REF(flicker_step), with = list(n + 1))

/obj/machinery/holoplant/proc/prepare_icon(state as text) as /icon
	if(!state)
		state = pick(GLOB.possible_plants)
	var/plant_icon = icon(icon, state)
	return getHologramIcon(plant_icon, 0)

CAPABILITIES(/obj/machinery/holoplant)
	configure(machine_rules(maintenance_flags = MACHINE_MAINT_WRENCH))
	configure(machine_usage(wrench_time = 1 SECOND))
	configure(light_glow(color = "#3C94C5"))
	configure(uses_power(idle = 0, active = 5))
	after_init(0, then(PROC_REF(init_activate)))
	on_change(nameof(anchored), ANY, then(PROC_REF(anchoring_changed)))
	emag(then(PROC_REF(on_emag)))
	op("toggle", hand(), label("Toggle"), needs(req_is(nameof(anchored), TRUE, because = MSG(holoplant/unanchored))), then(PROC_REF(interaction_toggle)))

MSG_DEF_SELF(holoplant/unanchored, "It must be anchored before activation.")

/// The sequencer swaps the plant for the corrupted one.
/obj/machinery/holoplant/proc/on_emag(datum/act/op/A) as num
	set_emagged(TRUE)
	if(plant)
		deactivate()
	activate()
	return OP_OK

/obj/machinery/holoplant/Crossed(mob/living/L)
	if(!interference && plant && istype(L))
		flicker()


/obj/machinery/holoplant/shipped
	anchored = FALSE

