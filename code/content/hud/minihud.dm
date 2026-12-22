/datum/mini_hud
	var/datum/hud/main_hud
	/// Our screen elements (owned)
	var/list/screenobjs //: list(/atom/movable/screen)

CAPABILITIES(/datum/mini_hud)
	ref_one(nameof(main_hud))
	owns_many(nameof(screenobjs))

/// Subtypes that update every second set this: hud_step() runs every second while it is (hud_tick(), a plain datum has no type-level every()).
/datum/mini_hud/var/needs_processing = FALSE as num

/datum/mini_hud/New(datum/hud/other)
	..()
	apply_to_hud(other)
	lifecycle_decls_init(src) // starts the declaration (a non-atom has no materialize)
	if(needs_processing)
		arm_hud_tick()

/// Arms the next hud_tick() a second from now.
/datum/mini_hud/proc/arm_hud_tick() as null
	after(src, 1 SECOND, PROC_REF(hud_tick), key = "hud_tick")

/// One second step: updates the hud, then re-arms while the hud lives and wants processing.
/datum/mini_hud/proc/hud_tick() as null
	hud_step()
	if(!QDELETED(src) && needs_processing)
		arm_hud_tick()


// takes itself off the hud it was applied to.
/datum/mini_hud/on_destroy(force as num)
	unapply_to_hud()
	..()

// Apply to a real /datum/hud
/datum/mini_hud/proc/apply_to_hud(datum/hud/other) as null
	if(main_hud())
		unapply_to_hud(main_hud())
	rel_set(src, nameof(main_hud), other)
	main_hud().apply_minihud(src)

// Remove from a real /datum/hud
/datum/mini_hud/proc/unapply_to_hud() as null
	main_hud()?.remove_minihud(src)
	rel_clear(src, nameof(main_hud))

// Update the hud
/datum/mini_hud/proc/hud_step() as null
	return // You shouldn't be here!

// Return a list of screen objects we use
/datum/mini_hud/proc/get_screen_objs(mob/M) as /list /*returns: list(/atom/movable/screen)*/
	return screenobjs ? screenobjs.Copy() : list()

/// The hud this mini hud is applied to (a relation view: null once that is deleted).
/datum/mini_hud/proc/main_hud() as /datum/hud
	return main_hud
