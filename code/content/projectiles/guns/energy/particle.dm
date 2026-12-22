/obj/item/gun/energy/particle //base gun, similar stats to an egun
	name = "Anti-particle projector pistol"
	icon = 'icons/obj/gun.dmi' // Override back to base gun.dmi
	icon_state = "ppistol"
	item_state = "ppistol"
	desc = "A Kawashima Material Technology Model 7 anti-particle projector, housed in a rugged casing."
	fire_sound = SFX_WEAPONS_BLASTER
	w_class = ITEMSIZE_NORMAL
	projectile_type = /obj/item/projectile/bullet/particle
	fire_delay = 10
	charge_cost = 200	//slightly more shots than lasers
	var/safetycatch = 0 as num //if 1, won't let you fire in pressurised environment, rather than malfunctioning
	var/obj/item/pressurelock/attached_safety
	recoil_mode = 0

CAPABILITIES(/obj/item/gun/energy/particle)
	configure(atom_rules(description_fluff = "An unconventional weapon, APP guns generate attogram-scale quantities of antimatter which \
	are then launched using an electromagnetic field. They are only suitable for use in depressurised environments, \
	else the antimatter pellet is liable to strike the air before it reaches the target. This can result in catastrophic \
	failure, making them unsuitable as military weapons in practical situations as they are prone to backfiring and \
	jamming, though they perform as adequately as any laser weapon in vacuum. Nonetheless, they have found a niche among \
	miners and salvage crews, as their lack of usefulness as a firearm in habitable areas means most authorities do not \
	classify them as dangerous weapons (at least, not dangerous to whoever they're pointed at) - instead, in most \
	jurisdictions including NT space, APP guns are officially classed as mining equipment rather than firearms."))
	configure(item_worn(slots = SLOT_BELT))
	owns_one(nameof(attached_safety), /obj/item/pressurelock)
	op("remove_safety", tool(TOOL_SCREWDRIVER), priority(OP_PRIORITY_PART), label("Remove safety"), when(req(PROC_REF(safety_attached))), begins(MSG(particle_gun/removing_safety)), wait(2.5 SECONDS), then(PROC_REF(safety_removed)))

MSG_DEF_SELF(particle_gun/removing_safety, span_notice("You begin removing %I% from %T%."))


/obj/item/gun/energy/particle/advanced //particle equivalent of AEG
	name = "Advanced anti-particle rifle"
	icon_state = "particle"
	item_state = "particle"
	desc = "An antiparticle projector gun with an enhanced power-generation unit."
	w_class = ITEMSIZE_LARGE	//bigger than a pistol, too.
	fire_delay = 6	//This one's not a handgun, it should have the same fire delay as everything else
	self_recharge = 1
	modifystate = null
	battery_lock = 1
	recharge_time = 6 // every 6 ticks, recharge 2 shots. Slightly slower than AEG.
	charge_delay = 10 //Starts recharging faster after firing than an AEG though.

CAPABILITIES(/obj/item/gun/energy/particle/advanced)
	configure(item_worn(slots = SLOT_BELT))
	configure(item_combat(force = 8))

/obj/item/gun/energy/particle/cannon //particle version of laser cannon
	name = "Anti-particle cannon"
	desc = "A giant beast of an antimatter gun, packed with an internal reactor to allow for extreme longevity on remote mining expeditions."
	icon_state = "heavyparticle"
	item_state = "heavyparticle"
	fire_sound = SFX_WEAPONS_LASERCANNONFIRE
	projectile_type = /obj/item/projectile/bullet/particle/heavy
	battery_lock = 1
	fire_delay = 15 // fires faster than a laser cannon. c'mon, it's an awesome-but-impractical endgame gun.
	w_class = ITEMSIZE_HUGE // So it can't fit in a backpack.
	one_handed_penalty = 8 // The thing's heavy and huge.
	accuracy = 3
	charge_cost = 400 // 6 shots
	self_recharge = 1
	charge_delay = 15 //won't start charging until it's ready to fire again
	recharge_time = 8 //40 ticks after that to refill the whole thing.

CAPABILITIES(/obj/item/gun/energy/particle/cannon)
	configure(item_worn(slots = SLOT_BACK))
	configure(item_combat(force = 10))

//special behaviours for particle guns below

/obj/item/gun/energy/particle/special_check(mob/user)
	if (..())
		var/turf/T = get_turf(src)
		var/datum/gas_mixture/environment = T ? T.return_air() : null
		var/pressure =  environment ? environment.return_pressure() : 0

		if (!power_supply || power_supply.charge < charge_cost)
			act_message(user, null, MSG_SELF(span_danger("*click*")), MSG_OTHERS(span_warning("*click*")), chat_type = MESSAGE_TYPE_WARNING)
			play_sfx(src, SFX_WEAPONS_EMPTY, 2)
			return 0
		if(pressure >= 10)
			if (safetycatch) //weapons with a pressure regulator simply won't fire
				act_message(user, src, MSG_SELF(span_danger("The pressure-interlock prevents you from firing %T%.")), MSG_OTHERS(span_warning("*click*")), chat_type = MESSAGE_TYPE_WARNING)
				play_sfx(src, SFX_WEAPONS_EMPTY, 2)
				return 0
			else if (prob(min(pressure, 100))) //pressure% chance of failing
				var/severity = rand(pressure)
				pressuremalfunction(severity, user, T)
				return 0
		return 1
	return 0

/obj/item/gun/energy/particle/proc/pressuremalfunction(severity as num, mob/user, turf/T) as null
	if (severity <= 10) // just doesn't fire. 10% chance in 100 atmo.
		act_message(user, src, MSG_SELF(span_danger("%T% jams.")), MSG_OTHERS(span_warning("*click*")), chat_type = MESSAGE_TYPE_WARNING)
		play_sfx(src, SFX_WEAPONS_EMPTY, 2)
	else if (severity <= 60) //50% chance of fizzling and wasting a shot
		act_message(user, src, MSG_SELF(span_danger("You fire %T%, but the shot fizzles in the air!")), \
			MSG_OTHERS(span_warning("%U% fires %T%, but the shot fizzles in the air!")), chat_type = MESSAGE_TYPE_WARNING)
		power_supply.set_charge(power_supply.charge - charge_cost)
		playsound(src, fire_sound, 100, 1)
		fx_sparks(T, 2)
	else if (severity <= 80) //20% chance of shorting out and emptying the cell
		act_message(user, src, MSG_SELF(span_danger("You pull the trigger, but %T% shorts out!")), \
			MSG_OTHERS(span_warning("%U% pulls the trigger, but %T% shorts out!")), chat_type = MESSAGE_TYPE_WARNING)
		power_supply.set_charge(0)
		fx_sparks(T, 2)
	else if (severity <= 90) //10% chance of breaking the gun
		act_message(user, src, MSG_SELF(span_danger("You pull the trigger, but %T% bursts into a shower of sparks!")), \
			MSG_OTHERS(span_warning("%U% pulls the trigger, but %T% erupts in a shower of sparks!")), chat_type = MESSAGE_TYPE_WARNING)
		fx_sparks(T, 2)
		power_supply.set_charge(0)
		power_supply.set_maxcharge(1) //just to avoid div/0 runtimes
		power_supply.desc += " It seems to be burnt out!"
		desc += " The casing is covered in scorch-marks."
		fire_delay += fire_delay // even if you swap out the cell for a good one, the gun's cluckety-clucked.
		set_charge_cost(charge_cost + charge_cost)
	else if (severity <= 150) // 10% chance of exploding
		act_message(user, src, MSG_SELF(span_danger("%T% explodes!")), MSG_OTHERS(span_danger("%U% pulls the trigger, but %T% explodes!")), chat_type = MESSAGE_TYPE_WARNING)
		log_and_message_admins("blew themself up with a particle gun.", user)
		explosion(T, -1, -1, 1, 1)
		consume(src, user)
	else //can only possibly happen if you're dumb enough to fire it in an OVER pressure environment, over 150kPa
		act_message(user, src, MSG_SELF(span_danger("%T% explodes catastrophically!")), MSG_OTHERS(span_danger("%U% pulls the trigger, but %T% explodes!")), chat_type = MESSAGE_TYPE_WARNING)
		log_and_message_admins("blew their dumb ass up with a particle gun.", user)
		explosion(T, -1, 1, 2, 2)
		consume(src, user)

/obj/item/gun/energy/particle/cannon/pressuremalfunction(severity as num, user /*: /mob */, T /*: /turf */)
	..(severity*2, user, T)


/// A pressure interlock is fitted.
/obj/item/gun/energy/particle/proc/safety_attached(datum/act/op/A) /*returns: path*/
	return (read_once(safetycatch) && attached_safety) ? null : /datum/msg/req_failed

/obj/item/gun/energy/particle/proc/safety_removed(datum/act/op/A) as null
	var/mob/user = A.actor
	if(!attached_safety)
		return
	to_chat(user, span_notice("You remove \the [attached_safety] from \the [src]."))
	user.put_in_hands(rel_take(src, nameof(attached_safety)))
	safetycatch = 0

/// Old attackby.
/obj/item/gun/energy/particle/gun_item(datum/act/op/A)
	var/mob/user = A.actor
	var/obj/item/held = A.held
	if(istype(held, /obj/item/pressurelock))
		if(safetycatch)
			to_chat(user, span_notice("\The [src] already has a [attached_safety]."))
			return OP_PASS
		to_chat(user, span_notice("You insert \the [held] into \the [src]."))
		if(!move_into(src, nameof(src.attached_safety), held, user))
			return OP_PASS
		safetycatch = 1
		return OP_PASS

	return ..()


// accessory

/obj/item/pressurelock
	name = "Pressure interlock"
	icon = 'icons/obj/gun.dmi'
	icon_state = "pressurelock"
	desc = "A safety interlock that can be installed in an antiparticle projector. It prevents the weapon from discharging in pressurised environments."
	w_class = ITEMSIZE_TINY

// projectiles below

/obj/item/projectile/bullet/particle
	name = "antimatter pellet"
	icon = 'icons/obj/projectiles_vr.dmi'
	icon_state = "particle"
	damage = 40

CAPABILITIES(/obj/item/projectile/bullet/particle)
	configure(item_combat(injury_kind = INJURY_BURN, embed_chance = 0))

/obj/item/projectile/bullet/particle/heavy
	name = "antimatter slug"
	icon_state = "particle-heavy"
	damage = 80 // same as a laser cannon

CAPABILITIES(/obj/item/projectile/bullet/particle/heavy)
	configure(light_glow(range = 3, power = 1, color = "#CCFFFF"))
	configure(light_glow(range = 3, power = 1, color = "#CCFFFF"))
	configure(item_combat(armor_penetration = 25))

/turf/simulated/mineral/bullet_act(obj/item/projectile/Proj)
	if(istype(Proj, /obj/item/projectile/bullet/particle))
		if(prob(Proj.damage))
			GetDrilled()
	..()
