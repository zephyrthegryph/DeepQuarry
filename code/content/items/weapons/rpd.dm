#define ATMOS_CATEGORY 0
#define DISPOSALS_CATEGORY 1
#define TRANSIT_CATEGORY 2

#define BUILD_MODE (1<<0)
#define WRENCH_MODE (1<<1)
#define DESTROY_MODE (1<<2)
#define PAINT_MODE (1<<3)

MATERIAL_MIX(/obj/item/pipe_dispenser, list(MAT_STEEL = 4000, MAT_GLASS = 2000))
/obj/item/pipe_dispenser
	name = "Rapid Piping Device (RPD)"
	desc = "A device used to rapidly pipe things."
	icon = 'icons/obj/tools_vr.dmi'
	icon_state = "rpd"
	item_state = "rpd"
	item_icons = list(
		slot_l_hand_str = 'icons/mob/items/lefthand_vr.dmi',
		slot_r_hand_str = 'icons/mob/items/righthand_vr.dmi',
	)
	flags = NOBLUDGEON
	w_class = ITEMSIZE_NORMAL
	var/p_dir = NORTH as num|null 			// Next pipe will be built with this dir
	var/p_flipped = FALSE as num		// If the next pipe should be built flipped
	var/paint_color = "grey" as text	// Pipe color index for next pipe painted/built.
	var/category = ATMOS_CATEGORY as num
	var/piping_layer = PIPING_LAYER_DEFAULT as num
	var/obj/item/tool/wrench/tool
	var/datum/pipe_recipe/recipe_static	// pipe recipie selected for display/construction //, added = null
	var/static/datum/pipe_recipe/first_atmos
	var/static/datum/pipe_recipe/first_disposal
	var/mode = BUILD_MODE | DESTROY_MODE | WRENCH_MODE as num
	var/static/list/pipe_layers = list( //: list(text = num)
		"Regular" = PIPING_LAYER_REGULAR,
		"Supply" = PIPING_LAYER_SUPPLY,
		"Scrubber" = PIPING_LAYER_SCRUBBER,
		"Fuel" = PIPING_LAYER_FUEL,
		"Aux" = PIPING_LAYER_AUX
	)

/obj/item/pipe_dispenser/proc/SetupPipes() as null
	if(!first_atmos)
		var/datum/pipe_recipe/atmos_default = GLOB.atmos_pipe_recipes[GLOB.atmos_pipe_recipes[1]][1]
		first_atmos = atmos_default
	if(!first_disposal)
		var/datum/pipe_recipe/disposal_default = GLOB.disposal_pipe_recipes[GLOB.disposal_pipe_recipes[1]][1]
		first_disposal = disposal_default
	if(!recipe())
		set_recipe_static(first_atmos)

// RPDs have wrenches inside of them, so that they can wrench down spawned pipes without being used as superior wrenches themselves.
CAPABILITIES(/obj/item/pipe_dispenser)
	configure(movable_motion(throw_range = 5, throw_speed = 1))
	configure(item_thrown(force = 10))
	configure(item_combat(force = 10))
	owns_one(nameof(tool), /obj/item/tool/wrench/cyborg, starts = /obj/item/tool/wrench/cyborg)
	op("controls", in_hand(), label("Open pipe controls"), then(PROC_REF(rpd_controls_opened)))
	interface("RapidPipeDispenser", state = nameof(GLOB.tgui_inventory_state))
	ui_shape(category = int(), piping_layer = int(), pipe_layers = map_of(schema_text(), int()), preview_rows = list_of(row(previews = list_of(row(selected = bool(), dir = schema_text(), dir_name = schema_text(), icon_state = schema_text(), flipped = bool())))), categories = list_of(row(cat_name = schema_text(), recipes = list_of(row(pipe_name = schema_text(), pipe_index = int(), selected = bool())))), selected_color = schema_text(), paint_colors = map_of(schema_text(), schema_text()), mode = int())
	without("ui_open")
	op("color", ui_act("color", arg("paint_color", schema_text(4096))), then(PROC_REF(ui_act_color)))
	op("category", ui_act("category", arg("category", num())), then(PROC_REF(ui_act_category)))
	op("piping_layer", ui_act("piping_layer", arg("piping_layer", num())), then(PROC_REF(ui_act_piping_layer)))
	op("pipe_type", ui_act("pipe_type", arg("category", schema_text(4096)), arg("pipe_type", num())), then(PROC_REF(ui_act_pipe_type)))
	op("setdir", ui_act("setdir", arg("dir", schema_text(4096)), arg("flipped", num())), then(PROC_REF(ui_act_setdir)))
	op("mode", ui_act("mode", arg("mode", num())), then(PROC_REF(ui_act_mode)))
	// What a click builds or breaks takes a fraction of a second beside the target; afterattack() picks the one that fits the mode and starts it.
	op("destroy", ai(), takes("target"), wait(0.2 SECONDS, keeps = HELD | TARGET_PRESENT | ALIVE | STAY), then(PROC_REF(destroy_pipe_done)))
	op("build_meter", ai(), takes("target", "layer"), wait(0.2 SECONDS, keeps = HELD | TARGET_PRESENT | ALIVE | STAY), then(PROC_REF(build_meter_done)))
	op("build_sensor", ai(), takes("target"), wait(0.2 SECONDS, keeps = HELD | TARGET_PRESENT | ALIVE | STAY), then(PROC_REF(build_sensor_done)))
	op("build_pipe", ai(), takes("target", "layer", "dir", "flipped", "recipe"), wait(0.2 SECONDS, keeps = HELD | TARGET_PRESENT | ALIVE | STAY), then(PROC_REF(build_pipe_done)))
	op("build_disposal", ai(), takes("target", "dir", "flipped", "recipe"), wait(0.4 SECONDS, keeps = HELD | TARGET_PRESENT | ALIVE | STAY), then(PROC_REF(build_disposal_done)))

/obj/item/pipe_dispenser/proc/rpd_controls_opened(datum/act/op/A) as num
	tgui_interact(A.actor)
	return OP_OK

/obj/item/pipe_dispenser/ui_assets(mob/user)
	return list(
		get_asset_datum(/datum/asset/spritesheet/pipes),
	)

/obj/item/pipe_dispenser/ui_prepare(mob/user, datum/tgui/ui)
	SetupPipes()
	return TRUE

/// /obj/item/pipe_dispenser's window data.
/obj/item/pipe_dispenser/ui_data(datum/act/eval/A)
	var/list/data = list(
		"category" = category,
		"piping_layer" = piping_layer,
		"pipe_layers" = pipe_layers,
		"preview_rows" = recipe().get_preview(p_dir),
		"categories" = list(),
		"selected_color" = paint_color,
		"paint_colors" = GLOB.pipe_colors,
		"mode" = mode
	)

	var/list/recipes /*: list(text = list(/datum/pipe_recipe)|list(/datum/pipe_recipe/disposal)) */
	switch(category)
		if(ATMOS_CATEGORY)
			recipes = GLOB.atmos_pipe_recipes
		if(DISPOSALS_CATEGORY)
			recipes = GLOB.disposal_pipe_recipes
	for(var/c in recipes)
		var/list/cat = recipes[c]
		var/list/r /*: list(list(text = num|text)) */ = list()
		for(var/i in 1 to cat.len)
			var/datum/pipe_recipe/info = cat[i]
			r += list(list("pipe_name" = info.name, "pipe_index" = i, "selected" = (info == recipe())))
		data["categories"] += list(list("cat_name" = c, "recipes" = r))

	return data

/obj/item/pipe_dispenser/proc/ui_gate(datum/act/op/A) as num
	var/mob/user = A.actor
	if(!user.canmove || user.stat || user.restrained() || !in_range(loc, user))
		return FALSE
	return TRUE

/obj/item/pipe_dispenser/proc/ui_act_color(datum/act/op/A, paint_color_arg as text) as num
	if(!ui_gate(A))
		return FALSE
	var/playeffect = TRUE
	set_paint_color(paint_color_arg)
	if(playeffect)
		fx_sparks(src, 5, FALSE)
		play_sfx(get_turf(src), SFX_EFFECTS_POP)
	return TRUE

/obj/item/pipe_dispenser/proc/ui_act_category(datum/act/op/A, category_arg as num) as num
	if(!ui_gate(A))
		return FALSE
	var/playeffect = TRUE
	set_category(category_arg)
	switch(category)
		if(DISPOSALS_CATEGORY)
			set_recipe_static(first_disposal)
		if(ATMOS_CATEGORY)
			set_recipe_static(first_atmos)
	set_p_dir(NORTH)
	playeffect = FALSE
	if(playeffect)
		fx_sparks(src, 5, FALSE)
		play_sfx(get_turf(src), SFX_EFFECTS_POP)
	return TRUE

/obj/item/pipe_dispenser/proc/ui_act_piping_layer(datum/act/op/A, piping_layer_arg as num) as num
	if(!ui_gate(A))
		return FALSE
	var/playeffect = TRUE
	set_piping_layer(piping_layer_arg)
	playeffect = FALSE
	if(playeffect)
		fx_sparks(src, 5, FALSE)
		play_sfx(get_turf(src), SFX_EFFECTS_POP)
	return TRUE

/obj/item/pipe_dispenser/proc/ui_act_pipe_type(datum/act/op/A, category as text, pipe_type as num) as num
	if(!ui_gate(A))
		return FALSE
	var/playeffect = TRUE
	var/static/list/recipes /*: list(text = list(/datum/pipe_recipe)|list(/datum/pipe_recipe/disposal)) */
	if(!recipes)
		recipes = GLOB.disposal_pipe_recipes + GLOB.atmos_pipe_recipes
	var/datum/pipe_recipe/selection = recipes[category][pipe_type]
	set_recipe_static(selection)
	set_p_dir(NORTH)
	if(playeffect)
		fx_sparks(src, 5, FALSE)
		play_sfx(get_turf(src), SFX_EFFECTS_POP)
	return TRUE

/obj/item/pipe_dispenser/proc/ui_act_setdir(datum/act/op/A, dir as text, flipped as num) as num
	if(!ui_gate(A))
		return FALSE
	var/playeffect = TRUE
	set_p_dir(text2dir(dir))
	p_flipped = flipped
	playeffect = FALSE
	if(playeffect)
		fx_sparks(src, 5, FALSE)
		play_sfx(get_turf(src), SFX_EFFECTS_POP)
	return TRUE

/obj/item/pipe_dispenser/proc/ui_act_mode(datum/act/op/A, mode_arg as num) as num
	if(!ui_gate(A))
		return FALSE
	var/playeffect = TRUE
	var/n = mode_arg
	if(mode & n)
		set_mode(mode & (~n))
	else
		set_mode(mode | n)
	if(playeffect)
		fx_sparks(src, 5, FALSE)
		play_sfx(get_turf(src), SFX_EFFECTS_POP)
	return TRUE

/obj/item/pipe_dispenser/afterattack(atom/A, mob/user as mob, proximity as num)
	if(!user.IsAdvancedToolUser() || istype(A, /turf/space/transit) || !proximity)
		return ..()

	//So that changing the menu settings doesn't affect the pipes already being built.
	var/queued_piping_layer = piping_layer
	var/queued_p_dir = p_dir
	var/queued_p_flipped = p_flipped

	//make sure what we're clicking is valid for the current mode
	var/static/list/make_pipe_whitelist /*: list(path = num) */ // This should probably be changed to be in line with polaris standards. Oh well.
	if(!make_pipe_whitelist)
		make_pipe_whitelist = typecacheof(list(/obj/structure/lattice, /obj/structure/girder, /obj/item/pipe))
	var/can_make_pipe = (isturf(A) || is_type_in_typecache(A, make_pipe_whitelist))

	var/can_destroy_pipe = istype(A, /obj/item/pipe) || istype(A, /obj/item/pipe_meter) || istype(A, /obj/structure/disposalconstruct) || istype(A, /obj/item/pipe_gsensor)

	. = TRUE
	if((mode & DESTROY_MODE) && can_destroy_pipe)
		to_chat(user, span_notice("You start destroying a pipe..."))
		play_sfx(src, SFX_MACHINES_CLICK)
		perform_op(user, src, "destroy", src, ORIGIN_AI, AUTH_AI | AUTH_PHYSICAL, with = list("target" = A))
		return

	if((mode & PAINT_MODE)) //Paint pipes
		if(!istype(A, /obj/machinery/atmospherics/pipe/simple/heat_exchanging) && istype(A, /obj/machinery/atmospherics/pipe))
			var/obj/machinery/atmospherics/pipe/P = A
			play_sfx(src, SFX_MACHINES_CLICK)
			P.change_color(GLOB.pipe_colors[paint_color])
			act_message(user, null, MSG_SELF(span_notice("You paint \the [P] [paint_color].")), MSG_OTHERS(span_notice("%U% paints \the [P] [paint_color].")))
			return

	if(mode & BUILD_MODE) //Making pipes
		switch(category)
			if(ATMOS_CATEGORY)
				if(!can_make_pipe)
					return ..()
				play_sfx(src, SFX_MACHINES_CLICK)
				if(istype(recipe(), /datum/pipe_recipe/meter))
					to_chat(user, span_notice("You start building a meter..."))
					perform_op(user, src, "build_meter", src, ORIGIN_AI, AUTH_AI | AUTH_PHYSICAL, with = list("target" = A, "layer" = queued_piping_layer))
				else if(istype(recipe(), /datum/pipe_recipe/air_sensor))
					to_chat(user, span_notice("You start building an air sensor..."))
					perform_op(user, src, "build_sensor", src, ORIGIN_AI, AUTH_AI | AUTH_PHYSICAL, with = list("target" = A))
				else if(istype(recipe(), /datum/pipe_recipe/pipe))
					var/datum/pipe_recipe/pipe/R = recipe()
					to_chat(user, span_notice("You start building a pipe..."))
					perform_op(user, src, "build_pipe", src, ORIGIN_AI, AUTH_AI | AUTH_PHYSICAL, with = list("target" = A, "layer" = queued_piping_layer, "dir" = queued_p_dir, "flipped" = queued_p_flipped, "recipe" = R))

			if(DISPOSALS_CATEGORY) //Making disposals pipes
				var/datum/pipe_recipe/disposal/R = recipe()
				if(!istype(R) || !can_make_pipe)
					return ..()
				A = get_turf(A)
				if(turf_indestructible(A))
					to_chat(user, span_warning("[src]'s error light flickers; there's something in the way!"))
					return
				to_chat(user, span_notice("You start building a disposals pipe..."))
				play_sfx(src, SFX_MACHINES_CLICK)
				perform_op(user, src, "build_disposal", src, ORIGIN_AI, AUTH_AI | AUTH_PHYSICAL, with = list("target" = A, "dir" = queued_p_dir, "flipped" = queued_p_flipped, "recipe" = R))

			else
				return ..()

/obj/item/pipe_dispenser/proc/destroy_pipe_done(datum/act/op/A) as num
	var/atom/target = A.arg("target")
	if(QDELETED(target))
		return OP_FAILED
	activate()
	animate_deletion(target)
	return OP_OK

/obj/item/pipe_dispenser/proc/build_meter_done(datum/act/op/A) as num
	var/atom/target = A.arg("target")
	var/mob/user = A.actor
	if(QDELETED(target))
		return OP_FAILED
	activate()
	var/obj/item/pipe_meter/PM = new /obj/item/pipe_meter(get_turf(target))
	PM.setAttachLayer(A.arg("layer"))
	if(mode & WRENCH_MODE)
		do_wrench(PM, user)
	return OP_OK

/obj/item/pipe_dispenser/proc/build_sensor_done(datum/act/op/A) as num
	var/atom/target = A.arg("target")
	var/mob/user = A.actor
	if(QDELETED(target))
		return OP_FAILED
	activate()
	var/obj/item/pipe_gsensor/GS = new /obj/item/pipe_gsensor(get_turf(target))
	if(mode & WRENCH_MODE)
		do_wrench(GS, user)
	return OP_OK

/obj/item/pipe_dispenser/proc/build_pipe_done(datum/act/op/op_act) as num
	var/atom/A = op_act.arg("target")
	var/mob/user = op_act.actor
	var/queued_piping_layer = op_act.arg("layer")
	var/queued_p_dir = op_act.arg("dir")
	var/queued_p_flipped = op_act.arg("flipped")
	var/datum/pipe_recipe/pipe/R = op_act.arg("recipe")
	if(QDELETED(A))
		return OP_FAILED
	activate()
	var/obj/machinery/atmospherics/path /*: path /obj/machinery/atmospherics */ = R.pipe_type
	var/pipe_item_type = initial(path.construction_type) || /obj/item/pipe
	var/obj/item/pipe/P = new pipe_item_type(get_turf(A), path, queued_p_dir)

	P.update()
	P.add_fingerprint(user)
	if(R.paintable)
		P.set_color(GLOB.pipe_colors[paint_color])
	P.setPipingLayer(queued_piping_layer)
	if(queued_p_flipped)
		P.do_a_flip()
	if(mode & WRENCH_MODE)
		do_wrench(P, user)
	else
		build_effect(P)
	return OP_OK

/obj/item/pipe_dispenser/proc/build_disposal_done(datum/act/op/op_act) as num
	var/atom/A = op_act.arg("target")
	var/mob/user = op_act.actor
	var/queued_p_dir = op_act.arg("dir")
	var/queued_p_flipped = op_act.arg("flipped")
	var/datum/pipe_recipe/disposal/R = op_act.arg("recipe")
	if(QDELETED(A))
		return OP_FAILED
	var/obj/structure/disposalconstruct/C = new(A, R.pipe_type, queued_p_dir, queued_p_flipped, R.subtype)

	if(!C.can_place())
		to_chat(user, span_warning("There's not enough room to build that here!"))
		consume(C)
		return OP_FAILED

	activate()

	C.add_fingerprint(user)
	if(mode & WRENCH_MODE)
		do_wrench(C, user)
	else
		build_effect(C)
	return OP_OK

/obj/item/pipe_dispenser/proc/build_effect(obj/P, time = 1.5 as num) as null
	P.filters += filter(type = "angular_blur", size = 30)
	animate(P.filters[P.filters.len], size = 0, time = time)
	var/outline = filter(type = "outline", size = 1, color = "#22AAFF")
	P.filters += outline
	after(P, time, GLOBAL_PROC_REF(rpd_build_effect_end), with = list(P, outline))

/proc/rpd_build_effect_end(obj/P, outline) as null
	P.filters -= outline
	P.filters -= filter(type = "angular_blur", size = 0)

/obj/item/pipe_dispenser/proc/animate_deletion(obj/P, time = 1.5 as num) as null
	P.filters += filter(type = "angular_blur", size = 0)
	animate(P.filters[P.filters.len], size = 30, time = time)
	after(P, time, GLOBAL_PROC_REF(rpd_deletion_end), with = list(P))

/proc/rpd_deletion_end(obj/P) as null
	P.filters -= filter(type = "angular_blur", size = 30)
	spent(P)

/obj/item/pipe_dispenser/proc/activate() as null
	play_sfx(src, SFX_ITEMS_DECONSTRUCT)

/obj/item/pipe_dispenser/proc/do_wrench(atom/target, mob/user) as null
	var/resolved = target.attackby(tool,user)
	if(!resolved && tool && target)
		tool.afterattack(target,user,1)

#undef ATMOS_CATEGORY
#undef DISPOSALS_CATEGORY
#undef TRANSIT_CATEGORY

#undef BUILD_MODE
#undef WRENCH_MODE
#undef DESTROY_MODE
#undef PAINT_MODE

/// A shared definition (registered: never owned or cleared).
/obj/item/pipe_dispenser/proc/recipe() as /datum/pipe_recipe
	return recipe_static
