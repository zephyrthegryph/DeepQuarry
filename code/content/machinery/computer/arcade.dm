/obj/machinery/computer/arcade
	name = "random arcade"
	desc = "random arcade machine"
	icon_state = "arcade1"
	icon_keyboard = null
	var/list/prizes //: list(path = num)
	var/list/special_prizes /* Holds instanced objects, intended for admins to shove surprises inside or something. */ //: list(/obj/item)

CAPABILITIES(/obj/machinery/computer/arcade)
	per_type(nameof(prizes), PROC_REF(build_prizes), copy_on_write = TRUE)
	configure(machine_usage(interface_sound = TRAIT_NONE))
	rolls(nameof(rolled_board), PROC_REF(roll_board), when = not(nameof(circuit)))
	after_init(0, then(PROC_REF(become_rolled_board)))
	op("redeem_tickets", stack(/obj/item/stack/arcadeticket, ARCADE_TICKETS_PER_PRIZE), priority(OP_PRIORITY_DEFAULT - 1), label("Redeem tickets"), then(PROC_REF(interaction_redeem_tickets)))
	on_notice(/datum/notice/hit/emp, then(PROC_REF(arcade_emp)))

/// A generic cabinet (no circuit) rolls which arcade it is, then becomes that machine once its init is over.
/obj/machinery/computer/arcade/var/rolled_board //: path|null

/// Rolled before init (rolls(), code/engine/lifeforms/rolls.dm): any arcade board but the claw machine's.
/obj/machinery/computer/arcade/proc/roll_board(datum/roller/R) /*returns: path*/
	return R.choose(subtypesof(/obj/item/circuitboard/arcade) - /obj/item/circuitboard/arcade/clawmachine)

/obj/machinery/computer/arcade/proc/become_rolled_board(datum/act/A) as null
	if(!rolled_board || holds_board())
		return
	replace_with(src, type_var_lookup(rolled_board, "build_path")) // the board stays a type: the machine it builds carries its own

/obj/machinery/computer/arcade/proc/prizevend(mob/user) as null
	PUBLISH(src, arcade_prizevend, user = user)

	if(LAZYLEN(special_prizes)) // Downstream wanted the 'win things inside contents sans circuitboard' feature kept.
		var/atom/movable/AM = pick_n_take(special_prizes)
		AM.forceMove(get_turf(src))
		LAZYREMOVE(special_prizes, AM)

	else if(LAZYLEN(prizes))
		var/prizeselect = pickweight(prizes)
		// /obj/random typepaths spawn their random item and self-delete on Initialize,
		// so creating one at src.loc yields the loot directly.
		new prizeselect(src.loc)

		if(istype(prizeselect, /obj/item/clothing/suit/syndicatefake)) //Helmet is part of the suit
			new	/obj/item/clothing/head/syndicatefake(src.loc)

/obj/machinery/computer/arcade/proc/interaction_redeem_tickets(datum/act/op/A) as num
	var/mob/user = A.actor
	prizevend(user) // the stack() binding takes the tickets
	to_chat(user, span_notice("You turn in 2 tickets to the [src] and claim a prize!"))
	return TRUE

/// An EMP makes a working arcade machine spit out prizes.
/obj/machinery/computer/arcade/proc/arcade_emp(datum/notice/hit/emp/A) as null
	var/datum/notice/hit/emp/N = A
	var/datum/damage_packet/packet = N.packet
	if(!operable())
		return
	var/empprize = null
	var/num_of_prizes = 0
	switch(packet.severity)
		if(1)
			num_of_prizes = rand(1,4)
		if(2)
			num_of_prizes = rand(1,3)
		if(3)
			num_of_prizes = rand(0,2)
		if(4)
			num_of_prizes = rand(0,1)
	for(num_of_prizes; num_of_prizes > 0; num_of_prizes--)
		empprize = pickweight(prizes)
		new empprize(src.loc)

///////////////////
//  BATTLE HERE  //
///////////////////

/obj/machinery/computer/arcade/battle
	name = "Battler"
	desc = "Fight through what space has to offer!"
	icon_state = "arcade2"
	icon_screen = "battler"
	var/enemy_name = "Space Villian" as text
	var/temp = "Winners don't use space drugs" as text //Temporary message, for attack messages, etc
	var/enemy_action = "" as text
	var/player_hp = 30 as num //Player health/attack points
	var/player_mp = 10 as num
	var/enemy_hp = 45 as num //Enemy health/attack points
	var/enemy_mp = 20 as num
	var/gameover = 0 as num
	var/blocked = 0 as num //Player cannot attack/heal while set
	var/turtle = 0 as num



/obj/machinery/computer/arcade/battle/proc/randomize_characters() as null
	var/name_action
	var/name_part1
	var/name_part2

	name_action = pick("Defeat ", "Annihilate ", "Save ", "Strike ", "Stop ", "Destroy ", "Robust ", "Romance ", "Pwn ", "Own ", "Ban ")

	name_part1 = pick("the Automatic ", "Farmer ", "Lord ", "Professor ", "the Cuban ", "the Evil ", "the Dread King ", "the Space ", "Lord ", "the Great ", "Duke ", "General ")
	name_part2 = pick("Melonoid", "Murdertron", "Sorcerer", "Ruin", "Jeff", "Ectoplasm", "Crushulon", "Uhangoid", "Vhakoid", "Peteoid", "slime", "Griefer", "ERPer", "Lizard Man", "Unicorn", "Bloopers")

	set_enemy_name(replacetext((name_part1 + name_part2), "the ", ""))
	name = (name_action + name_part1 + name_part2)

CAPABILITIES(/obj/machinery/computer/arcade/battle)
	setup(PROC_REF(randomize_characters))
	interface("ArcadeBattle")
	ui_shape(temp = schema_text(), enemyAction = schema_text(), enemyName = schema_text(), playerHP = num(), playerMP = num(), enemyHP = num(), gameOver = bool())
	op("newgame", ui_act("newgame"), then(PROC_REF(ui_act_newgame)))
	op("attack", ui_act("attack"), then(PROC_REF(ui_act_attack)))
	op(XENO_CHEM_HEAL, ui_act(XENO_CHEM_HEAL), then(PROC_REF(ui_act_heal)))
	op("charge", ui_act("charge"), then(PROC_REF(ui_act_charge)))
	emag(then(PROC_REF(on_emag)), powered = FALSE)
	configure(machine_rules(circuit_type = /obj/item/circuitboard/arcade/battle))

/obj/machinery/computer/arcade/battle/ui_data(datum/act/eval/A)
	var/list/data /*: list(text = num|text) */ = list()
	data["temp"] = temp
	data["enemyAction"] = enemy_action
	data["enemyName"] = enemy_name
	data["playerHP"] = player_hp
	data["playerMP"] = player_mp
	data["enemyHP"] = enemy_hp
	data["gameOver"] = gameover
	return data

/// The player's moves: each is blocked until the last has landed and refused once the game is over.
/obj/machinery/computer/arcade/battle/proc/ui_act_attack(datum/act/op/A) as num
	if(blocked || gameover)
		return OP_OK
	blocked = 1
	var/attackamt = rand(2,6)
	set_temp("You attack for [attackamt] damage!")
	play_sfx(src, SFX_ARCADE_HIT, ignore_walls = FALSE)
	if(turtle > 0)
		turtle--
	after(src, 1 SECOND, PROC_REF(battle_resolve), with = list(A.actor, attackamt, 0, 0))
	return OP_OK

/obj/machinery/computer/arcade/battle/proc/ui_act_heal(datum/act/op/A) as num
	if(blocked || gameover)
		return OP_OK
	blocked = 1
	var/pointamt = rand(1,3)
	var/healamt = rand(6,8)
	set_temp("You use [pointamt] magic to heal for [healamt] damage!")
	play_sfx(src, SFX_ARCADE_HEAL, ignore_walls = FALSE)
	turtle++
	after(src, 1 SECOND, PROC_REF(battle_resolve), with = list(A.actor, 0, pointamt, healamt))
	return OP_OK

/obj/machinery/computer/arcade/battle/proc/ui_act_charge(datum/act/op/A) as num
	if(blocked || gameover)
		return OP_OK
	blocked = 1
	var/chargeamt = rand(4,7)
	set_temp("You regain [chargeamt] points")
	play_sfx(src, SFX_ARCADE_MANA, ignore_walls = FALSE)
	set_player_mp(player_mp + chargeamt)
	if(turtle > 0)
		turtle--
	after(src, 1 SECOND, PROC_REF(battle_resolve), with = list(A.actor, 0, 0, 0))
	return OP_OK

/obj/machinery/computer/arcade/battle/proc/ui_act_newgame(datum/act/op/A) as num
	set_temp("New Round")
	set_player_hp(30)
	set_player_mp(10)
	set_enemy_hp(45)
	enemy_mp = 20
	set_gameover(0)
	turtle = 0

	if(emagged())
		randomize_characters()
		set_emagged(0)
	add_fingerprint(A.actor)
	return TRUE

/// The player's move lands a second after it was chosen, then the enemy acts.
/obj/machinery/computer/arcade/battle/proc/battle_resolve(mob/user, enemy_damage as num, mp_cost as num, heal as num) as null
	set_enemy_hp(enemy_hp - enemy_damage)
	set_player_mp(player_mp - mp_cost)
	set_player_hp(player_hp + heal)
	arcade_action(user)

/obj/machinery/computer/arcade/battle/proc/arcade_action(mob/user) as null
	if ((enemy_mp <= 0) || (enemy_hp <= 0))
		if(!gameover)
			set_gameover(1)
			set_temp("[enemy_name] has fallen! Rejoice!")
			play_sfx(src, SFX_ARCADE_WIN, ignore_walls = FALSE)

			if(emagged())
				feedback_inc("arcade_win_emagged")
				new /obj/effect/spawner/newbomb/timer/syndicate(src.loc)
				new /obj/item/clothing/head/collectable/petehat(src.loc)
				message_admins("[key_name_admin(user)] has outbombed Cuban Pete and been awarded a bomb.")
				log_game("[key_name_admin(user)] has outbombed Cuban Pete and been awarded a bomb.")
				randomize_characters()
				set_emagged(0)
			else if(!contents_count(src))
				feedback_inc("arcade_win_normal")
				prizevend(user)

			else
				feedback_inc("arcade_win_normal")
				prizevend(user)

	else if (emagged() && (turtle >= 4))
		var/boomamt = rand(5,10)
		set_enemy_action("[enemy_name] throws a bomb, exploding you for [boomamt] damage!")
		play_sfx(src, SFX_ARCADE_BOOM, ignore_walls = FALSE)
		set_player_hp(player_hp - boomamt)

	else if ((enemy_mp <= 5) && (prob(70)))
		var/stealamt = rand(2,3)
		set_enemy_action("[enemy_name] steals [stealamt] of your power!")
		play_sfx(src, SFX_ARCADE_STEAL, ignore_walls = FALSE)
		set_player_mp(player_mp - stealamt)

		if (player_mp <= 0)
			set_gameover(1)
			set_temp("You have been drained! GAME OVER")
			if(emagged())
				feedback_inc("arcade_loss_mana_emagged")
				user.gib()
			else
				feedback_inc("arcade_loss_mana_normal")

	else if ((enemy_hp <= 10) && (enemy_mp > 4))
		set_enemy_action("[enemy_name] heals for 4 health!")
		play_sfx(src, SFX_ARCADE_HEAL, ignore_walls = FALSE)
		set_enemy_hp(enemy_hp + 4)
		enemy_mp -= 4

	else
		var/attackamt = rand(3,6)
		set_enemy_action("[enemy_name] attacks for [attackamt] damage!")
		play_sfx(src, SFX_ARCADE_HIT, ignore_walls = FALSE)
		set_player_hp(player_hp - attackamt)

	if ((player_mp <= 0) || (player_hp <= 0))
		set_gameover(1)
		set_temp("You have been crushed! GAME OVER")
		play_sfx(src, SFX_ARCADE_LOSE, ignore_walls = FALSE)
		if(emagged())
			feedback_inc("arcade_loss_hp_emagged")
			user.gib()
		else
			feedback_inc("arcade_loss_hp_normal")

	blocked = 0
	return

/obj/machinery/computer/arcade/battle/proc/on_emag(datum/act/op/A) as num
	var/mob/user = A.actor
	to_chat(user, span_notice("You override the cheat code menu and skip to Cheat #[rand(1, 50)]: Hyper-Lethal Mode."))

	set_temp("If you die in the game, you die for real!")
	set_player_hp(30)
	set_player_mp(10)
	set_enemy_hp(45)
	enemy_mp = 20
	set_gameover(0)
	blocked = 0
	set_emagged(1)

	set_enemy_name("Cuban Pete")
	name = "Outbomb Cuban Pete"

	return OP_OK

//////////////////////////
//   ORION TRAIL HERE   //
//////////////////////////
#define ORION_TRAIL_WINTURN		9

//Orion Trail Events
#define ORION_TRAIL_RAIDERS		"Raiders"
#define ORION_TRAIL_FLUX		"Interstellar Flux"
#define ORION_TRAIL_ILLNESS		"Illness"
#define ORION_TRAIL_BREAKDOWN	"Breakdown"
#define ORION_TRAIL_MUTINY		"Mutiny?"
#define ORION_TRAIL_MUTINY_ATTACK "Mutinous Ambush"
#define ORION_TRAIL_MALFUNCTION	"Malfunction"
#define ORION_TRAIL_COLLISION	"Collision"
#define ORION_TRAIL_SPACEPORT	"Spaceport"
#define ORION_TRAIL_BLACKHOLE	"BlackHole"

#define ORION_STATUS_START		1
#define ORION_STATUS_NORMAL		2
#define ORION_STATUS_GAMEOVER	3
#define ORION_STATUS_MARKET		4

/obj/machinery/computer/arcade/orion_trail
	name = "The Orion Trail"
	desc = "Learn how our ancestors got to Orion, and have fun in the process!"
	icon_state = "arcade1"
	icon_screen = "orion"
	var/engine = 0 as num
	var/hull = 0 as num
	var/electronics = 0 as num
	var/food = 80 as num
	var/fuel = 60 as num
	var/turns = 4 as num
	var/alive = 4 as num
	/// The current event's story, one line each (the window lists them; its choices are orion_event_actions()).
	var/list/eventlines //: list(text)
	var/event = null //: text|null
	var/list/settlers //: list(text)
	var/list/events //: list(text = text)
	var/list/stops //: list(text)
	var/list/stopblurbs //: list(text)
	var/traitors_aboard = 0 as num
	var/spaceport_raided = 0 as num
	var/spaceport_freebie = 0 as num
	var/last_spaceport_action = "" as text
	var/gameStatus = ORION_STATUS_START as num
	var/canContinueEvent = 0 as num

TYPE_TABLE_DECLARE(/obj/machinery/computer/arcade/orion_trail, orion_stops, list("Pluto","Asteroid Belt","Proxima Centauri","Dead Space","Rigel Prime","Tau Ceti Beta","Black Hole","Space Outpost Beta-9","Orion Prime"))

/// The stops table, one per type (per_type()).
/obj/machinery/computer/arcade/orion_trail/proc/build_stops() as /list /*returns: list(text)*/
	return TYPE_TABLE_GET(src, orion_stops)

TYPE_TABLE_DECLARE(/obj/machinery/computer/arcade/orion_trail, orion_stop_blurbs, list(
	"Pluto, long since occupied with long-range sensors and scanners, stands ready to, and indeed continues to probe the far reaches of the galaxy.",
	"At the edge of the Sol system lies a treacherous asteroid belt. Many have been crushed by stray asteroids and misguided judgement.",
	"The nearest star system to Sol, in ages past it stood as a reminder of the boundaries of sub-light travel, now a low-population sanctuary for adventurers and traders.",
	"This region of space is particularly devoid of matter. Such low-density pockets are known to exist, but the vastness of it is astounding.",
	"Rigel Prime, the center of the Rigel system, burns hot, basking its planetary bodies in warmth and radiation.",
	"Tau Ceti Beta has recently become a waypoint for colonists headed towards Orion. There are many ships and makeshift stations in the vicinity.",
	"Sensors indicate that a black hole's gravitational field is affecting the region of space we were headed through. We could stay of course, but risk of being overcome by its gravity, or we could change course to go around, which will take longer.",
	"You have come into range of the first man-made structure in this region of space. It has been constructed not by travellers from Sol, but by colonists from Orion. It stands as a monument to the colonists' success.",
	"You have made it to Orion! Congratulations! Your crew is one of the few to start a new foothold for mankind!"
	))

/// The stopblurbs table, one per type (per_type()).
/obj/machinery/computer/arcade/orion_trail/proc/build_stopblurbs() as /list /*returns: list(text)*/
	return TYPE_TABLE_GET(src, orion_stop_blurbs)

/obj/machinery/computer/arcade/orion_trail/proc/newgame(mob/user) as null
	// Set names of settlers in crew
	set_settlers(list())
	for(var/i = 1; i <= 3; i++)
		add_crewmember()
	add_crewmember("[user]")
	// Re-set items to defaults
	set_engine(1)
	set_hull(1)
	set_electronics(1)
	set_food(80)
	set_fuel(60)
	alive = 4
	set_turns(1)
	set_event(null)
	set_gameStatus(ORION_STATUS_NORMAL)
	traitors_aboard = 0

	//spaceport junk
	set_spaceport_raided(0)
	spaceport_freebie = 0
	last_spaceport_action = ""

// structured TGUI Orion Trail panel; the attack_hand override
// lives in code/modules/admin/orion_trail_panel.dm and
// re-runs the upstream game-over side effects before opening the panel.

/obj/machinery/computer/arcade/orion_trail/proc/malfunction_restore(oldfood as num, oldfuel as num) as null
	if(oldfuel > fuel && oldfood > food)
		src.audible_message("\The [src] lets out a somehow reassuring chime.", runemessage = "reassuring chime")
	else if(oldfuel < fuel || oldfood < food)
		src.audible_message("\The [src] lets out a somehow ominous chime.", runemessage = "ominous chime")
	set_food(oldfood)
	set_fuel(oldfuel)

/// The emagged black hole pulls at the player four times, a second apart.
/obj/machinery/computer/arcade/orion_trail/proc/blackhole_hurt(mob/living/L, hits as num) as null
	if(!hits)
		to_chat(L, span_danger("This is really starting to hurt!"), type = MESSAGE_TYPE_WARNING)
	if(istype(L))
		L.injure(INJURY_BLUNT, 25, null, src)
	if(hits < 3)
		after(src, 1 SECOND, PROC_REF(blackhole_hurt), with = list(L, hits + 1))

// The tgui buttons (and the event screens' choices) call the orion_* procs directly.

/// Work done after every game action.
/obj/machinery/computer/arcade/orion_trail/proc/orion_refresh(mob/user) as null
	add_fingerprint(user)
	refresh_ui(src)

/obj/machinery/computer/arcade/orion_trail/proc/orion_continue(mob/user) as null
	if(gameStatus == ORION_STATUS_NORMAL && !event && turns != 7)
		if(turns >= ORION_TRAIL_WINTURN)
			win(user)
		else
			set_food(food - ((alive+traitors_aboard)*2))
			set_fuel(fuel - 5)
			if(turns == 2 && prob(30))
				set_event(ORION_TRAIL_COLLISION)
				event()
			else if(prob(75))
				set_event(pickweight(events))
				if(traitors_aboard)
					if(event == ORION_TRAIL_MUTINY || prob(55))
						set_event(ORION_TRAIL_MUTINY_ATTACK)
				event()
			set_turns(turns + 1)
		if(emagged())
			var/mob/living/carbon/M = user //for some vars
			switch(event)
				if(ORION_TRAIL_RAIDERS)
					if(prob(50))
						to_chat(user, span_warning("You hear battle shouts. The tramping of boots on cold metal. Screams of agony. The rush of venting air. Are you going insane?"))
						M.status_adjust(STAT_HALLUCINATING, 30)
					else
						to_chat(user, span_danger("Something strikes you from behind! It hurts like hell and feel like a blunt weapon, but nothing is there..."), type = MESSAGE_TYPE_WARNING)
						M.injure(INJURY_BLUNT, 25, null, src)
				if(ORION_TRAIL_ILLNESS)
					var/severity = rand(1,3) //pray to RNGesus. PRAY, PIGS
					if(severity == 1)
						to_chat(M, span_warning("You suddenly feel slightly nauseous.")) //got off lucky
					if(severity == 2)
						to_chat(user, span_warning("You suddenly feel extremely nauseous and hunch over until it passes."))
						M.status_at_least(STAT_STUNNED, 3)
					if(severity >= 3) //you didn't pray hard enough
						to_chat(M, span_warning("An overpowering wave of nausea consumes over you. You hunch over, your stomach's contents preparing for a spectacular exit."))
						if(ishuman(M))
							after(M, 3 SECONDS, TYPE_PROC_REF(/mob/living/carbon/human, vomit))
				if(ORION_TRAIL_FLUX)
					if(prob(75))
						M.status_at_least(STAT_WEAKENED, 3)
						src.visible_message("A sudden gust of powerful wind slams \the [M] into the floor!", "You hear a large fwooshing sound, followed by a bang.")
						M.injure(INJURY_BLUNT, 15, null, src)
					else
						to_chat(M, span_warning("A violent gale blows past you, and you barely manage to stay standing!"))
				if(ORION_TRAIL_COLLISION) //by far the most damaging event
					if(prob(90) && !hull)
						var/turf/simulated/floor/F = src.loc
						F.ChangeTurf(/turf/space)
						src.visible_message(span_danger("Something slams into the floor around \the [src], exposing it to space!"), "You hear something crack and break.", chat_type = MESSAGE_TYPE_WARNING)
					else
						src.visible_message("Something slams into the floor around \the [src] - luckily, it didn't get through!", "You hear something crack.")
				if(ORION_TRAIL_MALFUNCTION)
					src.visible_message("\The [src] buzzes and the screen goes blank for a moment before returning to the game.")
					var/oldfood = food
					var/oldfuel = fuel
					set_food(rand(10,80) / rand(1,2))
					set_fuel(rand(10,60) / rand(1,2))
					if(electronics)
						after(src, 1 SECOND, PROC_REF(malfunction_restore), with = list(oldfood, oldfuel))
	orion_refresh(user)

/obj/machinery/computer/arcade/orion_trail/proc/orion_newgame(mob/user) as null
	if(gameStatus == ORION_STATUS_START)
		play_sfx(src, SFX_ARCADE_ORI_BEGIN, ignore_walls = FALSE)
		newgame(user)
	orion_refresh(user)

/obj/machinery/computer/arcade/orion_trail/proc/orion_menu(mob/user) as null
	if(gameStatus == ORION_STATUS_GAMEOVER)
		set_gameStatus(ORION_STATUS_START)
		set_event(null)
		set_food(80)
		set_fuel(60)
		set_settlers(list("Harry","Larry","Bob"))
	orion_refresh(user)

/obj/machinery/computer/arcade/orion_trail/proc/orion_slow(mob/user) as null
	if(event == ORION_TRAIL_FLUX)
		set_food(food - ((alive+traitors_aboard)*2))
		set_fuel(fuel - 5)
	set_event(null)
	orion_refresh(user)

/obj/machinery/computer/arcade/orion_trail/proc/orion_pastblack(mob/user) as null
	if(turns == 7)
		set_food(food - (((alive+traitors_aboard)*2)*3))
		set_fuel(fuel - 15)
		set_turns(turns + 1)
		set_event(null)
	orion_refresh(user)

/obj/machinery/computer/arcade/orion_trail/proc/orion_useengine(mob/user) as null
	if(event == ORION_TRAIL_BREAKDOWN)
		set_engine(max(0, --engine))
		set_event(null)
	orion_refresh(user)

/obj/machinery/computer/arcade/orion_trail/proc/orion_useelec(mob/user) as null
	if(event == ORION_TRAIL_MALFUNCTION)
		set_electronics(max(0, --electronics))
		set_event(null)
	orion_refresh(user)

/obj/machinery/computer/arcade/orion_trail/proc/orion_usehull(mob/user) as null
	if(event == ORION_TRAIL_COLLISION)
		set_hull(max(0, --hull))
		set_event(null)
	orion_refresh(user)

/obj/machinery/computer/arcade/orion_trail/proc/orion_wait(mob/user) as null
	if(event == ORION_TRAIL_BREAKDOWN || event == ORION_TRAIL_MALFUNCTION || event == ORION_TRAIL_COLLISION)
		set_food(food - (((alive+traitors_aboard)*2)*3))
		set_event(null)
	orion_refresh(user)

/obj/machinery/computer/arcade/orion_trail/proc/orion_keepspeed(mob/user) as null
	if(event == ORION_TRAIL_FLUX)
		if(prob(75))
			set_event("Breakdown")
			event()
		else
			set_event(null)
	orion_refresh(user)

/obj/machinery/computer/arcade/orion_trail/proc/orion_blackhole(mob/user) as null
	if(turns == 7)
		if(prob(75))
			set_event(ORION_TRAIL_BLACKHOLE)
			event()
			if(emagged()) //has to be here because otherwise it doesn't work
				src.show_message("\The [src] states, 'YOU ARE EXPERIENCING A BLACKHOLE. BE TERRIFIED.","You hear something say, 'YOU ARE EXPERIENCING A BLACKHOLE. BE TERRFIED'")
				to_chat(user, span_warning("Something draws you closer and closer to the machine."))
				//spawning a literal blackhole would be fun, but a bit disruptive.
				after(src, 1 SECOND, PROC_REF(blackhole_hurt), with = list(user, 0))
		else
			set_event(null)
			set_turns(turns + 1)
	orion_refresh(user)

/obj/machinery/computer/arcade/orion_trail/proc/orion_holedeath(mob/user) as null
	if(event == ORION_TRAIL_BLACKHOLE)
		set_gameStatus(ORION_STATUS_GAMEOVER)
		set_event(null)
	orion_refresh(user)

/obj/machinery/computer/arcade/orion_trail/proc/orion_eventclose(mob/user) as null
	if(canContinueEvent)
		set_event(null)
	orion_refresh(user)

/obj/machinery/computer/arcade/orion_trail/proc/orion_killcrew(mob/user) as null
	if(gameStatus == ORION_STATUS_NORMAL || event == ORION_TRAIL_MUTINY)
		play_sfx(src, SFX_ARCADE_KILL_CREW, ignore_walls = FALSE)
		var/sheriff = remove_crewmember() //I shot the sheriff
		if(!istype(user, /mob/living))
			return
		var/mob/living/L = user
		if(settlers.len == 0 || alive == 0)
			src.visible_message("\The [src] states, 'EVERYONE HAS DIED, GAMEOVER.'", "You hear something state, 'EVERYONE HAS DIED, GAMEOVER.'")
			if(emagged())
				src.visible_message("\The [src] produces a loud, gunlike sound.")
				L.injure(INJURY_PIERCE, 30, null, src)
				set_emagged(0)
			set_gameStatus(ORION_STATUS_GAMEOVER)
			set_event(null)
		else if(emagged())
			if(user.name == sheriff)
				act_message(src, user, others = "%U% states, 'THE CREW HAS CHOSEN TO KILL %T%'. A gunshot can be heard coming from %U%", \
					blind = "You hear 'THE CREW HAS CHOSEN TO KILL %T%' followed by a gunshot")
				L.injure(INJURY_PIERCE, 30, null, src)
		if(event == ORION_TRAIL_MUTINY) //only ends the ORION_TRAIL_MUTINY event, since you can do this action in multiple places
			set_event(null)
	orion_refresh(user)

/obj/machinery/computer/arcade/orion_trail/proc/orion_buycrew(mob/user) as null
	if(gameStatus == ORION_STATUS_MARKET)
		if(!spaceport_raided && food >= 10 && fuel >= 10)
			play_sfx(src, SFX_ARCADE_GET_FUEL, ignore_walls = FALSE)
			var/bought = add_crewmember()
			last_spaceport_action = "You hired [bought] as a new crewmember."
			set_fuel(fuel - 10)
			set_food(food - 10)
			event()
	orion_refresh(user)

/obj/machinery/computer/arcade/orion_trail/proc/orion_sellcrew(mob/user) as null
	if(gameStatus == ORION_STATUS_MARKET)
		if(!spaceport_raided && settlers.len > 1)
			play_sfx(src, SFX_ARCADE_LOSE_FUEL, ignore_walls = FALSE)
			var/sold = remove_crewmember()
			last_spaceport_action = "You sold your crewmember, [sold]!"
			set_fuel(fuel + 7)
			set_food(food + 7)
			event()
	orion_refresh(user)

/obj/machinery/computer/arcade/orion_trail/proc/orion_leave_spaceport(mob/user) as null
	if(gameStatus == ORION_STATUS_MARKET)
		set_event(null)
		set_gameStatus(ORION_STATUS_NORMAL)
		set_spaceport_raided(0)
		spaceport_freebie = 0
		last_spaceport_action = ""
	orion_refresh(user)

/obj/machinery/computer/arcade/orion_trail/proc/orion_raid_spaceport(mob/user) as null
	if(gameStatus == ORION_STATUS_MARKET)
		if(!spaceport_raided)
			play_sfx(src, SFX_ARCADE_RAID, ignore_walls = FALSE)
			var/success = min(15 * alive,100) //default crew (4) have a 60% chance
			set_spaceport_raided(1)

			var/FU = 0
			var/FO = 0
			if(prob(success))
				FU = rand(5,15)
				FO = rand(5,15)
				last_spaceport_action = "You successfully raided the spaceport! You gained [FU] Fuel and [FO] Food! (+[FU]FU,+[FO]FO)"
			else
				FU = rand(-5,-15)
				FO = rand(-5,-15)
				last_spaceport_action = "You failed to raid the spaceport! You lost [FU*-1] Fuel and [FO*-1] Food in your scramble to escape! ([FU]FU,[FO]FO)"

				//your chance of lose a crewmember is 1/2 your chance of success
				//this makes higher % failures hurt more, don't get cocky space cowboy!
				if(prob(success*5))
					var/lost_crew = remove_crewmember()
					last_spaceport_action = "You failed to raid the spaceport! You lost [FU*-1] Fuel and [FO*-1] Food, AND [lost_crew] in your scramble to escape! ([FU]FI,[FO]FO,-Crew)"
					if(emagged())
						act_message(user, src, others = "The machine states, 'YOU ARE UNDER ARREST, RAIDER!' and shoots handcuffs onto %U%!", \
							blind = "You hear something say 'YOU ARE UNDER ARREST, RAIDER!' and a clinking sound")
						var/obj/item/handcuffs/C = new(src.loc)
						if(istype(user, /mob/living/carbon/human))
							var/mob/living/carbon/human/H = user
							H.equip_to_slot(C, SLOT_ID_HANDCUFFED)
						else
							C.throw_at(user,16,3,src)

			set_fuel(fuel + FU)
			set_food(food + FO)
			event()
	orion_refresh(user)

/obj/machinery/computer/arcade/orion_trail/proc/orion_buyparts(mob/user, part as num) as null
	if(gameStatus == ORION_STATUS_MARKET)
		if(!spaceport_raided && fuel > 5)
			play_sfx(src, SFX_ARCADE_GET_FUEL, ignore_walls = FALSE)
			switch(part)
				if(1) //Engine Parts
					set_engine(engine + 1)
					last_spaceport_action = "Bought Engine Parts"
				if(2) //Hull Plates
					set_hull(hull + 1)
					last_spaceport_action = "Bought Hull Plates"
				if(3) //Spare Electronics
					set_electronics(electronics + 1)
					last_spaceport_action = "Bought Spare Electronics"
			set_fuel(fuel - 5) //they all cost 5
			event()
	orion_refresh(user)

/obj/machinery/computer/arcade/orion_trail/proc/orion_trade(mob/user, kind as num) as null
	if(gameStatus == ORION_STATUS_MARKET)
		if(!spaceport_raided)
			play_sfx(src, SFX_ARCADE_GET_FUEL, ignore_walls = FALSE)
			switch(kind)
				if(1) //Fuel
					if(fuel > 5)
						set_fuel(fuel - 5)
						set_food(food + 5)
						last_spaceport_action = "Traded Fuel for Food"
						event()
				if(2) //Food
					if(food > 5)
						set_fuel(fuel + 5)
						set_food(food - 5)
						last_spaceport_action = "Traded Food for Fuel"
						event()
	orion_refresh(user)

/// Rolls the event that just began and writes its story lines; the choices are read live by orion_event_actions().
/obj/machinery/computer/arcade/orion_trail/proc/event() as null
	var/list/lines /*: list(text) */ = list()
	canContinueEvent = 0
	switch(event)
		if(ORION_TRAIL_RAIDERS)
			lines += "Raiders have come aboard your ship!"
			if(prob(50))
				var/sfood = rand(1,10)
				var/sfuel = rand(1,10)
				set_food(food - sfood)
				set_fuel(fuel - sfuel)
				lines += "They have stolen [sfood] Food and [sfuel] Fuel."
			else if(prob(10))
				var/deadname = remove_crewmember()
				lines += "[deadname] tried to fight back, but was killed."
			else
				lines += "Fortunately, you fended them off without any trouble."
			canContinueEvent = 1

		if(ORION_TRAIL_FLUX)
			play_sfx(src, SFX_ARCADE_EXPLO, ignore_walls = FALSE)
			lines += "This region of space is highly turbulent."
			lines += "If we go slowly we may avoid more damage, but if we keep our speed we won't waste supplies."
			lines += "What will you do?"

		if(ORION_TRAIL_ILLNESS)
			lines += "A deadly illness has been contracted!"
			var/deadname = remove_crewmember()
			lines += "[deadname] was killed by the disease."
			canContinueEvent = 1

		if(ORION_TRAIL_BREAKDOWN)
			play_sfx(src, SFX_ARCADE_EXPLO, ignore_walls = FALSE)
			lines += "Oh no! The engine has broken down!"
			lines += "You can repair it with an engine part, or you can make repairs for 3 days."

		if(ORION_TRAIL_MALFUNCTION)
			lines += "The ship's systems are malfunctioning!"
			lines += "You can replace the broken electronics with spares, or you can spend 3 days troubleshooting the AI."

		if(ORION_TRAIL_COLLISION)
			play_sfx(src, SFX_ARCADE_EXPLO, ignore_walls = FALSE)
			lines += "Something hit us! Looks like there's some hull damage."
			if(prob(25))
				var/sfood = rand(5,15)
				var/sfuel = rand(5,15)
				set_food(food - sfood)
				set_fuel(fuel - sfuel)
				lines += "[sfood] Food and [sfuel] Fuel was vented out into space."
			if(prob(10))
				var/deadname = remove_crewmember()
				lines += "[deadname] was killed by rapid depressurization."
			lines += "You can repair the damage with hull plates, or you can spend the next 3 days welding scrap together."

		if(ORION_TRAIL_BLACKHOLE)
			lines += "You were swept away into the black hole."
			set_settlers(list())

		if(ORION_TRAIL_MUTINY)
			lines += "You've been hearing rumors of dissenting opinions amoungst your men."
			if(settlers.len <= 2)
				lines += "Your crew's so tiny you don't think anybody would risk an uprising."
				if(prob(10))
					traitors_aboard = min(++traitors_aboard,2)
			else
				if(traitors_aboard) //less likely to stack traitors
					if(prob(20))
						traitors_aboard = min(++traitors_aboard,2)
				else if(prob(70))
					traitors_aboard = min(++traitors_aboard,2)
			canContinueEvent = 1

		if(ORION_TRAIL_MUTINY_ATTACK)
			if(traitors_aboard <= 0) //shouldn't trigger, but hey.
				lines += "Haha, fooled you, there isn't a mutiny on board!"
				lines += "(You should report this to a coder :S)"
			else
				var/trait1 = remove_crewmember()
				var/trait2 = ""
				if(traitors_aboard >= 2)
					trait2 = remove_crewmember()

				lines += "Oh no, some of your crew are attempting to mutiny!!"
				if(trait2)
					lines += "[trait1] and [trait2]'s have armed themselves with weapons!"
				else
					lines += "[trait1]'s armed with a weapon!"

				var/chance2attack = alive*20
				if(prob(chance2attack))
					var/chancetokill = 30*traitors_aboard-(5*alive) //eg: 30*2-(10) = 50%, 2 traitorss, 2 crew is 50% chance
					if(prob(chancetokill))
						var/deadguy = remove_crewmember()
						lines += "The traitor[trait2 ? "s":""] run[trait2 ? "":"s"] up to [deadguy] and murder[trait2 ? "" : "s"] them!"
					else
						lines += "You valiantly fight off the traitor[trait2 ? "s":""]!"
						lines += "You cut the traitor[trait2 ? "s":""] up into meat... Eww"
						if(trait2)
							set_food(food + 30)
							traitors_aboard = max(0,traitors_aboard-2)
						else
							set_food(food + 15)
							traitors_aboard = max(0,--traitors_aboard)
				else
					lines += "The traitor[trait2 ? "s":""] run[trait2 ? "":"s"] away, What wimps!"
					if(trait2)
						traitors_aboard = max(0,traitors_aboard-2)
					else
						traitors_aboard = max(0,--traitors_aboard)
			canContinueEvent = 1

		if(ORION_TRAIL_SPACEPORT)
			set_gameStatus(ORION_STATUS_MARKET)
			if(spaceport_raided)
				lines += "The Spaceport is on high alert! they wont let you dock since you tried to attack them!"
				if(last_spaceport_action)
					lines += "Last Spaceport Action: [last_spaceport_action]"
			else
				lines += "You pull the ship up to dock at a nearby Spaceport, lucky find!"
				lines += "This Spaceport is home to travellers who failed to reach Orion, but managed to find a different home..."
				lines += "Trading terms: FU = Fuel, FO = Food"
				if(last_spaceport_action)
					lines += "Last Spaceport Action: [last_spaceport_action]"

				//If your crew is pathetic you can get freebies (provided you haven't already gotten one from this port)
				if(!spaceport_freebie && (fuel < 20 || food < 20))
					spaceport_freebie++
					var/FU = 10
					var/FO = 10
					var/freecrew = 0
					if(prob(30))
						FU = 25
						FO = 25

					if(prob(10))
						add_crewmember()
						freecrew++

					lines += "The traders of the spaceport take pity on you, and give you some supplies. (+[FU]FU,+[FO]FO)"
					if(freecrew)
						lines += "You also gain a new crewmember!"

					set_fuel(fuel + FU)
					set_food(food + FO)
	set_eventlines(lines)

/// The choices the current event offers, read live: each is an action (an op key), its label and, for the market's part and trade rows, the
/// number it passes under its arg name. A market row the crew cannot afford has no action.
/obj/machinery/computer/arcade/orion_trail/proc/orion_event_actions() as /list /*returns: list(list(text = null|num|text)|list(text = text))*/
	var/list/actions /*: list(list(text = null|num|text)|list(text = text)) */ = list()
	switch(event)
		if(ORION_TRAIL_RAIDERS, ORION_TRAIL_ILLNESS, ORION_TRAIL_MUTINY_ATTACK)
			actions += list(list("action" = "eventclose", "label" = "Continue"))
		if(ORION_TRAIL_FLUX)
			actions += list(list("action" = "slow", "label" = "Slow Down"))
			actions += list(list("action" = "keepspeed", "label" = "Continue"))
		if(ORION_TRAIL_BREAKDOWN)
			if(engine >= 1)
				actions += list(list("action" = "useengine", "label" = "Use Part"))
			actions += list(list("action" = "wait", "label" = "Wait"))
		if(ORION_TRAIL_MALFUNCTION)
			if(electronics >= 1)
				actions += list(list("action" = "useelec", "label" = "Use Part"))
			actions += list(list("action" = "wait", "label" = "Wait"))
		if(ORION_TRAIL_COLLISION)
			if(hull >= 1)
				actions += list(list("action" = "usehull", "label" = "Use Part"))
			actions += list(list("action" = "wait", "label" = "Wait"))
		if(ORION_TRAIL_BLACKHOLE)
			actions += list(list("action" = "holedeath", "label" = "Oh..."))
		if(ORION_TRAIL_MUTINY)
			if(settlers.len <= 2)
				actions += list(list("action" = "eventclose", "label" = "Continue"))
			else
				actions += list(list("action" = "killcrew", "label" = "Kill a crewmember"))
				actions += list(list("action" = "eventclose", "label" = "Risk it"))
		if(ORION_TRAIL_SPACEPORT)
			if(spaceport_raided)
				actions += list(list("action" = "leave_spaceport", "label" = "Depart Spaceport"))
			else
				actions += list(orion_market_row(food >= 10 && fuel >= 10, "buycrew", null, null, "Hire a new Crewmember (-10FU,-10FO)", "You cannot afford a new Crewmember"))
				actions += list(orion_market_row(settlers.len > 1, "sellcrew", null, null, "Sell crew for Fuel and Food (+7FU,+7FO)", "You cannot afford to sell a Crewmember"))
				actions += list(orion_market_row(fuel > 5, "buyparts", "part", 1, "Buy Engine Parts (-5FU)", "You cannot afford to buy Engine Parts"))
				actions += list(orion_market_row(fuel > 5, "buyparts", "part", 2, "Buy Hull Plates (-5FU)", "You cannot afford to buy Hull Plates"))
				actions += list(orion_market_row(fuel > 5, "buyparts", "part", 3, "Buy Spare Electronics (-5FU)", "You cannot afford to buy Spare Electronics"))
				actions += list(orion_market_row(fuel > 5, "trade", "kind", 1, "Trade Fuel for Food (-5FU,+5FO)", "You cannot afford to Trade Fuel for Food"))
				actions += list(orion_market_row(food > 5, "trade", "kind", 2, "Trade Food for Fuel (+5FU,-5FO)", "You cannot afford to Trade Food for Fuel"))
				actions += list(list("action" = "raid_spaceport", "label" = "!! Raid Spaceport !!"))
				actions += list(list("action" = "leave_spaceport", "label" = "Depart Spaceport"))
	return actions

/obj/machinery/computer/arcade/orion_trail/proc/orion_market_row(affordable as num, action as text, arg_name as text, value as num, label as text, refusal as text) as /list /*returns: list(text = null|num|text)*/
	if(!affordable)
		return list("action" = null, "label" = refusal)
	return list("action" = action, "label" = label, "arg" = arg_name, "value" = value)

/obj/machinery/computer/arcade/orion_trail/proc/add_crewmember(specific = "" as text) as text
	var/newcrew = ""
	if(specific)
		newcrew = specific
	else
		if(prob(50))
			newcrew = pick(GLOB.first_names_male)
		else
			newcrew = pick(GLOB.first_names_female)
	if(newcrew)
		add_settlers(newcrew)
		alive++
	return newcrew

/obj/machinery/computer/arcade/orion_trail/proc/remove_crewmember(specific = "" as text, dont_remove = "" as text) as text
	var/list/safe2remove /*: list(text) */ = settlers
	var/removed = ""
	if(dont_remove)
		safe2remove -= dont_remove
	if(specific && specific != dont_remove)
		safe2remove = list(specific)
	else
		removed = pick(safe2remove)

	if(removed)
		if(traitors_aboard && prob(40*traitors_aboard)) //if there are 2 traitors you're twice as likely to get one, obviously
			traitors_aboard = max(0,--traitors_aboard)
		remove_settlers(removed)
		alive--
	return removed

/obj/machinery/computer/arcade/orion_trail/proc/win(mob/user) as null
	set_gameStatus(ORION_STATUS_START)
	src.visible_message("\The [src] plays a triumpant tune, stating 'CONGRATULATIONS, YOU HAVE MADE IT TO ORION.'")
	play_sfx(src, SFX_ARCADE_ORI_WIN, ignore_walls = FALSE)
	if(emagged())
		new /obj/item/orion_ship(src.loc)
		message_admins("[key_name_admin(user)] made it to Orion on an emagged machine and got an explosive toy ship.")
		log_game("[key_name(user)] made it to Orion on an emagged machine and got an explosive toy ship.")
	else
		prizevend(user)
	set_emagged(0)
	name = "The Orion Trail"
	desc = "Learn how our ancestors got to Orion, and have fun in the process!"

/obj/machinery/computer/arcade/orion_trail/proc/on_emag(datum/act/op/A) as num
	var/mob/user = A.actor
	to_chat(user, span_notice("You override the cheat code menu and skip to Cheat #[rand(1, 50)]: Realism Mode."))
	name = "The Orion Trail: Realism Edition"
	desc = "Learn how our ancestors got to Orion, and try not to die in the process!"
	newgame(user)
	set_emagged(1)
	return OP_OK

/obj/item/orion_ship
	name = "model settler ship"
	desc = "A model spaceship, it looks like those used back in the day when travelling to Orion! It even has a miniature FX-293 reactor, which was renowned for its instability and tendency to explode..."
	icon = 'icons/obj/toy.dmi'
	icon_state = "ship"
	w_class = ITEMSIZE_SMALL
	var/active = 0 as num //if the ship is on

/obj/item/orion_ship/examine(mob/user)
	. = ..()
	if(in_range(user, src))
		if(!active)
			. += span_notice("There's a little switch on the bottom. It's flipped down.")
		else
			. += span_notice("There's a little switch on the bottom. It's flipped up.")

CAPABILITIES(/obj/item/orion_ship)
	op("self", in_hand(), then(PROC_REF(interaction_self)))

/// Old attack_self.
/obj/item/orion_ship/proc/interaction_self(datum/act/op/A) as num
	var/mob/user = A.actor
	if(active)
		return TRUE

	message_admins("[key_name_admin(user)] primed an explosive Orion ship for detonation.")
	log_game("[key_name(user)] primed an explosive Orion ship for detonation.")

	to_chat(user, span_warning("You flip the switch on the underside of [src]."))
	active = 1
	src.visible_message(span_notice("[src] softly beeps and whirs to life!"))
	src.audible_message(span_bold("\The [src]") + " says, 'This is ship ID #[rand(1,1000)] to Orion Port Authority. We're coming in for landing, over.'")
	after(src, 2 SECONDS, PROC_REF(countdown), with = list(1))
	return TRUE

/obj/item/orion_ship/proc/countdown(stage as num) as null
	switch(stage)
		if(1)
			src.visible_message(span_warning("[src] begins to vibrate..."))
			src.audible_message(span_bold("\The [src]") + " says, 'Uh, Port? Having some issues with our reactor, could you check it out? Over.'")
			after(src, 3 SECONDS, PROC_REF(countdown), with = list(2))
		if(2)
			src.audible_message(span_bold("\The [src]") + " says, 'Oh, God! Code Eight! CODE EIGHT! IT'S GONNA BL-'")
			after(src, 0.36 SECONDS, PROC_REF(countdown), with = list(3))
		if(3)
			src.visible_message(span_danger("[src] explodes!"), chat_type = MESSAGE_TYPE_WARNING)
			explosion(src.loc, 1,2,4)
			destroyed(src, null, "explosion")



//////////////////
// Claw Machine //
//////////////////

/obj/machinery/computer/arcade/clawmachine
	name = "AlliCo Grab-a-Gift"
	desc = "Show off your arcade skills for that special someone!"
	icon_state = "clawmachine_new"
	icon_keyboard = null
	icon_screen = null
	prizes = list(/obj/random/plushie)
	var/wintick = 0 as num
	var/winprob = 0 as num
	var/instructions = "Insert 1 thaler or swipe a card to play!" as text
	var/gameStatus = "CLAWMACHINE_NEW" as text
	var/gamepaid = 0 as num
	var/gameprice = 1 as num
	var/winscreen = "" as text


/// Payment follows inherited ticket redemption; the selection gate keeps an already-paid
/// machine or unavailable vendor account from swallowing the inherited interaction.
/// Whether the claw machine still needs payment and can take it right now.
/obj/machinery/computer/arcade/clawmachine/proc/wants_payment(datum/act/op/A) /*returns: path*/
	if(gamepaid == 0 && read_once(GLOB.vendor_account) && !read_once(GLOB.vendor_account.suspended))
		return null
	return /datum/msg/req_failed

/obj/machinery/computer/arcade/clawmachine/proc/interaction_pay(datum/act/op/A) as num
	var/mob/user = A.actor
	var/obj/item/I = A.held
	var/paid = 0
	var/obj/item/card/id/W = I.GetID()
	if(W) //for IDs and PDAs and wallets with IDs
		paid = pay_with_card(W, I, user)
	else if(istype(I, /obj/item/spacecash/ewallet))
		var/obj/item/spacecash/ewallet/C = I
		paid = pay_with_ewallet(C, user)
	else if(istype(I, /obj/item/spacecash))
		var/obj/item/spacecash/C = I
		paid = pay_with_cash(C, user)
	if(paid)
		set_gamepaid(1)
		set_instructions("Hit start to play!")
	return OP_OK

////// Cash
/obj/machinery/computer/arcade/clawmachine/proc/pay_with_cash(obj/item/spacecash/cashmoney, mob/user) as num
	if(!emagged())
		if(gameprice > cashmoney.worth)

			// This is not a status display message, since it's something the character
			// themselves is meant to see BEFORE putting the money in
			to_chat(user, "[icon2html(cashmoney,user.client)] " + span_warning("That is not enough money."))
			return 0

		if(istype(cashmoney, /obj/item/spacecash))

			act_message(user, src, others = span_info("%U% inserts some cash into %T%."))
			cashmoney.set_worth(cashmoney.worth - gameprice)

			if(cashmoney.worth <= 0)
				consume(cashmoney, user)

		// Machine has no idea who paid with cash
		credit_purchase("(cash)")
		return 1
	if(emagged())
		play_sfx(src, SFX_ARCADE_STEAL, ignore_walls = FALSE)
		to_chat(user, span_info("It doesn't seem to accept that! Seem you'll need to swipe a valid ID."))

///// Ewallet
/obj/machinery/computer/arcade/clawmachine/proc/pay_with_ewallet(obj/item/spacecash/ewallet/wallet, mob/user) as num
	if(!emagged())
		act_message(user, src, others = span_info("%U% swipes %I% through %T%."), item = wallet)
		play_sfx(src, SFX_MACHINES_ID_SWIPE)
		if(gameprice > wallet.worth)
			visible_message(span_info("Insufficient funds."))
			return 0
		else
			wallet.set_worth(wallet.worth - gameprice)
			credit_purchase("[wallet.owner_name] (chargecard)")
			return 1
	if(emagged())
		play_sfx(src, SFX_ARCADE_STEAL, ignore_walls = FALSE)
		to_chat(user, span_info("It doesn't seem to accept that! Seem you'll need to swipe a valid ID."))

///// ID
/obj/machinery/computer/arcade/clawmachine/proc/pay_with_card(obj/item/card/id/I, obj/item/ID_container, mob/user) as num
	if(I==ID_container || ID_container == null)
		act_message(user, src, others = span_info("%U% swipes %I% through %T%."), item = I)
	else
		act_message(user, src, others = span_info("%U% swipes %I% through %T%."), item = ID_container)
	play_sfx(src, SFX_MACHINES_ID_SWIPE)
	var/datum/money_account/customer_account = get_account(I.associated_account_number)
	if(!customer_account)
		visible_message(span_info("Error: Unable to access account. Please contact technical support if problem persists."))
		return 0

	if(customer_account.suspended)
		visible_message(span_info("Unable to access account: account suspended."))
		return 0

	// Have the customer punch in the PIN before checking if there's enough money. Prevents people from figuring out acct is
	// empty at high security levels
	if(customer_account.security_level != 0) //If card requires pin authentication (ie seclevel 1 or 2)
		perform_op(user, src, "clawmachine_card_pin", I, origin = ORIGIN_SYSTEM)
		return 0
	return charge_account(customer_account)

/// The PIN arrived: the play is paid once the account accepts it.
/datum/prompt/number/claw_pin
	title = "Vendor transaction"
	question = "Enter pin code"
	min_value = null
	var/account //: /datum|null

/obj/machinery/computer/arcade/clawmachine/proc/card_pin_entered(datum/act/op/A) as null
	if(!A.answer)
		return
	var/datum/prompt/number/claw_pin/R = A.answer
	var/datum/money_account/customer_account = attempt_account_access(R.account, A.answer.value, 2)
	if(!customer_account)
		visible_message(span_info("Unable to access account: incorrect credentials."))
		return
	if(!gamepaid && charge_account(customer_account))
		set_gamepaid(1)
		set_instructions("Hit start to play!")

/obj/machinery/computer/arcade/clawmachine/proc/charge_account(datum/money_account/customer_account) as num
	if(gameprice > customer_account.money)
		visible_message(span_info("Insufficient funds in account."))
		return 0
	else
		// Okay to move the money at this point
		if(emagged())
			gameprice = customer_account.money
		return transfer_account_funds(customer_account, GLOB.vendor_account, gameprice, "Arcade play", name)

/// Add to vendor account

/obj/machinery/computer/arcade/clawmachine/proc/credit_purchase(target as text) as null
	GLOB.vendor_account.credit(gameprice, name, "Arcade play", name)

	var/datum/transaction/T = new()
	T.target_name = target
	T.purpose = "Purchase of arcade game([name])"
	T.amount = "[gameprice]"
	T.source_terminal = name
	T.date = GLOB.current_date_string
	T.time = stationtime2text()
	rel_add(GLOB.vendor_account, nameof(/datum/money_account::transaction_log), T)

/// TGUI Stuff

CAPABILITIES(/obj/machinery/computer/arcade/clawmachine)
	op("clawmachine_card_pin", ai(), needs(req_adjacent(), req_capable()), asks(/datum/prompt/number/claw_pin, fields = list("account" = computed(PROC_REF(pin_account)), "timeout" = 0)), then(PROC_REF(card_pin_entered)))
	interface("ClawMachine")
	ui_shape(wintick = int(), instructions = schema_text(), gameStatus = enum(list("CLAWMACHINE_NEW", "CLAWMACHINE_ON", "CLAWMACHINE_END")), winscreen = schema_text())
	op("newgame", ui_act("newgame"), then(PROC_REF(ui_act_newgame)))
	op("return", ui_act("return"), then(PROC_REF(ui_act_return)))
	op("pointless", ui_act("pointless"), then(PROC_REF(ui_act_pointless)))
	op("clawmachine_pay", item(/obj/item), priority(OP_PRIORITY_DEFAULT - 1), label("Pay"), when(req(PROC_REF(wants_payment))), then(PROC_REF(interaction_pay)))
	emag(then(PROC_REF(on_emag)), powered = FALSE)
	configure(machine_rules(circuit_type = /obj/item/circuitboard/arcade/clawmachine))

/obj/machinery/computer/arcade/clawmachine/ui_data(datum/act/eval/A)
	var/list/data /*: list(text = num|text) */ = list()
	data["wintick"] = wintick
	data["instructions"] = instructions
	data["gameStatus"] = gameStatus
	data["winscreen"] = winscreen
	return data

/obj/machinery/computer/arcade/clawmachine/proc/ui_act_newgame(datum/act/op/A) as null
	if(gamepaid == 0)
		play_sfx(src, SFX_ARCADE_STEAL, ignore_walls = FALSE)
	else if(gamepaid == 1)
		set_gameStatus("CLAWMACHINE_ON")
		set_icon_state("clawmachine_new_move")
		set_instructions("Guide the claw to the prize you want!")
		set_wintick(0)

/obj/machinery/computer/arcade/clawmachine/proc/ui_act_return(datum/act/op/A) as null
	if(gameStatus == "CLAWMACHINE_END")
		set_gameStatus("CLAWMACHINE_NEW")

/obj/machinery/computer/arcade/clawmachine/proc/ui_act_pointless(datum/act/op/A) as null
	var/mob/user = A.actor
	if(wintick < 10)
		set_wintick(wintick + 1)
	if(wintick >= 10)
		set_instructions("Insert 1 thaler or swipe a card to play!")
		clawvend(user)

/obj/machinery/computer/arcade/clawmachine/proc/clawvend(mob/user) as null /// True to a real claw machine, it's NEARLY impossible to win.
	winprob += 1 /// Yeah.

	if(prob(winprob)) /// YEAH.
		if(!emagged())
			prizevend(user)
			set_winscreen("You won!")
		else if(emagged())
			gameprice = 1
			set_emagged(0)
			set_winscreen("You won...?")
			var/obj/item/grenade/G = new /obj/item/grenade/explosive(get_turf(src)) /// YEAAAAAAAAAAAAAAAAAAH!!!!!!!!!!
			G.activate()
			G.throw_at(get_turf(user),10,10) /// Play stupid games, win stupid prizes.

		play_sfx(src, SFX_ARCADE_ORI_WIN, ignore_walls = FALSE)
		winprob = 0

	else
		play_sfx(src, SFX_ARCADE_ORI_FAIL, ignore_walls = FALSE)
		set_winscreen("Aw, shucks. Try again!")
	set_wintick(0)
	set_gamepaid(0)
	set_icon_state("clawmachine_new")
	set_gameStatus("CLAWMACHINE_END")

/obj/machinery/computer/arcade/clawmachine/proc/on_emag(datum/act/op/A) as num
	var/mob/user = A.actor
	to_chat(user, span_info("You modify the claw of the machine. The next one is sure to win! You just have to pay..."))
	name = "AlliCo Snag-A-Prize"
	desc = "Get some goodies, all for you!"
	set_instructions("Swipe a card to play!")
	winprob = 100
	set_gamepaid(0)
	set_wintick(0)
	set_gameStatus("CLAWMACHINE_NEW")
	set_emagged(1)
	return OP_OK

// === merged from arcade_vr.dm during hard-fork de-suffix (verified no override-order change) ===
/obj/machinery/computer/arcade
	prizes = list(	/obj/item/storage/box/snappops							= 2,
							/obj/item/toy/blink										= 2,
							/obj/item/clothing/under/syndicate/tacticool			= 2,
							/obj/item/toy/sword										= 2,
							/obj/item/storage/box/capguntoy					= 2,
							/obj/item/gun/projectile/revolver/toy/crossbow	= 2,
							/obj/item/clothing/suit/syndicatefake					= 2,
							/obj/item/storage/fancy/crayons					= 2,
							/obj/item/toy/spinningtoy								= 2,
							/obj/random/mech_toy									= 1,
							/obj/item/reagent_containers/spray/waterflower	= 1,
							/obj/random/action_figure								= 1,
							/obj/random/plushie										= 1,
							/obj/item/toy/cultsword									= 1,
							/obj/item/toy/bouquet/fake								= 1,
							/obj/item/clothing/accessory/badge/sheriff				= 2,
							/obj/item/clothing/head/cowboy/small					= 2,
							/obj/item/toy/stickhorse								= 2,
							/obj/item/toy/rock										= 2,
							/obj/item/toy/flash										= 2,
							/obj/item/toy/redbutton									= 2,
							/obj/item/toy/gnome										= 2,
							/obj/item/toy/AI										= 2,
							/obj/item/clothing/gloves/ring/buzzer/toy				= 2,
							/obj/item/storage/box/handcuffs/fake				= 2,
							/obj/item/toy/nuke										= 2,
							/obj/item/toy/minigibber								= 2,
							/obj/item/toy/toy_xeno									= 2,
							/obj/item/toy/monster_bait						= 2,
							/obj/item/toy/russian_revolver							= 1,
							/obj/item/toy/russian_revolver/trick_revolver			= 1,
							/obj/item/toy/chainsaw									= 1,
							/obj/random/miniature									= 1,
							/obj/item/toy/snake_popper								= 1
							)


/// The swipe already ran; capture the account for this PIN question, not a later card edit.
/obj/machinery/computer/arcade/clawmachine/proc/pin_account(datum/act/op/A) as num
	var/obj/item/card/id/card = A.held
	return read_once(card?.associated_account_number)


/obj/machinery/computer/arcade/orion_trail/proc/build_events() as /list /*returns: list(text = num)*/
	return list(ORION_TRAIL_RAIDERS		= 3,
							   ORION_TRAIL_FLUX			= 1,
							   ORION_TRAIL_ILLNESS		= 3,
							   ORION_TRAIL_BREAKDOWN	= 2,
							   ORION_TRAIL_MUTINY		= 3,
							   ORION_TRAIL_MALFUNCTION	= 2,
							   ORION_TRAIL_COLLISION	= 1,
							   ORION_TRAIL_SPACEPORT	= 2
							   )

/obj/machinery/computer/arcade/orion_trail/proc/build_settlers() as /list /*returns: list(text)*/
	return list("Harry","Larry","Bob")

/obj/machinery/computer/arcade/proc/build_prizes() as /list /*returns: list(path = num)*/
	return list(	/obj/item/storage/box/snappops					= 2,
								/obj/item/toy/blink										= 2,
								/obj/item/clothing/under/syndicate/tacticool			= 2,
								/obj/item/toy/sword										= 2,
								/obj/item/storage/box/capguntoy					= 2,
								/obj/item/gun/projectile/revolver/toy/crossbow	= 2,
								/obj/item/clothing/suit/syndicatefake					= 2,
								/obj/item/storage/fancy/crayons					= 2,
								/obj/item/toy/spinningtoy								= 2,
								/obj/random/mech_toy									= 1,
								/obj/item/reagent_containers/spray/waterflower	= 1,
								/obj/random/action_figure								= 1,
								/obj/random/plushie										= 1,
								/obj/item/toy/cultsword									= 1,
								/obj/item/toy/bouquet/fake								= 1,
								/obj/item/clothing/accessory/badge/sheriff				= 2,
								/obj/item/clothing/head/cowboy/small				= 2,
								/obj/item/toy/stickhorse								= 2
								)
