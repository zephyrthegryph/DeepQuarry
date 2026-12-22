/obj/structure/boulder
	name = "rocky debris"
	desc = "Leftover rock from an excavation, it's been partially dug out already but there's still a lot to go."
	icon = 'icons/obj/mining.dmi'
	icon_state = "boulder1"
	density = TRUE
	opacity = 1
	anchored = TRUE
	var/excavation_level = 0 as num
	/// Owned: the boulder's own geosample and the artifact find it took over from its mine turf.
	var/tmp/datum/geosample/geological_data_static
	var/tmp/datum/artifact_find/artifact_find_static
	COOLDOWN_DECLARE(dig_cooldown)

CAPABILITIES(/obj/structure/boulder)
	on_notice(/datum/notice/bumped, then(PROC_REF(bumped_by)))
	rolls(nameof(icon_state), PROC_REF(roll_icon_state))
	rolls(nameof(excavation_level), range_of(5, 50))
	op("item", item(/obj/item), label("Use"), then(PROC_REF(interaction_item)))
	op("measure_tape", item(/obj/item/measuring_tape), label("Measure"), begins(MSG(boulder/tape_begins)), wait(1.5 SECONDS), then(PROC_REF(measure_done)))
	op("measure_multi", item(/obj/item/xenoarch_multi_tool), label("Measure"), begins(MSG(boulder/multi_begins)), wait(PROC_REF(multi_time)), then(PROC_REF(multi_done)))
	op("dig", item(/obj/item/pickaxe), label("Dig"), begins(PROC_REF(dig_begins)), starts(PROC_REF(dig_started)), wait(PROC_REF(dig_time)), then(PROC_REF(dig_done)))
	ref_one(nameof(artifact_find_static))
	owns_one(nameof(geological_data_static), /datum/geosample)

MSG_DEF(boulder/tape_begins, span_notice("You extend %I% towards %T%."), span_bold("%U%") + " extends %I% towards %T%.")
MSG_DEF(boulder/multi_begins, span_notice("You extend %I% over %T%, a flurry of red beams scanning %T%'s surface!"), span_bold("%U%") + " extends %I% over %T%, a flurry of red beams scanning %T%'s surface!")

/// Silent: a second dig click while the first is under way ends with nothing said (it keeps clicks from piling up messages).
MSG_DEF(boulder/dig_pending, null, null)

/// A multi-tool in scanning mode reads the depth at once; extended over the boulder it takes a moment.
/obj/structure/boulder/proc/multi_time(datum/act/op/A) as num
	var/obj/item/xenoarch_multi_tool/C = A.held
	return C.mode ? 0 : 1.5 SECONDS

/obj/structure/boulder/proc/multi_done(datum/act/op/A) as num
	var/obj/item/xenoarch_multi_tool/C = A.held
	if(C.mode) //Mode means scanning.
		C.depth_scanner.scan_atom(A.actor, src)
		return OP_OK
	return measure_done(A)

/obj/structure/boulder/proc/dig_begins(datum/act/op/A) as /list /*returns: list(text)*/
	var/obj/item/pickaxe/P = A.held
	return msg_text(span_warning("You start [P.drill_verb] [src]."))

/// The start refuses while the previous dig has not run its course. It is not a requirement: those are asked again when the wait ends, and the cooldown
/// this start begins would refuse the dig it belongs to.
/obj/structure/boulder/proc/dig_started(datum/act/op/A) /*returns: path*/
	if(!COOLDOWN_FINISHED(src, dig_cooldown))
		return /datum/msg/boulder/dig_pending
	var/obj/item/pickaxe/P = A.held
	COOLDOWN_START(src, dig_cooldown, P.digspeed)

/obj/structure/boulder/proc/dig_time(datum/act/op/A) as num
	var/obj/item/pickaxe/P = A.held
	return P.digspeed

/// Rolled before init (rolls(), code/engine/lifeforms/rolls.dm): what the old Initialize() drew from the world RNG.
/obj/structure/boulder/proc/roll_icon_state(datum/roller/R) as text
	return "boulder[R.number(1, 4)]"

/// Old attackby.
/obj/structure/boulder/proc/interaction_item(datum/act/op/A) as num
	var/mob/user = A.actor
	var/obj/item/I = A.held
	if(istype(I, /obj/item/core_sampler))
		if(!geological_data() || !artifact_find())
			return OP_PASS
		src.geological_data().artifact_distance = rand(-100,100) / 100
		src.geological_data().artifact_id = artifact_find().artifact_id

		var/obj/item/core_sampler/C = I
		C.sample_item(src, user)
		return OP_PASS

	if(istype(I, /obj/item/depth_scanner))
		var/obj/item/depth_scanner/C = I
		C.scan_atom(user, src)
		return OP_PASS

	return OP_PASS

/obj/structure/boulder/proc/measure_done(datum/act/op/A) as num
	to_chat(A.actor, span_notice("\The [src] has been excavated to a depth of [2 * src.excavation_level]cm."))
	return OP_OK

/obj/structure/boulder/proc/dig_done(datum/act/op/A) as num
	var/mob/user = A.actor
	var/obj/item/pickaxe/P = A.held
	if(loc?.release_refusal(src, user))
		return OP_OK
	to_chat(user, span_notice("You finish [P.drill_verb] [src]."))
	set_excavation_level(excavation_level + P.excavation_amount)

	if(prob(excavation_level))
		//success
		if(artifact_find())
			var/spawn_type = artifact_find().artifact_find_type
			var/obj/O = new spawn_type(get_turf(src))
			if(istype(O, /obj/machinery/artifact))
				var/obj/machinery/artifact/X = O
				if(X.artifact_master)
					X.artifact_master.artifact_id = artifact_find().artifact_id
			O.set_anchored(FALSE)	// Anchored finds are lame.
			src.visible_message(span_warning("\The [src] suddenly crumbles away."))
		else
			act_message(user, src, MSG_SELF(span_notice("%T% has been whittled away under your careful excavation, but there was nothing of interest inside.")), \
				MSG_OTHERS(span_warning("%T% suddenly crumbles away.")))
		consume(src, user)
	return OP_OK

/// The bump notice: `AM` walked into it (was Bumped()).
/obj/structure/boulder/proc/bumped_by(datum/notice/bumped/bump_act) as null
	var/datum/notice/bumped/N = bump_act
	var/atom/movable/AM = N.bumper
	if(ishuman(AM))
		var/mob/living/carbon/human/H = AM
		var/obj/item/held_item = H.get_inactive_hand()
		if(istype(held_item, /obj/item/pickaxe))
			var/obj/item/pickaxe/P = held_item
			src.attackby(P, H)

	else if(istype(AM,/mob/living/silicon/robot))
		var/mob/living/silicon/robot/R = AM
		if(istype(R.module_active,/obj/item/pickaxe))
			attackby(R.module_active,R)

	else if(istype(AM,/obj/mecha))
		var/obj/mecha/M = AM
		if(istype(M.selected,/obj/item/mecha_parts/mecha_equipment/tool/drill))
			M.selected.action(src)

/// Accessor for the owned value.
/obj/structure/boulder/proc/geological_data() as /datum/geosample
	return geological_data_static

/// Accessor for the owned value.
/obj/structure/boulder/proc/artifact_find() as /datum/artifact_find
	return artifact_find_static
