MATERIAL_MIX(/obj/item/motiontracker, list(MAT_STEEL = 30,MAT_GLASS = 20))
/obj/item/motiontracker
	name = "Motion Tracker"
	desc = "The \"Vibromaster V1.7\", a handheld motion tracker. Often picks up nearby vibrations as motion however."
	icon = 'icons/obj/device_alt.dmi'
	icon_state = "pinoff"
	item_state = "analyzer"
	w_class = ITEMSIZE_SMALL

CAPABILITIES(/obj/item/motiontracker)
	configure(movable_motion(throw_range = 20, throw_speed = 4))
	configure(item_worn(slots = SLOT_BELT))
	configure(item_thrown(force = 5))
	configure(item_sounds(pickup = SFX_ITEMS_PICKUP_DEVICE, drop = SFX_ITEMS_DROP_DEVICE))
	setup(PROC_REF(listen_for_motion))
	setup(PROC_REF(subscribe_holder))



/// Its setup hook: it listens to the motion tracker system's pings.
/obj/item/motiontracker/proc/listen_for_motion() as null
	observe(SSmotiontracker, /datum/notice/movable_motiontracker, src, then(PROC_REF(handle_motion_tracking)))

/// A tracker made in a hand or a pocket subscribes its holder to the motion pings.
/obj/item/motiontracker/proc/subscribe_holder() as null
	if(ismob(loc))
		var/mob/M = loc
		M.motiontracker_subscribe()

// its holder stops receiving motion pings.
/obj/item/motiontracker/on_destroy(force as num)
	if(ismob(loc))
		var/mob/M = loc
		M.motiontracker_unsubscribe()
	..()

/obj/item/motiontracker/proc/handle_motion_tracking(datum/notice/movable_motiontracker/A) as null
	SHOULD_NOT_SLEEP(TRUE)
	SHOULD_NOT_OVERRIDE(TRUE)
	PRIVATE_PROC(TRUE)
	var/atom/echo_source = A.source_
	var/atom/scan_pos = src
	if(!isturf(loc))
		scan_pos = loc
	if(!echo_source || get_dist(scan_pos,echo_source) > SSmotiontracker.max_range || scan_pos.z != echo_source.z)
		return
	flick("pinondirect",src)

/obj/item/motiontracker/Moved(atom/old_loc, direction as num, forced as num, movetime as num)
	. = ..()
	if(ismob(old_loc))
		var/mob/M = old_loc
		M.motiontracker_unsubscribe()
	if(ismob(loc))
		var/mob/M = loc
		M.motiontracker_subscribe()
