// injector(...) (doc/rewrite/final_api.html, section 11; section 16.5): a hypospray, an autoinjector: it puts one transfer of what it holds into a person's blood
// by a click, through armour (the nozzle finds a port). On top of reagent_container(). What it does to the one injected (the transfer, the sound, the log, a
// spent autoinjector) is the holder type's own effect: it extends the op, `extend("injector.inject", then(PROC_REF(injected)))`.
//
//   CAPABILITIES(/obj/item/reagent_containers/hypospray,
//       reagent_container(volume = nameof(volume), needle = TRUE, settable = FALSE, ...),
//       injector(slow = nameof(prototype)),
//       extend("injector.inject", then(PROC_REF(injected))),
//       extend("injector.inject_slowly", then(PROC_REF(injected))))
//
// Ops (all "injector.<name>"):
//   inject         a click on a person (a human): at once, unless it is "slow" (below)
//   inject_slowly  the same after three seconds, when it goes into somebody else and the injector is slow (`slow` names a holder var that says it, the
//                  prototype's) or that person is awake, in combat mode and resists; the one who begins is seen to
//   unload         (`vial` names the holder var of the vial slot) an empty hand on the injector, held in the other hand: the vial comes out
//
// Requirements: something in it, nothing a belly made for somebody who will not take it, the limb aimed at is there. The thick hide of some species
// is a roll made when the needle goes in (each op's chance()): a failed one turns the injection away.

CAPABILITY_TYPE(injector, CAP_INJECTOR, /datum/capability/lib/injector, key = NONE, slow /*: text|null */ = null, vial /*: text|null */ = null, resist_wait /*: num */ = 3 SECONDS)

MSG_DEF_SELF(injector/empty, "It is empty.")
/datum/msg/injector/thick_hide
	self = "Your needle fails to penetrate %LIMB%'s thick hide..."
	span_class = "warning"
MSG_DEF_SELF(injector/limb_missing, "They are missing that limb!")
MSG_DEF_SELF(injector/from_belly, "That contains something produced from a belly, and it won't be taken!")
MSG_DEF(injector/begin, "You begin to inject %T% with %I%.", "%U% is trying to inject %T% with %I%!")
MSG_DEF(injector/begin_resisted, "%T% resists your attempt to inject them with %I%.", "%U% is trying to inject %T% with %I%!")

/datum/capability/lib/injector/entries()
	return list(
		op("inject", at_target(/mob/living/carbon/human), when(not(proc_value(CAP_PROC(goes_slowly)))), priority(OP_PRIORITY_PART), label("Inject"),
			needs(req_reagents(1, because = MSG(injector/empty)), req(CAP_PROC(belly_free)),
				req(CAP_PROC(limb_there))),
			chance(CAP_PROC(needle_gets_through), otherwise = list(says(MSG(injector/thick_hide))))),
		op("inject_slowly", at_target(/mob/living/carbon/human), when_proc(CAP_PROC(goes_slowly)), priority(OP_PRIORITY_PART), label("Inject"),
			begins(CAP_PROC(begin_message)), wait(CAP_PROC(slow_wait)),
			needs(req_reagents(1, because = MSG(injector/empty)), req(CAP_PROC(belly_free)),
				req(CAP_PROC(limb_there))),
			chance(CAP_PROC(needle_gets_through), otherwise = list(says(MSG(injector/thick_hide))))),
		vial ? op("unload", hand(), when_proc(CAP_PROC(unloadable)), priority(OP_PRIORITY_NORMAL + 5), label("Remove the vial")) : null)

/// Is the injector slow: a var of the holder says so.
/datum/capability/lib/injector/proc/is_slow(atom/holder) as num
	return !isnull(slow) && !!holder.get_var_by_name(slow)

/// Somebody else is injected after a wait: always with a slow injector, and with any other when the one injected is awake, in combat mode and resists.
/datum/capability/lib/injector/proc/goes_slowly(datum/act/op/A) as num
	var/mob/living/carbon/human/target = A.target
	if(isnull(target) || target == A.actor)
		return FALSE
	if(is_slow(A.holder))
		return TRUE
	return !target.stat && target.combat_mode

/datum/capability/lib/injector/proc/slow_wait(datum/act/op/A) as num
	return resist_wait

/datum/capability/lib/injector/proc/begin_message(datum/act/op/A) /*returns: path*/
	return is_slow(A.holder) ? MSG(injector/begin) : MSG(injector/begin_resisted)

/datum/capability/lib/injector/proc/belly_free(datum/act/op/A) /*returns: path*/
	return belly_liquid_refused(A.holder, A.target) ? /datum/msg/injector/from_belly : null

/// The limb the one who injects aims at is on the person.
/datum/capability/lib/injector/proc/limb_there(datum/act/op/A) /*returns: path*/
	var/mob/living/carbon/human/target = A.target
	var/mob/user = A.actor
	return (!hud_of(user)?.zone_sel || !!target.get_organ(hud_of(user)?.zone_sel?.selecting)) ? null : /datum/msg/injector/limb_missing

/// The chance (percent) the needle goes in: the thick hide of some species at the limb aimed at may turn it away (the op's chance(): a failed roll
/// says so, and the holder's injection effect does not run).
/datum/capability/lib/injector/proc/needle_gets_through(datum/act/op/A) as num
	var/mob/living/carbon/human/target = A.target
	if(!istype(target) || !hud_of(A.actor)?.zone_sel)
		return 100
	return 100 - target.thick_skin_hold_chance(target.get_organ(hud_of(A.actor)?.zone_sel?.selecting))

/// The empty hand takes the vial out of an injector held in the other hand.
/datum/capability/lib/injector/proc/unloadable(datum/act/op/A) as num
	var/atom/holder = A.holder
	var/mob/user = A.actor
	return !isnull(vial) && !isnull(holder.get_var_by_name(vial)) && user?.get_inactive_hand() == holder
