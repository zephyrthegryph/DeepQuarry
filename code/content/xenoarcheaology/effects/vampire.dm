/// Modified to work with the Artifact Harvester
/datum/artifact_effect/vampire
	name = "Cultic Vampirism"
	effect_type = EFFECT_VAMPIRE
	var/last_bloodcall = 0 as num
	var/bloodcall_interval = 50 as num
	var/last_eat = 0 as num
	var/eat_interval = 100 as num
	var/charges = 0 as num
	var/list/nearby_mobs //: list(/mob/living)
	var/harvested = FALSE as num

	effect_state = "gravisphere"
	effect_color = "#ff0000"

/datum/artifact_effect/vampire/proc/bloodcall(mob/living/carbon/human/M) as null
	var/atom/holder = get_master_holder()
	if(istype(holder, /obj/item/anobattery))
		holder = holder.loc
		eat_interval = 10 //If we're in an artifact just CRUNCH through those blood piles!
		harvested = 1 //We're in a harvester. We need special handling for this.
	if(isliving(holder.loc))
		holder = holder.loc
	STAMP(src, last_bloodcall, CLOCK_WORLD)
	if(ishuman(M))
		play_sfx(holder, SFX_HALLUCINATIONS_WAIL)

		var/target = pick(M.organs_by_name)
		var/searing = rand(5, 10)
		M.injure(INJURY_BURN, searing / 3, target)
		M.injure(INJURY_BLUNT, searing * 2 / 3, target)
		to_chat(M, span_critical("The skin on your [parse_zone(target)] feels like it's ripping apart, and a stream of blood flies out."))
		var/obj/effect/decal/cleanable/blood/splatter/animated/B = new(M.loc)
		B.set_basecolor(M.species.get_blood_colour(M))
		//legacy .target reference removed (no equivalent on /datum/ai_brain).
		B.add_blooddna(M.dna,M)
		var/blood_to_remove = M.remove_blood(M.blood_share(rand(10,30))) // the units actually taken charge the artifact
		if(harvested)
			charges += blood_to_remove/10 //Anywhere from 1 to 3 charges based on how much it sucks, plus the extra blood puddle.. This means you can reasonably get things from the harvested variant.
			/// In testing, (with it set to effect = 1 aka AURA, it got ~18 charges with 300 anobattery usage, 22% blood loss from the person being drained, and 41 damage to them (plus the resulting 20 asphyxiation from low blood)
			/// I feel like 22% blood loss and 41 damage is a good exchange for 18 charges. If this seems to be too strong later down the line, just  change that /10 above to a /15 (33% less per blood) or /20 (50% less per blood)

/datum/artifact_effect/vampire/DoEffectTouch(mob/user)
	if(world.time - bloodcall_interval*2 > last_bloodcall) //The artifact harvester works by having you massively targeted if you use it as a 'on touch' artifact.
		bloodcall(user) // Due to such, things like the 'harm artifact' will just annihilate you if you set it high enough. This will also annihilate you, but it feels really cheesey, so let's not do that, as DoEffectTouch calls DoEffectAura already.
		// Additionally, it requires the *2 or it will ALWAYS target the person who activated it
	DoEffectAura()

/datum/artifact_effect/vampire/DoEffectAura()
	var/atom/holder = get_master_holder()
	if(istype(holder, /obj/item/anobattery))
		holder = holder.loc
	if(isliving(holder.loc))
		holder = holder.loc
	if(length(nearby_mobs))
		rel_clear(src, nameof(nearby_mobs))
	var/turf/T = get_turf(holder)

	for(var/mob/living/L in exterior_oview(effectrange, T))
		if(!L.stat && L.mind)
			rel_add(src, nameof(nearby_mobs), L)

	if(ELAPSED(src, last_bloodcall, CLOCK_WORLD) >= bloodcall_interval && LAZYLEN(nearby_mobs))
		var/mob/living/carbon/human/M = DEFAULTPICK(nearby_mobs, null)
		if(exterior_dist(M, T) <= effectrange && M.vitality() > 0.6)
			bloodcall(M)
			holder.Beam(M, icon_state = "drainbeam", time = 1 SECOND)

	if(ELAPSED(src, last_eat, CLOCK_WORLD) >= eat_interval)
		var/obj/effect/decal/cleanable/blood/B = locate_in_list(exterior_range(2,holder), /obj/effect/decal/cleanable/blood)
		if(B)
			STAMP(src, last_eat, CLOCK_WORLD)
			B.moveToNullspace()
			if(istype(B, /obj/effect/decal/cleanable/blood/drip))
				charges += 0.25
			else
				charges += 1
				play_sfx(holder, SFX_EFFECTS_SPLAT, extrarange = -3)

			consume(B)

	if(charges >= 10) //Listen, if you have INTENTIONALLY FED THE SPOOKY, SCARY ARTIFACT THAT IS DRAINING YOUR BLOOD, then go ahead and have your spooky reward.
		charges -= 10
		var/manifestation = pick(/obj/item/soulstone, /obj/item/melee/artifact_blade, /obj/item/book/tome, /obj/item/clothing/head/helmet/space/cult, /obj/item/clothing/suit/space/cult, /obj/structure/constructshell, /obj/item/clothing/shoes/cult)
		new manifestation(pick(RANGE_TURFS(1,T)))

	if(charges >= 3)
		if(prob(5))
			charges -= 1
			var/spawn_type = pick(/mob/living/simple_mob/animal/space/bats, /mob/living/simple_mob/creature, /mob/living/simple_mob/faithless)
			new spawn_type(pick(RANGE_TURFS(1,T)))
			play_sfx(holder, SFX_HALLUCINATIONS_GROWL)

	if(charges >= 1 && length(nearby_mobs) && prob(15 * length(nearby_mobs)))
		var/mob/living/L = DEFAULTPICK(nearby_mobs, null)

		holder.Beam(L, icon_state = "drainbeam", time = 1 SECOND)

		L.apply_body_effect(/datum/body_effect/agonize, 5 SECONDS)

	if(charges >= 0.1)
		if(prob(5))
			holder.visible_message(span_alien("[icon2html(holder,exterior_viewers(holder))] \The [holder] gleams a bloody red!"))
			charges -= 0.1

/datum/artifact_effect/vampire/DoEffectPulse()
	DoEffectAura()

CAPABILITIES(/datum/artifact_effect/vampire)
	ref_many(nameof(nearby_mobs))
