/obj/structure/disposalpipe/tagger
	name = "package tagger"
	icon_state = "pipe-tagger"
	var/sort_tag = "" as text
	var/partial = 0 as num

/obj/structure/disposalpipe/tagger/proc/updatedesc() as null
	desc = initial(desc)
	if(sort_tag)
		desc += "\nIt's tagging objects with the '[sort_tag]' tag."

/obj/structure/disposalpipe/tagger/proc/updatename() as null
	if(sort_tag)
		name = "[initial(name)] ([sort_tag])"
		return
	name = initial(name)

/obj/structure/disposalpipe/tagger/proc/register_disposal_tagger() as null
	if(sort_tag)
		LAZYADD(GLOB.tagger_locations["[sort_tag]"], get_z(src))
	updatename()
	updatedesc()
	update()
/// Phase 2: leaves the tagger index.
/obj/structure/disposalpipe/tagger/lifecycle_dematerialize()
	. = ..()
	if(sort_tag)
		LAZYREMOVE(GLOB.tagger_locations["[sort_tag]"], get_z(src))

CAPABILITIES(/obj/structure/disposalpipe/tagger)
	setup(PROC_REF(register_disposal_tagger))
	derives(nameof(dpdir), PROC_REF(tagger_ends)) // at init: the pipe's ends follow how it was placed
	op("item", item(/obj/item), label("Use"), then(PROC_REF(interaction_item)))

/// Old attackby.
/obj/structure/disposalpipe/tagger/proc/interaction_item(datum/act/op/A) as num
	var/mob/user = A.actor
	var/obj/item/I = A.held

	if(istype(I, /obj/item/destTagger))
		var/obj/item/destTagger/O = I

		if(O.currTag)// Tag set
			var/current_z = get_z(src)
			if(sort_tag)
				LAZYREMOVE(GLOB.tagger_locations["[sort_tag]"], current_z)
			sort_tag = O.currTag
			LAZYADD(GLOB.tagger_locations["[sort_tag]"], current_z)
			play_sfx(src, SFX_MACHINES_TWOBEEP, 2)
			to_chat(user, span_notice("Changed tag to '[sort_tag]'."))
			updatename()
			updatedesc()
	return OP_PASS

/obj/structure/disposalpipe/tagger/transfer(obj/structure/disposalholder/H)
	if(sort_tag)
		if(partial)
			H.setpartialtag(sort_tag)
		else
			H.settag(sort_tag)
	return ..()

/obj/structure/disposalpipe/tagger/partial //needs two passes to tag
	name = "partial package tagger"
	icon_state = "pipe-tagger-partial"
	partial = 1

/// A tagger is a straight run.
/obj/structure/disposalpipe/tagger/proc/tagger_ends() as num
	return dir | turn(dir, 180)
