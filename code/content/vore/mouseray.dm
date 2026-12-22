/obj/item/gun/energy/mouseray
	name = "mouse ray"
	desc = "A mysterious looking ray gun..."
	icon = 'icons/obj/mouseray.dmi'
	icon_state = "mouseray"
	item_state = "mouseray"
	item_icons = list(slot_l_hand_str = 'icons/mob/items/lefthand_guns_vr.dmi', slot_r_hand_str = 'icons/mob/items/righthand_guns_vr.dmi')
	fire_sound = SFX_WEAPONS_WAVE
	charge_cost = 240
	projectile_type = /obj/item/projectile/beam/mouselaser
	battery_lock = 1
	/// The mob type this gun transforms its target into.
	var/tf_type = /mob/living/simple_mob/animal/passive/mouse //: path /mob/living|null
	var/cooldown = 0 as num											//automatically set when used
	var/cooldown_time = 15 SECONDS as num								//the amount of time between shots
	var/tf_admin_pref_override = FALSE as num							//Overrides pref checks
	var/tf_allow_select = FALSE as num									//Toggles if the gun is able to pick between things in the 'tf_possible_types' variable
	var/tf_possible_types = list( //: list(text=path /mob/living)
		"mouse" = /mob/living/simple_mob/animal/passive/mouse,
		"rat" = /mob/living/simple_mob/animal/passive/mouse/rat,
		"dust jumper" = /mob/living/simple_mob/vore/alienanimals/dustjumper
		)

CAPABILITIES(/obj/item/gun/energy/mouseray)
	configure(item_combat(force = 0))

/// A mouse ray harms no one: its holder may fire it at themselves in any stance.
/obj/item/gun/energy/mouseray/self_fire_safe()
	return TRUE

/// Old attack_self (the gun self-use chain: /obj/item/gun/proc/gun_self()): pick a type to turn things into.
/obj/item/gun/energy/mouseray/gun_operate(datum/act/op/A, callback as num)
	. = ..()
	if(. == OP_OK)
		return OP_OK
	if(tf_allow_select)
		pick_type(A.actor)

/obj/item/gun/energy/mouseray/proc/pick_type(mob/user) as null
	var/list/offered_types /*: list(text = path) */ = tf_possible_types
	open_request(src, /datum/prompt/choice/mouseray_type, PROC_REF(type_picked), answerer = user, title = name, choices = offered_types?.Copy())

/obj/item/gun/energy/mouseray/proc/type_picked(datum/act/request/context) as null
	if(!context.answer)
		return
	var/mob/user = context.request.answerer
	var/choice = context.answer.value
	if(choice)
		var/chosen_type = tf_possible_types[choice]
		if(!ispath(chosen_type, /mob/living))
			return
		tf_type = chosen_type
		to_chat(user, span_notice("You selected [choice]."))
	SStgui.update_uis(src)

/obj/item/gun/energy/mouseray/Fire(atom/target, mob/living/user, clickparams as text, pointblank as num, reflex as num)
	if(!COOLDOWN_FINISHED(src, cooldown))
		to_chat(user, span_warning("\The [src] isn't ready yet."))
		return
	. = ..()

/obj/item/gun/energy/mouseray/Fire_userless(atom/target)
	if(!COOLDOWN_FINISHED(src, cooldown))
		return
	. = ..()

/obj/item/gun/energy/mouseray/consume_next_projectile()
	. = ..()
	var/obj/item/projectile/beam/mouselaser/G = .
	COOLDOWN_START(src, cooldown, cooldown_time)
	if(tf_type)
		G.tf_type = tf_type
	if(tf_admin_pref_override)
		G.tf_admin_pref_override = tf_admin_pref_override

/obj/item/projectile/beam/mouselaser
	name = "metamorphosis beam"
	icon_state = "xray"
	nodamage = 1
	damage = 0
	range = 7
	var/tf_type = /mob/living/simple_mob/animal/passive/mouse //: path /mob/living|null
	var/tf_admin_pref_override = FALSE as num

	muzzle_type = /obj/effect/projectile/muzzle/laser_omni
	tracer_type = /obj/effect/projectile/tracer/laser_omni
	impact_type = /obj/effect/projectile/impact/laser_omni

/obj/item/projectile/beam/mouselaser/on_hit(atom/target)
	if(!istype(target, /mob/living))
		return
	var/mob/living/M = target
	if(istype(M,/mob/living/carbon) && !M.mind)
		return
	if(target != firer)	//If you shot yourself, you probably want to be TFed so don't bother with prefs.
		if(!pref_allowed(M, firer, PREF_TRANSFORM) && !tf_admin_pref_override)
			return
	M.drop_both_hands()
	if(M.tf_mob_holder && M.tf_mob_holder.loc == M)
		M.revert_mob_tf()
		return
	else
		if(M.stat == DEAD)	//We can let it undo the TF, because the person will be dead, but otherwise things get weird.
			return
		var/mob/living/new_mob = spawn_mob(M)

		M.tf_into(new_mob)

/obj/item/projectile/beam/mouselaser/proc/spawn_mob(mob/living/target) as /mob/living
	if(!ispath(tf_type))
		return
	var/new_mob = new tf_type(get_turf(target))
	return new_mob



/////SUBTYPES/////

/obj/item/gun/energy/mouseray/medical		//This just changes people back, it can't TF people into anything without shenanigans
	name = "recombobulation ray"
	desc = "The Type Gamma Medical Recombobulation ray! A mysterious looking ray gun! It works to change people who have had their form significantly altered back into their original forms!"

	icon_state = "medray"
	item_state = "mouseray"
	charge_meter = FALSE
	charge_cost = 0
	tf_type = null
	projectile_type = /obj/item/projectile/beam/mouselaser/reversion

/obj/item/gun/energy/mouseray/medical/consume_next_projectile()
	. = ..()
	var/obj/item/projectile/beam/mouselaser/reversion/G = .
	COOLDOWN_START(src, cooldown, cooldown_time)
	if(tf_admin_pref_override)
		G.tf_admin_pref_override = tf_admin_pref_override


/obj/item/projectile/beam/mouselaser/reversion
	name = "recombobulation beam"
	tf_admin_pref_override = FALSE

/obj/item/projectile/beam/mouselaser/reversion/on_hit(atom/target)
	if(istype(target,/obj/item)) //Are we shooting an item?
		var/obj/item/O = target
		if(O.possessed_voice.len) //Does the object have a voice? AKA, if someone inhabiting it?
			for(var/mob/living/M in O.possessed_voice)
				if(M.tf_mob_holder) //Is this item possessed by IC methods?
					if(istype(M.loc, /obj/item/clothing)) //Are they in clothes? Delete the item then revert them.
						replaced_by(O)
						M.revert_mob_tf() //Voices can't eat, so this is the least intensive way to revert them.
					else
						M.forceMove(get_turf(O)) //Non-clothing items require a bit extra work since they don't drop contents when qdeleted.
						replaced_by(O)
						M.revert_mob_tf()
				else
					continue //In case they have multiple voices through adminbus.
		else
			return
	if(!istype(target, /mob/living))
		return
	var/mob/living/M = target
	if(target != firer)	//If you shot yourself, you probably want to be TFed so don't bother with prefs.
		if(!pref_allowed(M, firer, PREF_TRANSFORM) && !tf_admin_pref_override)
			firer.visible_message(span_warning("\The [src] buzzes impolitely."))
			return
	if(M.tf_mob_holder)
		M.revert_mob_tf()
		firer.visible_message(span_notice("\The [shot_from] boops pleasantly."))
		return
	else
		firer.visible_message(span_warning("\The [shot_from] buzzes impolitely."))

/obj/item/gun/energy/mouseray/admin		//NEVER GIVE THIS TO ANYONE
	name = "experimental metamorphosis ray"
	cooldown_time = 5 SECONDS
	tf_allow_select = TRUE
	charge_meter = FALSE
	charge_cost = 0
	icon_state = "adminray"

/obj/item/gun/energy/mouseray/metamorphosis
	name = "metamorphosis ray"
	tf_allow_select = TRUE
	tf_possible_types = list(
		"mouse" = /mob/living/simple_mob/animal/passive/mouse,
		"rat" = /mob/living/simple_mob/animal/passive/mouse/rat,
		"dust jumper" = /mob/living/simple_mob/vore/alienanimals/dustjumper,
		"woof" = /mob/living/simple_mob/vore/woof,
		"corgi" = /mob/living/simple_mob/animal/passive/dog/corgi,
		"cat" = /mob/living/simple_mob/animal/passive/cat,
		"chicken" = /mob/living/simple_mob/animal/passive/chicken,
		"cow" = /mob/living/simple_mob/animal/passive/cow,
		"lizard" = /mob/living/simple_mob/animal/passive/lizard,
		"rabbit" = /mob/living/simple_mob/vore/rabbit,
		"fox" = /mob/living/simple_mob/animal/passive/fox,
		"fennec" = /mob/living/simple_mob/vore/fennec,
		"cute fennec" = /mob/living/simple_mob/animal/passive/fennec,
		"fennix" = /mob/living/simple_mob/vore/fennix,
		"red panda" = /mob/living/simple_mob/vore/redpanda,
		"opossum" = /mob/living/simple_mob/animal/passive/opossum,
		"horse" = /mob/living/simple_mob/vore/horse,
		"goose" = /mob/living/simple_mob/animal/space/goose,
		"sheep" = /mob/living/simple_mob/vore/sheep,
		"catslug" = /mob/living/simple_mob/vore/alienanimals/catslug
		)

/obj/item/gun/energy/mouseray/metamorphosis/advanced
	name = "advanced metamorphosis ray"
	tf_possible_types = list(
		"mouse" = /mob/living/simple_mob/animal/passive/mouse,
		"rat" = /mob/living/simple_mob/animal/passive/mouse/rat,
		"giant rat" = /mob/living/simple_mob/vore/aggressive/rat,
		"dust jumper" = /mob/living/simple_mob/vore/alienanimals/dustjumper,
		"woof" = /mob/living/simple_mob/vore/woof,
		"corgi" = /mob/living/simple_mob/animal/passive/dog/corgi,
		"cat" = /mob/living/simple_mob/animal/passive/cat,
		"chicken" = /mob/living/simple_mob/animal/passive/chicken,
		"cow" = /mob/living/simple_mob/animal/passive/cow,
		"lizard" = /mob/living/simple_mob/animal/passive/lizard,
		"rabbit" = /mob/living/simple_mob/vore/rabbit,
		"fox" = /mob/living/simple_mob/animal/passive/fox,
		"fennec" = /mob/living/simple_mob/vore/fennec,
		"cute fennec" = /mob/living/simple_mob/animal/passive/fennec,
		"fennix" = /mob/living/simple_mob/vore/fennix,
		"red panda" = /mob/living/simple_mob/vore/redpanda,
		"opossum" = /mob/living/simple_mob/animal/passive/opossum,
		"horse" = /mob/living/simple_mob/vore/horse,
		"goose" = /mob/living/simple_mob/animal/space/goose,
		"sheep" = /mob/living/simple_mob/vore/sheep,
		"space bumblebee" = /mob/living/simple_mob/vore/bee,
		"space bear" = /mob/living/simple_mob/animal/space/bear,
		"voracious lizard" = /mob/living/simple_mob/vore/aggressive/dino,
		"giant frog" = /mob/living/simple_mob/vore/aggressive/frog,
		"jelly blob" = /mob/living/simple_mob/vore/jelly,
		"wolf" = /mob/living/simple_mob/vore/wolf,
		"direwolf" = /mob/living/simple_mob/vore/wolf/direwolf,
		"great wolf" = /mob/living/simple_mob/vore/greatwolf,
		"sect queen" = /mob/living/simple_mob/vore/sect_queen,
		"sect drone" = /mob/living/simple_mob/vore/sect_drone,
		"panther" = /mob/living/simple_mob/vore/aggressive/panther,
		"giant snake" = /mob/living/simple_mob/vore/aggressive/giant_snake,
		"deathclaw" = /mob/living/simple_mob/vore/aggressive/deathclaw,
		"otie" = /mob/living/simple_mob/vore/otie,
		"mutated otie" =/mob/living/simple_mob/vore/otie/feral,
		"red otie" = /mob/living/simple_mob/vore/otie/red,
		"defanged xenomorph" = /mob/living/simple_mob/vore/xeno_defanged,
		"catslug" = /mob/living/simple_mob/vore/alienanimals/catslug,
		"teppi" = /mob/living/simple_mob/vore/alienanimals/teppi,
		"monkey" = /mob/living/carbon/human/monkey,
		"wolpin" = /mob/living/carbon/human/wolpin,
		"sparra" = /mob/living/carbon/human/sparram,
		"saru" = /mob/living/carbon/human/sergallingm,
		"sobaka" = /mob/living/carbon/human/sharkm,
		"farwa" = /mob/living/carbon/human/farwa,
		"neaera" = /mob/living/carbon/human/neaera,
		"stok" = /mob/living/carbon/human/stok,
		"weretiger" = /mob/living/simple_mob/vore/weretiger,
		"dragon" = /mob/living/simple_mob/vore/bigdragon/friendly,
		"leopardmander" = /mob/living/simple_mob/vore/leopardmander
		)


/obj/item/gun/energy/mouseray/metamorphosis/advanced/random
	name = "unstable metamorphosis ray"
	tf_allow_select = FALSE

CAPABILITIES(/obj/item/gun/energy/mouseray/metamorphosis/advanced/random)
	op("use_multitool", tool(TOOL_MULTITOOL), wait(0), then(PROC_REF(multitool_used)))

/obj/item/gun/energy/mouseray/metamorphosis/advanced/random/proc/multitool_used(datum/act/op/A) as num
	var/mob/user = A.actor
	if(tf_allow_select)
		to_chat(user, span_warning("You scramble the stored data on \the [src], making it less reliable."))
		tf_allow_select = FALSE
		name = "unstable metamorphosis ray"
	else
		to_chat(user, span_warning("You repair the damage to \the [src]."))
		tf_allow_select = TRUE
		name = "stable metamorphosis ray"
	return OP_OK

/obj/item/gun/energy/mouseray/metamorphosis/advanced/random/Fire(atom/target, mob/living/user, clickparams, pointblank, reflex)
	if(!COOLDOWN_FINISHED(src, cooldown))
		to_chat(user, span_warning("\The [src] isn't ready yet."))
		return
	if(!tf_allow_select) //Keep a repaired gun from re-randomizing
		var/choice = pick(tf_possible_types)
		tf_type = tf_possible_types[choice]
	. = ..()

/obj/item/gun/energy/mouseray/woof
	name = "woof ray"
	tf_type = /mob/living/simple_mob/vore/woof

/obj/item/gun/energy/mouseray/corgi
	name = "corgi ray"
	tf_type = /mob/living/simple_mob/animal/passive/dog/corgi

/obj/item/gun/energy/mouseray/cat
	name = "cat ray"
	tf_type = /mob/living/simple_mob/animal/passive/cat

/obj/item/gun/energy/mouseray/chicken
	name = "chicken ray"
	tf_type = /mob/living/simple_mob/animal/passive/chicken

/obj/item/gun/energy/mouseray/lizard
	name = "lizard ray"
	tf_type = /mob/living/simple_mob/animal/passive/lizard

/obj/item/gun/energy/mouseray/rabbit
	name = "rabbit ray"
	tf_type = /mob/living/simple_mob/vore/rabbit

/obj/item/gun/energy/mouseray/fennec
	name = "fennec ray"
	tf_type = /mob/living/simple_mob/animal/passive/fennec

/obj/item/gun/energy/mouseray/monkey
	name = "monkey ray"
	tf_type = /mob/living/carbon/human/monkey

/obj/item/gun/energy/mouseray/wolpin
	name = "wolpin ray"
	tf_type = /mob/living/carbon/human/wolpin

/obj/item/gun/energy/mouseray/otie
	name = "otie ray"
	tf_type = /mob/living/simple_mob/vore/otie

/obj/item/gun/energy/mouseray/direwolf
	name = "dire wolf ray"
	tf_type = /mob/living/simple_mob/vore/wolf/direwolf

/obj/item/gun/energy/mouseray/giantrat
	name = "giant rat ray"
	tf_type = /mob/living/simple_mob/vore/aggressive/rat

/obj/item/gun/energy/mouseray/redpanda
	name = "red panda ray"
	tf_type = /mob/living/simple_mob/vore/redpanda

/obj/item/gun/energy/mouseray/catslug
	name = "catslug ray"
	tf_type = /mob/living/simple_mob/vore/alienanimals/catslug

/obj/item/gun/energy/mouseray/teppi
	name = "teppi ray"
	tf_type = /mob/living/simple_mob/vore/alienanimals/teppi


/////RANDOM SPAWNER/////

/obj/random/mouseray
	name = "random ray"
	icon = 'icons/mob/randomlandmarks.dmi'
	icon_state = "fanc_trejur"

CAPABILITIES(/obj/random/mouseray)
	loot(
		table = list(
			/obj/item/gun/energy/mouseray = 300,
			/obj/item/gun/energy/mouseray/corgi = 50,
			/obj/item/gun/energy/mouseray/woof = 50,
			/obj/item/gun/energy/mouseray/cat = 50,
			/obj/item/gun/energy/mouseray/chicken = 50,
			/obj/item/gun/energy/mouseray/lizard = 50,
			/obj/item/gun/energy/mouseray/rabbit = 50,
			/obj/item/gun/energy/mouseray/fennec = 50,
			/obj/item/gun/energy/mouseray/monkey = 5,
			/obj/item/gun/energy/mouseray/wolpin = 5,
			/obj/item/gun/energy/mouseray/otie = 5,
			/obj/item/gun/energy/mouseray/direwolf = 5,
			/obj/item/gun/energy/mouseray/giantrat = 5,
			/obj/item/gun/energy/mouseray/redpanda = 50,
			/obj/item/gun/energy/mouseray/catslug = 5,
			/obj/item/gun/energy/mouseray/teppi = 5,
			/obj/item/gun/energy/mouseray/metamorphosis = 1,
			/obj/item/gun/energy/mouseray/metamorphosis/advanced/random = 1),
		chance = 100)

/datum/prompt/choice/mouseray_type
	question = "Select a type to turn things into."
	timeout = 0
	recheck_on_open = TRUE

/datum/prompt/choice/mouseray_type/recheck_extra()
	var/mob/user = answerer
	return !istype(user) || QDELETED(user) ? "gone" : null
