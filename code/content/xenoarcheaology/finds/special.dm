//endless reagents!
/obj/item/reagent_containers/glass/replenishing
	var/spawning_id //: text|null

CAPABILITIES(/obj/item/reagent_containers/glass/replenishing)
	rolls(nameof(spawning_id), PROC_REF(roll_spawning_id))
	every(2 SECONDS, then(PROC_REF(replenishing_step)))

/// The reagent it replenishes: any reagent not on the obtainable blacklist (ten tries, as before).
/obj/item/reagent_containers/glass/replenishing/proc/roll_spawning_id(datum/roller/R) as text
	var/list/chems = SSchemistry.ready().chemical_reagents
	for(var/x in 1 to 10)
		var/new_chem = R.choose(chems)
		if(!(new_chem in GLOB.obtainable_chemical_blacklist))
			return new_chem

/obj/item/reagent_containers/glass/replenishing/proc/replenishing_step(datum/act/timer/A) as null
	reagents.add_reagent(spawning_id, 0.3)

//a talking gas mask!
/obj/item/clothing/mask/gas/poltergeist
	var/list/heard_talk //: list(null|text)
	var/last_twitch = 0 as num
	var/max_stored_messages = 100 as num
	/// Is it worn and has it something to say? The echo every() below runs while it is.
	var/echoing = FALSE as num


CAPABILITIES(/obj/item/clothing/mask/gas/poltergeist)
	every(2 SECONDS, then(PROC_REF(poltergeist_step)), when = nameof(echoing))

/// Echoes what it heard through its wearer every 2 s while worn by someone with something to say
/// (hearing or being put on starts it); otherwise it sleeps.
/obj/item/clothing/mask/gas/poltergeist/proc/poltergeist_step(datum/act/A) as null
	if(!length(heard_talk) || !isliving(src.loc))
		set_echoing(FALSE)
		return
	if(length(heard_talk) && isliving(src.loc) && prob(10))
		var/mob/living/M = src.loc
		M.say(DEFAULTPICK(heard_talk, null))

/obj/item/clothing/mask/gas/poltergeist/hear_talk(mob/M, list/message_pieces /*: list(/datum/multilingual_say_piece) */, verb as text)
	..()
	if(length(heard_talk) > max_stored_messages)
		var/forgotten_message = DEFAULTPICK(heard_talk, null)
		LAZYREMOVE(heard_talk, forgotten_message)
	var/heard_message = multilingual_to_message(message_pieces)
	LAZYADD(heard_talk, heard_message)
	if(isliving(loc))
		set_echoing(TRUE)
	if(isliving(src.loc) && ELAPSED(src, last_twitch, CLOCK_WORLD) > 5 SECONDS)
		STAMP(src, last_twitch, CLOCK_WORLD)

//a vampiric statuette
//todo: cult integration
/obj/item/vampiric
	name = "statuette"
	icon_state = "statuette"
	icon = 'icons/obj/xenoarchaeology.dmi'
	var/charges = 0 as num
	var/list/nearby_mobs //: list(/mob/living)
	var/last_bloodcall = 0 as num
	var/bloodcall_interval = 50 as num
	var/last_eat = 0 as num
	var/eat_interval = 100 as num
	var/wight_check_index = 1 as num
	var/list/shadow_wights //: list(/obj/effect/shadow_wight)

CAPABILITIES(/obj/item/vampiric)
	owns_many(nameof(shadow_wights))
	every(2 SECONDS, then(PROC_REF(vampiric_step)))
	ref_many(nameof(nearby_mobs))

/// Acts only while a player is near; with none near, the run does nothing.
/obj/item/vampiric/proc/vampiric_step(datum/act/timer/A) as null
	if(!mob_near(world.view, TRUE))
		return
	//see if we've identified anyone nearby
	if(ELAPSED(src, last_bloodcall, CLOCK_WORLD) > bloodcall_interval && length(nearby_mobs))
		var/mob/living/carbon/human/M = pop(nearby_mobs)
		if((M in exterior_seen(7,src)) && M.vitality() > 0.6)
			if(prob(50))
				bloodcall(M)
				rel_add(src, nameof(nearby_mobs), M)

	//suck up some blood to gain power
	if(ELAPSED(src, last_eat, CLOCK_WORLD) > eat_interval)
		var/obj/effect/decal/cleanable/blood/B = locate_in_list(exterior_range(2,src), /obj/effect/decal/cleanable/blood)
		if(B)
			STAMP(src, last_eat, CLOCK_WORLD)
			B.moveToNullspace()
			if(istype(B, /obj/effect/decal/cleanable/blood/drip))
				charges += 0.25
			else
				charges += 1
				play_sfx(src, SFX_EFFECTS_SPLAT, extrarange = -3)

	//use up stored charges
	if(charges >= 10)
		charges -= 10
		var/new_object = pick(/obj/item/soulstone, /obj/item/melee/artifact_blade, /obj/item/book/tome, /obj/item/clothing/head/helmet/space/cult, /obj/item/clothing/suit/space/cult, /obj/structure/constructshell, /obj/item/clothing/shoes/cult)
		new new_object(pick(RANGE_TURFS(1,src)))
		play_sfx(src, SFX_EFFECTS_GHOST)

	if(charges >= 3)
		if(prob(5))
			charges -= 1
			var/spawn_type = pick(/mob/living/simple_mob/creature)
			new spawn_type(pick(RANGE_TURFS(1,src)))
			play_sfx(src, SFX_HALLUCINATIONS_GROWL)

	if(charges >= 1)
		if(length(shadow_wights) < 5 && prob(5))
			rel_add(src, nameof(shadow_wights), new /obj/effect/shadow_wight(src.loc))
			play_sfx(src, SFX_EFFECTS_GHOST)
			charges -= 0.1

	if(charges >= 0.1)
		if(prob(5))
			src.visible_message(span_red("[icon2html(src,exterior_viewers(src))] [src]'s eyes glow ruby red for a moment!"))
			charges -= 0.1

	//check on our shadow wights
	if(length(shadow_wights))
		wight_check_index++
		if(wight_check_index > length(shadow_wights))
			wight_check_index = 1

		var/obj/effect/shadow_wight/W = LAZYACCESS(shadow_wights, wight_check_index)
		if(isnull(W))
			own_take_member(src, nameof(shadow_wights), W)
		else if(isnull(W.loc))
			rel_take(src, nameof(shadow_wights), W)
		else if(exterior_dist(W, src) > 10)
			rel_take(src, nameof(shadow_wights), W)

/obj/item/vampiric/hear_talk(mob/M, list/message_pieces /*: list(/datum/multilingual_say_piece) */, verb as text)
	..()
	if(ELAPSED(src, last_bloodcall, CLOCK_WORLD) >= bloodcall_interval && (M in exterior_seen(7, src)))
		bloodcall(M)

/obj/item/vampiric/proc/bloodcall(mob/living/carbon/human/M) as null
	STAMP(src, last_bloodcall, CLOCK_WORLD)
	if(istype(M))
		play_sfx(src, SFX_HALLUCINATIONS_WAIL)
		rel_add(src, nameof(nearby_mobs), M)

		var/target = length(M.organs_by_name) ? pick(M.organs_by_name) : null
		M.injure(INJURY_CUT, rand(5, 10), target, src)
		to_chat(M, span_red("The skin on your [parse_zone(target)] feels like it's ripping apart, and a stream of blood flies out."))
		var/obj/effect/decal/cleanable/blood/splatter/animated/B = new(M.loc)
		//legacy .target reference removed (no equivalent on /datum/ai_brain).
		B.add_blooddna(M.dna,M)
		M.remove_blood(M.blood_share(rand(25,50)))

//animated blood 2 SPOOKY
/obj/effect/decal/cleanable/blood/splatter/animated
	var/tmp/turf/target_turf
	var/atom/loc_last_process

CAPABILITIES(/obj/effect/decal/cleanable/blood/splatter/animated)
	setup(PROC_REF(splatter_animated_setup))
	every(2 SECONDS, then(PROC_REF(animated_blood_step)), when = nameof(target_turf))
	ref_one(nameof(target_turf))
	ref_one(nameof(loc_last_process), /atom)

/obj/effect/decal/cleanable/blood/splatter/animated/proc/splatter_animated_setup() as null
	rel_set(src, nameof(loc_last_process), src.loc)

/// Crawls toward its target turf every 2 s (every() gated on target_turf); arrived, it does nothing.
/obj/effect/decal/cleanable/blood/splatter/animated/proc/animated_blood_step(datum/act/timer/A) as null
	if(!target_turf())
		return
	if(target_turf() && src.loc != target_turf())
		step_towards(src,target_turf())
		if(src.loc == loc_last_process)
			rel_clear(src, nameof(target_turf))
		rel_set(src, nameof(loc_last_process), src.loc)

		//leave some drips behind
		if(prob(50))
			var/obj/effect/decal/cleanable/blood/drip/D = new(src.loc)
			D.init_forensic_data().merge_blooddna(forensic_data)
			if(prob(50))
				D = new(src.loc)
				D.init_forensic_data().merge_blooddna(forensic_data)
				if(prob(50))
					D = new(src.loc)
					D.init_forensic_data().merge_blooddna(forensic_data)

/obj/effect/shadow_wight
	name = "shadow wight"
	icon = 'icons/mob/mob.dmi'
	icon_state = "shade"
	density = TRUE

CAPABILITIES(/obj/effect/shadow_wight)
	every(2 SECONDS, then(PROC_REF(shadow_wight_step)))

/// Acts only while a player is near; with none near, the run does nothing.
/obj/effect/shadow_wight/proc/shadow_wight_step(datum/act/timer/A) as num
	if(!mob_near(world.view, TRUE))
		return
	if(src.loc)
		src.forceMove(get_turf(pick(exterior_orange(1,src))))
		var/mob/living/carbon/M = locate_within(src.loc, /mob/living/carbon)
		if(M)
			play_sfx(src, SFX_HALLUCINATIONS_VOICES)
			to_chat(M, span_cult("The [src] phases right into your body, your entire form feeling cold and numb!")) //You just had a ghost possess / take residence you...YEAH, it's going to be alarming!
			act_message(M, null, others = span_cult("%U%'s body glows bright red for a moment as glyphs spread across their form!")) //Let's try something fancy.
			M.status_at_least(STAT_SLEEPING, rand(5, 10))

			src.moveToNullspace()
	else
		consume(src) //Let's not just sit in nullspace forever, yeah?
		return PROCESS_KILL

/obj/effect/shadow_wight/Bump(atom/obstacle)
	to_chat(obstacle, span_red("You feel a chill run down your spine!"))

/obj/item/clothing/mask/gas/poltergeist/equipped(mob/user, slot as text)
	. = ..()
	if(length(heard_talk))
		set_echoing(TRUE)

/// Accessor for the target_turf var.
/obj/effect/decal/cleanable/blood/splatter/animated/proc/target_turf() as /turf
	return target_turf
