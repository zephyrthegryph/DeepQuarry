/obj/structure/closet/secure_closet
	name = "secure locker"
	desc = "It's an immobile card-locked storage unit."
	icon = 'icons/obj/closet.dmi'
	icon_state = "secure1"
	density = TRUE
	opened = 0
	/// Whether it starts locked (a map says `locked = 0` for one that does not). The lock itself is the lock() capability's key: read it with lock_locked().
	var/locked = 1 as num
	var/broken = 0 as num
	var/large = 1 as num
	wall_mounted = 0 //never solid (You can always pass over it)
	max_integrity = 200
	anchored = 1 // Making them properly IMMOBILE. Like the Desc says? Yeah...

	closet_appearance_type = /datum/decl/closet_appearance/secure_closet


MSG_DEF_SELF(secure_closet/close_first, "Close the locker first.")
MSG_DEF_SELF(secure_closet/broken, "The locker appears to be broken.")
MSG_DEF_SELF(secure_closet/inside, "You can't reach the lock from inside.")

// A secure locker is a closet with an ID lock (the library's lock(): a card in hand, an alt-click, the "Toggle Lock" entry, and the hand of somebody whose own
// ID has the access) and a lock that can be broken for good (an emag, a blade, a break-out): a broken lock stays open. The hand opens a locker that is unlocked,
// and works the lock of one that is locked; only a shut locker has a lock to reach, and not from inside.
CAPABILITIES(/obj/structure/closet/secure_closet)
	click_order(BIND_HAND, "door", "lock.toggle_worn")
	lock(starts_locked = nameof(locked), touch = TRUE)
	extend(CAP_LOCK, needs(req_is(nameof(opened), FALSE, because = MSG(secure_closet/close_first)), req_is(nameof(broken), FALSE, because = MSG(secure_closet/broken)), req(PROC_REF(actor_outside), because = MSG(secure_closet/inside))), plays(SFX_MACHINES_CLICK))
	extend("door", when(not(LOCK_LOCKED)))
	emag(then(PROC_REF(on_emag)), repeatable = TRUE)
	extend("emag.use", needs(req_is(nameof(broken), FALSE, because = MSG(emag/already))))
	extend("emag.subvert", needs(req_is(nameof(broken), FALSE, because = MSG(emag/already))))
	op("slice", item(/obj/item/melee/energy/blade), label("Slice open"), when(not(nameof(opened))), priority(OP_PRIORITY_PART), then(PROC_REF(blade_sliced)))
	op("lock_with_item", item(/obj/item), label("Toggle Lock"), when(not(nameof(opened))), when(req_credential_worn(null)), priority(OP_PRIORITY_DEFAULT + 1),
		needs(req_is(nameof(broken), FALSE, because = MSG(secure_closet/broken)), req(PROC_REF(actor_outside), because = MSG(secure_closet/inside))), toggles(LOCK_LOCKED), says(PROC_REF(lock_toggled_message)), plays(SFX_MACHINES_CLICK))
	on_notice(/datum/notice/hit/emp, then(PROC_REF(secure_closet_emp)))

/// Whoever works the lock is not shut in with it.
/obj/structure/closet/secure_closet/proc/actor_outside(datum/act/op/A) /*returns: path*/
	return (A.actor?.loc != src) ? null : /datum/msg/req_failed

/// A locked locker is shut for good until unlocked: it opens only unlocked.
/obj/structure/closet/secure_closet/can_open()
	if(lock_locked(src))
		return 0
	return ..()

/// Locks or unlocks it outright (an EMP, a code, a break-out): the lock's key is the one state there is.
/obj/structure/closet/proc/force_lock(on as num) as num
	return key_set(src, LOCK_LOCKED, !!on)

/// An EMP may toggle the lock, pop the closet or scramble its access.
/obj/structure/closet/secure_closet/proc/secure_closet_emp(datum/notice/hit/emp/A) as null
	var/datum/notice/hit/emp/N = A
	var/severity = max(N.packet?.severity, 1)
	if(!broken)
		if(prob(50/severity))
			force_lock(!lock_locked(src))
		if(prob(20/severity) && !opened)
			if(!lock_locked(src))
				open()
			else
				set_req_access(list())
				add_req_access(pick(SSaccess.get_all_station_access()))

/// An energy blade slices the lock of a shut locker open.
/obj/structure/closet/secure_closet/proc/blade_sliced(datum/act/op/A) as num
	var/mob/user = A.actor
	var/obj/item/W = A.held
	if(break_lock(user, null, span_danger("The locker has been sliced open by [user] with \an [W]!"), span_danger("You hear metal being sliced and sparks flying.")))
		fx_sparks(loc, 5, FALSE)
		play_sfx(src, SFX_WEAPONS_BLADE1)
		play_sfx(src, SFX_SPARKS)
	return OP_OK

/// An emag breaks the lock.
/obj/structure/closet/secure_closet/proc/on_emag(datum/act/op/A) as num
	break_lock(A.actor, A.held)
	return OP_OK

/// A locker too small to stuff a person into (large = 0) refuses a grab.
/obj/structure/closet/secure_closet/grab_fits(datum/act/op/A)
	return (large) ? null : /datum/msg/closet/too_small


/// Breaks the lock open (an emag, or a blade slicing it). Returns 1 if it was still intact.
/obj/structure/closet/secure_closet/proc/break_lock(mob/user, obj/item/emag_source, visual_feedback as text, audible_feedback as text) as num
	if(!broken)
		set_broken(TRUE)
		force_lock(FALSE)
		desc = "It appears to be broken."

		if(visual_feedback)
			visible_message(visual_feedback, audible_feedback)
		else if(user && emag_source)
			act_message(src, user, others = span_warning("%U% has been broken by %T% with \an [emag_source]!"), blind = "You hear a faint electrical spark.")
		else
			visible_message(span_warning("\The [src] sparks and breaks open!"), "You hear a faint electrical spark.")
		return 1

/// A broken lock shows emagged, a working one by whether it holds.
/obj/structure/closet/secure_closet/closet_lock_look()
	if(broken)
		return "emagged"
	return lock_locked(src) ? "locked" : "unlocked"

/obj/structure/closet/secure_closet/req_breakout()
	if(!opened && lock_locked(src)) return 1
	return ..() //It's a secure closet, but isn't locked.

/obj/structure/closet/secure_closet/break_open()
	desc += " It appears to be broken."
	set_broken(TRUE)
	force_lock(FALSE)
	..()

/obj/structure/closet/secure_closet/mind
	name = "mind secured locker"
	var/datum/mind/owner
	var/self_del = 1 as num
	/// The owner's picture at the time the locker was made, drawn on its door.
	var/tmp/image/owner_picture
	anchored = 0

// Only the mind it was made for works the lock.
CAPABILITIES(/obj/structure/closet/secure_closet/mind)
	setup(PROC_REF(show_owner))
	extend(CAP_LOCK, needs(req(PROC_REF(owner_present))))
	extend("lock_with_item", needs(req(PROC_REF(owner_present))))
	param(nameof(owner), pos = 1)
	param(nameof(self_del), pos = 2)
	ref_one(nameof(owner))

/obj/structure/closet/secure_closet/mind/proc/owner_present(datum/act/op/A) /*returns: path*/
	return (allowed(A.actor)) ? null : MSG(lock/denied)

/// Setup: an owned closet is named for its owner and shows their picture.
/obj/structure/closet/secure_closet/mind/proc/show_owner() as null
	if(owner_ref())
		name = "Owned by [owner_ref().name]"
		if(owner_ref().current)
			var/datum/portrait/P = portrait_request(owner_ref().current, SOUTH, src, PROC_REF(owner_portrait_ready))
			if(P)
				owner_portrait_ready(P)

/// The owner's portrait (the shared portrait cache) landed: it is the closet's picture.
/obj/structure/closet/secure_closet/mind/proc/owner_portrait_ready(datum/portrait/P) as null
	if(!P?.picture)
		return
	set_owner_picture(image(P.picture, pixel_x = (32 - P.picture.Width())))

/obj/structure/closet/secure_closet/mind/closet_look(datum/look/look)
	..()
	look.overlay(owner_picture, when = !isnull(owner_picture))

/obj/structure/closet/secure_closet/mind/allowed(mob/user)
	if(user.mind == owner_ref())
		return TRUE
	else
		return FALSE

/obj/structure/closet/secure_closet/mind/open()
	.=..()
	if(self_del)
		spent(src)

/// A mind's locker takes nothing in.
/obj/structure/closet/secure_closet/mind/closet_after_init(datum/act/timer/A)
	return

/// Relation view: owner (reads null once it is gone).
/obj/structure/closet/secure_closet/mind/proc/owner_ref() as /datum/mind
	return owner
