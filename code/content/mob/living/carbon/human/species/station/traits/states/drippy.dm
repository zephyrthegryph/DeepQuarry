/datum/trait_state/drippy
	var/drip_chance = 5 as num
	var/blood_color = "#A10808" as text

/datum/trait_state/drippy/attach()
	..()
	observe(owner, /datum/notice/human_dna_finalized, src, then(PROC_REF(create_color)))

/datum/trait_state/drippy/life_tick()
	var/mob/living/living_guy = owner
	if(QDELETED(living_guy))
		return
	if(!prob(drip_chance))
		return
	if(isbelly(living_guy.loc))
		return
	var/turf/T = get_turf(living_guy.loc)
	if(!isturf(T))
		return
	var/obj/effect/decal/cleanable/blood/B
	var/decal_type = /obj/effect/decal/cleanable/blood/splatter

	// Are we dripping or splattering?
	var/list/drips /*: list(text) */ = list()
	// Only a certain number of drips (or one large splatter) can be on a given turf.
	for(var/obj/effect/decal/cleanable/blood/drip/drop in turf_contents_of_type(T, /obj/effect/decal/cleanable/blood/drip))
		drips |= drop.drips
		consume(drop)
	if(drips.len < 4)
		decal_type = /obj/effect/decal/cleanable/blood/drip

	// Find a blood decal or create a new one.
	B = locate_on(T, decal_type)
	if(!B)
		B = new decal_type(T)

	var/obj/effect/decal/cleanable/blood/drip/drop = B
	if(istype(drop) && drips && drips.len)
		drop.include_drips(drips)

	B.set_basecolor(blood_color)
	if(istype(B, drop)) //We're a drop.
		B.name = "drips of something"
	else //We're a puddle.
		B.name = "puddle of something"
	B.desc = "It's thick and gooey. Perhaps it's the chef's cooking?"
	B.set_dryname("dried something")
	B.set_drydesc("It's dry and crusty. The janitor isn't doing their job.")
	assign_fluorescent(B, 0)
	B.set_invisibility(INVISIBILITY_NONE)

/datum/trait_state/drippy/proc/create_color(datum/act/notice/A) as null
	SHOULD_NOT_SLEEP(TRUE)
	if(ishuman(owner))
		var/mob/living/carbon/human/temp_human = owner
		blood_color = temp_human.looks.skin_color

/// Trait system: dripping.
/// One Life step per cycle while attached (doc/rewrite/archive/retirement_log.md L1).
/datum/trait_state/drippy/seq_steps(datum/sequence/seq)
	if(!istype(seq, /datum/sequence/life))
		return null
	return list(seq_step(PROC_REF(life_tick), after = list(LIFE_INPUT, "life_type_pre"), key = "life_trait_drippy", when = list("placed", "!in_stasis", "alive")))
