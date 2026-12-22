#define GA_ADS 0
#define GA_CALLDOWN 1
#define GA_SPEEDUP 2
#define GA_ILLUSION 3
#define GA_BULLETHELL 4
#define GA_LINES 5
#define GA_CONFUSION 6

/mob/living/simple_mob/glitch_boss
	name = "CLICK ME!!!"
	desc = "WELCOME TO %location_data% THIS IS YOUR HOME NOW PLEASE INPUT CREDIT CARD CREDENTIALS BELOW"
	tt_desc = "BEST TOOLBAR PROVIDER SINCE 2098"
	icon = 'icons/mob/unknown_boss.dmi'
	icon_state = "glitch_boss"
	icon_living = "glitch_boss"
	icon_dead = "glitch_boss_dead"


	endurance = 2000
	evasion = -75		// Its hitbox is broken ;_;

	melee_damage_lower = 20
	melee_damage_upper = 40
	attack_armor_pen = 20


	projectiletype = /obj/item/projectile/energy/slow_orb
	projectilesound = SFX_EFFECTS_UNCLOAK

	special_attack_min_range = 0
	special_attack_max_range = 10
	special_attack_cooldown = 20 SECONDS

	var/next_special_attack = GA_ADS as num
	var/recently_used_attack = GA_SPEEDUP as num
	var/all_special_attacks = list(GA_ADS, GA_CALLDOWN, GA_LINES, GA_BULLETHELL, GA_ILLUSION, GA_CONFUSION, GA_SPEEDUP) //: list(num)

	loot_list = list(/obj/item/nif/glitch = 100)


/obj/item/projectile/energy/slow_orb
	name = "TROJAN"
	icon_state = "glitch"
	damage = 50
	speed = 6
	agony = 15

	fire_sound = SFX_EFFECTS_UNCLOAK
	combustion = TRUE

CAPABILITIES(/obj/item/projectile/energy/slow_orb)
	configure(item_combat(injury_kind = INJURY_ELECTRIC))
	configure(item_combat(armor_penetration = 40))

/mob/living/simple_mob/glitch_boss

/mob/living/simple_mob/glitch_boss/on_death(gibbed as num)
	. = ..()
	new /obj/effect/temp_visual/glitch(get_turf(src))

/mob/living/simple_mob/glitch_boss/update_health_display()
	. = ..()
	var/wellness = vitality()
	if(wellness < 0.25)
		special_attack_cooldown = 5 SECONDS
		set_icon_state("glitch_boss_25")
		set_icon_living("glitch_boss_25")
	else if(wellness < 0.5)
		special_attack_cooldown = 10 SECONDS
		set_icon_state("glitch_boss_50")
		set_icon_living("glitch_boss_50")
	else if (wellness < 0.75)
		special_attack_cooldown = 15 SECONDS
		set_icon_state("glitch_boss_75")
		set_icon_living("glitch_boss_75")

/mob/living/simple_mob/glitch_boss/proc/create_illusions(atom/A) as null
	var/list/possible_turfs /*: list(/turf) */ = list()
	for(var/turf/T in exterior_seen(4, src))
		if(T.density || T == get_turf(src))		// Our turf is always eligible
			continue
		var/blocked = FALSE
		for(var/atom/movable/AM in contents_of(T))
			if(AM.density)
				blocked = TRUE
				break
		if(!blocked)
			possible_turfs += T

	if(possible_turfs.len <= 1)
		return

	var/illusion_amount = min(possible_turfs.len, 4)	// Not including our spot
	var/list/actual_turfs /*: list(/turf) */ = list()
	actual_turfs += get_turf(src)
	for(var/i = 0, i < illusion_amount, i++)
		var/turf_to_add = pick(possible_turfs)
		actual_turfs += turf_to_add
		possible_turfs -= turf_to_add

	for(var/i = 0, i < illusion_amount, i++)
		var/chosen_turf = pick(actual_turfs)
		var/type_to_spawn = prob(15) ? /mob/living/simple_mob/glitch_boss_fake/strong : /mob/living/simple_mob/glitch_boss_fake
		var/mob/living/simple_mob/newmob = new type_to_spawn(chosen_turf)
		newmob.ai_brain?.serve(src) // the illusions are the boss's sworn
		newmob.set_icon_living(src.icon_living)
		newmob.set_icon_state(src.icon_state)
		new /obj/effect/temp_visual/glitch(chosen_turf)
		actual_turfs -= chosen_turf

	var/move_turf = pick(actual_turfs)
	src.forceMove(move_turf)
	new /obj/effect/temp_visual/glitch(move_turf)

/mob/living/simple_mob/glitch_boss/proc/make_ads(atom/A) as null
	var/list/potential_targets /*: list(/mob/living) */ = list()
	for(var/mob/living/mob in exterior_seen(7, src))
		if(mob.client && mob_rules_of(mob).faction != mob_rules_of(src).faction)
			potential_targets += mob
	if(potential_targets.len)
		var/iteration = clamp(potential_targets.len, 1, 4)
		for(var/i = 0, i < iteration, i++)
			if(!(potential_targets.len))
				break
			var/mob/target = pick(potential_targets)
			potential_targets -= target
			if(target.client)
				target.client.create_fake_ad_popup_multiple(/atom/movable/screen/popup/default, 5)

/mob/living/simple_mob/glitch_boss/proc/bombardment(atom/A) as null
	var/list/potential_targets /*: list(/mob) */ = ai_brain.list_targets()
	for(var/atom/entry in potential_targets)
		if(istype(entry, /mob/living/simple_mob/glitch_boss_fake))
			potential_targets -= entry
	if(potential_targets.len)
		var/iteration = clamp(potential_targets.len, 1, 3)
		for(var/i = 0, i < iteration, i++)
			if(!(potential_targets.len))
				break
			var/mob/target = pick(potential_targets)
			potential_targets -= target
			spawn_bombardments(target)

/mob/living/simple_mob/glitch_boss/proc/spawn_bombardments(atom/target) as null
	var/list/bomb_range /*: list(/turf) */ = block(locate(target.x-1, target.y-1, target.z), locate(target.x+1, target.y+1, target.z))
	new /obj/effect/calldown_attack(get_turf(target))
	bomb_range -= get_turf(target)
	for(var/i = 0, i < 4, i++)
		var/turf/T = pick(bomb_range)
		new /obj/effect/calldown_attack(T)
		bomb_range -= T

/mob/living/simple_mob/glitch_boss/proc/bomb_lines(atom/A) as null
	var/list/potential_targets /*: list(/mob) */ = ai_brain.list_targets()
	for(var/atom/entry in potential_targets)
		if(istype(entry, /mob/living/simple_mob/glitch_boss_fake))
			potential_targets -= entry
	if(potential_targets.len)
		var/iteration = clamp(potential_targets.len, 1, 3)
		for(var/i = 0, i < iteration, i++)
			if(!(potential_targets.len))
				break
			var/mob/target = pick(potential_targets)
			potential_targets -= target
			spawn_lines(target)

/mob/living/simple_mob/glitch_boss/proc/spawn_lines(atom/target) as null
	var/alignment = rand(1,2)	// 1 for vertical, 2 for horizontal
	var/list/line_range /*: list(/turf|null) */ = list()
	var/turf/T = get_turf(target)
	line_range += T
	for(var/i = 1, i <= 7, i++)
		switch(alignment)
			if(1)
				if(T.x-i > 0)
					line_range += locate(T.x-i, T.y, T.z)
				if(T.x+i <= world.maxx)
					line_range += locate(T.x+i, T.y, T.z)
			if(2)
				if(T.y-i > 0)
					line_range += locate(T.x, T.y-i, T.z)
				if(T.y+i <= world.maxy)
					line_range += locate(T.x, T.y+i, T.z)
	for(var/turf/dropspot in line_range)
		new /obj/effect/calldown_attack(dropspot)

/mob/living/simple_mob/glitch_boss/proc/confuse_inflict(atom/A) as null
	var/list/potential_targets /*: list(/mob) */ = ai_brain.list_targets()
	for(var/atom/entry in potential_targets)
		if(istype(entry, /mob/living/simple_mob/glitch_boss_fake))
			potential_targets -= entry
	if(potential_targets.len < 2)
		return
	potential_targets -= A
	var/mob/living/target
	while(!target && potential_targets.len)
		var/candidate = pick(potential_targets)
		if(isliving(candidate))
			target = candidate
			break
		else
			potential_targets -= candidate

	if(target && istype(target))
		if(target.client)
			to_chat(target, span_critical("You feel as though you are losing your sense of direction! Brace yourself!"))
		new /obj/effect/temp_visual/pre_confuse(get_turf(target))
		after(target, 5 SECONDS, TYPE_PROC_REF(/mob/living, glitch_confusion))

/mob/living/simple_mob/glitch_boss/proc/bullethell(atom/A) as null

	bullethell_wave(dir2angle(dir), 1)

/// Four waves of four orbs, two seconds apart, each wave rotated a little.
/mob/living/simple_mob/glitch_boss/proc/bullethell_wave(sd as num, wave as num) as null
	var/static/list/offsets /*: list(num) */ = list(45, 45, 20, 10)
	for(var/j = 0, j <4, j++)
		var/obj/item/projectile/energy/slow_orb/shot = new(get_turf(src))
		rel_set(shot, nameof(shot.firer), src)
		shot.fire(sd)
		sd += 90
	sd += pick(offsets)
	if(wave < 4)
		after(src, 2 SECONDS, PROC_REF(bullethell_wave), with = list(sd, wave + 1))

/mob/living/simple_mob/glitch_boss/proc/speed_up_boost(atom/A) as null
	if(kind_of(src).attack_cooldown == kind_of_type(type).attack_cooldown)
		set_base_attack_cooldown(1 SECOND)
		var/duration = (special_attack_cooldown == 5 SECONDS) ? 5 SECONDS : 10 SECONDS
		after(src, duration, PROC_REF(end_speed_boost))

/mob/living/simple_mob/glitch_boss/do_special_attack(atom/A, stance as num|text)
	. = TRUE
	recently_used_attack = next_special_attack
	switch(next_special_attack)
		if(GA_ADS)
			make_ads(A)
		if(GA_CALLDOWN)
			bombardment(A)
		if(GA_LINES)
			bomb_lines(A)
		if(GA_BULLETHELL)
			bullethell(A)
		if(GA_ILLUSION)
			create_illusions(A)
		if(GA_CONFUSION)
			confuse_inflict(A)
		if(GA_SPEEDUP)
			speed_up_boost(A)

	// Choose a different attack for next time so the boss varies its moves.
	next_special_attack = num_or_null(pick(all_special_attacks - recently_used_attack))



/mob/living/simple_mob/glitch_boss_fake
	name = "CLICK ME!!!"
	desc = "WELCOME TO %location_data% THIS IS YOUR HOME NOW PLEASE INPUT CREDIT CARD CREDENTIALS BELOW"
	tt_desc = "BEST TOOLBAR PROVIDER SINCE 2098"
	icon = 'icons/mob/unknown_boss.dmi'
	icon_state = "glitch_boss"
	icon_living = "glitch_boss"
	icon_dead = "glitch_boss_dead"

	endurance = 20
	evasion = -75

	melee_damage_lower = 0
	melee_damage_upper = 0
	attack_armor_pen = 0


	projectiletype = /obj/item/projectile/energy/slow_orb_fake
	projectilesound = SFX_EFFECTS_UNCLOAK

	var/prob_respawn = 15 as num



/mob/living/simple_mob/glitch_boss_fake/strong
	endurance = 100
	prob_respawn = 60

/// Vanishes instead of dying.
/mob/living/simple_mob/glitch_boss_fake/replace_death(gibbed as num)
	if(loc?.release_refusal(src))
		return TRUE
	new /obj/effect/temp_visual/glitch(get_turf(src))
	if(prob(prob_respawn))
		new /mob/living/simple_mob/glitch_boss_fake(get_turf(src))
	consume(src)
	return TRUE

/obj/item/projectile/energy/slow_orb_fake
	name = "TROJAN"
	icon_state = "glitch"
	damage = 0
	speed = 6
	agony = 0

	fire_sound = SFX_EFFECTS_UNCLOAK
	combustion = TRUE

CAPABILITIES(/obj/item/projectile/energy/slow_orb_fake)
	configure(item_combat(injury_kind = INJURY_ELECTRIC))
	configure(item_combat(armor_penetration = 0))

#undef GA_ADS
#undef GA_CALLDOWN
#undef GA_SPEEDUP
#undef GA_ILLUSION
#undef GA_BULLETHELL
#undef GA_LINES
#undef GA_CONFUSION

/// The glitch boss's confusion lands, five seconds after its warning.
/mob/living/proc/glitch_confusion() as null
	status_at_least(STAT_CONFUSED, 3)
	if(client)
		to_chat(src, span_critical("You feel confused!"))
	new /obj/effect/temp_visual/confuse(get_turf(src))

/mob/living/simple_mob/glitch_boss/proc/end_speed_boost() as null
	set_base_attack_cooldown(kind_of_type(type).attack_cooldown)
