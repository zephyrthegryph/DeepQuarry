/obj/machinery/reagent_refinery/pipe
	name = "Industrial Chemical Pipe"
	desc = "A large pipe made for transporting industrial chemicals."
	icon_state = "pipe"
	density = TRUE
	anchored = TRUE
	use_power = USE_POWER_OFF // Does not require power for pipes
	default_max_vol = 60 // smoll

CAPABILITIES(/obj/machinery/reagent_refinery/pipe)
	configure(uses_power(idle = 0, active = 0))
	after_init(0, then(PROC_REF(apply_default_parts)))
	without("reagent_refinery_set_transfer_amount")
	climb()
	configure(machine_rules(circuit_type = VARIANT(/obj/item/circuitboard/industrial_reagent_pipe)))

/obj/machinery/reagent_refinery/pipe/refinery_step()
	if(!anchored)
		return

	if(broken_now())
		return

	refinery_transfer()

/obj/machinery/reagent_refinery/pipe/draw(datum/look/look)
	..()
	if(anchored)
		look.overlay(update_input_connection_overlays(look, "pipe_intakes"))

/obj/machinery/reagent_refinery/pipe/handle_transfer(atom/origin_machine, datum/reagents/RT, source_forward_dir as num, transfer_rate as num)
	// no back/forth, filters don't use just their forward, they send the side too!
	if(dir == GLOB.reverse_dir[source_forward_dir])
		return 0
	. = ..(origin_machine, RT, source_forward_dir, transfer_rate)

/obj/machinery/reagent_refinery/pipe/examine(mob/user, infix as text, suffix as text)
	. = ..()
	. += "The meter shows [reagents.total_volume]u / [reagents.maximum_volume]u."
	tutorial(REFINERY_TUTORIAL_SINGLEOUTPUT|REFINERY_TUTORIAL_NOPOWER, .)

