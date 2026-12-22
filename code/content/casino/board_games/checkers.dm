#define GAME_PLAYER_ONE 1
#define GAME_PLAYER_TWO 2
#define GAME_OVER 3
#define GAME_OVER_DRAW 4
#define GRID_SIZE 8

#define GAME_ACTION_NONE 0
#define GAME_ACTION_SELECT 1
#define GAME_ACTION_END_TURN 2

/obj/structure/casino_table/board_game/checkers
	name = GAME_CHECKERS
	desc = "A classic checkers game."
	icon_state = "gamble_chess"
	game_ui_type = /datum/board_game/checkers

/datum/board_game/checkers
	name = GAME_CHECKERS
	table_icon = "gamble_chess"
	var/mob/player_one
	var/mob/player_two
	var/player_one_time = 0 as num
	var/player_two_time = 0 as num
	var/static/list/default_board = list( //: list(list(null|text))
		list(null, "bM", null, "bM", null, "bM", null, "bM"),
		list("bM", null, "bM", null, "bM", null, "bM", null),
		list(null, "bM", null, "bM", null, "bM", null, "bM"),
		list(null, null, null, null, null, null, null, null),
		list(null, null, null, null, null, null, null, null),
		list("wM", null, "wM", null, "wM", null, "wM", null),
		list(null, "wM", null, "wM", null, "wM", null, "wM"),
		list("wM", null, "wM", null, "wM", null, "wM", null)
	)
	var/list/current_board = list() /* ALLOW(instance_list): the board list is live per-game state: always filled, so a lazy list saves nothing */ //: list(list(null|text))
	var/list/valid_moves //: list(list(num))
	var/list/selected_figure //: list(num)
	var/list/possible_jumps //: list(list(num))
	var/turn_start_time = 0 as num
	var/winner as text|null

CAPABILITIES(/datum/board_game/checkers)
	ref_one(nameof(player_one), /mob)
	ref_one(nameof(player_two), /mob)
	interface("ChessCheckers", state = nameof(GLOB.tgui_board_game_state))
	ui_shape(game_type = schema_text(), player_one = nullable(schema_text()), player_two = nullable(schema_text()), player_one_time = num(), player_two_time = num(), current_board = list_of(list_of(nullable(schema_text()))), selected_figure = list_of(int()), valid_moves = list_of(list_of(int())), game_state = int(), winner = nullable(schema_text()), has_won = bool(), possible_jumps = list_of(list_of(int())))
	op("be_player_one", ui_act("be_player_one"), then(PROC_REF(ui_act_be_player_one)))
	op("be_player_two", ui_act("be_player_two"), then(PROC_REF(ui_act_be_player_two)))
	op("swap_players", ui_act("swap_players"), then(PROC_REF(ui_act_swap_players)))
	op("clear_game", ui_act("clear_game"), then(PROC_REF(ui_act_clear_game)))
	op("start_game", ui_act("start_game"), then(PROC_REF(ui_act_start_game)))
	op("play_again", ui_act("play_again"), then(PROC_REF(ui_act_play_again)))
	op("play_again_swapped", ui_act("play_again_swapped"), then(PROC_REF(ui_act_play_again_swapped)))
	op("game_action", ui_act("game_action", arg("action", schema_text(64)), arg("data")), then(PROC_REF(ui_act_game_action)))

GLOBAL_LIST_INIT(checkers_static_data, list("game_type" = "checkers")) //: list(text = text)

/datum/board_game/checkers/ui_static_data(datum/act/eval/A)
	return GLOB.checkers_static_data

/// /datum/board_game/checkers's window data.
/datum/board_game/checkers/ui_data(datum/act/eval/A)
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
		"possible_jumps" = (possible_jumps || list())
	)

/datum/board_game/checkers/proc/ui_act_be_player_one(datum/act/op/A) as num
	var/mob/user = A.actor
	if(game_state != GAME_SETUP)
		return FALSE
	if(player_one == user)
		rel_clear(src, nameof(player_one))
		return TRUE
	rel_set(src, nameof(player_one), user)
	return TRUE

/datum/board_game/checkers/proc/ui_act_be_player_two(datum/act/op/A) as num
	var/mob/user = A.actor
	if(game_state != GAME_SETUP)
		return FALSE
	if(player_two == user)
		rel_clear(src, nameof(player_two))
		return TRUE
	rel_set(src, nameof(player_two), user)
	return TRUE

/datum/board_game/checkers/proc/ui_act_swap_players(datum/act/op/A) as num
	if(game_state != GAME_SETUP)
		return FALSE
	if(!player_one || !player_two)
		return FALSE
	var/mob/temp_player = player_one
	rel_set(src, nameof(player_one), player_two)
	rel_set(src, nameof(player_two), temp_player)

/datum/board_game/checkers/proc/ui_act_clear_game(datum/act/op/A) as num
	if(game_state == GAME_SETUP)
		return FALSE
	reset(TRUE)
	return TRUE

/datum/board_game/checkers/proc/ui_act_start_game(datum/act/op/A) as num
	if(game_state != GAME_SETUP)
		return FALSE
	if(!player_one || !player_two)
		return FALSE
	set_current_board(get_defaultboard())
	set_game_state(GAME_PLAYER_ONE)
	STAMP(src, turn_start_time, CLOCK_WORLD)
	return TRUE

/datum/board_game/checkers/proc/ui_act_play_again(datum/act/op/A) as num
	if(game_state < GAME_OVER)
		return FALSE
	if(!player_one || !player_two)
		return FALSE
	reset()
	STAMP(src, turn_start_time, CLOCK_WORLD)
	return TRUE

/datum/board_game/checkers/proc/ui_act_play_again_swapped(datum/act/op/A) as num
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

/datum/board_game/checkers/proc/ui_act_game_action(datum/act/op/A, action_arg as text, data /*: json */) as num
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

/datum/board_game/checkers/proc/reset(full as num) as null
	set_winner(null)
	set_player_one_time(0)
	set_player_two_time(0)
	clear_selected_figure()
	clear_valid_moves()
	if(full)
		clear_current_board()
		set_game_state(GAME_SETUP)
		rel_clear(src, nameof(player_one))
		rel_clear(src, nameof(player_two))
	else
		set_current_board(get_defaultboard())
		set_game_state(GAME_PLAYER_ONE)

/datum/board_game/checkers/proc/game_select_figure(mob/user, list/params /*: list(text = json) */, extra as text) as num
	var/list/validated_data = validate_coords(params["loc_x"], params["loc_y"])
	if (!validated_data)
		return GAME_ACTION_NONE

	var/piece = current_board[validated_data[2]][validated_data[1]]
	if(!piece || piece[1] != extra)
		return GAME_ACTION_NONE

	if(has_available_jumps(extra))
		var/list/jumps = generate_valid_moves(validated_data[1], validated_data[2], TRUE)
		if (length(jumps) == 0)
			return GAME_ACTION_NONE

	set_selected_figure(validated_data)
	update_valid_moves()
	return GAME_ACTION_SELECT

/datum/board_game/checkers/proc/game_move_figure(mob/user, list/params /*: list(text = json) */, extra as text) as num
	var/list/coords = validate_coords(params["loc_x"], params["loc_y"])
	if(!coords || !selected_figure)
		return GAME_ACTION_NONE

	var/to_x = coords[1]
	var/to_y = coords[2]

	if(!valid_move(to_x, to_y))
		return GAME_ACTION_NONE

	var/from_x = LAZYACCESS(selected_figure, 1)
	var/from_y = LAZYACCESS(selected_figure, 2)
	var/moving_piece = current_board[from_y][from_x]

	if(moving_piece[2] == "M" && ((moving_piece[1] == "w" && to_y == 1) || (moving_piece[1] == "b" && to_y == GRID_SIZE)))
		moving_piece = moving_piece[1] + "K"

	current_board[to_y][to_x] = moving_piece
	current_board[from_y][from_x] = null

	var/did_jump = FALSE
	if(abs(to_x - from_x) >= 2 && abs(to_y - from_y) >= 2)
		var/step_x = (to_x - from_x) / abs(to_x - from_x)
		var/step_y = (to_y - from_y) / abs(to_y - from_y)
		var/x = from_x + step_x
		var/y = from_y + step_y

		while(x != to_x && y != to_y)
			var/p = current_board[y][x]
			if(p && p[1] != moving_piece[1])
				current_board[y][x] = null
				did_jump = TRUE
				break
			x += step_x
			y += step_y

		if(did_jump && piece_can_jump_again(to_x, to_y))
			set_selected_figure(list(to_x, to_y))
			update_valid_moves()
			validate_victory(extra)
			set_possible_jumps(get_mandatory_jumps(extra))
			return GAME_ACTION_SELECT

	var/turn_duration = world.time - turn_start_time
	if(game_state == GAME_PLAYER_ONE)
		set_player_one_time(player_one_time + turn_duration)
	else if(game_state == GAME_PLAYER_TWO)
		set_player_two_time(player_two_time + turn_duration)

	clear_selected_figure()
	update_valid_moves()
	validate_victory(extra)
	if(game_state != GAME_OVER)
		set_possible_jumps(get_mandatory_jumps(extra == "w" ? "b" : "w"))
	else
		clear_possible_jumps()
	return GAME_ACTION_END_TURN

/datum/board_game/checkers/proc/get_mandatory_jumps(active_color as text) as /list /*returns: list(tuple(num, num))*/
	var/list/jumping_pieces = list()
	if(!has_available_jumps(active_color))
		return jumping_pieces

	for(var/row = 1 to GRID_SIZE)
		for(var/col = 1 to GRID_SIZE)
			var/piece = current_board[row][col]
			if(piece && piece[1] == active_color)
				var/list/jumps = generate_valid_moves(col, row, TRUE)
				if(length(jumps) > 0)
					UNTYPED_LIST_ADD(jumping_pieces, list(col, row))
	return jumping_pieces

/datum/board_game/checkers/proc/update_valid_moves() as null
	clear_valid_moves()
	if(length(selected_figure))
		var/x = LAZYACCESS(selected_figure, 1)
		var/y = LAZYACCESS(selected_figure, 2)
		set_valid_moves(generate_valid_moves(x, y))

/datum/board_game/checkers/proc/piece_can_jump_again(x as num, y as num) as num
	var/piece = current_board[y][x]
	if(!piece)
		return FALSE

	for(var/list/move in generate_valid_moves(x, y, TRUE))
		if(abs(move[1] - x) >= 2 && abs(move[2] - y) >= 2)
			return TRUE
	return FALSE

/datum/board_game/checkers/proc/valid_move(to_x /*: num */, to_y /*: num */) as num
	for(var/list/move /*: list(num) */ in valid_moves)
		if(move[1] == to_x && move[2] == to_y)
			return TRUE
	return FALSE

/datum/board_game/checkers/proc/validate_victory(active_color as text) as null
	var/opponent_color = active_color == "w" ? "b" : "w"
	var/any_opponent_pieces = FALSE
	var/opponent_has_moves = FALSE

	var/opponent_has_jumps = has_available_jumps(opponent_color)

	for(var/row = 1 to GRID_SIZE)
		for(var/col = 1 to GRID_SIZE)
			var/piece = current_board[row][col]
			if(piece && piece[1] == opponent_color)
				any_opponent_pieces = TRUE

				var/list/moves
				if(opponent_has_jumps)
					moves = generate_valid_moves(col, row, TRUE)
				else
					moves = generate_valid_moves(col, row)

				if(length(moves) > 0)
					opponent_has_moves = TRUE
					break
		if(opponent_has_moves)
			break

	if(!any_opponent_pieces)
		var/mob/player_one_mob = player_one
		var/mob/player_two_mob = player_two
		set_winner(active_color == "w" ? player_one_mob?.name : player_two_mob?.name)
		set_game_state(GAME_OVER)
		return

	if(!opponent_has_moves)
		if(any_opponent_pieces)
			set_winner(null)
			set_game_state(GAME_OVER_DRAW)
			return

		var/mob/player_one_mob = player_one
		var/mob/player_two_mob = player_two
		set_winner(active_color == "w" ? player_one_mob?.name : player_two_mob?.name)
		set_game_state(GAME_OVER)

/datum/board_game/checkers/proc/generate_valid_moves(x as num, y as num, jump_only as num) as /list /*returns: list(tuple(num, num))*/
	var/piece = current_board[y][x]
	var/list/moves = list()

	if (!piece)
		return moves

	var/directions = list()

	switch(piece[2])
		if("M")
			if(piece[1] == "w")
				directions = list(list(1, -1), list(-1, -1))
			else
				directions = list(list(1, 1), list(-1, 1))
		if("K")
			directions = list(list(1, 1), list(-1, 1), list(1, -1), list(-1, -1))

	var/list/jump_moves = list()
	add_jumps(directions, x, y, jump_moves)

	if(length(jump_moves) || jump_only)
		return jump_moves

	switch(piece[2])
		if("M")
			for(var/list/direction in directions)
				var/new_x = x + direction[1]
				var/new_y = y + direction[2]
				if(field_check(new_x, new_y) && current_board[new_y][new_x] == null)
					UNTYPED_LIST_ADD(moves, list(new_x, new_y))
		if("K")
			for(var/list/direction in directions)
				var/step = 1
				while(TRUE)
					var/new_x = x + direction[1] * step
					var/new_y = y + direction[2] * step
					if(!field_check(new_x, new_y))
						break
					if(current_board[new_y][new_x])
						break
					UNTYPED_LIST_ADD(moves, list(new_x, new_y))
					step += 1
	return moves

/datum/board_game/checkers/proc/has_available_jumps(active_color as text) as num
	for (var/row = 1 to GRID_SIZE)
		for (var/col = 1 to GRID_SIZE)
			var/piece = current_board[row][col]
			if (piece && piece[1] == active_color)
				var/list/jumps = generate_valid_moves(col, row, TRUE)
				if (length(jumps) > 0)
					return TRUE
	return FALSE

/datum/board_game/checkers/proc/already_visited(x /*: num */, y /*: num */, list/visited_list) as num
	for(var/list/coord in visited_list)
		if(coord[1] == x && coord[2] == y)
			return TRUE
	return FALSE

/datum/board_game/checkers/proc/add_jumps(list/directions /*: list(num) */, start_x as num, start_y as num, list/jump_moves, list/visited = list()) as null
	var/piece = current_board[start_y][start_x]
	if(!piece)
		return

	for(var/list/direction in directions)
		switch(piece[2])
			if("M")
				var/tx = start_x + direction[1] * 2
				var/ty = start_y + direction[2] * 2

				if(!field_check(tx, ty) || already_visited(tx, ty, visited))
					continue

				if(can_jump_piece(start_x, start_y, tx, ty))
					var/list/new_visited = visited.Copy()
					UNTYPED_LIST_ADD(new_visited, list(tx, ty))
					UNTYPED_LIST_ADD(jump_moves, list(tx, ty))
					add_jumps(directions, tx, ty, jump_moves, new_visited)
			if("K")
				var/step = 1
				while(TRUE)
					var/tx = start_x + direction[1] * step
					var/ty = start_y + direction[2] * step

					if(!field_check(tx, ty))
						break

					if(already_visited(tx, ty, visited))
						step++
						continue

					if(can_jump_piece(start_x, start_y, tx, ty))
						var/list/new_visited = visited.Copy()
						UNTYPED_LIST_ADD(new_visited, list(tx, ty))
						UNTYPED_LIST_ADD(jump_moves, list(tx, ty))
						add_jumps(directions, tx, ty, jump_moves, new_visited)

					step++

/datum/board_game/checkers/proc/can_jump_piece(from_x as num, from_y as num, to_x /*: num */, to_y /*: num */) as num
	var/piece = current_board[from_y][from_x]
	if(!piece)
		return FALSE

	var/dx = to_x - from_x
	var/dy = to_y - from_y
	var/color = piece[1]

	switch(piece[2])
		if("M")
			if(abs(dx) != 2 || abs(dy) != 2)
				return FALSE
			var/mid_x = from_x + dx / 2
			var/mid_y = from_y + dy / 2
			var/mid_piece = current_board[mid_y][mid_x]
			if(mid_piece && mid_piece[1] != color && current_board[to_y][to_x] == null)
				return TRUE
			return FALSE
		if("K")
			if(abs(dx) != abs(dy))
				return FALSE

			var/step_x = dx / abs(dx)
			var/step_y = dy / abs(dy)
			var/x = from_x + step_x
			var/y = from_y + step_y

			var/jumped_piece_found = FALSE
			var/jumped_x = 0
			var/jumped_y = 0

			while(x != to_x && y != to_y)
				var/piece_at_square = current_board[y][x]
				if(piece_at_square)
					if(piece_at_square[1] == color)
						return FALSE
					if(jumped_piece_found)
						return FALSE
					jumped_piece_found = TRUE
					jumped_x = x
					jumped_y = y
				x += step_x
				y += step_y

			if(!jumped_piece_found)
				return FALSE

			if(current_board[to_y][to_x] != null)
				return FALSE

			x = jumped_x + step_x
			y = jumped_y + step_y

			while(x != to_x || y != to_y)
				if(current_board[y][x] != null)
					return FALSE
				x += step_x
				y += step_y

			return TRUE

/datum/board_game/checkers/proc/field_check(new_x_location /*: num */, new_y_location /*: num */) as num
	if(new_x_location < 1 || new_x_location > GRID_SIZE)
		return FALSE
	if(new_y_location < 1 || new_y_location > GRID_SIZE)
		return FALSE
	return TRUE

/datum/board_game/checkers/proc/validate_coords(x_loc /*: json */, y_loc /*: json */) as /list /*returns: list(json)*/

	if(!isnum(x_loc) || !isnum(y_loc))
		return null

	if(!field_check(x_loc, y_loc))
		return null

	return list(x_loc, y_loc)

/datum/board_game/checkers/proc/get_defaultboard() as /list /*returns: list(list(text|null))*/
	var/list/deep_copy = list()
	for(var/list/row /*: list(null|text) */ in default_board)
		UNTYPED_LIST_ADD(deep_copy, row.Copy())
	return deep_copy

#undef GAME_PLAYER_ONE
#undef GAME_PLAYER_TWO
#undef GAME_OVER
#undef GAME_OVER_DRAW
#undef GRID_SIZE

#undef GAME_ACTION_NONE
#undef GAME_ACTION_SELECT
#undef GAME_ACTION_END_TURN

/// /datum/board_game/checkers's "game" sub-actions (a nested message its window op routes): each one's arguments go through their schemas first.
/datum/board_game/checkers/game_subaction(action as text, list/data /*: list(text = json) */, mob/user, extra as text)
	switch(action)
		if("select_figure")
			var/list/typed /*: list(text = null|num) */ = payload_args(src, data, list("loc_x" = num(), "loc_y" = num()))
			return typed ? game_select_figure(user, typed, extra) : FALSE
		if("move_figure")
			var/list/typed /*: list(text = null|num) */ = payload_args(src, data, list("loc_x" = num(), "loc_y" = num()))
			return typed ? game_move_figure(user, typed, extra) : FALSE
	return ..()
