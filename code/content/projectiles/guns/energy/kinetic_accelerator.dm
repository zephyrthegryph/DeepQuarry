#define HEATMODE_ATMOSPHERE		312.1 //kPa. basically virgo 2's
#define HEATMODE_TEMP			612 //kelvin. basically virgo 2's
/**
 * This is here for now
 */
/proc/lavaland_environment_check(turf/simulated/T) as num
	. = TRUE
	if(!istype(T))
		return
	var/datum/gas_mixture/environment = T.return_air()
	if(!istype(environment))
		return
	var/pressure = environment.return_pressure()
	if(pressure > LAVALAND_EQUIPMENT_EFFECT_PRESSURE)
		. = FALSE
	if(environment.return_temperature() < (T20C - 30))
		. = TRUE

/proc/virgotwo_environment_check(turf/simulated/T) as num
	. = TRUE
	if(!istype(T))
		return
	var/datum/gas_mixture/environment = T.return_air()
	if(!istype(environment))
		return
	var/pressure = environment.return_pressure()
	if(pressure < HEATMODE_ATMOSPHERE - 20)
		. = FALSE
	if(environment.return_temperature() > HEATMODE_TEMP - 30)
		. = TRUE

#undef LAVALAND_EQUIPMENT_EFFECT_PRESSURE
#undef HEATMODE_ATMOSPHERE
#undef HEATMODE_TEMP

/proc/offsite_environment_check(turf/simulated/T) as num
	. = TRUE
	if(!istype(T))
		return
	if(T.z in using_map.station_levels)
		. = FALSE

/obj/item/gun/energy/kinetic_accelerator
	name = "proto-kinetic accelerator"
	desc = "A self recharging, ranged mining tool that does increased damage in low pressure."
	icon_state = "kineticgun"
	item_icons = list(
		slot_l_hand_str = 'icons/mob/items/lefthand_guns_vr.dmi',
		slot_r_hand_str = 'icons/mob/items/righthand_guns_vr.dmi',
		)
	item_state = "kineticgun"
	cell_type = /obj/item/cell/device/weapon/empproof
	charge_meter = FALSE
	projectile_type = /obj/item/projectile/kinetic
	charge_cost = 1200
	battery_lock = TRUE
	fire_sound = SFX_WEAPONS_KENETIC_ACCEL
	var/overheat_time = 16 as num
	var/holds_charge = FALSE as num
	var/unique_frequency = FALSE as num // modified by KA modkits
	var/overheat = FALSE as num
	var/emptystate = "kineticgun_empty" as text
	shot_counter = FALSE

	var/max_mod_capacity = 100 as num
	var/list/modkits //: list(/obj/item/borg/upgrade/modkit)


/obj/item/gun/energy/kinetic_accelerator/consume_next_projectile()
	if(overheat)
		return
	. = ..()
	if(.)
		var/obj/item/projectile/P = .
		modify_projectile(P)

/obj/item/gun/energy/kinetic_accelerator/handle_post_fire(mob/user, atom/target, pointblank as num, reflex as num)
	. = ..()
	attempt_reload()

/obj/item/gun/energy/kinetic_accelerator/premiumka
	name = "premium accelerator"
	desc = "A premium kinetic accelerator fitted with an extended barrel and increased pressure tank."
	icon_state = "premiumgun"
	item_state = "premiumgun"
	projectile_type = /obj/item/projectile/kinetic/premium

/obj/item/gun/energy/kinetic_accelerator/examine(mob/user)
	. = ..()
	if(max_mod_capacity)
		. += span_bold("[get_remaining_mod_capacity()]%") + " mod capacity remaining."
		for(var/A in get_modkits())
			var/obj/item/borg/upgrade/modkit/M = A
			. += span_notice("There is \a [M] installed, using <b>[M.cost]%</b> capacity.")

/obj/item/gun/energy/kinetic_accelerator/Exited(atom/movable/AM)
	. = ..()
	if((AM in modkits) && istype(AM, /obj/item/borg/upgrade/modkit))
		var/obj/item/borg/upgrade/modkit/M = AM
		M.uninstall(src, FALSE)

CAPABILITIES(/obj/item/gun/energy/kinetic_accelerator)
	configure(atom_rules(conflict_id = CONFLICT_ELEMENT_KA))
	setup(PROC_REF(empty_initial_charge))
	configure(item_worn(flags = NONE))
	op("use_crowbar", tool(TOOL_CROWBAR), wait(0), then(PROC_REF(crowbar_used)))
	ref_many(nameof(modkits))

/obj/item/gun/energy/kinetic_accelerator/proc/crowbar_used(datum/act/op/A) as num
	var/mob/user = A.actor
	var/obj/item/tool = A.held
	if(length(modkits))
		to_chat(user, span_notice("You pry the modifications out."))
		playsound(loc, sounds_of(tool).use, 100, 1)
		for(var/obj/item/borg/upgrade/modkit/M in modkits)
			M.uninstall(src)
	else
		to_chat(user, span_notice("There are no modifications currently installed."))
	return OP_DECLINE

/// Old attackby.
/obj/item/gun/energy/kinetic_accelerator/gun_item(datum/act/op/A)
	var/mob/user = A.actor
	var/obj/item/I = A.held
	if(istype(I, /obj/item/borg/upgrade/modkit))
		var/obj/item/borg/upgrade/modkit/MK = I
		MK.install(src, user)
		return OP_PASS
	return ..()

/obj/item/gun/energy/kinetic_accelerator/proc/get_remaining_mod_capacity() as num
	var/current_capacity_used = 0
	for(var/A in get_modkits())
		var/obj/item/borg/upgrade/modkit/M = A
		current_capacity_used += M.cost
	return max_mod_capacity - current_capacity_used

/obj/item/gun/energy/kinetic_accelerator/proc/get_modkits() as /list /*returns: list(/obj/item/borg/upgrade/modkit)*/
	. = list()
	for(var/A in modkits)
		. += A

/obj/item/gun/energy/kinetic_accelerator/proc/modify_projectile(obj/item/projectile/kinetic/K) as null
	rel_set(K, nameof(K.kinetic_gun), src) //do something special on-hit, easy!
	for(var/A in get_modkits())
		var/obj/item/borg/upgrade/modkit/M = A
		M.modify_projectile(K)

/obj/item/gun/energy/kinetic_accelerator/cyborg
	holds_charge = TRUE
	unique_frequency = TRUE

// its modkits are uninstalled.
/obj/item/gun/energy/kinetic_accelerator/cyborg/on_destroy(force as num)
	for(var/obj/item/borg/upgrade/modkit/M in modkits)
		M.uninstall(src)
	..()

/obj/item/gun/energy/kinetic_accelerator/premiumka/cyborg
	holds_charge = TRUE
	unique_frequency = TRUE

// its modkits are uninstalled.
/obj/item/gun/energy/kinetic_accelerator/premiumka/cyborg/on_destroy(force as num)
	for(var/obj/item/borg/upgrade/modkit/M in modkits)
		M.uninstall(src)
	..()

/obj/item/gun/energy/kinetic_accelerator/minebot
	overheat_time = 20
	holds_charge = TRUE
	unique_frequency = TRUE

/obj/item/gun/energy/kinetic_accelerator/proc/empty_initial_charge() as null
	if(!holds_charge)
		empty()

/obj/item/gun/energy/kinetic_accelerator/equipped(mob/user)
	. = ..()
	if(power_supply.charge < charge_cost)
		attempt_reload()

/obj/item/gun/energy/kinetic_accelerator/dropped(mob/user, equipping as num, slot as text)
	. = ..()
	if(!QDELING(src) && !holds_charge)
		// Put it on a delay because moving item from slot to hand
		// calls dropped().
		after(src, 0.2 SECONDS, PROC_REF(empty_if_not_held))

/obj/item/gun/energy/kinetic_accelerator/proc/empty_if_not_held() as null
	if(!ismob(loc) && !istype(loc, /obj/item/integrated_circuit))
		empty()

/obj/item/gun/energy/kinetic_accelerator/proc/empty() as null
	if(power_supply)
		power_supply.use(power_supply.charge)

/obj/item/gun/energy/kinetic_accelerator/proc/attempt_reload(recharge_time as num) as null
	if(!power_supply)
		return
	if(overheat)
		return
	if(!recharge_time)
		recharge_time = overheat_time
	set_overheat(TRUE)

	var/carried = max(1, loc.ConflictElementCount(CONFLICT_ELEMENT_KA))

	cancel_after(src, "recharge_timerid")
	after(src, recharge_time * carried, PROC_REF(reload), key = "recharge_timerid")

/obj/item/gun/energy/kinetic_accelerator/proc/reload() as null
	power_supply.give(power_supply.maxcharge)
	play_sfx(src, SFX_WEAPONS_KENETIC_RELOAD)
	set_overheat(FALSE)


/// The look: the empty lamp while it cools down or has no charge.
/obj/item/gun/energy/kinetic_accelerator/draw_charge_state(datum/look/look)
	look.overlay(emptystate, when = overheat || !power_supply || (power_supply.charge == 0))

#define KA_ENVIRO_TYPE_COLD 0
#define KA_ENVIRO_TYPE_HOT 1
#define KA_ENVIRO_TYPE_OFFSITE 2

//Projectiles
/obj/item/projectile/kinetic
	name = "kinetic force"
	icon_state = null
	damage = 30
	range = 4

	var/pressure_decrease_active = FALSE as num
	var/pressure_decrease = 1/3 as num
	var/environment = KA_ENVIRO_TYPE_COLD as num
	var/tmp/obj/item/gun/energy/kinetic_accelerator/kinetic_gun

/obj/item/projectile/kinetic/premium
	damage = 40
	range = 5

/obj/item/projectile/kinetic/Bump(atom/target)
	if(kinetic_gun())
		var/list/mods /*: list(/obj/item/borg/upgrade/modkit) */ = kinetic_gun().get_modkits()
		for(var/obj/item/borg/upgrade/modkit/M in mods)
			M.projectile_prehit(src, target, kinetic_gun())
	if(!pressure_decrease_active)
		if(environment == KA_ENVIRO_TYPE_COLD)
			if(!lavaland_environment_check(get_turf(src)))
				name = "weakened [name]"
				damage = damage * pressure_decrease
				pressure_decrease_active = TRUE
		else if(environment == KA_ENVIRO_TYPE_HOT)
			if(!virgotwo_environment_check(get_turf(src)))
				name = "weakened [name]"
				damage = damage * pressure_decrease
				pressure_decrease_active = TRUE
		else if(environment == KA_ENVIRO_TYPE_OFFSITE)
			if(!offsite_environment_check(get_turf(src)))
				name = "nullified [name]"
				nodamage = TRUE
				damage = 0
				pressure_decrease_active = TRUE
	return ..()

/obj/item/projectile/kinetic/attack_mob(mob/living/target_mob, distance as num, miss_modifier as num)
	if(!pressure_decrease_active)
		if(environment == KA_ENVIRO_TYPE_COLD)
			if(!lavaland_environment_check(get_turf(src)))
				name = "weakened [name]"
				damage = damage * pressure_decrease
				pressure_decrease_active = TRUE
		else if(environment == KA_ENVIRO_TYPE_HOT)
			if(!virgotwo_environment_check(get_turf(src)))
				name = "weakened [name]"
				damage = damage * pressure_decrease
				pressure_decrease_active = TRUE
		else if(environment == KA_ENVIRO_TYPE_OFFSITE)
			if(!offsite_environment_check(get_turf(src)))
				name = "nullified [name]"
				nodamage = TRUE
				damage = 0
				pressure_decrease_active = TRUE
	return ..()

/obj/item/projectile/kinetic/on_range()
	strike_thing()
	..()

/obj/item/projectile/kinetic/on_hit(atom/target)
	strike_thing(target)
	. = ..()

/obj/item/projectile/kinetic/on_impact(atom/A)
	. = ..()
	strike_thing(A)

/obj/item/projectile/kinetic/proc/strike_thing(atom/target) as null
	if(!pressure_decrease_active)
		if(environment == KA_ENVIRO_TYPE_COLD)
			if(!lavaland_environment_check(get_turf(src)))
				name = "weakened [name]"
				damage = damage * pressure_decrease
				pressure_decrease_active = TRUE
		else if(environment == KA_ENVIRO_TYPE_HOT)
			if(!virgotwo_environment_check(get_turf(src)))
				name = "weakened [name]"
				damage = damage * pressure_decrease
				pressure_decrease_active = TRUE
		else if(environment == KA_ENVIRO_TYPE_OFFSITE)
			if(!offsite_environment_check(get_turf(src)))
				name = "nullified [name]"
				nodamage = TRUE
				damage = 0
				pressure_decrease_active = TRUE
	var/turf/target_turf = get_turf(target)
	if(!target_turf)
		target_turf = get_turf(src)
	if(kinetic_gun()) //hopefully whoever shot this was not very, very unfortunate.
		var/list/mods /*: list(/obj/item/borg/upgrade/modkit) */ = kinetic_gun().get_modkits()
		for(var/obj/item/borg/upgrade/modkit/M in mods)
			M.projectile_strike_predamage(src, target_turf, target, kinetic_gun())
		for(var/obj/item/borg/upgrade/modkit/M in mods)
			M.projectile_strike(src, target_turf, target, kinetic_gun())
	if(ismineralturf(target_turf))
		var/turf/simulated/mineral/M = target_turf
		M.GetDrilled(TRUE)
	var/obj/effect/temp_visual/kinetic_blast/K = new /obj/effect/temp_visual/kinetic_blast(target_turf)
	K.set_color(color)

//Modkits
/obj/item/borg/upgrade/modkit
	name = "kinetic accelerator modification kit"
	desc = "An upgrade for kinetic accelerators."
	icon = 'icons/obj/objects_vr.dmi'
	icon_state = "modkit"
	w_class = ITEMSIZE_SMALL
	require_module = 1
	var/denied_type = null //: path|null
	var/maximum_of_type = 1 as num
	var/cost = 30 as num
	var/modifier = 1 as num //For use in any mod kit that has numerical modifiers
	var/minebot_upgrade = TRUE as num
	var/minebot_exclusive = FALSE as num

/obj/item/borg/upgrade/modkit/examine(mob/user)
	. = ..()
	. += span_notice("Occupies <b>[cost]%</b> of mod capacity.")

CAPABILITIES(/obj/item/borg/upgrade/modkit)
	op("install", item(/obj/item/gun/energy/kinetic_accelerator), then(PROC_REF(interaction_item)))

/// Old attackby.
/obj/item/borg/upgrade/modkit/proc/interaction_item(datum/act/op/A) as num
	var/obj/item/gun/energy/kinetic_accelerator/accelerator = A.held
	install(accelerator, A.actor)
	return OP_PASS

/*
/obj/item/borg/upgrade/modkit/afterInstall(mob/living/silicon/robot/R)
	for(var/obj/item/gun/energy/kinetic_accelerator/H in R.module.modules)
		if(install(H, R)) //It worked
			return
	to_chat(R, span_warning("Upgrade error - Aborting Kinetic Accelerator linking.")) //No applicable KA found, insufficient capacity, or some other problem.
*/

/obj/item/borg/upgrade/modkit/proc/install(obj/item/gun/energy/kinetic_accelerator/KA, mob/user) as num
	. = TRUE
	if(src in KA.modkits) // Sanity check to prevent installing the same modkit twice thanks to occasional click/lag delays.
		return FALSE
	if(denied_type)
		var/number_of_denied = 0
		for(var/A in KA.get_modkits())
			var/obj/item/borg/upgrade/modkit/M = A
			if(istype(M, denied_type))
				number_of_denied++
			if(number_of_denied >= maximum_of_type)
				. = FALSE
				break
	if(KA.get_remaining_mod_capacity() >= cost)
		if(.)
			if(!own_bring_in(KA, nameof(KA.modkits), src, null, user, TRUE, null, FALSE))
				return FALSE
			to_chat(user, span_notice("You install the modkit."))
			play_sfx(loc, SFX_ITEMS_SCREWDRIVER, 2)
			rel_add(KA, nameof(KA.modkits), src)
		else
			to_chat(user, span_notice("The modkit you're trying to install would conflict with an already installed modkit. Use a crowbar to remove existing modkits."))
	else
		to_chat(user, span_notice("You don't have room(<b>[KA.get_remaining_mod_capacity()]%</b> remaining, [cost]% needed) to install this modkit. Use a crowbar to remove existing modkits."))
		. = FALSE

/obj/item/borg/upgrade/modkit/proc/uninstall(obj/item/gun/energy/kinetic_accelerator/KA, forcemove = TRUE as num) as null
	rel_remove(KA, nameof(KA.modkits), src)
	if(forcemove)
		forceMove(get_turf(KA))

//use this one to modify the projectile itself
/obj/item/borg/upgrade/modkit/proc/modify_projectile(obj/item/projectile/kinetic/K) as null
//use this one for effects you want to trigger before any damage is done at all and before damage is decreased by pressure
/obj/item/borg/upgrade/modkit/proc/projectile_prehit(obj/item/projectile/kinetic/K, atom/target, obj/item/gun/energy/kinetic_accelerator/KA) as null
//use this one for effects you want to trigger before mods that do damage
/obj/item/borg/upgrade/modkit/proc/projectile_strike_predamage(obj/item/projectile/kinetic/K, turf/target_turf, atom/target, obj/item/gun/energy/kinetic_accelerator/KA) as null
//and this one for things that don't need to trigger before other damage-dealing mods
/obj/item/borg/upgrade/modkit/proc/projectile_strike(obj/item/projectile/kinetic/K, turf/target_turf, atom/target, obj/item/gun/energy/kinetic_accelerator/KA) as null

//Range
/obj/item/borg/upgrade/modkit/range
	name = "range increase"
	desc = "Increases the range of a kinetic accelerator when installed."
	modifier = 1
	cost = 25

/obj/item/borg/upgrade/modkit/range/modify_projectile(obj/item/projectile/kinetic/K)
	K.range += modifier

//Damage
/obj/item/borg/upgrade/modkit/damage
	name = "damage increase"
	desc = "Increases the damage of kinetic accelerator when installed."
	modifier = 10

/obj/item/borg/upgrade/modkit/damage/modify_projectile(obj/item/projectile/kinetic/K)
	K.damage += modifier

//Cooldown
/obj/item/borg/upgrade/modkit/cooldown
	name = "cooldown decrease"
	desc = "Decreases the cooldown of a kinetic accelerator. Not rated for minebot use."
	modifier = 2.5
	minebot_upgrade = FALSE
	var/decreased as num|null

/obj/item/borg/upgrade/modkit/cooldown/install(obj/item/gun/energy/kinetic_accelerator/KA, mob/user)
	. = ..()
	if(.)
		var/old = KA.overheat_time
		KA.overheat_time = max(0, KA.overheat_time - modifier)
		decreased = old - KA.overheat_time

/obj/item/borg/upgrade/modkit/cooldown/uninstall(obj/item/gun/energy/kinetic_accelerator/KA)
	KA.overheat_time += decreased
	..()

/obj/item/borg/upgrade/modkit/cooldown/minebot
	name = "minebot cooldown decrease"
	desc = "Decreases the cooldown of a kinetic accelerator. Only rated for minebot use."
	icon_state = "door_electronics"
	icon = 'icons/obj/module.dmi'
	denied_type = /obj/item/borg/upgrade/modkit/cooldown/minebot
	modifier = 10
	cost = 0
	minebot_upgrade = TRUE
	minebot_exclusive = TRUE

//AoE blasts
/obj/item/borg/upgrade/modkit/aoe
	modifier = 0
	var/turf_aoe = FALSE as num
	var/stats_stolen = FALSE as num

/obj/item/borg/upgrade/modkit/aoe/install(obj/item/gun/energy/kinetic_accelerator/KA, mob/user)
	. = ..()
	if(.)
		for(var/obj/item/borg/upgrade/modkit/aoe/AOE in KA.modkits) //make sure only one of the aoe modules has values if somebody has multiple
			if(AOE.stats_stolen || AOE == src)
				continue
			modifier += AOE.modifier //take its modifiers
			AOE.modifier = 0
			turf_aoe += AOE.turf_aoe
			AOE.turf_aoe = FALSE
			AOE.stats_stolen = TRUE

/obj/item/borg/upgrade/modkit/aoe/uninstall(obj/item/gun/energy/kinetic_accelerator/KA)
	..()
	modifier = initial(modifier) //get our modifiers back
	turf_aoe = initial(turf_aoe)
	stats_stolen = FALSE

/obj/item/borg/upgrade/modkit/aoe/modify_projectile(obj/item/projectile/kinetic/K)
	K.name = "kinetic explosion"

/obj/item/borg/upgrade/modkit/aoe/projectile_strike(obj/item/projectile/kinetic/K, turf/target_turf, atom/target, obj/item/gun/energy/kinetic_accelerator/KA)
	if(stats_stolen)
		return
	new /obj/effect/temp_visual/explosion/fast(target_turf)
	if(turf_aoe)
		for(var/T in RANGE_TURFS(1, target_turf) - target_turf)
			if(ismineralturf(T))
				var/turf/simulated/mineral/M = T
				M.GetDrilled(TRUE)
	if(modifier)
		for(var/mob/living/L in exterior_range(1, target_turf) - K.firer - target)
			L.receive_projectile(K, K.def_zone, modifier)
			to_chat(L, span_userdanger("You're struck by a [K.name]!"))

/obj/item/borg/upgrade/modkit/aoe/turfs
	name = "mining explosion"
	desc = "Causes the kinetic accelerator to destroy rock in an AoE."
	denied_type = /obj/item/borg/upgrade/modkit/aoe/turfs
	turf_aoe = TRUE

/obj/item/borg/upgrade/modkit/aoe/turfs/andmobs
	name = "offensive mining explosion"
	desc = "Causes the kinetic accelerator to destroy rock and damage mobs in an AoE."
	maximum_of_type = 3
	modifier = 0.25

/obj/item/borg/upgrade/modkit/aoe/mobs
	name = "offensive explosion"
	desc = "Causes the kinetic accelerator to damage mobs in an AoE."
	modifier = 0.2

//Minebot passthrough
/obj/item/borg/upgrade/modkit/minebot_passthrough
	name = "minebot passthrough"
	desc = "Causes kinetic accelerator shots to pass through minebots."
	cost = 0

//Tendril-unique modules
/obj/item/borg/upgrade/modkit/cooldown/repeater
	name = "rapid repeater"
	desc = "Quarters the kinetic accelerator's cooldown on striking a living or mineral target, but greatly increases the base cooldown."
	denied_type = /obj/item/borg/upgrade/modkit/cooldown/repeater
	modifier = -14 //Makes the cooldown 3 seconds(with no cooldown mods) if you miss. Don't miss.
	cost = 50

/obj/item/borg/upgrade/modkit/cooldown/repeater/projectile_strike_predamage(obj/item/projectile/kinetic/K, turf/target_turf, atom/target, obj/item/gun/energy/kinetic_accelerator/KA)
	var/valid_repeat = FALSE
	if(isliving(target))
		var/mob/living/L = target
		if(L.stat != DEAD)
			valid_repeat = TRUE
	if(ismineralturf(target_turf))
		valid_repeat = TRUE
	if(valid_repeat)
		KA.set_overheat(FALSE)
		KA.attempt_reload(KA.overheat_time * 0.25) //If you hit, the cooldown drops to 0.75 seconds.

/*
/obj/item/borg/upgrade/modkit/lifesteal
	name = "lifesteal crystal"
	desc = "Causes kinetic accelerator shots to slightly heal the firer on striking a living target."
	icon_state = "modkit_crystal"
	modifier = 2.5 //Not a very effective method of healing.
	cost = 20
	var/static/list/heal_tags = list(TREAT_TISSUE_REPAIR, TREAT_BURN_CARE, TREAT_OXYGENATION)
/obj/item/borg/upgrade/modkit/lifesteal/projectile_prehit(obj/item/projectile/kinetic/K, atom/target, obj/item/gun/energy/kinetic_accelerator/KA)
	if(isliving(target) && isliving(K.firer))
		var/mob/living/L = target
		if(L.stat == DEAD)
			return
		L = K.firer
		for(var/tag in heal_tags)
			L.mend(tag, modifier)
*/

/obj/item/borg/upgrade/modkit/resonator_blasts
	name = "resonator blast"
	desc = "Causes kinetic accelerator shots to leave and detonate resonator blasts."
	denied_type = /obj/item/borg/upgrade/modkit/resonator_blasts
	cost = 30
	modifier = 0.25 //A bonus 15 damage if you burst the field on a target, 60 if you lure them into it.

/obj/item/borg/upgrade/modkit/resonator_blasts/projectile_strike(obj/item/projectile/kinetic/K, turf/target_turf, atom/target, obj/item/gun/energy/kinetic_accelerator/KA)
	if(target_turf && !ismineralturf(target_turf)) //Don't make fields on mineral turfs.
		var/obj/effect/resonance/R = locate_on(target_turf, /obj/effect/resonance)
		if(R)
			R.resonance_damage *= modifier
			R.burst()
			return
		new /obj/effect/resonance(target_turf, K.firer, 30)

/*
/obj/item/borg/upgrade/modkit/bounty
	name = "death syphon"
	desc = "Killing or assisting in killing a creature permanently increases your damage against that type of creature."
	denied_type = /obj/item/borg/upgrade/modkit/bounty
	modifier = 1.25
	cost = 30
	var/maximum_bounty = 25
	var/list/bounties_reaped = list()
/obj/item/borg/upgrade/modkit/bounty/projectile_prehit(obj/item/projectile/kinetic/K, atom/target, obj/item/gun/energy/kinetic_accelerator/KA)
	if(isliving(target))
		var/mob/living/L = target
		var/list/existing_marks = L.has_status_effect_list(STATUS_EFFECT_SYPHONMARK)
		for(var/i in existing_marks)
			var/datum/status_effect/syphon_mark/SM = i
			if(SM.reward_target == src) //we want to allow multiple people with bounty modkits to use them, but we need to replace our own marks so we don't multi-reward
				SM.reward_target = null
				replaced_by(SM)
		L.apply_status_effect(STATUS_EFFECT_SYPHONMARK, src)
/obj/item/borg/upgrade/modkit/bounty/projectile_strike(obj/item/projectile/kinetic/K, turf/target_turf, atom/target, obj/item/gun/energy/kinetic_accelerator/KA)
	if(isliving(target))
		var/mob/living/L = target
		if(bounties_reaped[L.type])
			var/kill_modifier = 1
			if(K.pressure_decrease_active)
				kill_modifier *= K.pressure_decrease
			L.receive_split(damage_packet(K, K.firer, null, K.def_zone, DAMAGE_PACKET_PROJECTILE, combat_of(K).armor_penetration), combat_of(K).injury_kind, combat_of(K).injury_kinds, bounties_reaped[L.type] * kill_modifier)
/obj/item/borg/upgrade/modkit/bounty/proc/get_kill(mob/living/L)
	var/bonus_mod = 1
	if(ismegafauna(L)) //megafauna reward
		bonus_mod = 4
	if(!bounties_reaped[L.type])
		bounties_reaped[L.type] = min(modifier * bonus_mod, maximum_bounty)
	else
		bounties_reaped[L.type] = min(bounties_reaped[L.type] + (modifier * bonus_mod), maximum_bounty)
*/

//Indoors
/obj/item/borg/upgrade/modkit/indoors
	name = "hacked pressure modulator"
	desc = "A remarkably illegal modification kit that increases the damage a kinetic accelerator does in pressurized environments."
	modifier = 2
	denied_type = /obj/item/borg/upgrade/modkit/indoors
	maximum_of_type = 2
	cost = 35

/obj/item/borg/upgrade/modkit/indoors/modify_projectile(obj/item/projectile/kinetic/K)
	K.pressure_decrease *= modifier

/obj/item/borg/upgrade/modkit/offsite
	name = "offsite pressure modulator"
	desc = "A non-standard modification kit that increases the damage a kinetic accelerator does in pressurized environments, \
	in exchange for nullifying any projected forces while on or in an associated facility."
	denied_type = /obj/item/borg/upgrade/modkit/heater
	maximum_of_type = 1
	cost = 35

/obj/item/borg/upgrade/modkit/offsite/modify_projectile(obj/item/projectile/kinetic/K)
	K.environment = KA_ENVIRO_TYPE_OFFSITE

// Atmospheric
/obj/item/borg/upgrade/modkit/heater
	name = "temperature modulator"
	desc = "A remarkably unusual modification kit that makes kinetic accelerators more usable in hot, overpressurized environments, \
	in exchange for making them weak elsewhere, like the cold or in space."
	denied_type = /obj/item/borg/upgrade/modkit/offsite
	maximum_of_type = 1
	cost = 10

/obj/item/borg/upgrade/modkit/heater/modify_projectile(obj/item/projectile/kinetic/K)
	K.environment = KA_ENVIRO_TYPE_HOT

//Trigger Guard

/*
/obj/item/borg/upgrade/modkit/trigger_guard
	name = "modified trigger guard"
	desc = "Allows creatures normally incapable of firing guns to operate the weapon when installed."
	cost = 20
	denied_type = /obj/item/borg/upgrade/modkit/trigger_guard
/obj/item/borg/upgrade/modkit/trigger_guard/install(obj/item/gun/energy/kinetic_accelerator/KA, mob/user)
	. = ..()
	if(.)
		KA.trigger_guard = TRIGGER_GUARD_ALLOW_ALL
/obj/item/borg/upgrade/modkit/trigger_guard/uninstall(obj/item/gun/energy/kinetic_accelerator/KA)
	KA.trigger_guard = TRIGGER_GUARD_NORMAL
	..()
*/

//Cosmetic

/obj/item/borg/upgrade/modkit/chassis_mod
	name = "super chassis"
	desc = "Makes your KA yellow. All the fun of having a more powerful KA without actually having a more powerful KA."
	cost = 0
	denied_type = /obj/item/borg/upgrade/modkit/chassis_mod
	var/chassis_icon = "kineticgun_u" as text
	var/chassis_name = "super-kinetic accelerator" as text

/obj/item/borg/upgrade/modkit/chassis_mod/install(obj/item/gun/energy/kinetic_accelerator/KA, mob/user)
	. = ..()
	if(.)
		KA.set_icon_state(chassis_icon)
		KA.name = chassis_name

/obj/item/borg/upgrade/modkit/chassis_mod/uninstall(obj/item/gun/energy/kinetic_accelerator/KA)
	KA.set_icon_state(initial(KA.icon_state))
	KA.name = initial(KA.name)
	..()

/obj/item/borg/upgrade/modkit/chassis_mod/orange
	name = "hyper chassis"
	desc = "Makes your KA orange. All the fun of having explosive blasts without actually having explosive blasts."
	chassis_icon = "kineticgun_h"
	chassis_name = "hyper-kinetic accelerator"

/obj/item/borg/upgrade/modkit/tracer
	name = "white tracer bolts"
	desc = "Causes kinetic accelerator bolts to have a white tracer trail and explosion."
	cost = 0
	denied_type = /obj/item/borg/upgrade/modkit/tracer
	var/bolt_color = "#FFFFFF" as text

/obj/item/borg/upgrade/modkit/tracer/modify_projectile(obj/item/projectile/kinetic/K)
	K.set_icon_state("ka_tracer")
	K.set_color(bolt_color)

/obj/item/borg/upgrade/modkit/tracer/adjustable
	name = "adjustable tracer bolts"
	desc = "Causes kinetic accelerator bolts to have an adjustable-colored tracer trail and explosion. Use in-hand to change color."

CAPABILITIES(/obj/item/borg/upgrade/modkit/tracer/adjustable)
	op("recolor", in_hand(), needs(req_capable()), asks(/datum/prompt/color, fields = list("title" = "Choose Color", "default" = nameof(bolt_color), "timeout" = 0), step = "color"), then(PROC_REF(interaction_self)))

/// Old attack_self: the colour asked is the bolt colour.
/obj/item/borg/upgrade/modkit/tracer/adjustable/proc/interaction_self(datum/act/op/A) as num
	var/picked = text_or_null(A.step_value("color"))
	if(picked)
		set_bolt_color(picked)
	return OP_OK

#undef KA_ENVIRO_TYPE_COLD
#undef KA_ENVIRO_TYPE_HOT
#undef KA_ENVIRO_TYPE_OFFSITE

/// the kinetic_gun this refers to (a relation view: null once it is deleted).
/obj/item/projectile/kinetic/proc/kinetic_gun() as /obj/item/gun/energy/kinetic_accelerator
	return kinetic_gun

CAPABILITIES(/obj/item/projectile/kinetic)
	ref_one(nameof(kinetic_gun))
