DECLARE_SHARED_CACHE_EX(mob_hat, GLOBAL_PROC_REF(build_mob_hat), SC_NEVER, 1024, 0) //: list(text = /image)

/proc/get_hat_icon(obj/item/hat, offset_x = 0 as num, offset_y = 0 as num) as /image
	var/t_state = hat.icon_state
	if(LAZYACCESS(hat.item_state_slots, slot_head_str))
		t_state = hat.item_state_slots[slot_head_str]
	else if(hat.item_state)
		t_state = hat.item_state
	var/key = "[t_state]_[offset_x]_[offset_y]"
	// Not ideal as there's no guarantee all hat icon_states are unique across multiple dmis, but whatever.
	var/t_icon = INV_HEAD_DEF_ICON
	if(hat.icon_override)
		t_icon = hat.icon_override
	else if(LAZYACCESS(hat.item_icons, slot_head_str))
		t_icon = hat.item_icons[slot_head_str]
	return CACHED_KEY(mob_hat, key, t_icon, t_state, offset_x, offset_y)

/proc/build_mob_hat(t_icon, t_state, offset_x /*: num */, offset_y /*: num */) as /image
	var/image/I = image(icon = t_icon, icon_state = t_state)
	I.pixel_x = offset_x
	I.pixel_y = offset_y
	return I

/mob/living/silicon/robot/drone
	real_name = "drone"
	icon = 'icons/mob/robots.dmi'
	icon_state = "repairbot"
	endurance = 35
	// Drones don't locate damage on components: one whole-body machine load.
	body_type = /datum/body/simple/machine
	cell_emp_mult = 1
	// They are unable to be upgraded, so they get a better battery.
	cell_type = /obj/item/cell/high
	photo_camera_type = /obj/item/camera/siliconcam/drone_camera
	universal_speak = 0
	gender = NEUTER
	pass_flags = PASSTABLE
	braintype = "Drone"
	lawupdate = FALSE
	density = TRUE
	req_access = list(ACCESS_ENGINE, ACCESS_ROBOTICS)
	integrated_light_power = 3
	local_transmit = 1



	mob_size = MOB_SMALL

	//Used for self-mailing.
	var/mail_destination = "" as text
	var/law_type = /datum/ai_laws/drone //: path /datum/ai_laws
	var/module_type = /obj/item/robot_module/drone //: path /obj/item/robot_module
	var/hat_x_offset = 0 as num
	var/hat_y_offset = -13 as num
	var/serial_number = 0 as num
	var/name_override = 0 as num

	var/foreign_droid = FALSE as num

	holder_type = /obj/item/holder/drone


	var/static/list/shell_types = list("Classic" = "repairbot", "Eris" = "maintbot") //: list(text = text)
	var/can_pick_shell = TRUE as num
	var/list/shell_accessories //: list(text)
	var/can_blitz = FALSE as num

/mob/living/silicon/robot/drone/is_sentient()
	return FALSE

// Yes this allows any object, yes it's silly. I don't know if it's ever been abused by drones though.
TYPE_TABLE(/mob/living/silicon/robot/drone, ventcrawl_get_item_whitelist, list( \
		/atom/movable/emissive_blocker, \
		/atom/movable/screen, \
		/obj \
		))

/mob/living/silicon/robot/drone/construction
	name = "construction drone"
	icon_state = "constructiondrone"
	law_type = /datum/ai_laws/construction_drone
	module_type = /obj/item/robot_module/drone/construction
	hat_x_offset = 1
	hat_y_offset = -12
	can_pick_shell = FALSE
	shell_accessories = list("eyes-constructiondrone")

CAPABILITIES(/mob/living/silicon/robot/drone/construction)
	configure(mob_movement(pull_mobs = MOB_PULL_SAME))

/mob/living/silicon/robot/drone/mining
	icon_state = "miningdrone"
	item_state = "constructiondrone"
	law_type = /datum/ai_laws/mining_drone
	module_type = /obj/item/robot_module/drone/mining
	hat_x_offset = 1
	hat_y_offset = -12
	can_pick_shell = FALSE
	shell_accessories = list("eyes-miningdrone")

CAPABILITIES(/mob/living/silicon/robot/drone/mining)
	configure(mob_movement(pull_mobs = MOB_PULL_SAME))

/// Its language and final name follow the complete robot parent setup.
/mob/living/silicon/robot/drone/proc/prepare_drone_languages() as null
	remove_language(LANGUAGE_ROBOT_TALK)
	add_language(LANGUAGE_ROBOT_TALK, 0)
	add_language(LANGUAGE_DRONE_TALK, 1)
	updatename()

/mob/living/silicon/robot/drone/setup_camera()
	if(scrambledcodes || foreign_droid)
		photo_camera_type = null
	..()

/mob/living/silicon/robot/drone/setup_laws()
	..()
	remove_additional_law_channels("Binary")
	set_additional_law_channels_at("Drone", ":d")
	rel_set(src, nameof(laws), new law_type)

/mob/living/silicon/robot/drone/setup_module()
	..()
	if(!module)
		rel_set(src, nameof(module), new module_type(src))
	bio.flavor_text = "It's a tiny little repair drone. The casing is stamped with an corporate logo and the subscript: '[using_map.company_name] Recursive Repair Systems: Fixing Tomorrow's Problem, Today!'"
	play_sfx(src, SFX_MACHINES_TWOBEEP, vary = FALSE)

/mob/living/silicon/robot/drone/Login()
	. = ..()
	if(can_pick_shell)
		to_chat(src, span_infoplain(span_bold("You can select a shell using the 'Abilities.Silicon' > 'Customize Appearance'")))

//Redefining some robot procs...
/mob/living/silicon/robot/drone/SetName(pickedName as text)
	// Would prefer to call the grandparent proc but this isn't possible, so..
	set_real_name(pickedName)
	name = real_name

/mob/living/silicon/robot/drone/updatename()
	if(name_override)
		return

	set_real_name("[initial(name)] ([serial_number])")
	name = real_name


/// A drone's look is its shell accessories and its hat; the sprite datum sheet is not used.
/mob/living/silicon/robot/drone/look_parts(datum/look/look)
	look.watch(hat)
	for(var/accessory in shell_accessories)
		look.overlay(accessory)
	look.overlay(hat_look())

/// Drones wear hats through the shared robot hat procs, drawn at their own offsets.
/mob/living/silicon/robot/drone/hat_look()
	if(hat)
		return get_hat_icon(hat, hat_x_offset, hat_y_offset)

/// The shells on offer: the drone type's own, and the blitz shell for a drone that can.
/mob/living/silicon/robot/drone/proc/shell_choices(datum/act/A) as /list /*returns: list(text = text)*/
	var/list/choices /*: list(text = text) */ = shell_types.Copy()
	if(can_blitz)
		choices["Blitz"] = "blitzshell"
	return choices

/// The picture state of the shell the first question was answered with, or null.
/mob/living/silicon/robot/drone/proc/shell_state_answered(datum/act/op/A) as text
	var/choice = A.step_value("shell")
	return choice ? shell_choices()[choice] : null

/mob/living/silicon/robot/drone/proc/shell_has_eyes(datum/act/op/A) as num
	return shell_state_answered(A) in list("repairbot", "maintbot")

/mob/living/silicon/robot/drone/proc/shell_has_plating(datum/act/op/A) as num
	return shell_state_answered(A) == "maintbot"

/// Picking a drone shell: the shell, then optional eye and plating colours. A cancel after the shell takes what was answered so far.
/mob/living/silicon/robot/drone/proc/ability_pick_shell(datum/act/op/A) as num
	// If you add more, datumize these. Having 'basically two' is not enough to make me bother though.
	shell_customize_finish(shell_state_answered(A), A.step_value("eyes"), A.step_value("plating"))
	return OP_OK

/mob/living/silicon/robot/drone/proc/shell_cancelled(datum/act/op/A) as null
	var/shell_state = shell_state_answered(A)
	if(!shell_state)
		return
	shell_customize_finish(shell_state, A.step_value("eyes") || "", A.step_value("plating") || "")

/mob/living/silicon/robot/drone/proc/shell_customize_finish(shell_state as text, eyes as text, plating as text) as null
	set_icon_state(shell_state)
	var/list/accessories /*: list(text) */
	if(eyes)
		LAZYADD(accessories, "[shell_state]-eyes-[eyes]")
	if(plating)
		LAZYADD(accessories, "[shell_state]-shell-[plating]")
	set_shell_accessories(accessories)
	set_can_pick_shell(FALSE)

MSG_DEF_SELF(drone_ability/shell_picked, "you already selected a shell or this drone type isn't customizable")

CAPABILITY_DEF(drone_shell, CAP_DRONE_SHELL, key = NONE)

/datum/capability/def/drone_shell/entries()
	return list(
		op("pick_shell", label("Customize appearance"), menu(button = "Customize appearance"),
			when(req_self()), needs(req(TYPE_PROC_REF(/mob/living/silicon/robot/drone, can_pick_shell_now), because = MSG(drone_ability/shell_picked))),
			asks(/datum/prompt/choice, fields = list("title" = "Customize Shell", "question" = "Select a shell. NOTE: You can only do this once during this drone-lifetime.", "choices" = computed(TYPE_PROC_REF(/mob/living/silicon/robot/drone, shell_choices))), step = "shell"),
			asks(/datum/prompt/choice, fields = list("title" = "Eye Color", "question" = "Select eye color:", "choices" = list("blue", "red", "orange", "green", "violet")), step = "eyes", when_proc = TYPE_PROC_REF(/mob/living/silicon/robot/drone, shell_has_eyes)),
			asks(/datum/prompt/choice, fields = list("title" = "Eye Color", "question" = "Select plating color:", "choices" = list("blue", "red", "orange", "green", "brown")), step = "plating", when_proc = TYPE_PROC_REF(/mob/living/silicon/robot/drone, shell_has_plating)),
			on_interrupt(TYPE_PROC_REF(/mob/living/silicon/robot/drone, shell_cancelled)),
			then(TYPE_PROC_REF(/mob/living/silicon/robot/drone, ability_pick_shell))))

/mob/living/silicon/robot/drone/proc/can_pick_shell_now(datum/act/op/A) /*returns: path*/
	return (can_pick_shell) ? null : /datum/msg/req_failed

/// A drone is never named by its player.
/mob/living/silicon/robot/drone/may_pick_name(datum/act/A)
	return FALSE

/mob/living/silicon/robot/drone/pick_module()
	return

CAPABILITIES(/mob/living/silicon/robot/drone)
	configure(atom_rules(description_antag = "An Electromagnetic Sequencer can be used to subvert the drone to your cause."))
	configure(mob_rules(universal_understand = 1))
	setup(PROC_REF(prepare_drone_languages))
	configure(mob_kind(can_be_antagged = FALSE))
	configure(mob_movement(pull_size = ITEMSIZE_NO_CONTAINER, pull_mobs = MOB_PULL_SMALLER, bump = SIMPLE_ANIMAL, swap = SIMPLE_ANIMAL, push = SIMPLE_ANIMAL, always_swap = 1))
	rolls(nameof(serial_number), range_of(0, 999))
	// a drone that may pick its shell starts in a random one, its eyes to match
	rolls(nameof(icon_state), PROC_REF(roll_shell), when = nameof(can_pick_shell))
	rolls(nameof(shell_accessories), PROC_REF(roll_shell), from = list(nameof(icon_state)), when = nameof(can_pick_shell))
	drone_shell()
	drone_mail()
	op("hat", item(/obj/item/clothing/head), stance(I_HELP), label("Put on hat"), then(PROC_REF(hat_put_on)))
	verb_entry(/mob/living/proc/ventcrawl)
	verb_entry(/mob/living/proc/hide)
	op("use_crowbar", tool(TOOL_CROWBAR), priority(OP_PRIORITY_PART + 1), wait(0), needs(req(PROC_REF(sealed_refusal)))) // ahead of the chassis pry: a drone is sealed

/// Its shell and the eyes that go with it (rolls()).
/mob/living/silicon/robot/drone/proc/roll_shell(datum/roller/R, target) /*returns: text|list(text)*/
	if(target == "shell_accessories")
		return list("[icon_state]-eyes-blue")
	var/list/shells /*: list(text = text) */ = shell_types
	return shells[R.choose(shells)]

/// In help stance, a hat goes on a drone that has none, before the cyborg item handling; one that wears a hat declines.
/mob/living/silicon/robot/drone/proc/hat_put_on(datum/act/op/A) as num
	if(hat)
		return OP_DECLINE
	var/mob/user = A.actor
	var/obj/item/held = A.held
	user.unEquip(held)
	place_on_head(held)
	act_message(user, src, others = span_infoplain(span_bold("%U%") + " puts %I% on %T%."), item = held)

/// Drones' wiring is always reachable.
/mob/living/silicon/robot/drone/can_rewire()
	return TRUE

/mob/living/silicon/robot/drone/apply_upgrade(obj/item/borg/upgrade/U, mob/user)
	to_chat(user, span_danger("\The [src] is not compatible with \the [U]."), type = MESSAGE_TYPE_WARNING)
	return FALSE

/// A drone's interface doesn't lock; an ID swipe on a dead drone reboots it.
/mob/living/silicon/robot/drone/swipe_id(obj/item/W, mob/user)
	if(stat != DEAD)
		return FALSE
	if(!CONFIG_GET(flag/allow_drone_spawn) || emagged || vitality() <= 0) //It's dead, Dave.
		to_chat(user, span_danger("The interface is fried, and a distressing burned smell wafts from the robot's interior. You're not rebooting this one."), type = MESSAGE_TYPE_WARNING)
		return FALSE
	if(!allowed(user))
		to_chat(user, span_danger("Access denied."), type = MESSAGE_TYPE_WARNING)
		return FALSE
	act_message(user, src, MSG_SELF(span_danger(">You swipe your ID card through %T%, attempting to reboot it.")), \
		MSG_OTHERS(span_danger("%U% swipes %THEIR% ID card through %T%, attempting to reboot it.")), chat_type = MESSAGE_TYPE_INFO)
	var/drones = 0
	for(var/mob/living/silicon/robot/drone/D in REGISTRY_MEMBERS(REGISTRY_PLAYERS))
		drones++
	if(drones < CONFIG_GET(number/max_maint_drones))
		request_player()
	return TRUE

/// A drone's case is hermetically sealed: a crowbar never opens it.
/mob/living/silicon/robot/drone/proc/sealed_refusal(datum/act/op/A) as text
	return "\the [src] is hermetically sealed; you can't open the case"

/mob/living/silicon/robot/drone/on_emag(remaining_charges as num, mob/user, obj/item/emag_source)
	if(!client || stat == DEAD)
		to_chat(user, span_danger("There's not much point subverting this heap of junk."), type = MESSAGE_TYPE_WARNING)
		return

	if(emagged)
		to_chat(src, span_danger("\The [user] attempts to load subversive software into you, but your hacked subroutines ignore the attempt."), type = MESSAGE_TYPE_WARNING)
		to_chat(user, span_danger("You attempt to subvert [src], but the sequencer has no effect."), type = MESSAGE_TYPE_WARNING)
		return

	to_chat(user, span_danger("You swipe the sequencer across [src]'s interface and watch its eyes flicker."), type = MESSAGE_TYPE_WARNING)
	to_chat(src, span_danger("You feel a sudden burst of malware loaded into your execute-as-root buffer. Your tiny brain methodically parses, loads and executes the script."), type = MESSAGE_TYPE_WARNING)

	subvert_laws(user)

	to_chat(src, span_infoplain(span_bold("Obey these laws:\n") + laws.get_formatted_laws()))
	to_chat(src, span_danger("ALERT: [user.real_name] is your new master. Obey your new laws and [user.p_their()] commands."), type = MESSAGE_TYPE_WARNING)
	return 1

//DRONE LIFE/DEATH

/// The machine plan decides that a drone dies; the drone only chooses its
/// remains. Destroyed by damage, it breaks apart; shut down, it leaves an
/// intact shell that an ID swipe can reboot.
/mob/living/silicon/robot/drone/on_death(gibbed as num)
	. = ..()
	if(!gibbed && vitality() <= 0)
		gib()

//CONSOLE PROCS
/mob/living/silicon/robot/drone/proc/law_resync() as null
	if(stat != DEAD)
		if(emagged)
			to_chat(src, span_danger("You feel something attempting to modify your programming, but your hacked subroutines are unaffected."), type = MESSAGE_TYPE_WARNING)
		else
			to_chat(src, span_danger("A reset-to-factory directive packet filters through your data connection, and you obediently modify your programming to suit it."), type = MESSAGE_TYPE_WARNING)
			full_law_reset()
			show_laws()

/mob/living/silicon/robot/drone/proc/shut_down() as null
	if(stat != DEAD)
		if(emagged)
			to_chat(src, span_danger("You feel a system kill order percolate through your tiny brain, but it doesn't seem like a good idea to you."), type = MESSAGE_TYPE_WARNING)
		else
			to_chat(src, span_danger("You feel a system kill order percolate through your tiny brain, and you obediently destroy yourself."), type = MESSAGE_TYPE_WARNING)
			death()

/mob/living/silicon/robot/drone/proc/full_law_reset() as null
	clear_supplied_laws(1)
	clear_inherent_laws(1)
	clear_ion_laws(1)
	rel_set(src, nameof(laws), new law_type)

//Reboot procs.

/mob/living/silicon/robot/drone/proc/request_player() as null
	for(var/mob/observer/dead/O in REGISTRY_MEMBERS(REGISTRY_PLAYERS))
		if(jobban_isbanned(O, JOB_CYBORG))
			continue
		if(O.client)
			if(O.client.prefs.read_preference(/datum/preference/numeric/human/be_special) & BE_PAI) // migrated
				question(O.client)

/mob/living/silicon/robot/drone/proc/question(client/C) as null
	if(!C || jobban_isbanned(C,JOB_CYBORG))	return
	open_request_valid(src, /datum/prompt/choice, PROC_REF(question_answered), PROC_REF(question_askable), answerer = C.mob, title = "Maintenance drone reboot", question = "Someone is attempting to reboot a maintenance drone. Would you like to play as one?", choices = list("Yes", "No", "Never for this round"), buttons = TRUE, timeout = 0)

/// A ghost is offered a rebooting drone. Re-checked on the answer: still has a client, and the drone is still unoccupied.
/mob/living/silicon/robot/drone/proc/question_askable(datum/request/R) as num
	var/mob/answerer = R.answerer
	return answerer.client && !ckey

/mob/living/silicon/robot/drone/proc/question_answered(datum/act/request/A) as null
	if(!A.answer)
		return
	var/mob/answerer = A.request.answerer
	var/client/C = answerer.client
	var/response = A.answer.value
	if(response == "Yes")
		transfer_personality(C)
	else if (response == "Never for this round")
		C.prefs.update_preference_by_type(/datum/preference/numeric/human/be_special, C.prefs.read_preference(/datum/preference/numeric/human/be_special) ^ BE_PAI) // migrated

/mob/living/silicon/robot/drone/proc/transfer_personality(client/player) as null

	if(!player) return

	bind_player(src, player.ckey, as_ckey = TRUE)

	if(player.mob && player.mob.mind)
		player.mob.mind.transfer_to(src)

	set_lawupdate(FALSE)
	to_chat(src, span_infoplain(span_bold("Systems rebooted") + " Loading base pattern maintenance protocol... " + span_bold("loaded") + "."))
	full_law_reset()
	welcome_drone()

/mob/living/silicon/robot/drone/proc/welcome_drone() as null
	to_chat(src, span_infoplain(span_bold("You are a maintenance drone, a tiny-brained robotic repair machine") + "."))
	to_chat(src, span_infoplain("You have no individual will, no personality, and no drives or urges other than your laws."))
	to_chat(src, span_infoplain("Remember,  you are " + span_bold("lawed against interference with the crew") + ". Also remember, " + span_bold("you DO NOT take orders from the AI") + "."))
	to_chat(src, span_infoplain("Use " + span_bold("say ;Hello") + " to talk to other drones and " + span_bold("say Hello") + " to speak silently to your nearby fellows."))

/mob/living/silicon/robot/drone/add_robot_verbs()
	grant(src, granted_verb(/mob/living/silicon/robot/proc/robot_panel), src)

/mob/living/silicon/robot/drone/remove_robot_verbs()
	revoke(src, granted_verb(/mob/living/silicon/robot/proc/robot_panel), src)

/mob/living/silicon/robot/drone/construction/welcome_drone()
	to_chat(src, span_infoplain(span_bold("You are a construction drone, an autonomous engineering and fabrication system") + "."))
	to_chat(src, span_infoplain("You are assigned to a Sol Central construction project. The name is irrelevant. Your task is to complete construction and subsystem integration as soon as possible."))
	to_chat(src, span_infoplain("Use " + span_bold(":d") + " to talk to other drones and " + span_bold("say") + " to speak silently to your nearby fellows."))
	to_chat(src, span_infoplain(span_bold("You do not follow orders from anyone; not the AI, not humans, and not other synthetics") + "."))

/mob/living/silicon/robot/drone/construction/setup_module()
	..()
	bio.flavor_text = "It's a bulky construction drone stamped with a Sol Central glyph."

/mob/living/silicon/robot/drone/mining/setup_module()
	..()
	bio.flavor_text = "It's a bulky mining drone stamped with a Grayson logo."

