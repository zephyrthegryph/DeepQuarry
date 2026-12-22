//Fodder
/mob/living/simple_mob/mechanical/cyber_horror
	name = "Cyber horror"
	desc = "What was once a man, twisted and warped by machine."
	icon = 'icons/mob/cyber_horror.dmi'
	icon_state = "cyber_horror"
	icon_dead = "cyber_horror_dead"
	icon_gib = "cyber_horror_dead"


	endurance = 175

	melee_damage_lower = 5
	melee_damage_upper = 10

	movement_cooldown = 3
	movement_sound = SFX_EFFECTS_HOUNDSTEP
	// To promote a more diverse weapon selection.


	response_help = "pokes"
	response_disarm = "gently pushes aside"
	response_harm = "hits"
	attacktext = list ("wildly struck", "lunged against", "battered")
	attack_sound = SFX_WEAPONS_PUNCH3

	var/emp_damage = 0 as num


CAPABILITIES(/mob/living/simple_mob/mechanical/cyber_horror)
	configure(atom_rules(armor_spec = "melee=25;bullet=25;laser=-20;bio=100;rad=100"))
	configure(mob_rules(faction = "synthtide"))
	configure(living_rules(say_list_type = /datum/say_list/cyber_horror))
	profile(nameof(vore_prefs), /datum/record/vore_prefs, fields = list("can_be_drop_prey" = FALSE))
	configure(mob_movement(hovering = TRUE))

/datum/say_list/cyber_horror
	speak = list("H@!#$$P M@!$#",
					"GHAA!@@#",
					"KR@!!N",
					"K!@@##L!@@ %!@#E",
					"G@#!$ H@!#%",
					"H!@%%@ @!E")
	emote_hear = list("sparks!", "groans.", "wails.", "sobs.")
	emote_see = list ("stares unblinkingly.", "jitters and twitches.", "emits a synthetic scream.", "rapidly twitches.", "convulses.", "twitches uncontrollably.", "goes stock still.")
	say_threaten = list ("FR@#DOM","EN@ T#I$-$","N0$ M^> B@!#")
	say_got_target = list("I *#@ Y@%","!E@#$P","F#RR @I","D0@#$ ##OK %","IT $##TS")
	threaten_sound = 'sound/mob/robots/cyber_horror.ogg'

// Fragile but dangerous
/mob/living/simple_mob/mechanical/cyber_horror/plasma_cyber_horror
	name = "Nanite husk"
	desc = "What was once a phoronoid, now a empty shell of malfunctioning nanites."
	icon_state = "plasma_cyber_horror"
	icon_dead = "plasma_cyber_horror_dead"

	endurance = 75

	melee_damage_lower = 5
	melee_damage_upper = 10
	attacktext = list("splattered on")
	attack_sound = SFX_EFFECTS_SLIME_SQUISH

// Do y'like brain damage?
	var/poison_chance = 100 as num
	var/poison_per_bite = 3 as num
	var/poison_type = "neurophage_nanites" as text

CAPABILITIES(/mob/living/simple_mob/mechanical/cyber_horror/plasma_cyber_horror)
	configure(atom_rules(armor_spec = "melee=40;bullet=-10;laser=40;bio=100;rad=100"))
	configure(living_rules(say_list_type = /datum/say_list/cyber_horror/plasma))

/datum/say_list/cyber_horror/plasma
	threaten_sound = 'sound/mob/robots/cyber_horror_plasma.ogg'

/mob/living/simple_mob/mechanical/cyber_horror/plasma_cyber_horror/apply_melee_effects(atom/A)
	if(isliving(A))
		var/mob/living/L = A
		if(L.reagents)
			var/target_zone = pick(BP_TORSO,BP_TORSO,BP_TORSO,BP_L_LEG,BP_R_LEG,BP_L_ARM,BP_R_ARM,BP_HEAD)
			if(!L.inject_refusal(src, target_zone))
				inject_poison(L, target_zone)

// Does actual poison injection, after all checks passed.
/mob/living/simple_mob/mechanical/cyber_horror/plasma_cyber_horror/proc/inject_poison(mob/living/L, target_zone as text) as null
	if(prob(poison_chance))
		to_chat(L, span_warning("You feel nanites digging into your skin!"))
		L.reagents.add_reagent(poison_type, poison_per_bite)


// Mech Shredder
/mob/living/simple_mob/mechanical/cyber_horror/ling_cyber_horror
	name = "Nanite abomination"
	desc = "What was once something, now an exposed shell with lashing cables."
	icon_state = "ling_cyber_horror"
	icon_dead = "ling_cyber_horror_dead"

	endurance = 250
// Four attacks per second.
	melee_damage_lower = 10
	melee_damage_upper = 20
	attack_armor_pen = 50
	attack_injury_kind = INJURY_CUT
	attack_sound = SFX_MOB_ROBOTS_CYBER_HORROR_CHANGELINGMELEE
	attacktext = list ("sliced", "diced", "lashed", "shredded")
// Slow as all sin
	movement_cooldown = 9
	movement_sound = SFX_EFFECTS_HOUNDSTEP


// You do NOT Want to get in touchy range of this thing.


// Leaping is a special attack, so these values determine when leap can happen.
// Leaping won't occur if its on cooldown, set to a minute due to it purely break formations.
	special_attack_min_range = 2
	special_attack_max_range = 7
	special_attack_cooldown = 60 SECONDS
// How long the leap telegraphing is.
	var/leap_warmup = 2 SECOND as num
	var/leap_sound = SFX_MOB_ROBOTS_CYBER_HORROR_CHANGELINGLEAP as text

CAPABILITIES(/mob/living/simple_mob/mechanical/cyber_horror/ling_cyber_horror)
	configure(atom_rules(armor_spec = "melee=75;bullet=-10;laser=-25;bio=100;rad=100"))
	configure(living_rules(say_list_type = /datum/say_list/cyber_horror/ling))
	configure(mob_movement(hovering = TRUE))
	configure(mob_kind(attack_cooldown = 2.5))

/datum/say_list/cyber_horror/ling
	threaten_sound = 'sound/mob/robots/cyber_horror_changeling.ogg'

// Multiplies damage if the victim is stunned in some form, including a successful leap.
/mob/living/simple_mob/mechanical/cyber_horror/ling_cyber_horror/apply_bonus_melee_damage(atom/A, damage_amount as num)
	if(isliving(A))
		var/mob/living/L = A
		if(L.incapacitated(INCAPACITATION_DISABLED))
			return damage_amount * 2.5
	return ..()

// The actual leaping attack.
/mob/living/simple_mob/mechanical/cyber_horror/ling_cyber_horror/do_special_attack(atom/A, stance as num|text)
	ai_busy_begin()
	// Telegraph, since getting stunned suddenly feels bad.
	do_windup_animation(A, leap_warmup)
	// For the telegraphing.
	after(src, leap_warmup, PROC_REF(do_special_attack_1), with = list(A), keeps_dead = TRUE)


/mob/living/simple_mob/mechanical/cyber_horror/ling_cyber_horror/proc/do_special_attack_1(atom/A) as null

	// Do the actual leap.
	// Lets us pass over everything.
	set_status_flags(status_flags | LEAPING)
	act_message(src, A, null, MSG_OTHERS(span_danger("%U% leaps at %T%!")))
	throw_at(get_step(get_turf(A), get_dir(src, A)), special_attack_max_range+1, 1, src)
	playsound(src, leap_sound, 75, 1)
	// For the throw to complete. It won't hold up the AI SSticker due to waitfor being false.
	after(src, 0.5 SECONDS, PROC_REF(do_special_attack_2), with = list(A))

/mob/living/simple_mob/mechanical/cyber_horror/ling_cyber_horror/proc/do_special_attack_2(atom/A) as num

	// Revert special passage ability.
	if(status_flags & LEAPING)
		set_status_flags(status_flags & ~LEAPING)
	// Where we landed. This might be different than A's turf.
	var/turf/T = get_turf(src)


	// Now for the stun.
	var/mob/living/victim = null
	// So player-controlled cyber horrors only need to click the tile to stun them.
	for(var/mob/living/L in turf_contents_of_type(T, /mob/living))
		if(L == src)
			continue

		if(ishuman(L))
			var/mob/living/carbon/human/H = L
			if(H.check_shields(damage = 0, damage_source = src, attacker = src, def_zone = null, attack_text = "the leap"))
	// We were blocked.
				continue

		victim = L
		break

	if(victim)
		victim.status_at_least(STAT_WEAKENED, 2)
		act_message(src, victim, null, MSG_OTHERS(span_danger("%U% knocks down %T%!")))
		to_chat(victim, span_critical("\The [src] jumps on you!"))
		. = TRUE

	ai_busy_end()
//Slightly more durable fodder
/mob/living/simple_mob/mechanical/cyber_horror/vox
	name = "Vox shambles"
	desc = "Once a Vox now torn and changed, peices of a Durand has been grafted onto it."
	icon_state = "vox_cyber_horror"
	icon_dead = "vox_cyber_horror_dead"


CAPABILITIES(/mob/living/simple_mob/mechanical/cyber_horror/vox)
	configure(atom_rules(armor_spec = "melee=40;bullet=30;laser=30;bio=100;rad=100"))
	configure(living_rules(say_list_type = /datum/say_list/cyber_horror/vox))

/datum/say_list/cyber_horror/vox
	threaten_sound = 'sound/mob/robots/cyber_horror_vox.ogg'


// Hit and run mob
/mob/living/simple_mob/mechanical/cyber_horror/tajaran
	name = "Tajaran cyber stalker"
	desc = "A mangled mess of machine and fur, light seems to bounce off it."
	icon_state = "tajaran_cyber_horror"
	icon_dead = "tajaran_cyber_horror_dead"
	attack_sound = SFX_WEAPONS_MELEETEAR



	var/cloaked_alpha = 30 as num
	var/cloaked_bonus_damage = 30 as num
	var/cloaked_weaken_amount = 3 as num
	var/cloak_cooldown = 10 SECONDS as num
	COOLDOWN_DECLARE(uncloak_cooldown)

/datum/say_list/cyber_horror/tajaran
	threaten_sound = 'sound/mob/robots/cyber_horror_tajaran.ogg'

/mob/living/simple_mob/mechanical/cyber_horror/tajaran/cloak()
	if(get_cloaked(src))
		return
	set_alpha_source(SRC_ALPHA_CREATURE_CLOAK, cloaked_alpha/255, animate_time = 1 SECOND)
	assign_cloaked(src, TRUE)

/mob/living/simple_mob/mechanical/cyber_horror/tajaran/uncloak()
	COOLDOWN_START(src, uncloak_cooldown, cloak_cooldown)
	if(!get_cloaked(src))
		return
	clear_alpha_source(SRC_ALPHA_CREATURE_CLOAK, animate_time = 1 SECOND)
	assign_cloaked(src, FALSE)

/mob/living/simple_mob/mechanical/cyber_horror/tajaran/proc/can_cloak() as num
	if(stat)
		return FALSE
	if(!COOLDOWN_FINISHED(src, uncloak_cooldown))
		return FALSE

	return TRUE

/mob/living/simple_mob/mechanical/cyber_horror/tajaran/break_cloak()
	uncloak()

/mob/living/simple_mob/mechanical/cyber_horror/tajaran/is_cloaked()
	return get_cloaked(src)

/mob/living/simple_mob/mechanical/cyber_horror/tajaran/life_special(datum/seq_frame/life/F)
	if(!get_cloaked(src) && src.can_cloak())
		src.cloak()

/mob/living/simple_mob/mechanical/cyber_horror/tajaran/apply_bonus_melee_damage(atom/A, damage_amount as num)
	if(get_cloaked(src))
		return damage_amount + cloaked_bonus_damage
	return ..()

/mob/living/simple_mob/mechanical/cyber_horror/tajaran/apply_melee_effects(atom/A)
	if(get_cloaked(src))
		if(isliving(A))
			var/mob/living/L = A
			L.status_at_least(STAT_WEAKENED, cloaked_weaken_amount)
			to_chat(L, span_danger("\The [src] tears into you!"))
			play_sfx(L, SFX_WEAPONS_SPIDERLUNGE)
	uncloak()
	..()

CAPABILITIES(/mob/living/simple_mob/mechanical/cyber_horror/tajaran)
	configure(living_rules(say_list_type = /datum/say_list/cyber_horror/tajaran))
	on_notice(/datum/notice/hit/projectile, then(PROC_REF(hit_breaks_cloak)))

/mob/living/simple_mob/mechanical/cyber_horror/tajaran/hit_with_weapon(obj/item/O, mob/living/user, effective_force as num, hit_zone as text)
	. = ..()
	break_cloak()


//Arcing Ranged Mob
/mob/living/simple_mob/mechanical/cyber_horror/grey
	name = "Twisted cyber horror"
	desc = "A mess of machine and organic, it's hard to even know what it was before."
	icon_state = "grey_cyber_horror"
	icon_dead = "grey_cyber_horror_dead"
	endurance = 100

	projectiletype = /obj/item/projectile/arc/blue_energy
	projectilesound = SFX_WEAPONS_PLASMANEW


CAPABILITIES(/mob/living/simple_mob/mechanical/cyber_horror/grey)
	configure(atom_rules(armor_spec = "melee=-30;bullet=10;laser=10;bio=100;rad=100"))
	configure(living_rules(say_list_type = /datum/say_list/cyber_horror/grey))

/datum/say_list/cyber_horror/grey
	threaten_sound = 'sound/mob/robots/cyber_horror_grey.ogg'


//Direct Ranged Mob
/mob/living/simple_mob/mechanical/cyber_horror/corgi
	name = "Malformed Corgi"
	desc = "Pieces of metal and technology is embedded in this Ian."
	icon_state = "corgi_cyber_horror"
	icon_dead = "corgi_cyber_horror_dead"
	endurance = 50

	projectiletype = /obj/item/projectile/beam/drone
	projectilesound = SFX_WEAPONS_SMALLLASER
	movement_sound = SFX_EFFECTS_SERVOSTEP

CAPABILITIES(/mob/living/simple_mob/mechanical/cyber_horror/corgi)
	configure(living_rules(say_list_type = /datum/say_list/cyber_horror/corgi))
	configure(mob_kind(attack_cooldown = 4))


/datum/say_list/cyber_horror/corgi
	threaten_sound = 'sound/mob/robots/cyber_horror_corgi.ogg'


//Cats and mayhem
/mob/living/simple_mob/mechanical/cyber_horror/cat_cyber_horror
	name = "Twisted cat"
	desc = "While most things are acceptable, putting cat legs on this - only made it worse."

	icon_state = "cat_cyber_horror"
	icon_dead = "cat_cyber_horror_dead"

	endurance = 40
	movement_cooldown = 0
	movement_sound = SFX_EFFECTS_SERVOSTEP

	pass_flags = PASSTABLE

	melee_damage_lower = 2
	melee_damage_upper = 2
// Four attacks per second.
	attack_injury_kind = INJURY_CUT
	attack_sound = SFX_WEAPONS_BITE

	attacktext = list("jabbed", "injected")

// Do y'like drugs?
	var/poison_chance = 75 as num
	var/poison_per_bite = 3 as num
	var/poison_type = REAGENT_ID_MINDBREAKER as text

CAPABILITIES(/mob/living/simple_mob/mechanical/cyber_horror/cat_cyber_horror)
	configure(living_rules(say_list_type = /datum/say_list/cyber_horror/cat))
	configure(mob_kind(attack_cooldown = 2.5))
	configure(mob_movement(swap = 0, push = 0))

/datum/say_list/cyber_horror/cat
	threaten_sound = 'sound/mob/robots/cyber_horror_cat.ogg'

/mob/living/simple_mob/mechanical/cyber_horror/cat_cyber_horror/apply_melee_effects(atom/A)
	if(isliving(A))
		var/mob/living/L = A
		if(L.reagents)
			var/target_zone = pick(BP_TORSO,BP_TORSO,BP_TORSO,BP_L_LEG,BP_R_LEG,BP_L_ARM,BP_R_ARM,BP_HEAD)
			if(!L.inject_refusal(src, target_zone))
				inject_poison(L, target_zone)

// Does actual poison injection, after all checks passed.
/mob/living/simple_mob/mechanical/cyber_horror/cat_cyber_horror/proc/inject_poison(mob/living/L, target_zone as text) as null
	if(prob(poison_chance))
		to_chat(L, span_warning("You feel an uncomfortable prick!"))
		L.reagents.add_reagent(poison_type, poison_per_bite)

//These are the projectiles mobs use
/obj/item/projectile/beam/drone
	damage = 3

/obj/item/projectile/arc/blue_energy
	name = "energy missle"
	icon_state = "force_missile"
	damage = 12

CAPABILITIES(/obj/item/projectile/arc/blue_energy)
	configure(item_combat(injury_kind = INJURY_BURN))


// === merged from cyber_horror_fluff.dm during hard-fork de-suffix (verified no override-order change) ===
/mob/living/simple_mob/mechanical/cyber_horror/corgi
	projectiletype = /obj/item/projectile/energy/mob/drone
/* Combat refactor walkback
/mob/living/simple_mob/mechanical/cyber_horror
	endurance = 87

/mob/living/simple_mob/mechanical/cyber_horror/plasma_cyber_horror
	endurance = 37

/mob/living/simple_mob/mechanical/cyber_horror/ling_cyber_horror
	endurance = 125
	melee_damage_lower = 5
	melee_damage_upper = 10

/mob/living/simple_mob/mechanical/cyber_horror/grey
	endurance = 50

//Direct Ranged Mob
/mob/living/simple_mob/mechanical/cyber_horror/corgi
	endurance = 25

//Cats and mayhem
/mob/living/simple_mob/mechanical/cyber_horror/cat_cyber_horror
	endurance = 20
*/
