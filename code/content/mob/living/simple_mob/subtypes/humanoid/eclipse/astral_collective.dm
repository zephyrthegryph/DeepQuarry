/mob/living/simple_mob/humanoid/astral_collective
	name = "Astral Collective Unit"
	tt_desc = "E Homo sapiens"
	desc = "An armored hostile."
	icon = 'icons/mob/eclipse.dmi'
	icon_state = "medi"
	icon_living = "medi"
	icon_dead = "medi"
	taser_kill = 0
	movement_cooldown = 0

	status_flags = 0

	response_help = "pokes"
	response_disarm = "shoves"
	response_harm = "hits"

	endurance = 100
	harm_intent_damage = 0
	melee_damage_lower = 25
	melee_damage_upper = 25
	melee_attack_delay = 1.25 SECONDS
	evasion = 20
	attack_injury_kind = INJURY_CUT
	attacktext = list("slashed", "stabbed")
	projectile_dispersion = 0

	pass_flags = PASSTABLE //mostly for the melee mobs.

	min_oxy = 0
	max_oxy = 0
	min_tox = 0
	max_tox = 0
	min_co2 = 0
	max_co2 = 0
	min_n2 = 0
	max_n2 = 0
	minbodytemp = 0
	heat_damage_per_tick = 0

	movement_cooldown = 3

	projectilesound = SFX_WEAPONS_GUNSHOT_LIGHT


	special_attack_cooldown = 15 SECONDS
	special_attack_min_range = 0
	special_attack_max_range = 14

	swallowTime = 3 SECONDS
	vore_active = 1
	vore_bump_chance = 10
	vore_stomach_name = "Stomach"
	vore_default_item_mode = IM_DIGEST
	vore_pounce_chance = 50
	vore_pounce_cooldown = 10
	vore_pounce_successrate	= 75
	vore_pounce_falloff = 0
	vore_pounce_maxhealth = 100
	vore_standing_too = TRUE

	movement_cooldown = 0

	loot_list = list(/obj/item/slime_extract/sepia  = 75,
		/obj/item/bone/skull = 100,
		/obj/item/seeds/random = 60,
		/obj/random/powercell = 20,
		/obj/random/medical/pillbottle = 7,
		/obj/random/firstaid = 3,
		/obj/random/grenade/box = 5,
		/obj/random/tool/power = 30,
		/obj/random/tool/alien = 20,
		/obj/random/tech_supply/component/nofail = 40,
		/obj/random/medical = 12,
		/obj/random/cash/big = 25,
		/obj/random/material = 60,
		/obj/random/material/refined = 50,
		/obj/random/material/precious = 40,
		/obj/random/janusmodule = 3,
		/obj/item/slime_extract/bluespace = 10,
		/obj/item/slime_extract/ruby = 10,
		/obj/item/slime_extract/sapphire = 10,
		/obj/item/stock_parts/scanning_module = 25,
		/obj/item/stock_parts/micro_laser = 25,
		/obj/item/stock_parts/capacitor = 25,
		/obj/item/stock_parts/manipulator = 25,
		/obj/item/stock_parts/matter_bin = 25,
		/obj/item/assembly/signaler/anomaly/flux = 7,
		/obj/item/assembly/signaler/anomaly/bluespace = 7,
		/obj/item/assembly/signaler/anomaly/grav = 7,
		/obj/item/assembly/signaler/anomaly/dimensional = 7,
		/obj/item/assembly/signaler/anomaly/bioscrambler = 7,
		/obj/item/assembly/signaler/anomaly/hallucination = 7,
		/obj/item/assembly/signaler/anomaly/pyro = 7,
		/obj/item/assembly/signaler/anomaly/weather = 7,
		)



/datum/category_item/catalogue/fauna/astralcollective
	name = "Astral Collective"
	desc = "A faction that lingers upon and beyond the frontier of space. Abnormal obsessive over precursor technology and \
	things that seem abnormal."
	value = CATALOGUER_REWARD_EASY

/// The body effect its experiment gave it (rolls()).
/mob/living/simple_mob/humanoid/astral_collective/var/experiment_effect //: text|null

/// The swift ones came out smaller, the titans bigger (rolls()).
/mob/living/simple_mob/humanoid/astral_collective/proc/experiment_size(datum/roller/R) as num
	switch(experiment_effect)
		if(/datum/body_effect/astralcollect_swift)
			return size_multiplier - 0.4
		if(/datum/body_effect/astralcollect_titan)
			return size_multiplier + 0.5
	return size_multiplier

/datum/body_effect/astralcollect_swift
	stacks = MODIFIER_STACK_FORBID
	factors = alist(STAT_SLOWDOWN = -0.5, STAT_EVASION = 20)

/datum/body_effect/astralcollect_regen
	stacks = MODIFIER_STACK_FORBID
	tick_interval = 2 SECONDS
	mob_overlay_state = "pink_sparkles"

/datum/body_effect/astralcollect_regen/on_tick(mob/living/L)
	L.mend(TREAT_TISSUE_REPAIR, 8)
	L.mend(TREAT_BURN_CARE, 8)
	L.mend(TREAT_PLATING_REPAIR, 8)
	L.mend(TREAT_WIRING_REPAIR, 8)
	L.mend(TREAT_ANTITOXIN, 8)
	L.mend(TREAT_OXYGENATION, 8)
	L.mend(TREAT_GENETIC_REPAIR, 8)

/datum/body_effect/astralcollect_titan
	stacks = MODIFIER_STACK_FORBID
	factors = alist(STAT_SLOWDOWN = 3, STAT_ENDURANCE_MULT = 1.5)

/datum/body_effect/astralcollect_mistake
	stacks = MODIFIER_STACK_FORBID
	mob_overlay_state = "poisoned"
	factors = alist(STAT_SLOWDOWN = 1, STAT_INCOMING_ALL = 1.35, STAT_ENDURANCE_MULT = 0.75)

/datum/body_effect/astralcollect_solar
	stacks = MODIFIER_STACK_FORBID
	mob_overlay_state = "red_electricity_constant"
	factors = alist(STAT_INCOMING_THERMAL = 0.7)

/datum/body_effect/astralcollect_lunar
	stacks = MODIFIER_STACK_FORBID
	mob_overlay_state = "blue_electricity_constant"
	factors = alist(STAT_INCOMING_PHYSICAL = 0.7)

/datum/body_effect/aura/astralcollect_church
	mob_overlay_state = "redspace_aura"
	factors = alist(STAT_INCOMING_PHYSICAL = 0.6, STAT_INCOMING_THERMAL = 0.6)

/mob/living/simple_mob/humanoid/astral_collective/purity
	name = "Astral Collective Purity"
	desc = "A strange living bioweapon"
	icon_state = "purity"
	icon_living = "purity"
	melee_damage_lower = 32 //25ish with explo voidsuit
	melee_damage_upper = 32
	attack_armor_pen = 20
	melee_attack_delay = 1.5 SECONDS

	endurance = 100

	special_attack_cooldown = 7 SECONDS
	special_attack_min_range = 0
	special_attack_max_range = 2

/mob/living/simple_mob/humanoid/astral_collective/purity/do_special_attack(atom/A, stance as num|text)
	play_sfx(src, SFX_EFFECTS_GHOST2)
	for(var/mob/living/M in exterior_orange(src, 2))
		if(M.get_ear_protection() == 0)
			M.status_at_least(STAT_CONFUSED, 10)


//the basic ranged mobs
/mob/living/simple_mob/humanoid/astral_collective/ranged
	name = "Astral Collective Unit"
	projectile_accuracy = 10
	needs_reload = TRUE
	special_attack_cooldown = 10 SECONDS
	reload_max = 7
	reload_time = 1.5 SECONDS
	ranged_cooldown = 65
	projectiletype = /obj/item/projectile/energy/astral_collective/basic

/mob/living/simple_mob/humanoid/astral_collective/ranged/do_special_attack(atom/A, stance as num|text)
	switch(experiment_effect)
		if(/datum/body_effect/astralcollect_swift)
			burn_beam(A)
		if(/datum/body_effect/astralcollect_regen)
			heal_beam(A)
		if(/datum/body_effect/astralcollect_titan)
			brute_beam(A)
		if(/datum/body_effect/astralcollect_mistake)
			mend(TREAT_TISSUE_REPAIR, 40)
			mend(TREAT_BURN_CARE, 40)

//snake creature
/mob/living/simple_mob/humanoid/astral_collective/ranged/noodle
	desc = "A naga wrapped up in strange glowing armour."
	icon_state = "noodle"
	icon_living = "noodle"

//taur creature
/mob/living/simple_mob/humanoid/astral_collective/ranged/taur
	desc = "A quadrapel creature with expirmental gear."
	icon_state = "taur"
	icon_living = "taur"
	endurance = 125

	special_attack_cooldown = 20 SECONDS
	reload_max = 15
	reload_time = 3.5 SECONDS
	ranged_cooldown = 85
	movement_cooldown = 1

//teshari
/mob/living/simple_mob/humanoid/astral_collective/ranged/tesh
	desc = "A teshari contained within prototype equipment."
	icon_state = "tesh"
	icon_living = "tesh"
	endurance = 50

	special_attack_cooldown = 5 SECONDS
	reload_max = 2
	reload_time = 2 SECONDS
	ranged_cooldown = 40
	movement_cooldown = -1

//cannine
/mob/living/simple_mob/humanoid/astral_collective/ranged/wolf
	desc = "A humanoid armored cannine folk."
	icon_state = "wolf"
	icon_living = "wolf"
	special_attack_cooldown = 13 SECONDS
	reload_max = 5
	reload_time = 0.5 SECONDS
	ranged_cooldown = 70

//lizard
/mob/living/simple_mob/humanoid/astral_collective/ranged/lizard
	desc = "A humanoid heavily armoured lizardfolk."
	icon_state = "breacher"
	icon_living = "breacher"
	endurance = 150

	needs_reload = FALSE
	special_attack_cooldown = 20 SECONDS
	ranged_cooldown = 90
	movement_cooldown = 5

//zaddat
/mob/living/simple_mob/humanoid/astral_collective/ranged/zaddat
	desc = "An armoured zaddat."
	icon_state = "zaddat"
	icon_living = "zaddat"
	needs_reload = FALSE
	special_attack_cooldown = 6 SECONDS
	ranged_cooldown = 30

/mob/living/simple_mob/humanoid/astral_collective/ranged/zaddat/bullet_act(obj/item/projectile/Proj)
	if(!Proj)
		return
	if(prob(60))
		visible_message(span_boldwarning(span_orange("[Proj] is blocked by the shield.")))
		if(Proj.firer)
			ai_brain.react_to_attack(Proj.firer)
		return
	else
		..()

/mob/living/simple_mob/humanoid/astral_collective/proc/heal_beam(atom/target) as num
	if(!target)
		return FALSE
	for(var/mob/living/L in exterior_orange(src, 5))
		if(IIsAlly(L))
			Beam(L, icon_state = "g_beam", time = 2.5 SECONDS, maxdistance = INFINITY)
			L.mend(TREAT_TISSUE_REPAIR, 30)
			L.mend(TREAT_BURN_CARE, 30)
			L.mend(TREAT_PLATING_REPAIR, 30)
			L.mend(TREAT_WIRING_REPAIR, 30)

/mob/living/simple_mob/humanoid/astral_collective/proc/burn_beam(atom/target) as num
	if(!target)
		return FALSE
	for(var/mob/living/L in exterior_orange(src, 5))
		if(IIsAlly(L))
			Beam(L, icon_state = "g_beam", time = 2.5 SECONDS, maxdistance = INFINITY)
			L.apply_body_effect(/datum/body_effect/astralcollect_solar, null, src)

/mob/living/simple_mob/humanoid/astral_collective/proc/brute_beam(atom/target) as num
	if(!target)
		return FALSE
	for(var/mob/living/L in exterior_orange(src, 5))
		if(IIsAlly(L))
			Beam(L, icon_state = "g_beam", time = 2.5 SECONDS, maxdistance = INFINITY)
			L.apply_body_effect(/datum/body_effect/astralcollect_lunar, null, src)

/mob/living/simple_mob/humanoid/astral_collective/proc/teleport_attack(atom/target) as num
	// Teleport attack.
	if(!target)
		to_chat(src, span_warning("There's nothing to teleport to."))
		return FALSE

	var/list/nearby_things /*: list(/atom) */ = exterior_range(5, src)
	var/list/valid_turfs /*: list(/turf) */ = list()

	// All this work to just go to a non-dense tile.
	for(var/turf/potential_turf in nearby_things)
		var/valid_turf = TRUE
		if(potential_turf.density)
			continue
		for(var/atom/movable/AM in potential_turf)
			if(AM.density)
				valid_turf = FALSE
		if(valid_turf)
			valid_turfs.Add(potential_turf)

	if(!(valid_turfs.len))
		to_chat(src, span_warning("There wasn't an unoccupied spot to teleport to."))
		return FALSE

	var/turf/target_turf = pick(valid_turfs)

	do_teleport(target, target_turf, channel = TELEPORT_CHANNEL_QUANTUM)

//specialized units
//This names are wierd but corespond to the differing branches
//Body is the security branches. Their goal is to effecitly kill you, or CC via area dsamage
/mob/living/simple_mob/humanoid/astral_collective/body
	name = "Astral Collective Enforcement"
	projectiletype = /obj/item/projectile/energy/astral_collective/basic
	endurance = 125

/mob/living/simple_mob/humanoid/astral_collective/body/dagger
	projectiletype = /obj/item/projectile/energy/astral_collective/dagger
	special_attack_cooldown = 15 SECONDS
	icon_state = "blade_tosser"
	icon_living = "blade_tosser"

CAPABILITIES(/mob/living/simple_mob/humanoid/astral_collective/body/dagger)
	op("astral_dagger_item", item(/obj/item), then(PROC_REF(astral_dagger_interaction_item)))
	on_notice(/datum/notice/hit/projectile, then(PROC_REF(blink_when_shot)))

/// Old attackby: may teleport, then the normal attack.
/mob/living/simple_mob/humanoid/astral_collective/body/dagger/proc/astral_dagger_interaction_item(datum/act/op/A) as num
	. = OP_OK
	if(prob(50))
		teleport_attack(src)
	return OP_DECLINE

/mob/living/simple_mob/humanoid/astral_collective/body/dagger/proc/blink_when_shot(datum/act/A) as null
	if(prob(50))
		teleport_attack(src)

/mob/living/simple_mob/humanoid/astral_collective/body/dagger/do_special_attack(atom/A, stance as num|text)
	for(var/mob/living/L in exterior_orange(src, 7))
		if(L.stat != DEAD && !IIsAlly(L))
			L.apply_body_effect(/datum/body_effect/mmo_drop/eclipse_dagger, 3, src)

/mob/living/simple_mob/humanoid/astral_collective/body/juggernaught
	icon_state = "breaker"
	icon_living = "breaker"
	special_attack_min_range = 0
	special_attack_max_range = 3
	special_attack_cooldown = 18 SECONDS

/mob/living/simple_mob/humanoid/astral_collective/body/juggernaught/do_special_attack(atom/A, stance as num|text)
	play_sfx(src, SFX_EFFECTS_GHOST2)
	for(var/mob/living/M in exterior_orange(src, 3))
		if(M.get_ear_protection() == 0)
			M.status_at_least(STAT_STUNNED, 0.5)

//The mind is the science branch. Their goal is to limit or disable your options
/mob/living/simple_mob/humanoid/astral_collective/mind
	name = "Astral Collective Researcher"
	endurance = 125

/mob/living/simple_mob/humanoid/astral_collective/mind/gravity
	icon_state = "space"
	icon_living = "space"
	projectiletype = /obj/item/projectile/energy/astral_collective/basic
	special_attack_cooldown = 10 SECONDS

//Gravity shield. Hit it with melee, and a sudden gravity surge may tear your weapon to the ground
CAPABILITIES(/mob/living/simple_mob/humanoid/astral_collective/mind/gravity)
	op("astral_gravity_item", item(/obj/item), then(PROC_REF(astral_gravity_interaction_item)))

/// Old attackby: may pull the weapon to the ground.
/mob/living/simple_mob/humanoid/astral_collective/mind/gravity/proc/astral_gravity_interaction_item(datum/act/op/A) as num
	var/mob/user = A.actor
	var/obj/item/O = A.held
	. = OP_OK
	if(combat_of(O).force)
		if(prob(30))
			visible_message(span_boldwarning(span_orange("[O] is pulled to the ground!.")))
			user.drop_item()
			return
		else
			return OP_DECLINE
	else
		return OP_DECLINE

/mob/living/simple_mob/humanoid/astral_collective/mind/gravity/do_special_attack(atom/A, stance as num|text)
	for(var/mob/living/L in exterior_orange(src, 7)) //despite the attack range being 6 we do 7 so folks don't wander in then get confused why they are getting hit by it
		Beam(L, icon_state = "chain", time = 1.5 SECONDS, maxdistance = 6)
	after(src, 2.5 SECONDS, PROC_REF(super_move), with = list(A))

/mob/living/simple_mob/humanoid/astral_collective/mind/gravity/proc/super_move(atom/target) as num
	if(!target)
		return FALSE
	for(var/mob/living/L in exterior_orange(src, 6))
		L.throw_at(get_edge_target_turf(L, L.dir), rand(2,6), 10)

/mob/living/simple_mob/humanoid/astral_collective/mind/fire
	desc = "An armored vox wielding a flamethrower. The phoron tank seems explosive."
	icon_state = "flamer"
	icon_living = "flamer"
	projectiletype = /obj/item/projectile/energy/astral_collective/fire

/mob/living/simple_mob/humanoid/astral_collective/mind/fire/on_death(gibbed as num)
	explosion(src.loc, 0, 2, 0, 0)
	return ..()

//The soul is the relogious branch. Their goal is to limit your offense
/mob/living/simple_mob/humanoid/astral_collective/soul
	name = "Astral Collective Soulspeaker" //I swear if anyone takes this name litterally
	endurance = 150

/mob/living/simple_mob/humanoid/astral_collective/soul/spear_bearer
	melee_damage_lower = 27 //25ish with explo voidsuit
	melee_damage_upper = 27
	attack_armor_pen = 40
	melee_attack_delay = 1.5 SECONDS
	special_attack_cooldown = 10 SECONDS
	icon_state = "clock_cat_shield"
	icon_living = "clock_cat_shield"
	var/barrier_health = 3 as num

/mob/living/simple_mob/humanoid/astral_collective/soul/spear_bearer/do_special_attack(atom/A, stance as num|text)
	barrier_health ++
	set_icon_state("clock_cat_shield")

/mob/living/simple_mob/humanoid/astral_collective/soul/spear_bearer/bullet_act(obj/item/projectile/Proj)
	if(!Proj)
		return
	if(barrier_health > 0)
		barrier_health --
		visible_message(span_boldwarning(span_orange("[Proj] is blocked by the shield.")))
		if(Proj.firer)
			ai_brain.react_to_attack(Proj.firer)
		if(barrier_health == 0)
			set_icon_state("clock_cat")
		return
	else
		..()

/mob/living/simple_mob/humanoid/astral_collective/soul/shield_projector
	projectiletype = /obj/item/projectile/energy/astral_collective/spear
	special_attack_cooldown = 40 SECONDS
	icon_state = "clock_sergal"
	icon_living = "clock_sergal"

/mob/living/simple_mob/humanoid/astral_collective/soul/shield_projector/do_special_attack(atom/A, stance as num|text)
	mend(TREAT_TISSUE_REPAIR, 200)
	mend(TREAT_BURN_CARE, 200)

/mob/living/simple_mob/humanoid/astral_collective/soul/shield_projector/life_special(datum/seq_frame/life/F)
	if(src.stat != DEAD)
		src.protection_aura()
	..()

/mob/living/simple_mob/humanoid/astral_collective/soul/shield_projector/proc/protection_aura() as null
	for(var/mob/living/L in exterior_seen(src, 5))
		if(L.stat == DEAD || !IIsAlly(L))
			continue
		L.apply_body_effect(/datum/body_effect/aura/astralcollect_church, null, src)

/// Immune to incapacitation by nature (stun, weakness, paralysis). Each member is one experiment: its effect, and its size with it.
CAPABILITIES(/mob/living/simple_mob/humanoid/astral_collective)
	configure(atom_rules(armor_spec = "melee=20;bullet=20;laser=20;energy=60;bomb=20;bio=100;rad=100", catalogue_data = list(/datum/category_item/catalogue/fauna/astralcollective)))
	configure(mob_rules(faction = FACTION_ECLIPSE))
	configure(living_rules(vore_capacity = 1))
	configure(movable_motion(unacidable = TRUE))
	profile(nameof(vore_prefs), /datum/record/vore_prefs, fields = list("can_be_drop_prey" = FALSE, "can_be_drop_pred" = TRUE, "devourable" = FALSE))
	configure(mob_movement(softfall = TRUE))
	immune_to_incapacitation()
	rolls(nameof(experiment_effect), pick_one(list(/datum/body_effect/astralcollect_swift, /datum/body_effect/astralcollect_regen, /datum/body_effect/astralcollect_titan, /datum/body_effect/astralcollect_mistake)))
	rolls(nameof(size_multiplier), PROC_REF(experiment_size), from = list(nameof(experiment_effect)))
	body_effect(nameof(experiment_effect))
