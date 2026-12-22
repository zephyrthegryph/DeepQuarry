/obj/structure/cult
	density = TRUE
	anchored = TRUE
	icon = 'icons/obj/cult.dmi'

/obj/structure/cult/cultify()
	return

/obj/structure/cult/talisman
	name = "Altar"
	desc = "A bloodstained altar dedicated to Nar-Sie."
	icon_state = "talismanaltar"

/obj/structure/cult/forge
	name = "Daemon forge"
	desc = "A forge used in crafting the unholy weapons used by the armies of Nar-Sie."
	icon_state = "forge"

/obj/structure/cult/pylon
	name = "Pylon"
	desc = "A floating crystal that hums with an unearthly energy."
	icon_state = "pylon"
	var/shatter_message = "The pylon shatters!" as text
	var/impact_sound = SFX_EFFECTS_GLASSHIT as text
	var/shatter_sound = SFX_EFFECTS_GLASSBR3 as text

	var/activation_cooldown = 30 SECONDS as num
	COOLDOWN_DECLARE(activation_cooldown_until)
	proximity_tracked = TRUE

/obj/structure/cult/pylon/var/isbroken = FALSE as num
CAPABILITIES(/obj/structure/cult/pylon)
	configure(light_glow(range = 5, color = "#3e0000"))
	/// Surges near players while intact; a broken pylon does nothing until repaired.
	every(2 SECONDS, then(PROC_REF(pylon_step)), when = all_of(not(nameof(isbroken)), STAT_RELEVANCE))
	op("hand", hand(), ungated(), label("Use"), then(PROC_REF(interaction_hand)))
	op("item", item(/obj/item), label("Use"), then(PROC_REF(interaction_item)))

/// Old attack_hand.
/obj/structure/cult/pylon/proc/interaction_hand(datum/act/op/A) as num
	var/mob/M = A.actor
	attackpylon(M, 5)
	return TRUE

/// A simple mob's (or a xeno's) generic hit on it, taken over (the hit/generic action): HOOK_DECLINE lets the default generic attack land.
/obj/structure/cult/pylon/smashed_by(datum/act/hit/generic/A)
	var/mob/user = A.attacker
	var/damage = A.damage
	attackpylon(user, damage)
	return OP_OK

/// Old attackby.
/obj/structure/cult/pylon/proc/interaction_item(datum/act/op/A) as num
	var/mob/user = A.actor
	var/obj/item/W = A.held
	attackpylon(user, combat_of(W).force)
	return OP_PASS

/obj/structure/cult/pylon/take_damage(damage as num)
	pylonhit(damage)

/obj/structure/cult/pylon/bullet_act(obj/item/projectile/Proj)
	pylonhit(Proj.get_structure_damage())

/obj/structure/cult/pylon/proc/pylonhit(damage as num) as null
	if(!isbroken)
		if(prob(1+ damage * 5))
			visible_message(span_danger("[shatter_message]"), chat_type = MESSAGE_TYPE_INFO)
			playsound(src,shatter_sound, 75, 1)
			set_isbroken(TRUE)
			set_density(FALSE)
			set_icon_state("[initial(icon_state)]-broken")
			set_glow(src, GLOW(0, null, null))

/obj/structure/cult/pylon/proc/attackpylon(mob/user as mob, damage as num) as null
	if(!isbroken)
		if(prob(1+ damage * 5))
			act_message(user, src, MSG_SELF(span_warning("You hit %T%, and its crystal breaks apart!")), \
				MSG_OTHERS(span_danger("%U% smashed %T%!")), \
				MSG_BLIND("You hear a tinkle of crystal shards."))
			user.do_attack_animation(src)
			playsound(src,shatter_sound, 75, 1)
			set_isbroken(TRUE)
			set_density(FALSE)
			set_icon_state("[initial(icon_state)]-broken")
			set_glow(src, GLOW(0, null, null))
		else
			to_chat(user, "You hit \the [src]!")
			playsound(src,impact_sound, 75, 1)
	else
		if(prob(damage * 2))
			to_chat(user, "You pulverize what was left of \the [src]!")
			consume(src, user)
		else
			to_chat(user, "You hit \the [src]!")
		playsound(src,impact_sound, 75, 1)

/obj/structure/cult/pylon/proc/repair(mob/user as mob) as null
	if(isbroken)
		to_chat(user, "You repair \the [src].")
		set_isbroken(FALSE)
		set_density(TRUE)
		set_icon_state(initial(icon_state))
		set_glow(src, GLOW(5, null, null))

// Returns 1 if the pylon does something special.
/obj/structure/cult/pylon/proc/pylon_unique() as num
	COOLDOWN_START(src, activation_cooldown_until, activation_cooldown)
	return 0

/// Acts only while a client is near (STAT_RELEVANCE, the proximity tracker); otherwise the every() parks until one comes near.
/obj/structure/cult/pylon/proc/pylon_step(datum/act/timer/A) as null
	if(COOLDOWN_FINISHED(src, activation_cooldown_until) && pylon_unique())
		flick("[initial(icon_state)]-surge",src)

/obj/structure/cult/tome
	name = "Desk"
	desc = "A desk covered in arcane manuscripts and tomes in unknown languages. Looking at the text makes your skin crawl."
	icon_state = "tomealtar"

//sprites for this no longer exist	-Pete
//(they were stolen from another game anyway)

/obj/effect/gateway
	name = "gateway"
	desc = "You're pretty sure that abyss is staring back."
	icon = 'icons/obj/cult.dmi'
	icon_state = "hole"
	density = TRUE
	anchored = TRUE
	var/spawnable = null //: list(path)|null

CAPABILITIES(/obj/effect/gateway)
	configure(movable_motion(unacidable = TRUE))

/obj/effect/gateway/active
	spawnable=list(
		/mob/living/simple_mob/animal/space/bats,
		/mob/living/simple_mob/creature,
		/mob/living/simple_mob/faithless
	)

/obj/effect/gateway/active/cult
	spawnable=list(
		/mob/living/simple_mob/animal/space/bats/cult,
		/mob/living/simple_mob/creature/cult,
		/mob/living/simple_mob/faithless/cult
	)

CAPABILITIES(/obj/effect/gateway/active/cult)
	configure(light_glow(range = 5, color = "#ff0000"))

/obj/effect/gateway/active/cult/cultify()
	return

CAPABILITIES(/obj/effect/gateway/active)
	configure(light_glow(range = 5, color = "#ff0000"))
	after_init(PROC_REF(open_delay), then(PROC_REF(spawn_and_qdel)))

/// An open gateway lets something through after 30 to 60 seconds.
/obj/effect/gateway/active/proc/open_delay(datum/act/timer/A) as num
	return rand(30, 60) SECONDS

/obj/effect/gateway/active/proc/spawn_and_qdel(datum/act/timer/A) as null
	if(LAZYLEN(spawnable))
		var/t = pick(spawnable)
		new t(get_turf(src))
	consume(src)

/obj/effect/gateway/active/Crossed(atom/A)
	if(A.is_incorporeal())
		return
	if(!isliving(A))
		return

	var/mob/living/M = A

	to_chat(M, span_danger("Walking into \the [src] is probably a bad idea, you think."), type = MESSAGE_TYPE_WARNING)
