/obj/structure/casino_table/board_game
	name = "board game table"
	desc = "A collection of various board games."
	icon_state = "gamble_preview"
	var/datum/board_game/game_ui
	/// The type game_ui starts as (owns_one(starts = nameof(game_ui_type))).
	var/game_ui_type = null //: path /datum/board_game|null
	var/static/list/possible_games = list( //: list(text = path)
		GAME_SWEEPER = /datum/board_game/vore_sweeper,
		GAME_FOUR_ROW = /datum/board_game/four_row,
		GAME_SPACE_BATTLE = /datum/board_game/space_battle,
		GAME_RGP_DICE = /datum/board_game/rpg_dice,
		GAME_CHESS = /datum/board_game/chess,
		GAME_CHECKERS = /datum/board_game/checkers,
		GAME_NINE_MENS_MORRIS = /datum/board_game/nine_mens,
		GAME_TIC_TAC_TOE = /datum/board_game/four_row/tic_tac_toe
	)

CAPABILITIES(/obj/structure/casino_table/board_game)
	owns_one(nameof(game_ui), /datum/board_game, starts = nameof(game_ui_type))
	op("hand", hand(), label("Use"), asks(/datum/prompt/choice, fields = list("question" = "Pick the game to play", "title" = "Choose Game", "choices" = nameof(possible_games), "timeout" = 0), step = "k42", when_proc = PROC_REF(hand_picks_game)), then(PROC_REF(interaction_hand)))
	op("alt", hand(), ungated(), gesture(GESTURE_ALT), label("Alternate use"), asks(/datum/prompt/choice, fields = list("question" = "Pick the game to play", "title" = "Choose Game", "choices" = nameof(possible_games), "timeout" = 0), step = "k42", when_proc = PROC_REF(alt_picks_game)), then(PROC_REF(interaction_alt)))


/// Old attack_hand.
/obj/structure/casino_table/board_game/proc/interaction_hand(datum/act/op/A) as num
	var/mob/user = A.actor
	if(isliving(user))
		if(!game_ui)
			pick_game(user, A.step_value("k42"))
		if(game_ui)
			game_ui.tgui_interact(user)
	return TRUE

/// Old click_alt.
/obj/structure/casino_table/board_game/proc/interaction_alt(datum/act/op/A) as num
	var/mob/user = A.actor
	pick_game(user, A.step_value("k42"))
	return TRUE

/// Question gate of the hand use: a living user at a table with no game is asked which to play (while the table is in setup).
/obj/structure/casino_table/board_game/proc/hand_picks_game(datum/act/op/A) as num
	return isliving(A.actor) && !game_ui && game_ui?.game_state == GAME_SETUP

/// Question gate of the alternate use: a table in setup is asked which game to play.
/obj/structure/casino_table/board_game/proc/alt_picks_game(datum/act/op/A) as num
	return game_ui?.game_state == GAME_SETUP

/// Starts the game the user picked (a key of possible_games), while the table is in setup.
/obj/structure/casino_table/board_game/proc/pick_game(mob/user, new_game) as null
	if(game_ui?.game_state != GAME_SETUP)
		return
	if(isnull(new_game))
		return
	if(!new_game)
		return
	new_game = possible_games[new_game]
	if(game_ui)
		rel_clear(src, nameof(game_ui))
	rel_set(src, nameof(game_ui), new new_game(src))
	set_icon_state(game_ui.table_icon)

/datum/board_game
	var/name as text|null
	var/tmp/atom/parent
	var/game_state = GAME_SETUP as num
	var/table_icon = "gamble_preview" as text

CAPABILITIES(/datum/board_game)
	ref_one(nameof(parent), /obj/structure/casino_table/board_game)
	op("invite_player", ui_act("invite_player"), asks(/datum/prompt/choice, fields = list("question" = "Invite a nearby player to the game.", "title" = "Invite Player", "choices" = computed(PROC_REF(invitable_players)), "timeout" = 0), step = "k83"), then(PROC_REF(ui_act_invite_player)))

/datum/board_game/New(atom/holder)
	. = ..()
	rel_set(src, nameof(parent), holder)

/datum/board_game/tgui_host(mob/user)
	return parent()

/datum/board_game/proc/ui_act_invite_player(datum/act/op/A) as num
	var/mob/living/new_player = A.step_value("k83")
	if(!istype(new_player))
		return FALSE
	tgui_interact(new_player)
	return TRUE

/// The players the inviter can see (or holds in a belly), offered by the invite question.
/datum/board_game/proc/invitable_players(datum/act/op/A) as /list /*returns: list(/mob/living)*/
	var/mob/user = A.actor
	var/list/possible_mobs /*: list(/mob/living) */ = user.living_mobs_in_view(1, TRUE, TRUE)
	for(var/obj/belly/our_belly in user.vore_organs)
		for(var/mob/living/prey in contents_of(our_belly))
			if(prey.client)
				possible_mobs += prey
	return possible_mobs

/// The game's sub-actions (a move and its data, sent inside "game_action"): each game routes its own; null for one it has not.
/datum/board_game/proc/game_subaction(action as text, list/data /*: list(text = json) */, mob/user, extra as text) as num
	return null

/// The setup sub-actions (sent inside "setup_action"), routed the same way.
/datum/board_game/proc/setup_subaction(action as text, list/data /*: list(text = json) */, mob/user, extra /*: json */) as num
	return null

/// The table this game sits on (a relation view: null once it is deleted).
/datum/board_game/proc/parent() as /atom
	return parent
