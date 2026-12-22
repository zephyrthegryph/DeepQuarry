/obj/vehicle/train/engine
	name = "cargo train tug"
	desc = "A ridable electric car designed for pulling cargo trolleys."
	icon = 'icons/obj/vehicles.dmi'
	icon_state = "cargo_engine"
	on = 0
	powered = 1
	locked = 0

	load_item_visible = 1
	load_offset_x = 0
	mob_offset_y = 7

	var/speed_mod = 1.1 as num
	var/car_limit = 3 as num		//how many cars an engine can pull before performance degrades
	active_engines = 1
	var/obj/item/key/key
	var/key_type = /obj/item/key/cargo_train //: path

/obj/item/key
	desc = "A key for a vehicle or a lock."

/obj/item/key/cargo_train
	name = "key"
	desc = "A keyring with a small steel key, and a yellow fob reading \"Choo Choo!\"."
	icon = 'icons/obj/vehicles.dmi'
	icon_state = "train_keys"
	w_class = ITEMSIZE_TINY

/obj/vehicle/train/trolley
	name = "cargo train trolley"
	desc = "A large, flat platform made for putting things on. Or people."
	icon = 'icons/obj/vehicles.dmi'
	icon_state = "cargo_trailer"
	anchored = FALSE
	passenger_allowed = 0
	locked = 0

	load_item_visible = 1
	load_offset_x = 0
	load_offset_y = 7
	mob_offset_y = 8

//-------------------------------------------
// Standard procs
//-------------------------------------------

/obj/vehicle/train/engine/proc/stop_initial_engine() as null
	turn_off()	//so engine verbs are correctly set

/obj/vehicle/train/engine/Move(atom/newloc, direct = 0 as num, movetime as num)
	if(on && cell.charge < charge_use)
		turn_off()
		update_stats()
		if(load && is_train_head())
			to_chat(load, "The drive motor briefly whines, then drones to a stop.")

	if(is_train_head() && !on)
		return FALSE

	//space check ~no flying space trains sorry
	if(on && is_vehicle_inpassable(newloc))
		return FALSE

	return ..()

CAPABILITIES(/obj/vehicle/train/trolley)
	op("use_wirecutter", tool(TOOL_WIRECUTTER), wait(0), then(PROC_REF(wirecutter_used)))

/obj/vehicle/train/trolley/proc/wirecutter_used(datum/act/op/A) as num
	var/mob/user = A.actor
	if(!open || passenger_allowed)
		return OP_OK
	passenger_allowed = TRUE
	act_message(user, src, MSG_SELF(span_notice("You cut the load limiter cable.")), MSG_OTHERS(span_notice("%U% cuts a cable in %T%.")))
	return OP_OK

CAPABILITIES(/obj/vehicle/train/engine)
	setup(PROC_REF(stop_initial_engine))
	op("engine_key", item(/obj/item), priority(OP_PRIORITY_DEFAULT - 2), label("Insert key"), then(PROC_REF(interaction_engine_key)))
	op("engine_remove_key_alt", hand(), ungated(), gesture(GESTURE_ALT), priority(OP_PRIORITY_DEFAULT - 1), label("Remove key"), then(PROC_REF(interaction_engine_remove_key)))
	op("engine_start_engine", menu(button = "Start engine"), label("Start engine"), needs(req_on_holder_turf(), req_capable(), req_is(nameof(on), FALSE, because = MSG(vehicle/already_running))), then(PROC_REF(engine_start_engine)))
	op("engine_stop_engine", menu(button = "Stop engine"), label("Stop engine"), needs(req_on_holder_turf(), req_capable(), req_is(nameof(on), TRUE, because = MSG(vehicle/already_stopped))), then(PROC_REF(engine_stop_engine)))
	op("engine_remove_key", menu(button = "Remove key"), label("Remove key"), needs(req_on_holder_turf(), req_capable(), req(PROC_REF(pred_engine_has_key_holds))), then(PROC_REF(engine_remove_key)))
	owns_one(nameof(key), starts = nameof(key_type), on_destroy = ON_DESTROY_CONTAINED)
	owns_one(nameof(cell), starts = /obj/item/cell/high, on_destroy = ON_DESTROY_CONTAINED)

/// Requirement (was REQ pred_engine_has_key): the legacy check answers TRUE to pass.
/obj/vehicle/train/engine/proc/pred_engine_has_key_holds(datum/act/op/A) /*returns: text|path|/datum/msg*/
	var/answer = pred_engine_has_key(A.actor, src, A.held)
	if(!istext(answer) && answer)
		return null
	return req_refusal_value(answer, /datum/msg/req_failed)

/// Why pred_engine_has_key refuses: the legacy check text, else the clause reason.
/// Old attackby: the key goes in the ignition (a key is always used up here, even with one already in).
/obj/vehicle/train/engine/proc/interaction_engine_key(datum/act/op/A) as num
	var/mob/user = A.actor
	var/obj/item/W = A.held
	if(!istype(W, key_type))
		return OP_DECLINE
	if(!key)
		move_into(src, nameof(src.key), W, user)
	return OP_OK

/*
//cargo trains are open topped, so there is a chance the projectile will hit the mob ridding the train instead
/obj/vehicle/train/cargo/bullet_act(obj/item/projectile/Proj)
	if(has_buckled_mobs() && prob(70))
		var/mob/living/L = pick(buckled_mobs)
		L.bullet_act(Proj)
		return
	..()

*/

/obj/vehicle/train/trolley/insert_cell(obj/item/cell/C, mob/living/carbon/human/H)
	return

/obj/vehicle/train/engine/insert_cell(obj/item/cell/C, mob/living/carbon/human/H)
	..()
	update_stats()

/obj/vehicle/train/engine/remove_cell(mob/living/carbon/human/H)
	..()
	update_stats()

/obj/vehicle/train/engine/Bump(atom/Obstacle)
	var/obj/machinery/door/D = Obstacle
	var/mob/living/carbon/human/H = load
	if(istype(D) && istype(H))
		H.bump_into(D)		// the rider walks into the door: the bump action asks the door's access

	..()

/obj/vehicle/train/trolley/Bump(atom/Obstacle)
	if(!lead())
		return //so people can't knock others over by pushing a trolley around
	..()

//-------------------------------------------
// Train procs
//-------------------------------------------
/obj/vehicle/train/engine/turn_on()
	if(!key)
		return
	if(!cell)
		return
	else
		..()
		update_stats()

/obj/vehicle/train/engine/turn_off()
	..()

/obj/vehicle/train/RunOver(mob/living/M)
	if(src?.pulled_by_mob() == M) // Don't destroy people pulling vehicles up stairs
		return

	var/list/parts /*: list(text) */ = list(BP_HEAD, BP_TORSO, BP_L_LEG, BP_R_LEG, BP_L_ARM, BP_R_ARM)

	M.apply_effects(5, 5)
	for(var/i = 0, i < rand(1,3), i++)
		M.injure(INJURY_BLUNT, rand(1,5), pick(parts), src)

/obj/vehicle/train/trolley/RunOver(mob/living/M)
	..()
	var/impact_note = text("\[[time_stamp()]\] [span_red("ran over [M.name] ([M.ckey])")]")
	LAZYADD(attack_log, impact_note)

/obj/vehicle/train/engine/RunOver(mob/living/M)
	..()

	if(is_train_head() && ishuman(load))
		var/mob/living/carbon/human/D = load
		to_chat(D, span_bolddanger("You ran over [M]!"))
		visible_message(span_bolddanger("\The [src] ran over [M]!"))
		add_attack_logs(D,M,"Ran over with [src.name]")
		var/impact_note = text("\[[time_stamp()]\] [span_red("ran over [M.name] ([M.ckey]), driven by [D.name] ([D.ckey])")]")
		LAZYADD(attack_log, impact_note)
	else
		var/impact_note = text("\[[time_stamp()]\] [span_red("ran over [M.name] ([M.ckey])")]")
		LAZYADD(attack_log, impact_note)

//-------------------------------------------
// Interaction procs
//-------------------------------------------
/obj/vehicle/train/engine/relaymove(mob/user, direction as num)
	if(user != load)
		return 0
	// Start
	if(user.has_status(STAT_PARALYZED) || user.has_status(STAT_SLEEPING))
		return 0
	// End
	if(is_train_head())
		if(direction == reverse_direction(dir) && tow())
			return 0
		if(Move(get_step(src, direction)))
			return 1
		return 0
	else
		return ..()

/obj/vehicle/train/engine/examine(mob/user)
	. = ..()
	if(Adjacent(user))
		. += "The power light is [on ? "on" : "off"].\nThere are[key ? "" : " no"] keys in the ignition."
		. += "The charge meter reads [cell? round(cell.percent(), 0.01) : 0]%"

/obj/vehicle/train/engine/click_ctrl(mob/user)
	if(Adjacent(user))
		if(on)
			engine_stop_for(user)
			return CLICK_ACTION_SUCCESS

		engine_start_for(user)
		return CLICK_ACTION_SUCCESS

	return ..()

/// Old click_alt: pull the key when adjacent.
/obj/vehicle/train/engine/proc/interaction_engine_remove_key(datum/act/op/A) as num
	var/mob/user = A.actor
	if(!Adjacent(user))
		return OP_DECLINE
	engine_remove_key(A)
	return OP_OK

/// Old verb "Start engine".
/obj/vehicle/train/engine/proc/engine_start_engine(datum/act/op/A) as null
	return engine_start_for(A.actor)

/obj/vehicle/train/engine/proc/engine_start_for(mob/user) as null
	if(!ishuman(user))
		return

	turn_on()
	if (on)
		to_chat(user, "You start [src]'s engine.")
	else
		if(!cell)
			to_chat(user, "[src] doesn't appear to have a power cell!")
		else if(cell.charge < charge_use)
			to_chat(user, "[src] is out of power.")
		else
			to_chat(user, "[src]'s engine won't start.")

/// Old verb "Stop engine".
/obj/vehicle/train/engine/proc/engine_stop_engine(datum/act/op/A) as null
	return engine_stop_for(A.actor)

/obj/vehicle/train/engine/proc/engine_stop_for(mob/user) as null
	if(!ishuman(user))
		return

	turn_off()
	if (!on)
		to_chat(user, "You stop [src]'s engine.")

/// Old verb "Remove key".
/obj/vehicle/train/engine/proc/engine_remove_key(datum/act/op/A) as null
	var/mob/user = A.actor
	if(!ishuman(user))
		return

	if(!key || (load && load != user))
		return

	if(on)
		turn_off()

	key.forceMove(user.loc)
	if(!user.get_active_hand())
		user.put_in_hands(key)
	rel_take(src, nameof(key))

//-------------------------------------------
// Loading/unloading procs
//-------------------------------------------
/obj/vehicle/train/trolley/load(atom/movable/C, mob/user)
	if(ismob(C) && !passenger_allowed)
		return 0
	if(!istype(C,/obj/machinery) && !istype(C,/obj/structure/closet) && !istype(C,/obj/structure/largecrate) && !istype(C,/obj/structure/reagent_dispensers) && !istype(C,/obj/structure/ore_box) && !ishuman(C))
		return 0

	//if there are any items you don't want to be able to interact with, add them to this check
	// ~no more shielded, emitter armed death trains
	if(istype(C, /obj/machinery))
		load_object(C)
	else
		..(C, user)

	if(load)
		return 1

/obj/vehicle/train/engine/load(atom/movable/C, mob/user)
	if(!ishuman(C))
		return 0

	return ..()

/// The load, as it sat on the trolley when it was put on.
/obj/vehicle/train/trolley/draw(datum/look/look)
	..()
	look.overlay(load_image, when = !!load_image)

/// Loads the object "inside" the trolley, shown as an overlay: in the trolley's contents it cannot be interacted with until it is
/// unloaded, and a move leaves it where it is (/obj/vehicle Move() carries only a load that sits on the turf).
/obj/vehicle/train/trolley/proc/load_object(atom/movable/C) as num
	if(!isturf(C.loc)) //To prevent loading things from someone's inventory, which wouldn't get handled properly.
		return 0
	if(load || C.anchored)
		return 0

	rel_set(src, nameof(load), C)
	if(load != C)
		return 0
	C.forceMove(src)

	if(load_item_visible)
		set_load_image(look_overlay_image(of = C, layer = layer, pixel_x = C.pixel_x + load_offset_x, pixel_y = C.pixel_y + load_offset_y))
	return 1

/obj/vehicle/train/trolley/unload(mob/user, direction /*: /mob|num */)
	if(load?.loc == src)
		set_load_image(null)
	return ..()

//-------------------------------------------
// Latching/unlatching procs
//-------------------------------------------

/obj/vehicle/train/engine/latch(obj/vehicle/train/T, mob/user)
	if(!istype(T) || !Adjacent(T))
		return 0

	//if we are attaching a trolley to an engine we don't care what direction
	// it is in and it should probably be attached with the engine in the lead
	if(istype(T, /obj/vehicle/train/trolley) || istype(T, /obj/vehicle/train/trolley_tank))
		T.attach_to(src, user)
	else
		var/T_dir = get_dir(src, T)	//figure out where T is wrt src

		if(dir == T_dir) 	//if car is ahead
			src.attach_to(T, user)
		else if(reverse_direction(dir) == T_dir)	//else if car is behind
			T.attach_to(src, user)

//-------------------------------------------------------
// Stat update procs
//
// Update the trains stats for speed calculations.
// The longer the train, the slower it will go. car_limit
// sets the max number of cars one engine can pull at
// full speed. Adding more cars beyond this will slow the
// train proportionate to the length of the train. Adding
// more engines increases this limit by car_limit per
// engine.
//-------------------------------------------------------
/obj/vehicle/train/engine/update_car(train_length as num, active_engines as num)
	src.train_length = train_length
	src.active_engines = active_engines

	//Update move delay
	if(!is_train_head() || !on)
		move_delay = initial(move_delay)		//so that engines that have been turned off don't lag behind
	else
		move_delay = max(0, (-car_limit * active_engines) + train_length - active_engines)	//limits base overweight so you cant overspeed trains
		move_delay *= (1 / max(1, active_engines)) * 2 										//overweight penalty (scaled by the number of engines)
		move_delay += CONFIG_GET_NUMBER(run_speed) 											//base reference speed
		move_delay *= speed_mod																//makes cargo trains 10% slower than running when not overweight

/obj/vehicle/train/trolley/update_car(train_length as num, active_engines as num)
	src.train_length = train_length
	src.active_engines = active_engines

	if(!lead() && !tow())
		set_anchored(FALSE)
	else
		set_anchored(TRUE)

/obj/vehicle/train/engine/draw(datum/look/look)
	..()
	look.overlay(look_overlay_image('icons/obj/vehicles.dmi', "cargo_engine_overlay", layer = FLY_LAYER, plane = MOB_PLANE, dir = dir))

//-------------------------------------------------------
// Cargo tugs for reagent transport from chemical refinery
//-------------------------------------------------------
/obj/vehicle/train/trolley_tank
	name = "cargo train tanker"
	/// Refinery hubs wait TROLLEY_TANK_SETTLE_TIME after the tank last moved before transferring.
	COOLDOWN_DECLARE(settle_cooldown)
	desc = "A large, tank made for transporting liquids."
	icon = 'icons/obj/vehicles.dmi'
	icon_state = "cargo_tank"
	anchored = FALSE
	flags = OPENCONTAINER
	paint_color = "#efdd16"

CAPABILITIES(/obj/vehicle/train/trolley_tank)
	setup(PROC_REF(register_tank_sale))
	hose_sockets(list(/datum/hose_connector/input, /datum/hose_connector/output))
	reagents(CARGOTANKER_VOLUME)
	climb()
	// the tank's own uses answer before the vehicle's generic item use (a hit), one tier above it
	op("fill_container", item(/obj/item/reagent_containers/glass), priority(OP_PRIORITY_PART + 1), then(PROC_REF(fill_container)))
	op("repaint", tool(TOOL_MULTITOOL), priority(OP_PRIORITY_PART + 1), wait(0),
		asks(/datum/prompt/color, fields = list("question" = "Please select paint color.", "title" = "Paint Color", "default" = nameof(paint_color), "timeout" = 0), step = "paint"),
		then(PROC_REF(repainted)))
	op("relabel", item(/obj/item/pen), priority(OP_PRIORITY_PART + 1),
		asks(/datum/prompt/text, fields = list("question" = "What would you like the label to be?", "title" = computed(PROC_REF(label_title)), "max_len" = MAX_NAME_LEN, "name_text" = TRUE, "timeout" = 0), step = "k491"),
		then(PROC_REF(relabelled)))
	op("trolley_tank_drag", item(/atom/movable), gesture(GESTURE_DRAG), label("Interaction trolley tank drag"), then(PROC_REF(interaction_trolley_tank_drag)))

/obj/vehicle/train/trolley_tank/proc/register_tank_sale() as null
	make_sellable(/datum/sellable/trolley_tank)

/obj/vehicle/train/trolley_tank/insert_cell(obj/item/cell/C, mob/living/carbon/human/H)
	return

/obj/vehicle/train/trolley_tank/Bump(atom/Obstacle)
	if(!lead())
		return //so people can't knock others over by pushing a trolley around
	..()

/// Old MouseDrop_T: climb, empty a beaker in, or latch another car (the only train drag it allows).
/obj/vehicle/train/trolley_tank/proc/interaction_trolley_tank_drag(datum/act/op/A) as num
	var/mob/user = A.actor
	var/atom/movable/C = A.dragged
	if(C == user) // climbing is the climb capability's own drag
		return OP_DECLINE

	if(istype(C,/obj/item/reagent_containers/glass))
		var/obj/item/reagent_containers/glass/G = C
		G.reagents.trans_to(src,G.reagents.total_volume)
		to_chat(user,"You empty \the [G] into the \the [src].")
		return TRUE

	if(istype(C,/obj/vehicle/train)) // Only allow latching
		return OP_DECLINE
	return TRUE

/obj/vehicle/train/trolley_tank/load(atom/movable/C, mob/living/user)
	return FALSE // Cannot load anything onto this

/obj/vehicle/train/trolley_tank/RunOver(mob/living/M)
	..()
	var/impact_note = text("\[[time_stamp()]\] [span_red("ran over [M.name] ([M.ckey])")]")
	LAZYADD(attack_log, impact_note)

/// Old attackby: a beaker is filled from the tank.
/obj/vehicle/train/trolley_tank/proc/fill_container(datum/act/op/A) as num
	var/mob/user = A.actor
	var/obj/item/reagent_containers/glass/G = A.held
	if(reagents.total_volume <= 0)
		to_chat(user,"\The [src] is empty.")
		return TRUE
	if(G.reagents.total_volume >= G.reagents.maximum_volume)
		to_chat(user,"\The [G] is full.")
		return TRUE
	play_sfx(src, SFX_MACHINES_REAGENT_DISPENSE)
	to_chat(user,"You drain \the [src] into the \the [G].")
	reagents.trans_to_holder( G.reagents, G.reagents.maximum_volume)
	return TRUE

/// Old attackby: a multitool repaints it the answered colour.
/obj/vehicle/train/trolley_tank/proc/repainted(datum/act/op/A) as num
	var/new_paint = text_or_null(A.step_value("paint"))
	if(new_paint)
		set_paint_color(new_paint)
	return TRUE

/obj/vehicle/train/trolley_tank/proc/label_title(datum/act/op/A) as text
	return "[src.name]"

/// Old attackby: a pen relabels it (an empty answer clears the label).
/obj/vehicle/train/trolley_tank/proc/relabelled(datum/act/op/A) as num
	var/mob/user = A.actor
	if (user.get_active_hand() != A.held)
		return TRUE
	if((!in_range(src, user) && src.loc != user))
		return TRUE
	var/t = sanitizeSafe(A.step_value("k491"), MAX_NAME_LEN)
	if(t)
		src.name = "[initial(name)] - '[t]'"
	else
		src.name = initial(name)
	return TRUE

/obj/vehicle/train/trolley_tank/update_car(train_length as num, active_engines as num)
	src.train_length = train_length
	src.active_engines = active_engines

	if(!lead() && !tow())
		set_anchored(FALSE)
	else
		set_anchored(TRUE)

/obj/vehicle/train/trolley_tank/examine(mob/user, infix as text, suffix as text)
	. = ..()
	. += "The meter shows [reagents.total_volume]u / [reagents.maximum_volume]u."

/obj/vehicle/train/trolley_tank/draw(datum/look/look)
	..()
	look.watch(reagents) // the level and the colour of what it holds are tracked on the holder
	var/drawn_state = look.state_so_far(src)
	if(reagents && reagents.total_volume > 0)
		var/percent = (reagents.total_volume / reagents.maximum_volume) * 100
		switch(percent)
			if(5 to 10) percent = 10
			if(10 to 20) percent = 20
			if(20 to 30) percent = 30
			if(30 to 40) percent = 40
			if(40 to 50) percent = 50
			if(50 to 60) percent = 60
			if(60 to 70) percent = 70
			if(70 to 80) percent = 80
			if(80 to 90) percent = 90
			if(90 to INFINITY) percent = 100
		look.overlay(look_overlay_image(icon, "[drawn_state]_r_[percent]", color = reagents.get_color(), dir = NORTH))
	look.overlay(look_overlay_image(icon, "[drawn_state]_c", color = paint_color, dir = NORTH))


/// Engine Menu requirements (old start/stop/remove_key verb toggling in turn_on/turn_off/key insert).
/obj/vehicle/train/engine/proc/pred_engine_has_key(mob/actor, atom/target, obj/item/held) as num
	return !!key

/obj/vehicle/train/trolley_tank/Move(atom/newloc, direct = 0 as num, movetime as num)
	. = ..()
	if(.)
		COOLDOWN_START(src, settle_cooldown, TROLLEY_TANK_SETTLE_TIME)
