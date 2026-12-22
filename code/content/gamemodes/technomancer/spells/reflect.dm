/datum/technomancer/spell/reflect
	name = "Reflect"
	desc = "Emits a protective shield fron your hand in front of you, which will reflect one attack back at the attacker."
	cost = 100
	obj_path = /obj/item/spell/reflect
	ability_icon_state = "tech_reflect"
	category = DEFENSIVE_SPELLS

/obj/item/spell/reflect
	name = "\proper reflect shield"
	icon_state = "reflect"
	desc = "A very protective combat shield that'll reflect the next attack at the unfortunate person who tried to shoot you."
	aspect = ASPECT_FORCE
	toggled = 1
	var/reflecting = 0 as num
	var/damage_to_energy_multiplier = 60.0 as num //Determines how much energy to charge for blocking, e.g. 20 damage attack = 1200 energy cost

CAPABILITIES(/obj/item/spell/reflect)
	setup(PROC_REF(start_shield_timer))
	look_glow(GLOW(3, 2, "#006AFF"))

/// The caster is told how long the shield lasts, and it expires then.
/obj/item/spell/reflect/proc/start_shield_timer() as null
	to_chat(owner_ref(), span_notice("Your shield will expire in 5 seconds!"))
	expire(5 SECONDS)

// the caster is told the shield expired.
/obj/item/spell/reflect/on_destroy(force as num)
	if(owner_ref())
		to_chat(owner_ref(), span_danger("Your shield expires!"), type = MESSAGE_TYPE_WARNING)
	..()

/obj/item/spell/reflect/handle_shield(mob/user, damage as num, atom/damage_source = null, mob/attacker = null, def_zone = null as text, attack_text = "the attack" as text)
	if(user.incapacitated())
		return 0

	var/damage_to_energy_cost = (damage_to_energy_multiplier * damage)

	if(!pay_energy(damage_to_energy_cost))
		to_chat(owner_ref(), span_danger("Your shield fades due to lack of energy!"), type = MESSAGE_TYPE_WARNING)
		consume(src, user)
		return 0

	//block as long as they are not directly behind us
	var/bad_arc = reverse_direction(user.dir) //arc of directions from which we cannot block
	if(check_shield_arc(user, bad_arc, damage_source, attacker))

		if(istype(damage_source, /obj/item/projectile))
			var/obj/item/projectile/P = damage_source

			if(P.starting && !P.reflected)
				act_message(user, null, others = span_danger("%U%'s [src.name] reflects [attack_text]!"))

				var/turf/curloc = get_turf(user)

				// redirect the projectile
				P.redirect(P.starting.x, P.starting.y, curloc, user)
				P.reflected = 1
				if(check_for_scepter())
					P.damage = P.damage * 1.5

				fx_sparks(src, 5, FALSE)
				play_sfx(src, SFX_WEAPONS_BLADE1)
				// now send a log so that admins don't think they're shooting themselves on purpose.
				add_attack_logs(user,attacker,"Reflected [attacker]'s attack")

				if(!reflecting)
					reflecting = 1
					after(src, 2 SECONDS, PROC_REF(expire_reflect)) //To ensure that most or all of a burst fire cycle is reflected.

				return PROJECTILE_CONTINUE // complete projectile permutation

		else if(istype(damage_source, /obj/item))
			var/obj/item/W = damage_source
			if(attacker)
				W.attack(attacker)
				to_chat(attacker, span_danger("Your [damage_source.name] goes through \the [src] in one location, comes out \
				on the same side, and hits you!"))

				fx_sparks(src, 5, FALSE)
				play_sfx(src, SFX_WEAPONS_BLADE1)

				add_attack_logs(user,attacker,"Reflected [attacker]'s attack")

				if(!reflecting)
					reflecting = 1
					after(src, 2 SECONDS, PROC_REF(expire_reflect)) //To ensure that most or all of a burst fire cycle is reflected.
		return 1
	return 0

/obj/item/spell/reflect/proc/expire_reflect() as null
	to_chat(owner_ref(), span_danger("Your shield fades due being used up!"), type = MESSAGE_TYPE_WARNING)
	spent(src)

