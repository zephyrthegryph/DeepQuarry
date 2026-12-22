//File dedicated to my assorted syndicate mobtypes! -- Serdy

/mob/living/simple_mob/vore/otie/syndicate //Spawn this one only if you're looking for a bad time. Not friendly.
	name = "commandotie"
	desc = "The classic bioengineered longdog, now in treacherous anarchist flavor!"
	tt_desc = "Otus robustus"
	icon = 'icons/mob/vore64x32_ch.dmi'
	icon_state = "syndotie_std"
	icon_living = "syndotie_std"
	icon_dead = "syndotie_std-dead"
	icon_rest = "syndotie_std_rest"
	endurance = 200
	minbodytemp = 200
	melee_damage_lower = 15
	melee_damage_upper = 20
	see_in_dark = 8
	response_help = "pets"
	response_disarm = "bops"
	response_harm = "hits"
	attacktext = list("mauled","chomped","savaged")
	friendly = list("nuzzles", "slobberlicks", "noses softly at", "noseboops", "headbumps against", "leans on", "nibbles affectionately on")
	movement_cooldown = -2.5
	melee_attack_delay = 0
	default_pixel_x = -16
	pixel_x = -16
	pixel_y = 0
	melee_miss_chance = 0
	can_buckle = TRUE
	mount_offset_y = 10
	tame_chance = 0


	// Leaping is a special attack, so these values determine when leap can happen.
	// Leaping won't occur if its on cooldown.
	special_attack_min_range = 1
	special_attack_max_range = 7
	special_attack_cooldown = 5 SECONDS

	var/leap_warmup = 0.5 SECOND as num // How long the leap telegraphing is.
	var/leap_sound = SFX_WEAPONS_SPIDERLUNGE as text

	player_msg = "You are very fast, and " + span_bold("can perform a leaping attack") + " by clicking on someone from a short distance away.<br>\
	If the leap succeeds, the target will be knocked down briefly and you will be on top of them.<br>\
	Note that there is a short delay before you leap!<br>\
	In addition, you will do more damage to incapacitated opponents."

CAPABILITIES(/mob/living/simple_mob/vore/otie/syndicate)
	configure(atom_rules(armor_spec = "melee=20;bullet=10;laser=20;energy=5;bio=100;rad=100"))
	configure(mob_rules(faction = "syndicate"))
	configure(living_rules(say_list_type = /datum/say_list/otie))
	configure(butchery_rules(meat_amount = 6))
	configure(buckle_rules(max_mobs = 1, movable = TRUE, lying = FALSE))

/mob/living/simple_mob/vore/otie/syndicate/chubby //Spawn this one only if you're looking for a bad time. Not friendly.
	name = "chubby commandotie"
	desc = "The classic bioengineered longdog, now in treacherous anarchist flavor! This one is an absolute unit, too."
	tt_desc = "Otus robustus"
	icon = 'icons/mob/vore64x32_ch.dmi'
	icon_state = "syndcotie_std"
	icon_living = "syndcotie_std"
	icon_dead = "syndcotie_std-dead"
	icon_rest = "syndcotie_std_rest"
	endurance = 350
	melee_attack_delay = 0.5
	movement_cooldown = 0
	special_attack_min_range = 1
	special_attack_max_range = 3
	special_attack_cooldown = 30 SECONDS


CAPABILITIES(/mob/living/simple_mob/vore/otie/syndicate/chubby)
	configure(atom_rules(armor_spec = "melee=30;bullet=30;laser=30;energy=15;bio=100;rad=100"))
	configure(butchery_rules(meat_amount = 12))

/mob/living/simple_mob/vore/otie/syndicate/apply_bonus_melee_damage(atom/A, damage_amount as num)
	if(isliving(A))
		var/mob/living/L = A
		if(L.incapacitated(INCAPACITATION_DISABLED))
			return damage_amount * 1.5
	return ..()

/mob/living/simple_mob/vore/otie/syndicate/do_special_attack(atom/A, stance as num|text)
	ai_busy_begin()
	do_windup_animation(A, leap_warmup)
	after(src, leap_warmup, PROC_REF(do_special_attack_1), with = list(A), keeps_dead = TRUE) // For the telegraphing.


/mob/living/simple_mob/vore/otie/syndicate/proc/do_special_attack_1(atom/A) as null

	set_status_flags(status_flags | LEAPING)
	act_message(src, A, null, MSG_OTHERS(span_danger("%U% leaps at %T%!")))
	throw_at(get_step(get_turf(A), get_dir(src, A)), special_attack_max_range+1, 1, src)
	playsound(src, leap_sound, 75, 1)

	after(src, 0.5 SECONDS, PROC_REF(do_special_attack_2))

/mob/living/simple_mob/vore/otie/syndicate/proc/do_special_attack_2() as num

	if(status_flags & LEAPING)
		set_status_flags(status_flags & ~LEAPING)

	var/turf/T = get_turf(src)


	// Now for the stun.
	var/mob/living/victim = null
	for(var/mob/living/L in turf_contents_of_type(T, /mob/living))
		if(L == src)
			continue

		if(ishuman(L))
			var/mob/living/carbon/human/H = L
			if(H.check_shields(damage = 0, damage_source = src, attacker = src, def_zone = null, attack_text = "the leap"))
				continue // We were blocked.

		victim = L
		break

	if(victim)
		victim.status_at_least(STAT_WEAKENED, 2)
		act_message(src, victim, null, MSG_OTHERS(span_danger("%U% knocks down %T%!")))
		to_chat(victim, span_critical("\The [src] jumps on you!"))
		. = TRUE

	ai_busy_end()
/mob/living/simple_mob/vore/wolf/direwolf/syndicate
	name = "mercenary commandoggo"
	desc = "A huge white furred wolfdog, wearing a blood red combat harness. They look ravenously hungry, too..."
	tt_desc = "Canis maxdirus"
	icon = 'icons/mob/vore64x32_ch.dmi'
	icon_dead = "synddog_wht-dead"
	icon_living = "synddog_wht"
	icon_state = "synddog_wht"
	icon_rest = "synddog_wht_rest"
	default_pixel_x = -16
	pixel_x = -16
	pixel_y = 0
	movement_cooldown = 0
	harm_intent_damage = 10
	melee_damage_lower = 30
	melee_damage_upper = 35
	endurance = 350
	melee_attack_delay = 1
	minbodytemp = 0

	mount_offset_y = 14
	mount_offset_x = 2
	can_buckle = TRUE
	vore_icons = SA_ICON_LIVING | SA_ICON_REST

CAPABILITIES(/mob/living/simple_mob/vore/wolf/direwolf/syndicate)
	configure(atom_rules(armor_spec = "melee=40;bullet=20;laser=20;energy=15;bio=100;rad=100"))
	configure(mob_rules(faction = "syndicate"))
	configure(buckle_rules(max_mobs = 1, movable = TRUE, lying = FALSE))

/mob/living/simple_mob/vore/wolf/direwolf/syndicate/black
	name = "mercenary commandoggo"
	desc = "A huge black furred wolfdog, wearing a blood red combat harness. They look ravenously hungry, too..."
	tt_desc = "Canis maxdirus"
	icon = 'icons/mob/vore64x32_ch.dmi'
	icon_dead = "synddog_blk-dead"
	icon_living = "synddog_blk"
	icon_state = "synddog_blk"
	icon_rest = "synddog_blk_rest"

CAPABILITIES(/mob/living/simple_mob/vore/wolf/direwolf/syndicate/black)
	configure(mob_rules(faction = "syndicate"))


/mob/living/simple_mob/vore/wolftaur/syndicate
	name = "mercenary commando"
	desc = "A tough looking armored canid creature armed with a battle rifle."
	icon = 'icons/mob/vore64x32_ch.dmi'
	icon_dead = "synditaur"
	icon_living = "synditaur"
	icon_state = "synditaur"
	icon_rest = "synditaur"
	endurance = 200
	harm_intent_damage = 5
	melee_damage_lower = 15
	melee_damage_upper = 20
	response_help = "heavily pets"
	response_disarm = "shoves"
	response_harm = "bites"
	attacktext = list("punched","clawed")
	random_skin = 0
	default_pixel_x = -16
	pixel_x = -16
	pixel_y = 0
	random_skin = 0

	var/exploded = FALSE as num
	var/explosion_dev_range		= 0 as num
	var/explosion_heavy_range	= 0 as num
	var/explosion_light_range	= 1 as num
	var/explosion_flash_range	= 6 as num

	var/explosion_delay_lower	= 0 SECOND as num	// Lower bound for explosion delay.
	var/explosion_delay_upper	= 1 SECONDS as num	// Upper bound.

	loot_list = list(/obj/item/gun/projectile/automatic/z8 = 1)

	projectiletype = /obj/item/projectile/bullet/rifle/a545
	projectilesound = SFX_WEAPONS_SERDY_TYPE901
	projectile_dispersion = 3
	projectile_accuracy = -15
	reload_max = 30



CAPABILITIES(/mob/living/simple_mob/vore/wolftaur/syndicate)
	configure(atom_rules(armor_spec = "melee=40;bullet=30;laser=20;energy=5;bomb=50;bio=100;rad=100"))
	configure(mob_rules(faction = "syndicate"))
	configure(living_rules(say_list_type = /datum/say_list/merc))
	configure(mob_kind(attack_cooldown = 8))

/mob/living/simple_mob/vore/wolftaur/syndicate/on_death(gibbed as num)
	act_message(src, null, null, MSG_OTHERS(span_critical("%U%'s explosive implant lets out a shrill beep!!!")))
	var/delay = rand(explosion_delay_lower, explosion_delay_upper)
	color_sequence(syndimob_warning_flash(delay))

	after(src, delay, PROC_REF(implant_detonates))
	return ..()

/mob/living/simple_mob/vore/wolftaur/syndicate/alt1
	icon_dead = "synditaur_r1"
	icon_living = "synditaur_r1"
	icon_state = "synditaur_r1"
	icon_rest = "synditaur_r1"
/mob/living/simple_mob/vore/wolftaur/syndicate/alt2
	icon_dead = "synditaur_r3"
	icon_living = "synditaur_r3"
	icon_state = "synditaur_r3"
	icon_rest = "synditaur_r3"
/mob/living/simple_mob/vore/wolftaur/syndicate/alt3
	icon_dead = "synditaur_r2"
	icon_living = "synditaur_r2"
	icon_state = "synditaur_r2"
	icon_rest = "synditaur_r2"


/mob/living/simple_mob/vore/wolftaur/syndicate/lmg
	name = "mercenary commando heavy"
	desc = "A tough looking armored canid creature armed with an LMG!"
	icon_dead = "synditaur_lmg"
	icon_living = "synditaur_lmg"
	icon_state = "synditaur_lmg"
	icon_rest = "synditaur_lmg"
	loot_list = list(/obj/item/gun/projectile/automatic/l6_saw = 1)
	projectiletype = /obj/item/projectile/bullet/pistol
	projectilesound = SFX_WEAPONS_BALLISTICS_A545
	projectile_dispersion = 12
	projectile_accuracy = -25
	random_skin = 0
	reload_max = 50

CAPABILITIES(/mob/living/simple_mob/vore/wolftaur/syndicate/lmg)
	configure(mob_rules(faction = "syndicate"))
	configure(mob_kind(attack_cooldown = 0.3))

/mob/living/simple_mob/vore/wolftaur/syndicate/smg
	name = "mercenary commando"
	desc = "A tough looking armored canid creature armed with an SMG!"
	icon_dead = "synditaur_smg"
	icon_living = "synditaur_smg"
	icon_state = "synditaur_smg"
	icon_rest = "synditaur_smg"
	loot_list = list(/obj/item/gun/projectile/automatic/p90 = 15)
	projectiletype = /obj/item/projectile/bullet/a57
	projectilesound = SFX_WEAPONS_BALLISTICS_A545
	projectile_dispersion = 1
	projectile_accuracy = -10
	random_skin = 0
	reload_max = 15

CAPABILITIES(/mob/living/simple_mob/vore/wolftaur/syndicate/smg)
	configure(mob_rules(faction = "syndicate"))
	configure(mob_kind(attack_cooldown = 0.1))
/*
/mob/living/simple_mob/vore/wolftaur/syndicate/awp
	name = "mercenary commando sniper"
	desc = "A tough looking armored canid creature armed with a sniper rifle!"
	icon_dead = "synditaur_awp"
	icon_living = "synditaur_awp"
	icon_state = "synditaur_awp"
	icon_rest = "synditaur_awp"
	loot_list = list(/obj/item/gun/projectile/automatic/serdy/awp = 1)
	projectiletype = /obj/item/projectile/bullet/rifle/a338
	projectilesound = SFX_WEAPONS_BALLISTICS_A762X54
	projectile_dispersion = 0
	projectile_accuracy = 50
	random_skin = 0
	ranged_attack_delay = 2.5
	reload_max = 5

CAPABILITIES(/mob/living/simple_mob/vore/wolftaur/syndicate/awp)
	configure(mob_rules(faction = "syndicate"))
	configure(mob_kind(attack_cooldown = 30))
\*
*/

///commented this guy out because i couldn't figure out how to make him do the neat little laser pointer targeting thingy the regular merc sniper does before blastin' - Serdy

/mob/living/simple_mob/vore/wolftaur/syndicate/proc/implant_detonates() as null
	// The actual boom.
	if(src && !exploded)
		act_message(src, null, null, MSG_OTHERS(span_danger("%U%'s body violentl explodes!")))
		exploded = TRUE
		new /obj/effect/decal/cleanable/blood/gibs(src.loc)
		explosion(src.loc, explosion_dev_range, explosion_heavy_range, explosion_light_range, explosion_flash_range)
		gib(src)

/// White and pale red, alternating, one colour per decisecond for `steps` deciseconds.
/proc/syndimob_warning_flash(steps as num) as /list /*returns: list(text)*/
	. = list()
	for(var/i = 1 to steps)
		. += (i % 2 == 0) ? "#FFFFFF" : "#FF7777"
