/obj/structure/window
	name = "window"
	desc = "A window."
	icon = 'icons/obj/structures_vr.dmi' // New icons
	density = TRUE
	can_atmos_pass = ATMOS_PASS_PROC
	w_class = ITEMSIZE_NORMAL

	layer = WINDOW_LAYER
	pressure_resistance = 4*ONE_ATMOSPHERE
	anchored = TRUE
	flags = ON_BORDER
	max_integrity = 14
	var/maximal_heat = T0C + 100 as num 		// Maximal heat before this window begins taking damage from fire
	var/damage_per_fire_tick = 2.0 as num 		// Amount of damage per fire tick. Regular windows are not fireproof so they might as well break quickly.
	var/force_threshold = 0 as num
	var/ini_dir = null as num|null
	var/state = 2 as num
	var/reinf = 0 as num
	var/basestate as text|null
	var/shardtype = /obj/item/material/shard //: path|null
	var/glasstype = null /* Set this in subtypes. Null is assumed strange or otherwise impossible to dismantle, such as for shuttle glass. */ //: path|null
	var/silicate = 0 as num // number of units of silicate
	var/fulltile = FALSE as num // Set to true on full-tile variants.

/obj/structure/window/examine(mob/user)
	. = ..()

	if(silicate)
		if (silicate < 30)
			. += span_notice("It has a thin layer of silicate.")
		else if (silicate < 70)
			. += span_notice("It is covered in silicate.")
		else
			. += span_notice("There is a thick layer of silicate covering it.")

/obj/structure/window/examine_icon()
	return icon(icon=initial(icon),icon_state=initial(icon_state))

// Silicate coating soaks part of incoming damage, armor-style.
/obj/structure/window/run_atom_armor(damage_amount as num, damage_type as num|text, damage_flag as num|text, attack_dir as num, armour_penetration as num)
	. = ..()
	if(silicate && .)
		. = . * (1 - silicate / 200)

// Glass-on-glass sound rather than the default smash.
/obj/structure/window/play_attack_sound(damage_amount as num, damage_type as num|text, damage_flag as num|text)
	play_sfx(src, SFX_EFFECTS_GLASSHIT, volume = 100)

// Crack visuals / warnings as integrity drops past thresholds.
/obj/structure/window/atom_destruction(damage_flag as num|text)
	shatter()
	return ..()

/obj/structure/window/proc/apply_silicate(amount as num) as null
	if(get_integrity() < max_integrity) // Mend the damage
		repair_damage(amount * 3)
		if(get_integrity() >= max_integrity)
			visible_message("[src] looks fully repaired." )
	else // Reinforce
		set_silicate(min(silicate + amount, 100))

/obj/structure/window/proc/shatter(display_message = 1 as num) as null
	play_sfx(src, SFX_SHATTER)
	if(display_message)
		visible_message("[src] shatters!")
	if(reinf)
		new /obj/item/stack/rods(loc)
	if(is_fulltile())
		new shardtype(loc) //todo pooling?
		if(reinf)
			new /obj/item/stack/rods(loc)
	replace_with(src, shardtype)
	return

/obj/structure/window/proc/can_glasspassers_pass() as num
	PROTECTED_PROC(TRUE)
	return TRUE

/obj/structure/window/can_pathfinding_enter(atom/movable/actor, dir as num, datum/pathfinding/search)
	return ..() || (!fulltile && (src.dir) != dir)

/obj/structure/window/can_pathfinding_exit(atom/movable/actor, dir as num, datum/pathfinding/search)
	return ..() || (!fulltile && (src.dir != dir))

/obj/structure/window/CanPass(atom/movable/mover, turf/target)
	if(istype(mover) && mover.checkpass(PASSGLASS))
		return can_glasspassers_pass()
	if(is_fulltile())
		return FALSE	//full tile window, you can't move into it!
	if(get_dir(mover, target) == GLOB.reverse_dir[dir]) // From elsewhere to here, can't move against our dir
		return !density
	else
		return TRUE

/obj/structure/window/Uncross(atom/movable/mover, turf/target)
	if(istype(mover) && mover.checkpass(PASSGLASS))
		return TRUE
	if(get_dir(mover, target) == dir) // From here to elsewhere, can't move in our dir
		return !density
	else
		return TRUE

/obj/structure/window/CanZASPass(turf/T, is_zone as num)
	if(is_fulltile() || get_dir(T, loc) == turn(dir, 180)) // Make sure we're handling the border correctly.
		return !anchored // If it's anchored, it'll block air.
	return TRUE // Don't stop airflow from the other sides.

/obj/structure/window/hitby(atom/movable/source, datum/thrownthing/throwingdatum)
	visible_message(span_danger("[src] was hit by [source]."))
	if(!reinf && get_integrity() - source.thrown_impact_force(throwingdatum) <= 7)
		set_anchored(FALSE)
		step(src, get_dir(source, src))
	..()

/obj/structure/window/thrown_damage(atom/movable/source, datum/thrownthing/throwingdatum)
	return receive_thrown(source, throwingdatum, reinf ? 0.25 : 1)

/// Old attack_tk: knock on the window at range.
/obj/structure/window/proc/interaction_tk(datum/act/op/A) as num
	A.actor.visible_message(span_notice("Something knocks on [src]."))
	play_sfx(src, SFX_EFFECTS_GLASSHIT, volume = 50)
	return OP_OK

/// Old attack_hand in combat mode: bang on the window (a shredding species claws it; a Hulk smashes through).
/obj/structure/window/proc/interaction_bang(datum/act/op/A) as num
	var/mob/user = A.actor
	if(user.has_mutation(HULK))
		return interaction_hand(A) // a Hulk smashes through
	user.setClickCooldown(user.get_attack_speed())
	if(ishuman(user))
		var/mob/living/carbon/human/H = user
		var/shreddamage = H.species.can_shred(H, FALSE, 15)
		if(shreddamage)
			generic_hit(src, H, shreddamage + 5, "attacks")
			return OP_OK

	play_sfx(src, SFX_EFFECTS_GLASSKNOCK)
	user.do_attack_animation(src)
	act_message(user, src, MSG_SELF(span_danger("You bang against %T%!")), \
		MSG_OTHERS(span_danger("%U% bangs against %T%!")), \
		MSG_BLIND("You hear a banging sound."))
	return OP_OK

/// Old attack_hand: knock on the window (a Hulk smashes through).
/obj/structure/window/proc/interaction_hand(datum/act/op/A) as num
	var/mob/user = A.actor
	user.setClickCooldown(user.get_attack_speed())
	if(user.has_mutation(HULK))
		user.say(pick(";RAAAAAAAARGH!", ";HNNNNNNNNNGGGGGGH!", ";GWAAAAAAAARRRHHH!", "NNNNNNNNGGGGGGGGHH!", ";AAAAAAARRRGH!"))
		act_message(user, src, others = span_danger("%U% smashes through %T%!"))
		user.do_attack_animation(src)
		shatter()
	else
		play_sfx(src, SFX_EFFECTS_GLASSKNOCK)
		act_message(user, null, MSG_SELF("You knock on the [src.name]."), \
			MSG_OTHERS("[user.name] knocks on the [src.name]."), \
			MSG_BLIND("You hear a knocking sound."))
	return OP_OK

/obj/structure/window/smashed_by(datum/act/hit/generic/A)
	var/mob/user = A.attacker
	var/damage = A.damage
	user.setClickCooldown(user.get_attack_speed())
	if(!damage)
		return OP_OK
	if(damage >= STRUCTURE_MIN_DAMAGE_THRESHOLD)
		act_message(user, src, others = span_danger("%U% smashes into %T%!"))
		if(reinf)
			damage = damage / 2
		receive_generic_attack(user, damage)
	else
		act_message(user, src, others = span_infoplain(span_bold("%U%") + " bonks %T% harmlessly."))
	user.do_attack_animation(src)
	return OP_OK

/// Old attackby: slam a grabbed mob against it, wire it for tinting, or hit it.
/obj/structure/window/proc/interaction_item(datum/act/op/A) as num
	var/mob/user = A.actor
	var/obj/item/W = A.held
	// Slamming.
	if (istype(W, /obj/item/grab) && exterior_dist(src,user)<2)
		var/obj/item/grab/G = W
		if(isliving(G?.grab_target()))
			var/mob/living/M = G?.grab_target()
			var/state = G.state
			consumed(W, src)	//gotta delete it here because if window breaks, it won't get deleted
			switch (state)
				if(1)
					act_message(user, M, others = span_warning("%U% slams %T% against \the [src]!"))
					M.injure(INJURY_BLUNT, 7, null, src)
					hit(10)
				if(2)
					act_message(user, M, others = span_danger("%U% bashes %T% against \the [src]!"))
					if (prob(50))
						M.status_at_least(STAT_WEAKENED, 1)
					M.injure(INJURY_BLUNT, 10, null, src)
					hit(25)
				if(3)
					act_message(M, user, others = span_danger("<big>%T% crushes %U% against \the [src]!</big>"))
					M.status_at_least(STAT_WEAKENED, 5)
					M.injure(INJURY_BLUNT, 20, null, src)
					hit(50)
			return OP_OK

	if(W.flags & NOBLUDGEON) return OP_OK

	if(istype(W,/obj/item/frame) && anchored)
		return OP_OK // its own op, frame.mount, hangs it on the window
	else
		user.setClickCooldown(user.get_attack_speed(W))
		if(W.obj_damage_type())
			user.do_attack_animation(src)
			hit(combat_of(W).force)
			if(get_integrity() <= 7)
				set_anchored(FALSE)
				step(src, get_dir(user, src))
		else
			play_sfx(src, SFX_EFFECTS_GLASSHIT)
	return OP_OK

MSG_DEF(window/wiring, span_notice("You begin to wire %T% for electrochromic tinting."), span_infoplain(span_bold("%U%") + " begins to wire %T% for electrochromic tinting."))

/// A reinforced pane, not yet fastened in, not tinted already, is wired for tint with a length of cable.
/obj/structure/window/proc/can_polarize(datum/act/op/A) as num
	return read_once(reinf && state == 0) && !istype(src, /obj/structure/window/reinforced/polarized)

/obj/structure/window/proc/attackby_tool_done(datum/act/op/A) as num
	if(state != 0)
		return OP_OK
	play_sfx(src, SFX_ITEMS_DECONSTRUCT)
	var/obj/structure/window/reinforced/polarized/P = new(loc, dir)
	if(is_fulltile())
		P.set_fulltile(TRUE)
		P.set_icon_state("fwindow")
	P.set_max_integrity(max_integrity)
	P.update_integrity(get_integrity())
	P.state = state
	P.set_anchored(anchored)
	replace_with(src, P)

// Tool steps and weld repair: window_construction.dm.

/obj/structure/window/proc/hit(damage as num, sound_effect = 1 as num) as null
	if(damage < force_threshold || force_threshold < 0)
		return
	if(reinf) damage *= 0.5
	take_damage(damage, BRUTE, MELEE)
	return

/// Turning the pane changes which sides block air.
/obj/structure/window/proc/dir_changed_tiles(datum/act/notice/A) as null
	update_nearby_tiles(need_rebuild=1)

CAPABILITIES(/obj/structure/window)
	configure(atom_shielding(announce_bands = TRUE, damage_wear = "cracks"))
	setup(PROC_REF(window_setup))
	rotatable()
	extend(CAP_ROTATABLE, when(not(nameof(fulltile))))
	on_notice(/datum/notice/atom_dir_change, then(PROC_REF(dir_changed_tiles)))
	setup(PROC_REF(refresh_window_tiles))
	smoothing()
	rolls(nameof(tilt_sign), pick_one(list(-1, 1)))
	param(nameof(dir), pos = 1)
	param(nameof(constructed), pos = 2)
	op("bang", hand(), stance(I_HURT), label("Bang on"), then(PROC_REF(interaction_bang)))
	op("knock", hand(), stance(I_HELP, I_DISARM, I_GRAB), label("Knock"), then(PROC_REF(interaction_hand)))
	op("polarize", stack(/obj/item/stack/cable_coil, 1), priority(OP_PRIORITY_PART + 1), label("Wire for tinting"), when_proc(PROC_REF(can_polarize)), plays(SFX_EFFECTS_SPARKS1, at_start = TRUE), begins(MSG(window/wiring)), wait(2 SECONDS), then(PROC_REF(attackby_tool_done)))
	op("item", item(/obj/item), label("Use"), then(PROC_REF(interaction_item)))
	window_construction()
	op("tk_knock", tk(), label("Knock"), then(PROC_REF(interaction_tk)))
	// weld repair: a lit welder in the help stance mends a damaged window
	op("weld_repair", tool(TOOL_WELDER), stance(I_HELP), label("Repair the window"), priority(OP_PRIORITY_PART + 10), wait(4 SECONDS), costs(RES_FUEL, 1),
		needs(req_welder_lit(), req(PROC_REF(is_damaged), because = MSG(window/undamaged))), begins(MSG(start/interaction/window_repair)), says(MSG(interaction/window_repair)), then(PROC_REF(weld_repair)))

/// A window a player built (its constructor param).
/obj/structure/window/var/constructed = FALSE as num

/// Setup: a window insulates, and a player-built one starts loose.
/obj/structure/window/proc/window_setup() as null
	update_rad_insulation()

	//player-constructed windows
	if (constructed)
		set_anchored(FALSE)
		state = 0

	// If we started anchored we'll need to disable rotation

	ini_dir = dir


// neighbouring windows and tables re-smooth without it.
/obj/structure/window/on_destroy(force as num)
	set_density(FALSE)
	update_nearby_tiles()
	..()

/obj/structure/window/Move(atom/newloc, direct = 0 as num, movetime as num)
	var/ini_dir = dir
	update_nearby_tiles(need_rebuild=1)
	. = ..()
	set_dir(ini_dir)
	update_nearby_tiles(need_rebuild=1)

//checks if this window is full-tile one
/obj/structure/window/proc/is_fulltile() as num
	return fulltile

/obj/structure/window/is_between_turfs(turf/origin, turf/target)
	if(is_fulltile())
		return TRUE
	return ..()

/// Which way the sprite of a slim window leans as it takes damage, rolled once (1 or -1).
/obj/structure/window/var/tilt_sign = 1 as num

/// The glass: a slim one leans as it takes damage, a full tile joins its neighbours; silicate lays a white sheen over either.
/obj/structure/window/draw(datum/look/look)
	..()
	look_parts(look)

/obj/structure/window/proc/look_parts(datum/look/look) as null
	if(!is_fulltile())
		// Rotate the sprite somewhat so non-fulltiled windows can be seen as needing repair.
		look.effect(PROC_REF(window_tilt), LERP(0, 15, max_integrity ? get_integrity_damage() / max_integrity : 0) * tilt_sign)
		look.state("[basestate]")
		look.overlay(look_overlay_image(icon, "[basestate]", color = "#ffffff", alpha = silicate * 255 / 100), silicate > 0)
		return
	look.effect(PROC_REF(window_fulltile_flags))
	look.state("")
	if(length(connections) < 4)
		return
	look.shared_overlays(window_overlay_images(connections))
	if(silicate > 0)
		for(var/i = 1 to 4)
			look.overlay(look_overlay_image(icon, "[basestate][connections[i]]", dir = 1<<(i-1), color = "#ffffff", alpha = silicate * 255 / 100))

/// A slim window leans by `degrees`.
/obj/structure/window/proc/window_tilt(degrees as num) as null
	adjust_rotation(degrees)

/// A full tile does not stand on a border.
/obj/structure/window/proc/window_fulltile_flags() as null
	flags &= ~ON_BORDER // Removes ON_BORDER

/// The overlay images for a full-tile window in this state (doc/rewrite/init_and_turfs.md sec 3.5):
/// built once per (icon, basestate, corner connections, damage step, layer) and shared by every
/// window in that state. Read-only: callers pass it to add_overlay(), which copies.
/obj/structure/window/proc/window_overlay_images(list/connections /*: list(text) */) as /list /*returns: list(/image)*/
	var/ratio = CEILING(((max_integrity - get_integrity_damage()) / max_integrity) * 4, 1) * 25
	var/step = ratio > 75 ? 100 : ratio
	return CACHED_KEY(window_overlay_sets, "[icon]|[basestate]|[connections.Join(",")]|[step]|[initial(layer)]", icon, basestate, connections, step, initial(layer))

DECLARE_SHARED_CACHE(window_overlay_sets, GLOBAL_PROC_REF(build_window_overlay_sets), SC_NEVER) //: list(text = list(/image))

/// Builder for window_overlay_sets.
/proc/build_window_overlay_sets(icon, basestate, list/connections, ratio as num, layer) as /list /*returns: list(/image)*/
	var/list/images /*: list(/image) */ = list()
	for(var/i = 1 to 4)
		images += image(icon, "[basestate][connections[i]]", dir = 1<<(i-1))
	// Damage overlays.
	if(ratio <= 75)
		images += image(icon, "damage[ratio]", layer = layer + 0.1)
	return key_look_images(images)

/obj/structure/window/basic
	desc = "It looks thin and flimsy. A few knocks with... almost anything, really should shatter it."
	icon_state = "window"
	basestate = "window"
	glasstype = /obj/item/stack/material/glass
	maximal_heat = T0C + 100
	damage_per_fire_tick = 2.0
	max_integrity = 12.0
	force_threshold = 3

/obj/structure/window/basic/full
	icon_state = "window-full"
	max_integrity = 24
	fulltile = TRUE
	flags = NONE

/obj/structure/window/phoronbasic
	name = "phoron window"
	desc = "A borosilicate alloy window. It seems to be quite strong."
	basestate = "phoronwindow"
	icon_state = "phoronwindow"
	shardtype = /obj/item/material/shard/phoron
	glasstype = /obj/item/stack/material/glass/phoronglass
	maximal_heat = T0C + 2000
	damage_per_fire_tick = 1.0
	max_integrity = 40.0
	force_threshold = 5

/obj/structure/window/phoronbasic/full
	icon_state = "phoronwindow-full"
	max_integrity = 80
	fulltile = TRUE
	flags = NONE

/obj/structure/window/phoronreinforced
	name = "reinforced borosilicate window"
	desc = "A borosilicate alloy window, with rods supporting it. It seems to be very strong."
	basestate = "phoronrwindow"
	icon_state = "phoronrwindow"
	shardtype = /obj/item/material/shard/phoron
	glasstype = /obj/item/stack/material/glass/phoronrglass
	reinf = 1
	maximal_heat = T0C + 4000
	damage_per_fire_tick = 1.0 // This should last for 80 fire ticks if the window is not damaged at all. The idea is that borosilicate windows have something like ablative layer that protects them for a while.
	max_integrity = 80.0
	force_threshold = 10

/obj/structure/window/phoronreinforced/full
	icon_state = "phoronrwindow-full"
	max_integrity = 160
	fulltile = TRUE
	flags = NONE

/obj/structure/window/reinforced
	name = "reinforced window"
	desc = "It looks rather strong. Might take a few good hits to shatter it."
	icon_state = "rwindow"
	basestate = "rwindow"
	max_integrity = 40.0
	reinf = 1
	maximal_heat = T0C + 750
	damage_per_fire_tick = 2.0
	glasstype = /obj/item/stack/material/glass/reinforced
	force_threshold = 6

/obj/structure/window/reinforced/full
	icon_state = "rwindow-full"
	max_integrity = 80
	fulltile = TRUE
	flags = NONE

/obj/structure/window/reinforced/tinted
	name = "tinted window"
	desc = "It looks rather strong and opaque. Might take a few good hits to shatter it."
	icon_state = "twindow"
	basestate = "twindow"
	opacity = 1

/obj/structure/window/reinforced/tinted/frosted
	name = "frosted window"
	desc = "It looks rather strong and frosted over. Looks like it might take a few less hits then a normal reinforced window."
	icon_state = "fwindow"
	basestate = "fwindow"
	max_integrity = 30
	force_threshold = 5

/obj/structure/window/shuttle
	name = "shuttle window"
	desc = "It looks rather strong. Might take a few good hits to shatter it."
	icon = 'icons/obj/podwindows.dmi'
	icon_state = "window"
	basestate = "window"
	max_integrity = 40
	reinf = 1
	basestate = "w"
	dir = 5
	force_threshold = 7

/obj/structure/window/reinforced/polarized
	name = "electrochromic window"
	desc = "Adjusts its tint with voltage. Might take a few good hits to shatter it."
	var/id //: num|text|null

/obj/structure/window/reinforced/polarized/full
	icon_state = "rwindow-full"
	max_integrity = 80
	fulltile = TRUE
	flags = NONE

/obj/structure/window/reinforced/polarized/can_glasspassers_pass()
	// If the windows are currently tinted, they're blocking light from passing.
	// So, they should block stuff like lasers at that time.
	return opacity

/// The window's tint id: linked from the multitool's buffered tint button, else the one entered.
/obj/structure/window/reinforced/polarized/proc/window_id_entered(datum/act/op/A) as num
	var/mob/user = A.actor
	var/obj/item/multitool/MT = A.held?.get_multitool()
	if(istype(MT?.connectable(), /obj/machinery/button/windowtint))
		var/obj/machinery/button/windowtint/buffered_button = MT.connectable()
		src.id = buffered_button.id
		to_chat(user, span_notice("\The [src] is linked to \the [buffered_button] with ID '[id]'."))
		return OP_OK
	var/datum/request/R = A.answer
	if(!R)
		return OP_OK
	var/t = sanitizeSafe(R.value, MAX_NAME_LEN)
	if(t)
		src.id = t
		to_chat(user, span_notice("The new ID of \the [src] is '[id]'."))
	return OP_OK

/// No tint button is buffered in the multitool: the window asks for an id (and says the current one).
/obj/structure/window/reinforced/polarized/proc/asks_id(datum/act/op/A) as num
	var/obj/item/multitool/MT = A.held?.get_multitool()
	return !istype(MT?.connectable(), /obj/machinery/button/windowtint)

/obj/structure/window/reinforced/polarized/proc/id_question(datum/act/A) as text
	return id ? "The window's current ID is [id]. Enter the new ID for the window." : "Enter the new ID for the window."

CAPABILITIES(/obj/structure/window/reinforced/polarized)
	// a multitool programs the tint id while the window is loose: from a buffered tint button, else as asked
	op("program", tool(TOOL_MULTITOOL), wait(0), label("Program"), when(not(nameof(anchored))),
		asks(/datum/prompt/text, fields = list("title" = "name", "question" = computed(PROC_REF(id_question)), "default" = "id", "encode" = FALSE, "timeout" = 0), when_proc = PROC_REF(asks_id)),
		then(PROC_REF(window_id_entered)))

/obj/structure/window/reinforced/polarized/proc/toggle() as null
	if(opacity)
		animate(src, color="#FFFFFF", time=5)
		set_opacity(0)
	else
		animate(src, color="#222222", time=5)
		set_opacity(1)
	var/turf/T = get_turf(src)
	T.recalculate_directional_opacity()

/obj/machinery/button/windowtint
	name = "window tint control"
	icon = 'icons/obj/stationobjs.dmi'
	icon_state = "light0"
	desc = "A remote control switch for polarized windows."
	flags = WALL_ITEM
	var/range = 7 as num

/// Old attack_hand: tint or clear the polarized windows in range that share its id.
/obj/machinery/button/windowtint/proc/interaction_toggle(datum/act/op/A) as num
	toggle_tint()
	return OP_OK

/obj/machinery/button/windowtint/proc/toggle_tint() as null
	use_power(5)

	set_active(!active)

	for(var/obj/structure/window/reinforced/polarized/W in exterior_range(src,range))
		if (W.id == src.id || !W.id)
			W.toggle()

/obj/machinery/button/windowtint/power_change()
	. = ..()
	if(active && !powered(power_of(src).channel))
		toggle_tint()

/// The look (the draw sweep: from its template).
/obj/machinery/button/windowtint/draw(datum/look/look)
	..()
	look.state("light[active]")

/// The question a multitool asks of a button with no id yet.
/obj/machinery/button/windowtint/proc/id_question(datum/act/A) as text
	return "Enter an ID for \the [src]."

/// A multitool names a button that has no id yet (held throughout, still beside it), then stores it.
/obj/machinery/button/windowtint/proc/button_id_entered(datum/act/op/A) as num
	var/mob/user = A.actor
	var/datum/request/R = A.answer
	if(!R)
		return OP_OK
	var/new_id = sanitizeSafe(R.value, MAX_NAME_LEN)
	if(new_id)
		set_id(new_id)
		to_chat(user, span_notice("The new ID of \the [src] is '[id]'. To reset this, rebuild the control."))
		store_in_multitool(user, A.held)
	return OP_OK

/// A multitool stores a named button's id in its buffer.
/obj/machinery/button/windowtint/proc/id_stored(datum/act/op/A) as num
	store_in_multitool(A.actor, A.held)
	return OP_OK

/obj/machinery/button/windowtint/proc/store_in_multitool(mob/user, obj/item/multitool/multitool) as null
	if(id && istype(multitool))
		to_chat(user, span_notice("You store \the [src] ID ('[id]') in \the [multitool]'s buffer!"))
		rel_set(multitool, nameof(multitool.connectable), src)

MSG_DEF(windowtint/wires_cut, "You have cut the wires inside %T%.", "%U% has cut the wires inside %T%!")

CAPABILITIES(/obj/machinery/button/windowtint)
	configure(machine_rules(circuit_type = VARIANT(/obj/item/circuitboard/electrochromic), maintenance_flags = MACHINE_MAINT_PANEL))
	op("use_wirecutter", tool(TOOL_WIRECUTTER), label("Cut the wires"), wait(0), says(MSG(windowtint/wires_cut)), then(PROC_REF(wires_cut)))
	op("toggle", hand(), label("Toggle"), then(PROC_REF(interaction_toggle)))
	op("set_id", tool(TOOL_MULTITOOL), wait(0), label("Set ID"), when(not(nameof(id))),
		asks(/datum/prompt/text, fields = list("title" = "name", "question" = computed(PROC_REF(id_question)), "max_len" = MAX_NAME_LEN, "name_text" = TRUE, "encode" = FALSE, "timeout" = 0)),
		needs(req_is(nameof(id), FALSE, because = /datum/msg/req_silent)), then(PROC_REF(button_id_entered)))
	op("store_id", tool(TOOL_MULTITOOL), wait(0), label("Store ID"), when(nameof(id)), then(PROC_REF(id_stored)))

/// The cutters through an open panel: the wires come out and the button comes off the wall.
/obj/machinery/button/windowtint/proc/wires_cut(datum/act/op/A) as num
	var/obj/item/tool = A.held
	if(!panel_open)
		return OP_DECLINE // a shut panel: the cutters go on to the legacy tool handling, as before
	playsound(src, sounds_of(tool).use, 50, TRUE)
	new /obj/item/stack/cable_coil(get_turf(src), 5)
	dismantle()
	return OP_OK

/* moved this block to code\game\objects\items\weapons\rcd.dm
/obj/structure/window/rcd_values(mob/living/user, obj/item/rcd/the_rcd, passed_mode)
	switch(passed_mode)
		if(RCD_DECONSTRUCT)
			return rcd_value_entry(RCD_DECONSTRUCT, 5 SECONDS, RCD_SHEETS_PER_MATTER_UNIT * 5)

/obj/structure/window/rcd_act(mob/living/user, obj/item/rcd/the_rcd, passed_mode)
	switch(passed_mode)
		if(RCD_DECONSTRUCT)
			to_chat(user, span_notice("You deconstruct \the [src]."))
			spent(src, user)
			return TRUE
	return FALSE
*/

// === merged from window_vr.dm during hard-fork de-suffix (verified no override-order change) ===
/obj/structure/window/titanium
	name = "ti-glass window"
	desc = "A titanium alloy window, combining the strength of titanium with the transparency of glass. It seems to be very strong."
	basestate = "window"
	icon_state = "window"
	color = "#A7A3A6"
	shardtype = /obj/item/material/shard/titaniumglass
	glasstype = /obj/item/stack/material/glass/titanium
	reinf = 0
	maximal_heat = T0C + 5000
	damage_per_fire_tick = 1.0
	max_integrity = 100.0
	force_threshold = 10

/obj/structure/window/titanium/full
	icon_state = "window-full"
	max_integrity = 200
	fulltile = TRUE

/obj/structure/window/plastitanium
	name = "plastanium glass window"
	desc = "A plastitanium alloy window, combining the strength of plastitanium with the transparency of glass. It seems to be very strong."
	basestate = "window"
	icon_state = "window"
	color = "#676366"
	shardtype = /obj/item/material/shard/plastitaniumglass
	glasstype = /obj/item/stack/material/glass/plastitanium
	reinf = 0
	maximal_heat = T0C + 7000
	damage_per_fire_tick = 1.0
	max_integrity = 120.0
	force_threshold = 10

/obj/structure/window/plastitanium/full
	icon_state = "window-full"
	max_integrity = 250
	fulltile = TRUE

/obj/structure/window/reinforced/tinted/full
	icon_state = "window-full"
	fulltile = TRUE

/// Window shielding derives from its glass (the glasstype stack's material).
/obj/structure/window/proc/update_rad_insulation() as null
	var/obj/item/stack/material/stack_type /*: path /obj/item/stack/material */ = glasstype
	var/material_id = stack_type ? initial(stack_type.default_type) : MAT_GLASS
	set_rad_insulation(material_rad_insulation(material_id, is_fulltile() ? RAD_FULLTILE_WINDOW_THICKNESS_MM : RAD_WINDOW_THICKNESS_MM, RAD_VERY_LIGHT_INSULATION))

/obj/structure/window/proc/refresh_window_tiles() as null
	update_nearby_tiles(need_rebuild=1)
