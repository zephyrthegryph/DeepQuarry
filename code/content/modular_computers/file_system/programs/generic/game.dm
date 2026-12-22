// This file is used as a reference for Modular Computers Development guide on the wiki. It contains a lot of excess comments, as it is intended as explanation
// for someone who may not be as experienced in coding. When making changes, please try to keep it this way.

/datum/computer_file/program/game
	filename = "dsarcade"				// File name, as shown in the file browser program.
	filedesc = "Donksoft Micro Arcade"	// User-Friendly name.
	program_icon_state = "arcade"		// Icon state of this program's screen.
	extended_desc = "This is a port of the classic game 'Outbomb Cuban Pete', redesigned to run on tablets; Now with thrilling graphics and chilling storytelling."	// A nice description.
	size = 6							// Size in GQ. Integers only. Smaller sizes should be used for utility/low use programs (like this one), while large sizes are for important programs.
	requires_ntnet = FALSE				// This particular program does not require NTNet network conectivity...
	available_on_ntnet = TRUE			// ... but we want it to be available for download.

	///Returns TRUE if the game is being played.
	var/game_active = TRUE as num
	///This disables buttom actions from having any impact if TRUE. Resets to FALSE when the player is allowed to make an action again.
	var/pause_state = FALSE as num
	var/boss_hp = 45 as num
	var/boss_mp = 15 as num
	var/player_hp = 30 as num
	var/player_mp = 10 as num
	var/ticket_count = 0 as num
	///Shows what text is shown on the app, usually showing the log of combat actions taken by the player.
	var/heads_up = "Nanotrasen says, winners make us money." as text
	var/boss_name = "Cuban Pete's Minion" as text
	///Determines which boss image to use on the UI.
	var/boss_id = 1 as num

	usage_flags = PROGRAM_ALL

// This is the primary game loop, which handles the logic of being defeated or winning.
/// Checks for a win or loss half a second from now, then (`enemy_turn`) runs the enemy's turn: at
/// once, or a second later when the game just ended.
/datum/computer_file/program/game/proc/game_check(enemy_turn = FALSE as num) as null
	after(src, 0.5 SECONDS, PROC_REF(game_evaluate), with = list(enemy_turn))

/datum/computer_file/program/game/proc/game_evaluate(enemy_turn) as null
	var/ended = TRUE
	if(boss_hp <= 0)
		set_heads_up("You have crushed [boss_name]! Rejoice!")
		play_sfx(computer().loc, SFX_ARCADE_WIN)
		set_game_active(FALSE)
		set_program_icon_state("arcade_off")
		set_ticket_count(ticket_count + 1)
	else if(player_hp <= 0 || player_mp <= 0)
		set_heads_up("You have been defeated... how will the station survive?")
		play_sfx(computer().loc, SFX_ARCADE_LOSE)
		set_game_active(FALSE)
		set_program_icon_state("arcade_off")
	else
		ended = FALSE
	if(enemy_turn)
		if(ended)
			after(src, 1 SECOND, PROC_REF(enemy_check))
		else
			enemy_check()

/// A player move resolves a second later: the game check, then the enemy's turn.
/datum/computer_file/program/game/proc/resolve_player_turn() as null
	game_check(enemy_turn = TRUE)

// This handles the boss "AI".
/datum/computer_file/program/game/proc/enemy_check(mob/user) as null
	var/boss_attackamt = 0 //Spam protection from boss attacks as well.
	var/boss_mpamt = 0
	var/bossheal = 0
	if(pause_state == TRUE)
		boss_attackamt = rand(3,6)
		boss_mpamt = rand (2,4)
		bossheal = rand (4,6)
	if(game_active == FALSE)
		return
	if(boss_mp <= 5)
		set_heads_up("[boss_mpamt] magic power has been stolen from you!")
		play_sfx(computer().loc, SFX_ARCADE_STEAL)
		set_player_mp(player_mp - boss_mpamt)
		boss_mp += boss_mpamt
	else if(boss_mp > 5 && boss_hp <12)
		set_heads_up("[boss_name] heals for [bossheal] health!")
		play_sfx(computer().loc, SFX_ARCADE_HEAL)
		set_boss_hp(boss_hp + bossheal)
		boss_mp -= boss_mpamt
	else
		set_heads_up("[boss_name] attacks you for [boss_attackamt] damage!")
		play_sfx(computer().loc, SFX_ARCADE_HIT)
		set_player_hp(player_hp - boss_attackamt)

	set_pause_state(FALSE)
	game_check()

/**
 * UI assets define a list of asset datums to be sent with the UI.
 * In this case, it's a bunch of cute enemy sprites.
 */
/datum/computer_file/program/game/ui_assets(mob/user)
	return list(
		get_asset_datum(/datum/asset/simple/arcade),
	)

/**
 * This provides all of the relevant data to the UI in a list().
 */
CAPABILITIES(/datum/computer_file/program/game)
	interface("NtosArcade")
	ui_shape(PC_device_theme = schema_text(), PC_batteryicon = schema_text(), PC_batterypercent = schema_text(), PC_showbatteryicon = bool(), PC_apclinkicon = nullable(schema_text()), PC_ntneticon = nullable(schema_text()), PC_programheaders = list_of(row(icon = schema_text())), PC_stationtime = schema_text(), PC_hasheader = bool(), PC_showexitprogram = bool(), Hitpoints = int(), PlayerHitpoints = int(), PlayerMP = int(), TicketCount = int(0), GameActive = bool(), PauseState = bool(), Status = schema_text(), BossID = schema_text())
	op("Attack", ui_act("Attack"), then(PROC_REF(ui_act_attack)))
	op("Heal", ui_act("Heal"), then(PROC_REF(ui_act_heal)))
	op("Recharge_Power", ui_act("Recharge_Power"), then(PROC_REF(ui_act_recharge_power)))
	op("Dispense_Tickets", ui_act("Dispense_Tickets"), then(PROC_REF(ui_act_dispense_tickets)))
	op("Start_Game", ui_act("Start_Game"), then(PROC_REF(ui_act_start_game)))

/datum/computer_file/program/game/ui_data(datum/act/eval/A)
	var/list/data = get_header_data()
	data["Hitpoints"] = boss_hp
	data["PlayerHitpoints"] = player_hp
	data["PlayerMP"] = player_mp
	data["TicketCount"] = ticket_count
	data["GameActive"] = game_active
	data["PauseState"] = pause_state
	data["Status"] = heads_up
	data["BossID"] = "boss[boss_id].gif"
	return data

/**
 * This is tgui's replacement for Topic(). It handles any user input from the UI.
 */
/datum/computer_file/program/game/proc/ui_act_attack(datum/act/op/A) as num
	var/attackamt = 0 //Spam prevention.
	if(pause_state == FALSE)
		attackamt = rand(2,6) // + rand(0, gamerSkill)
	set_pause_state(TRUE)
	set_heads_up("You attack for [attackamt] damage.")
	play_sfx(computer().loc, SFX_ARCADE_HIT)
	set_boss_hp(boss_hp - attackamt)
	after(src, 1 SECOND, PROC_REF(resolve_player_turn))
	return TRUE

/datum/computer_file/program/game/proc/ui_act_heal(datum/act/op/A) as num
	var/healamt = 0 //More Spam Prevention.
	var/healcost = 0
	if(pause_state == FALSE)
		healamt = rand(6,8) // + rand(0, gamerSkill)
		var/maxPointCost = 3
		healcost = rand(1, maxPointCost)
	set_pause_state(TRUE)
	set_heads_up("You heal for [healamt] damage.")
	play_sfx(computer().loc, SFX_ARCADE_HEAL)
	set_player_hp(player_hp + healamt)
	set_player_mp(player_mp - healcost)
	after(src, 1 SECOND, PROC_REF(resolve_player_turn))
	return TRUE

/datum/computer_file/program/game/proc/ui_act_recharge_power(datum/act/op/A) as num
	var/rechargeamt = 0 //As above.
	if(pause_state == FALSE)
		rechargeamt = rand(4,7) // + rand(0, gamerSkill)
	set_pause_state(TRUE)
	set_heads_up("You regain [rechargeamt] magic power.")
	play_sfx(computer().loc, SFX_ARCADE_MANA)
	set_player_mp(player_mp + rechargeamt)
	after(src, 1 SECOND, PROC_REF(resolve_player_turn))
	return TRUE

/datum/computer_file/program/game/proc/ui_act_dispense_tickets(datum/act/op/A) as num
	var/mob/user = A.actor
	var/obj/item/computer_hardware/nano_printer/printer
	if(computer())
		printer = computer().nano_printer
	if(!printer)
		to_chat(user, span_notice("Hardware error: A printer is required to redeem tickets."))
		return
	if(printer.stored_paper <= 0)
		to_chat(user, span_notice("Hardware error: Printer is out of paper."))
		return
	if(ticket_count < 1)
		return
	computer().visible_message(span_infoplain(span_bold("\The [computer()]") + " prints out paper."))
	new /obj/item/stack/arcadeticket((get_turf(computer())), 1)
	set_ticket_count(ticket_count - 1)
	printer.stored_paper -= 1
	return TRUE

/datum/computer_file/program/game/proc/ui_act_start_game(datum/act/op/A) as null
	set_game_active(TRUE)
	set_boss_hp(45)
	set_player_hp(30)
	set_player_mp(10)
	set_heads_up("You stand before [boss_name]! Prepare for battle!")
	set_program_icon_state("arcade")
	set_boss_id(rand(1,6))
	set_pause_state(FALSE)
