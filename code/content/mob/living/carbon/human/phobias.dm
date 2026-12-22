
/// MED-6: someone with no phobias has nothing to fear. (A phobic mob keeps scanning its view.)
/mob/living/carbon/human/proc/life_phobias_due() as /list /*returns: list(text)*/
	return src.phobias

/mob/living/carbon/human/proc/life_phobias(datum/seq_frame/life/F) as null
	if(!src.phobias)
		return
	if(src.phobias & NYCTOPHOBIA)
		var/turf/T = get_turf(src)
		var/brightness = T.get_lumcount()
		if(brightness < 0.2)
			src.status_set(STAT_FEAR, min((src.status_units(STAT_FEAR) + 3), 102))
	if(src.phobias & ARACHNOPHOBIA)
		for (var/mob/living/simple_mob/animal/giant_spider/S in exterior_viewers(src, null))
			if(!istype(S) || S.stat)
				continue
			src.status_set(STAT_FEAR, min((src.status_units(STAT_FEAR) + 6), 102))
	if(src.phobias & HEMOPHOBIA)
		for(var/obj/effect/decal/cleanable/blood/B in exterior_seen(7, src))
			if(istype(B, /obj/effect/decal/cleanable/blood/oil) || istype(B, /obj/effect/decal/cleanable/blood/tracks) || istype(B, /obj/effect/decal/cleanable/blood/gibs/robot))
				continue
			src.status_set(STAT_FEAR, min((src.status_units(STAT_FEAR) + 2), 102))
		for(var/turf/simulated/floor/water/blood/T in exterior_seen(7, src))
			src.status_set(STAT_FEAR, min((src.status_units(STAT_FEAR) + 2), 102))
	if(src.phobias & THALASSOPHOBIA)
		var/turf/T = get_turf(src)
		if(istype(T,/turf/simulated/floor/water/underwater) || istype(T,/turf/simulated/floor/water/deep))
			src.status_set(STAT_FEAR, min((src.status_units(STAT_FEAR) + 4), 102))
	if(src.phobias & CLAUSTROPHOBIA_MINOR)
		if(!isturf(src.loc))
			if(!istype(src.loc,/obj/belly) && !istype(src.loc,/obj/item/holder/micro))
				src.status_set(STAT_FEAR, min((src.status_units(STAT_FEAR) + 3), 102))
	if(src.phobias & CLAUSTROPHOBIA_MAJOR) //Also activated inside of a belly
		if(!isturf(src.loc))
			if(!istype(src.loc,/obj/item/holder/micro))
				src.status_set(STAT_FEAR, min((src.status_units(STAT_FEAR) + 3), 102))
	if(src.phobias & ANATIDAEPHOBIA)
		for (var/mob/living/simple_mob/animal/space/goose/G in exterior_viewers(src, null))
			if(!istype(G) || G.stat)
				continue
			src.status_set(STAT_FEAR, min((src.status_units(STAT_FEAR) + 3), 102))
		for (var/mob/living/simple_mob/animal/sif/duck/D in exterior_viewers(src, null))
			if(!istype(D) || D.stat)
				continue
			src.status_set(STAT_FEAR, min((src.status_units(STAT_FEAR) + 3), 102))
		for(var/obj/item/bikehorn/rubberducky/R in exterior_seen(7, src))
			if(!istype(R))
				continue
			src.status_set(STAT_FEAR, min((src.status_units(STAT_FEAR) + 2), 102))
	if(src.phobias & AGRAVIAPHOBIA)
		if(STATE_GET(src, mob_misc, is_floating))
			src.status_set(STAT_FEAR, min((src.status_units(STAT_FEAR) + 4), 102))
