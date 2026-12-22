/turf/simulated/floor/weird_things
	icon = 'icons/turf/flooring/weird_vr.dmi'

/turf/simulated/floor/weird_things/dark
	name = "dark"
	desc = "It's a strange, impenetrable darkness."
	icon_state = "dark"
	can_dirty = FALSE

CAPABILITIES(/turf/simulated/floor/weird_things/dark)
	setup(PROC_REF(prepare_initial_glow))

/// Finish the original post-parent glow decision before the newly made tile is returned.
/turf/simulated/floor/weird_things/dark/proc/prepare_initial_glow() as null
	if(prob(5))
		add_glow()

/turf/simulated/floor/weird_things/dark/Crossed(O /*: /mob/living/carbon/human */)
	. = ..()
	if(!isliving(O))
		return
	set_glow_state(null)
	if(prob(5))
		add_glow()
	if(ishuman(O))
		var/mob/living/carbon/human/L = O
		if(istype(L.species, /datum/species/crew_shadekin))
			L.injure(INJURY_PAIN, 5, null, src, 0, null, INJURE_IGNORE_RESISTANCE | INJURE_SILENT)
			if(prob(50))
				to_chat(L, span_danger("The more you move through this darkness, the more you can feel a throbbing, shooting ache in your bones."), type = MESSAGE_TYPE_WARNING)
			if(prob(5))
				act_message(L, null, MSG_SELF("Your body gives off a faint, sparking, haze..."), MSG_OTHERS("%U%'s body gives off a faint, sparking, haze..."), runemessage = "gives off a faint, sparking haze")
		var/datum/shadekin/comp = L.get_shadekin_state()
		if(comp)
			comp.set_dark_energy(comp.dark_energy + 10)
			if(prob(10))
				to_chat(L, span_notice("You can feel the energy flowing into you!"))
		else if(prob(0.25))
			to_chat(L, span_danger("The darkness seethes under your feet..."), type = MESSAGE_TYPE_WARNING)
			L.status_adjust(STAT_HALLUCINATING, 50)

/// The glowing overlay state this tile shows (null: none).
/turf/simulated/floor/weird_things/dark/var/glow_state as text|null

/turf/simulated/floor/weird_things/dark/proc/add_glow() as null
	set_glow_state("overlay-[rand(1,6)]")

/turf/simulated/floor/weird_things/dark/draw(datum/look/look)
	..()
	look.overlay(look_overlay_image('icons/turf/flooring/weird_vr.dmi', glow_state, plane = PLANE_LIGHTING_ABOVE), when = !isnull(glow_state))
