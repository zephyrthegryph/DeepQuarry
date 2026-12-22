#define SECBOT_WAIT_TIME	3		//Around number*2 real seconds to surrender.
#define SECBOT_THREAT_ARREST 4		//threat level at which we decide to arrest someone
#define SECBOT_THREAT_ATTACK 8		//threat level at which was assume immediate danger and attack right away

/mob/living/bot/secbot
	name = "Securitron"
	desc = "A little security robot.  He looks less than thrilled."
	icon_state = "secbot0"
	endurance = 100
	req_one_access = list(ACCESS_SECURITY, ACCESS_FORENSICS_LOCKERS)
	botcard_access = list(ACCESS_SECURITY, ACCESS_SEC_DOORS, ACCESS_FORENSICS_LOCKERS, ACCESS_MAINT_TUNNELS)
	patrol_speed = 2
	target_speed = 3
	max_frustration = 7

	density = TRUE

	var/default_icon_state = "secbot" as text
	var/idcheck = FALSE as num // If true, arrests for having weapons without authorization.
	var/check_records = FALSE as num // If true, arrests people without a record.
	var/check_arrest = TRUE as num // If true, arrests people who are set to arrest.
	var/arrest_type = FALSE as num // If true, doesn't handcuff. You monster.
	var/declare_arrests = FALSE as num // If true, announces arrests over sechuds.
	var/threat = 0 as num // How much of a threat something is. Set upon acquiring a target.
	var/attacked = FALSE as num // If true, gives the bot enough threat assessment to attack immediately.
	var/retaliates = TRUE as num //If this type of secbot should retaliate at all - so that slime securitrons don't go ballistic the second they get glomped.

	var/is_ranged = FALSE as num
	var/awaiting_surrender = 0 as num
	var/can_next_insult = 0 as num			// Uses world.time
	var/stun_strength = 60 as num			// For humans.
	var/xeno_harm_strength = 15 as num 	// How hard to hit simple_mobs.
	var/baton_glow = "#FF6A00" as text

	var/used_weapon	= /obj/item/melee/baton /* Weapon used by the bot */ //: path|null

	var/static/threat_found_sounds = SFX_VOICE_BCRIMINAL_MIX as text
	var/preparing_arrest_sounds = SFX_VOICE_BGOD_MIX as text|null // an SFX mix key (a string); subtypes may point it at another mix
	var/static/fighting_sounds = SFX_VOICE_BIAMTHELAW_MIX as text
// They don't like being pulled. This is going to fuck with slimesky, but meh. //Screw you. Just screw you and your 'meh'
/mob/living/bot/secbot/life_type_post_due()
	return TRUE

/mob/living/bot/secbot/life_type_post(datum/seq_frame/life/F)
	..()
	var/atom/movable/puller = src?.pulled_by_mob()
	if(src.stat != DEAD && src.on && puller)
		if(isliving(puller))
			var/mob/living/L = puller
			var/pull_allowed = FALSE
			for(var/A in src.req_one_access)
				if(A in L.GetAccess())
					pull_allowed = TRUE
			if(!pull_allowed)
				after(src, 0, TYPE_PROC_REF(/mob, UnarmedAttack), with = list(L))
				after(src, 0, TYPE_PROC_REF(/mob/living, say), with = list("Do not interfere with active law enforcement routines!"))
				GLOB.global_announcer.autosay("[src] was interfered with in <b>[get_area(src)]</b>, activating defense routines.", "[src]", "Security")
/mob/living/bot/secbot/beepsky
	name = "Officer Beepsky"
	desc = "It's Officer Beep O'sky! Powered by a potato and a shot of whiskey."
	will_patrol = TRUE
	endurance = 130

/mob/living/bot/secbot/slime
	name = "Slime Securitron"
	desc = "A little security robot, with a slime baton subsituted for the regular one."
	default_icon_state = "slimesecbot"
	stun_strength = 10 // Slimebatons aren't meant for humans.
	retaliates = FALSE // No, you're not allowed to beat the slimes to death just because they scratched you.

	xeno_harm_strength = 9 // Weaker than regular slimesky but they can stun.
	baton_glow = "#33CCFF"
	req_one_access = list(ACCESS_RESEARCH, ACCESS_ROBOTICS)
	botcard_access = list(ACCESS_RESEARCH, ACCESS_ROBOTICS, ACCESS_XENOBIOLOGY, ACCESS_XENOARCH, ACCESS_TOX, ACCESS_TOX_STORAGE, ACCESS_MAINT_TUNNELS)
	used_weapon = /obj/item/melee/baton/slime
	var/xeno_stun_strength = 5 as num // How hard to slimebatoned()'d naughty slimes. 5 works out to 2 discipline and 5 weaken.

/mob/living/bot/secbot/slime/slimesky
	name = "Doctor Slimesky"
	desc = "An old friend of Officer Beep O'sky.  He prescribes beatings to rowdy slimes so that real doctors don't need to treat the xenobiologists."
	endurance = 130

/// The sprite follows the switch and the work; a switched-on bot glows with its baton.
/mob/living/bot/secbot/draw(datum/look/look)
	..()
	if(on && bot_busy())
		look.state("[default_icon_state]-c")
	else
		look.state("[default_icon_state][on]")
	if(on)
		look.glow(2, 1, baton_glow)

CAPABILITIES(/mob/living/bot/secbot)
	on_notice(/datum/notice/living_injured, then(PROC_REF(on_injured)))
	interface("Secbot")
	ui_shape(on = bool(), open = bool(), locked = bool(), idcheck = nullable(bool()), check_records = nullable(bool()), check_arrest = nullable(bool()), arrest_type = nullable(bool()), declare_arrests = nullable(bool()), bot_patrolling = nullable(bool()), patrol = nullable(bool()))
	op("power", ui_act("power"), then(PROC_REF(ui_act_power)))
	op("idcheck", ui_act("idcheck"), when(any_of(req_on_authority(AUTH_REMOTE_ACCESS), req_is(nameof(locked), FALSE))), then(PROC_REF(ui_act_idcheck)))
	op("ignorerec", ui_act("ignorerec"), when(any_of(req_on_authority(AUTH_REMOTE_ACCESS), req_is(nameof(locked), FALSE))), then(PROC_REF(ui_act_ignorerec)))
	op("ignorearr", ui_act("ignorearr"), when(any_of(req_on_authority(AUTH_REMOTE_ACCESS), req_is(nameof(locked), FALSE))), then(PROC_REF(ui_act_ignorearr)))
	op("switchmode", ui_act("switchmode"), when(any_of(req_on_authority(AUTH_REMOTE_ACCESS), req_is(nameof(locked), FALSE))), then(PROC_REF(ui_act_switchmode)))
	op("patrol", ui_act("patrol"), when(any_of(req_on_authority(AUTH_REMOTE_ACCESS), req_is(nameof(locked), FALSE))), then(PROC_REF(ui_act_patrol)))
	op("declarearrests", ui_act("declarearrests"), when(any_of(req_on_authority(AUTH_REMOTE_ACCESS), req_is(nameof(locked), FALSE))), then(PROC_REF(ui_act_declarearrests)))

/// The window's data: the bot's state, and the settings for whoever may see them (a silicon, or anyone while the panel is unlocked).
/mob/living/bot/secbot/ui_data(datum/act/eval/A)
	var/list/data /*: list(text = null|num) */ = list()
	data["on"] = on
	data["open"] = open
	data["locked"] = locked

	data["idcheck"] = null
	data["check_records"] = null
	data["check_arrest"] = null
	data["arrest_type"] = null
	data["declare_arrests"] = null
	data["bot_patrolling"] = null
	data["patrol"] = null

	if(settings_unlocked(A))
		data["idcheck"] = idcheck
		data["check_records"] = check_records
		data["check_arrest"] = check_arrest
		data["arrest_type"] = arrest_type
		data["declare_arrests"] = declare_arrests
		data["bot_patrolling"] = using_map.bot_patrolling
		data["patrol"] = will_patrol

	return data

/mob/living/bot/secbot/proc/ui_act_power(datum/act/op/A) as num
	if(!access_scanner.allowed(A.actor))
		return FALSE
	if(on)
		turn_off()
	else
		turn_on()
	. = TRUE

/mob/living/bot/secbot/proc/ui_act_idcheck(datum/act/op/A) as num
	set_idcheck(!idcheck)
	. = TRUE

/mob/living/bot/secbot/proc/ui_act_ignorerec(datum/act/op/A) as num
	set_check_records(!check_records)
	. = TRUE

/mob/living/bot/secbot/proc/ui_act_ignorearr(datum/act/op/A) as num
	set_check_arrest(!check_arrest)
	. = TRUE

/mob/living/bot/secbot/proc/ui_act_switchmode(datum/act/op/A) as num
	set_arrest_type(!arrest_type)
	. = TRUE

/mob/living/bot/secbot/proc/ui_act_patrol(datum/act/op/A) as num
	set_will_patrol(!will_patrol)
	. = TRUE

/mob/living/bot/secbot/proc/ui_act_declarearrests(datum/act/op/A) as num
	set_declare_arrests(!declare_arrests)
	. = TRUE

/mob/living/bot/secbot/on_emag(remaining_charges as num, mob/user, obj/item/emag_source)
	. = ..()
	if(!emagged)
		if(user)
			to_chat(user, span_notice("\The [src] buzzes and beeps."))
		emagged = TRUE
		patrol_speed = 3
		target_speed = 4
		return TRUE
	else
		to_chat(user, span_notice("\The [src] is already corrupt."))

/// Anything that actually hurt us is an attack: find who did it and retaliate.
/mob/living/bot/secbot/proc/on_injured(datum/notice/living_injured/A) as null
	SHOULD_NOT_SLEEP(TRUE)
	var/datum/notice/living_injured/event = A
	var/amount = event.applied
	var/atom/injury_source = event.source_
	if(amount <= 0 || !injury_source)
		return
	var/mob/attacker
	if(istype(injury_source, /obj/item/projectile))
		var/obj/item/projectile/P = injury_source
		var/atom/movable/shooter = P.firer
		if(ismob(shooter))
			attacker = shooter
		//if we already have a target just ignore to avoid lots of checking
		if(target || !attacker || !(attacker in exterior_seen(world.view, src)))
			return
	else if(ismob(injury_source))
		attacker = injury_source
	else if(ismob(injury_source.loc))
		attacker = injury_source.loc // a held weapon
	if(!attacker || attacker == src || on != TRUE)
		return
	after(src, 0, PROC_REF(react_to_attack), with = list(attacker))

/mob/living/bot/secbot/smashed_by(datum/act/hit/generic/A)
	var/mob/attacker = A.attacker
	if(attacker)
		after(src, 0, PROC_REF(react_to_attack), with = list(attacker))
	return ..()

/mob/living/bot/secbot/proc/react_to_attack(mob/attacker) as null
	if(!on || !retaliates)		// We don't want it to react if it's off or doesn't care
		return

	if(!target)
		playsound(src, threat_found_sounds, 50)
		GLOB.global_announcer.autosay("[src] was attacked by a hostile <b>[target_name(attacker)]</b> in <b>[get_area(src)]</b>.", "[src]", "Security")
	rel_set(src, nameof(target), attacker)
	attacked = TRUE

// Say "freeze!" and demand surrender
/mob/living/bot/secbot/proc/demand_surrender(mob/target, threat as num) as null
	var/suspect_name = target_name(target)
	if(declare_arrests)
		GLOB.global_announcer.autosay("[src] is [arrest_type ? "detaining" : "arresting"] a level [threat] suspect <b>[suspect_name]</b> in <b>[get_area(src)]</b>.", "[src]", "Security")
	say("Down on the floor, [suspect_name]! You have [SECBOT_WAIT_TIME*2] seconds to comply.")
	if(preparing_arrest_sounds)
		playsound(src, preparing_arrest_sounds, 50)
	// Register to be told when the target moves
	add_recursive_move(target)
	global.observe(target, /datum/notice/movable_attempted_move, src, then(PROC_REF(target_moved)))

// Callback invoked if the registered target moves
/mob/living/bot/secbot/proc/target_moved(datum/act/notice/A) as null
	SHOULD_NOT_SLEEP(TRUE)
	var/atom/movable/moving_instance = A.target
	if(get_dist(get_turf(src), get_turf(target)) >= 1)
		awaiting_surrender = INFINITY	// Done waiting!
		unobserve(moving_instance, /datum/notice/movable_attempted_move, src)

/mob/living/bot/secbot/resetTarget()
	..()
	if(target)
		unobserve(target, /datum/notice/movable_attempted_move, src)
	awaiting_surrender = 0
	attacked = FALSE
	walk_to(src, 0)

/mob/living/bot/secbot/startPatrol()
	if(!locked) // Stop running away when we set you up
		return
	..()

/mob/living/bot/secbot/confirmTarget(atom/A)
	if(!..())
		return FALSE
	check_threat(A)
	if(threat >= SECBOT_THREAT_ARREST)
		return TRUE

/mob/living/bot/secbot/lookForTargets()
	for(var/mob/living/M in exterior_seen(src))
		if(M.stat == DEAD)
			continue
		if(confirmTarget(M))
			rel_set(src, nameof(target), M)
			awaiting_surrender = 0
			say("Level [threat] infraction alert!")
			automatic_custom_emote(VISIBLE_MESSAGE, "points at [M.name]!")
			playsound(src, threat_found_sounds, 50)
			return

/mob/living/bot/secbot/handleAdjacentTarget()
	var/mob/living/carbon/human/H = target
	check_threat(target)
	if(awaiting_surrender < SECBOT_WAIT_TIME && istype(H) && !H.lying && threat < SECBOT_THREAT_ATTACK)
		if(awaiting_surrender == 0) // On first tick of awaiting...
			demand_surrender(target, threat)
		++awaiting_surrender
	else
		if(declare_arrests)
			var/action = arrest_type ? "detaining" : "arresting"
			if(!ishuman(target))
				action = "fighting"
			GLOB.global_announcer.autosay("[src] is [action] a level [threat] [action != "fighting" ? "suspect" : "threat"] <b>[target_name(target)]</b> in <b>[get_area(src)]</b>.", "[src]", "Security")
		UnarmedAttack(target)

/mob/living/bot/secbot/handlePanic()	// Speed modification based on alert level.
	. = 0
	switch(get_security_level())
		if("green")
			. = 0

		if("yellow")
			. = 0

		if("violet")
			. = 0

		if("orange")
			. = 0

		if("blue")
			. = 1

		if("red")
			. = 2

		if("delta")
			. = 2

	return .

// So Beepsky talks while beating up simple mobs.
/mob/living/bot/secbot/proc/insult(mob/living/L) as null
	if(!COOLDOWN_FINISHED(src, can_next_insult))
		return
	if(threat >= 10)
		play_sfx(src, SFX_VOICE_BINSULT, 0.75)
		COOLDOWN_START(src, can_next_insult, 20 SECONDS)
	else
		playsound(src, fighting_sounds, 75)
		COOLDOWN_START(src, can_next_insult, 5 SECONDS)


/mob/living/bot/secbot/UnarmedAttack(mob/M, proximity /*: num */)
	if(!..())
		return

	if(!istype(M))
		return

	if(ishuman(M))
		var/mob/living/carbon/human/H = M
		var/cuff = TRUE

		if(!H.lying || H.get_equipped_item(SLOT_ID_HANDCUFFED) || arrest_type)
			cuff = FALSE
		if(!cuff)
			H.stun_effect_act(0, stun_strength, null, electric = TRUE)
			play_sfx(src, SFX_WEAPONS_EGLOVES)
			do_attack_animation(H)
			bot_hold(2)
			act_message(H, src, others = span_warning("%U% was prodded by %T% with a stun baton!"))
			insult(H)
		else
			play_sfx(src, SFX_WEAPONS_HANDCUFFS, extrarange = -2)
			act_message(src, H, others = span_warning("%U% is trying to put handcuffs on %T%!"))
			bot_work(6 SECONDS, H, PROC_REF(handcuffed))
	else if(isliving(M))
		var/mob/living/L = M
		L.injure(INJURY_BLUNT, xeno_harm_strength, null, src)
		do_attack_animation(M)
		play_sfx(src, SFX_SWING_HIT, 2)
		bot_hold(2)
		act_message(M, src, others = span_warning("%U% was beaten by %T% with a stun baton!"))
		insult(L)

/mob/living/bot/secbot/proc/handcuffed(datum/act/op/A) as null
	var/mob/living/carbon/human/H = A.target
	if(!H.get_equipped_item(SLOT_ID_HANDCUFFED))
		if(istype(H.get_equipped_item(SLOT_ID_BACK), /obj/item/rig) && istype(H.get_equipped_item(SLOT_ID_GLOVES),/obj/item/clothing/gloves/gauntlets/rig))
			H.equip_to_slot_or_del(new /obj/item/handcuffs/cable(H), SLOT_ID_HANDCUFFED) // Better to be cable cuffed than stun-locked
		else
			H.equip_to_slot_or_del(new /obj/item/handcuffs(H), SLOT_ID_HANDCUFFED)

/mob/living/bot/secbot/slime/UnarmedAttack(mob/living/L, proximity /*: num */)
	..()

	if(istype(L, /mob/living/simple_mob/slime/xenobio))
		var/mob/living/simple_mob/slime/xenobio/S = L
		S.slimebatoned(src, xeno_stun_strength)

/mob/living/bot/secbot/explode()
	act_message(src, null, others = span_warning("%U% blows apart!"))
	var/turf/Tsec = get_turf(src)

	var/obj/item/secbot_assembly/Sa = new /obj/item/secbot_assembly(Tsec)
	graph_place(Sa, STAGE_SECBOT_HOLED)
	Sa.set_created_name(name)
	new /obj/item/assembly/prox_sensor(Tsec)
	new used_weapon(Tsec)
	if(prob(50))
		new /obj/item/robot_parts/l_arm(Tsec)

	fx_sparks(src, 3)

	new /obj/effect/decal/cleanable/blood/oil(Tsec)
	return ..()

/mob/living/bot/secbot/proc/target_name(mob/living/T) as text
	if(ishuman(T))
		var/mob/living/carbon/human/H = T
		return H.get_id_name("unidentified person")
	return "unidentified lifeform"

/mob/living/bot/secbot/proc/check_threat(mob/living/M) as null
	if(!M || !istype(M) || M.stat == DEAD || src == M)
		threat = 0

	else if(emagged && !M.incapacitated()) //check incapacitated so emagged secbots don't keep attacking the same target forever
		threat = 10

	else
		threat = M.assess_perp(access_scanner, 0, idcheck, check_records, check_arrest) // Set base threat level
		if(attacked)
			threat += SECBOT_THREAT_ATTACK // Increase enough so we can attack immediately in return

//Secbot Construction

CAPABILITIES(/obj/item/clothing/head/helmet)
	configure(atom_rules(armor_spec = "melee=40;bullet=30;laser=30;energy=10;bomb=10"))
	configure(item_worn(hides = HIDEEARS|BLOCKHEADHAIR))
	configure(item_protection(min_cold = HELMET_MIN_COLD_PROTECTION_TEMPERATURE, max_heat = HELMET_MAX_HEAT_PROTECTION_TEMPERATURE, siemens = 0.7))
	configure(item_sounds(drop = SFX_ITEMS_DROP_HELM, pickup = SFX_ITEMS_PICKUP_HELM))
	op("helmet_secbot_signaler", item(/obj/item/assembly/signaler), label("Add signaler"), then(PROC_REF(helmet_secbot_signaler)))

/// Old attackby: a secured signaler turns a plain helmet into a secbot assembly.
/obj/item/clothing/head/helmet/proc/helmet_secbot_signaler(datum/act/op/A) as num
	var/mob/user = A.actor
	var/obj/item/assembly/signaler/S = A.held
	if(type != /obj/item/clothing/head/helmet) //Eh, but we don't want people making secbots out of space helmets.
		return OP_DECLINE

	if(!S.secured)
		return OP_PASS
	consume(S, user)
	var/obj/item/secbot_assembly/assembly = new /obj/item/secbot_assembly
	user.put_in_hands(assembly)
	to_chat(user, "You add the signaler to the helmet.")
	consume(src, user)
	return OP_OK

/obj/item/secbot_assembly
	name = "helmet/signaler assembly"
	desc = "Some sort of bizarre assembly."
	icon = 'icons/obj/aibots.dmi'
	icon_state = "helmet_signaler"
	item_icons = list(
			slot_l_hand_str = 'icons/mob/items/lefthand_hats.dmi',
			slot_r_hand_str = 'icons/mob/items/righthand_hats.dmi',
			)
	item_state = "helmet"
	var/created_name = "Securitron" as text

/**
 * The Securitron assembly: a helmet welded open, then a signaler (added by the helmet itself, see above), a prox sensor, a robot arm and a
 * baton. The baton step branches by type (a slime baton makes a `/mob/living/bot/secbot/slime`) without a stage fork. Renaming the finished
 * bot is not construction: it is an op of its own, inherited by every kind of bot assembly.
 */
STAGE_DEF(secbot, helmet)
STAGE_DEF(secbot, holed)
STAGE_DEF(secbot, sensing)
STAGE_DEF(secbot, armed)
STAGE_DEF(secbot, finished)

MSG_DEF_SELF(stage/secbot/helmet, "It is a helmet with a signaler.")
MSG_DEF_SELF(stage/secbot/holed, "It has a hole welded in the helmet.")
MSG_DEF_SELF(stage/secbot/sensing, "It has a proximity sensor.")
MSG_DEF_SELF(stage/secbot/armed, "It has a robot arm.")
MSG_DEF_SELF(stage/secbot/finished, "It is finished.")

CAPABILITIES(/obj/item/secbot_assembly)
	op("secbot_assembly_rename", item(/obj/item/pen), label("Rename"), then(PROC_REF(secbot_assembly_rename)))
	construction(start(STAGE_SECBOT_HELMET),
		stage(STAGE_SECBOT_HOLED, tool(TOOL_WELDER), wait(0), then(PROC_REF(hole_welded)), undo = NO_UNDO),
		stage(STAGE_SECBOT_SENSING, item(/obj/item/assembly/prox_sensor), consumes(), wait(0), then(PROC_REF(sensor_added)), undo = NO_UNDO),
		stage(STAGE_SECBOT_ARMED, inputs(item(/obj/item/robot_parts/l_arm), item(/obj/item/robot_parts/r_arm), item(/obj/item/organ/external/arm)), when(req(PROC_REF(robot_arm_held))), consumes(), wait(0), then(PROC_REF(arm_added)), undo = NO_UNDO),
		stage(STAGE_SECBOT_FINISHED, item(/obj/item/melee/baton), consumes(), wait(0), then(PROC_REF(finished)), undo = NO_UNDO))

/// Old attackby: name the bot with a pen.
/obj/item/secbot_assembly/proc/secbot_assembly_rename(datum/act/op/A) as num
	var/mob/user = A.actor
	ask_name_var(user)
	return OP_PASS

/// A robot arm: two robot_parts types, or a robotic external arm organ by name.
/obj/item/secbot_assembly/proc/robot_arm_held(datum/act/op/A) /*returns: path*/
	var/obj/item/held = A.held
	if(istype(held, /obj/item/robot_parts/l_arm) || istype(held, /obj/item/robot_parts/r_arm))
		return null
	return read_once(istype(held, /obj/item/organ/external/arm) && (held.name == "robotic right arm" || held.name == "robotic left arm")) ? null : /datum/msg/req_failed

/// A robot leg: two robot_parts types, or a robotic external leg organ by name.
/obj/item/secbot_assembly/proc/robot_leg_held(datum/act/op/A) /*returns: path*/
	var/obj/item/held = A.held
	if(istype(held, /obj/item/robot_parts/l_leg) || istype(held, /obj/item/robot_parts/r_leg))
		return null
	return (read_once(istype(held, /obj/item/organ/external/leg) && (held.name == "robotic right leg" || held.name == "robotic left leg"))) ? null : /datum/msg/req_failed

/// The picture follows the stages built: the welded hole, the sensor's eye, the arm.
/obj/item/secbot_assembly/draw(datum/look/look)
	..()
	if(built(src, STAGE_SECBOT_HOLED))
		look.overlay("hs_hole")
	if(built(src, STAGE_SECBOT_SENSING))
		look.overlay("hs_eye")
	if(built(src, STAGE_SECBOT_ARMED))
		look.overlay("hs_arm")

/obj/item/secbot_assembly/proc/hole_welded(datum/act/op/A) as num
	to_chat(A.actor, span_notice("You weld a hole in \the [src]."))
	return OP_OK

/obj/item/secbot_assembly/proc/sensor_added(datum/act/op/A) as num
	name = "helmet/signaler/prox sensor assembly"
	to_chat(A.actor, span_notice("You add \the [A.held] to [src]."))
	return OP_OK

/obj/item/secbot_assembly/proc/arm_added(datum/act/op/A) as num
	name = "helmet/signaler/prox sensor/robot arm assembly"
	to_chat(A.actor, span_notice("You add \the [A.held] to [src]."))
	return OP_OK

/obj/item/secbot_assembly/proc/finished(datum/act/op/A) as num
	to_chat(A.actor, span_notice("You complete the Securitron! Beep boop."))
	var/turf/where = get_turf(src)
	if(istype(A.held, /obj/item/melee/baton/slime))
		var/mob/living/bot/secbot/slime/bot = new /mob/living/bot/secbot/slime(where)
		bot.name = created_name
	else
		var/mob/living/bot/secbot/bot = new /mob/living/bot/secbot(where)
		bot.name = created_name
	consume(src, A.actor)
	return OP_OK

// The legs the ED-209, SL-ED-209 and ED-CLN assemblies share: a bare frame takes a robot leg, then a second one.
STAGE_DEF(bot_frame, bare)
STAGE_DEF(bot_frame, one_leg)
STAGE_DEF(bot_frame, two_legs)

MSG_DEF_SELF(stage/bot_frame/bare, "It is a bare frame.")
MSG_DEF_SELF(stage/bot_frame/one_leg, "It has one robot leg.")
MSG_DEF_SELF(stage/bot_frame/two_legs, "It has both robot legs.")
MSG_DEF_SELF(bot_frame/start_wire, "You start to wire %T%.")

/// The two leg stages of a walking bot assembly's ladder.
/proc/bot_frame_legs() as /list /*returns: list(/datum/entry|null)*/
	return list(
		stage(STAGE_BOT_FRAME_ONE_LEG, inputs(item(/obj/item/robot_parts/l_leg), item(/obj/item/robot_parts/r_leg), item(/obj/item/organ/external/leg)), when(req(TYPE_PROC_REF(/obj/item/secbot_assembly, robot_leg_held))), consumes(), wait(0), then(TYPE_PROC_REF(/obj/item/secbot_assembly, leg_one_added)), undo = NO_UNDO),
		stage(STAGE_BOT_FRAME_TWO_LEGS, inputs(item(/obj/item/robot_parts/l_leg), item(/obj/item/robot_parts/r_leg), item(/obj/item/organ/external/leg)), when(req(TYPE_PROC_REF(/obj/item/secbot_assembly, robot_leg_held))), consumes(), wait(0), then(TYPE_PROC_REF(/obj/item/secbot_assembly, leg_two_added)), undo = NO_UNDO))

/obj/item/secbot_assembly/proc/leg_one_added(datum/act/op/A) as num
	name = "legs/frame assembly"
	set_icon_state("ed209_leg")
	to_chat(A.actor, span_notice("You add the robot leg to [src]."))
	return OP_OK

/obj/item/secbot_assembly/proc/leg_two_added(datum/act/op/A) as num
	name = "legs/frame assembly"
	set_icon_state("ed209_legs")
	to_chat(A.actor, span_notice("You add the robot leg to [src]."))
	return OP_OK

#undef SECBOT_WAIT_TIME
#undef SECBOT_THREAT_ARREST
#undef SECBOT_THREAT_ATTACK
