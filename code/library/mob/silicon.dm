// The providers of the silicons that have no species to grant them (doc/rewrite/final_api.html, section 8, "Who may act, and what they can reach"; round-5
// decision NS1; 16.8 "A cyborg: providers and affordances"). A silicon's remote use is a remote() binding: a provider with AFF_CONTROL under
// AUTH_REMOTE_ACCESS.
//
//   The AI has no body and no tile reach (remote_interface() in its own CAPABILITIES block, ai.dm). Its interface serves the remote() ops that name
//   REACH_VIEW (what its cameras show) or REACH_ANY.
//   A cyborg keeps its gripper (hands(), library/mob/hands.dm, where its interface is declared beside it) and also has an interface to what it sees:
//   BORG_INTERFACE_REACH tiles, the view range, which matters only to a remote() op that narrows itself to REACH_ADJACENT.
//
// The interface is there only while the link works (remote_link_up()): an AI whose wireless is off or that is not conscious, a cyborg that cannot act,
// carries a working restraining bolt or looks through a camera, has none, so every remote() op stops being a candidate for it at once. That is the
// one place those conditions are read: no machine asks "is this an AI" or "is the borg bolted".
//
// Whose link may work a machine is the machine's question, asked with req(PROC_REF(remote_link_allowed)) (below): the input came over a link
// (AUTH_REMOTE_ACCESS) and the actor's link is let in (remote_link_allows(): the station trusts its AI; a cyborg shows its ID card).
//
// A click or menu pick of a silicon carries the authority its providers give (click_authority()), so a borg's click can be a hand op or a remote()
// one, and an AI's only a remote() one. The AI sees through its cameras, not through view() from its core.

/// remote_interface(reach =): a silicon's link to the machines it sees: provides(AFF_CONTROL, authority = AUTH_REMOTE_ACCESS) while remote_link_up().
/// The condition is read whenever the provider set is (providers_for()), so a bolt, a camera view or a wireless switch counts at once.
/proc/remote_interface(reach = null as num) as /datum/entry
	return when_proc(TYPE_PROC_REF(/mob/living/silicon, remote_link_up), provides(AFF_CONTROL, reach = reach, authority = AUTH_REMOTE_ACCESS))

/// Does this silicon's remote link work now? A condition: it reads and writes nothing.
/mob/living/silicon/proc/remote_link_up(datum/act/A) as num
	return stat == CONSCIOUS

/mob/living/silicon/ai/remote_link_up(datum/act/A)
	return ..() && !control_disabled

/mob/living/silicon/robot/remote_link_up(datum/act/A)
	return can_click_act() && !get_restraining_bolt() && !is_remote_viewing()

/// Does this mob's link let it work `machine` remotely? Only a silicon has a link; the machine asks (remote_link_allowed()).
/mob/proc/remote_link_allows(obj/machine) as num
	return FALSE

/// The station's machines trust its AI.
/mob/living/silicon/ai/remote_link_allows(obj/machine)
	return TRUE

/// A cyborg shows its ID card: the machine's own access decides.
/mob/living/silicon/robot/remote_link_allows(obj/machine)
	return machine.check_access(idcard)

/// The AI a silicon answers to: an AI is its own, a cyborg its connected AI; null for anyone else.
/mob/proc/silicon_master() as /mob/living/silicon/ai
	return null

/mob/living/silicon/ai/silicon_master()
	return src

/mob/living/silicon/robot/silicon_master()
	return connected_ai

/// The requirement a machine names for its remote controls: the input came over a link (AUTH_REMOTE_ACCESS) and the actor's link is let in.
/// req(PROC_REF(remote_link_allowed)). A condition: it reads and writes nothing.
/obj/proc/remote_link_allowed(datum/act/op/A) as num
	if(isnull(A) || !(A.authority & AUTH_REMOTE_ACCESS))
		return FALSE
	var/mob/actor = A.actor
	return istype(actor) && actor.remote_link_allows(src)

/// Is this mob a silicon unit (an AI, cyborg, drone or pAI), whatever its link state? A window's data and a helper that already hold the actor
/// ask the actor's own type; the input's authority says how the input came, which a cyborg whose link is down no longer shows.
/mob/proc/is_silicon_unit() as num
	return FALSE

/mob/living/silicon/is_silicon_unit()
	return TRUE

/mob/living/silicon/ai/click_authority()
	return AUTH_REMOTE_ACCESS

/// A cyborg's inputs carry remote access only while its link works (a window button has no provider to drop it: the authority does).
/mob/living/silicon/robot/click_authority()
	return remote_link_up() ? (AUTH_PHYSICAL | AUTH_REMOTE_ACCESS) : AUTH_PHYSICAL

/mob/living/silicon/ai/reach_view_sees(atom/target)
	return has_camera_sight(target)

// ---- a silicon's plain click on a type: the forms of the old `silicon_use` var ----
//
//   CAPABILITIES(/obj/structure/morgue)
//       silicon_hand(robots = TRUE, adjacent = TRUE)   // the old ROBOT_USE_HAND_ADJACENT: a cyborg next to it uses it as a hand would
//
//   CAPABILITIES(/obj/machinery/navbeacon)
//       silicon_ui()                                   // the old SILICON_USE_UI: a silicon's click opens the window
//
// Each is one remote() op one tier below the type's own ops, so a type's own remote controls still answer first.

/// silicon_hand(robots =, adjacent =): a silicon's click is the hand's Use (attack_hand) over its link. `robots` keeps it to cyborgs (the old
/// ROBOT_USE_HAND), `adjacent` to a cyborg next to it (ROBOT_USE_HAND_ADJACENT); with neither it is every silicon's (SILICON_USE_HAND). `tier` is its
/// priority: a base type's (every machine's) sits below the tier of the subtypes' own silicon ops. A type that takes it away says without("silicon_hand").
/proc/silicon_hand(robots = FALSE as num, adjacent = FALSE as num, tier = OP_PRIORITY_DEFAULT - 1 as num) as /datum/entry
	var/list/parts /*: list(/datum/entry|/datum/entry/part|null) */ = list(remote(), priority(tier), label("Use"))
	if(robots || adjacent)
		parts += when(req_actor_kind(/mob/living/silicon/robot))
	if(adjacent)
		parts += needs(req_adjacent())
	parts += then(GLOBAL_PROC_REF(silicon_hand_used))
	return op("silicon_hand", parts)

/// silicon_ui(): a silicon's click opens the type's window (the old SILICON_USE_UI).
/proc/silicon_ui() as /datum/entry
	return op("silicon_ui", remote(), priority(OP_PRIORITY_DEFAULT - 1), label("Use"), then(GLOBAL_PROC_REF(silicon_ui_used)))

/// silicon_hand()'s effect: the hand's Use, as the old silicon fallback called it.
/proc/silicon_hand_used(datum/act/op/A) as null
	var/atom/holder = A.holder
	holder.attack_hand(A.actor)

/// silicon_ui()'s effect: the type's window.
/proc/silicon_ui_used(datum/act/op/A) as null
	var/atom/holder = A.holder
	holder.tgui_interact(A.actor)

// ---- a records console's login: who the actor signs in as ----

/// The records consoles' login kind for this mob (LOGIN_TYPE_*): a silicon signs in over its link as itself, anyone else with a card.
/mob/proc/records_login_kind() as num
	return LOGIN_TYPE_NORMAL

/mob/living/silicon/ai/records_login_kind()
	return LOGIN_TYPE_AI

/mob/living/silicon/robot/records_login_kind()
	return LOGIN_TYPE_ROBOT

/// The rank a silicon's records login shows.
/mob/proc/records_login_rank() as text
	return null

/mob/living/silicon/ai/records_login_rank()
	return JOB_AI

/mob/living/silicon/robot/records_login_rank()
	return "[modtype] [braintype]"

// ---- letting go of a held thing ----

/// Can this mob let go of what it holds (set it down, put it in a container)? A cyborg's held things are modules mounted on it: it lets go of
/// nothing (its gripper sets down what it carries, through the gripper's own ops).
/mob/proc/lets_go_of_held() as num
	return TRUE

/mob/living/silicon/robot/lets_go_of_held()
	return FALSE
