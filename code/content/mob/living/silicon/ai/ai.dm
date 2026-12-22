#define AI_CHECK_WIRELESS 1
#define AI_CHECK_RADIO 2

GLOBAL_LIST_INIT(ai_verbs_default, list( //: list(/proc)
	/mob/living/silicon/ai/proc/ai_panel
))

//Not sure why this is necessary...
/proc/AutoUpdateAI(obj/subject) as num
	var/is_in_use = 0
	if (subject!=null)
		for(var/mob/living/silicon/ai/M as anything in REGISTRY_MEMBERS(REGISTRY_AIS))
			if ((M.client && M.check_current_machine(subject)))
				is_in_use = 1
				actor_use(/datum/input_adapter/ai, M, subject)
	return is_in_use

/// Full backup capacitor charge (the old 200-point oxyloss budget).
#define AI_BACKUP_CAPACITY 200

/mob/living/silicon/ai
	name = JOB_AI
	icon = 'icons/mob/AI.dmi'//
	icon_state = "ai"
	anchored = TRUE // -- TLE
	density = TRUE
	status_flags = CANPUSH
	shouldnt_see = list(/mob/observer/eye, /obj/effect/rune)
	var/list/network //: list(text)
	var/obj/machinery/camera/camera = null
	var/aiRestorePowerRoutine = 0 as num
	/// Backup capacitor charge, 0..AI_BACKUP_CAPACITY. Drains while the core is
	/// unpowered and recharges on mains/APU power; the AI shuts down at 0.
	var/backup_charge = AI_BACKUP_CAPACITY as num
	var/viewalerts = 0 as num
	var/icon/holo_icon				//Default is assigned when AI is created.
	/// A hologram being drawn (request_holo_compound): list(dir -> landed picture, dir -> portrait key still drawing); null when none.
	var/list/holo_compound //: list(list(text = /icon)|list(text = null|text))
	var/holo_color = null //: text|null
	var/list/connected_robots = list() /* ALLOW(instance_list): d: per-mob connected_robots, filled at runtime; mobs are few */ //: list(/mob/living/silicon/robot)
	var/obj/item/pda/ai/aiPDA = null
	var/obj/item/communicator/aiCommunicator = null
	var/obj/item/multitool/aiMulti = null
	var/obj/item/radio/headset/heads/ai_integrated/aiRadio = null
	var/camera_light_on = 0 as num	//Defines if the AI toggled the light on the camera it's looking through.
	var/datum/trackable/track = null
	var/last_announcement = "" as text
	var/control_disabled = 0 as num
	var/datum/announcement/priority/announcement
	var/obj/machinery/ai_powersupply/psupply = null // Backwards reference to AI's powersupply object.
	var/hologram_follow = 1 as num //This is used for the AI eye, to determine if a holopad's hologram should follow it or not.
	var/is_dummy = 0 as num //Used to prevent dummy AIs from spawning with communicators.
	//NEWMALF VARIABLES
	var/malfunctioning = 0 as num						// Master var that determines if AI is malfunctioning.
	var/datum/malf_hardware/hardware = null		// Installed piece of hardware.
	var/datum/malf_research/research = null		// Malfunction research datum.
	var/list/hacked_apcs = null /* List of all hacked APCs */ //: list(/obj/machinery/power/apc)
	var/APU_power = 0 as num							// If set to 1 AI runs on APU power
	var/hacking = 0 as num								// Set to 1 if AI is hacking APC, cyborg, other AI, or running system override.
	var/system_override = 0 as num						// Set to 1 if system override is initiated, 2 if succeeded.
	var/hack_can_fail = 1 as num						// If 0, all abilities have zero chance of failing.
	var/hack_fails = 0 as num							// This increments with each failed hack, and determines the warning message text.
	/// The missing-research error is reported at most every two minutes.
	COOLDOWN_DECLARE(research_error_cooldown)
	var/bombing_core = 0 as num						// Set to 1 if core auto-destruct is activated
	var/bombing_station = 0 as num						// Set to 1 if station nuke auto-destruct is activated
	var/override_CPUStorage = 0 as num					// Bonus/Penalty CPU Storage. For use by admins/testers.
	var/override_CPURate = 0 as num					// Bonus/Penalty CPU generation rate. For use by admins/testers.

	var/datum/ai_icon/selected_sprite			// The selected icon set
	var/custom_sprite  = FALSE as num					// Whether the selected icon is custom
	var/carded as num|null

	// Multicam Vars
	var/multicam_allowed = TRUE as num
	var/multicam_on = FALSE as num
	var/atom/movable/screen/movable/pic_in_pic/ai/master_multicam
	var/list/multicam_screens /* REL_LIST (multicam.dm) */ //: list(/atom/movable/screen/movable/pic_in_pic)
	var/max_multicams = 6 as num

	canmove = 0

CAPABILITIES(/mob/living/silicon/ai)
	per_type(nameof(network), PROC_REF(build_network), copy_on_write = TRUE)
	configure(living_rules(life_set = LIFE_SET_AI))
	op("holo_nom_menu", menu(button = "Hardlight Nom", desc = "Wrap up a person in hardlight holograms."), label("Hardlight Nom"), needs(req_self(), req(PROC_REF(holo_nom_menu_ready))), then(PROC_REF(holo_nom_menu_op)))
	op("store_core", menu(button = "Store Core", desc = "Enter intelligence storage. This is functionally equivalent to cryo or robotic storage, freeing up your job slot.", category = ABILITY_CATEGORY_GENERAL), label("Store Core"), needs(req_self(), req(PROC_REF(store_core_ready))), then(PROC_REF(store_core_op)))
	// Local HUD questions are operations on the AI itself, independent of its wireless link.
	op("hud_camera_list", menu(by_key = TRUE), label("Show Camera List"), authority(AUTH_REMOTE_ACCESS), by(0), ungated(), when(req(/atom/movable/screen, of = ON_HELD)), needs(req_self()),
		asks(/datum/prompt/choice, fields = list("question" = "Pick Camera:", "title" = "Camera Choice", "choices" = computed(PROC_REF(hud_camera_choices)), "timeout" = 0), ends_on_no = TRUE, keeps = 0), then(PROC_REF(hud_camera_chosen)))
	op("hud_camera_track", menu(by_key = TRUE), label("Track With Camera"), authority(AUTH_REMOTE_ACCESS), by(0), ungated(), when(req(/atom/movable/screen, of = ON_HELD)), needs(req_self()),
		asks(/datum/prompt/choice, fields = list("question" = "Pick Mob:", "title" = "Mob Choice", "choices" = computed(PROC_REF(hud_track_choices)), "timeout" = 0), ends_on_no = TRUE, keeps = 0), then(PROC_REF(hud_track_chosen)))
	configure(mob_kind(can_be_antagged = TRUE))
	configure(mob_kind(can_be_antagged = TRUE, death_message = "gives one shrill beep before falling lifeless."))
	// Hardlight nom (vore/eating/silicon.dm): the AI's eye is the actor and has to stay put while the hologram engulfs the prey.
	op("holo_nom", ai(), takes("prey", "from"), wait(5 SECONDS, keeps = TARGET_PRESENT | STAY), then(PROC_REF(holo_nom_done)))
	op("ai_status_displays", ai(), label("AI Status"), needs(req_self()), asks(/datum/prompt/choice, fields = list("title" = "AI Status", "question" = "Please, select a status:", "choices" = computed(PROC_REF(status_display_options)), "timeout" = 0), step = "emotion"), then(PROC_REF(ai_status_display_chosen)))
	op("ai_silicon_camera_list", remote(), priority(OP_PRIORITY_DEFAULT - 1), label("Camera list"), then(PROC_REF(ai_silicon_camera_list)))
	// A malfunctioning AI's scripted hack of another silicon: a lap per stage of the script (tree_interdiction.dm). Only the AI's own life keeps it going.
	op("malf_hack_cyborg", ai(), takes("victim", "laps"), wait(PROC_REF(malf_hack_lap_time), keeps = ALIVE, repeats = proc_value(PROC_REF(malf_hack_more)), after_step = PROC_REF(malf_hack_lap_done)), on_interrupt(PROC_REF(malf_hack_stopped)), then(PROC_REF(malf_hack_cyborg_done)))
	op("malf_hack_ai", ai(), takes("victim", "laps"), wait(PROC_REF(malf_hack_lap_time), keeps = ALIVE, repeats = proc_value(PROC_REF(malf_hack_more)), after_step = PROC_REF(malf_hack_lap_done)), on_interrupt(PROC_REF(malf_hack_stopped)), then(PROC_REF(malf_hack_ai_done)))
	ref_one(nameof(cameraFollow))
	on_change(nameof(cameraFollow), ANY, when_proc(PROC_REF(life_vision_wanted)), coalesce(LIFE_PRESENT_MIN_INTERVAL, leading = TRUE), then(PROC_REF(life_vision_changed)))
	every(PROC_REF(track_interval), then(PROC_REF(ai_track_step)), when = nameof(cameraFollow))
	immune_to(STAT_WEAKENED)
	owns_one(nameof(selected_sprite), on_destroy = ON_DESTROY_PRIVATE_COPY)
	ref_many(nameof(multicam_screens))
	remote_interface()
	extend(/datum/act/hit/explosion, instead(then(PROC_REF(core_blast)), order = ORDER_EARLY))
	on_notice(/datum/notice/hit/emp, then(PROC_REF(emp_shell_disconnect)))
	// a dummy (the announcer) carries no PDA or communicator
	owns_one(nameof(aiCommunicator), /obj/item/communicator, starts = when(not(nameof(is_dummy)), /obj/item/communicator/integrated))
	owns_one(nameof(aiPDA), /obj/item/pda/ai, starts = when(not(nameof(is_dummy)), /obj/item/pda/ai))
	// its radio and laws exist before its parents' init: the welcome message lists the radio's channels, and a malf round shows the laws
	owns_one(nameof(aiRadio), /obj/item/radio/headset/heads/ai_integrated, starts = /obj/item/radio/headset/heads/ai_integrated, early = TRUE)
	owns_one(nameof(laws), /datum/ai_laws, starts = PROC_REF(start_laws), early = TRUE)
	owns_one(nameof(announcement), /datum/announcement/priority, starts = /datum/announcement/priority, starts_args = NO_LOC, starts_set = list("title" = "A.I. Announcement", "announcement_type" = "A.I. Announcement", "newscast" = 1))
	owns_one(nameof(psupply), /obj/machinery/ai_powersupply, starts = /obj/machinery/ai_powersupply)
	ref_one(nameof(camera), /obj/machinery/camera)
	owns_one(nameof(hardware), /datum/malf_hardware)
	ref_one(nameof(master_multicam), /atom/movable/screen/movable/pic_in_pic/ai)
	ref_one(nameof(holo), /obj/machinery/hologram/holopad)
	ref_one(nameof(deployed_shell), /mob/living/silicon/robot)
	ref_one(nameof(brain_at_make), /obj/item/mmi)
	rolls(nameof(name), PROC_REF(roll_ai_name))
	rolls(nameof(real_name), PROC_REF(roll_real_name), from = list(nameof(name)))
	derives(nameof(additional_law_channels), PROC_REF(ai_law_channels))
	derives(nameof(holo_icon), PROC_REF(default_holo_icon))
	knows(LANGUAGE_ROBOT_TALK)
	knows(LANGUAGE_GALCOM)
	knows(LANGUAGE_SOL_COMMON)
	knows(LANGUAGE_UNATHI)
	knows(LANGUAGE_SIIK)
	knows(LANGUAGE_AKHANI)
	knows(LANGUAGE_SKRELLIAN)
	knows(LANGUAGE_TRADEBAND)
	knows(LANGUAGE_GUTTER)
	knows(LANGUAGE_EAL)
	knows(LANGUAGE_SCHECHI)
	knows(LANGUAGE_SIGN)
	knows(LANGUAGE_ROOTLOCAL)
	knows(LANGUAGE_TERMINUS)
	knows(LANGUAGE_ZADDAT)
	knows(LANGUAGE_BIRDSONG)
	knows(LANGUAGE_SAGARU)
	knows(LANGUAGE_CANILUNZT)
	knows(LANGUAGE_ECUREUILIAN)
	knows(LANGUAGE_DAEMON)
	knows(LANGUAGE_ENOCHIAN)
	knows(LANGUAGE_DRUDAKAR)
	knows(LANGUAGE_TAVAN)
	verb_entry(/mob/living/silicon/ai/proc/deploy_to_shell_act, when = cond_config(/datum/config_entry/flag/allow_ai_shells))
	keeps_if(PROC_REF(ai_has_brain), instead = PROC_REF(leave_empty_core))
	setup(PROC_REF(alias_common_radio))
	setup(PROC_REF(take_brain_mind))
	setup(PROC_REF(verbs_if_installed))
	setup(PROC_REF(create_eyeobj)) // its eye, named after it; create_eyeobj() gives the rolled name to its PDA, communicator and announcements
	owns_one(nameof(research), /datum/malf_research)
	owns_one(nameof(track), /datum/trackable)
	owns_one(nameof(aiMulti), starts = /obj/item/multitool)
	owns_one(nameof(aiCamera), /obj/item/camera/siliconcam, starts = /obj/item/camera/siliconcam/ai_camera)
	op("ai_interaction_card", item(/obj/item/aicard), label("Transfer to card"), then(PROC_REF(ai_interaction_card)))
	param(nameof(laws), /datum/ai_laws, pos = 2)
	param(nameof(brain_at_make), pos = 3, keep = FALSE)
	param(nameof(spawn_safety), pos = 4)
	op("switchcamera", topic("switchcamera", arg("switchcamera", schema_ref(/obj/machinery/camera), optional = TRUE, among = PROC_REF(topic_cameras))), needs(req_self()), then(PROC_REF(topic_switchcamera)))
	op("jumptoholopad", topic("jumptoholopad", arg("jumptoholopad", schema_ref(/obj/machinery/hologram/holopad), optional = TRUE, among = TOPIC_IN_WORLD)), needs(req_self()), then(PROC_REF(topic_jumptoholopad)))
	op("track", topic("track", arg("track", schema_ref(/mob), optional = TRUE, among = TOPIC_IN_MOBS), arg("trackname", schema_text(MAX_NAME_LEN * 2), optional = TRUE)), needs(req_self()), then(PROC_REF(topic_track)))
	op("trackbot", topic("trackbot", arg("trackbot", schema_ref(/mob/living/bot), optional = TRUE, among = TOPIC_IN_MOBS)), needs(req_self()), then(PROC_REF(topic_trackbot)))
	op("open", topic("open", arg("open", schema_ref(/mob), optional = TRUE, among = TOPIC_IN_MOBS)), needs(req_self()), then(PROC_REF(topic_open_door)))
	op("use_wrench", tool(TOOL_WRENCH), label("Bolt or unbolt"), needs(req(PROC_REF(shell_refusal))), starts(PROC_REF(bolting_started)), begins(PROC_REF(bolting_begins)), wait(4 SECONDS), then(PROC_REF(wrench_act_tool_done)), on_interrupt(PROC_REF(wrench_act_tool_failed)))
	ref_many(nameof(connected_robots))

/mob/living/silicon/ai/proc/add_ai_verbs() as null
	for(var/granted_path in GLOB.ai_verbs_default)
		grant(src, granted_verb(granted_path), src)

/mob/living/silicon/ai/proc/remove_ai_verbs() as null
	for(var/granted_path in GLOB.ai_verbs_default)
		revoke(src, granted_verb(granted_path), src)

/// The brain an AI is made from (its constructor param, read before its parents' init).
/mob/living/silicon/ai/var/tmp/obj/item/mmi/brain_at_make
/// Made by AIize(): no brain is needed (its constructor param).
/mob/living/silicon/ai/var/spawn_safety = FALSE as num

/// An AI is kept when something makes it: a brain/player inside, or AIize() (spawn_safety). Else it leaves an empty core instead.
/mob/living/silicon/ai/proc/ai_has_brain() /*returns: num|/obj/item/mmi*/
	return spawn_safety || brain_at_make

/// No player/brain inside: an empty terminal stays where the AI was made (keeps_if(instead =)).
/mob/living/silicon/ai/proc/leave_empty_core() as null
	registry_join(REGISTRY_EMPTY_AI_CORES, new/obj/structure/AIcore/deactivated(loc))

/// Its common radio is an alias of the owned aiRadio (setup()).
/mob/living/silicon/ai/proc/alias_common_radio() as null
	rel_set(src, nameof(common_radio), aiRadio)

/// An AI made from a brain takes its mind and greets it; one made by AIize() (spawn_safety) does neither (setup()).
/mob/living/silicon/ai/proc/take_brain_mind() as null
	if(spawn_safety)
		return
	var/datum/mind_host/host = get_mind_host(brain_at_make)
	host?.release_mind(src, "AI core activated")
	on_mob_init()

/// Its laws: those it was made with, else the map's default set (owns_one(starts =), before its parents' init).
/mob/living/silicon/ai/proc/start_laws(current /*: /datum|path|null */, mapload as num) /*returns: path|/datum*/
	return current || using_map.default_law_type

/// Its name: one of the AI names no other AI holds (rolls(); create_eyeobj() hands it to its PDA, communicator and announcements).
/mob/living/silicon/ai/proc/roll_ai_name(datum/roller/R) as text
	var/list/possibleNames /*: list(text) */ = GLOB.ai_names.Copy()
	var/list/taken /*: list(text) */ = list()
	for(var/mob/living/silicon/ai/A in REGISTRY_MEMBERS(REGISTRY_MOBS))
		taken += A.real_name
	while(length(possibleNames) > 1)
		var/picked = R.choose(possibleNames)
		if(!(picked in taken))
			return picked
		possibleNames -= picked //fixing the theoretically possible infinite loop
	return length(possibleNames) ? possibleNames[1] : name

/// The law channels it can state laws on: a silicon's, and binary and the holopads (derives(), once at init).
/mob/living/silicon/ai/proc/ai_law_channels(target) as /list /*returns: list(text = text)*/
	. = additional_law_channels.Copy()
	.["Binary"] = "#b"
	.["Holopad"] = ":h"

/// Its default hologram (derives(), once at init).
/mob/living/silicon/ai/proc/default_holo_icon(target) as /icon
	return getHologramIcon(icon('icons/mob/AI.dmi', "holo1"))

/// An AI installed on the floor has its verbs; one made inside a card gets them when it is installed (setup()).
/mob/living/silicon/ai/proc/verbs_if_installed() as null
	if(istype(loc, /turf))
		add_ai_verbs(src)

/mob/living/silicon/ai/proc/on_mob_init() as null
	var/list/init_text = list(span_bold("You are playing the station's AI. The AI cannot move, but can interact with many objects while viewing them (through cameras)."),
							span_bold("To look at other parts of the station, click on yourself to get a camera menu."),
							span_bold("While observing through a camera, you can use most (networked) devices which you can see, such as computers, APCs, intercoms, doors, etc."),
							"To use something, simply click on it.",
							"For department channels, use the following say commands:")
	to_chat(src, span_filter_notice("[jointext(init_text, "<br>")]"))

	var/radio_text = ""
	for(var/i = 1 to aiRadio.channels.len)
		var/channel = aiRadio.channels[i]
		var/key = get_radio_key_from_channel(channel)
		radio_text += "[key] - [channel]"
		if(i != aiRadio.channels.len)
			radio_text += ", "

	to_chat(src,radio_text)

	// Meta Info for AI's. Mostly used for Holograms
	if (client)
		identity().set_ooc_notes(text_or_null(client.prefs.read_preference(/datum/preference/text/living/ooc_notes)))
		identity().ooc_notes_likes = text_or_null(client.prefs.read_preference(/datum/preference/text/living/ooc_notes_likes))
		identity().ooc_notes_dislikes = text_or_null(client.prefs.read_preference(/datum/preference/text/living/ooc_notes_dislikes))
		identity().ooc_notes_favs = text_or_null(read_preference(/datum/preference/text/living/ooc_notes_favs))
		identity().ooc_notes_maybes = text_or_null(read_preference(/datum/preference/text/living/ooc_notes_maybes))

	if (antag_malf() && !(mind in antag_malf().current_antagonists))
		show_laws()
		to_chat(src, span_filter_notice(span_bold("These laws may be changed by other players, or by you being the traitor.")))

	set_job(JOB_AI)
	setup_icon()

REGISTRY_MEMBERSHIP(/mob/living/silicon/ai, REGISTRY_AIS)

// GLOB.default_ai_icon or one of the shared icon sets (a custom one is only ever held here).

// the AI's eyes go with it: the active one and any other still linked to it (the eye
// create_eyeobj() made before another took over, multicam eyes). Unlinked, they outlived it.
/mob/living/silicon/ai/on_destroy(force as num)
	var/mob/observer/eye/eyeobj = src?.active_eye()
	QDEL_NULL(eyeobj)
	for(var/mob/observer/eye/other as anything in eyes_list())
		if(!QDELETED(other))
			ended_with(other, src)
	destroy_eyeobj()
	..()

/mob/living/silicon/ai/get_status_tab_items()
	. = ..()
	. += ""
	if(!stat) // Make sure we're not unconscious/dead.
		. += "System integrity: [hardware_integrity()]%"
		. += "Connected synthetics: [connected_robots.len]"
		for(var/mob/living/silicon/robot/R in connected_robots)
			var/robot_status = "Nominal"
			if(R.shell)
				robot_status = "AI SHELL"
			else if(R.stat || !R.client)
				robot_status = "OFFLINE"
			else if(!R.cell || R.cell.charge <= 0)
				robot_status = "DEPOWERED"
			//Name, Health, Battery, Module, Area, and Status! Everything an AI wants to know about its borgies!
			. += "[R.name] | S.Integrity: [round(R.vitality() * 100)]% | Cell: [R.cell ? "[R.cell.charge]/[R.cell.maxcharge]" : "Empty"] | \
			Module: [R.modtype] | Loc: [get_area_name(R, TRUE)] | Status: [robot_status]"
		. += "AI shell beacons detected: [REGISTRY_COUNT(REGISTRY_AI_SHELLS)]" //Count of total AI shells
	else
		. += "Systems nonfunctional"

/mob/living/silicon/ai/proc/setup_icon() as null
	var/file = file2text("config/custom_sprites.txt")
	var/list/lines = splittext(file, "\n")

	for(var/line in lines)
	// split & clean up
		var/list/Entry /*: list(null|text) */ = splittext(line, ":")
		for(var/i = 1 to Entry.len)
			Entry[i] = trim(Entry[i])

		if(Entry.len < 2)
			continue;

		if(Entry[1] == src.ckey && Entry[2] == src.real_name)
			set_icon(CUSTOM_ITEM_SYNTH)
			custom_sprite = TRUE
			proto_set(src, nameof(selected_sprite), new/datum/ai_icon("Custom", "[src.ckey]-ai", "4", "[ckey]-ai-crash", "#FFFFFF", "#FFFFFF", "#FFFFFF")) // the AI's private custom icon
		else
			proto_set(src, nameof(selected_sprite), GLOB.default_ai_icon)

/mob/living/silicon/ai/pointed(atom/A as mob|obj|turf in view())
	set popup_menu = 0
	set src = usr.contents
	return 0

/mob/living/silicon/ai/SetName(pickedName as text)
	var/mob/observer/eye/eyeobj = src?.active_eye()
	..()
	announcement.announcer = pickedName
	if(eyeobj)
		eyeobj.name = "[pickedName] (AI Eye)"

	// Set ai pda name
	if(aiPDA)
		aiPDA.ownjob = JOB_AI
		aiPDA.set_owner(pickedName)
		aiPDA.name = pickedName + " (" + aiPDA.ownjob + ")"

	if(aiCommunicator)
		aiCommunicator.register_device(src.name)

/*
	The AI Power supply is a dummy object used for powering the AI since only machinery should be using power.
	The alternative was to rewrite a bunch of AI code instead here we are.
*/
/obj/machinery/ai_powersupply
	name="Power Supply"
	use_power = USE_POWER_ACTIVE
	var/mob/living/silicon/ai/powered_ai = null
	invisibility = INVISIBILITY_MAXIMUM

/// It names the AI it powers (that AI's owns_one(starts =)).
/obj/machinery/ai_powersupply/default_child_backref()
	return nameof(powered_ai)

/// It exists only for an AI, made inside it (keeps_if()).
/obj/machinery/ai_powersupply/proc/made_in_an_ai() as num
	return istype(loc, /mob/living/silicon/ai)

/// It stands where its AI is (setup()): a nullspace announcer keeps it inside.
/obj/machinery/ai_powersupply/proc/stand_by_ai() as null
	var/mob/living/silicon/ai/ai = loc
	if(!istype(ai, /mob/living/silicon/ai/announcer))	//Don't try to get a loc for a nullspace announcer mob, just put it into it
		forceMove(ai.loc)
	use_power(1) // Just incase we need to wake up the power system.

// Its periodic work: work_step() while it is started (code/library/machine/started_work.dm).
CAPABILITIES(/obj/machinery/ai_powersupply)
	configure(uses_power(active = 50000, channel = EQUIP))
	keeps_if(PROC_REF(made_in_an_ai))
	setup(PROC_REF(stand_by_ai))
	started_work(step = PROC_REF(work_step), starts = PROC_REF(step_start_condition))
	ref_one(nameof(powered_ai), /mob/living/silicon/ai)

/obj/machinery/ai_powersupply/proc/work_step(datum/act/timer/A) as null
	if(!powered_ai || powered_ai.stat == DEAD)
		spent(src)
		return
	if(powered_ai.psupply != src) // For some reason, the AI has different powersupply object. Delete this one, it's no longer needed.
		spent(src)
		return
	if(powered_ai.APU_power)
		set_use_power(USE_POWER_OFF)
		return
	if(!powered_ai.anchored)
		forceMove(powered_ai.loc)
		set_use_power(USE_POWER_OFF)
		use_power(50000) // Less optimalised but only called if AI is unwrenched. This prevents usage of wrenching as method to keep AI operational without power. Intellicard is for that.
	if(powered_ai.anchored)
		set_use_power(USE_POWER_ACTIVE)

/mob/living/silicon/ai/proc/pick_icon() as null
	if(stat || aiRestorePowerRoutine)
		return

	if (!custom_sprite)
		open_request_valid(src, /datum/prompt/choice, PROC_REF(ai_icon_chosen), PROC_REF(ai_icon_askable), answerer = src, title = "AI", question = "Select an icon!", choices = GLOB.ai_icons, timeout = 0)

/// Re-checked on the answer: the AI is up, powered and has no custom sprite.
/mob/living/silicon/ai/proc/ai_icon_askable(datum/request/R) as num
	return !(stat || aiRestorePowerRoutine || custom_sprite)

/mob/living/silicon/ai/proc/ai_icon_chosen(datum/act/request/A) as null
	if(!A.answer)
		return
	proto_set(src, nameof(selected_sprite), A.answer.value)

/mob/living/silicon/ai/var/announcement_cooldown = 0 as num
/mob/living/silicon/ai/proc/ai_announcement() as null
	if(check_unable(AI_CHECK_WIRELESS | AI_CHECK_RADIO))
		return

	if(!COOLDOWN_FINISHED(src, announcement_cooldown))
		to_chat(src, span_filter_notice("Please allow one minute to pass between announcements."))
		return
	open_request_valid(src, /datum/prompt/text, PROC_REF(ai_announcement_entered), PROC_REF(ai_announcement_askable), answerer = src, title = "A.I. Announcement", question = "Please write a message to announce to the station crew.", timeout = 0)

/// Re-checked on the answer: off cooldown, with wireless and radio.
/mob/living/silicon/ai/proc/ai_announcement_askable(datum/request/R) as num
	return COOLDOWN_FINISHED(src, announcement_cooldown) && !check_unable(AI_CHECK_WIRELESS | AI_CHECK_RADIO)

/mob/living/silicon/ai/proc/ai_announcement_entered(datum/act/request/A) as null
	if(!A.answer)
		return
	announcement.Announce(A.answer.value, actor = src)
	COOLDOWN_START(src, announcement_cooldown, 1 MINUTE)

/mob/living/silicon/ai/proc/ai_call_shuttle() as null
	if(check_unable(AI_CHECK_WIRELESS))
		return

	open_request_valid(src, /datum/prompt/yes_no, PROC_REF(ai_call_shuttle_confirmed), PROC_REF(ai_command_askable), answerer = src, title = "Confirm Shuttle Call", question = "Are you sure you want to call the shuttle?", timeout = 0)

/// An AI station command's "are you sure?" is re-checked on the answer: the AI still has wireless.
/mob/living/silicon/ai/proc/ai_command_askable(datum/request/R) as num
	return !check_unable(AI_CHECK_WIRELESS)

/mob/living/silicon/ai/proc/ai_call_shuttle_confirmed(datum/act/request/A) as null
	if(!A.answer)
		return
	if(A.answer.value)
		call_shuttle_proc(src)

	// hack to display shuttle timer
	if(SSemergency_shuttle.online())
		post_status(src, "shuttle", user = src)

/mob/living/silicon/ai/proc/ai_recall_shuttle() as null

	if(check_unable(AI_CHECK_WIRELESS))
		return

	open_request_valid(src, /datum/prompt/yes_no, PROC_REF(ai_recall_shuttle_confirmed), PROC_REF(ai_command_askable), answerer = src, title = "Confirm Shuttle Recall", question = "Are you sure you want to recall the shuttle?", timeout = 0)

/mob/living/silicon/ai/proc/ai_recall_shuttle_confirmed(datum/act/request/A) as null
	if(!A.answer || !A.answer.value)
		return
	cancel_call_proc(src)

/mob/living/silicon/ai/var/emergency_message_cooldown = 0 as num

/mob/living/silicon/ai/proc/ai_emergency_message() as null

	if(check_unable(AI_CHECK_WIRELESS))
		return
	if(!COOLDOWN_FINISHED(src, emergency_message_cooldown))
		to_chat(src, span_warning("Arrays recycling. Please stand by."))
		return
	open_request_valid(src, /datum/prompt/text, PROC_REF(ai_emergency_message_entered), PROC_REF(ai_emergency_message_askable), answerer = src, title = "To abort, send an empty message.", question = "Please choose a message to transmit to [using_map.boss_short] via quantum entanglement.  Please be aware that this process is very expensive, and abuse will lead to... termination.  Transmission does not guarantee a response. There is a 30 second delay before you may send another message, be clear, full and concise.", timeout = 0)

/// Re-checked on the answer: off cooldown, with wireless.
/mob/living/silicon/ai/proc/ai_emergency_message_askable(datum/request/R) as num
	return COOLDOWN_FINISHED(src, emergency_message_cooldown) && !check_unable(AI_CHECK_WIRELESS)

/mob/living/silicon/ai/proc/ai_emergency_message_entered(datum/act/request/A) as null
	if(!A.answer)
		return
	var/input = A.answer.value
	CentCom_announce(input, src)
	to_chat(src, span_notice("Message transmitted."))
	log_game("[key_name(src)] has made an IA [using_map.boss_short] announcement: [input]")
	COOLDOWN_START(src, emergency_message_cooldown, 30 SECONDS)

/mob/living/silicon/ai/restrained()
	return 0

/mob/living/silicon/ai/proc/emp_shell_disconnect(datum/act/A) as null
	disconnect_shell("Disconnected from remote shell due to ionic interfe%*@$^___")
	if (prob(30))
		view_core()


/// TOPIC_REF source: the camera network.
/mob/living/silicon/ai/proc/topic_cameras() as /list /*returns: list(/datum)*/
	return REGISTRY_MEMBERS(REGISTRY_CAMERAS)

// These links work only for the AI itself (others still reach the rows every mob has).
/mob/living/silicon/ai/proc/topic_switchcamera(datum/act/op/A, href_switchcamera /*: /obj/machinery/camera */) as num
	switchCamera(href_switchcamera)
	return TRUE

/mob/living/silicon/ai/proc/topic_jumptoholopad(datum/act/op/A, href_jumptoholopad /*: /obj/machinery/hologram/holopad */) as num
	var/obj/machinery/hologram/holopad/H = href_jumptoholopad
	if(stat == CONSCIOUS)
		if(H)
			actor_use(/datum/input_adapter/ai, src, H) //may as well recycle
		else
			to_chat(src, span_notice("Unable to locate the holopad."))
	return TRUE

/mob/living/silicon/ai/proc/topic_track(datum/act/op/A, href_track /*: /mob */, href_trackname as text) as num
	var/mob/target = href_track
	var/trackname = html_decode(href_trackname)
	var/mob/living/carbon/human/H = target
	if(target && (!istype(H) || trackname == H.get_face_name()))
		ai_actual_track(target)
	else
		to_chat(src, span_filter_warning("[span_red("System error. Cannot locate [trackname].")]"))
	return TRUE

/mob/living/silicon/ai/proc/topic_trackbot(datum/act/op/A, href_trackbot /*: /mob/living/bot */) as num
	var/mob/living/bot/target = href_trackbot
	if(target)
		ai_actual_track(target)
	else
		to_chat(src, span_warning("Target is not on or near any active cameras on the station."))
	return TRUE

/mob/living/silicon/ai/proc/topic_open_door(datum/act/op/A, href_open /*: /mob */) as num
	var/mob/target = href_open
	if(target)
		open_nearest_door(target)
	return TRUE

/mob/living/silicon/ai/proc/camera_visibility(mob/observer/eye/aiEye/moved_eye) as null
	GLOB.cameranet.visibility(moved_eye, client, src?.eyes_list())

/mob/living/silicon/ai/forceMove(atom/destination, direction as num, movetime as num)
	. = ..()
	if(.)
		end_multicam()

/mob/living/silicon/ai/reset_perspective(atom/new_eye)
	var/mob/observer/eye/eyeobj = src?.active_eye()
	if(camera)
		set_glow(camera, GLOW(0, null, null))
	if(istype(new_eye,/obj/machinery/camera))
		rel_set(src, nameof(camera), new_eye)
	if(new_eye != GLOB.ai_camera_room_landmark)
		end_multicam()
	. = ..()
	if(.)
		if(!new_eye && isturf(loc) && eyeobj)
			end_multicam()
			reset_perspective(eyeobj)
	if(istype(new_eye,/obj/machinery/camera))
		if(camera_light_on)
			set_glow(new_eye, GLOW(AI_CAMERA_LUMINOSITY, null, null))
		else
			set_glow(new_eye, GLOW(0, null, null))

/mob/living/silicon/ai/proc/switchCamera(obj/machinery/camera/C) as num
	var/mob/observer/eye/eyeobj = src?.active_eye()
	if (!C || stat == DEAD) //C.can_use())
		return 0

	if(!eyeobj)
		view_core()
		return
	// ok, we're alive, camera is good and in our network...
	eyeobj.setLoc(get_turf(C))

	return 1

/mob/living/silicon/ai/cancel_camera()
	view_core()

//Replaces /mob/living/silicon/ai/verb/change_network() in ai.dm & camera.dm
//Adds in /mob/living/silicon/ai/proc/ai_network_change() instead
//Addition by Mord_Sith to define AI's network change ability
/mob/living/silicon/ai/proc/get_camera_network_list() as /list /*returns: list(text)*/
	if(check_unable())
		return

	var/list/cameralist = new()
	for (var/obj/machinery/camera/C in REGISTRY_MEMBERS(REGISTRY_CAMERAS))
		if(!C.can_use())
			continue
		var/list/tempnetwork = difflist(C.network, GLOB.restricted_camera_networks, 1)
		for(var/i in tempnetwork)
			cameralist[i] = i

	cameralist = sortAssoc(cameralist)
	return cameralist

/mob/living/silicon/ai/proc/ai_network_change(network in get_camera_network_list()) as null
	var/mob/observer/eye/eyeobj = src?.active_eye()
	unset_machine()

	if(!network)
		return

	if(!eyeobj)
		view_core()
		return

	set_network(list(network))

	for(var/obj/machinery/camera/C in REGISTRY_MEMBERS(REGISTRY_CAMERAS))
		if(!C.can_use())
			continue
		if(network in C.network)
			eyeobj.setLoc(get_turf(C))
			break
	to_chat(src, span_notice("Switched to [network] camera network."))
//End of code by Mord_Sith

/mob/living/silicon/ai/proc/ai_statuschange() as null

	if(check_unable(AI_CHECK_WIRELESS))
		return

	set_ai_status_displays()
	return

//I am the icon meister. Bow fefore me.	//>fefore
/mob/living/silicon/ai/proc/hologram_from_dummy(mob/living/carbon/human/dummy/dummy) as null
	draw_now(dummy)
	request_holo_compound(dummy) // its look is read now; the dummy can go
	spent(dummy)

/// The hologram of `A`: its four directions, animated, from the shared portrait cache (drawn off the tick, as getCompoundIcon drew them on
/// it). The old hologram stays until all four land (holo_compound_landed); a newer request replaces an older one still drawing.
/mob/living/silicon/ai/proc/request_holo_compound(atom/A) as null
	var/list/pictures /*: list(text = /icon) */ = list()
	var/list/waiting /*: list(text = null|text) */ = list()
	holo_compound = list(pictures, waiting)
	for(var/dir in list(NORTH, SOUTH, EAST, WEST))
		var/datum/portrait/P = portrait_request(A, dir, src, PROC_REF(holo_compound_landed), animated = TRUE)
		if(P)
			pictures["[dir]"] = P.picture
		else
			waiting["[dir]"] = portrait_key_of(A, dir, animated = TRUE)
	if(!length(waiting))
		holo_compound_finish()

/mob/living/silicon/ai/proc/holo_compound_landed(datum/portrait/P) as null
	if(!holo_compound)
		return
	var/list/pictures = holo_compound[1]
	var/list/waiting = holo_compound[2]
	for(var/dir in waiting.Copy())
		if(P.answers(waiting[dir]))
			pictures[dir] = P.picture
			waiting -= dir
	if(!length(waiting))
		holo_compound_finish()

/// All four directions landed: the hologram is their compound icon (as getCompoundIcon built it), through getHologramIcon.
/mob/living/silicon/ai/proc/holo_compound_finish() as null
	var/list/pictures = holo_compound[1]
	holo_compound = null
	var/icon/full = icon('icons/effects/effects.dmi', "icon_state" = "nothing") // starts blank, as getCompoundIcon does
	for(var/dir in list(NORTH, SOUTH, EAST, WEST))
		full.Insert(icon(pictures["[dir]"]), dir = dir) // copies: the cached pictures are shared
	var/new_holo = getHologramIcon(full)
	spent(holo_icon)
	set_holo_icon(new_holo)

/mob/living/silicon/ai/proc/ai_hologram_change() as null

	if(check_unable())
		return

	open_request_valid(src, /datum/prompt/choice, PROC_REF(hologram_change_chosen), PROC_REF(ai_able_askable), answerer = src, title = "Modify Hologram", question = "Would you like to modify your hologram's model, or color?", choices = list("Model", "Color", "Cancel"), buttons = TRUE, timeout = 0)

/// An AI settings choice is re-checked on the answer: the AI is able to act (check_unable()).
/mob/living/silicon/ai/proc/ai_able_askable(datum/request/R) as num
	return !check_unable()

/mob/living/silicon/ai/proc/hologram_change_chosen(datum/act/request/A) as null
	if(!A.answer)
		return
	switch(A.answer.value)
		if("Color")
			open_request(src, /datum/prompt/color, PROC_REF(hologram_color_chosen), answerer = src, title = "Hologram Color", question = "Choose a color:", default = holo_color, timeout = 0)
		if("Model")
			open_request_valid(src, /datum/prompt/choice, PROC_REF(hologram_model_kind_chosen), PROC_REF(ai_able_askable), answerer = src, title = "Hologram Selection", question = "Would you like to select a hologram based on a (visible) crew member, switch to unique avatar, or load your character from your character slot?", choices = list("Crew Member", "Unique", "My Character"), buttons = TRUE, timeout = 0)

/mob/living/silicon/ai/proc/hologram_color_chosen(datum/act/request/A) as null
	if(!A.answer)
		return
	holo_color = text_or_null(A.answer.value)

/mob/living/silicon/ai/proc/hologram_model_kind_chosen(datum/act/request/A) as null
	if(!A.answer)
		return
	switch(A.answer.value)
		if("Crew Member") //A seeable crew member (or a dog)
			var/list/targets = trackable_mobs()
			if(targets.len)
				open_request(src, /datum/prompt/choice, PROC_REF(hologram_crew_chosen), answerer = src, title = "Hologram Choice", question = "Select a crew member:", choices = targets, timeout = 0) //The definition of "crew member" is a little loose...
			else
				tgui_alert_async(src, "No suitable records found. Aborting.")

		if("My Character") //Loaded character slot
			if(!client || !client.prefs) return
			var/mob/living/carbon/human/dummy/dummy = new ()
			//This doesn't include custom_items because that's ... hard.
			client.prefs.dress_preview_mob(dummy)
			after(src, 1 SECOND, PROC_REF(hologram_from_dummy), with = list(dummy)) //Strange bug in preview code? Without this, certain things won't show up. Yay race conditions?

		else //A premade from the dmi
			var/icon_list[] /*: list(text) */ = list(
				"default",
				"floating face",
				"singularity",
				"drone",
				"carp",
				"spider",
				"bear",
				"fox", // Fox holograms!
				"fox, alt", // Fox holograms!
				"syndifox", // Fox holograms!
				"slime",
				"ian",
				"runtime",
				"poly",
				"pun pun",
				"male human",
				"female human",
				"male unathi",
				"female unathi",
				"male tajaran",
				"female tajaran",
				"male tesharii",
				"female tesharii",
				"male skrell",
				"female skrell"
			)
			open_request(src, /datum/prompt/choice, PROC_REF(hologram_premade_chosen), answerer = src, title = "Hologram Choice", question = "Please select a hologram:", choices = icon_list, timeout = 0)

/mob/living/silicon/ai/proc/hologram_crew_chosen(datum/act/request/A) as null
	if(!A.answer)
		return
	var/input = A.answer.value
	//This is torture, I know. If someone knows a better way...
	var/list/targets = trackable_mobs()
	if(!targets[input])
		return
	request_holo_compound(targets[input])

/mob/living/silicon/ai/proc/hologram_premade_chosen(datum/act/request/A) as null
	if(!A.answer)
		return
	spent(holo_icon)
	switch(A.answer.value)
		if("default")
			set_holo_icon(getHologramIcon(icon('icons/mob/AI.dmi',"holo1")))
		if("floating face")
			set_holo_icon(getHologramIcon(icon('icons/mob/AI.dmi',"holo2")))
		if("singularity")
			set_holo_icon(getHologramIcon(icon('icons/obj/singularity.dmi',"singularity_s1")))
		if("drone")
			set_holo_icon(getHologramIcon(icon('icons/mob/animal.dmi',"drone")))
		if("carp")
			set_holo_icon(getHologramIcon(icon('icons/mob/AI.dmi',"holo4")))
		if("spider")
			set_holo_icon(getHologramIcon(icon('icons/mob/animal.dmi',"nurse")))
		if("bear")
			set_holo_icon(getHologramIcon(icon('icons/mob/animal.dmi',"brownbear")))
		if("slime")
			set_holo_icon(getHologramIcon(icon('icons/mob/slimes.dmi',"cerulean adult slime")))
		if("ian")
			set_holo_icon(getHologramIcon(icon('icons/mob/pets.dmi',"corgi")))
		if("runtime")
			set_holo_icon(getHologramIcon(icon('icons/mob/pets.dmi',"cat")))
		if("poly")
			set_holo_icon(getHologramIcon(icon('icons/mob/birds.dmi',"poly-flap")))
		if("pun pun")
			set_holo_icon(getHologramIcon(icon('icons/mob/AI.dmi',"punpun")))
		if("male human")
			set_holo_icon(getHologramIcon(icon('icons/mob/AI.dmi',"holohumm")))
		if("female human")
			set_holo_icon(getHologramIcon(icon('icons/mob/AI.dmi',"holohumf")))
		if("male unathi")
			set_holo_icon(getHologramIcon(icon('icons/mob/AI.dmi',"holounam")))
		if("female unathi")
			set_holo_icon(getHologramIcon(icon('icons/mob/AI.dmi',"holounaf")))
		if("male tajaran")
			set_holo_icon(getHologramIcon(icon('icons/mob/AI.dmi',"holotajm")))
		if("female tajaran")
			set_holo_icon(getHologramIcon(icon('icons/mob/AI.dmi',"holotajf")))
		if("male tesharii")
			set_holo_icon(getHologramIcon(icon('icons/mob/AI.dmi',"holotesm")))
		if("female tesharii")
			set_holo_icon(getHologramIcon(icon('icons/mob/AI.dmi',"holotesf")))
		if("male skrell")
			set_holo_icon(getHologramIcon(icon('icons/mob/AI.dmi',"holoskrm")))
		if("female skrell")
			set_holo_icon(getHologramIcon(icon('icons/mob/AI.dmi',"holoskrf")))
		if("fox") // Fox holograms!
			set_holo_icon(getHologramIcon(icon('icons/mob/pets.dmi',"fox"))) // Fox holograms!
		if("syndifox") // Fox holograms!
			set_holo_icon(getHologramIcon(icon('icons/mob/pets.dmi',"syndifox"))) // Fox holograms!
		if("fox, alt") // Fox holograms!
			set_holo_icon(getHologramIcon(icon('icons/mob/pets.dmi',"fox2"))) // Fox holograms!

//Toggles the luminosity and applies it by re-entereing the camera.
/mob/living/silicon/ai/proc/toggle_camera_light() as null
	if(check_unable())
		return

	camera_light_on = !camera_light_on
	to_chat(src, span_filter_notice("Camera lights [camera_light_on ? "activated" : "deactivated"]."))
	if(!camera_light_on)
		if(camera)
			set_glow(camera, GLOW(0, null, null))
			rel_clear(src, nameof(camera))
	else
		lightNearbyCamera()

// Handled camera lighting, when toggled.
// It will get the nearest camera from the eyeobj, lighting it.

/mob/living/silicon/ai/proc/lightNearbyCamera() as null
	var/mob/observer/eye/eyeobj = src?.active_eye()
	if(camera_light_on && camera_light_on < REALTIMEOFDAY)
		if(src.camera)
			var/obj/machinery/camera/camera = near_range_camera(eyeobj)
			if(camera && src.camera != camera)
				set_glow(src.camera, GLOW(0, null, null))
				if(!camera.light_disabled)
					rel_set(src, nameof(camera), camera)
					set_glow(src.camera, GLOW(AI_CAMERA_LUMINOSITY, null, null))
				else
					rel_clear(src, nameof(camera))
			else if(isnull(camera))
				set_glow(src.camera, GLOW(0, null, null))
				rel_clear(src, nameof(camera))
		else
			var/obj/machinery/camera/camera = near_range_camera(eyeobj)
			if(camera && !camera.light_disabled)
				rel_set(src, nameof(camera), camera)
				set_glow(src.camera, GLOW(AI_CAMERA_LUMINOSITY, null, null))
		camera_light_on = REALTIMEOFDAY + 1 * 20 // Update the light every 2 seconds.

/// Old attackby: an intelliCard pulls the AI in.
/mob/living/silicon/ai/proc/ai_interaction_card(datum/act/op/A) as num
	var/mob/user = A.actor
	var/obj/item/aicard/card = A.held
	card.grab_ai(src, user)
	return TRUE

/// Its own deployed shell cannot unbolt the core.
/mob/living/silicon/ai/proc/shell_refusal(datum/act/op/A) as text
	return A.actor == read_once(deployed_shell) ? "the shell's subsystems resist your efforts to tamper with your bolts" : null

/mob/living/silicon/ai/proc/bolting_started(datum/act/op/A) as null
	playsound(src, sounds_of(A.held).use, 50, TRUE)

/mob/living/silicon/ai/proc/bolting_begins(datum/act/op/A) as /list /*returns: list(text)*/
	return msg_text(null, "\The [A.actor] starts to [anchored ? "unbolt" : "bolt"] \the [src] [anchored ? "from" : "to"] the plating...")

/mob/living/silicon/ai/proc/wrench_act_tool_done(datum/act/op/A) as num
	var/mob/user = A.actor
	set_anchored(!anchored)
	act_message(user, src, others = span_notice("%U% finishes [anchored ? "fastening down" : "unfastening"] %T%!"))
	return OP_OK

/mob/living/silicon/ai/proc/wrench_act_tool_failed(datum/act/op/A) as null
	act_message(A.actor, src, others = span_notice("%U% decides not to [anchored ? "unbolt" : "bolt"] %T%."))

/mob/living/silicon/ai/proc/control_integrated_radio() as null

	if(check_unable(AI_CHECK_RADIO))
		return

	to_chat(src, span_filter_notice("Accessing Subspace Transceiver control..."))
	if (src.aiRadio)
		src.aiRadio.interact(src)

/mob/living/silicon/ai/proc/sensor_mode() as null
	sensor_type = !sensor_type
	to_chat(src, "You [sensor_type ? "enable" : "disable"] your sensors.")
	toggle_sensor_mode()

/mob/living/silicon/ai/proc/toggle_hologram_movement() as null

	hologram_follow = !hologram_follow
	// Required to stop movement because we use walk_to(wards) in hologram.dm
	if(holo)
		var/obj/effect/overlay/aiholo/hologram = LAZYACCESS(holo.masters, src)
		walk(hologram, 0)
	to_chat(src, span_filter_notice("Your hologram will [hologram_follow ? "follow" : "no longer follow"] you now."))

/mob/living/silicon/ai/proc/check_unable(flags = NONE as num, feedback = 1 as num) as num
	if(stat == DEAD)
		if(feedback)
			to_chat(src, span_warning("You are dead!"))
		return 1

	if(aiRestorePowerRoutine)
		if(feedback)
			to_chat(src, span_warning("You lack power!"))
		return 1

	if((flags & AI_CHECK_WIRELESS) && src.control_disabled)
		if(feedback)
			to_chat(src, span_warning("Wireless control is disabled!"))
		return 1
	if((flags & AI_CHECK_RADIO) && src.aiRadio.disabledAi)
		if(feedback)
			to_chat(src, span_warning("System Error - Transceiver Disabled!"))
		return 1
	return 0

/mob/living/silicon/ai/proc/is_in_chassis() as num
	return istype(loc, /turf)

/mob/living/silicon/ai/proc/open_nearest_door(mob/living/target) as null // Rykka ports AI opening doors
	if(!istype(target))
		return

	if(target && ai_actual_track(target))
		var/obj/machinery/door/airlock/A = null

		var/dist = -1
		for(var/obj/machinery/door/airlock/D in exterior_range(3, target))
			if(!D.density)
				continue

			var/curr_dist = exterior_dist(D, target)

			if(dist < 0)
				dist = curr_dist
				A = D
			else if(dist > curr_dist)
				dist = curr_dist
				A = D

		if(istype(A))
			var/datum/prompt/yes_no/ai_door_request/asked = open_request(src, /datum/prompt/yes_no/ai_door_request, PROC_REF(open_door_request_answered), answerer = src, title = "Doorknob_v2a.exe", question = "Do you want to open \the [A] for [target]?", timeout = 0)
			if(asked)
				rel_set(asked, nameof(asked.door), A)
				rel_set(asked, nameof(asked.requester), target)
		else
			to_chat(src, span_warning("Unable to locate an airlock near [target]."))

	else
		to_chat(src, span_warning("Target is not on or near any active cameras on the station."))

/// Someone asks the AI to open a door. The answer proc runs on no too (it reports the denial).
/datum/prompt/yes_no/ai_door_request
	var/obj/machinery/door/airlock/door
	var/mob/living/requester

CAPABILITIES(/datum/prompt/yes_no/ai_door_request)
	ref_one(nameof(door), /obj/machinery/door/airlock)
	ref_one(nameof(requester), /mob/living)

/mob/living/silicon/ai/proc/open_door_request_answered(datum/act/request/A) as null
	if(!A.answer)
		return
	var/datum/prompt/yes_no/ai_door_request/asked = A.request
	var/obj/machinery/door/airlock/door = asked.door
	var/mob/living/target = asked.requester
	if(!door || !target)
		return
	if(A.answer.value && !check_unable(AI_CHECK_WIRELESS))
		perform_op(src, door, "open_close", null, ORIGIN_MENU, AUTH_REMOTE_ACCESS)
		to_chat(src, span_notice("You open \the [door] for [target]."))
	else
		to_chat(src, span_warning("You deny the request."))

/// A direct blast destroys the core outright; weaker ones go through the silicon ladder.
/mob/living/silicon/ai/proc/core_blast(datum/act/hit/explosion/A) as num|text
	if(A.packet.severity != 1)
		return HOOK_DECLINE
	destroyed(src, null, "explosion")
	return TRUE


/mob/living/silicon/ai/draw(datum/look/look)
	..()
	if(!selected_sprite)
		return
	look.watch(selected_sprite)
	if(stat == DEAD)
		look.state(selected_sprite.dead_icon)
		look.glow(3, 1, selected_sprite.dead_light)
	else if(aiRestorePowerRoutine)
		look.state(selected_sprite.nopower_icon)
		look.glow(1, 1, selected_sprite.nopower_light)
	else
		look.state(selected_sprite.alive_icon)
		look.glow(1, 1, selected_sprite.alive_light)

// Pass lying down or getting up to our pet human, if we're in a rig.
/mob/living/silicon/ai/lay_down()
	set name = "Rest"
	set category = VERB_CAT_IC_GAME

	set_resting(0)
	var/obj/item/rig/rig = src.get_rig()
	if(rig)
		rig.force_rest(src)

/mob/living/silicon/ai/is_sentient()
	// AI cores don't store what brain was used to build them so we're just gonna assume they can think to some degree.
	// If that is ever fixed please update this proc.
	return TRUE

/mob/living/silicon/ai/handle_track(message as text, verb = "says" as text, mob/speaker = null, speaker_name as text, hard_to_hear as num)
	if(hard_to_hear)
		return

	var/jobname // the mob's "job"
	var/mob/living/carbon/human/impersonating //The crew member being impersonated, if any.
	var/changed_voice

	if(ishuman(speaker))
		var/mob/living/carbon/human/H = speaker

		if(H.get_equipped_item(SLOT_ID_MASK) && istype(H.get_equipped_item(SLOT_ID_MASK),/obj/item/clothing/mask/gas/voice))
			changed_voice = 1
			var/list/impersonated = new()
			var/mob/living/carbon/human/I = impersonated[speaker_name]

			if(!I)
				for(var/mob/living/carbon/human/M in REGISTRY_MEMBERS(REGISTRY_MOBS))
					if(M.real_name == speaker_name)
						I = M
						impersonated[speaker_name] = I
						break

			// If I's display name is currently different from the voice name and using an agent ID then don't impersonate
			// as this would allow the AI to track I and realize the mismatch.
			if(I && !(I.name != speaker_name && I.get_equipped_item(SLOT_ID_ID) && istype(I.get_equipped_item(SLOT_ID_ID),/obj/item/card/id/syndicate)))
				impersonating = I
				jobname = impersonating.get_assignment()
			else
				jobname = "Unknown"
		else
			jobname = H.get_assignment()

	else if(iscarbon(speaker)) // Nonhuman carbon mob
		jobname = "No id"
	else if(isAI(speaker))
		jobname = JOB_AI
	else if(isrobot(speaker))
		jobname = JOB_CYBORG
	else if(ispAI(speaker))
		jobname = "Personal AI"
	else
		jobname = "Unknown"

	var/track = ""
	if(changed_voice)  // They have a fake name
		if(impersonating) // And we found a mob with that name above, track them instead
			track = "<a href='byond://?src=[REF(src)];trackname=[html_encode(speaker_name)];track=[REF(impersonating)]'>[speaker_name] ([jobname])</a>"
			track += "<a href='byond://?src=[REF(src)];trackname=[html_encode(speaker_name)];open=[REF(impersonating)]'>\[OPEN\]</a>" // Rykka ports AI opening doors
		else // We couldn't find a mob with their fake name, don't track at all
			track = "[speaker_name] ([jobname])"
	else // Not faking their name
		if(isbot(speaker)) // It's a bot, and no fake name! (That'd be kinda weird.) :p
			track = "<a href='byond://?src=[REF(src)];trackbot=[REF(speaker)]'>[speaker_name] ([jobname])</a>"
		else // It's not a bot, and no fake name!
			track = "<a href='byond://?src=[REF(src)];trackname=[html_encode(speaker_name)];track=[REF(speaker)]'>[speaker_name] ([jobname])</a>"
			track += "<a href='byond://?src=[REF(src)];trackname=[html_encode(speaker_name)];open=[REF(speaker)]'>\[OPEN\]</a>" // Rykka ports AI opening doors

	return track // Feed variable back to AI

/mob/living/silicon/ai/proc/relay_speech(mob/living/M, list/message_pieces /*: list(/datum/multilingual_say_piece) */, verb as text) as null
	var/list/combined = combine_message(message_pieces, verb, M)
	var/message = combined["formatted"]
	var/name_used = M.GetVoice()
	//This communication is imperfect because the holopad "filters" voices and is only designed to connect to the master only.
	var/rendered = span_game(span_say(span_italics("Relayed Speech: [span_name(name_used)] [message]")))
	show_message(rendered, 2)

/mob/living/silicon/ai/proc/toggle_multicam_verb() as null
	toggle_multicam()

/mob/living/silicon/ai/proc/add_multicam_verb() as null
	drop_new_multicam()

//Special subtype kept around for global announcements. GLOB.autospeaker is made once at boot (SSradio) and nothing deletes it.
LIFECYCLE_KEEP_UNLESS_FORCED(/mob/living/silicon/ai/announcer)

/mob/living/silicon/ai/announcer
	is_dummy = 1

CAPABILITIES(/mob/living/silicon/ai/announcer)
	configure(living_rules(life_set = LIFE_SET_DELIST))

/// The announcer is in no mob registry.
/mob/living/silicon/ai/announcer/skips_registry(registry_id as text)
	return TRUE

/mob/living/silicon/ai/announcer

/mob/living/silicon/ai/announcer/life_delist(datum/seq_frame/life/F)
	spent(src?.active_eye())

#undef AI_CHECK_WIRELESS
#undef AI_CHECK_RADIO

/mob/AIize(move = TRUE as num)
	. = ..()
	add_language(LANGUAGE_BIRDSONG,		1)
	add_language(LANGUAGE_SAGARU,		1)
	add_language(LANGUAGE_CANILUNZT,	1)
	add_language(LANGUAGE_ECUREUILIAN,	1)
	add_language(LANGUAGE_DAEMON,		1)
	add_language(LANGUAGE_ENOCHIAN,		1)
	add_language(LANGUAGE_DRUDAKAR,		1)
	add_language(LANGUAGE_TAVAN,		1)

/// Whether its work starts at initialization (started_work(starts =)).
/obj/machinery/ai_powersupply/step_start_condition()
	return TRUE // made when an AI needs power

/// A short system operation (an emergency forcefield) is over.
/mob/living/silicon/ai/proc/hacking_done() as null
	hacking = 0

// A registered AI icon, or the AI's private custom icon (copy-on-write).

/mob/living/silicon/ai/proc/hud_camera_choices(datum/act/A) as /list /*returns: list(text = /obj/machinery/camera)*/
	return get_camera_list()

/mob/living/silicon/ai/proc/hud_camera_chosen(datum/act/op/A) as null
	ai_camera_list(A.answer.value)

/mob/living/silicon/ai/proc/hud_track_choices(datum/act/A) as /list /*returns: list(text = text|num|null)*/
	return trackable_mobs()

/mob/living/silicon/ai/proc/hud_track_chosen(datum/act/op/A) as null
	ai_camera_track(A.answer.value)

/mob/living/silicon/ai/proc/build_network() as /list /*returns: list(text)*/
	return list(NETWORK_DEFAULT)
