//
// (Stage 5): belly fullscreen overlay has been migrated to a TGUI
// window (interfaces/BellyOverlay.tsx) backed by /datum/belly_overlay_tgui
// in code/modules/belly_overlay/. The previous in-DM compositor
// (4 colored layers + bubbles.dmi mush/liquid layers) is gone — see git
// history if you need to reference the original logic.
/obj/belly/proc/vore_fx(mob/living/living_prey, severity = 0 as num) as null
	if(!istype(living_prey))
		return
	if(!living_prey.client)
		return
	if(vore_previewing_of(living_prey) && vore_previewing_of(living_prey) != src)
		return
	if(vore_previewing_of(living_prey) == src && vore_selected_of(living_prey) != src)
		set_vore_previewing(living_prey, null)
		living_prey.belly_overlay_window()?.hide()
		return
	var/datum/belly_overlay_tgui/belly_overlay_ref = get_belly_overlay_tgui(living_prey)
	if(!living_prey.vore_prefs.show_vore_fx || !belly_fullscreen)
		belly_overlay_ref?.hide()
		check_hud_disable(living_prey)
		return
	belly_overlay_ref.show(src, living_prey)
	check_hud_disable(living_prey)

/obj/belly/proc/check_hud_disable(mob/living/living_prey) as null
	if(disable_hud && living_prey != owner)
		if(living_prey?.hud_used?.hud_shown)
			to_chat(living_prey, span_vnotice("((Your pred has disabled huds in their belly. Turn off vore FX and hit F12 to get it back; or relax, and enjoy the serenity.))"))
			living_prey.toggle_hud_vis(TRUE)

/obj/belly/proc/vore_preview(mob/living/living_prey) as null
	if(!istype(living_prey) || !living_prey.client)
		set_vore_previewing(living_prey, null)
		return
	set_vore_previewing(living_prey, src)
	vore_fx(living_prey)
	belly_reschedule() // A previewed belly keeps its liquid overlay current each cycle.

/obj/belly/proc/clear_preview(mob/living/living_prey) as null
	set_vore_previewing(living_prey, null)
	living_prey.belly_overlay_window()?.hide()
