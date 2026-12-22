// Communicators
//
// Allows ghosts to roleplay with crewmembers without having to commit to joining the round, and also allows communications between two communicators.

// List of core tabs the communicator can switch to
#define HOMETAB 1
#define PHONTAB 2
#define CONTTAB 3
#define MESSTAB 4
#define NEWSTAB 5
#define NOTETAB 6
#define WTHRTAB 7
#define MANITAB 8
#define SETTTAB 9

MATERIAL_MIX(/obj/item/communicator, list(MAT_STEEL = 30,MAT_GLASS = 10))
/obj/item/communicator
	name = "communicator"
	desc = "A personal device used to enable long range dialog between two people, utilizing existing telecommunications infrastructure to allow \
	communications across different stations, planets, or even star systems."
	icon = 'icons/obj/device.dmi'
	icon_state = "communicator"
	w_class = ITEMSIZE_SMALL


	var/video_range = 3 as num
	var/obj/machinery/camera/communicator/video_source	// Their camera
	var/obj/machinery/camera/communicator/camera		// Our camera

	var/list/voice_mobs //: list(/mob/living/voice)
	var/list/voice_requests //: list(/obj/item/communicator|/mob/observer/dead)
	var/list/voice_invites //: list(/obj/item/communicator|/mob/observer/dead)

	var/list/im_contacts //: list(/obj/item/communicator|/mob/observer/dead)
	var/list/im_list //: list(record(address = text|null, to_address = text|null, im = text|null))

	var/note = "Thank you for choosing the T-14.2 Communicator, this is your notepad!" as text //Current note in the notepad function
	var/notehtml = "" as text

	var/fon = 0 as num // Internal light
	var/flum = 2 as num // Brightness

	var/list/modules = list( /* ALLOW(instance_list): d: edited in place per instance (346 writers) */ //: list(list(text = num|text))
							list("module" = "Phone", "icon" = "phone", "number" = PHONTAB),
							list("module" = "Contacts", "icon" = "user", "number" = CONTTAB),
							list("module" = "Messaging", "icon" = "comment-alt", "number" = MESSTAB),
							list("module" = "News", "icon" = "newspaper", "number" = NEWSTAB), // Need a different icon,
							list("module" = "Note", "icon" = "sticky-note", "number" = NOTETAB),
							list("module" = "Weather", "icon" = "sun", "number" = WTHRTAB),
							list("module" = "Crew Manifest", "icon" = "crown", "number" = MANITAB), // Need a different icon,
							list("module" = "Settings", "icon" = "cog", "number" = SETTTAB),
							)	//list("module" = "Name of Module", "icon" = "icon name64", "number" = "what tab is the module")

	var/selected_tab = HOMETAB as num
	var/owner = "" as text
	var/occupation = "" as text
	var/alert_called = 0 as num
	var/obj/machinery/exonet_node/node = null //Reference to the Exonet node, to avoid having to look it up so often.

	var/target_address = "" as text
	var/target_address_name = "" as text
	var/network_visibility = 1 as num
	var/ringer = 1 as num
	var/list/known_devices //: list(/obj/item/communicator)
	var/datum/exonet_protocol/exonet = null
	var/list/communicating //: list(/obj/item/communicator)
	var/update_ticks = 0 as num
	var/newsfeed_channel = 0 as num

	var/obj/item/card/id/id = null // ITION: Making it possible to slot an ID card into the Communicator so it can function as both.

	// If you turn this on, it changes the way communicator video works. User configurable option.
	var/selfie_mode = FALSE as num

	// Ringtones! (Based on the PDA ones)
	var/ttone = "beep" as text //The ringtone!

// Proc: New()
// Parameters: None
// Description: Adds the new communicator to the global list of all communicators, sorts the list, obtains a reference to the Exonet node, then tries to
//				assign the device to the holder's name automatically in a spectacularly shitty way.
REGISTRY_MEMBERSHIP(/obj/item/communicator, REGISTRY_COMMUNICATORS)

/// Declared setup: prepare camera connection, after its parents initialize.
/obj/item/communicator/proc/prepare_camera_connection() as null
	rel_set(src, nameof(node), get_exonet_node())
	camera.name = "[src] #[rand(100,999)]"
	camera.c_tag = camera.name

	setup_tgui_camera()

/// The open connections (communicating is a relation list, voice_mobs an owned list): fields, so the
/// accessors and the framework's auto-clears (a partner or voice destroyed) re-evaluate the watchdog.
/// The connection watchdog runs while a connection is open (its every() gate, polled: the lists are relations).
/obj/item/communicator/proc/has_connections(datum/act/A) as num
	return length(voice_mobs) || length(communicating)
//This is a pretty terrible way of doing this.

// ITION START: Ayo communicator are better than PDAs /obj/item/communicator
// Proc: AltClick()
// Parameters: None
// Description: Checks if the user is made of silicon and returns if they are. If the user is not made of silicon and can use the communicator,
//              removes the ID from the communicator if it has one, or sends a chat message indicating that the communicator does not have an ID.

/// Old click_alt: eject the loaded ID.
/obj/item/communicator/proc/interaction_alt(datum/act/op/A) as num
	if(id)
		remove_id()
	else
		to_chat(A.actor, span_notice("This Communicator does not have an ID in it."))
	return OP_OK
// Proc: GetAccess()
// Parameters: None
// Description: Returns the access level of the communicator's ID, if it has one. If the communicator does not have an ID, the procedure returns the
//              access level of the object that contains the communicator.
/obj/item/communicator/GetAccess()
	if(id)
		return id.GetAccess()
	else
		return ..()

// Proc: GetID()
// Parameters: None
// Description: Returns the ID object associated with the communicator. If the communicator does not have an ID, the procedure returns null.
/obj/item/communicator/GetID()
	return id

// Proc: remove_id()
// Parameters: None
// Description: If the communicator has an ID, and it is held by a mob, the ID is placed in the mob's hands, a chat message is sent indicating that
//              the ID has been removed, and a sound effect is played. If the ID is not held by a mob, it is moved to the turf where the communicator
//              is located. The "pda-id" overlay goes with it, and the communicator's ID is set to null.
/obj/item/communicator/proc/remove_id() as null
	if (id)
		if (ismob(loc))
			var/mob/M = loc
			M.put_in_hands(id)
			to_chat(M, span_notice("You remove the ID from the [name].")) // usr --> M
			play_sfx(src, SFX_MACHINES_ID_SWIPE, 2)
		else
			id.forceMove(get_turf(src))
		rel_take(src, nameof(id))

// Proc: id_check(mob/user as mob, choice as num)
// Parameters: mob/user - the user who is attempting to check for an ID
//             choice - an integer indicating whether the check is for in-pda use (1) or out-of-pda use (2)
// Description: Checks for an ID in the communicator. If choice is 1 and an ID is present, the ID is removed and the procedure returns 1.
//              If choice is 1 and no ID is present, the user's active hand is checked for an ID card. If an ID card is found and unequipped
//              successfully, it is added to the communicator's inventory and the procedure returns 1. If choice is 2 and the user's active hand
//              contains a valid registered ID card that can be unequipped, the card is moved to the communicator's inventory and replaces the
//              current ID, which is moved to the user's hands. The procedure returns 1. If no ID card can be found or equipped, the procedure
//              returns 0.
/obj/item/communicator/proc/id_check(mob/user as mob, choice as num) as num
	if(choice == 1)
		if (id)
			remove_id()
			return 1
		else
			var/obj/item/I = user.get_active_hand()
			if (istype(I, /obj/item/card/id))
				move_into(src, nameof(src.id), I, user)
			return 1
	else
		var/obj/item/card/I = user.get_active_hand()
		if (istype(I, /obj/item/card/id) && I:registered_name)
			var/obj/old_id = rel_take(src, nameof(src.id))
			if(!move_into(src, nameof(src.id), I, user))
				rel_set(src, nameof(src.id), old_id)
				return 0
			user.put_in_hands(old_id)
			return 1
	return 0

// ITION END

// Proc: register_to_holder()
// Parameters: None
// Description: Tries to register ourselves to the mob that we've presumably spawned in. Not the most amazing way of doing this.
/obj/item/communicator/proc/register_to_holder(datum/act/A) as null
	if(ismob(loc))
		register_device(loc.name)
		initialize_exonet(loc)
	else if(istype(loc, /obj/item/storage))
		var/obj/item/storage/S = loc
		if(ismob(S.loc))
			register_device(S.loc.name)
			initialize_exonet(S.loc)

// Proc: initialize_exonet()
// Parameters: 1 (user - the person the communicator belongs to)
// Description: Sets up the exonet datum, gives the device an address, and then gets a node reference.  Afterwards, populates the device
//				list.
/obj/item/communicator/proc/initialize_exonet(mob/user) as null
	if(!user || !isliving(user))
		return
	if(!exonet)
		rel_set(src, nameof(exonet), new /datum/exonet_protocol(src))
	if(!exonet.address)
		exonet.make_address("communicator-[user.client]-[user.name]")
	if(!node)
		rel_set(src, nameof(node), get_exonet_node())
	populate_known_devices()

// Proc: examine()
// Parameters: 1 (user - the person examining the device)
// Description: Shows all the voice mobs inside the device, and their status.
/obj/item/communicator/examine(mob/user)
	. = ..()

	FOR_REAL_CONTENTS(var/mob/living/voice/voice, src)
		. += span_notice("On the screen, you can see a image feed of [voice].")

		if(voice && voice.key)
			switch(voice.stat)
				if(CONSCIOUS)
					if(!voice.client)
						. += span_warning("[voice] appears to be asleep.") //afk
				if(UNCONSCIOUS)
					. += span_warning("[voice] doesn't appear to be conscious.")
				if(DEAD)
					. += span_deadsay("[voice] appears to have died...") //Hopefully this never has to be used.
		else
			. += span_notice("The device doesn't appear to be transmitting any data.")

// Proc: emp_act(severity, recursive)
// Parameters: None
// Description: Drops all calls when EMPed, so the holder can then get murdered by the antagonist.
/// An EMP drops the call.
/obj/item/communicator/proc/communicator_emp(datum/act/A) as null
	close_connection(reason = "Hardware error de%#_^@%-BZZZZZZZT")

// Proc: add_to_EPv2()
// Parameters: 1 (hex - a single hexadecimal character)
// Description: Called when someone is manually dialing with nanoUI.  Adds colons when appropiate.
/obj/item/communicator/proc/add_to_EPv2(hex as text) as null
	var/length = length(target_address)
	if(length >= 24)
		return
	if(length == 4 || length == 9 || length == 14 || length == 19 || length == 24 || length == 29)
		set_target_address(target_address + (":[hex]"))
		return
	set_target_address(target_address + hex)

// Proc: populate_known_devices()
// Parameters: 1 (user - the person using the device)
// Description: Searches all communicators and ghosts in the world, and adds them to the known_devices list if they are 'visible'.
/obj/item/communicator/proc/populate_known_devices(mob/user) as null
	if(!exonet)
		rel_set(src, nameof(exonet), new /datum/exonet_protocol(src))
	rel_clear(src, nameof(known_devices))
	if(!get_connection_to_tcomms()) //If the network's down, we can't see anything.
		return
	for(var/obj/item/communicator/comm in REGISTRY_MEMBERS(REGISTRY_COMMUNICATORS))
		if(!comm || !comm.exonet || !comm.exonet.address || comm.exonet.address == src.exonet.address) //Don't add addressless devices, and don't add ourselves.
			continue
		rel_add(src, nameof(known_devices), comm)

// Proc: get_connection_to_tcomms()
// Parameters: None
// Description: Simple check to see if the exonet node is active.
/obj/item/communicator/proc/get_connection_to_tcomms() as num
	if(node && node.on && node.allow_external_communicators)
		return can_telecomm(src,node)
	return 0

// Proc: process()
// Parameters: None
// Description: Ticks the update_ticks variable, and checks to see if it needs to disconnect communicators every five ticks..
/obj/item/communicator/proc/communicator_step(datum/act/timer/A) as null
	// The watchdog only guards open connections (declared on has_connections).
	update_ticks++
	// Connection maintenance is the five-tick watchdog, not four of every five
	// ticks. State-changing exonet paths update immediately.
	if(!(update_ticks % 5))
		if(!node)
			rel_set(src, nameof(node), get_exonet_node())
		if(!get_connection_to_tcomms())
			close_connection(reason = "Connection timed out")

// Proc: attackby()
// Parameters: 2 (C - what is used on the communicator. user - the mob that has the communicator)
// Description: When an ID is swiped on the communicator, the communicator reads the job and checks it against the Owner name, if success, the occupation is added.
// ITION: If the ID has already been scanned it is instead inserted into the communicator
/obj/item/communicator/proc/interaction_item(datum/act/op/A) as num
	var/mob/user = A.actor
	var/obj/item/C = A.held
	if(istype(C, /obj/item/card/id))
		var/obj/item/card/id/idcard = C
		if(!idcard.registered_name || !idcard.assignment)
			to_chat(user, span_notice("\The [src] rejects the ID."))
		else if(!owner)
			to_chat(user, span_notice("\The [src] rejects the ID."))
		else if(owner == idcard.registered_name && occupation != idcard.assignment) //CHMPEDIT only edit assigment if different
			set_occupation(idcard.assignment)
			to_chat(user, span_notice(">Occupation updated."))
		// ITION START Communicator ID slotting if we have an ID thats also already scanned
		else if(((is_in_holder(src, user)) && (is_in_holder(C, user))) || (istype(loc, /turf) && in_range(src, user) && (is_in_holder(C, user))) )
			if(id_check(user, 2))
				to_chat(user, span_notice("You put the ID into \the [src]'s slot."))
		// ITION END
		return OP_OK
	return OP_DECLINE

// Proc: attack_self()
// Parameters: 1 (user - the mob that clicked the device in their hand)
// Description: Makes an exonet datum if one does not exist, allocates an address for it, maintains the lists of all devies, clears the alert icon, and
//				finally makes NanoUI appear.
/obj/item/communicator/proc/interaction_self(datum/act/op/A) as num
	var/mob/user = A.actor
	initialize_exonet(user)
	set_alert_called(0)
	tgui_interact(user)
	return OP_OK

// Proc: MouseDrop()
//Same thing PDAs do
/obj/item/communicator/proc/communicator_dropped(datum/act/input/A) as num
	var/mob/M = A.actor
	if(!(src.loc == M) || (src.loc && src.loc.loc == M))
		return
	if(!istype(A.over, /atom/movable/screen))
		return attack_self(M)

/// Old attack_ghost: recreates the known_devices list, so that the ghost looking at the device
/// can see themselves, then falls through to the ghost's default so that the UI appears.
/obj/item/communicator/proc/communicator_observer_use(datum/act/op/A) as num
	populate_known_devices() //Update the devices so ghosts can see the list on NanoUI.
	return OP_DECLINE

/mob/observer/dead
	var/datum/exonet_protocol/exonet = null
	var/list/exonet_messages = list() /* ALLOW(instance_list): d: per-mob exonet_messages, filled at runtime; mobs are few */ //: list(text)

// Proc: make_exonet_address()
// Parameters: None
// Description: Gives ghosts an exonet address based on their key and ghost name, once they are made (setup()).
/mob/observer/dead/proc/make_exonet_address() as null
	if(client)
		exonet.make_address("communicator-[src.client]-[src.client.prefs.read_preference(/datum/preference/name/real_name)]")
	else
		exonet.make_address("communicator-[key]-[src.real_name]")

// Proc: register_device()
// Parameters: 1 (user - the person to use their name for)
// Description: Updates the owner's name and the device's name.
/obj/item/communicator/proc/register_device(new_name as text) as null
	if(!new_name)
		return
	set_owner(new_name)

	name = "[new_name]'s [initial(name)]"
	if(camera)
		camera.name = name
		camera.c_tag = name

// Proc: Destroy()
// Parameters: None
// Description: Deletes all the voice mobs, disconnects all linked communicators, and cuts lists to allow successful qdel()
// ITION: Remvovess any slotted in IDs before deleting

// its ID drops out, connected voices time out and its calls close.
/obj/item/communicator/on_destroy(force as num)
	// Voice mobs are told the line dropped before they go; a policy can't send that.
	for(var/mob/living/voice/voice in contents.Copy()) // ALLOW(decl): per-item message and deletion, not a drop
		own_take_member(src, nameof(voice_mobs), voice)
		to_chat(voice, span_danger("[icon2html(src, voice.client)] Connection timed out with remote host."), type = MESSAGE_TYPE_WARNING)
		destroyed(voice)
	close_connection(reason = "Connection timed out")
	..()

// Proc: appearance_comm_suffix()
// Parameters: None
// Description: The state suffix of the communicator's video call
/obj/item/communicator/proc/appearance_comm_suffix() as text
	if(video_source)
		return "-video"
	if(length(voice_mobs) || length(communicating))
		return "-active"
	if(alert_called)
		return "-called"
	return ""


/// The look (the draw sweep: from its template).
/obj/item/communicator/draw(datum/look/look)
	..()
	look.state("[initial(icon_state)][appearance_comm_suffix()]")
	look.overlay("pda-id", when = !isnull(id))

// A camera preset for spawning in the communicator
/obj/machinery/camera/communicator
	network = list(NETWORK_COMMUNICATORS)

/// Declared setup: prepare communicator huds, after its parents initialize.
/obj/machinery/camera/communicator/proc/prepare_communicator_huds() as null
	rel_add(src, nameof(client_huds), GLOB.global_hud.whitense)
	for(var/atom/movable/screen/mask as anything in GLOB.global_hud.darkMask)
		rel_add(src, nameof(client_huds), mask)

//It's the 26th century. We should have smart watches by now.
/obj/item/communicator/watch
	name = "communicator watch"
	desc = "A personal device used to enable long range dialog between two people, utilizing existing telecommunications infrastructure to allow \
	communications across different stations, planets, or even star systems. You can wear this one on your wrist!"
	icon = 'icons/obj/device.dmi'
	icon_state = "commwatch"

CAPABILITIES(/obj/item/communicator/watch)
	configure(item_worn(slots = SLOT_GLOVES | SLOT_ID | SLOT_BELT))


#undef HOMETAB
#undef PHONTAB
#undef CONTTAB
#undef MESSTAB
#undef NEWSTAB
#undef NOTETAB
#undef WTHRTAB
#undef MANITAB
#undef SETTTAB

CAPABILITIES(/obj/machinery/camera/communicator)
	setup(PROC_REF(prepare_communicator_huds))
