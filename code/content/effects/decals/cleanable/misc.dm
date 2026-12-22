/obj/effect/decal/cleanable/generic
	name = "clutter"
	desc = "Someone should clean that up."
	gender = PLURAL
	density = FALSE
	anchored = TRUE
	icon = 'icons/obj/objects.dmi'
	icon_state = "shards"

/obj/effect/decal/cleanable/ash
	name = "ashes"
	desc = "Ashes to ashes, dust to dust, and into space."
	gender = PLURAL
	icon = 'icons/obj/objects.dmi'
	icon_state = "ash"
	anchored = TRUE

CAPABILITIES(/obj/effect/decal/cleanable/ash)
	op("sift_ash", hand(), label("Sift"), then(PROC_REF(interaction_sift_ash)))

/// Old attack_hand: the ash crumbles away into floor dirt.
/obj/effect/decal/cleanable/ash/proc/interaction_sift_ash(datum/act/op/A) as num
	var/mob/user = A.actor
	to_chat(user, span_notice("[src] sifts through your fingers."))
	var/turf/base_turf = get_turf(src)
	if(istype(base_turf, /turf/simulated/floor))
		var/turf/simulated/floor/F = base_turf
		F.dirt += 4
	consume(src, user)
	return TRUE

/obj/effect/decal/cleanable/greenglow
	COOLDOWN_DECLARE(event_cooldown)
	/// Mutex to prevent infinite recursion when propagating radiation pulses
	var/active = null as num|null
	proximity_tracked = TRUE

/// Radiates only while a client is near (the proximity tracker): otherwise the every() parks until one comes near.
CAPABILITIES(/obj/effect/decal/cleanable/greenglow)
	configure(movable_motion(lifecycle_lifetime = 2 MINUTES))
	configure(light_glow(range = 1))
	every(2 SECONDS, then(PROC_REF(greenglow_step)), when = STAT_RELEVANCE)

/obj/effect/decal/cleanable/greenglow/proc/greenglow_step(datum/act/timer/A) as null
	radiate()

/obj/effect/decal/cleanable/greenglow/proc/radiate() as null
	if(active)
		return
	if(!COOLDOWN_FINISHED(src, event_cooldown))
		return
	active = TRUE
	radiation_pulse(
		src,
		max_range = 5,
		threshold = RAD_LIGHT_INSULATION,
		chance = URANIUM_IRRADIATION_CHANCE,
		strength = 2
	)
	COOLDOWN_START(src, event_cooldown, 1.5 SECONDS)
	active = FALSE

/obj/effect/decal/cleanable/dirt
	name = "dirt"
	desc = "Someone should clean that up."
	gender = PLURAL
	density = FALSE
	anchored = TRUE
	icon = 'icons/effects/effects.dmi'
	icon_state = "dirt"
	mouse_opacity = 0
	var/delete_me = FALSE as num

CAPABILITIES(/obj/effect/decal/cleanable/dirt)
	param(nameof(dirt_level), pos = 2)
	setup(PROC_REF(settle_on_tile), mapload = TRUE)

/// How dirty the tile becomes (its constructor param).
/obj/effect/decal/cleanable/dirt/var/dirt_level //: num|null

/// Dirt sets its tile's dirt level and merges with the dirt already there (setup hook): QDEL when another dirt took its place.
/obj/effect/decal/cleanable/dirt/proc/settle_on_tile(mapload as num) as num
	if(delete_me)
		return INITIALIZE_HINT_QDEL
	var/turf/simulated/our_turf = src.loc
	if(our_turf && istype(our_turf) && our_turf.can_dirty)
		our_turf.dirt = clamp(max(age ? (dirt_level ? dirt_level : 101) : our_turf.dirt, our_turf.dirt), 0, 101)
		if(mapload && !our_turf.dirt)
			our_turf.dirt = rand(51, 100)
		var/calcalpha = our_turf.dirt > 50 ? min((our_turf.dirt - 50) * 5, 255) : 0
		var/alreadyfound = FALSE
		for (var/obj/effect/decal/cleanable/dirt/alreadythere in turf_contents_of_type(our_turf, /obj/effect/decal/cleanable/dirt)) //in case of multiple
			if (alreadythere == src)
				continue
			else if (alreadyfound)
				if(!(alreadythere.flags & ATOM_INITIALIZED))
					delete_me = TRUE
				else
					consume(alreadythere)
				continue
			alreadyfound = TRUE
			alreadythere.set_alpha(calcalpha) //don't need to constantly recalc for all of them in it because it'll just max if a non-persistent dirt overlay gets added, and then the new dirt overlay will be deleted
		if (alreadyfound)
			return INITIALIZE_HINT_QDEL
		set_alpha(calcalpha)
	return INITIALIZE_HINT_NORMAL

/obj/effect/decal/cleanable/flour
	name = "flour"
	desc = "It's still good. Four second rule!"
	gender = PLURAL
	density = FALSE
	anchored = TRUE
	icon = 'icons/effects/effects.dmi'
	icon_state = "flour"

/obj/effect/decal/cleanable/greenglow
	name = "glowing goo"
	desc = "Jeez. I hope that's not for lunch."
	gender = PLURAL
	density = FALSE
	anchored = TRUE
	icon = 'icons/effects/effects.dmi'
	icon_state = "greenglow"

/obj/effect/decal/cleanable/cobweb
	name = "cobweb"
	desc = "Somebody should remove that."
	density = FALSE
	anchored = TRUE
	plane = OBJ_PLANE
	icon = 'icons/effects/effects.dmi'
	icon_state = "cobweb1"

/obj/effect/decal/cleanable/molten_item
	name = "gooey grey mass"
	desc = "It looks like a melted... something."
	density = FALSE
	anchored = TRUE
	plane = OBJ_PLANE
	icon = 'icons/obj/chemical.dmi'
	icon_state = "molten"

/obj/effect/decal/cleanable/cobweb2
	name = "cobweb"
	desc = "Somebody should remove that."
	density = FALSE
	anchored = TRUE
	plane = OBJ_PLANE
	icon = 'icons/effects/effects.dmi'
	icon_state = "cobweb2"

//Vomit (sorry)
/obj/effect/decal/cleanable/vomit
	name = "vomit"
	desc = "Gosh, how unpleasant."
	gender = PLURAL
	density = FALSE
	anchored = TRUE
	icon = 'icons/effects/blood.dmi'
	icon_state = "vomit_1"
	random_icon_states = list("vomit_1", "vomit_2", "vomit_3", "vomit_4")

/obj/effect/decal/cleanable/vomit/old
	name = "crusty dried vomit"
	desc = "You try not to look at the chunks, and fail."

CAPABILITIES(/obj/effect/decal/cleanable/vomit/old)
	owns_many(nameof(viruses), /datum/affliction/contagion, starts = PROC_REF(make_old_virus))

/// Old vomit is crusty (rolls(), after the base's pick).
/obj/effect/decal/cleanable/vomit/old/roll_icon_state(datum/roller/R)
	return "[..()]-old"

/// Old vomit often carries a random virus (owns_many(starts =)).
/obj/effect/decal/cleanable/vomit/old/proc/make_old_virus(current /*: list(/datum|path)|null */) as /list /*returns: list(/datum/affliction/contagion/engineered/random)*/
	if(prob(65))
		return list(new /datum/affliction/contagion/engineered/random(rand(2, 4), rand(7, 9), 4))

/obj/effect/decal/cleanable/vomit/old/Crossed(mob/living/carbon/human/perp)
	return // Don't spread our viruses

/obj/effect/decal/cleanable/blood/old
	dryname = "nasty dried blood"
	drydesc = "Why hasn't anyone cleaned this up yet?"

CAPABILITIES(/obj/effect/decal/cleanable/blood/old)
	owns_many(nameof(viruses), /datum/affliction/contagion, starts = PROC_REF(make_old_virus))
	setup(PROC_REF(age_blood))

/// Old blood often carries a random virus (owns_many(starts =)).
/obj/effect/decal/cleanable/blood/old/proc/make_old_virus(current /*: list(/datum|path)|null */) as /list /*returns: list(/datum/affliction/contagion/engineered/random)*/
	if(prob(75))
		return list(new /datum/affliction/contagion/engineered/random(rand(2, 4), rand(7, 9), 4))

/obj/effect/decal/cleanable/blood/old/proc/age_blood() as null
	set_basecolor(get_random_colour(rand(0, 1)))
	dry()

/obj/effect/decal/cleanable/blood/old/Crossed(mob/living/carbon/human/perp)
	return

/obj/effect/decal/cleanable/tomato_smudge
	name = "tomato smudge"
	desc = "It's red."
	density = FALSE
	anchored = TRUE
	icon = 'icons/effects/tomatodecal.dmi'
	icon_state = "tomato_floor1"
	random_icon_states = list("tomato_floor1", "tomato_floor2", "tomato_floor3")

/obj/effect/decal/cleanable/egg_smudge
	name = "smashed egg"
	desc = "Seems like this one won't hatch."
	density = FALSE
	anchored = TRUE
	icon = 'icons/effects/tomatodecal.dmi'
	icon_state = "smashed_egg1"
	random_icon_states = list("smashed_egg1", "smashed_egg2", "smashed_egg3")

/obj/effect/decal/cleanable/pie_smudge //honk
	name = "smashed pie"
	desc = "It's pie cream from a cream pie."
	density = FALSE
	anchored = TRUE
	icon = 'icons/effects/tomatodecal.dmi'
	icon_state = "smashed_pie"
	random_icon_states = list("smashed_pie")

/obj/effect/decal/cleanable/fruit_smudge
	name = "smudge"
	desc = "Some kind of fruit smear."
	density = FALSE
	anchored = TRUE
	icon = 'icons/effects/blood.dmi'
	icon_state = "mfloor1"
	random_icon_states = list("mfloor1", "mfloor2", "mfloor3", "mfloor4", "mfloor5", "mfloor6", "mfloor7")

/obj/effect/decal/cleanable/confetti
	name = "confetti"
	desc = "Tiny bits of colored paper thrown about for the janitor to enjoy!"
	gender = PLURAL
	density = FALSE
	anchored = TRUE
	icon = 'icons/effects/effects.dmi'
	icon_state = "confetti"

MSG_DEF_SELF(confetti/pick_confetti_begins, span_notice("You start to meticulously pick up the confetti."))

CAPABILITIES(/obj/effect/decal/cleanable/confetti)
	op("pick_confetti", hand(), label("Pick up"), begins(MSG(confetti/pick_confetti_begins)), wait(6 SECONDS), then(PROC_REF(attack_hand_timed_done)))

/obj/effect/decal/cleanable/confetti/proc/attack_hand_timed_done(datum/act/op/A) as null
	consume(src)

