/*
	Screen objects
	Todo: improve/re-implement

	Screen objects are only used for the hud and should not appear anywhere "in-game".
	They are used with the client/screen list and the screen_loc var.
	For more information, see the byond documentation on the screen_loc and screen vars.
*/
/atom/movable/screen
	name = ""
	icon = 'icons/mob/screen1.dmi'
	appearance_flags = TILE_BOUND|PIXEL_SCALE|NO_CLIENT_COLOR
	layer = LAYER_HUD_BASE
	plane = PLANE_PLAYER_HUD
	/// The object in the slot (a relation view, written with rel_set). Grabs or items, generally, but any datum will do.
	var/datum/master_ref = null
	/// A reference to the owner HUD, if any.
	//VAR_PRIVATE/datum/hud/hud = null //This SHOULD be converted to private eventually, but we're not there yet.
	var/datum/hud/hud	// A reference to the owner HUD, if any.

// L1 (doc/rewrite/lifecycle.md §2 phase 5, "release screens"): whichever
// client(s) it's shown on -- almost always exactly one, but this doesn't
// assume which -- instead of leaving a dangling ref in client.screen for
// the destroy transaction to null out later.
/atom/movable/screen/lifecycle_release_screen()
	for(var/client/C as anything in GLOB.clients)
		if(src in C.screen)
			C.screen -= src

/atom/movable/screen/proc/component_click(atom/movable/screen/component_button/component, params as text, mob/user) as null
	return

/atom/movable/screen/text
	icon = null
	icon_state = null
	mouse_opacity = 0
	screen_loc = "CENTER-7,CENTER-7"
	maptext_height = 480
	maptext_width = 480

/atom/movable/screen/inventory
	var/slot_id	/* The indentifier for the slot. It has nothing to do with ID cards. */ //: text|null
	/// The held item ghosted over the slot while the mouse is over it (green if it fits, red if not), else null.
	var/image/hover_overlay

/// The hovered slot shows the ghost of the active item.
/atom/movable/screen/inventory/draw(datum/look/look)
	..()
	look.overlay(hover_overlay)

/// The slot shows the ghost of the active item while the mouse is over it.
/atom/movable/screen/inventory/proc/slot_hovered(datum/act/input/A) as null
	if(A.entered)
		add_overlays()
	else
		set_hover_overlay(null)

/atom/movable/screen/close
	name = "close"

/// A storage closes through its own close(), so a type that does more on closing (an egg box or a cigarette pack shuts its lid) does it;
/// anything else with a grid (a machine) just closes the grid.
/atom/movable/screen/close/proc/storage_closed(datum/act/input/A) as num
	var/obj/master = master_ref
	if(istype(master, /obj/item/storage))
		var/obj/item/storage/S = master
		S.close(A.actor)
	else if(master)
		cell_grid_close(master, A.actor)
	return 1

/atom/movable/screen/item_action
	var/obj/item/owner

CAPABILITIES(/atom/movable/screen/item_action)
	ref_one(nameof(owner))
	click_on(PROC_REF(click_input))

/// The native Click's actor and arguments, handed over by the engine (click_on(), code/engine/lifeforms/input.dm).
/atom/movable/screen/item_action/proc/click_input(datum/act/input/A) as num
	return click_with_actor(A.actor, A.native["location"], A.native["control"], A.params)

/atom/movable/screen/item_action/click_with_actor(mob/user, location /*: /atom|text */, control as text, params as text)
	if(!user || !owner())
		return 1
	if(!user.checkClickCooldown())
		return

	if(user.stat || user.restrained() || user.has_status(STAT_STUNNED) || user.lying)
		return 1

	if(!(owner() in user))
		return 1

	owner().ui_action_click(user)
	return 1

/atom/movable/screen/grab
	name = "grab"

/// A click on the grab screen is the grab's own (s_click()).
/atom/movable/screen/grab/proc/grab_clicked(datum/act/input/A) as num
	var/obj/master = master_ref
	var/obj/item/grab/G = master
	G.s_click(src)
	return TRUE

// Screen grabs are clicked through grab_clicked() above; touches and items do nothing.
CAPABILITIES(/atom/movable/screen/grab)
	click_on(PROC_REF(grab_clicked))
	op("swallow", hand(), ungated(), label("Nothing"), then(TYPE_PROC_REF(/atom, op_swallow)))
	op("swallow_2", item(/obj/item), label("Nothing"), then(TYPE_PROC_REF(/atom, op_swallow)))

/// The hit areas of the zone-select doll, the one source for the HUD's click and for every window that draws the same doll
/// (the flavor text picker sends it as data). Each row is list(zone, x1, y1, x2, y2), pixels of the 32x32 art counted from the
/// bottom left. The first row containing the pixel wins, so the eyes and mouth come before the head they sit on.
GLOBAL_LIST_INIT(zone_sel_regions, list( //: list(tuple(text, num, num, num, num))
	list(O_MOUTH, 15, 23, 17, 24),
	list(O_EYES, 14, 26, 18, 26),
	list(O_EYES, 15, 25, 17, 27),
	list(BP_HEAD, 12, 23, 20, 30),
	list(BP_R_HAND, 8, 10, 11, 13),
	list(BP_GROIN, 12, 10, 20, 13),
	list(BP_L_HAND, 21, 10, 24, 13),
	list(BP_R_ARM, 8, 14, 11, 22),
	list(BP_TORSO, 12, 14, 20, 22),
	list(BP_L_ARM, 21, 14, 24, 22),
	list(BP_R_LEG, 10, 4, 15, 9),
	list(BP_L_LEG, 17, 4, 22, 9),
	list(BP_R_FOOT, 10, 1, 15, 3),
	list(BP_L_FOOT, 17, 1, 22, 3),
))

/proc/zone_sel_zone_at(icon_x as num, icon_y as num) as text
	for(var/list/region as anything in GLOB.zone_sel_regions)
		if(icon_x >= region[2] && icon_y >= region[3] && icon_x <= region[4] && icon_y <= region[5])
			return region[1]
	return null

/atom/movable/screen/zone_sel
	name = "damage zone"
	icon_state = "zone_sel"
	screen_loc = ui_zonesel
	var/selecting = BP_TORSO as text
	var/static/list/hover_overlays_cache = list() /* ALLOW(cache): overlay objects placed in vis_contents (pooled objects) */ //: list(text = /obj/effect/overlay/zone_sel)
	var/hovering_choice //: text


CAPABILITIES(/atom/movable/screen/zone_sel)
	hover(PROC_REF(zone_hovered))
	owns_many(nameof(hover_overlays_cache))
	click_on(PROC_REF(click_input))

/// The native Click's actor and arguments, handed over by the engine (click_on(), code/engine/lifeforms/input.dm).
/atom/movable/screen/zone_sel/proc/click_input(datum/act/input/A) as num
	return click_with_actor(A.actor, A.native["location"], A.native["control"], A.params)

/atom/movable/screen/zone_sel/click_with_actor(mob/user, location /*: /atom|text */, control as text, params as text)
	if(isobserver(user))
		return

	var/list/PL /*: list(text = text) */ = params2list(params)
	var/icon_x = text2num(PL["icon-x"])
	var/icon_y = text2num(PL["icon-y"])
	var/choice = get_zone_at(icon_x, icon_y)
	if(!choice)
		return 1

	return set_selected_zone(choice, user)

/atom/movable/screen/zone_sel/MouseMove(location /*: /atom|text */, control as text, params as text)
	var/datum/hud/owner = src.hud
	if(isobserver(owner?.mymob()))
		return

	return update_hover_position(params)

/atom/movable/screen/zone_sel/proc/update_hover_position(params) as null
	var/list/PL /*: list(text = text) */ = params2list(params)
	var/icon_x = text2num(PL["icon-x"])
	var/icon_y = text2num(PL["icon-y"])
	var/choice = get_zone_at(icon_x, icon_y)

	if(hovering_choice == choice)
		return
	vis_remove(src, hover_overlays_cache[hovering_choice])
	hovering_choice = choice

	if(!choice)
		return

	var/obj/effect/overlay/zone_sel/overlay_object = hover_overlays_cache[choice]
	if(!overlay_object)
		overlay_object = new
		overlay_object.set_icon_state("[choice]")
		rel_add(src, nameof(hover_overlays_cache), overlay_object, choice)
	vis_add(src, overlay_object)

/obj/effect/overlay/zone_sel
	icon = 'icons/mob/zone_sel.dmi'
	mouse_opacity = MOUSE_OPACITY_TRANSPARENT
	alpha = 128
	anchored = TRUE
	layer = LAYER_HUD_ABOVE
	plane = PLANE_PLAYER_HUD_ABOVE

/atom/movable/screen/zone_sel/proc/zone_hovered(datum/act/input/A) as null
	if(isobserver(A.actor))
		return
	if(A.entered)
		update_hover_position(A.params)
	else if(hovering_choice)
		vis_remove(src, hover_overlays_cache[hovering_choice])
		hovering_choice = null

/// The zone under a pixel of the doll (1-based, from the bottom left), or null.
/atom/movable/screen/zone_sel/proc/get_zone_at(icon_x as num, icon_y as num) as text
	return zone_sel_zone_at(icon_x, icon_y)

/atom/movable/screen/zone_sel/proc/set_selected_zone(choice as text, mob/user) as null
	if(isobserver(user))
		return
	if(choice != selecting)
		set_selecting(choice)
		if(ishuman(user?.client?.inspect_panel?.target()))
			user.client.inspect_panel.push()


/// The selected zone is drawn over the doll.
/atom/movable/screen/zone_sel/draw(datum/look/look)
	..()
	look.overlay(look_overlay_image('icons/mob/zone_sel.dmi', "[selecting]"))

CAPABILITIES(/atom/movable/screen)
	ref_one(nameof(hud))
	ref_one(nameof(master_ref), /datum)
	click_on(PROC_REF(screen_click_input))

/// The native Click's actor and arguments, handed over by the engine (click_on(), code/engine/lifeforms/input.dm). The click takes the default handling any
/// atom's does (the click router, input_resolve_click()), then the named HUD controls act on it.
/atom/movable/screen/proc/screen_click_input(datum/act/input/A) as num
	input_resolve_click(new /datum/input_event/click(A.actor, src, A.native["location"], A.native["control"], A.params))
	click_with_actor(A.actor, A.native["location"], A.native["control"], A.params)
	return TRUE

/// The named HUD controls act on the mob supplied by their native click boundary.
/atom/movable/screen/proc/click_with_actor(mob/user, location /*: /atom|text */, control as text, params as text) as num
	if(!user)	return 1
	if(user.operate_hud_control(src, location, control, params))
		return 1
	switch(name)
		if("toggle")
			if(user.hud_used.inventory_shown)
				user.hud_used.inventory_shown = 0
				client_screen_remove(user.client, user.hud_used.other)
			else
				user.hud_used.inventory_shown = 1
				client_screen_add(user.client, user.hud_used.other)

			user.hud_used.hidden_inventory_update()

		if("equip")
			if (istype(user.loc,/obj/mecha)) // stops inventory actions in a mech
				return 1
			if(ishuman(user))
				var/mob/living/carbon/human/H = user
				H.quick_equip()

		if("resist")
			if(isliving(user))
				var/mob/living/L = user
				L.resist()

		if("mov_intent")
			if(isliving(user))
				if(iscarbon(user))
					var/mob/living/carbon/C = user
					if(C.get_equipped_item(SLOT_ID_LEGCUFFED))
						to_chat(C, span_notice("You are legcuffed! You cannot run until you get [C.get_equipped_item(SLOT_ID_LEGCUFFED)] removed!"))
						C.set_m_intent(I_WALK)	//Just incase
						C.hud_used.move_intent.set_icon_state("walking")
						return 1
				var/mob/living/L = user
				switch(L.m_intent)
					if(I_RUN)
						L.set_m_intent(I_WALK)
						L.hud_used.move_intent.set_icon_state("walking")
					if(I_WALK)
						L.set_m_intent(I_RUN)
						L.hud_used.move_intent.set_icon_state("running")
		if("m_intent")
			if(!STATE_GET(user, mob_misc, m_int))
				switch(user.m_intent)
					if(I_RUN)
						STATE_SET(user, mob_misc, m_int, "13,14")
					if(I_WALK)
						STATE_SET(user, mob_misc, m_int, "14,14")
					if("face")
						STATE_SET(user, mob_misc, m_int, "15,14")
			else
				STATE_SET(user, mob_misc, m_int, null)
		if(I_WALK)
			user.m_intent = I_WALK
			STATE_SET(user, mob_misc, m_int, "14,14")
		if("face")
			user.m_intent = "face"
			STATE_SET(user, mob_misc, m_int, "15,14")
		if(I_RUN)
			user.m_intent = I_RUN
			STATE_SET(user, mob_misc, m_int, "13,14")
		if("Reset Machine")
			user.unset_machine()
		if("internal") //dear god this entire thing needs to be rewritten this is literally assaulting my eyes with how awful it is. FUCK.
			if(iscarbon(user))
				var/mob/living/carbon/C = user
				if(!C.stat && !C.has_status(STAT_STUNNED) && !C.has_status(STAT_PARALYZED) && !C.restrained())
					if(C.internal)
						rel_clear(C, nameof(C.internal)) // a relation: the tank stays in its inventory slot
						to_chat(C, span_notice("No longer running on internals."))
						if(hud_of(C)?.internals)
							hud_of(C)?.internals?.icon_state = "internal0"
					else

						var/no_mask
						if(!(C.get_equipped_item(SLOT_ID_MASK) && worn_of(C.get_equipped_item(SLOT_ID_MASK)).flags & AIRTIGHT))
							var/mob/living/carbon/human/H = C
							if(!(H.get_equipped_item(SLOT_ID_HEAD) && worn_of(H.get_equipped_item(SLOT_ID_HEAD)).flags & AIRTIGHT))
								no_mask = 1

						if(no_mask)
							to_chat(C, span_notice("You are not wearing a suitable mask or helmet."))
							return 1
						else
							var/list/nicename /*: list(text) */ = null
							var/list/tankcheck /*: list(/obj/item|/obj/item/tank|null) */ = null
							var/breathes = GAS_O2    //default, we'll check later
							var/list/tank_moles /*: list(null|num) */ = list()
							var/from = "on"

							if(ishuman(C))
								var/mob/living/carbon/human/H = C
								breathes = H.species.breath_type
								nicename = list ("suit", "back", "belt", "right hand", "left hand", "left pocket", "right pocket")
								tankcheck = list (H.get_equipped_item(SLOT_ID_SUIT_STORAGE), C.get_equipped_item(SLOT_ID_BACK), H.get_equipped_item(SLOT_ID_BELT), C.get_equipped_item(SLOT_ID_HAND_R), C.get_equipped_item(SLOT_ID_HAND_L), H.get_equipped_item(SLOT_ID_POCKET_L), H.get_equipped_item(SLOT_ID_POCKET_R))
							else
								nicename = list("right hand", "left hand", "back")
								tankcheck = list(C.get_equipped_item(SLOT_ID_HAND_R), C.get_equipped_item(SLOT_ID_HAND_L), C.get_equipped_item(SLOT_ID_BACK))

							// Rigs are a fucking pain since they keep an air tank in nullspace.
							var/obj/item/rig/Rig = C.get_rig()
							if(Rig)
								if(Rig.air_supply && !Rig.offline)
									from = "in"
									nicename |= "hardsuit"
									tankcheck |= Rig.air_supply

							var/obj/item/clothing/suit/space/void/Void = C.get_voidsuit()
							if(Void && Void.tank)
								from = "in"
								nicename |= "hardsuit"
								tankcheck |= Void.tank

							for(var/i=1, i<tankcheck.len+1, ++i)
								if(istype(tankcheck[i], /obj/item/tank))
									var/obj/item/tank/t = tankcheck[i]
									if (!isnull(t.manipulated_by) && t.manipulated_by != C.real_name && findtext(t.desc,breathes))
										tank_moles.Add(t.air_contents.total_moles())	//Someone messed with the tank and put unknown gasses
										continue					//in it, so we're going to believe the tank is what it says it is
									switch(breathes)
																		//These tanks we're sure of their contents
										if(GAS_N2) 							//So we're a bit more picky about them.

											if(LINDA_GAS_AMT(t.air_contents, GAS_N2) && !LINDA_GAS_AMT(t.air_contents, GAS_O2))
												tank_moles.Add(LINDA_GAS_AMT(t.air_contents, GAS_N2))
											else
												tank_moles.Add(0)

										if (GAS_O2)
											if(LINDA_GAS_AMT(t.air_contents, GAS_O2) && !LINDA_GAS_AMT(t.air_contents, GAS_PHORON))
												tank_moles.Add(LINDA_GAS_AMT(t.air_contents, GAS_O2))
											else
												tank_moles.Add(0)

										// No races breath this, but never know about downstream servers.
										if (GAS_CO2)
											if(LINDA_GAS_AMT(t.air_contents, GAS_CO2) && !LINDA_GAS_AMT(t.air_contents, GAS_PHORON))
												tank_moles.Add(LINDA_GAS_AMT(t.air_contents, GAS_CO2))
											else
												tank_moles.Add(0)

										// And here's for the Vox
										if (GAS_PHORON)
											if(LINDA_GAS_AMT(t.air_contents, GAS_PHORON) && !LINDA_GAS_AMT(t.air_contents, GAS_O2))
												tank_moles.Add(LINDA_GAS_AMT(t.air_contents, GAS_PHORON))
											else
												tank_moles.Add(0)

										// Grunts rejoice!
										if (GAS_CH4)
											if(LINDA_GAS_AMT(t.air_contents, GAS_CH4) && !LINDA_GAS_AMT(t.air_contents, GAS_O2))
												tank_moles.Add(LINDA_GAS_AMT(t.air_contents, GAS_CH4))
											else
												tank_moles.Add(0)

								else
									//no tank so we set contents to 0
									tank_moles.Add(0)

							//Alright now we know the contents of the tanks so we have to pick the best one.

							var/best = 0
							var/bestcontents = 0
							for(var/i=1, i <  tank_moles.len + 1 , ++i)
								if(!tank_moles[i])
									continue
								if(tank_moles[i] > bestcontents)
									best = i
									bestcontents = tank_moles[i]

							//We've determined the best container now we set it as our internals

							if(best)
								to_chat(C, span_notice("You are now running on internals from [tankcheck[best]] [from] your [nicename[best]]."))
								rel_set(C, nameof(C.internal), tankcheck[best])

							if(C.internal)
								if(hud_of(C)?.internals)
									hud_of(C)?.internals?.icon_state = "internal1"
							else
								to_chat(C, span_notice("You don't have a[breathes==GAS_O2 ? "n " + GAS_O2 : addtext(" ",breathes)] tank."))

		if("pull")
			user.stop_pulling()
		if("throw")
			if(!user.stat && isturf(user.loc) && !user.restrained())
				user.toggle_throw_mode()
		if("drop")
			if(user.client)
				user.client.drop_item()
		if("autowhisper")
			if(isliving(user))
				var/mob/living/u = user
				u.toggle_autowhisper()
		if("autowhisper mode")
			if(isliving(user))
				var/mob/living/u = user
				u.autowhisper_mode()
		if("check known languages")
			user.check_languages()
		if("set pose")
			if(ishuman(user))
				var/mob/living/carbon/human/u = user
				u.pose()

		if("move upwards")
			user.up()
		if("Move Up") // AI version
			user.zMove(UP)

		if("move downwards")
			user.down()
		if("Move Down") // AI version
			user.zMove(DOWN)

		if("use held item on self")
			var/atom/movable/screen/useself/s = src
			if(ishuman(user))
				var/mob/living/carbon/human/u = user
				var/obj/item/active_item = u.get_active_hand()
				if(active_item)
					s.can_use(u,active_item)
				else
					to_chat(user, span_notice("You're not holding anything to use. You need to have something in your active hand to use it."))

		if("shadekin status")
			var/turf/T = get_turf(user)
			if(T)
				var/darkness = round(1 - T.get_lumcount(),0.1)
				to_chat(user,span_notice(span_bold("Darkness:") + " [darkness]"))
			var/mob/living/H = user
			if(ismob(H))
				var/datum/shadekin/SK = H.get_shadekin_state()
				if(SK)
					to_chat(user,span_notice(span_bold("Energy:") + " [SK.shadekin_get_energy()]"))

		if("glamour")
			var/mob/living/carbon/human/H = user
			if(istype(H))
				to_chat(user,span_notice(span_bold("Energy:") + " [H.species.lleill_energy]/[H.species.lleill_energy_max]"))

		if("danger level")
			var/mob/living/carbon/human/H = user
			var/datum/xenochimera/xc = H.get_xenochimera_state()
			if(xc)
				if(xc.feral > 50)
					to_chat(user, span_warning("You are currently <b>completely feral.</b>"))
				else if(xc.feral > 10)
					to_chat(user, span_warning("You are currently <b>crazed and confused.</b>"))
				else if(xc.feral > 0)
					to_chat(user, span_warning("You are currently <b>acting on instinct.</b>"))
				else
					to_chat(user, span_notice("You are currently <b>calm and collected.</b>"))
				if(xc.feral > 0)
					var/feral_passing = TRUE
					if(H.current_pain() > min(60, nutrition_of(H)/10))
						to_chat(user, span_warning("Your pain prevents you from regaining focus."))
						feral_passing = FALSE
					if(xc.feral + nutrition_of(H) < 150)
						to_chat(user, span_warning("Your hunger prevents you from regaining focus."))
						feral_passing = FALSE
					if(H.status_units(STAT_JITTERY) >= 100)
						to_chat(user, span_warning("Your jitterness prevents you from regaining focus."))
						feral_passing = FALSE
					if(feral_passing)
						var/turf/T = get_turf(H)
						if(T.get_lumcount() <= 0.1)
							to_chat(user, span_notice("You are slowly calming down in darkness' safety..."))
						else if(isbelly(H.loc)) // Safety message for if inside a belly.
							to_chat(user, span_notice("You are slowly calming down within the darkness of something's belly, listening to their body as it moves around you. ...safe..."))
						else
							to_chat(user, span_notice("You are slowly calming down... But safety of darkness is much preferred."))
				else
					if(nutrition_of(H) < 150)
						to_chat(user, span_warning("Your hunger is slowly making you unstable."))

		if("Reconstructing Form") // Allow Viewing Reconstruction Timer + Hatching for 'chimera
			var/mob/living/carbon/human/H = user
			var/datum/xenochimera/xc = H.get_xenochimera_state()
			if(xc) // If you're somehow able to click this while not a chimera, this should prevent weird runtimes. Will need changing if regeneration is ever opened to non-chimera using the same alert.
				if(xc.revive_ready == REVIVING_NOW)
					to_chat(user, span_notice("We are currently reviving, and will be done in [round((xc.revive_finished - world.time) / 10)] seconds, or [round(((xc.revive_finished - world.time) * 0.1) / 60)] minutes."))
				else if(xc.revive_ready == REVIVING_DONE)
					to_chat(user, span_warning("You should have a notification + alert for this! Bug report that this is still here!"))

		if("Ready to Hatch") // Allow Viewing Reconstruction Timer + Hatching for 'chimera
			var/mob/living/carbon/human/H = user
			var/datum/xenochimera/xc = H.get_xenochimera_state()
			if(xc) // If you're somehow able to click this while not a chimera, this should prevent weird runtimes. Will need changing if regeneration is ever opened to non-chimera using the same alert.
				if(xc.revive_ready == REVIVING_DONE) // Sanity check.
					H.hatch() // Hatch.
	return 1

CAPABILITIES(/atom/movable/screen/inventory)
	hover(PROC_REF(slot_hovered))
	click_on(PROC_REF(click_input))
	// A click on a slot where its item shows no pixels lands on the slot, not the item: a double click there is the item's own, and
	// the slot's click is held for it only when the item tells a double click apart.
	double_click_on(PROC_REF(slot_double_clicked), via = PROC_REF(slot_item_for))

/// The item in this slot for `user` (what a double click on the slot stands for), or null.
/atom/movable/screen/inventory/proc/slot_item_for(mob/user) as /obj/item
	return (user && slot_id) ? user.get_equipped_item(slot_id) : null

/// A double click on the slot is the double click of the item in it: its own double_click_on() entry answers (the click held for it is then dropped).
/atom/movable/screen/inventory/proc/slot_double_clicked(datum/act/input/A) as num|text
	var/obj/item/I = slot_item_for(A.actor)
	if(!I)
		return INPUT_FALLTHROUGH
	var/took = input_dispatch(I, A.actor, INPUT_DOUBLE_CLICK, A.params, null, FALSE, A.native)
	log_input("Input: [key_name(A.actor)] double-clicked the [name] slot: the double click of [I] ([I.type]) in it, [took ? "taken by its entry" : "not taken"]")
	return took ? TRUE : INPUT_FALLTHROUGH

/// The native Click's actor and arguments, handed over by the engine (click_on(), code/engine/lifeforms/input.dm). A plain right click on a slot whose item
/// is a container is the item's own right click (it toggles its grid).
/atom/movable/screen/inventory/proc/click_input(datum/act/input/A) as num
	if(input_click_right_plain(A.params))
		var/obj/item/in_slot = slot_item_for(A.actor)
		if(in_slot && in_slot.input_right_click(A.actor, A.params))
			log_input("Input: [key_name(A.actor)] right-clicked the [name] slot: the right click of [in_slot] ([in_slot.type]) in it.")
			return TRUE
	return click_with_actor(A.actor, A.native["location"], A.native["control"], A.params)

/atom/movable/screen/inventory/click_with_actor(mob/user, location /*: /atom|text */, control as text, params as text)
	if(!user)
		return 1
	// At this point in client Click() code we have passed the 1/10 sec check and little else
	// We don't even know if it's a middle click
	if(!user.checkClickCooldown())
		return 1
	if(user.stat || user.has_status(STAT_PARALYZED) || user.has_status(STAT_STUNNED) || user.has_status(STAT_WEAKENED))
		return 1
	if (istype(user.loc,/obj/mecha)) // stops inventory actions in a mech
		return 1
	switch(name)
		if("r_hand")
			if(iscarbon(user))
				var/mob/living/carbon/C = user
				C.activate_hand("r")
		if("l_hand")
			if(iscarbon(user))
				var/mob/living/carbon/C = user
				C.activate_hand("l")
		if("swap")
			user.swap_hand()
		if("hand")
			user.swap_hand()
		else
			user.attack_ui(slot_id)
	return 1

// Hand slots are special: the handcuffs overlay, and a grey slot while the hand cannot be used
CAPABILITIES(/atom/movable/screen/inventory/hand)
	tooltip(PROC_REF(hand_tooltip))

/// Why the owner's hand in this slot cannot be used: a missing, dead or injured limb (kept on the human, tracked) or handcuffs; null while it works.
/atom/movable/screen/inventory/hand/proc/unusable_reason() as text
	var/datum/hud/owner_hud_now = src.hud
	var/mob/M = owner_hud_now?.mymob()
	if(!iscarbon(M))
		return null
	var/mob/living/carbon/C = M
	if(C.get_equipped_item(SLOT_ID_HANDCUFFED))
		return "Your hands are cuffed."
	if(!ishuman(C))
		return null
	var/mob/living/carbon/human/H = C
	return (owner_hud_now.l_hand_hud_object == src) ? H.hand_off_l : H.hand_off_r

/// The tooltip the hovering mob sees (tooltip(), code/engine/lifeforms/input.dm): the reason the hand is greyed, nothing while it works.
/atom/movable/screen/inventory/hand/proc/hand_tooltip(mob/user) as /list /*returns: list(null|text)*/
	var/reason = unusable_reason()
	return isnull(reason) ? null : list(name, reason)

/// The handcuff overlay shows while the owner's mob wears handcuffs (the draw hears the mob's slot changes); an unusable hand is drawn grey and faint (the colour matrix scales alpha).
/atom/movable/screen/inventory/hand/draw(datum/look/look)
	..()
	var/datum/hud/owner_hud_now = src.hud // the relation itself: setting it redraws the hand
	if(!owner_hud_now)
		return
	var/mob/M = owner_hud_now.mymob()
	look.watch(owner_hud_now)
	look.watch(M)
	var/unusable = !isnull(unusable_reason())
	look.color = unusable ? HAND_UNUSABLE_COLOR : owner_hud_now.ui_color
	if(!iscarbon(M))
		return
	var/mob/living/carbon/C = M
	if(C.get_equipped_item(SLOT_ID_HANDCUFFED))
		look.overlay(look_overlay_image('icons/mob/screen_gen.dmi', (owner_hud_now.l_hand_hud_object == src) ? "l_hand_hud_handcuffs" : "r_hand_hud_handcuffs"))

// PIP stuff
/atom/movable/screen/component_button
	var/atom/movable/screen/parent

CAPABILITIES(/atom/movable/screen/component_button)
	ref_one(nameof(parent))
	param(nameof(parent), pos = 1)
	click_on(PROC_REF(click_input))

/// The native Click's actor and arguments, handed over by the engine (click_on(), code/engine/lifeforms/input.dm).
/atom/movable/screen/component_button/proc/click_input(datum/act/input/A) as num
	if(parent())
		parent().component_click(src, A.native["location"], A.actor)
	return TRUE

// Character setup stuff
/atom/movable/screen/setup_preview

	var/datum/preferences/pref

// Background 'floor'
/atom/movable/screen/setup_preview/pm_helper
	icon = null
	icon_state = null
	appearance_flags = PLANE_MASTER
	plane = PLANE_EMISSIVE
	alpha = 0

/atom/movable/screen/setup_preview/bg
	mouse_over_pointer = MOUSE_HAND_POINTER

CAPABILITIES(/atom/movable/screen/setup_preview/bg)
	click_on(PROC_REF(bg_clicked))

/// A click on the backdrop steps the character preview to the next background.
/atom/movable/screen/setup_preview/bg/proc/bg_clicked(datum/act/input/A) as num
	// migrated bgstate
	if(pref())
		// bgstate_options moved onto the pref subtype as bgstate_choices.
		// Cast through the typed local rather than reaching the subtype member with `:`;
		// the `:` operator skips compile-time validation (CLAUDE.md §6b).
		var/datum/preference/text/human/bgstate/bg_pref = GLOB.preference_entries[/datum/preference/text/human/bgstate]
		var/list/options /*: list(text) */ = bg_pref?.bgstate_choices
		pref().update_preference_by_type(/datum/preference/text/human/bgstate, next_in_list(pref().read_preference(/datum/preference/text/human/bgstate), options))
		pref().update_preview_icon_lazy()
	return TRUE

/**
 * This object holds all the on-screen elements of the mapping unit.
 * It has a decorative frame and onscreen buttons. The map itself is drawn
 * using a white mask and multiplying the mask against it to crop it to the
 * size of the screen. This is not ideal, as filter() is faster, and has
 * alpha masks, but the alpha masks it has can't be animated, so the 'ping'
 * mode of this device isn't possible using that technique.
 *
 * The markers use that technique, though, so at least there's that.
 */
/atom/movable/screen/movable/mapper_holder
	name = "gps unit"
	icon = null
	icon_state = ""
	screen_loc = "CENTER,CENTER"
	alpha = 255
	appearance_flags = KEEP_TOGETHER
	mouse_opacity = 1
	plane = PLANE_HOLOMAP

	var/running = FALSE as num

	var/atom/movable/screen/mapper/mask_full/mask_full
	var/atom/movable/screen/mapper/mask_ping/mask_ping
	var/atom/movable/screen/mapper/bg/bg

	var/atom/movable/screen/mapper/frame/frame
	var/atom/movable/screen/mapper/powbutton/powbutton
	var/atom/movable/screen/mapper/mapbutton/mapbutton

	var/obj/item/mapping_unit/owner
	var/atom/movable/screen/mapper/extras_holder/extras_holder

CAPABILITIES(/atom/movable/screen/movable/mapper_holder)
	after_init(0, then(PROC_REF(lay_out_layers))) // its layers are stacked once Initialize() returns (relations proposal D11)
	ref_one(nameof(owner))
	ref_one(nameof(extras_holder))
	setup(PROC_REF(prepare_mapper_frame))
	owns_one(nameof(mask_full), starts = /atom/movable/screen/mapper/mask_full)
	owns_one(nameof(mask_ping), starts = /atom/movable/screen/mapper/mask_ping)
	owns_one(nameof(bg), starts = /atom/movable/screen/mapper/bg)
	owns_one(nameof(frame), starts = /atom/movable/screen/mapper/frame)
	owns_one(nameof(powbutton), starts = /atom/movable/screen/mapper/powbutton)
	owns_one(nameof(mapbutton), starts = /atom/movable/screen/mapper/mapbutton)
	param(nameof(owner), pos = 1)

/atom/movable/screen/movable/mapper_holder/proc/prepare_mapper_frame() as null

	frame.set_icon_state(initial(frame.icon_state)+owner().hud_frame_hint)


/// The vis_contents layout is: this(frame, extras_holder(), mask(bg(map))); bg is set to BLEND_MULTIPLY against the mask to crop it.
/atom/movable/screen/movable/mapper_holder/proc/lay_out_layers(datum/act/timer/A) as null
	vis_add(mask_full, bg)
	vis_add(mask_ping, bg)
	vis_add(frame, list(powbutton, mapbutton))
	vis_add(src, frame)

/atom/movable/screen/movable/mapper_holder/proc/update(atom/movable/screen/mapper/map, atom/movable/screen/mapper/extras_holder/extras, ping = FALSE as num) as null
	if(!running)
		set_running(TRUE)
		if(ping)
			vis_add(src, mask_ping)
		else
			vis_add(src, mask_full)

	vis_clear(bg)
	vis_add(bg, map)

	if(extras && !extras_holder())
		rel_set(src, nameof(extras_holder), extras)
		vis_add(src, extras_holder())
	if(!extras && extras_holder())
		vis_remove(src, extras_holder())
		rel_clear(src, nameof(extras_holder))

/atom/movable/screen/movable/mapper_holder/proc/powerClick() as null
	if(running)
		off()
	else
		on()

/atom/movable/screen/movable/mapper_holder/proc/mapClick() as null
	if(owner())
		if(running)
			off()
		owner().pinging = !owner().pinging
		on()

/atom/movable/screen/movable/mapper_holder/proc/off(inform = TRUE as num) as null
	frame.powered = FALSE
	vis_clear(bg)
	vis_remove(src, list(mask_ping, mask_full, extras_holder()))
	rel_clear(src, nameof(extras_holder))
	set_running(FALSE)
	if(inform)
		owner().stop_updates()

/atom/movable/screen/movable/mapper_holder/proc/on(inform = TRUE as num) as null
	frame.powered = TRUE
	if(inform)
		owner().start_updates()

// Prototype
/atom/movable/screen/mapper
	plane = PLANE_HOLOMAP
	mouse_opacity = 0
	var/atom/movable/screen/movable/mapper_holder/parent

CAPABILITIES(/atom/movable/screen/mapper)
	setup(PROC_REF(link_parent))
	ref_one(nameof(parent))

/atom/movable/screen/mapper/proc/link_parent() as null
	rel_set(src, nameof(parent), loc)

// Holds the actual map image
/atom/movable/screen/mapper/map
	var/offset_x = 32 as num
	var/offset_y = 32 as num

// I really wish I could use filters for this instead of this multiplication-masking technique
// but alpha filters can't be animated, which means I can't use them for the 'sonar ping' mode.
// If filters start supporting animated icons in the future (for the alpha mask filter),
// you should definitely replace these with that technique instead.
/atom/movable/screen/mapper/mask_full
	icon = 'icons/effects/64x64.dmi'
	icon_state = "mapper_mask"

/atom/movable/screen/mapper/mask_ping
	icon = 'icons/effects/64x64.dmi'
	icon_state = "mapper_ping"

/atom/movable/screen/mapper/bg
	icon = 'icons/effects/64x64.dmi'
	icon_state = "mapper_bg"

	blend_mode = BLEND_MULTIPLY
	appearance_flags = KEEP_TOGETHER

// Frame/deco components
/atom/movable/screen/mapper/frame
	icon = 'icons/effects/gpshud.dmi'
	icon_state = "frame"
	plane = PLANE_HOLOMAP_FRAME
	pixel_x = -18
	pixel_y = -29
	mouse_opacity = 1
	vis_flags = VIS_INHERIT_ID
	/// The power light shows while the unit runs.
	var/powered = FALSE as num

/atom/movable/screen/mapper/frame/draw(datum/look/look)
	..()
	look.overlay("powlight", when = powered)

/atom/movable/screen/mapper/powbutton
	icon = 'icons/effects/gpshud.dmi'
	icon_state = "powbutton"
	plane = PLANE_HOLOMAP_FRAME
	mouse_opacity = 1

CAPABILITIES(/atom/movable/screen/mapper/powbutton)
	click_on(PROC_REF(click_input))

/// The native Click's actor and arguments, handed over by the engine (click_on(), code/engine/lifeforms/input.dm).
/atom/movable/screen/mapper/powbutton/proc/click_input(datum/act/input/A) as num
	return click_with_actor(A.actor)

/atom/movable/screen/mapper/powbutton/click_with_actor(mob/user, location /*: /atom|text */, control as text, params as text)
	if(!user.checkClickCooldown())
		return TRUE
	if(user.stat || user.has_status(STAT_PARALYZED) || user.has_status(STAT_STUNNED) || user.has_status(STAT_WEAKENED))
		return TRUE
	if(istype(user.loc,/obj/mecha)) // stops inventory actions in a mech
		return TRUE
	parent().powerClick()
	flick("powClick",src)
	user << get_sfx(SFX_BUTTON)
	return TRUE

/atom/movable/screen/mapper/mapbutton
	icon = 'icons/effects/gpshud.dmi'
	icon_state = "mapbutton"
	plane = PLANE_HOLOMAP_FRAME
	mouse_opacity = 1

CAPABILITIES(/atom/movable/screen/mapper/mapbutton)
	click_on(PROC_REF(click_input))

/// The native Click's actor and arguments, handed over by the engine (click_on(), code/engine/lifeforms/input.dm).
/atom/movable/screen/mapper/mapbutton/proc/click_input(datum/act/input/A) as num
	return click_with_actor(A.actor)

/atom/movable/screen/mapper/mapbutton/click_with_actor(mob/user, location /*: /atom|text */, control as text, params as text)
	if(!user.checkClickCooldown())
		return TRUE
	if(user.stat || user.has_status(STAT_PARALYZED) || user.has_status(STAT_STUNNED) || user.has_status(STAT_WEAKENED))
		return TRUE
	if(istype(user.loc,/obj/mecha)) // stops inventory actions in a mech
		return TRUE
	parent().mapClick()
	flick("mapClick",src)
	user << get_sfx(SFX_BUTTON)
	return TRUE

// Markers are 16x16, people have apparently settled on centering them on the 8,8 pixel
/atom/movable/screen/mapper/marker
	icon = 'icons/holomap_markers.dmi'
	plane = PLANE_HOLOMAP_ICONS

	var/offset_x = -8 as num
	var/offset_y = -8 as num

// Holds markers in its vis_contents. It uses an alpha filter to crop them to the HUD screen size
/atom/movable/screen/mapper/extras_holder
	icon = null
	icon_state = null
	plane = PLANE_HOLOMAP_ICONS
	appearance_flags = KEEP_TOGETHER

// Begin TGMC Ammo HUD Port
/atom/movable/screen/ammo
	name = "ammo"
	icon = 'icons/mob/screen_ammo.dmi'
	icon_state = "ammo"
	screen_loc = ui_ammo_hud1
	var/warned = FALSE as num
	/// The icon_state of the loaded-rounds light (null while the magazine is empty).
	var/ammo_state //: text|null
	/// The icon_state of the empty-magazine light (null until the empty flash has played).
	var/empty_state //: text|null
	/// The round count shown as digits.
	var/rounds_text as text|null
	var/static/list/ammo_screen_loc_list = list(ui_ammo_hud1, ui_ammo_hud2, ui_ammo_hud3 ,ui_ammo_hud4) //: list(text)
	/// The gun this hud reports (a relation view)
	var/obj/item/gun/our_gun

CAPABILITIES(/atom/movable/screen/ammo)
	ref_one(nameof(our_gun))
	click_on(PROC_REF(firemode_clicked))

/atom/movable/screen/ammo/proc/firemode_clicked(datum/act/input/A) as num
	var/mob/user = A.actor
	if(!user.checkClickCooldown())
		return TRUE
	if(user.stat || user.has_status(STAT_PARALYZED) || user.has_status(STAT_STUNNED) || user.has_status(STAT_WEAKENED))
		return TRUE
	if(istype(user.loc,/obj/mecha)) // stops inventory actions in a mech
		return TRUE
	var/obj/item/gun/gun = our_gun
	if(!gun)
		return TRUE
	gun.switch_firemodes(user)
	return TRUE

/atom/movable/screen/ammo/proc/add_hud(mob/living/user, obj/item/gun/G) as null

	if(!user?.client)
		return

	if(!G)
		CRASH("/atom/movable/screen/ammo/proc/add_hud() has been called from [src] without the required param of G")

	// start
	if(!G.hud_enabled)
		return

	if(!G.has_ammo_counter())
		return

	client_screen_add(user.client, src)

/atom/movable/screen/ammo/proc/remove_hud(mob/user) as null
	client_screen_remove(user.client, src)

/atom/movable/screen/ammo/proc/update_hud(mob/user, obj/item/gun/G) as null
	if(!user?.client?.screen.Find(src))
		return

	if(!G || !istype(G) || !G.has_ammo_counter() || !G.get_ammo_type() || isnull(G.get_ammo_count()))
		remove_hud(user)
		return

	var/list/ammo_type = G.get_ammo_type()
	var/rounds = G.get_ammo_count()

	var/hud_state = ammo_type[1]
	var/hud_state_empty = ammo_type[2]

	if(rounds == 0)
		set_ammo_state(null)
		if(warned)
			set_empty_state(hud_state_empty)
		else
			set_empty_state(null)
			warned = TRUE
			var/atom/movable/screen/ammo/F = new /atom/movable/screen/ammo(src)
			F.set_icon_state("frame")
			client_screen_add(user.client, F)
			flick("[hud_state_empty]_flash", F)
			after(src, 2 SECONDS, PROC_REF(end_empty_flash), with = list(user, F, hud_state_empty), keeps_dead = TRUE)
	else
		warned = FALSE
		set_empty_state(null)
		set_ammo_state(hud_state)

	set_rounds_text(num2text(rounds))

/// The ammo counter: the empty or loaded light, then the round digits (ones, tens, hundreds; over 999 shows 999).
/atom/movable/screen/ammo/draw(datum/look/look)
	..()
	look.overlay(empty_state)
	look.overlay(ammo_state)
	if(isnull(rounds_text))
		return
	var/rounds = rounds_text
	switch(length(rounds))
		if(1)
			look.overlay("o[rounds[1]]")
		if(2)
			look.overlay("o[rounds[2]]")
			look.overlay("t[rounds[1]]")
		if(3)
			look.overlay("o[rounds[3]]")
			look.overlay("t[rounds[2]]")
			look.overlay("h[rounds[1]]")
		else //"0" is still length 1 so this means it's over 999
			look.overlay("o9")
			look.overlay("t9")
			look.overlay("h9")

//Invesitgating a runtime made me discover that all simplemobs have HUD on hands set to themselves
//Which cause this original code to die because the mob does not have a mymob var...
//So yeah this is why we now check if it is type of mob first...
//Is this pretty? Fuck no, but its how i know to fix it -shark
//Oh also the swap button on simple mob hands has hud set to null so we also need to catch that.
/atom/movable/screen/inventory/proc/add_overlays() as null
	if(!owner_hud()) //Simplemob swap hands button has this set to null :)
		return
	var/mob/user
	if(ismob(owner_hud())) //Simplemob hands directly reference the mob in hud, dont ask me.
		user = owner_hud()
	else
		user = owner_hud().mymob() //original intended behaviour
	if(owner_hud() && user && slot_id)

		var/obj/item/holding = user.get_active_hand()

		if(!holding || user.get_equipped_item(slot_id))
			return

		var/image/item_overlay = image(holding)
		item_overlay.alpha = 92

		if(holding.equip_refusal(user, slot_id))
			item_overlay.color = "#ff0000"
		else
			item_overlay.color = "#00ff00"

		set_hover_overlay(item_overlay)

/atom/movable/screen/ammo/proc/end_empty_flash(mob/user, atom/movable/screen/ammo/F, empty_light_state) as null
	if(user?.client)
		client_screen_remove(user.client, F)
	spent(F, user)
	set_empty_state(empty_light_state)

/// The hud this screen object belongs to (a relation view: null once that is deleted).
/atom/movable/screen/proc/owner_hud() as /datum/hud
	return hud

/// The item this button acts for (a relation view: null once that is deleted).
/atom/movable/screen/item_action/proc/owner() as /obj/item
	return owner

/// The screen object this button belongs to (a relation view: null once that is deleted).
/atom/movable/screen/component_button/proc/parent() as /atom/movable/screen
	return parent

/// The preferences this preview shows (a relation view: null once that is deleted).
/atom/movable/screen/setup_preview/proc/pref() as /datum/preferences
	return pref

/// The mapping unit this holder shows (a relation view: null once that is deleted).
/atom/movable/screen/movable/mapper_holder/proc/owner() as /obj/item/mapping_unit
	return owner

/// The extras overlay the mapping unit handed us (a relation view: null once that is deleted).
/atom/movable/screen/movable/mapper_holder/proc/extras_holder() as /atom/movable/screen/mapper/extras_holder
	return extras_holder

/// The mapper holder this element belongs to (a relation view: null once that is deleted).
/atom/movable/screen/mapper/proc/parent() as /atom/movable/screen/movable/mapper_holder
	return parent


CAPABILITIES(/atom/movable/screen/close)
	click_on(PROC_REF(storage_closed))
