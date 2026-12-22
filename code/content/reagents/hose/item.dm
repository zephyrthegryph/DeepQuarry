/obj/item/stack/hose/get_mechanics_info(list/additional_information /*: list(text) */)
	return ..(list("Neutral sockets can link to all socket types; Input and Output sockets link to anything but their own type.", \
		span_warning("The hose does not stretch: the two ends disconnect if moved further apart than they were when connected.")) + additional_information)

/obj/item/stack/hose
	name = "plastic tubing"
	singular_name = "plastic tube"
	desc = "A plastic tube for moving reagents to and fro. Stretching it too far will cause it to disconnect."

	icon = 'icons/obj/machines/reagent.dmi'
	icon_state = "hose"
	amount = 1
	max_amount = HOSE_MAX_DISTANCE
	w_class = ITEMSIZE_SMALL
	no_variants = TRUE
	stacktype = /obj/item/stack/hose

	/// The connector the loose end is fixed to: a relation view.
	var/datum/hose_connector/remembered = null

/obj/item/stack/hose/item_ctrl_click(mob/user)
	if(remembered)
		to_chat(user, span_notice("You wind \the [src] back up."))
		rel_clear(src, nameof(remembered))
	return

/// The sockets of `target` this hose could connect to: the free ones, and when one end is fixed, the ones of another direction.
/obj/item/stack/hose/proc/hose_available_sockets(atom/target) as /list /*returns: list(text = /datum/hose_connector)*/
	var/datum/hose_connector/REMB = remembered
	var/list/available_sockets = list()
	var/atom/movable/target_movable = target
	var/list/target_connectors /*: list(/datum/hose_connector) */ = istype(target_movable) ? target_movable.get_hose_connectors() : list()
	for(var/datum/hose_connector/HC as anything in target_connectors)
		if(!HC.get_hose())
			if(REMB)
				if(HC.get_flow_direction() == HOSE_NEUTRAL || HC.get_flow_direction() != REMB.get_flow_direction())
					available_sockets[HC.get_id()] = HC
			else
				available_sockets[HC.get_id()] = HC
	return available_sockets

/// The question of which socket of a target the hose goes to: the target.
/datum/prompt/choice/hose_socket
	timeout = 0
	var/atom/target

CAPABILITIES(/datum/prompt/choice/hose_socket)
	ref_one(nameof(target), /atom)

/datum/prompt/choice/hose_socket/prepare(datum/act/A)
	..()
	var/atom/captured_target = target
	rel_clear(src, nameof(target))
	rel_set(src, nameof(target), captured_target)

/// The socket was chosen (what afterattack did after its question). The question ends the wait whatever the answer was.
/obj/item/stack/hose/proc/socket_chosen(datum/act/request/A) as null
	set_in_use(FALSE)
	var/datum/prompt/choice/hose_socket/asked = A.answer
	if(!asked)
		return
	var/mob/living/user = asked.answerer
	var/atom/target = asked.target
	var/choice = asked.value
	var/datum/hose_connector/REMB = remembered
	var/list/available_sockets = hose_available_sockets(target)
	if(choice && user.Adjacent(target))
		var/datum/hose_connector/CC = available_sockets[choice]
		if(!CC)
			return
		if(REMB)
			if(REMB.get_carrier() == CC.get_carrier())
				to_chat(user, span_notice("Connecting \the [REMB.get_carrier()] to itself seems like a bad idea. You wind \the [src] back up."))
				rel_clear(src, nameof(remembered)) // Unintuitive if it does not reset state

			else if(REMB.valid_connection(CC))
				var/distancetonode = exterior_dist(REMB.get_carrier(), CC.get_carrier())
				if(distancetonode > HOSE_MAX_DISTANCE)
					to_chat(user, span_notice("\The [src] would probably burst if it were this long. You wind \the [src] back up."))
					rel_clear(src, nameof(remembered)) // Unintuitive if it does not reset state

				else if(distancetonode <= amount)
					REMB.setup_hoses(CC,distancetonode,user,src)
					rel_clear(src, nameof(remembered))

				else
					to_chat(user, span_notice("You do not have enough tubing to connect the sockets. You wind \the [src] back up."))
					rel_clear(src, nameof(remembered)) // Unintuitive if it does not reset state

		else
			rel_set(src, nameof(remembered), CC)
			to_chat(user, span_notice("You connect one end of tubing to \the [CC]."))

/obj/item/stack/hose/afterattack(atom/target, mob/living/user, proximity as num, params as text)
	if(!proximity)
		return
	if(in_use)
		to_chat(user, span_danger("You must choose which connector this hose will connect to before you can attach the hose to something else."), type = MESSAGE_TYPE_WARNING)
		return

	var/datum/hose_connector/REMB = remembered
	var/list/available_sockets = hose_available_sockets(target)

	if(LAZYLEN(available_sockets))
		if(available_sockets.len == 1)
			var/key = available_sockets[1]
			var/datum/hose_connector/AC = available_sockets[key]
			if(REMB && REMB.get_carrier() == AC.get_carrier())
				to_chat(user, span_notice("Connecting \the [REMB.get_carrier()] to itself seems like a bad idea. You wind \the [src] back up."))
				rel_clear(src, nameof(remembered)) // Unintuitive if it does not reset state

			else if(REMB && REMB.valid_connection(AC))
				var/distancetonode = exterior_dist(REMB.get_carrier(),AC.get_carrier())
				if(distancetonode > HOSE_MAX_DISTANCE)
					to_chat(user, span_notice("\The [src] would probably burst if it were this long. You wind \the [src] back up."))
					rel_clear(src, nameof(remembered)) // Unintuitive if it does not reset state

				else if(distancetonode <= amount)
					REMB.setup_hoses(AC,distancetonode,user,src)
					rel_clear(src, nameof(remembered))

				else
					to_chat(user, span_notice("You do not have enough tubing to connect the sockets. You wind \the [src] back up."))
					rel_clear(src, nameof(remembered)) // Unintuitive if it does not reset state

			else
				rel_set(src, nameof(remembered), AC)
				to_chat(user, span_notice("You connect one end of tubing to \the [AC]."))

		else
			set_in_use(TRUE) // Prevent opening a million uis
			open_request(src, /datum/prompt/choice/hose_socket, PROC_REF(socket_chosen), answerer = user, question = "Select a target hose connector.", title = "Socket Selection", choices = available_sockets, timeout = 0, target = target)

		return

	else
		if(remembered)
			to_chat(user, span_notice("There are no available connectors on \the [target]. You wind \the [src] back up."))
		rel_clear(src, nameof(remembered)) // Unintuitive if it does not reset state
		..()

CAPABILITIES(/obj/item/stack/hose)
	ref_one(nameof(remembered))
