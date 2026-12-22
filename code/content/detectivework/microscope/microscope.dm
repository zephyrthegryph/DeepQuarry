//microscope code itself
/obj/machinery/microscope
	name = "high powered electron microscope"
	desc = "A highly advanced microscope capable of zooming up to 3000x."
	icon = 'icons/obj/forensics.dmi'
	icon_state = "microscope"
	anchored = TRUE
	density = TRUE

	var/tmp/obj/item/sample
	var/report_num = 0 as num

MSG_DEF_SELF(microscope/sample, "there is already a slide in the microscope")
MSG_DEF_SELF(microscope/no_sample, "the microscope has no sample to examine")

/// A microscope sample must be releasable from its current holder before insertion.
/obj/machinery/microscope/proc/can_insert_sample(mob/user, atom/target, obj/item/held) /*returns: num|text|path|/datum/msg*/
	var/reason = held?.loc?.release_refusal(held, user)
	if(reason)
		return reason
	return TRUE

/obj/machinery/microscope/proc/interaction_attackby(datum/act/op/A) as num
	var/mob/user = A.actor
	var/obj/item/held = A.held
	if(!istype(held, /obj/item/forensics/swab) && !istype(held, /obj/item/sample/fibers) && !istype(held, /obj/item/sample/print))
		return OP_DECLINE

	if(can_insert_sample(user, src, held) != TRUE)
		return OP_DECLINE
	if(!held.loc.release_to(held, src, null, user))
		return OP_DECLINE
	rel_set(src, nameof(sample), held)
	to_chat(user, span_notice("You insert \the [held] into the microscope."))
	return OP_OK

/obj/machinery/microscope/proc/interaction_remove_sample(datum/act/op/A) as num
	var/mob/user = A.actor
	remove_sample(user)
	return OP_OK

/// The lines of the start name the sample.
/obj/machinery/microscope/proc/examine_text(datum/act/op/A) as /list /*returns: list(text)*/
	return msg_text(span_notice("The microscope whirrs as you examine \the [sample()]."))

/obj/machinery/microscope/proc/examine_stopped(datum/act/op/A) as null
	to_chat(A.actor, span_notice("You stop examining \the [sample()]."))

/obj/machinery/microscope/proc/examine_done(datum/act/op/A) as null
	var/mob/user = A.actor
	to_chat(user, span_notice("Printing findings now..."))
	var/obj/item/paper/report = new(get_turf(src))
	report.stamped = list(/obj/item/stamp)
	report.add_stamp_mark("paper_stamped", 0, 0)
	report_num++

	if(istype(sample(), /obj/item/forensics/swab))
		var/obj/item/forensics/swab/swab = sample()

		report.name = "GSR report #[++report_num]: [swab.name]"
		report.set_info(span_bold("Scanned item:") + "<br>[swab.name]<br><br>")

		if(swab.gsr)
			report.set_info(report.info + ("Residue from a [swab.gsr] bullet detected."))
		else
			report.set_info(report.info + ("No gunpowder residue found."))

	else if(istype(sample(), /obj/item/sample/fibers))
		var/obj/item/sample/fibers/fibers = sample()
		report.name = "Fiber report #[++report_num]: [fibers.name]"
		report.set_info(span_bold("Scanned item:") + "<br>[fibers.name]<br><br>")
		if(fibers.evidence)
			report.set_info("Molecular analysis on provided sample has determined the presence of unique fiber strings.<br><br>")
			for(var/fiber in fibers.evidence)
				report.set_info(report.info + (span_notice("Most likely match for fibers: [fiber]") + "<br><br>"))
		else
			report.set_info(report.info + ("No fibers found."))
	else if(istype(sample(), /obj/item/sample/print))
		report.name = "Fingerprint report #[report_num]: [sample().name]"
		report.set_info(span_bold("Fingerprint analysis report #[report_num]") + ": [sample().name]<br>")
		var/obj/item/sample/print/card = sample()
		if(card.evidence && length(card.evidence))
			report.set_info(report.info + ("Surface analysis has determined unique fingerprint strings:<br><br>"))
			for(var/prints in card.evidence)
				report.set_info(report.info + (span_notice("Fingerprint string: ")))
				if(!is_complete_print(LAZYACCESS(card.evidence, prints)))
					report.set_info(report.info + ("INCOMPLETE PRINT:[LAZYACCESS(card.evidence, prints)]"))
				else
					report.set_info(report.info + ("[prints]"))
				report.set_info(report.info + ("<br>"))
		else
			report.set_info(report.info + ("No information available."))

	if(report)
		if(report.info)
			to_chat(user,report.info)

/obj/machinery/microscope/proc/remove_sample(mob/living/remover) as null
	if(!istype(remover) || remover.incapacitated() || !Adjacent(remover))
		return
	if(!sample())
		to_chat(remover, span_warning("\The [src] does not have a sample in it."))
		return
	to_chat(remover, span_notice("You remove \the [sample()] from \the [src]."))
	sample().forceMove(get_turf(src))
	remover.put_in_hands(sample())
	rel_clear(src, nameof(sample))

CAPABILITIES(/obj/machinery/microscope)
	tabletop(carry = TRUE)
	configure(machine_rules(circuit_type = VARIANT(/obj/item/circuitboard/microscope), maintenance_flags = MACHINE_MAINT_STANDARD_MOVABLE))
	default_parts()
	ref_one(nameof(sample), /obj/item)
	drag_onto(PROC_REF(mousedrop_input))
	op("microscope_insert_sample", item(/obj/item), priority(OP_PRIORITY_DEFAULT - 1), label("Insert sample"), needs(req_is(nameof(sample), FALSE, because = MSG(microscope/sample)), req_held_releasable()), then(PROC_REF(interaction_attackby)))
	op("microscope_examine", hand(), ungated(), priority(OP_PRIORITY_DEFAULT - 1), label("Examine sample"), needs(req_is(nameof(sample), TRUE, because = MSG(microscope/no_sample))), captures(nameof(sample), resume = CANCEL_IF_CHANGED), begins(PROC_REF(examine_text)), wait(2 SECONDS), on_interrupt(PROC_REF(examine_stopped)), then(PROC_REF(examine_done)))
	op("microscope_remove_sample", hand(), ungated(), gesture(GESTURE_ALT), priority(OP_PRIORITY_DEFAULT - 1), label("Remove sample"), passes(), then(PROC_REF(interaction_remove_sample)))

/// The native MouseDrop's actor and arguments, handed over by the engine (drag_onto(), code/engine/lifeforms/input.dm).
/obj/machinery/microscope/proc/mousedrop_input(datum/act/input/A) as text
	if(!handle_sample_drop(A.actor, A.over))
		return INPUT_FALLTHROUGH

/obj/machinery/microscope/proc/handle_sample_drop(mob/user, atom/other) as num
	if(user != other)
		return FALSE
	remove_sample(user)
	return TRUE

/// The look (the draw sweep: from its template).
/obj/machinery/microscope/draw(datum/look/look)
	..()
	look.state("microscope[sample ? "slide" : ""]")

/// the sample this refers to (a relation view: null once it is deleted).
/obj/machinery/microscope/proc/sample() as /obj/item
	return sample
