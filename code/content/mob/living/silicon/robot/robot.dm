
/mob/living/silicon/robot
	/// Traitor HUD images shown to a syndicate borg's client (see build_traitor_hud()).
	var/list/traitor_hud_images //: list(/image)
	/// The client those images were added to.
	var/client/traitor_hud_client
	name = JOB_CYBORG
	real_name = JOB_CYBORG
	icon = 'icons/mob/robots.dmi'
	icon_state = "robot"
	endurance = 200



	var/lights_on = FALSE as num // Is our integrated light on?
	var/grabbable = FALSE as num //disables/enables pick-up mechanics.
	var/robot_light_col = "#FFFFFF" as text
	/// Joules the power ledger moved this Life cycle (draws positive, charges negative). Stat panel readout.
	var/used_power_this_tick = 0 as num
	var/sight_mode = 0 as num
	var/custom_name = "" as text
	var/custom_sprite = FALSE as num //Due to all the sprites involved, a var for our custom borgs may be best
	var/sprite_name = null /* The name of the borg, for the purposes of custom icon sprite indexing. */ //: text|null
	var/crisis /* Admin-settable for combat module use. */ //: num|null
	var/crisis_override = 0 as num
	var/integrated_light_power = 6 as num
	var/list/robotdecal_on /* Lazy. */ //: list(text)
	var/glowy_enabled = FALSE as num


//Icon stuff

	var/datum/robot_sprite/sprite_datum 				// Sprite datum, holding all our sprite data. Resolved in Initialize.
	var/icon_selected = FALSE as num								// If icon selection has been completed yet
	var/list/sprite_extra_customization /* Lazy. */ //: list(text = text)
	var/rest_style = "Default" as text
	var/notransform as num|null

	var/obj/item/clothing/head/hat // THE hat!

//Hud stuff

	var/atom/movable/screen/inv1 = null
	var/atom/movable/screen/inv2 = null
	var/atom/movable/screen/inv3 = null

	var/shown_robot_modules = 0 as num //Used to determine whether they have the module menu shown or not
	var/atom/movable/screen/robot_modules_background

	var/ui_theme = "ntos" as text
	var/selecting_module = FALSE as num

//3 Modules can be activated at any one time.
	var/obj/item/robot_module/module = null
	var/module_active = null //: /obj/item|null

	var/obj/item/radio/borg/radio = null
	var/obj/item/communicator/integrated/communicator = null
	var/mob/living/silicon/ai/connected_ai = null
	/// The installed cell. Only set_cell() writes this.
	var/obj/item/cell/cell = null
	/// Cell the chassis is built with (setup_cell()).
	var/cell_type = /obj/item/cell/robot_station //: path /obj/item/cell
	var/obj/machinery/camera/camera = null
	/// Photo camera type (aiCamera). Null for none.
	var/photo_camera_type = /obj/item/camera/siliconcam/robot_camera //: path /obj/item/camera/siliconcam|null

	/// EMP drain on the cell is divided by this.
	var/cell_emp_mult = 2 as num

	var/scrubbing = FALSE as num //Floor cleaning enabled

	// Subtype limited modules or admin restrictions
	var/list/restrict_modules_to //: list(text)

	/// Body parts, a flat list indexed by ROBOT_SLOT_*. Built by initialize_components().
	var/list/components //: list(/datum/robot_component)

	var/obj/item/mmi/mmi = null
	/// Set when the borg is destroyed with a mind and a place: the MMI leaves for the turf (the policy of `mmi`).
	var/tmp/mmi_ejects = FALSE as num

	var/obj/item/pda/ai/rbPDA = null

	var/opened = FALSE as num
	var/emagged = FALSE as num
	var/emag_items = FALSE as num
	var/wiresexposed = FALSE as num
	var/locked = TRUE as num
	/// TRUE while the power bus meets demand. Only update_power_state() writes this.
	var/has_power = TRUE as num
	/// Cached draw of parts, modules and lights, joules per Life cycle.
	/// Recomputed on change by recompute_power_demand(), never summed per tick.
	var/power_demand = 0 as num
	/// Accumulated heat the cooling loop failed to shed (machine physiology).
	var/heat_debt = 0 as num
	// ALLOW(instance_list): d: per-mob req_access with starting entries, edited at runtime; mobs are few
	var/list/req_access = list(ACCESS_ROBOTICS) /* Interned per subtype in Initialize(). */ //: list(num)
	var/ident = 0 as num
	/// FALSE until finish_robot_setup() has run: the build's part and cell installs are not part changes to react to.
	var/tmp/build_done = FALSE as num
	var/viewalerts = 0 as num
	var/modtype = "Default" as text
	var/sprite_type = null //: text|null
	var/jetpack = 0 as num
	var/lawupdate = TRUE as num //Cyborgs will sync their laws with their AI by default
	var/lockcharge as num|null //Used when looking to see if a borg is locked down.
	var/lockdown = 0 as num //Controls whether or not the borg is actually locked down.
	var/speed = 0 as num //Cause sec borgs gotta go fast //No they dont!
	var/scrambledcodes = FALSE as num // Used to determine if a borg shows up on the robotics console. Setting to one hides them.
	var/tracking_entities = 0 as num //The number of known entities currently accessing the internal camera
	var/braintype = JOB_CYBORG as text

	var/obj/item/implant/restrainingbolt/bolt	// The restraining bolt installed into the cyborg.
	var/datum/tgui_module/robot_ui/robotact

	var/static/list/robot_verbs_default = list( //: list(/proc)
		/mob/living/silicon/robot/proc/robot_panel,
		/mob/living/proc/toggle_rider_reins,
		/mob/living/proc/vertical_nom,
		/mob/living/proc/shred_limb,
		/mob/living/proc/dominate_prey,
		/mob/living/proc/lend_prey_control
	)

	var/has_recoloured = FALSE as num
	var/vtec_active = FALSE as num

	var/list/vore_light_states /* Robot exclusive. Lazy. */ //: list(text)
	var/list/active_module_types /* The types of the active modules (module_slots_changed()). Lazy. */ //: list(path)
	vore_fullness_ex = list()

// --- Lifecycle ------------------------------------------------------------------------------

// A robot has no Initialize() of its own. Its number is a roll; its build steps are the setup() hooks of its CAPABILITIES block (code/library/mob/hands.dm),
// in this order, each a virtual proc a chassis overrides: updatename (the name from the number, and its PDA and communicator), setup_radio, setup_camera,
// setup_brain, setup_laws, setup_module, initialize_components, setup_cell, then finish_robot_setup. A step reads what the one before it made.

/// Its verbs, HUD images, sprite datum, power demand and senses, once its Initialize() chain has returned (setup()).
/mob/living/silicon/robot/proc/finish_robot_setup() as null
	add_robot_verbs()
	setup_hud_images()
	resolve_sprite_datum()
	recompute_power_demand()
	update_senses()
	build_done = TRUE

/mob/living/silicon/robot/proc/setup_radio() as null
	rel_set(src, nameof(radio), new /obj/item/radio/borg(src))
	rel_set(src, nameof(common_radio), radio) // an alias of the owned radio

/// The photo camera and the machinery camera that feeds the robots network.
/mob/living/silicon/robot/proc/setup_camera() as null
	if(photo_camera_type)
		rel_set(src, nameof(aiCamera), new photo_camera_type(src))
	if(!scrambledcodes && !camera)
		rel_set(src, nameof(camera), new /obj/machinery/camera(src))
		camera.c_tag = real_name
		camera.replace_networks(list(NETWORK_DEFAULT,NETWORK_ROBOTS))
		if(wire_is_cut(src, WIRE_BORG_CAMERA))
			camera.status = 0

/// Chassis that come with a brain override this. Assembled cyborgs get their
/// MMI from the robot suit.
/mob/living/silicon/robot/proc/setup_brain() as null
	return

/mob/living/silicon/robot/proc/setup_laws() as null
	rel_set(src, nameof(laws), new using_map.default_law_type) //use map's default
	set_additional_law_channels_at("Binary", "#b")
	if(!lawupdate || scrambledcodes)
		return
	var/new_ai = select_active_ai_with_fewest_borgs()
	if(new_ai)
		connect_to_ai(new_ai)
	else
		set_lawupdate(FALSE)

/// Chassis with a fixed module create it here.
/mob/living/silicon/robot/proc/setup_module() as null
	return

/mob/living/silicon/robot/proc/setup_cell() as null
	if(!cell && cell_type)
		set_cell(new cell_type(src))

/mob/living/silicon/robot/proc/setup_hud_images() as null
	rel_add(src, nameof(hud_list), gen_hud_image('icons/mob/hud.dmi', src, "hudblank", plane = PLANE_CH_HEALTH), HEALTH_HUD)
	rel_add(src, nameof(hud_list), gen_hud_image('icons/mob/hud.dmi', src, "hudhealth100", plane = PLANE_CH_STATUS), STATUS_HUD)
	rel_add(src, nameof(hud_list), gen_hud_image('icons/mob/hud.dmi', src, "hudhealth100", plane = PLANE_CH_LIFE), LIFE_HUD)
	rel_add(src, nameof(hud_list), gen_hud_image('icons/mob/hud.dmi', src, "hudblank", plane = PLANE_CH_ID), ID_HUD)
	rel_add(src, nameof(hud_list), gen_hud_image('icons/mob/hud.dmi', src, "hudblank", plane = PLANE_CH_WANTED), WANTED_HUD)
	rel_add(src, nameof(hud_list), gen_hud_image('icons/mob/hud.dmi', src, "hudblank", plane = PLANE_CH_IMPLOYAL), IMPLOYAL_HUD)
	rel_add(src, nameof(hud_list), gen_hud_image('icons/mob/hud.dmi', src, "hudblank", plane = PLANE_CH_IMPCHEM), IMPCHEM_HUD)
	rel_add(src, nameof(hud_list), gen_hud_image('icons/mob/hud.dmi', src, "hudblank", plane = PLANE_CH_IMPTRACK), IMPTRACK_HUD)
	rel_add(src, nameof(hud_list), gen_hud_image('icons/mob/hud.dmi', src, "hudblank", plane = PLANE_CH_SPECIAL), SPECIALROLE_HUD)

/// The sprite datum is never null after Initialize: the module default, or
/// the generic default when the sprite subsystem isn't ready.
/mob/living/silicon/robot/proc/resolve_sprite_datum() as null
	if(sprite_datum)
		return
	if(SSrobot_sprites)
		proto_set(src, nameof(sprite_datum), SSrobot_sprites.get_default_module_sprite(modtype))
	if(!sprite_datum)
		proto_set(src, nameof(sprite_datum), new /datum/robot_sprite/default(src)) // unregistered fallback: the robot's private copy

/mob/living/silicon/robot/rejuvenate()
	// Clear every located load first, then rebuild any fried or missing parts.
	fully_heal()
	for(var/datum/robot_component/C as anything in components)
		if(C.internal)
			C.set_installed(ROBOT_PART_INSTALLED)
			continue
		if(C.installed == ROBOT_PART_DESTROYED)
			spent(C.uninstall())
		if(C.installed == ROBOT_PART_INSTALLED)
			continue
		if(C.slot == ROBOT_SLOT_POWER)
			set_cell(new /obj/item/cell/robot_station(src))
		else if(C.external_type)
			C.install(new C.external_type(src))
	if(cell)
		add_power(ROBOT_CELL_JOULES(cell.maxcharge), src)
	heat_debt = 0
	..()
	update_power_state()

/// A borg has no nutrition, body temperature or radiation dose to reset (audit P2-D11);
/// its parts and cell were rebuilt above.
/mob/living/silicon/robot/rejuvenate_physiology()
	return

//If there's an MMI in the robot, have it ejected when the mob goes away. --NEO
//Improved /N
// the MMI receives the borg's mind on the turf; shells revert; parts and hat drop.
/mob/living/silicon/robot/on_destroy(force as num)
	revoke(src, robot_utility(), src)
	revoke(src, robot_naming(), src)
	if(mmi)//Safety for when a cyborg gets dust()ed. Or there is no MMI inside.
		if(mind)
			// The MMI lands on the borg's turf (get_turf() sees through any container). The
			// mind only follows it there: it must never stay in an MMI inside this deleting mob.
			var/turf/T = get_turf(src)
			var/datum/mind_host/host = get_mind_host(mmi)
			if(T)
				mmi.forceMove(T)
				set_mmi_ejects(TRUE) // the MMI's policy is OWN_SPILL from here: it lives on, on the turf
			if(T && host)
				var/mob/living/carbon/brain/view = host.receive_mind(mind, "cyborg [src] destroyed")
				view.remove_language(LANGUAGE_ROBOT_TALK)
			else
				if(!T)
					// The MMI stays in the robot and goes with it by ownership policy.
					log_game("MIND: cyborg [key_name(src)] was destroyed with no location; its MMI is lost and the mind is ghosted without re-entry.")
				else
					if(!shell) // Shells don't have brainmobs in their MMIs.
						log_game("MIND: cyborg [key_name(src)] was destroyed but its MMI [mmi] has no mind host; ghosting.")
						to_chat(src, span_danger("Oops! Something went very wrong, your MMI was unable to receive your mind. You have been ghosted. Please make a bug report so we can fix this bug."), type = MESSAGE_TYPE_WARNING)
				ghostize(FALSE)
		// A mindless MMI stays in the robot and goes with it by ownership policy.
	clear_traitor_hud()
	disconnect_from_ai(TRUE)
	if(shell)
		if(deployed)
			undeploy()
		revert_shell() // To get it out of the GLOB list.
	set_cell(null)
	..()

/// Stat changes are events: equipment drops once, senses and sprite refresh once.
/mob/living/silicon/robot/set_stat(new_stat as num)
	. = ..()
	if(!.)
		return
	if(stat != CONSCIOUS)
		uneq_all()
	update_senses()

// --- Power ledger ----------------------------------------------------------------------------
// draw_power() and add_power() are the only writers of the cell's charge in
// robot code. Amounts are joules; the cell stores joules * CELLRATE.

/// Take `joules` from the cell, all or nothing. `reserve` joules must remain
/// afterwards. `partial` takes whatever is there instead (drains). Returns
/// TRUE if anything was drawn.
/mob/living/silicon/robot/proc/draw_power(joules as num, datum/source, reserve = 0 as num, partial = FALSE as num) as num
	if(joules <= 0)
		return TRUE
	if(!cell)
		return FALSE
	var/units = joules * CELLRATE
	if(partial)
		var/drawn = cell.use(units, FALSE)
		used_power_this_tick += drawn / CELLRATE
		return drawn > 0
	if(!cell.check_charge(units + max(reserve, 0) * CELLRATE))
		return FALSE
	if(cell.use(units, FALSE) < units)
		return FALSE
	used_power_this_tick += joules
	return TRUE

/// Put up to `joules` into the cell. Returns the joules actually stored.
/mob/living/silicon/robot/proc/add_power(joules as num, datum/source) as num
	if(joules <= 0 || !cell)
		return 0
	var/stored = cell.give(joules * CELLRATE, FALSE) / CELLRATE
	used_power_this_tick -= stored
	return stored

/// Power sinks and APC drains pull through the ledger too.
/mob/living/silicon/robot/drain_power(drain_check as num, surge as num, amount = 0 as num)
	if(drain_check)
		return 1
	if(!draw_power(amount, src))
		return 0
	if(prob(10)) // Spam Protection
		to_chat(src, span_danger("Warning: Unauthorized access through power channel [rand(11,29)] detected!"), type = MESSAGE_TYPE_WARNING)
	return amount

/// The one writer of `cell`. Watches the cell for deletion and shields it
/// from EMP recursion (the robot drains it itself in emp_act()).
/// Ownership: the power mount's `wrapped` owns the cell (install() adopts it); `cell` is a
/// relation alias of it, so the cell has exactly one owner.
/mob/living/silicon/robot/proc/set_cell(obj/item/cell/new_cell) as null
	if(cell == new_cell)
		return
	var/obj/item/cell/old_cell = cell
	if(old_cell)
		unobserve(old_cell, /datum/act/emp, src)
		unobserve(old_cell, /datum/notice/qdeleting, src)
	if(new_cell && new_cell.loc != src)
		new_cell.forceMove(src)
	rel_set(src, nameof(cell), new_cell)
	var/datum/robot_component/mount = get_component(ROBOT_SLOT_POWER)
	// A5: a replacement (not a removal: remove_cell() uninstalls first and keeps the cell) takes
	// the old cell out of the mount and deletes it, instead of orphaning it in contents (a
	// suit-built borg's default cell, overwritten by the chest's).
	if(old_cell && new_cell && mount?.wrapped == old_cell)
		consume(mount.uninstall())
	if(new_cell)
		global.observe(new_cell, /datum/act/emp, src, adjusts_with(PROC_REF(shield_cell_from_emp)))
		global.observe(new_cell, /datum/notice/qdeleting, src, then(PROC_REF(on_cell_deleted)))
		if(mount && mount.wrapped != new_cell)
			mount.install(new_cell)
	if(!QDELETED(src))
		update_power_state()

/// Take the cell out of its mount. Its afflictions leave with it.
/mob/living/silicon/robot/proc/remove_cell() as /obj/item/cell
	var/obj/item/cell/old_cell = cell
	if(!old_cell)
		return null
	var/datum/robot_component/mount = get_component(ROBOT_SLOT_POWER)
	if(mount?.wrapped == old_cell)
		mount.uninstall()
	set_cell(null)
	return old_cell

/mob/living/silicon/robot/proc/shield_cell_from_emp(datum/act/emp/pulse) as null
	SHOULD_NOT_SLEEP(TRUE)
	pulse.protection |= EMP_PROTECT_SELF

/mob/living/silicon/robot/proc/on_cell_deleted(datum/act/notice/A) as null
	SHOULD_NOT_SLEEP(TRUE)
	var/datum/source = A.target
	var/datum/robot_component/mount = get_component(ROBOT_SLOT_POWER)
	if(mount?.wrapped == source)
		rel_take(mount, nameof(mount.wrapped))
		mount.set_installed(ROBOT_PART_MISSING)
	set_cell(null)

/// Recompute the cached demand. Called on toggle, install, equip and lights
/// change; the power system spends it every cycle without summing.
/mob/living/silicon/robot/proc/recompute_power_demand() as null
	var/demand = 0
	for(var/datum/robot_component/C as anything in components)
		demand += C.idle_draw()
	for(var/obj/item/I as anything in get_all_held_items())
		demand += ROBOT_MODULE_DRAW
	if(lights_on)
		demand += ROBOT_LIGHT_DRAW
	power_demand = demand * CYBORG_POWER_USAGE_MULTIPLIER

/// Can the bus deliver right now? A missing cell, a destroyed mount, or an
/// empty cell is a brownout.
/mob/living/silicon/robot/proc/power_bus_ok() as num
	var/datum/robot_component/mount = get_component(ROBOT_SLOT_POWER)
	return cell && mount?.is_intact() && cell.charge > 0

/// Apply the power state: parts, camera, radio, lights and consciousness
/// update once, on the change. `delivered` is the ledger's verdict this
/// cycle; null re-reads the bus (cell swapped, mount changed).
/mob/living/silicon/robot/proc/update_power_state(delivered = null as num) as null
	var/new_state = isnull(delivered) ? !!power_bus_ok() : !!delivered
	var/changed = FALSE
	for(var/datum/robot_component/C as anything in components)
		if(C.set_powered(new_state))
			changed = TRUE
	if(new_state != has_power)
		set_has_power(new_state)
		changed = TRUE
		if(!has_power)
			to_chat(src, span_red("You are now running on emergency backup power."))
			if(lights_on)
				set_lights(FALSE)
		log_runtime("ROBOT_POWER: [key_name(src)] power [has_power ? "restored" : "lost"] (demand [power_demand] J/cycle).")
		body?.on_status_changed()
	if(changed)
		update_senses()

/mob/living/silicon/robot/machine_power_ok()
	return has_power

// --- Parts -----------------------------------------------------------------------------------

/// A part was installed, removed, destroyed, toggled or its integrity
/// changed. Everything derived from parts updates here, once.
/mob/living/silicon/robot/proc/on_part_changed(datum/robot_component/C) as null
	if(!build_done || !body || QDELETED(src))
		return // its build steps install parts one by one (the cell last): finish_robot_setup() takes the demand and senses once they are all in
	recompute_power_demand()
	update_power_state()
	update_canmove()

/mob/living/silicon/robot/proc/toggle_component(slot as num) as num
	var/datum/robot_component/C = get_component(slot)
	if(!C)
		return FALSE
	C.set_toggled(!C.toggled)
	on_part_changed(C)
	return TRUE

/// Camera feed, radio and blindness follow the parts, power and stat.
/mob/living/silicon/robot/proc/update_senses() as null
	if(camera && !scrambledcodes)
		var/camera_on = stat != DEAD && !wire_is_cut(src, WIRE_BORG_CAMERA) && is_component_functioning(ROBOT_SLOT_CAMERA)
		camera.set_status(camera_on ? 1 : 0)
	if(radio)
		radio.on = is_component_functioning(ROBOT_SLOT_RADIO) ? 1 : 0
	var/sees = stat != DEAD && !has_status(STAT_PARALYZED) && !(sdisabilities & BLIND) && is_component_functioning(ROBOT_SLOT_CAMERA)
	set_blinded(!sees)
	if(stat == DEAD)
		return
	if(blinded)
		overlay_fullscreen("blind", /atom/movable/screen/fullscreen/blind)
	else
		clear_fullscreen("blind")
		// A worn camera sees through noise.
		set_fullscreen(component_function(ROBOT_SLOT_CAMERA) < 0.5 || is_nearsighted(), "impaired", /atom/movable/screen/fullscreen/impaired, 1)

// --- Lights -----------------------------------------------------------------------------------

/mob/living/silicon/robot/proc/set_lights(new_state as num) as null
	if(lights_on == new_state)
		return
	set_lights_on(new_state)
	refresh_glow()
	recompute_power_demand()

/mob/living/silicon/robot/life_light_due()
	return TRUE

/mob/living/silicon/robot/life_light(datum/seq_frame/life/F)
	if(src.lights_on)
		set_glow(src, GLOW(src.integrated_light_power, 1, src.robot_light_col))
		return TRUE
	return ..()

// --- Countdowns ------------------------------------------------------------------------------

/mob/living/silicon/robot/proc/start_killswitch(delay = ROBOT_KILLSWITCH_DELAY as num) as num
	if(after_pending(src, "killswitch"))
		return FALSE
	after(src, delay, PROC_REF(fire_killswitch), key = "killswitch")
	log_game("ROBOT: killswitch armed on [key_name(src)] ([delay / (1 SECOND)]s).")
	return TRUE

/mob/living/silicon/robot/proc/cancel_killswitch() as num
	if(!after_pending(src, "killswitch"))
		return FALSE
	cancel_after(src, "killswitch")
	return TRUE

/mob/living/silicon/robot/proc/fire_killswitch() as null
	if(stat == DEAD)
		return
	to_chat(src, span_danger("Killswitch Activated"), type = MESSAGE_TYPE_WARNING)
	log_game("ROBOT: killswitch fired on [key_name(src)].")
	after(src, 0.5 SECONDS, TYPE_PROC_REF(/mob, gib))

/// Lock the modules. Equipment drops once; activation is refused until the lock times out.
/mob/living/silicon/robot/proc/start_weapon_lock(duration = ROBOT_WEAPON_LOCK_DELAY as num) as null
	if(after_pending(src, "weapon_lock"))
		cancel_after(src, "weapon_lock")
	after(src, duration, PROC_REF(end_weapon_lock), key = "weapon_lock")
	uneq_all()
	to_chat(src, span_danger("Weapon lock engaged."), type = MESSAGE_TYPE_WARNING)

/mob/living/silicon/robot/proc/end_weapon_lock() as null
	to_chat(src, span_danger("Weapon Lock Timed Out!"), type = MESSAGE_TYPE_WARNING)

// --- Naming ------------------------------------------------------------------------------------

/mob/living/silicon/robot/SetName(pickedName as text)
	set_custom_name(pickedName)
	updatename()

/mob/living/silicon/robot/proc/sync() as null
	if(lawupdate && connected_ai)
		lawsync()
		photosync()

// setup the PDA and its name
/mob/living/silicon/robot/proc/setup_PDA() as null
	if (!rbPDA)
		rel_set(src, nameof(rbPDA), new/obj/item/pda/ai(src))
	rbPDA.set_name_and_job(name,"[modtype] [braintype]")

/mob/living/silicon/robot/proc/setup_communicator() as null
	if (!communicator)
		rel_set(src, nameof(communicator), new/obj/item/communicator/integrated(src))
	communicator.register_device(name, "[modtype] [braintype]")

/mob/living/silicon/robot/drop_from_inventory(obj/item/W, atom/target = null)
	if(module_active && istype(module_active,/obj/item/gripper))
		var/obj/item/gripper/robot_gripper = module_active
		robot_gripper.drop_item_nm(target)
	return FALSE //Dropping things from robots break everything.

/mob/living/silicon/robot/proc/pick_module() as null
	if(icon_selected)
		return
	if(module)
		var/list/module_sprites /*: list(/datum/robot_sprite) */ = SSrobot_sprites.get_module_sprites(module, src)
		if(module_sprites.len == 1 || !client)
			if(!module_sprites.len)
				return
			proto_set(src, nameof(sprite_datum), module_sprites[1])
			sprite_datum.do_equipment_glamour(module)
			return
	if(mind)
		set_sprite_name(mind.name)
	if(!selecting_module)
		var/datum/tgui_module/robot_ui_module/menu = new(src)
		menu.tgui_interact(src)

/mob/living/silicon/robot/proc/update_braintype() as null
	if(istype(mmi, /obj/item/mmi/digital/posibrain))
		braintype = BORG_BRAINTYPE_POSI
	else if(istype(mmi, /obj/item/mmi/digital/robot))
		braintype = BORG_BRAINTYPE_DRONE
	else if(istype(mmi, /obj/item/mmi/inert/ai_remote))
		braintype = BORG_BRAINTYPE_AI_SHELL
	else
		braintype = BORG_BRAINTYPE_CYBORG

/mob/living/silicon/robot/proc/updatename(prefix = null as text) as null
	if(prefix)
		modtype = prefix

	update_braintype()

	var/changed_name = ""
	if(custom_name)
		changed_name = custom_name
		notify_ai(ROBOT_NOTIFICATION_NEW_NAME, real_name, changed_name)
	else
		changed_name = "[modtype] [braintype]-[num2text(ident)]"

	set_real_name(changed_name)
	name = real_name

	// if we've changed our name, we also need to update the display name for our PDA
	setup_PDA()

	// as well as our communicator registration
	setup_communicator()

	//We also need to update name of internal camera.
	if (camera)
		camera.c_tag = changed_name

	//Flavour text.
	if(client)
		// migrated flavour_texts_robot
		var/list/_robot_flavor /*: list(text = text) */ = client.prefs.read_preference(/datum/preference/flavour_texts_robot)
		var/module_flavour = LAZYACCESS(_robot_flavor, modtype)
		if(module_flavour && (module_flavour != " " || module_flavour != ".")) // Skip module flavor if " " or "."
			bio.flavor_text = text_or_null(module_flavour)
		else
			bio.flavor_text = text_or_null(LAZYACCESS(_robot_flavor, "Default"))
		//and meta info
		identity().ooc_notes = text_or_null(client.prefs.read_preference(/datum/preference/text/living/ooc_notes))
		identity().ooc_notes_likes = text_or_null(client.prefs.read_preference(/datum/preference/text/living/ooc_notes_likes))
		identity().ooc_notes_dislikes = text_or_null(client.prefs.read_preference(/datum/preference/text/living/ooc_notes_dislikes))
		identity().ooc_notes_favs = text_or_null(read_preference(/datum/preference/text/living/ooc_notes_favs))
		identity().ooc_notes_maybes = text_or_null(read_preference(/datum/preference/text/living/ooc_notes_maybes))
		STATE_SET(src, living_misc, custom_link, text_or_null(null)) // migrated pref

///Essentially, a Activate Held Object mode for borgs that acts just like pressing Z in hotkey mode but also works well with multibelts.
/mob/living/silicon/robot/proc/alt_mode() as num
	if(!checkClickCooldown())
		return FALSE

	setClickCooldown(1)

	var/obj/item/W = module_active
	if(W)
		W.attack_self(src)
	return TRUE

/mob/living/silicon/robot/proc/alt_mode_op(datum/act/op/A) as num
	return alt_mode() ? OP_OK : OP_FAILED

// this function displays jetpack pressure in the stat panel
// TGPanel
/mob/living/silicon/robot/proc/show_jetpack_pressure() as /list /*returns: list(text)*/
	. = list()
	// if you have a jetpack, show the internal tank pressure
	var/obj/item/tank/jetpack/current_jetpack = installed_jetpack()
	if (current_jetpack)
		. += "Internal Atmosphere Info: [current_jetpack.name]"
		. += "Tank Pressure: [current_jetpack.air_contents.return_pressure()]"

// this function returns the robots jetpack, if one is installed
/mob/living/silicon/robot/proc/installed_jetpack() /*returns: num|/obj/item/tank/jetpack*/
	if(module)
		return (locate_in_list(module.modules, /obj/item/tank/jetpack))
	return 0

// this function displays the cyborgs current cell charge in the stat panel
/mob/living/silicon/robot/proc/show_cell_power() as /list /*returns: list(text)*/
	. = list()
	if(cell)
		. += "Charge Left: [round(cell.percent())]%"
		. += "Cell Rating: [round(cell.maxcharge)]" // Round just in case we somehow get crazy values
		. += "Power Cell Load: [round(used_power_this_tick)]W"
	else
		. += "No Cell Inserted!"

// update the status screen display
/mob/living/silicon/robot/get_status_tab_items()
	. = ..()
	. += ""
	. += show_cell_power()
	. += show_jetpack_pressure()
	. += "Lights: [lights_on ? "ON" : "OFF"]"
	. += "Pickup: [grabbable ? "ENABLED" : "DISABLED"]"
	if(module)
		for(var/datum/matter_synth/ms in module.synths)
			. += "[ms.name]: [ms.energy]/[ms.max_energy]"

/mob/living/silicon/robot/restrained()
	return 0

/mob/living/silicon/robot/bullet_act(obj/item/projectile/Proj)
	..(Proj)
	if(prob(75) && Proj.damage > 0) fx_sparks(src, 5, FALSE)
	return 2

// --- Tool and item interactions ---------------------------------------------------------------

MSG_DEF_SELF(robot_tool/no_wiring, "You can't reach the wiring.")
MSG_DEF_SELF(robot_tool/no_bolt, "There is no restraining bolt installed.")
MSG_DEF_SELF(robot_tool/self_repair, "You lack the reach to be able to repair yourself.")
MSG_DEF_SELF(robot_tool/no_dents, "Nothing to fix here.")

/// The cyborg's own item, tool and touch ops (called from CAPABILITIES(/mob/living/silicon/robot), library/mob/hands.dm). They sit above the
/// living-mob defaults (a hit); the crowbar and welder answer outside harm intent, where the old interactions were stance-declared (they strike in combat mode).
/proc/robot_interactions() as /list /*returns: list(/datum/entry|null)*/
	return list(
		op("robot_item", item(/obj/item), label("Use on"), passes(), then(TYPE_PROC_REF(/mob/living/silicon/robot, robot_item_used))),
		op("robot_pet", hand(), ungated(), when(req_empty_hand()), stance(I_HELP), label("Pet"), then(TYPE_PROC_REF(/mob/living/silicon/robot, robot_hand_help))),
		op("robot_tap", hand(), ungated(), when(req_empty_hand()), stance(I_DISARM), label("Tap"), then(TYPE_PROC_REF(/mob/living/silicon/robot, robot_hand_disarm))),
		op("robot_hold", hand(), ungated(), when(req_empty_hand()), stance(I_GRAB), label("Take hold"), then(TYPE_PROC_REF(/mob/living/silicon/robot, robot_hand_grab))),
		op("robot_punch", hand(), ungated(), when(req_empty_hand()), stance(I_HURT), label("Punch"), then(TYPE_PROC_REF(/mob/living/silicon/robot, robot_hand_hurt))),
		op("deploy_shell", remote(), label("Deploy to shell"), priority(OP_PRIORITY_NORMAL - 1), when_proc(TYPE_PROC_REF(/mob/living/silicon/robot, shell_open_to_ai)), then(TYPE_PROC_REF(/mob/living/silicon/robot, robot_ai_deploy_shell))),
		op("robot_pry", tool(TOOL_CROWBAR), stance(I_HELP, I_DISARM, I_GRAB), label("Pry the cover or a part"), wait(0), then(TYPE_PROC_REF(/mob/living/silicon/robot, interaction_crowbar))),
		op("robot_weld_repair", tool(TOOL_WELDER), stance(I_HELP, I_DISARM, I_GRAB), label("Weld the dents"), costs(RES_FUEL, 0), wait(0),
			needs(req(TYPE_PROC_REF(/mob/living/silicon/robot, repairing_another), because = MSG(robot_tool/self_repair)), req(TYPE_PROC_REF(/mob/living/silicon/robot, has_dents), because = MSG(robot_tool/no_dents))),
			then(TYPE_PROC_REF(/mob/living/silicon/robot, interaction_weld_repair))),
		op("robot_wires", any_of_tools(TOOL_WIRECUTTER, TOOL_MULTITOOL), label("Work the wiring"), wait(0), needs(req(TYPE_PROC_REF(/mob/living/silicon/robot, wiring_reachable), because = MSG(robot_tool/no_wiring))), then(TYPE_PROC_REF(/mob/living/silicon/robot, robot_wires_worked))),
		op("robot_screwdriver", tool(TOOL_SCREWDRIVER), label("Work the panel"), wait(0), needs(req(TYPE_PROC_REF(/mob/living/silicon/robot, panel_open_holds), silent = TRUE)), then(TYPE_PROC_REF(/mob/living/silicon/robot, robot_screwdriver_used))),
		op("robot_bolt_wrench", tool(TOOL_WRENCH), label("Remove the restraining bolt"), wait(2 SECONDS), needs(req(TYPE_PROC_REF(/mob/living/silicon/robot, bolt_wrench_ready), silent = TRUE), req(TYPE_PROC_REF(/mob/living/silicon/robot, has_bolt), because = MSG(robot_tool/no_bolt))),
			starts(TYPE_PROC_REF(/mob/living/silicon/robot, bolt_wrench_started)), then(TYPE_PROC_REF(/mob/living/silicon/robot, wrench_act_robot_done))))

/// The panel is open and the cell is out: a wrench can reach the restraining bolt.
/mob/living/silicon/robot/proc/bolt_wrench_ready(datum/act/op/A) /*returns: path*/
	return (opened && !cell) ? null : /datum/msg/req_failed

/mob/living/silicon/robot/proc/has_bolt(datum/act/op/A) /*returns: path*/
	return bolt ? null : MSG(robot_tool/no_bolt)

/mob/living/silicon/robot/proc/bolt_wrench_started(datum/act/op/A) as null
	to_chat(A.actor, span_filter_notice("You begin removing \the [bolt]."))

/mob/living/silicon/robot/proc/panel_open_holds(datum/act/op/A) /*returns: path*/
	return (opened) ? null : /datum/msg/req_failed

/mob/living/silicon/robot/proc/wiring_reachable(datum/act/op/A) /*returns: path*/
	return (wiresexposed) ? null : /datum/msg/req_failed

/// The welder is for another cyborg's dents, not your own.
/mob/living/silicon/robot/proc/repairing_another(datum/act/op/A) /*returns: path*/
	return A.actor != src ? null : MSG(robot_tool/self_repair)

/// Whether the server lets AIs deploy into shells (config).
/proc/ai_shells_allowed() /*returns: json|path*/
	READS_FROM()
	return CONFIG_GET(flag/allow_ai_shells)

/// An AI may deploy into a shell that allows it and is not another AI's.
/mob/living/silicon/robot/proc/shell_open_to_ai(datum/act/op/A) as num|text
	return read_once(shell && ai_shells_allowed() && (!connected_ai || connected_ai == A.actor))

/mob/living/silicon/robot/proc/robot_wires_worked(datum/act/op/A) as num
	wires_open(src, A.actor)
	return OP_OK

/mob/living/silicon/robot/proc/robot_screwdriver_used(datum/act/op/A) as num
	var/mob/user = A.actor
	var/obj/item/tool = A.held
	if(!cell)
		set_wiresexposed(!wiresexposed)
		to_chat(user, span_filter_notice("The wires have been [wiresexposed ? "exposed" : "unexposed"]."))
		playsound(src, sounds_of(tool).use, 50, TRUE)
		return OP_OK
	if(radio)
		radio.item_used_on(tool, user)
	else
		to_chat(user, span_filter_notice("Unable to locate a radio."))
	return OP_OK

/mob/living/silicon/robot/proc/robot_hand_help(datum/act/op/A) as num
	return robot_interaction_hand(A, I_HELP)

/mob/living/silicon/robot/proc/robot_hand_disarm(datum/act/op/A) as num
	return robot_interaction_hand(A, I_DISARM)

/mob/living/silicon/robot/proc/robot_hand_grab(datum/act/op/A) as num
	return robot_interaction_hand(A, I_GRAB)

/mob/living/silicon/robot/proc/robot_hand_hurt(datum/act/op/A) as num
	return robot_interaction_hand(A, I_HURT)

/// The item op: parts, laws, repairs, IDs and upgrades. Anything else sparks and reaches the attack.
/mob/living/silicon/robot/proc/robot_item_used(datum/act/op/A) as num
	return robot_interaction_item(A.actor, A.held) ? OP_OK : OP_PASS

/// Parts, laws, repairs, IDs and upgrades: TRUE when the item was taken.
/mob/living/silicon/robot/proc/robot_interaction_item(mob/user, obj/item/W) as num
	if(istype(W, /obj/item/handcuffs)) // fuck i don't even know why isrobot() in handcuff code isn't working so this will have to do
		return TRUE
	if(opened && install_component(W, user))
		return TRUE
	if(opened && istype(W, /obj/item/implant/restrainingbolt) && !cell)
		install_bolt(W, user)
		return TRUE
	if(istype(W, /obj/item/aiModule))
		upload_law_module(W, user)
		return TRUE
	if(istype(W, /obj/item/stack/cable_coil) && can_rewire())
		cable_act(W, user)
		return TRUE
	if(istype(W, /obj/item/cell) && opened)
		insert_cell(W, user)
		return TRUE
	if(istype(W, /obj/item/encryptionkey) && opened)
		if(radio)//sanityyyyyy
			radio.item_used_on(W, user)//GTFO, you have your own procs
		else
			to_chat(user, span_filter_notice("Unable to locate a radio."))
		return TRUE
	if(W.GetID())
		swipe_id(W, user)
		return TRUE
	if(istype(W, /obj/item/borg/upgrade))
		apply_upgrade(W, user)
		return TRUE
	if(!(istype(W, /obj/item/robotanalyzer) || istype(W, /obj/item/healthanalyzer)) && combat_of(W).force > 0)
		fx_sparks(src, 5, FALSE)
	return FALSE

/// Insert a part into its empty slot. Afflictions it carried come back with it.
/mob/living/silicon/robot/proc/install_component(obj/item/W, mob/user) as num
	for(var/datum/robot_component/C as anything in components)
		if(C.internal || C.installed != ROBOT_PART_MISSING || !C.external_type || !istype(W, C.external_type))
			continue
		user.drop_item()
		W.forceMove(src)
		C.install(W)
		to_chat(user, span_notice("You install the [W.name]."))
		return TRUE
	return FALSE

/mob/living/silicon/robot/proc/install_bolt(obj/item/implant/restrainingbolt/W, mob/user) as num
	if(bolt)
		to_chat(user, span_notice("There is already a restraining bolt installed in this cyborg."))
		return FALSE
	if(!move_into(src, nameof(src.bolt), W, user))
		return FALSE
	to_chat(user, span_notice("You install \the [W]."))
	return TRUE

/mob/living/silicon/robot/proc/upload_law_module(obj/item/aiModule/M, mob/user) as num
	if(!opened)
		to_chat(user, span_warning("You need to open \the [src]'s panel before you can modify them."))
		return FALSE
	if(shell) // AI shells always have the laws of the AI
		to_chat(user, span_warning("\The [src] is controlled remotely! You cannot upload new laws this way!"))
		return FALSE
	M.install(src, user)
	return TRUE

/// Can burnt wiring be reached with a cable coil?
/mob/living/silicon/robot/proc/can_rewire() as num
	return wiresexposed

/mob/living/silicon/robot/proc/cable_act(obj/item/stack/cable_coil/coil, mob/user) as num
	if(!injury_load(INJURY_CATEGORY_THERMAL))
		to_chat(user, span_filter_notice("Nothing to fix here!"))
		return FALSE
	if(!coil.use(1))
		return FALSE
	user.setClickCooldown(user.get_attack_speed(coil))
	mend(TREAT_WIRING_REPAIR, 30)
	act_message(user, src, others = span_filter_notice(span_red("%U% has fixed some of the burnt wires on %T%!")))
	return TRUE

/// Put a cell into the empty mount. It keeps whatever damage it carried.
/mob/living/silicon/robot/proc/insert_cell(obj/item/cell/W, mob/user) as num
	var/datum/robot_component/mount = get_component(ROBOT_SLOT_POWER)
	if(wiresexposed)
		to_chat(user, span_filter_notice("Close the panel first."))
		return FALSE
	if(cell)
		to_chat(user, span_filter_notice("There is a power cell already installed."))
		return FALSE
	if(mount.installed == ROBOT_PART_DESTROYED)
		to_chat(user, span_filter_notice("The cell mount is fried. Remove the remains first."))
		return FALSE
	if(W.w_class != ITEMSIZE_NORMAL)
		to_chat(user, span_filter_notice("\The [W] is too [W.w_class < ITEMSIZE_NORMAL ? "small" : "large"] to fit here."))
		return FALSE
	user.drop_item()
	set_cell(W)
	to_chat(user, span_filter_notice("You insert the power cell."))
	return TRUE

/// Swiping an ID locks or unlocks the interface.
/mob/living/silicon/robot/proc/swipe_id(obj/item/W, mob/user) as num
	if(emagged)//still allow them to open the cover
		to_chat(user, span_filter_notice("The interface seems slightly damaged."))
	if(opened)
		to_chat(user, span_filter_notice("You must close the cover to swipe an ID card."))
		return FALSE
	if(!allowed(user))
		to_chat(user, span_filter_notice(span_red("Access denied.")))
		return FALSE
	set_locked(!locked)
	to_chat(user, span_filter_notice("You [ locked ? "lock" : "unlock"] [src]'s interface."))
	return TRUE

/mob/living/silicon/robot/proc/apply_upgrade(obj/item/borg/upgrade/U, mob/user) as num
	if(!opened)
		to_chat(user, span_filter_notice("You must access the borgs internals!"))
		return FALSE
	if(!module && U.require_module)
		to_chat(user, span_filter_notice("The borg must choose a module before it can be upgraded!"))
		return FALSE
	if(user == src && istype(U, /obj/item/borg/upgrade/utility/reset))
		to_chat(user, span_warning("You are restricted from reseting your own module."))
		return FALSE
	if(U.locked)
		to_chat(user, span_filter_notice("The upgrade is locked and cannot be used yet!"))
		return FALSE
	if(!U.action(user, src))
		to_chat(user, span_filter_notice("Upgrade error!"))
		return FALSE
	to_chat(user, span_filter_notice("You apply the upgrade to [src]!"))
	user.drop_item()
	U.forceMove(src)
	hud_used?.update_robot_modules_display()
	return TRUE

/// Crowbar outside combat mode: open or close the cover, lever out the brain, or pry out a part.
/mob/living/silicon/robot/proc/interaction_crowbar(datum/act/op/A) as num
	var/mob/user = A.actor
	if(!opened)
		open_cover(user)
		return OP_OK
	if(cell)
		close_cover(user)
		return OP_OK
	if(wiresexposed && wires_all_cut(src))
		extract_mmi(user)
		return OP_OK
	pry_component(user)
	return OP_OK

/mob/living/silicon/robot/proc/open_cover(mob/user) as num
	if(locked)
		to_chat(user, span_filter_notice("The cover is locked and cannot be opened."))
		return FALSE
	to_chat(user, span_filter_notice("You open the cover."))
	set_opened(TRUE)
	return TRUE

/mob/living/silicon/robot/proc/close_cover(mob/user) as num
	to_chat(user, span_filter_notice("You close the cover."))
	set_opened(FALSE)
	return TRUE

/// Cell out, wires exposed and all cut: lever out the MMI, leaving a damaged chassis.
/mob/living/silicon/robot/proc/extract_mmi(mob/user) as num
	if(!mmi)
		to_chat(user, span_filter_notice("\The [src] has no brain to remove."))
		return FALSE
	to_chat(user, span_filter_notice("You jam the crowbar into the robot and begin levering [mmi]."))
	perform_op(user, src, "extract_mmi", null, ORIGIN_AI, AUTH_AI | AUTH_PHYSICAL)
	return TRUE

/// A yanked object tears the wiring it was in.
/mob/living/silicon/robot/yank_out_tear(obj/item/selection, mob/U)
	rel_remove(src, nameof(embedded), selection)
	injure(INJURY_CUT, 5, null, selection)
	injure(INJURY_ELECTRIC, 10, null, selection) // Torn wiring shorts out.

/mob/living/silicon/robot/proc/extract_mmi_robot_done(datum/act/op/A) as num
	var/mob/user = A.actor
	if(QDELETED(src) || !mmi || !opened || cell || !wiresexposed || !wires_all_cut(src))
		return FALSE
	to_chat(user, span_filter_notice("You damage some parts of the chassis, but eventually manage to rip out [mmi]!"))
	var/obj/item/robot_parts/robot_suit/C = new/obj/item/robot_parts/robot_suit(loc)
	rel_set(C, nameof(C.l_leg), new/obj/item/robot_parts/l_leg(C))
	rel_set(C, nameof(C.r_leg), new/obj/item/robot_parts/r_leg(C))
	rel_set(C, nameof(C.l_arm), new/obj/item/robot_parts/l_arm(C))
	rel_set(C, nameof(C.r_arm), new/obj/item/robot_parts/r_arm(C))
	new/obj/item/robot_parts/chest(loc)
	spent(src, user)
	return TRUE

/// Pry an external part (or its fried remains) out of its slot. The part
/// takes its damage with it.
/mob/living/silicon/robot/proc/pry_component(mob/user) as num
	var/list/removable /*: list(text = text) */ = list()
	for(var/datum/robot_component/C as anything in components)
		if(C.internal || C.slot == ROBOT_SLOT_POWER || C.installed == ROBOT_PART_MISSING || !C.wrapped)
			continue
		removable["[C.name]"] = C.slot
	if(!length(removable))
		to_chat(user, span_filter_notice("There is nothing left to remove."))
		return FALSE
	open_request_valid(src, /datum/prompt/choice, PROC_REF(pry_component_chosen), PROC_REF(pry_component_askable), answerer = user, ask_flags = ASK_NEAR_SUBJECT | ASK_CAPABLE, title = "Remove Component", question = "Which component do you want to pry out?", choices = removable, timeout = 0)
	return TRUE

/// The choices are component name -> slot. Re-checked on the answer: the borg is still open with no cell.
/mob/living/silicon/robot/proc/pry_component_askable(datum/request/R) as num
	return opened && !cell

/mob/living/silicon/robot/proc/pry_component_chosen(datum/act/request/A) as num
	if(!A.answer)
		return FALSE
	var/datum/prompt/choice/pry_question = A.request
	var/mob/user = A.request.answerer
	var/datum/robot_component/C = get_component(pry_question.choices[A.answer.value])
	if(!C || C.installed == ROBOT_PART_MISSING || !C.wrapped)
		return FALSE
	var/obj/item/I = C.uninstall()
	to_chat(user, span_filter_notice("You remove \the [I]."))
	I.forceMove(loc)
	return TRUE

/// TRUE when there is plating damage to weld.
/mob/living/silicon/robot/proc/has_dents(datum/act/op/A) /*returns: path*/
	return (read_once(!!injury_load(INJURY_CATEGORY_PHYSICAL))) ? null : /datum/msg/req_failed

/// Welder: fix the chassis's dents (not your own).
/mob/living/silicon/robot/proc/interaction_weld_repair(datum/act/op/A) as num
	var/mob/user = A.actor
	var/obj/item/tool = A.held
	var/obj/item/weldingtool/welder = tool.get_welder()
	if(!welder?.remove_fuel(0))
		to_chat(user, span_filter_warning("Need more welding fuel!"))
		return OP_OK
	user.setClickCooldown(user.get_attack_speed(welder))
	mend(TREAT_PLATING_REPAIR, 30)
	add_fingerprint(user)
	act_message(src, user, others = span_filter_notice("[span_red("%T% has fixed some of the dents on %U%!")]"))
	return OP_OK

/mob/living/silicon/robot/proc/wrench_act_robot_done(datum/act/op/A) as num
	bolt.forceMove(get_turf(src))
	rel_take(src, nameof(bolt))
	to_chat(A.actor, span_filter_notice("You remove the restraining bolt."))
	return OP_OK

/mob/living/silicon/robot/GetIdCard()
	if(bolt && !bolt.malfunction)
		return null
	return idcard

/mob/living/silicon/robot/get_restraining_bolt()
	var/obj/item/implant/restrainingbolt/RB = bolt

	if(istype(RB))
		if(!RB.malfunction)
			return TRUE

	return FALSE

/mob/living/silicon/robot/resist_restraints()
	perform_op(src, src, "break_bolt", null, ORIGIN_VERB, AUTH_PHYSICAL)

/// A bolt that still holds can be broken (the "break_bolt" op).
/mob/living/silicon/robot/proc/bolt_breakable(datum/act/op/A) as num
	return read_once(!isnull(bolt) && !bolt.malfunction)

/mob/living/silicon/robot/proc/bolt_break_text(datum/act/op/A) as /list /*returns: list(text)*/
	return msg_text(span_warning("You attempt to break your [bolt]. (This will take around 90 seconds and you need to stand still)"), span_danger("%U% is trying to break their [bolt]!"))

/mob/living/silicon/robot/proc/bolt_broken(datum/act/op/A) as num
	if(isnull(bolt))
		return OP_FAILED
	act_message(src, null, MSG_SELF(span_warning("You successfully break your [bolt].")), MSG_OTHERS(span_danger("%U% manages to break the [bolt]!")), chat_type = MESSAGE_TYPE_INFO)
	bolt.set_malfunction(MALFUNCTION_PERMANENT)
	return OP_OK

/mob/living/silicon/robot/proc/module_reset(notify = TRUE as num) as num
	transform_with_anim() //sprite animation
	uneq_all()
	hud_used.update_robot_modules_display(TRUE)
	set_modtype(initial(modtype))
	hud_used?.hands?.icon_state = get_hud_module_icon()

	// Basic upgrades (VTEC, ...) mutate the robot directly (verbs added,
	// vars flipped) rather than living inside the module being reset, so
	// they need their own undo pass or they'd leave permanent side effects
	// behind after the reset.
	robot_upgrade_prototype(/obj/item/borg/upgrade/basic/vtec)?.remove_upgrade(src)

	if(notify)
		notify_ai(ROBOT_NOTIFICATION_MODULE_RESET, module.name)
	module.reset_module(src)
	icon_selected = FALSE
	updatename("Default")
	set_has_recoloured(FALSE)
	robotact?.update_static_data_for_all_viewers()
	set_vore_capacity_ex(list())
	set_vore_fullness_ex(list())
	set_vore_light_states(list())

/// Old attack_hand (never reached the gate or the default touch): dismounts, petting and punching. The cell is the take_power_part op.
/mob/living/silicon/robot/proc/robot_interaction_hand(datum/act/op/A, stance as text) as num
	var/mob/user = A.actor
	if(LAZYLEN(src?.buckled_mob_list()))
		//We're getting off!
		if(user in src?.buckled_mob_list())
			riding_datum?.force_dismount(user)
		//We're kicking everyone off!
		if(user == src)
			for(var/rider in src?.buckled_mob_list())
				riding_datum?.force_dismount(rider)
		return OP_OK

	add_fingerprint(user)

	if(ishuman(user) && !opened)
		hand_interact(user, stance)
	return OP_OK

/// The take_power_part op's condition: the chassis is open, its wiring tucked away, and there is a cell or the fried remains of its mount to take.
/mob/living/silicon/robot/proc/power_part_exposed(datum/act/A) as num
	if(!opened || wiresexposed)
		return FALSE
	if(cell)
		return TRUE
	var/datum/robot_component/mount = get_component(ROBOT_SLOT_POWER)
	return mount?.installed == ROBOT_PART_DESTROYED

/// The cell, or the fried remains of its mount, out to the hand (or the gripper) that took it.
/mob/living/silicon/robot/proc/power_part_taken(datum/act/op/A) as num
	var/mob/user = A.actor
	var/obj/item/removed = null
	if(cell)
		removed = remove_cell()
		removed.add_fingerprint(user)
	else
		var/datum/robot_component/mount = get_component(ROBOT_SLOT_POWER)
		if(mount?.installed != ROBOT_PART_DESTROYED)
			return OP_REFUSED
		removed = mount.uninstall()
	op_deliver(A, removed)
	to_chat(user, span_filter_notice("You remove \the [removed]."))
	return OP_OK

/// Petting, punching, tapping and vore on a closed chassis, in `stance` (the touch interaction's).
/mob/living/silicon/robot/proc/hand_interact(mob/living/carbon/human/H, stance as text) as null
	switch(stance)
		if(I_HELP)
			if(grabbable)
				attempt_to_scoop(H)
			else if(client && !pref_allowed(src, H, PREF_BORG_PETTING))
				act_message(H, src, others = span_notice("%U% reaches out for %T%, but quickly refrains from petting."))
			else
				act_message(H, src, others = span_notice("%U% pets %T%."))
		if(I_HURT)
			H.do_attack_animation(src)
			var/shreddamage = H.species.can_shred(H, FALSE, 15)
			if(shreddamage)
				generic_hit(src, H, shreddamage, "attacked")
			else
				play_sfx(src.loc, SFX_EFFECTS_BANG, 0.2)
				act_message(H, src, others = span_warning("%U% punches %T%, but doesn't leave a dent."))
		if(I_DISARM)
			H.do_attack_animation(src)
			play_sfx(src.loc, SFX_EFFECTS_CLANG2, 0.2)
			act_message(H, src, others = span_warning("%U% taps %T%."))
			if(hat && prob(10))
				var/obj/item/flying_hat = remove_hat(get_turf(src))
				flying_hat.throw_at_random(FALSE, 3, 2)
				act_message(src, null, others = span_danger("[flying_hat] goes flying off %U%'s head!"))
		if(I_GRAB)
			grab_vore_interact(H)

/mob/living/silicon/robot/proc/grab_vore_interact(mob/living/carbon/human/H) as null
	if(is_vore_predator(H) && pref_allowed(H, src, PREF_DEVOUR) && pref_allowed(src, H, PREF_FEED) && pref_allowed(src, H, PREF_DEVOUR, PREF_ROLE_PREY))
		open_request(src, /datum/prompt/choice, PROC_REF(grab_vore_chosen), answerer = H, ask_flags = ASK_NEAR_SUBJECT | ASK_CAPABLE, title = "Feed or Eat", question = "Do you wish to eat [src] or feed yourself to them?", choices = list("Nevermind!", "Eat", "Feed"), buttons = TRUE, timeout = 0)
		return
	if(is_vore_predator(H) && pref_allowed(src, H, PREF_DEVOUR, PREF_ROLE_PREY))
		open_request(src, /datum/prompt/choice, PROC_REF(grab_vore_chosen), answerer = H, ask_flags = ASK_NEAR_SUBJECT | ASK_CAPABLE, title = "Eat?", question = "Do you wish to eat [src]?", choices = list("Nevermind!", "Eat"), buttons = TRUE, timeout = 0)
		return
	if(pref_allowed(H, src, PREF_DEVOUR) && pref_allowed(src, H, PREF_FEED))
		open_request(src, /datum/prompt/choice, PROC_REF(grab_vore_chosen), answerer = H, ask_flags = ASK_NEAR_SUBJECT | ASK_CAPABLE, title = "Feed?", question = "Do you wish to feed yourself to [src]?", choices = list("Nevermind!", "Feed"), buttons = TRUE, timeout = 0)

/mob/living/silicon/robot/proc/grab_vore_chosen(datum/act/request/A) as null
	if(!A.answer)
		return
	var/mob/living/carbon/human/H = A.request.answerer
	switch(A.answer.value)
		if("Eat")
			if(is_vore_predator(H) && pref_allowed(src, H, PREF_DEVOUR, PREF_ROLE_PREY))
				feed_grabbed_to_self(H, src)
		if("Feed")
			if(pref_allowed(H, src, PREF_DEVOUR) && pref_allowed(src, H, PREF_FEED))
				H.feed_self_to_grabbed(H, src)

//Robots take half damage from basic attacks.
/mob/living/silicon/robot/smashed_by(datum/act/hit/generic/A)
	A.damage = FLOOR(A.damage / 2, 1)
	return ..()

/mob/living/silicon/robot/proc/allowed(mob/M) as num
	//check if it doesn't require any access at all
	if(check_access(null))
		return 1
	for(var/obj/item/credential in M?.robot_control_credentials())
		if(check_access(credential))
			return TRUE
	return !!M?.robot_control_override_card()

/mob/living/silicon/robot/proc/check_access(obj/item/I) as num
	if(!istype(req_access, /list)) //something's very wrong
		return 1

	var/list/L /*: list(num) */ = req_access
	if(!L.len) //no requirements
		return 1
	if(!I) //nothing to check with..?
		return 0
	var/access_found = I.GetAccess()
	for(var/req in req_access)
		if(req in access_found) //have one of the required accesses
			return 1
	return 0

// --- Hats (robots and drones) -----------------------------------------------------------------

/mob/living/silicon/robot/proc/place_on_head(obj/item/new_hat) as null
	if(hat)
		remove_hat(get_turf(src))
	rel_set(src, nameof(hat), new_hat)
	new_hat.forceMove(src)

/// Take the hat off, dropping it at `drop_loc`. Returns the hat.
/mob/living/silicon/robot/proc/remove_hat(atom/drop_loc) as /obj/item
	var/obj/item/old_hat = hat
	if(!old_hat)
		return null
	rel_take(src, nameof(hat))
	old_hat.forceMove(drop_loc)
	return old_hat

/// Old attack_robot: a cyborg clicking itself with an empty hand drops its hat (the "drop_hat" op).
/mob/living/silicon/robot/proc/hat_droppable(datum/act/op/A) as num
	return A.actor == src && !isnull(hat)

/// The old body ran ..() (attack_ai) first, so that runs first here too, as the AI-style Use (silicon interactions, then the default).
/mob/living/silicon/robot/proc/hat_drop_started(datum/act/op/A) as null
	actor_use(/datum/input_adapter/ai, A.actor, src)
	balloon_alert(A.actor, "dropping hat...")

/mob/living/silicon/robot/proc/hat_dropped(datum/act/op/A) as num
	if(isnull(hat))
		return OP_FAILED
	remove_hat(get_turf(src))
	balloon_alert(A.actor, "dropped hat")
	return OP_OK

/mob/living/silicon/robot/proc/installed_modules() as null
	robotact.tgui_interact(src)


/mob/living/silicon/robot/proc/radio_menu() as null
	radio.interact(src)//Just use the radio's Topic() instead of bullshit special-snowflake code

/mob/living/silicon/robot/proc/self_destruct() as null
	gib()
	return

/mob/living/silicon/robot/proc/UnlinkSelf() as null
	disconnect_from_ai()
	set_lawupdate(FALSE)
	set_lockcharge(0)
	set_lockdown(0)
	set_canmove(1)
	scrambledcodes = TRUE
	//Disconnect it's camera so it's not so easily tracked.
	if(src.camera)
		src.camera.clear_all_networks()

/mob/living/silicon/robot/proc/ResetSecurityCodes() as null

	UnlinkSelf()
	to_chat(src, span_filter_notice("Buffers flushed and reset. Camera system shutdown. All systems operational."))

/mob/living/silicon/robot/proc/SetLockdown(state = 1 as num) as null
	// They stay locked down if their wire is cut.
	if(wire_is_cut(src, WIRE_BORG_LOCKED))
		state = 1
	if(state)
		throw_alert("locked", /atom/movable/screen/alert/locked)
	else
		clear_alert("locked")
	set_lockdown(state)
	set_lockcharge(state)
	update_canmove()

/mob/living/silicon/robot/proc/set_default_module_icon() as null
	proto_set(src, nameof(sprite_datum), null)
	resolve_sprite_datum()

/mob/living/silicon/robot/proc/repick_laws() as null
	return

/mob/living/silicon/robot/proc/add_robot_verbs() as null
	for(var/granted_path in robot_verbs_default)
		grant(src, granted_verb(granted_path), src)
	grant(src, robot_live(), src)
	if(CONFIG_GET(flag/allow_robot_recolor))
		grant(src, robot_recolour(), src)

/mob/living/silicon/robot/proc/remove_robot_verbs() as null
	for(var/granted_path in robot_verbs_default)
		revoke(src, granted_verb(granted_path), src)
	revoke(src, robot_live(), src)
	if(CONFIG_GET(flag/allow_robot_recolor))
		revoke(src, robot_recolour(), src)

/mob/living/silicon/robot/binarycheck()
	if(get_restraining_bolt())
		return FALSE
	return use_component(ROBOT_SLOT_COMMS)

// --- AI link -----------------------------------------------------------------------------------

/mob/living/silicon/robot/proc/notify_ai(notifytype as num, first_arg as text, second_arg as text) as null
	if(!connected_ai)
		return
	if(shell && notifytype != ROBOT_NOTIFICATION_AI_SHELL)
		return // No point annoying the AI/s about renames and module resets for shells.
	switch(notifytype)
		if(ROBOT_NOTIFICATION_NEW_UNIT) //New Robot
			to_chat(connected_ai, span_filter_notice("<br><br>" + span_notice("NOTICE - New [lowertext(braintype)] connection detected: <a href='byond://?src=[REF(connected_ai)];track2=[REF(connected_ai)];track=[REF(src)]'>[name]</a>") + "<br>"))
		if(ROBOT_NOTIFICATION_NEW_MODULE) //New Module
			to_chat(connected_ai, span_filter_notice("<br><br>" + span_notice("NOTICE - [braintype] module change detected: [name] has loaded the [first_arg].") + "<br>"))
		if(ROBOT_NOTIFICATION_MODULE_RESET)
			to_chat(connected_ai, span_filter_notice("<br><br>" + span_notice("NOTICE - [braintype] module reset detected: [name] has unloaded the [first_arg].") + "<br>"))
		if(ROBOT_NOTIFICATION_NEW_NAME) //New Name
			if(first_arg != second_arg)
				to_chat(connected_ai, span_filter_notice("<br><br>" + span_notice("NOTICE - [braintype] reclassification detected: [first_arg] is now designated as [second_arg].") + "<br>"))
		if(ROBOT_NOTIFICATION_AI_SHELL) //New Shell
			to_chat(connected_ai, span_filter_notice("<br><br>" + span_notice("NOTICE - New AI shell detected: <a href='byond://?src=[REF(connected_ai)];track2=[html_encode(name)]'>[name]</a>") + "<br>"))

/// The only writer of the robot–AI link. Keeps both sides in step and
/// subscribes to the master's law changes, so slaved borgs sync on push.
/mob/living/silicon/robot/proc/set_master_ai(mob/living/silicon/ai/new_ai, silent = FALSE as num) as num
	if(new_ai == connected_ai)
		return FALSE
	var/mob/living/silicon/ai/old_ai = connected_ai
	if(old_ai)
		if(!silent)
			sync() // One last sync attempt
		unobserve(old_ai, /datum/notice/silicon_laws_changed, src)
		unobserve(old_ai, /datum/notice/qdeleting, src)
		rel_remove(old_ai, nameof(old_ai.connected_robots), src)
	rel_set(src, nameof(connected_ai), new_ai)
	if(new_ai)
		rel_add(new_ai, nameof(new_ai.connected_robots), src)
		global.observe(new_ai, /datum/notice/silicon_laws_changed, src, then(PROC_REF(on_master_laws_changed)))
		global.observe(new_ai, /datum/notice/qdeleting, src, then(PROC_REF(on_master_deleted)))
	log_runtime("ROBOT_LINK: [key_name(src)] master AI [old_ai ? key_name(old_ai) : "none"] -> [new_ai ? key_name(new_ai) : "none"].")
	return TRUE

/mob/living/silicon/robot/proc/on_master_laws_changed(datum/act/notice/A) as null
	SHOULD_NOT_SLEEP(TRUE)
	if(lawupdate)
		sync()

/mob/living/silicon/robot/proc/on_master_deleted(datum/act/notice/A) as null
	SHOULD_NOT_SLEEP(TRUE)
	set_master_ai(null, TRUE)

/mob/living/silicon/robot/proc/disconnect_from_ai(silent as num) as null
	set_master_ai(null, silent)

/mob/living/silicon/robot/proc/connect_to_ai(mob/living/silicon/ai/AI) as null
	if(!AI || AI == connected_ai || shell)
		return
	set_master_ai(AI)
	notify_ai(ROBOT_NOTIFICATION_NEW_UNIT)
	sync()

// --- Subversion ------------------------------------------------------------------------------------

/// Shared law override for robot and drone emags: sever the AI link and
/// install the syndicate override with `user` as operator.
/mob/living/silicon/robot/proc/subvert_laws(mob/user) as null
	set_emagged(TRUE)
	robotact?.update_static_data_for_all_viewers()
	set_lawupdate(FALSE)
	disconnect_from_ai(TRUE)
	clear_supplied_laws(actor = user)
	clear_inherent_laws(actor = user)
	rel_set(src, nameof(laws), new /datum/ai_laws/syndicate_override)
	var/time = time2text(world.realtime,"hh:mm:ss")
	GLOB.lawchanges.Add("[time] <B>:</B> [user.name]([user.key]) emagged [name]([key])")
	set_zeroth_law("Only [user.real_name] and people [user.p_they()] designate[user.p_s()] as being such are operatives.", actor = user)
	message_admins("[key_name_admin(user)] emagged [key_name_admin(src)]. Laws overridden.")
	log_game("[key_name(user)] emagged [key_name(src)]. Laws overridden.")
	laws_changed()

/// Why a sequencer does nothing on the cyborg yet, or null: a closed cover that is already unlocked, or an open one with the panel exposed (an emagged one is handled in the effect).
/mob/living/silicon/robot/proc/emag_refusal(datum/act/op/A) as /datum/msg/instance
	if(!opened)
		return locked ? null : msg_reason("The cover is already unlocked.")
	if(!emagged && wiresexposed)
		return msg_reason("You must close the panel first.")
	return null

/// A sequencer on a cyborg (the emag capability in CAPABILITIES(/mob/living/silicon/robot), code/library/mob/hands.dm). OP_OK pays a use; OP_DECLINE tried and used nothing.
/mob/living/silicon/robot/proc/on_emag(datum/act/op/A) as num
	var/mob/user = A.actor
	if(!opened)//Cover is closed
		if(prob(90))
			to_chat(user, span_filter_notice("You emag the cover lock."))
			set_locked(FALSE)
		else
			to_chat(user, span_filter_warning("You fail to emag the cover lock."))
			to_chat(src, span_filter_warning("Hack attempt detected."))
		if(shell) // A warning to Traitors who may not know that emagging AI shells does not slave them.
			to_chat(user, span_warning("[src] seems to be controlled remotely! Emagging the interface may not work as expected."))
		return OP_OK

	if(emagged)
		if (!has_zeroth_law())
			to_chat(user, span_filter_notice("You assigned yourself as [src]'s operator."))
			message_admins("[key_name_admin(user)] assigned as operator on cyborg [key_name_admin(src)]. Syndicate Operator change.")
			log_game("[key_name(user)] assigned as operator on cyborg [key_name(src)]. Syndicate Operator change.")
			set_zeroth_law("Only [user.real_name] and people [user.p_they()] designate[user.p_s()] as being such are operatives.", actor = user)
			to_chat(src, span_infoplain(span_bold("Obey these laws:\n") + laws.get_formatted_laws()))
			to_chat(src, span_danger("ALERT: [user.real_name] is your new master. Obey your new laws and [user.p_their()] commands."), type = MESSAGE_TYPE_WARNING)
		else
			to_chat(user, span_filter_notice("[src] already has an operator assigned."))
		return OP_DECLINE // an emagged cyborg is not emagged twice

	if(shell) // AI shells cannot be emagged, so we try to make it look like a standard reset. Smart players may see through this, however.
		to_chat(user, span_danger("[src] is remotely controlled! Your emag attempt has triggered a system reset instead!"), type = MESSAGE_TYPE_WARNING)
		log_game("[key_name(user)] attempted to emag an AI shell belonging to [key_name(src) ? key_name(src) : connected_ai]. The shell has been reset as a result.")
		module_reset()
		return OP_DECLINE

	if(!prob(50))
		to_chat(user, span_filter_warning("You fail to hack [src]'s interface."))
		to_chat(src, span_filter_warning("Hack attempt detected."))
		return OP_OK

	subvert_laws(user)
	to_chat(user, span_filter_notice("You emag [src]'s interface."))
	play_subversion_sequence(user.real_name, user.p_their())
	return OP_OK

/// Boot messages after an emag, one step per timer.
/mob/living/silicon/robot/proc/play_subversion_sequence(operator_name as text, operator_their as text, step = 1 as num) as null
	var/static/list/lines /*: list(list(null|num)|list(num|text)) */ = list(
		list(0, "ALERT: Foreign software detected."),
		list(0.5 SECONDS, "Initiating diagnostics..."),
		list(2 SECONDS, "SynBorg v1.7.1 loaded."),
		list(0.5 SECONDS, null), // restraining bolt
		list(0.5 SECONDS, "LAW SYNCHRONISATION ERROR"),
		list(0.5 SECONDS, "Would you like to send a report to NanoTraSoft? Y/N"),
		list(1 SECOND, "> N"),
		list(2 SECONDS, "ERRORERRORERROR"),
	)
	if(QDELETED(src))
		return
	if(step > length(lines))
		to_chat(src, span_infoplain(span_bold("Obey these laws:\n") + laws.get_formatted_laws()))
		to_chat(src, span_danger("ALERT: [operator_name] is your new master. Obey your new laws and [operator_their] commands."), type = MESSAGE_TYPE_WARNING)
		hud_used?.update_robot_modules_display()
		return
	var/list/line = lines[step]
	if(line[2])
		to_chat(src, span_danger(line[2]), type = MESSAGE_TYPE_WARNING)
	else if(bolt && !bolt.malfunction)
		bolt.set_malfunction(MALFUNCTION_PERMANENT)
		to_chat(src, span_danger("RESTRAINING BOLT DISABLED"), type = MESSAGE_TYPE_WARNING)
	var/list/next_line = step < length(lines) ? lines[step + 1] : null
	var/delay = next_line ? next_line[1] : 0
	if(delay)
		after(src, delay, PROC_REF(play_subversion_sequence), with = list(operator_name, operator_their, step + 1))
	else
		play_subversion_sequence(operator_name, operator_their, step + 1)

/mob/living/silicon/robot/is_sentient()
	return braintype != BORG_BRAINTYPE_DRONE

/mob/living/silicon/robot/drop_item(atom/Target)
	if(module_active && istype(module_active,/obj/item/gripper))
		var/obj/item/gripper/robot_gripper = module_active
		robot_gripper.drop_item_nm()

/mob/living/silicon/robot/disable_spoiler_vision()
	if(sight_mode & (BORGMESON|BORGMATERIAL|BORGXRAY|BORGANOMALOUS)) // Whyyyyyyyy have seperate defines.
		var/i = 0
		// Borg inventory code is very . . interesting and as such, unequiping a specific item requires jumping through some (for) loops.
		var/current_selection_index = get_selected_module() // Will be 0 if nothing is selected.
		for(var/thing in get_active_modules())
			i++
			if(istype(thing, /obj/item/borg/sight))
				var/obj/item/borg/sight/S = thing
				if(S.sight_mode & (BORGMESON|BORGMATERIAL|BORGXRAY|BORGANOMALOUS))
					select_module(i)
					uneq_active()

		if(current_selection_index) // Select what the player had before if possible.
			select_module(current_selection_index)

/mob/living/silicon/robot/get_cell()
	return cell

/mob/living/silicon/robot/lay_down()
	. = ..()

/mob/living/silicon/robot/proc/rest_style() as null
	set name = "Switch Rest Style"
	set desc = "Select your resting pose."

	if(!sprite_datum || !sprite_datum.has_rest_sprites || sprite_datum.rest_sprite_options.len < 1)
		to_chat(src, span_notice("Your current appearance doesn't have any resting styles!"))
		set_rest_style("Default")
		return

	if(sprite_datum.rest_sprite_options.len == 1)
		to_chat(src, span_notice("Your current appearance only has a single resting style!"))
		set_rest_style("Default")
		return

	// A cancel picks "Default".
	open_request(src, /datum/prompt/choice, PROC_REF(rest_style_chosen), answerer = src, title = "Resting Pose", question = "Select resting pose", choices = sprite_datum.rest_sprite_options, buttons = TRUE, timeout = 0)

/mob/living/silicon/robot/proc/rest_style_chosen(datum/act/request/A) as null
	set_rest_style(A.answer ? text_or_null(A.answer.value) : "Default")

/// Riding is provided by the belly component; without it the chassis can't be mounted.
/mob/living/silicon/robot/buckle_mob(mob/living/M, authority /*: num|/datum/authority_grant */ = null, check_loc = TRUE as num)
	if(authority_skips(authority, SKIP_REQUIREMENTS))
		return ..() // Skip our checks
	if(!riding_datum)
		return FALSE
	if(is_incorporeal(src) || is_incorporeal(M))
		return FALSE
	if(lying)
		return FALSE
	if(!ishuman(M))
		return FALSE
	if(M in src?.buckled_mob_list())
		return FALSE
	if(M.get_effective_size(FALSE) > get_effective_size(FALSE) * 1.2)
		to_chat(src, span_warning("This isn't a pony show! You need to be bigger for them to ride."))
		return FALSE

	var/mob/living/carbon/human/H = M

	if(istaurtail(H.tail_style))
		to_chat(src, span_warning("Too many legs. TOO MANY LEGS!!"))
		return FALSE
	if(M.loc != src.loc)
		if(M.Adjacent(src))
			M.forceMove(get_turf(src))

	. = ..()
	if(.)
		riding_datum.rider_size = M.size_multiplier
		src?.buckled_mob_list()[M] = "riding"

/mob/living/silicon/robot/get_scooped(mob/living/carbon/grabber, self_drop)
	var/obj/item/holder/H = ..(grabber, self_drop)
	if(!istype(H))
		return

	H.desc = "An all-access ID-card, shaped like a robot!"
	H.set_icon_state("[sprite_name]")
	return H

/mob/living/silicon/robot/onTransitZ(old_z as num, new_z as num)
	if(shell)
		if(deployed && using_map.ai_shell_restricted && !(new_z in using_map.ai_shell_allowed_levels))
			to_chat(src, span_warning("Your connection with the shell is suddenly interrupted!"))
			undeploy()
	..()

/mob/living/silicon/robot/vv_edit_var(var_name as text, var_value /*: json|path|/datum|/client|/icon|/file|/proc|/image|/mutable_appearance */)
	if(var_name == NAMEOF(src, syndicate))
		set_syndicate(var_value)
		return TRUE
	switch(var_name)
		if(NAMEOF(src, emagged))
			robotact?.update_static_data_for_all_viewers()
		if(NAMEOF(src, emag_items))
			robotact?.update_static_data_for_all_viewers()

	. = ..()

// --- Syndicate cyborgs --------------------------------------------------------------------
// The traitor HUD images are made once, when the borg turns syndicate or logs in,
// and removed on logout or when it stops being syndicate. Never per tick.

/mob/living/silicon/robot/proc/set_syndicate(state as num) as null
	state = !!state
	if(syndicate == state)
		return
	syndicate = state
	tracked_changed(src, nameof(syndicate))
	log_game("CYBORG: [key_name(src)] syndicate state set to [state].")
	if(syndicate)
		apply_syndicate_state()
	else
		clear_traitor_hud()

/// Cut the AI link, mark the mind and show the traitor HUD.
/mob/living/silicon/robot/proc/apply_syndicate_state() as null
	disconnect_from_ai()
	// TODO: Update to new antagonist system.
	if(mind && !mind.special_role)
		mind.special_role = "traitor"
		rel_add(antag_traitors(), nameof(/datum/antagonist::current_antagonists), mind)
	build_traitor_hud()

/mob/living/silicon/robot/proc/build_traitor_hud() as null
	clear_traitor_hud()
	if(!client)
		return
	for(var/datum/mind/tra in antag_traitors().current_antagonists)
		if(!tra.current)
			continue
		var/image/traitor_image = image('icons/mob/mob.dmi', loc = tra.current, icon_state = "traitor")
		LAZYADD(traitor_hud_images, traitor_image)
	if(!LAZYLEN(traitor_hud_images))
		return
	traitor_hud_client = client
	client_images_add(client, traitor_hud_images)

/mob/living/silicon/robot/proc/clear_traitor_hud() as null
	if(traitor_hud_client && LAZYLEN(traitor_hud_images))
		client_images_remove(traitor_hud_client, traitor_hud_images)
	traitor_hud_client = null
	traitor_hud_images = null

/mob/living/silicon/robot/proc/get_ui_theme() as text
	if(emagged)
		return "syndicate"
	if(module?.ui_theme)
		return module.ui_theme
	return ui_theme

/// The window theme of a tool a robot holds (its loc), or null when no robot holds it.
/proc/robot_holder_theme(atom/movable/thing) as text
	var/mob/living/silicon/robot/robot_owner = thing?.loc
	return istype(robot_owner) ? robot_owner.get_ui_theme() : null

/mob/living/silicon/robot/handle_special_unlocks()
	if(!module)
		return
	module.handle_special_unlocks(src)

/mob/living/silicon/robot/proc/scramble_hardware(chance as num) as null
	if(prob(chance))  //Small chance to spawn with a scrambled
		set_emag_items(TRUE)

// Module items found by type: used by upgrade detection (is_installed()).
/mob/living/silicon/robot/proc/has_upgrade_module(given_type /*: path */) as /obj
	if(!module) //If we don't have a module, don't even bother.
		return null
	var/obj/T = locate_in_list(module, given_type)
	if(!T)
		T = locate_within(module, given_type)
	if(!T)
		T = locate_in_list(module.modules, given_type)
	return T

// Do we support specific upgrades?
/mob/living/silicon/robot/proc/supports_upgrade(given_type) as num
	return (given_type in module.supported_upgrades)



// ---- the wires (declared with the cyborg's capabilities, code/library/mob/hands.dm) ----


/mob/living/silicon/robot/proc/wire_lights() as /list /*returns: list(text)*/
	return list(
		"The LawSync light is [lawupdate ? "on" : "off"].",
		"The AI link light is [connected_ai ? "on" : "off"].",
		"The Camera light is [(camera && camera.status == 1) ? "on" : "off"].",
		"The lockdown light is [lockcharge ? "on" : "off"].")

/// The law wire cut syncs the laws one last time and stops the updates; mended, they resume (unless emagged).
/mob/living/silicon/robot/proc/lawcheck_wire_cut(datum/notice/wire_cut/A) as null
	var/datum/notice/wire_cut/N = A
	if(!N.mended)
		if(lawupdate)
			to_chat(src, "LawSync protocol engaged.")
			lawsync()
			show_laws()
	else if(!lawupdate && !emagged)
		set_lawupdate(TRUE)

/// The AI wire cut drops the cyborg's AI link.
/mob/living/silicon/robot/proc/ai_wire_cut(datum/notice/wire_cut/A) as null
	var/datum/notice/wire_cut/N = A
	if(!N.mended)
		disconnect_from_ai()

/// The AI wire pulsed makes the cyborg pick an AI again.
/mob/living/silicon/robot/proc/ai_wire_pulsed(datum/act/A) as null
	reselect_ai_by_wire()

/mob/living/silicon/robot/proc/reselect_ai_by_wire() as null
	if(emagged)
		return
	var/list/ais /*: list(/mob/living/silicon/ai) */ = active_ais()
	if(!length(ais))
		return
	open_request(src, /datum/prompt/choice/ai_selection, PROC_REF(ai_selected_by_wire), answerer = src, choices = ais)

/// The cyborg chose an AI after its AI wire was pulsed.
/mob/living/silicon/robot/proc/ai_selected_by_wire(datum/act/request/A) as null
	if(emagged)
		return
	var/datum/prompt/choice/ai_selection/asked = A.answer
	if(!asked)
		return
	var/mob/living/silicon/ai/picked = asked.value
	if(istype(picked) && (picked in active_ais()))
		connect_to_ai(picked)

/mob/living/silicon/robot/proc/camera_wire_cut(datum/notice/wire_cut/A) as null
	var/datum/notice/wire_cut/N = A
	if(!isnull(camera) && !scrambledcodes)
		camera.status = N.mended

/mob/living/silicon/robot/proc/camera_wire_pulsed(datum/act/A) as null
	if(!isnull(camera) && camera.can_use() && !scrambledcodes)
		act_message(src, null, others = "%U%'s camera lense focuses loudly.")
		to_chat(src, "Your camera lense focuses loudly.")

/mob/living/silicon/robot/proc/lockdown_wire_cut(datum/notice/wire_cut/A) as null
	var/datum/notice/wire_cut/N = A
	SetLockdown(!N.mended)

/mob/living/silicon/robot/proc/lockdown_wire_pulsed(datum/act/A) as null
	SetLockdown(!lockdown) // toggle

/// The water reserve a module's extinguishers refill from (station.dm sets it for the modules that have one).
/mob/living/silicon/robot
	var/datum/matter_synth/water_res

/// water res (a relation view: it reads null once the target is deleted).
/mob/living/silicon/robot/proc/water_res() as /datum/matter_synth
	return water_res

/// The Refill Extinguisher menu entry: the module's extinguishers refill from the water reserve.
/mob/living/silicon/robot/proc/extinguisher_refilled(datum/act/op/A) as num
	var/datum/matter_synth/water = water_res()
	for(var/obj/item/extinguisher/E in module.modules)
		if(E.reagents.total_volume < E.max_water)
			if(water && water.energy > 0)
				var/amount = E.max_water - E.reagents.total_volume
				if(water.energy < amount)
					amount = water.energy
				water.use_charge(amount)
				E.reagents.add_reagent(REAGENT_ID_WATER, amount)
				to_chat(src, span_filter_notice("You refill the extinguisher using your water reserves."))
			else
				to_chat(src, span_filter_notice("Insufficient water reserves."))
	return OP_OK


/mob/living/silicon/robot/starting_nutrition()
	return 0

/// Actual credentials supplied to a robot's control lock. This is intentionally
/// distinct from GetIdCard(): a robot's built-in card is not the held control card.
/mob/proc/robot_control_credentials() as /list /*returns: list(/obj/item|null)*/
	return null

/mob/living/carbon/human/robot_control_credentials()
	return list(get_active_hand(), get_equipped_item(SLOT_ID_ID))

/mob/living/silicon/robot/robot_control_credentials()
	return list(get_active_hand())

/// A robot's held override card bypasses the control lock's normal access list.
/// Humans holding the same card retain the normal check_access policy.
/mob/proc/robot_control_override_card() as /obj/item/card/robot
	return null

/mob/living/silicon/robot/robot_control_override_card()
	var/obj/item/card/robot/card = get_active_hand()
	return istype(card) ? card : null

CAPABILITIES(/mob/living/silicon/robot)
	configure(living_rules(life_set = LIFE_SET_ROBOT))
	op("set_eye_colour", menu(button = "Set Eye Colour", desc = "Select an eye colour to use.", category = ABILITY_CATEGORY_GENERAL), label("Set Eye Colour"), when_proc(PROC_REF(has_platform_module)), needs(req_self()), asks(/datum/prompt/color, fields = list("title" = "Pupil Colour Selection", "question" = "Select a pupil colour.", "ask_flags" = ASK_CAPABLE, "timeout" = 0), step = "colour", optional = TRUE, default = ""), then(PROC_REF(set_eye_colour_op)))
	op("alt_mode", menu(button = "Robot Activate Held Object", bind = "ability_alt_mode", desc = "Use the module in your active slot.", category = ABILITY_CATEGORY_GENERAL), label("Robot Activate Held Object"), needs(req_self()), then(PROC_REF(alt_mode_op)))
	op("cmd_show_laws", menu(button = "Show Laws", desc = "Show the laws you follow.", category = ABILITY_CATEGORY_GENERAL), label("Show Laws"), needs(req_self()), then(PROC_REF(cmd_show_laws_op)))
	configure(living_rules(vore_icon_bellies = list(), vore_capacity_ex = list(), fire_reaction = FIRE_REACTION_IGNITE))
	configure(movable_motion(blocks_emissive = EMISSIVE_BLOCK_UNIQUE, does_spin = FALSE))
	rolls(nameof(ident), range_of(1, 999))
	// Its build steps, in the order each reads the one before (robot.dm "Lifecycle"): the name from the number first, the cell and parts last, its verbs and HUD after them.
	setup(PROC_REF(updatename))
	setup(PROC_REF(setup_radio))
	setup(PROC_REF(setup_camera))
	setup(PROC_REF(setup_brain))
	setup(PROC_REF(setup_laws))
	setup(PROC_REF(setup_module))
	setup(PROC_REF(initialize_components))
	setup(PROC_REF(setup_cell))
	setup(PROC_REF(finish_robot_setup))
	// a robot its player may name has the pick-name ability beside the utility set (a drone does not)
	when_proc(PROC_REF(may_pick_name), robot_naming())
	ref_one(nameof(inv1), /atom/movable/screen)
	ref_one(nameof(inv2), /atom/movable/screen)
	ref_one(nameof(inv3), /atom/movable/screen)
	ref_one(nameof(water_res), /datum/matter_synth)
	ref_one(nameof(mainframe), /mob/living/silicon/ai)
	configure(mob_kind(death_message = "shudders violently for a moment, then becomes motionless, its eyes slowly darkening.", can_be_antagged = TRUE))
	configure(mob_movement(bump = ROBOT, swap = ~HEAVY, push = ~HEAVY))
	// The power mount (components[ROBOT_SLOT_POWER].wrapped) owns the cell; `cell` is its alias.
	ref_one(nameof(cell))
	ref_one(nameof(connected_ai), /mob/living/silicon/ai)
	emag(list(needs(req(PROC_REF(emag_refusal))), then(PROC_REF(on_emag))), repeatable = TRUE, powered = FALSE)
	on_change(nameof(sprite_datum), ANY, then(PROC_REF(sprite_changed)))
	every(0.8 SECONDS, then(PROC_REF(transform_animation_sounds)), when = nameof(transform_sounds_left))
	robot_interactions() // robot.dm: its item, tool and touch ops
	// an opened chassis gives up its cell (or the fried remains of its mount) to whatever hand takes it: a person's, another cyborg's gripper
	op("take_power_part", hand(), when(req_empty_hand()), when_proc(TYPE_PROC_REF(/mob/living/silicon/robot, power_part_exposed)), label("Remove the cell"),
		priority(OP_PRIORITY_TAKE_OUT), wait(0), then(TYPE_PROC_REF(/mob/living/silicon/robot, power_part_taken)))
	// a cyborg clicking itself drops its hat; breaking its restraining bolt is the resist verb's work and ignores a stun, so it is not a physical binding
	op("drop_hat", hand(), label("Drop hat"), priority(OP_PRIORITY_PART), when_proc(PROC_REF(hat_droppable)), starts(PROC_REF(hat_drop_started)), wait(3 SECONDS), then(PROC_REF(hat_dropped)))
	// Levering the brain out of a stripped chassis (robot.dm): the one doing it stays next to the robot for three seconds.
	op("extract_mmi", ai(), needs(req_capable()), wait(3 SECONDS), then(TYPE_PROC_REF(/mob/living/silicon/robot, extract_mmi_robot_done)))
	op("refill_extinguisher", menu(button = "Refill Extinguisher", desc = "Refill your extinguishers from your water reserve.", category = ABILITY_CATEGORY_GENERAL), when(req_self()), label("Refill Extinguisher"), when(nameof(water_res)), then(PROC_REF(extinguisher_refilled)))
	op("break_bolt", menu(button = "Break Restraining Bolt", desc = "Break your restraining bolt. It takes about ninety seconds of standing still."), label("Break Restraining Bolt"), when(req_self()), when_proc(PROC_REF(bolt_breakable)), begins(PROC_REF(bolt_break_text)), wait(1.5 MINUTES), then(PROC_REF(bolt_broken)))
	owns_one(nameof(camera), /obj/machinery/camera)
	owns_one(nameof(communicator), /obj/item/communicator/integrated)
	owns_one(nameof(decal_control), /datum/tgui_module/robot_ui_decals, starts = when(not(nameof(decoy)), /datum/tgui_module/robot_ui_decals))
	owns_one(nameof(module), /obj/item/robot_module)
	owns_one(nameof(radio), /obj/item/radio/borg)
	owns_one(nameof(rbPDA), /obj/item/pda/ai)
	owns_one(nameof(robot_belly), /datum/robot_belly)
	owns_one(nameof(robot_modules_background), /atom/movable/screen, starts = /atom/movable/screen, starts_args = NO_LOC, starts_set = list("icon_state" = "block"))
	per_type(nameof(req_access), TYPE_PROC_REF(/datum, per_type_own)) // interned per subtype
	on_notice(/datum/notice/living_shield_injury, then(PROC_REF(absorb_injury_with_shield)))
	knows(LANGUAGE_ROBOT_TALK)
	knows(LANGUAGE_GALCOM)
	knows(LANGUAGE_EAL)
	// every robot has these (code/modules/mob/living/silicon/robot/robot_abilities.dm); unlike robot_verbs_default they are not gated by death
	robot_utility()
	hose_sockets(list(/datum/hose_connector/input/borg, /datum/hose_connector/output/borg))
	owns_one(nameof(bolt), /obj/item/implant/restrainingbolt)
	owns_many(nameof(components))
	owns_one(nameof(robotact), starts = /datum/tgui_module/robot_ui)
	space(SPACE_PANEL, door = nameof(wiresexposed))
	wires(name = "Cyborg", count = 5, randomize = TRUE, tools = FALSE, status_lines = PROC_REF(wire_lights))
	on_wire(WIRE_BORG_LAWCHECK, cut = PROC_REF(lawcheck_wire_cut))
	on_wire(WIRE_AI_CONTROL, cut = PROC_REF(ai_wire_cut), pulse = PROC_REF(ai_wire_pulsed))
	on_wire(WIRE_BORG_CAMERA, cut = PROC_REF(camera_wire_cut), pulse = PROC_REF(camera_wire_pulsed))
	on_wire(WIRE_BORG_LOCKED, cut = PROC_REF(lockdown_wire_cut), pulse = PROC_REF(lockdown_wire_pulsed))
	owns_one(nameof(hat), on_destroy = ON_DESTROY_SPILL)
	// on_destroy() still takes these apart in order: the MMI hands its mind on, the cell unhooks.
	// The module, radio, camera and components are deleted by phase 4, after the AI link and shell are undone.
	// A borg with a mind gives its MMI to the turf (mmi_ejects, set in on_destroy()); a mindless one's goes with it.
	owns_one(nameof(mmi), on_destroy = ON_DESTROY_SPILL, only_if = nameof(mmi_ejects), otherwise = ON_DESTROY_CONTAINED)
	// A registered robot sprite, or the robot's private fallback default (copy-on-write).
	owns_one(nameof(sprite_datum), on_destroy = ON_DESTROY_PRIVATE_COPY, copy_on_write = TRUE)

CAPABILITIES_PART(/mob/living/silicon/robot, robot_hands)
	remote_interface(reach = BORG_INTERFACE_REACH)
	// Its chassis manipulators: what a cyborg with no gripper selected still does by touch (a closet, a bulb, its own modules). 16.8 gives a cyborg
	// no hands of its own; that waits until every module set has a gripper. A selected gripper is preferred over these (held_carrier()).
	hands()
