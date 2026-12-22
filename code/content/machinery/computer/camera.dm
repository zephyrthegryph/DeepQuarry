//This file was auto-corrected by findeclaration.exe on 25.5.2012 20:42:31

/obj/machinery/computer/security
	name = "security camera monitor"
	desc = "Used to access the various cameras on the station."

	icon_keyboard = "security_key"
	icon_screen = "cameras"

	var/mapping = 0 as num//For the overview file, interesting bit of code.
	var/list/network = list() /* ALLOW(instance_list): d: camera console network filter; many call sites */ //: list(text)

	var/datum/tgui_module/camera/camera
	var/camera_datum_type = /datum/tgui_module/camera //: path /datum/tgui_module/camera

CAPABILITIES(/obj/machinery/computer/security)
	configure(light_glow(color = "#a91515"))
	owns_one(nameof(camera), /datum/tgui_module/camera, starts = PROC_REF(make_camera))
	op("station_map", menu(inspect_only = TRUE), label(".map"), needs(req_adjacent(), req_capable()), then(PROC_REF(interaction_station_map)))
	op("open_ui_impl", hand(), ungated(), priority(OP_PRIORITY_DEFAULT - 1), label("Use"), then(PROC_REF(interaction_open_ui_impl)))
	op("security_robot_use", remote(), when(req_actor_kind(/mob/living/silicon/robot)), priority(OP_PRIORITY_DEFAULT - 1), label("Use"), then(PROC_REF(security_robot_use)))
	configure(machine_rules(circuit_type = /obj/item/circuitboard/security))

/// The starting camera view (owns_one(starts =)): built for the networks the map gave it, else the default ones.
/obj/machinery/computer/security/proc/make_camera(current /*: /datum|path|null */) as /datum/tgui_module/camera
	if(!LAZYLEN(network))
		network = get_default_networks()
	return new camera_datum_type(src, network)

/obj/machinery/computer/security/proc/get_default_networks() as /list /*returns: list(text)*/
	. = using_map.station_networks.Copy()

/obj/machinery/computer/security/ui_redirect(mob/user)
	return camera

/obj/machinery/computer/security/proc/interaction_open_ui_impl(datum/act/op/A) as num
	var/mob/user = A.actor
	add_fingerprint(user)
	if(!operable())
		return OP_OK
	tgui_interact(user)
	return OP_OK

/// Old attack_robot: a cyborg that isn't an AI shell uses it by hand; a shell interfaces as the AI.
/obj/machinery/computer/security/proc/security_robot_use(datum/act/op/A) as num
	var/mob/living/silicon/robot/R = A.actor // the op's when() admits cyborgs only
	if(R.shell)
		return OP_DECLINE
	attack_hand(R)
	return OP_OK

/obj/machinery/computer/security/proc/set_network(list/new_network /*: list(text) */) as null
	network = new_network
	tracked_changed(src, nameof(network))
	camera.network = network
	camera.access_based = FALSE

//Camera control: arrow keys.
CAPABILITIES(/obj/machinery/computer/security/telescreen)
	configure(machine_rules(circuit_type = TRAIT_NONE))

/obj/machinery/computer/security/telescreen
	name = "Telescreen"
	desc = "Used for watching an empty arena."
	icon_state = "wallframe"
	layer = ABOVE_WINDOW_LAYER
	icon_keyboard = null
	icon_screen = null
	light_range_on = 0
	network = list(NETWORK_THUNDER)
	density = FALSE
	flags = WALL_ITEM

/obj/machinery/computer/security/telescreen/allow_pai_interaction(mob/living/silicon/pai/user, proximity_flag as num)
	return proximity_flag

/obj/machinery/computer/security/telescreen/entertainment
	name = "entertainment monitor"
	desc = "Damn, why do they never have anything interesting on these things? (Alt-click to toggle the display)"
	icon = 'icons/obj/entertainment_monitor.dmi'
	icon_state = "screen"
	icon_screen = null
	light_range_on = 2
	network = list(NETWORK_THUNDER)
	camera_datum_type = /datum/tgui_module/camera/virtual

	var/obj/item/radio/radio = null
	var/obj/effect/overlay/vis/pinboard
	var/obj/item/tvcamera/broadcaster
	var/atom/showing

	var/enabled = TRUE as num // on or off

REGISTRY_MEMBERSHIP(/obj/machinery/computer/security/telescreen/entertainment, REGISTRY_ENTERTAINMENT_SCREENS)

CAPABILITIES(/obj/machinery/computer/security/telescreen/entertainment)
	configure(light_glow(color = "#FFEEDB"))
	owns_one(nameof(radio), starts = /obj/item/radio)
	click_on(PROC_REF(click_input))
	ref_one(nameof(broadcaster), /obj/item/tvcamera)
	ref_one(nameof(pinboard), /obj/effect/overlay/vis)
	ref_one(nameof(showing), /atom)
	setup(PROC_REF(make_pinboard))
	setup(PROC_REF(tune_entertainment_radio))
	configure(machine_rules(circuit_type = /obj/item/circuitboard/security/telescreen/entertainment))

/// The mask is a sibling, never part of the surface it clips. Each television
/// gets its own offscreen target so adjacent screens cannot share silhouettes.
/obj/machinery/computer/security/telescreen/proc/make_display_surface() as /obj/effect/overlay/vis
	var/target = "*tv_mask_[REF(src)]"
	var/obj/effect/overlay/vis/mask = add_vis_overlay(icon, "mask", layer = 0.1, alpha = 255, add_vis_flags = VIS_INHERIT_ID|VIS_INHERIT_PLANE, unique = TRUE)
	mask.render_target = target
	var/obj/effect/overlay/vis/surface = add_vis_overlay(icon, "pinboard", layer = 0.1, alpha = 255, add_appearance_flags = KEEP_TOGETHER, add_vis_flags = VIS_UNDERLAY|VIS_INHERIT_ID|VIS_INHERIT_PLANE, unique = TRUE)
	surface.add_filter("screen cutter", 1, alpha_mask_filter(render_source = target))
	return surface

/// The pinboard the feed is shown on, cut to the screen, once it is made (setup(), before its radio is tuned).
/obj/machinery/computer/security/telescreen/entertainment/proc/make_pinboard() as null
	rel_set(src, nameof(pinboard), make_display_surface())

/// The monitor's radio listens on the entertainment frequency once it is made.
/obj/machinery/computer/security/telescreen/entertainment/proc/tune_entertainment_radio() as null
	radio.listening = TRUE
	radio.broadcasting = FALSE
	radio.set_frequency(ENT_FREQ)
	radio.canhear_range = round(darksight_view_radius(world.view)) // Same as default sight range.
	power_change()

// stops showing its feed.
/obj/machinery/computer/security/telescreen/entertainment/on_destroy(force as num)
	if(showing)
		stop_showing()
	..()

/obj/machinery/computer/security/telescreen/entertainment/proc/toggle() as null
	enabled = !enabled
	if(!enabled)
		stop_showing()
		radio?.on = FALSE
	else if(operable())
		radio?.on = TRUE

/// The native Click's actor and arguments, handed over by the engine (click_on(), code/engine/lifeforms/input.dm).
/obj/machinery/computer/security/telescreen/entertainment/proc/click_input(datum/act/input/A) as text
	if(!handle_click_with_actor(A.actor, A.params))
		return INPUT_FALLTHROUGH

/obj/machinery/computer/security/telescreen/entertainment/proc/handle_click_with_actor(mob/user, params as text) as num
	var/list/modifiers /*: list(text = text) */ = params2list(params)
	if(GLOB.input_router.click_is(modifiers, TYPE_TABLE_GET(GLOB.input_router, alternate_table), INPUT_ACTION_ALTERNATE))
		if(isliving(user) && Adjacent(user) && !user.incapacitated())
			toggle()
			act_message(user, src, MSG_SELF(span_info("You toggle %T% [enabled ? "on" : "off"].")), MSG_OTHERS(span_infoplain(span_bold("%U%") + " toggles %T% [enabled ? "on" : "off"].")), runemessage = "click")
	// start - Changing click to only come into play when shift or alt clicking. These things are ANNOYING.
			return TRUE
	if(GLOB.input_router.click_is(modifiers, TYPE_TABLE_GET(GLOB.input_router, shift_table), INPUT_ACTION_INSPECT))
		attack_hand(user)
		return TRUE
	return FALSE
	// end

/obj/machinery/computer/security/telescreen/entertainment/proc/show_thing(atom/thing, obj/item/tvcamera/source) as null
	if(!enabled)
		return
	if(showing)
		stop_showing()
	if(power_lost())
		return
	rel_set(src, nameof(broadcaster), source)
	rel_set(src, nameof(showing), thing)
	if(pinboard)
		vis_set(pinboard, list(thing))

/obj/machinery/computer/security/telescreen/entertainment/proc/stop_showing() as null
	// Reverse of the above
	if(pinboard)
		vis_set(pinboard, null)
	rel_clear(src, nameof(showing))
	rel_clear(src, nameof(broadcaster))

/obj/machinery/computer/security/telescreen/entertainment/proc/maybe_stop_showing(obj/item/tvcamera/source) as null
	if(broadcaster == source)
		stop_showing()

/obj/machinery/computer/security/telescreen/entertainment/power_change()
	. = ..()
	if(power_lost())
		radio?.on = FALSE
		stop_showing()
	else if(enabled)
		radio?.on = TRUE

/obj/machinery/computer/security/wooden_tv
	name = "security camera monitor"
	desc = "An old TV hooked into the station's camera network."
	icon_state = "television"
	icon_keyboard = null
	icon_screen = "detective_tv"
	light_power_on = 0.5

CAPABILITIES(/obj/machinery/computer/security/wooden_tv)
	configure(light_glow(color = "#3848B3"))
	configure(machine_rules(circuit_type = /obj/item/circuitboard/security/tv))

/obj/machinery/computer/security/mining
	name = "outpost camera monitor"
	desc = "Used to watch over mining operations."
	icon_keyboard = "mining_key"
	icon_screen = "mining"
	network = list(NETWORK_MINE)

CAPABILITIES(/obj/machinery/computer/security/mining)
	configure(light_glow(color = "#F9BBFC"))
	configure(machine_rules(circuit_type = /obj/item/circuitboard/security/mining))

/obj/machinery/computer/security/engineering
	name = "engineering camera monitor"
	desc = "Used to monitor fires and breaches."
	icon_keyboard = "power_key"
	icon_screen = "engie_cams"

CAPABILITIES(/obj/machinery/computer/security/engineering)
	configure(light_glow(color = "#FAC54B"))
	configure(machine_rules(circuit_type = /obj/item/circuitboard/security/engineering))

/obj/machinery/computer/security/engineering/get_default_networks()
	. = GLOB.engineering_networks.Copy()

CAPABILITIES(/obj/machinery/computer/security/nuclear)
	configure(machine_rules(circuit_type = TRAIT_NONE))

/obj/machinery/computer/security/nuclear
	name = "head mounted camera monitor"
	desc = "Used to access the built-in cameras in helmets."
	icon_state = "syndie"
	network = list(NETWORK_MERCENARY)
	req_access = list(150)

/obj/machinery/computer/security/abductor
	name = "camera uplink"
	desc = "Used for hacking into camera networks"
	icon = 'icons/obj/abductor.dmi'
	icon_state = "camera"
	network = list(NETWORK_MERCENARY,
					NETWORK_CARGO,
					NETWORK_CIRCUITS,
					NETWORK_CIVILIAN,
					NETWORK_COMMAND,
					NETWORK_ENGINE,
					NETWORK_ENGINEERING,
					NETWORK_EXPLORATION,
					NETWORK_MEDICAL,
					NETWORK_MINE,
					NETWORK_OUTSIDE,
					NETWORK_RESEARCH,
					NETWORK_RESEARCH_OUTPOST,
					NETWORK_ROBOTS,
					NETWORK_SECURITY,
					NETWORK_TELECOM,
					NETWORK_TETHER,
					NETWORK_TALON_SHIP,
					NETWORK_THUNDER,
					NETWORK_COMMUNICATORS
					)

/obj/machinery/computer/security/xenobio
	name = "xenobiology camera monitor"
	desc = "Used to access the xenobiology cell cameras."
	icon_keyboard = "mining_key"
	icon_screen = "mining"
	network = list(NETWORK_XENOBIO)

CAPABILITIES(/obj/machinery/computer/security/xenobio)
	configure(light_glow(color = "#F9BBFC"))
	configure(machine_rules(circuit_type = /obj/item/circuitboard/security/xenobio))

/obj/machinery/computer/security/telescreen/entertainment/draw(datum/look/look)
	..()
	look.state("screen")
	look.overlay("glass")
