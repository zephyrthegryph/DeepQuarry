#define GAME_PLAYER_ONE 1
#define GAME_PLAYER_TWO 2
#define GAME_OVER 3
#define GAME_OVER_DRAW 4
#define GRID_SIZE 8
#define GAME_FLAG_CHECK_PONE 0x1
#define GAME_FLAG_CHECK_PTWO 0x2
#define GAME_FLAG_CASTLING_USED_PONE 0x4
#define GAME_FLAG_CASTLING_USED_PTWO 0x8

#define GAME_ACTION_NONE 0
#define GAME_ACTION_SELECT 1
#define GAME_ACTION_END_TURN 2

/obj/structure/casino_table/board_game/chess
	name = GAME_CHESS
	desc = "A classic chess game."
	icon_state = "gamble_chess"
	game_ui_type = /datum/board_game/chess

/datum/board_game/chess
	name = GAME_CHESS
	table_icon = "gamble_chess"
	var/mob/player_one
	var/mob/player_two
	var/player_one_time = 0 as num
	var/player_two_time = 0 as num
	var/static/list/default_board = list( //: list(list(null|text))
		list("bR","bN","bB","bQ","bK","bB","bN","bR"),
		list("bP","bP","bP","bP","bP","bP","bP","bP"),
		list(null,null,null,null,null,null,null,null),
		list(null,null,null,null,null,null,null,null),
		list(null,null,null,null,null,null,null,null),
		list(null,null,null,null,null,null,null,null),
		list("wP","wP","wP","wP","wP","wP","wP","wP"),
		list("wR","wN","wB","wQ","wK","wB","wN","wR")
	)
	var/list/current_board = list() /* ALLOW(instance_list): the board list is live per-game state: always filled, so a lazy list saves nothing */ //: list(list(null|text))
	var/list/valid_moves //: list(list(num))
	var/list/selected_figure //: list(num)
	var/list/last_double_pawn_move //: list(num)
	var/game_flags = NONE as num
	var/turn_start_time = 0 as num
	var/winner as text|null

CAPABILITIES(/datum/board_game/chess)
	ref_one(nameof(player_one), /mob)
	ref_one(nameof(player_two), /mob)
	interface("ChessCheckers", state = nameof(GLOB.tgui_board_game_state))
	ui_shape(game_type = schema_text(), player_one = nullable(schema_text()), player_two = nullable(schema_text()), player_one_time = num(), player_two_time = num(), current_board = list_of(list_of(nullable(schema_text()))), selected_figure = list_of(int()), valid_moves = list_of(list_of(int())), game_state = int(), winner = nullable(schema_text()), has_won = bool(), game_flags = int())
	op("be_player_one", ui_act("be_player_one"), then(PROC_REF(ui_act_be_player_one)))
	op("be_player_two", ui_act("be_player_two"), then(PROC_REF(ui_act_be_player_two)))
	op("swap_players", ui_act("swap_players"), then(PROC_REF(ui_act_swap_players)))
	op("clear_game", ui_act("clear_game"), then(PROC_REF(ui_act_clear_game)))
	op("start_game", ui_act("start_game"), then(PROC_REF(ui_act_start_game)))
	op("play_again", ui_act("play_again"), then(PROC_REF(ui_act_play_again)))
	op("play_again_swapped", ui_act("play_again_swapped"), then(PROC_REF(ui_act_play_again_swapped)))
	op("game_action", ui_act("game_action", arg("action", schema_text(64)), arg("data")), then(PROC_REF(ui_act_game_action)))

GLOBAL_LIST_INIT(chess_static_data, list("game_type" = "chess")) //: list(text = text)

/datum/board_game/chess/ui_static_data(datum/act/eval/A)
	return GLOB.chess_static_data

/// /datum/board_game/chess's window data.
/datum/board_game/chess/ui_data(datum/act/eval/A)
	var/mob/user = A.actor
	var/mob/player_one_mob = player_one
	var/mob/player_two_mob = player_two

	return list(
		"player_one" = player_one_mob,
		"player_two" = player_two_mob,
		"player_one_time" = player_one_time + (game_state == GAME_PLAYER_ONE ? world.time - turn_start_time : 0),
		"player_two_time" = player_two_time + (game_state == GAME_PLAYER_TWO ? world.time - turn_start_time : 0),
		"current_board" = current_board,
		"selected_figure" = (selected_figure || list()),
		"valid_moves" = (valid_moves || list()),
		"game_state" = game_state,
		"winner" = winner,
		"has_won" = winner == user.name,
		"game_flags" = game_flags
	)

/datum/board_game/chess/proc/ui_act_be_player_one(datum/act/op/A) as num
	var/mob/user = A.actor
	if(game_state != GAME_SETUP)
		return FALSE
	if(player_one == user)
		rel_clear(src, nameof(player_one))
		return TRUE
	rel_set(src, nameof(player_one), user)
	return TRUE

/datum/board_game/chess/proc/ui_act_be_player_two(datum/act/op/A) as num
	var/mob/user = A.actor
	if(game_state != GAME_SETUP)
		return FALSE
	if(player_two == user)
		rel_clear(src, nameof(player_two))
		return TRUE
	rel_set(src, nameof(player_two), user)
	return TRUE

/datum/board_game/chess/proc/ui_act_swap_players(datum/act/op/A) as num
	if(game_state != GAME_SETUP)
		return FALSE
	if(!player_one || !player_two)
		return FALSE
	var/mob/temp_player = player_one
	rel_set(src, nameof(player_one), player_two)
	rel_set(src, nameof(player_two), temp_player)

/datum/board_game/chess/proc/ui_act_clear_game(datum/act/op/A) as num
	if(game_state == GAME_SETUP)
		return FALSE
	reset(TRUE)
	return TRUE

/datum/board_game/chess/proc/ui_act_start_game(datum/act/op/A) as num
	if(game_state != GAME_SETUP)
		return FALSE
	if(!player_one || !player_two)
		return FALSE
	set_current_board(get_defaultboard())
	set_game_state(GAME_PLAYER_ONE)
	STAMP(src, turn_start_time, CLOCK_WORLD)
	return TRUE

/datum/board_game/chess/proc/ui_act_play_again(datum/act/op/A) as num
	if(game_state < GAME_OVER)
		return FALSE
	if(!player_one || !player_two)
		return FALSE
	reset()
	STAMP(src, turn_start_time, CLOCK_WORLD)
	return TRUE

/datum/board_game/chess/proc/ui_act_play_again_swapped(datum/act/op/A) as num
	if(game_state < GAME_OVER)
		return FALSE
	if(!player_one || !player_two)
		return FALSE
	reset()
	var/mob/temp_player = player_one
	rel_set(src, nameof(player_one), player_two)
	rel_set(src, nameof(player_two), temp_player)
	STAMP(src, turn_start_time, CLOCK_WORLD)
	return TRUE

/datum/board_game/chess/proc/ui_act_game_action(datum/act/op/A, action_arg as text, data /*: json */) as num
	var/mob/user = A.actor
	if(!isnull(data) && !islist(data))
		return FALSE
	if(user == player_one && game_state == GAME_PLAYER_ONE)
		var/game_action = game_subaction(action_arg, data, user, "w")
		if(game_action)
			if(game_state < GAME_OVER && game_action == GAME_ACTION_END_TURN)
				set_game_state(GAME_PLAYER_TWO)
				STAMP(src, turn_start_time, CLOCK_WORLD)
			return TRUE
	if(user == player_two && game_state == GAME_PLAYER_TWO)
		var/game_action = game_subaction(action_arg, data, user, "b")
		if(game_action)
			if(game_state < GAME_OVER && game_action == GAME_ACTION_END_TURN)
				set_game_state(GAME_PLAYER_ONE)
				STAMP(src, turn_start_time, CLOCK_WORLD)
			return TRUE
	return FALSE

/datum/board_game/chess/proc/reset(full as num) as null
	set_winner(null)
	set_player_one_time(0)
	set_player_two_time(0)
	clear_selected_figure()
	clear_valid_moves()
	LAZYCLEARLIST(last_double_pawn_move)
	set_game_flags(NONE)
	if(full)
		clear_current_board()
		set_game_state(GAME_SETUP)
		rel_clear(src, nameof(player_one))
		rel_clear(src, nameof(player_two))
	else
		set_current_board(get_defaultboard())
		set_game_state(GAME_PLAYER_ONE)

/datum/board_game/chess/proc/game_select_figure(mob/user, list/params /*: list(text = json) */, extra as text) as num
	var/list/validated_data = validate_coords(params["loc_x"], params["loc_y"])
	if(!validated_data)
		return GAME_ACTION_NONE

	var/piece = current_board[validated_data[2]][validated_data[1]]
	if(!piece)
		return GAME_ACTION_NONE

	if(piece[1] != extra)
		return GAME_ACTION_NONE

	set_selected_figure(validated_data)
	update_valid_moves()
	return GAME_ACTION_SELECT

/datum/board_game/chess/proc/game_move_figure(mob/user, list/params /*: list(text = json) */, extra as text) as num
	var/list/coords = validate_coords(params["loc_x"], params["loc_y"])
	if(!coords || !selected_figure)
		return GAME_ACTION_NONE

	var/from_x = LAZYACCESS(selected_figure, 1)
	var/from_y = LAZYACCESS(selected_figure, 2)
	var/to_x = coords[1]
	var/to_y = coords[2]

	if(!valid_move(to_x, to_y))
		return GAME_ACTION_NONE

	var/moving_piece = current_board[from_y][from_x]
	var/target_piece = current_board[to_y][to_x]

	var/turn_duration = world.time - turn_start_time
	if(game_state == GAME_PLAYER_ONE)
		set_player_one_time(player_one_time + turn_duration)
	else if(game_state == GAME_PLAYER_TWO)
		set_player_two_time(player_two_time + turn_duration)

	if(moving_piece[2] == "K" && abs(to_x - from_x) == 2)
		if(!handle_castling(extra, from_x, from_y, to_x, to_y))
			return GAME_ACTION_NONE
		do_castling(extra, from_x, from_y, to_x, to_y)

	if(moving_piece[2] == "P" && abs(to_x - from_x) == 1 && !target_piece)
		if(can_en_passant(from_x, from_y, to_x, to_y))
			current_board[from_y][to_x] = null

	if(!(moving_piece[2] == "K" && abs(to_x - from_x) == 2))
		current_board[to_y][to_x] = moving_piece
		current_board[from_y][from_x] = null

	if(moving_piece[2] == "P" && abs(to_y - from_y) == 2)
		last_double_pawn_move = list(to_x, to_y, moving_piece[1])
	else
		LAZYCLEARLIST(last_double_pawn_move)

	if(moving_piece[2] == "P")
		if((moving_piece[1] == "w" && to_y == 1) || (moving_piece[1] == "b" && to_y == GRID_SIZE))
			var/promotion = params["promotion_choice"]
			if(!(promotion in list("Q", "R", "B", "N")))
				promotion = "Q"
			current_board[to_y][to_x] = moving_piece[1] + promotion

	clear_selected_figure()
	update_valid_moves()
	validate_victory(extra)

	return GAME_ACTION_END_TURN

/datum/board_game/chess/proc/valid_move(to_x /*: num */, to_y /*: num */) as num
	for(var/list/move /*: list(num) */ in valid_moves)
		if(move[1] == to_x && move[2] == to_y)
			return TRUE
	return FALSE

/datum/board_game/chess/proc/handle_castling(active_color /*: text */, from_x as num, from_y as num, to_x as num, to_y as num) as num
	if(active_color == "w" && (game_flags & (GAME_FLAG_CASTLING_USED_PONE|GAME_FLAG_CHECK_PONE)))
		return FALSE
	if(active_color == "b" && (game_flags & (GAME_FLAG_CASTLING_USED_PTWO|GAME_FLAG_CHECK_PTWO)))
		return FALSE

	var/king = current_board[from_y][from_x]

	if(king != "wK" && king != "bK")
		return FALSE

	if(abs(to_x - from_x) != 2)
		return FALSE

	var/row = from_y
	var/rook_x
	var/rook
	var/col_start
	var/col_end

	if(to_x > from_x)
		rook_x = GRID_SIZE
		rook = current_board[row][rook_x]
		if(rook != "wR" && rook != "bR")
			return FALSE
		col_start = from_x + 1
		col_end = to_x
	else
		rook_x = 1
		rook = current_board[row][rook_x]
		if(rook != "wR" && rook != "bR")
			return FALSE
		col_start = to_x
		col_end = from_x - 1

	for(var/c = col_start to col_end)
		if(current_board[row][c] != null && c != from_x)
			return FALSE

	var/opponent_color = active_color == "w" ? "b" : "w"
	if(!opponent_color)
		return FALSE

	if(square_under_attack(opponent_color, from_x, from_y))
		return FALSE

	var/step = (to_x > from_x ? 1 : -1)
	var/x = from_x
	while(x != to_x + step)
		if(x != from_x && x != to_x && square_under_attack(opponent_color, x, row))
			return FALSE
		x += step
	return TRUE

/datum/board_game/chess/proc/do_castling(active_color as text, from_x /*: num */, from_y /*: num */, to_x as num, to_y /*: num */) as num
	var/row = from_y
	var/king = current_board[from_y][from_x]
	var/rook_x
	var/rook
	var/rook_target_x

	if(to_x > from_x)
		rook_x = GRID_SIZE
		rook = current_board[row][rook_x]
		rook_target_x = to_x - 1
	else
		rook_x = 1
		rook = current_board[row][rook_x]
		rook_target_x = to_x + 1

	current_board[row][to_x] = king
	current_board[row][from_x] = null

	current_board[row][rook_target_x] = rook
	current_board[row][rook_x] = null

	if(active_color == "w")
		set_game_flags(game_flags | GAME_FLAG_CASTLING_USED_PONE)
	else
		set_game_flags(game_flags | GAME_FLAG_CASTLING_USED_PTWO)

	return TRUE

/datum/board_game/chess/proc/update_valid_moves() as null
	clear_valid_moves()
	if(length(selected_figure))
		var/x = LAZYACCESS(selected_figure, 1)
		var/y = LAZYACCESS(selected_figure, 2)
		set_valid_moves(generate_valid_moves(x, y))

/datum/board_game/chess/proc/square_under_attack(opponent_color as text, x as num, y as num) as num
	for(var/row = 1; row <= GRID_SIZE; row++)
		for(var/col = 1; col <= GRID_SIZE; col++)
			var/piece = current_board[row][col]
			if(!piece)
				continue

			if(piece[1] != opponent_color)
				continue

			var/dx = x - col
			var/dy = y - row

			switch(piece[2])
				if("P")
					var/dir = (piece[1] == "w" ? -1 : 1)
					if(dy == dir && abs(dx) == 1)
						return TRUE
				if("N")
					if(abs(dx) == 2 && abs(dy) == 1 || abs(dx) == 1 && abs(dy) == 2)
						return TRUE
				if("B")
					if(abs(dx) == abs(dy) && path_clear(col, row, x, y))
						return TRUE
				if("R")
					if((dx == 0 || dy == 0) && path_clear(col, row, x, y))
						return TRUE
				if("Q")
					if((dx == 0 || dy == 0 || abs(dx) == abs(dy)) && path_clear(col, row, x, y))
						return TRUE
				if("K")
					if(abs(dx) <= 1 && abs(dy) <= 1)
						return TRUE
	return FALSE

/datum/board_game/chess/proc/path_clear(from_x as num, from_y as num, to_x as num, to_y as num) as num
	var/dx = to_x - from_x
	var/dy = to_y - from_y
	var/step_x = dx == 0 ? 0 : (dx / abs(dx))
	var/step_y = dy == 0 ? 0 : (dy / abs(dy))
	var/x = from_x + step_x
	var/y = from_y + step_y

	while(x != to_x || y != to_y)
		if(!field_check(x, y))
			return FALSE
		if(current_board[y][x] != null)
			return FALSE
		x += step_x
		y += step_y

	return TRUE

/datum/board_game/chess/proc/validate_victory(active_color as text) as null
	var/opponent_color = active_color == "w" ? "b" : "w"

	var/king_pos = locate_king(opponent_color)
	if(!king_pos)
		var/mob/winning_player = (active_color == "w" ? player_two : player_one)
		set_winner(winning_player?.name)
		set_game_state(GAME_OVER)
		return

	var/in_check = square_under_attack(active_color, king_pos[1], king_pos[2])

	if(in_check)
		set_game_flags(game_flags | ((opponent_color == "w" ? GAME_FLAG_CHECK_PONE : GAME_FLAG_CHECK_PTWO)))
	else
		set_game_flags(game_flags & (~(opponent_color == "w" ? GAME_FLAG_CHECK_PONE : GAME_FLAG_CHECK_PTWO)))

	var/no_moves = TRUE
	for(var/row = 1 to GRID_SIZE)
		for(var/col = 1 to GRID_SIZE)
			var/piece = current_board[row][col]
			if(!piece)
				continue
			if(piece[1] != opponent_color)
				continue
			var/list/moves = generate_valid_moves(col, row)
			if(length(moves) > 0)
				no_moves = FALSE

	if(in_check && no_moves)
		var/mob/winning_player = active_color == "w" ? player_one : player_two
		set_winner(winning_player?.name)
		set_game_state(GAME_OVER)
		return
	if(!in_check && no_moves)
		set_winner(null)
		set_game_state(GAME_OVER_DRAW)

/datum/board_game/chess/proc/locate_king(color as text) as /list /*returns: list(num)*/
	var/king_symbol = color + "K"
	for(var/row = 1 to GRID_SIZE)
		for(var/col = 1 to GRID_SIZE)
			if(current_board[row][col] == king_symbol)
				return list(col, row)
	return null

/datum/board_game/chess/proc/generate_valid_moves(x as num, y as num) as /list /*returns: list(tuple(num, num))*/
	var/piece = current_board[y][x]
	var/list/moves = list()
	if(!piece)
		return moves

	for(var/row = 1 to GRID_SIZE)
		for(var/col = 1 to GRID_SIZE)
			if(row == y && col == x)
				continue
			if(can_move_piece(x, y, col, row))
				UNTYPED_LIST_ADD(moves, list(col, row))
	return moves

/datum/board_game/chess/proc/can_move_piece(from_x as num, from_y as num, to_x as num, to_y as num) as num
	var/piece = current_board[from_y][from_x]
	if(!piece)
		return FALSE

	var/dx = to_x - from_x
	var/dy = to_y - from_y
	var/abs_dx = abs(dx)
	var/abs_dy = abs(dy)

	if(dx == 0 && dy == 0)
		return FALSE

	var/color = piece[1]
	var/target = current_board[to_y][to_x]
	if(target && target[1] == color)
		return FALSE

	var/can_move = FALSE

	switch(piece[2])
		if("P")
			var/dir = (color == "w" ? -1 : 1)
			if(dx == 0 && dy == dir && !target)
				can_move = TRUE
			else if(dx == 0 && dy == 2*dir && !target && current_board[from_y + dir][from_x] == null && ((color == "w" && from_y == 7) || (color == "b" && from_y == 2)))
				can_move = TRUE
			else if(abs_dx == 1 && dy == dir && target)
				can_move = TRUE
			else if(abs_dx == 1 && dy == dir && !target && length(last_double_pawn_move))
				if(LAZYACCESS(last_double_pawn_move, 1) == to_x && LAZYACCESS(last_double_pawn_move, 2) == from_y && LAZYACCESS(last_double_pawn_move, 3) == (color == "w" ? "b" : "w"))
					can_move = TRUE
		if("N")
			if((abs_dx == 2 && abs_dy == 1) || (abs_dx == 1 && abs_dy == 2))
				can_move = TRUE
		if("B")
			if(abs_dx == abs_dy && path_clear(from_x, from_y, to_x, to_y))
				can_move = TRUE
		if("R")
			if((dx == 0 || dy == 0) && path_clear(from_x, from_y, to_x, to_y))
				can_move = TRUE
		if("Q")
			if((dx == 0 || dy == 0 || abs_dx == abs_dy) && path_clear(from_x, from_y, to_x, to_y))
				can_move = TRUE
		if("K")
			if(abs_dx <= 1 && abs_dy <= 1)
				can_move = TRUE
			else if(abs_dx == 2 && dy == 0)
				can_move = handle_castling(color, from_x, from_y, to_x, to_y)

	if(!can_move)
		return FALSE

	var/orig_piece = current_board[to_y][to_x]
	current_board[to_y][to_x] = piece
	current_board[from_y][from_x] = null

	var/king_pos = locate_king(color)
	if(!king_pos)
		current_board[from_y][from_x] = piece
		current_board[to_y][to_x] = orig_piece
		return FALSE

	var/in_check = square_under_attack(color == "w" ? "b" : "w", king_pos[1], king_pos[2])

	current_board[from_y][from_x] = piece
	current_board[to_y][to_x] = orig_piece

	return !in_check

/datum/board_game/chess/proc/can_en_passant(from_x /*: num */, from_y /*: num */, to_x /*: num */, to_y /*: num */) as num
	if(!last_double_pawn_move)
		return FALSE
	return LAZYACCESS(last_double_pawn_move, 1) == to_x && LAZYACCESS(last_double_pawn_move, 2) == from_y && LAZYACCESS(last_double_pawn_move, 3) == (current_board[from_y][from_x][1] == "w" ? "b" : "w")

/datum/board_game/chess/proc/field_check(new_x_location /*: num */, new_y_location /*: num */) as num
	if(new_x_location < 1 || new_x_location > GRID_SIZE)
		return FALSE
	if(new_y_location < 1 || new_y_location > GRID_SIZE)
		return FALSE
	return TRUE

/datum/board_game/chess/proc/validate_coords(x_loc /*: json */, y_loc /*: json */) as /list /*returns: list(json)*/

	if(!isnum(x_loc) || !isnum(y_loc))
		return null

	if(!field_check(x_loc, y_loc))
		return null

	return list(x_loc, y_loc)

/datum/board_game/chess/proc/get_defaultboard() as /list /*returns: list(list(text|null))*/
	var/list/deep_copy = list()
	for(var/list/row /*: list(null|text) */ in default_board)
		UNTYPED_LIST_ADD(deep_copy, row.Copy())
	return deep_copy

#undef GAME_PLAYER_ONE
#undef GAME_PLAYER_TWO
#undef GAME_OVER
#undef GAME_OVER_DRAW
#undef GRID_SIZE
#undef GAME_FLAG_CHECK_PONE
#undef GAME_FLAG_CHECK_PTWO
#undef GAME_FLAG_CASTLING_USED_PONE
#undef GAME_FLAG_CASTLING_USED_PTWO

#undef GAME_ACTION_NONE
#undef GAME_ACTION_SELECT
#undef GAME_ACTION_END_TURN

/// /datum/board_game/chess's "game" sub-actions (a nested message its window op routes): each one's arguments go through their schemas first.
/datum/board_game/chess/game_subaction(action as text, list/data /*: list(text = json) */, mob/user, extra as text)
	switch(action)
		if("select_figure")
			var/list/typed /*: list(text = null|num) */ = payload_args(src, data, list("loc_x" = num(), "loc_y" = num()))
			return typed ? game_select_figure(user, typed, extra) : FALSE
		if("move_figure")
			var/list/typed /*: list(text = null|num) */ = payload_args(src, data, list("loc_x" = num(), "loc_y" = num(), "promotion_choice" = num()))
			return typed ? game_move_figure(user, typed, extra) : FALSE
	return ..()
