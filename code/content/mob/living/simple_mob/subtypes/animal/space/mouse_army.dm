/mob/living/simple_mob/animal/space/mouse_army
	name = "mouse"
	real_name = "mouse"
	desc = "It's a small militarized rodent."
	tt_desc = "E Mus musculus"
	icon = 'icons/mob/mouse_army.dmi'
	icon_state = "mouse_gray"
	item_state = "mouse_gray"
	icon_living = "mouse_gray"
	icon_dead = "mouse_gray_dead"
	icon_rest = "mouse_gray_sleep"

	endurance = 50

	taser_kill = 0

	mob_size = MOB_MINISCULE
	pass_flags = PASSTABLE
	layer = MOB_LAYER
	density = 0

	response_help  = "pets"
	response_disarm = "gently pushes aside"
	response_harm   = "stamps on"

	min_oxy = 0 //Require atleast 16kPA oxygen
	minbodytemp = 0		//Below -50 Degrees Celcius
	maxbodytemp = 5000	//Above 50 Degrees Celcius

	//Mob melee settings
	melee_damage_lower = 5
	melee_damage_upper = 15
	attacktext = list("attacked", "chomped", "gnawed on")
	friendly = list("baps", "nuzzles")
	attack_injury_kind = INJURY_CUT

	//Damage resistances
	shock_resist = 1

	has_langs = list("Mouse")

	holder_type = /obj/item/holder/mouse



	var/rank as text|null //pyro, operative, ammo, stealth. more to come. Do not leave blank.


CAPABILITIES(/mob/living/simple_mob/animal/space/mouse_army)
	configure(atom_rules(armor_spec = "melee=30;bullet=20;laser=20;energy=10;bomb=10"))
	configure(mob_rules(faction = FACTION_MOUSE_ARMY))
	configure(living_rules(species_sounds = "Mouse"))
	configure(living_rules(say_list_type = /datum/say_list/mouse))
	configure(butchery_rules(meat_type = /obj/item/reagent_containers/food/snacks/meat))
	configure(mob_rules(universal_understand = 1))
	configure(mob_nature(pain_1p = list("squeaks", "squiks")))
	profile(nameof(vore_prefs), /datum/record/vore_prefs, fields = list("can_be_drop_prey" = FALSE))
	verb_entry(/mob/living/proc/ventcrawl)
	verb_entry(/mob/living/proc/hide)
	rolls(nameof(name), PROC_REF(roll_numbered_name))
	rolls(nameof(real_name), PROC_REF(roll_real_name), from = list(nameof(name)))
	rolls(nameof(rank), pick_one(list("operative", "pyro", "ammo", "stealth")), when = not(nameof(rank)))
	look_from(nameof(rank), state = "mouse_*", item = "mouse_*", living = "mouse_*", dead = "mouse_*_dead", rest = "mouse_*_sleep")

/mob/living/simple_mob/animal/space/mouse_army/Crossed(AM as mob|obj)
	var/mob/SK = AM
	if(SK.is_incorporeal())
		return
	if( ishuman(AM) )
		if(!stat)
			var/mob/M = AM
			M.visible_message(span_blue("[icon2html(src,exterior_viewers(M))] Squeek!"))
			play_sfx(src, SFX_EFFECTS_MOUSE_SQUEAK)
	..()

/mob/living/simple_mob/animal/space/mouse_army/on_death(gibbed as num)
	set_layer(MOB_LAYER)
	play_sfx(src, SFX_EFFECTS_MOUSE_SQUEAK_LOUD)
	if(client)
		STAMP(client, time_died_as_mouse, CLOCK_WORLD)
	..()

/mob/living/simple_mob/animal/space/mouse_army/cannot_use_vents()
	return

/mob/living/simple_mob/animal/space/mouse_army/proc/splat() as null
	src.set_stat(DEAD)
	src.set_icon_dead("mouse_[rank]_splat")
	set_icon_state("mouse_[rank]_splat")
	set_layer(MOB_LAYER)
	if(client)
		STAMP(client, time_died_as_mouse, CLOCK_WORLD)

//Base ported from vgstation. Operative Mice.
//Icon artists: DeityLink and plosky1
/mob/living/simple_mob/animal/space/mouse_army/operative
	name = "operative mouse"
	desc = "Where did it get that? Oh no..."
	tt_desc = "E Mus sinister"
	rank = "operative"

	shock_resist = 1

//Pyro Mouse
/mob/living/simple_mob/animal/space/mouse_army/pyro
	name = "pyro mouse"
	desc = "What kind of madman would strap this to a mouse?"
	tt_desc = "E Mus phlogiston"
	rank = "pyro"

	endurance = 30

	//Mob melee settings
	melee_damage_lower = 5
	melee_damage_upper = 10
	attack_injury_kind = INJURY_BLUNT

	//Damage resistances
	shock_resist = 0.6

	projectiletype = /obj/item/projectile/bullet/incendiary/flamethrower

	var/ruptured = 0 as num

CAPABILITIES(/mob/living/simple_mob/animal/space/mouse_army/pyro)
	configure(atom_rules(armor_spec = "melee=20;bullet=20;laser=20;energy=20;bomb=90;bio=100;rad=100"))
	configure(mob_kind(attack_cooldown = 10))

/mob/living/simple_mob/animal/space/mouse_army/pyro/on_death(gibbed as num)
	act_message(src, null, null, MSG_OTHERS(span_critical("%U%'s tank groans!")))
	var/delay = rand(1, 3)
	color_sequence(mouse_warning_flash(delay))

	after(src, rand(0.1 SECONDS, 0.5 SECONDS), PROC_REF(rupture))
	return ..()

//Ammo Mouse
/mob/living/simple_mob/animal/space/mouse_army/ammo
	name = "ammo mouse"
	desc = "Aww! It's carrying a bunch of tiny bullets!"
	tt_desc = "E Mus tela"
	rank = "ammo"

	endurance = 30

	//Mob melee settings
	melee_damage_lower = 1
	melee_damage_upper = 5
	attack_injury_kind = INJURY_BLUNT

	//Damage resistances
	shock_resist = 0.6

	var/exploded = FALSE as num
	var/explosion_dev_range		= 0 as num
	var/explosion_heavy_range	= 0 as num
	var/explosion_light_range	= 2 as num
	var/explosion_flash_range	= 4 as num // This doesn't do anything iirc.

	var/explosion_delay_lower	= 1 SECOND as num	// Lower bound for explosion delay.
	var/explosion_delay_upper	= 3 SECONDS as num	// Upper bound.


/mob/living/simple_mob/animal/space/mouse_army/ammo/on_death(gibbed as num)
	act_message(src, null, null, MSG_OTHERS(span_critical("%U%'s body begins to rupture!")))
	var/delay = rand(explosion_delay_lower, explosion_delay_upper)
	color_sequence(mouse_warning_flash(delay))

	after(src, rand(0.1 SECONDS, 0.5 SECONDS), PROC_REF(detonate))
	return ..()

/mob/living/simple_mob/animal/space/mouse_army/stealth
	name = "stealth mouse"
	desc = "I bet you thought the normal ones were scary!"
	tt_desc = "E Mus insidiis"
	rank = "stealth"

	//Mob melee settings
	melee_damage_lower = 15
	melee_damage_upper = 20

	//Damage resistances
	shock_resist = 0.6

	player_msg = "You have an imperfect, but automatic stealth. If you attack something while 'hidden', then \
	you will do bonus damage, stun the target, and unstealth for a period of time.<br>\
	Getting attacked will also break your stealth."


	var/cloaked_alpha = 45 as num
	var/cloaked_bonus_damage = 20 as num
	var/cloaked_weaken_amount = 3 as num
	var/cloak_cooldown = 10 SECONDS as num
	COOLDOWN_DECLARE(uncloak_cooldown)


/mob/living/simple_mob/animal/space/mouse_army/stealth/proc/can_cloak() as num
	if(stat)
		return FALSE
	if(!COOLDOWN_FINISHED(src, uncloak_cooldown))
		return FALSE

	return TRUE

/mob/living/simple_mob/animal/space/mouse_army/stealth/uncloak()
	COOLDOWN_START(src, uncloak_cooldown, cloak_cooldown)
	if(!get_cloaked(src))
		return
	clear_alpha_source(SRC_ALPHA_CREATURE_CLOAK, animate_time = 1 SECOND)
	assign_cloaked(src, FALSE)

/mob/living/simple_mob/animal/space/mouse_army/stealth/break_cloak()
	uncloak()


/mob/living/simple_mob/animal/space/mouse_army/stealth/is_cloaked()
	return get_cloaked(src)

/mob/living/simple_mob/animal/space/mouse_army/stealth/life_special(datum/seq_frame/life/F)
	if(!get_cloaked(src) && src.can_cloak())
		src.start_cloaking()

/mob/living/simple_mob/animal/space/mouse_army/stealth/apply_bonus_melee_damage(atom/A, damage_amount as num)
	if(get_cloaked(src))
		return damage_amount + cloaked_bonus_damage
	return ..()

/mob/living/simple_mob/animal/space/mouse_army/stealth/apply_melee_effects(atom/A)
	if(get_cloaked(src))
		if(isliving(A))
			var/mob/living/L = A
			L.status_at_least(STAT_WEAKENED, cloaked_weaken_amount)
			to_chat(L, span_danger("\The [src] ambushes you!"))
			play_sfx(L, SFX_WEAPONS_SPIDERLUNGE)
	uncloak()
	..()

CAPABILITIES(/mob/living/simple_mob/animal/space/mouse_army/stealth)
	configure(atom_rules(armor_spec = "melee=50;bullet=10;laser=10;energy=10;bomb=10;bio=100;rad=100"))
	on_notice(/datum/notice/hit/projectile, then(PROC_REF(hit_breaks_cloak)))
	op("cloak", ai(), claims(NONE), wait(1 SECOND, keeps = TARGET_PRESENT | ALIVE), then(PROC_REF(cloak_done)), on_interrupt(PROC_REF(cloak_interrupted)))

/mob/living/simple_mob/animal/space/mouse_army/stealth/hit_with_weapon(obj/item/O, mob/living/user, effective_force as num, hit_zone as text)
	. = ..()
	break_cloak()


// Mouse noises
/datum/say_list/mouse
	speak = list("Squeek!","SQUEEK!","Squeek?")
	emote_hear = list("squeeks","squeaks","squiks")
	emote_see = list("runs in a circle", "shakes", "scritches at something")





////////////////////
//	Mouse Tanks
////////////////////

// Tiny mecha.
// Designed for ranged attacks.

/datum/category_item/catalogue/technology/mouse_tank
	name = "Whisker Tank"
	desc = "Unofficially dubbed the 'Whisker Tank', this micro mecha is not unfamiliar \
	in several neighboring sectors. Known for its speed and small size, theories \
	on the origin of these devices cover a wide array of probabilities. The general \
	consensus is that these tanks were designed as weapons of sabotage that never saw wide\
	deployment. Since that theoretical time, others may have discovered and modified this \
	technology for their own twisted ends."
	value = CATALOGUER_REWARD_EASY


/mob/living/simple_mob/mechanical/mecha/mouse_tank
	name = "\improper Whisker Tank"
	desc = "A shockingly functional, miniaturized tank. Its inventor is unknown, but widely reviled."
	icon = 'icons/mob/mouse_army.dmi'
	icon_state = "whisker"
	wreckage = /obj/structure/loot_pile/mecha/mouse_tank

	endurance = 150

	projectiletype = /obj/item/projectile/bullet/pistol/medium

	movement_cooldown = 2

CAPABILITIES(/mob/living/simple_mob/mechanical/mecha/mouse_tank)
	configure(atom_rules(armor_spec = "melee=25;bullet=20;laser=30;energy=15;bio=100;rad=100", catalogue_data = list(/datum/category_item/catalogue/technology/mouse_tank)))
	configure(mob_rules(faction = FACTION_MOUSE_ARMY))
	configure(mob_kind(attack_cooldown = 8))


/mob/living/simple_mob/mechanical/mecha/mouse_tank/manned
	pilot_type = /mob/living/simple_mob/animal/space/mouse_army/operative

// Immune to heat damage, resistant to lasers, and it spits fire.
/datum/category_item/catalogue/technology/mouse_tank/livewire
	name = "Livewire Assault Tank"
	desc = "Dubbed the 'Livewire Assault Tank', this pattern of the 'standard' Whisker \
	tank has been condemned by multiple governments and corporations due to the \
	infamous brutality of its armaments. The utilization of this kind of technology would \
	spark a major scandal if its origins could ever be proven."
	value = CATALOGUER_REWARD_EASY


/mob/living/simple_mob/mechanical/mecha/mouse_tank/livewire
	name = "\improper Livewire Assault Tank"
	desc = "A scorched, miniaturized light tank. It is mentioned only in hushed whispers."
	icon_state = "livewire"
	wreckage = /obj/structure/loot_pile/mecha/mouse_tank/livewire

	endurance = 200
	heat_resist = 1

	projectiletype = /obj/item/projectile/bullet/incendiary/dragonflame

	movement_cooldown = 3

CAPABILITIES(/mob/living/simple_mob/mechanical/mecha/mouse_tank/livewire)
	configure(atom_rules(armor_spec = "bullet=20;laser=50;bomb=50;bio=100;rad=100", catalogue_data = list(/datum/category_item/catalogue/technology/mouse_tank/livewire)))
	configure(mob_kind(attack_cooldown = 15))


/mob/living/simple_mob/mechanical/mecha/mouse_tank/livewire/manned
	pilot_type = /mob/living/simple_mob/animal/space/mouse_army/pyro

//Rockets? Rockets.
/datum/category_item/catalogue/technology/mouse_tank/eraticator
	name = "Eraticator Artillery Platform"
	desc = "Rare and fearsome weapons platforms, 'Eraticators', as they have come to be \
	known, are frighteningly powerful long ranged tanks built entirely around exotic \
	gyrojet technology. The raw cost and specialized nature of its design makes it a rare \
	but formidable foe. It is often accompanied by mechanized reinforcements."
	value = CATALOGUER_REWARD_EASY

/mob/living/simple_mob/mechanical/mecha/mouse_tank/eraticator
	name = "\improper Eraticator Artillery Platform"
	desc = "A heavy, miniaturized artillery platform. If you can hear it squeaking, you're too close."
	icon_state = "eraticator"
	wreckage = /obj/structure/loot_pile/mecha/mouse_tank/eraticator

	endurance = 300
	heat_resist = 1

	projectiletype = /obj/item/projectile/bullet/gyro

	movement_cooldown = 5

CAPABILITIES(/mob/living/simple_mob/mechanical/mecha/mouse_tank/eraticator)
	configure(atom_rules(armor_spec = "melee=20;bullet=50;laser=50;energy=20;bomb=80;bio=100;rad=100", catalogue_data = list(/datum/category_item/catalogue/technology/mouse_tank/eraticator)))
	configure(mob_kind(attack_cooldown = 15))


/mob/living/simple_mob/mechanical/mecha/mouse_tank/eraticator/manned
	pilot_type = /mob/living/simple_mob/animal/space/mouse_army/ammo


// === merged from mouse_army_ch.dm during hard-fork de-suffix (verified no override-order change) ===
/* Combat refactor changes commented out
/mob/living/simple_mob/animal/space/mouse_army
	endurance = 25
*/
//Honestly with pretty low damage I am not touching it.
/mob/living/simple_mob/animal/space/mouse_army/operative
	icon_state = "mouse_operative"
	item_state = "mouse_operative"
	icon_living = "mouse_operative"
	icon_dead = "mouse_operative_dead"
	icon_rest = "mouse_operative_sleep"

/mob/living/simple_mob/animal/space/mouse_army/pyro
	icon_state = "mouse_pyro"
	item_state = "mouse_pyro"
	icon_living = "mouse_pyro"
	icon_dead = "mouse_pyro_dead"
	icon_rest = "mouse_pyro_sleep"

/mob/living/simple_mob/animal/space/mouse_army/ammo
	icon_state = "mouse_ammo"
	item_state = "mouse_ammo"
	icon_living = "mouse_ammo"
	icon_dead = "mouse_ammo_dead"
	icon_rest = "mouse_ammo_sleep"
	endurance = 15

/mob/living/simple_mob/animal/space/mouse_army/stealth
	icon_state = "mouse_stealth"
	item_state = "mouse_stealth"
	icon_living = "mouse_stealth"
	icon_dead = "mouse_stealth_dead"
	icon_rest = "mouse_stealth_sleep"

/* Combat refactor changes commented out
/mob/living/simple_mob/mechanical/mecha/mouse_tank
	endurance = 75


/mob/living/simple_mob/mechanical/mecha/mouse_tank/livewire
	endurance = 100

/mob/living/simple_mob/mechanical/mecha/mouse_tank/eraticator
	endurance = 150
*/

/// Cloaks over one second: the fade runs as an op (cancelled if the mouse dies or is deleted),
/// so Life never waits for it.
/mob/living/simple_mob/animal/space/mouse_army/stealth/proc/start_cloaking() as null
	if(!cloak_begin())
		return
	animate(src, alpha = 0, time = 1 SECOND)
	var/datum/op_result/R = perform_op(src, src, "cloak", null, ORIGIN_AI, AUTH_AI)
	if(!R || R.outcome == ACT_REFUSED)
		cloak_finish()

/mob/living/simple_mob/animal/space/mouse_army/stealth/proc/cloak_done(datum/act/op/A) as null
	set_alpha(initial(alpha))
	cloak_finish()

/mob/living/simple_mob/animal/space/mouse_army/stealth/proc/cloak_interrupted(datum/act/op/A) as null
	set_alpha(initial(alpha))
	uncloak()

/mob/living/simple_mob/animal/space/mouse_army/pyro/proc/rupture() as null
	if(!ruptured)
		act_message(src, null, null, MSG_OTHERS(span_critical("%U%'s tank ruptures!")))
		ruptured = 1
		adjust_fire_stacks(2)
		ignite_mob()

/mob/living/simple_mob/animal/space/mouse_army/ammo/proc/detonate() as null
	if(src && !exploded)
		act_message(src, null, null, MSG_OTHERS(span_critical("%U%'s body detonates!")))
		exploded = 1
		explosion(src.loc, explosion_dev_range, explosion_heavy_range, explosion_light_range, explosion_flash_range)
		destroyed(src, null, "explosion")

/// Red and black, alternating, one colour per decisecond for `steps` deciseconds.
/proc/mouse_warning_flash(steps as num) as /list /*returns: list(text)*/
	. = list()
	for(var/i = 1 to steps)
		. += (i % 2 == 0) ? "#000000" : "#FF0000"

CAPABILITIES(/mob/living/simple_mob/animal/space/mouse_army/operative)
	configure(atom_rules(armor_spec = "melee=40;bullet=40;laser=30;energy=15;bomb=35;bio=100;rad=100"))

CAPABILITIES(/mob/living/simple_mob/animal/space/mouse_army/ammo)
	configure(atom_rules(armor_spec = "melee=40;bullet=30;laser=10;energy=10;bomb=15;bio=100;rad=100"))
