#define MULE_IDLE 0
#define MULE_MOVING 1
#define MULE_UNLOAD 2
#define MULE_LOST 3
#define MULE_CALC_MIN 4
#define MULE_CALC_MAX 10
#define MULE_PATH_DONE 11
// IF YOU CHANGE THOSE, UPDATE THEM IN pda.tmpl TOO

/mob/living/bot/mulebot
	name = "Mulebot"
	desc = "A Multiple Utility Load Effector bot."
	icon_state = "mulebot0"
	/// Last accountable operator for generic automation-contract attribution.
	var/contract_operator_account as num|null
	var/contract_operator_name as text|null
	var/contract_operator_department as text|null
	anchored = TRUE
	density = TRUE
	endurance = 150

	min_target_dist = 0
	max_target_dist = 250
	target_speed = 3
	max_frustration = 5
	botcard_access = list(ACCESS_MAINT_TUNNELS, ACCESS_MAILSORTING, ACCESS_CARGO, ACCESS_CARGO_BOT, ACCESS_QM, ACCESS_MINING, ACCESS_MINING_STATION)

	var/atom/movable/load

	var/paused = 0 as num
	var/crates_only = 1 as num
	var/auto_return = 1 as num
	var/safety = 1 as num

	var/targetName //: text|null
	var/turf/home
	var/homeName //: text|null

	var/global/amount = 0 as num

/// Declared setup: prepare home and name, after the complete parent chain.
/mob/living/bot/mulebot/proc/prepare_home_and_name() as null

	var/turf/T = get_turf(loc)
	var/obj/machinery/navbeacon/N = locate_on(T, /obj/machinery/navbeacon)
	if(N)
		rel_set(src, nameof(home), T)
		homeName = N.location
	else
		homeName = "Unset"

	suffix = num2text(++amount) // Starts from 1

	name = "Mulebot #[suffix]"

/// Old MouseDrop_T: load the dropped thing. Takes every drop (the old override never reached the drag-buckle).
/mob/living/bot/mulebot/proc/mulebot_interaction_drag(datum/act/op/A) as num
	var/mob/user = A.actor
	var/atom/movable/C = A.dragged
	if(user.stat)
		return OP_OK

	if(!istype(C) || C.anchored || exterior_dist(user, src) > 1 || exterior_dist(src, C) > 1 )
		return OP_OK

	load(C)
	return OP_OK

// The hand entry above opens the controls, so the window's own open op answers the menu and a remote user only.
CAPABILITIES(/mob/living/bot/mulebot)
	setup(PROC_REF(prepare_home_and_name))
	configure(mob_movement(bump = HEAVY))
	op("open_ui", hand(), ungated(), label("Open controls"), then(TYPE_PROC_REF(/atom, op_open_ui)))
	op("mulebot_drag", item(/atom/movable), gesture(GESTURE_DRAG), label("Load"), then(PROC_REF(mulebot_interaction_drag)))
	interface("MuleBot", input = menu())
	ui_shape(suffix = nullable(schema_text()), power = bool(), load = nullable(schema_text()), locked = bool(), auto_return = bool(), crates_only = bool(), hatch = bool(), safety = bool(), issilicon = bool())
	op("power", ui_act("power"), then(PROC_REF(ui_act_power)))
	op("stop", ui_act("stop"), then(PROC_REF(ui_act_stop)))
	op("go", ui_act("go"), then(PROC_REF(ui_act_go)))
	op("home", ui_act("home"), then(PROC_REF(ui_act_home)))
	op("destination", ui_act("destination"), then(PROC_REF(ui_act_destination)))
	op("sethome", ui_act("sethome"),
		asks(/datum/prompt/choice, fields = list("title" = computed(PROC_REF(beacon_title_text)), "question" = "Select new home tag", "choices" = computed(PROC_REF(beacon_choices)), "timeout" = 0), step = "home", when_proc = PROC_REF(has_beacons)),
		then(PROC_REF(ui_act_sethome)))
	op("unload", ui_act("unload"), then(PROC_REF(ui_act_unload)))
	op("autoret", ui_act("autoret"), then(PROC_REF(ui_act_autoret)))
	op("cargotypes", ui_act("cargotypes"), then(PROC_REF(ui_act_cargotypes)))
	op("safety", ui_act("safety"), then(PROC_REF(ui_act_safety)))
	owns_one(nameof(load), on_destroy = ON_DESTROY_CONTAINED)
	ref_one(nameof(home))

/mob/living/bot/mulebot/ui_title(mob/user)
	return "Mulebot [suffix ? "([suffix])" : ""]"

/// The window's data: the bot's state and settings, and whether a silicon is looking.
/mob/living/bot/mulebot/ui_data(datum/act/eval/A)
	var/list/data = list()
	data["suffix"] = suffix
	data["power"] = on
	data["load"] = load?.name // the window shows the load by name
	data["locked"] = locked
	data["auto_return"] = auto_return
	data["crates_only"] = crates_only
	data["hatch"] = open
	data["safety"] = safety
	data["issilicon"] = !!(A.authority & AUTH_REMOTE_ACCESS) // the window offers a silicon the controls its link may use
	return data

/mob/living/bot/mulebot/proc/ui_act_power(datum/act/op/A) as num
	if(on)
		turn_off()
	else
		turn_on()
	act_message(src, null, others = "[A.actor] switches [on ? "on" : "off"] %U%.")
	. = TRUE

/mob/living/bot/mulebot/proc/ui_act_stop(datum/act/op/A) as num
	obeyCommand(A.actor, "Stop")
	. = TRUE

/mob/living/bot/mulebot/proc/ui_act_go(datum/act/op/A) as num
	obeyCommand(A.actor, "GoTD")
	. = TRUE

/mob/living/bot/mulebot/proc/ui_act_home(datum/act/op/A) as num
	obeyCommand(A.actor, "Home")
	. = TRUE

/mob/living/bot/mulebot/proc/ui_act_destination(datum/act/op/A) as num
	obeyCommand(A.actor, "SetD")
	. = TRUE

/// The question's choices: the destination beacons there are.
/mob/living/bot/mulebot/proc/beacon_choices(datum/act/op/A) as /list /*returns: list(text = /obj/machinery/navbeacon)*/
	return GetBeaconList()

/mob/living/bot/mulebot/proc/has_beacons(datum/act/op/A) as num
	return length(GetBeaconList()) > 0

/mob/living/bot/mulebot/proc/beacon_title_text(datum/act/op/A) as text
	return beacon_prompt_title()

/// The home tag the question was answered with (or, with no beacon to choose, the alert).
/mob/living/bot/mulebot/proc/ui_act_sethome(datum/act/op/A) as num
	var/mob/user = A.actor
	if(!has_beacons(A))
		tgui_alert_async(user, "No destination beacons available.")
		return TRUE
	var/datum/request/answer = A.answer
	var/obj/machinery/navbeacon/beacon = answer ? GetBeaconList()[answer.value] : null
	if(beacon)
		rel_set(src, nameof(home), get_turf(beacon))
		homeName = text_or_null(answer.value)
	. = TRUE

/mob/living/bot/mulebot/proc/ui_act_unload(datum/act/op/A) as num
	unload()
	. = TRUE

/mob/living/bot/mulebot/proc/ui_act_autoret(datum/act/op/A) as num
	set_auto_return(!auto_return)
	. = TRUE

/mob/living/bot/mulebot/proc/ui_act_cargotypes(datum/act/op/A) as num
	set_crates_only(!crates_only)
	. = TRUE

/mob/living/bot/mulebot/proc/ui_act_safety(datum/act/op/A) as num
	set_safety(!safety)
	. = TRUE

/// The title of a beacon question: the bot's own.
/mob/living/bot/mulebot/proc/beacon_prompt_title(datum/act/A = null) as text
	return "Mulebot [suffix ? "([suffix])" : ""]"

/// Re-checked on the answer of a beacon question: the asker can still work the bot's window.
/mob/living/bot/mulebot/proc/beacon_prompt_usable(datum/request/R) as num
	return GLOB.tgui_default_state.can_use_topic(src, R.answerer) >= STATUS_INTERACTIVE

/// The beacon a beacon question's answer names, or null when it is gone.
/mob/living/bot/mulebot/proc/beacon_of_answer(datum/act/request/A) as /obj/machinery/navbeacon
	if(!A.answer)
		return null
	return GetBeaconList()[A.answer.value]

/mob/living/bot/mulebot/proc/obeyCommand(mob/user, command as text) as null
	var/mob/living/living_user = user
	var/datum/money_account/operator_account = contract_account_for_mob(living_user)
	if(operator_account)
		contract_operator_account = operator_account.account_number
		contract_operator_name = operator_account.owner_name
		contract_operator_department = operator_account.department_id
	switch(command)
		if("Home")
			resetTarget()
			rel_set(src, nameof(target), home)
			targetName = "Home"
		if("SetD")
			var/list/beaconlist = GetBeaconList()
			if(beaconlist.len)
				open_request_valid(src, /datum/prompt/choice, PROC_REF(destination_tag_chosen), PROC_REF(beacon_prompt_usable), answerer = user, title = beacon_prompt_title(), question = "Select new destination tag", choices = beaconlist, timeout = 0)
			else
				tgui_alert_async(user, "No destination beacons available.")
		if("GoTD")
			set_paused(0)
		if("Stop")
			set_paused(1)

/mob/living/bot/mulebot/proc/destination_tag_chosen(datum/act/request/A) as null
	var/obj/machinery/navbeacon/beacon = beacon_of_answer(A)
	if(!beacon)
		return
	resetTarget()
	rel_set(src, nameof(target), get_turf(beacon))
	targetName = text_or_null(A.answer.value)

/mob/living/bot/mulebot/on_emag(remaining_charges as num, mob/user, obj/item/emag_source)
	set_locked(!locked)
	to_chat(user, span_notice("You [locked ? "lock" : "unlock"] the mulebot's controls!"))
	flick("mulebot-emagged", src)
	play_sfx(src, SFX_EFFECTS_SPARKS1, vary = FALSE)
	return 1

/// The crate it carries rides on top of it.
/mob/living/bot/mulebot/draw(datum/look/look)
	..()
	look.show_copy_of(load)
	if(open)
		look.state("mulebot-hatch")
	else if(target && !paused)
		look.state("mulebot1")
	else
		look.state("mulebot0")

/mob/living/bot/mulebot/handleRegular()
	if(!safety && prob(1))
		flick("mulebot-emagged", src)

/mob/living/bot/mulebot/handleFrustrated(has_target as num)
	automatic_custom_emote(AUDIBLE_MESSAGE, "makes a sighing buzz.")
	play_sfx(src, SFX_MACHINES_BUZZ_SIGH)
	..()

/mob/living/bot/mulebot/handleAdjacentTarget()
	if(target == src.loc)
		var/completed_target = targetName
		var/completed_target_id = target ? handle_of(target) : completed_target
		var/cargo_type = load?.type
		automatic_custom_emote(AUDIBLE_MESSAGE, "makes a chiming sound.")
		play_sfx(src, SFX_MACHINES_CHIME, vary = FALSE)
		UnarmedAttack(target)
		if(SScontracts && completed_target != "Home")
			emit_contract_event(CONTRACT_EVENT_AUTOMATION_TASK_COMPLETED, list(
				"department" = DEPARTMENT_SYNTHETIC,
				"actor_account" = contract_operator_account,
				"actor_name" = contract_operator_name,
				"actor_department" = contract_operator_department,
				"bot_id" = handle_of(src),
				"task_kind" = "cargo_delivery",
				"target_id" = completed_target_id,
				"successful" = TRUE,
				"work_units" = 1,
				"cargo_type" = cargo_type,
				"detail" = "[src] completed an autonomous delivery to [completed_target].",
			), "automation:[handle_text(handle_of(src))]:delivery:[world.time]", src)
		resetTarget()
		if(auto_return && home && (loc != home))
			rel_set(src, nameof(target), home)
			targetName = "Home"

/mob/living/bot/mulebot/confirmTarget()
	return 1

/mob/living/bot/mulebot/target_path_found(list/found)
	..()
	if(!target_path.len && target != home) // I presume that target is not null
		resetTarget()
		rel_set(src, nameof(target), home)
		targetName = "Home"

/mob/living/bot/mulebot/stepToTarget()
	if(paused)
		return
	..()

/mob/living/bot/mulebot/UnarmedAttack(turf/T)
	if(T == src.loc)
		unload(dir)

/mob/living/bot/mulebot/Bump(mob/living/M)
	if(!safety && istype(M))
		act_message(src, M, others = span_warning("%U% knocks over %T%!"))
		M.status_at_least(STAT_STUNNED, 8)
		M.status_at_least(STAT_WEAKENED, 5)
	..()

/mob/living/bot/mulebot/proc/runOver(mob/living/M) as null
	if(istype(M)) // At this point, MULEBot has somehow crossed over onto your tile with you still on it. CRRRNCH.
		visible_message(span_warning("[src] drives over [M]!"))
		play_sfx(src, SFX_EFFECTS_SPLAT)

		var/damage = rand(5, 7)
		M.injure(INJURY_BLUNT, 2 * damage, BP_HEAD, src)
		M.injure(INJURY_BLUNT, 2 * damage, BP_TORSO, src)
		M.injure(INJURY_BLUNT, 0.5 * damage, BP_L_LEG, src)
		M.injure(INJURY_BLUNT, 0.5 * damage, BP_R_LEG, src)
		M.injure(INJURY_BLUNT, 0.5 * damage, BP_L_ARM, src)
		M.injure(INJURY_BLUNT, 0.5 * damage, BP_R_ARM, src)

		blood_splatter(src, M, 1)

/mob/living/bot/mulebot/relaymove(mob/user, direction as num)
	if(load == user)
		unload(direction)

/mob/living/bot/mulebot/explode()
	unload(pick(0, 1, 2, 4, 8))

	act_message(src, null, others = span_danger("%U% blows apart!"))

	var/turf/Tsec = get_turf(src)
	new /obj/item/assembly/prox_sensor(Tsec)
	new /obj/item/stack/rods(Tsec)
	new /obj/item/stack/rods(Tsec)
	new /obj/item/stack/cable_coil/cut(Tsec)

	fx_sparks(src, 3)

	new /obj/effect/decal/cleanable/blood/oil(Tsec)
	..()

/mob/living/bot/mulebot/proc/GetBeaconList() as /list /*returns: list(text = /obj/machinery/navbeacon)*/
	var/list/beaconlist = list()
	for(var/obj/machinery/navbeacon/N in REGISTRY_MEMBERS(REGISTRY_NAVBEACONS))
		if(!LAZYACCESS(N.codes, "delivery"))
			continue
		beaconlist.Add(N.location)
		beaconlist[N.location] = N
	return beaconlist

/mob/living/bot/mulebot/proc/load(atom/movable/C) as null
	if(bot_busy() || load || exterior_dist(C, src) > 1 || !isturf(C.loc))
		return

	for(var/obj/structure/plasticflaps/P in src.loc)//Takes flaps into account
		if(!CanPass(C,P))
			return

	if(crates_only && !istype(C,/obj/structure/closet/crate))
		automatic_custom_emote(AUDIBLE_MESSAGE, "makes a sighing buzz.")
		play_sfx(src, SFX_MACHINES_BUZZ_SIGH)
		return

	var/obj/structure/closet/crate/crate = C
	if(istype(crate))
		crate.close()

	// Busy while the crate settles onto the bot.
	if(!bot_hold(2))
		return
	C.forceMove(loc)
	after(src, 0.2 SECONDS, PROC_REF(load_finish), with = list(C))

/mob/living/bot/mulebot/proc/load_finish(atom/movable/C) as null
	if(!C || C.loc != loc) //To prevent you from going onto more than one bot.
		return
	move_into(src, nameof(src.load), C)

	C.set_pixel_y(C.pixel_y + 9)
	if(C.layer < layer)
		C.set_layer(layer + 0.1)

/mob/living/bot/mulebot/proc/unload(dirn = 0 as num) as null
	if(!load || bot_busy())
		return

	load.forceMove(loc)
	load.pixel_y -= 9
	load.layer = initial(load.layer)

	if(dirn)
		step(load, dirn)

	rel_take(src, nameof(load))

	for(var/atom/movable/AM in contents_of(src))
		if(AM == botcard || AM == access_scanner)
			continue

		AM.forceMove(loc)
		AM.set_layer(initial(AM.layer))
		AM.set_pixel_y(initial(AM.pixel_y))

#undef MULE_IDLE
#undef MULE_MOVING
#undef MULE_UNLOAD
#undef MULE_LOST
#undef MULE_CALC_MIN
#undef MULE_CALC_MAX
#undef MULE_PATH_DONE


// === merged from mulebot_vr.dm during hard-fork de-suffix (verified no override-order change) ===
/mob/living/bot/mulebot/handle_micro_bump_helping() // Can't drive over micros or macros regardless of intent.
	return 0

/mob/living/bot/mulebot/handle_micro_bump_other() // Can't drive over micros or macros regardless of intent.
	return 0

