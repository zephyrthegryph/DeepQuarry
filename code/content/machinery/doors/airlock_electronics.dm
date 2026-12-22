MATERIAL_MIX(/obj/item/airlock_electronics, list(MAT_STEEL = 50,MAT_GLASS = 50))
/obj/item/airlock_electronics
	name = "airlock electronics"
	icon = 'icons/obj/doors/door_assembly.dmi'
	icon_state = "door_electronics"
	w_class = ITEMSIZE_SMALL //It should be tiny! -Agouri


	req_one_access = list(ACCESS_ENGINE, ACCESS_TALON_ENGINEER) // Access to unlock the device, ignored if emagged // Add talon
	var/static/list/apply_any_access = list(ACCESS_ENGINE) /* Can apply any access, not just their own */ //: list(num)

	var/secure = 0 as num //if set, then wires will be randomized and bolts will drop if the door is broken
	var/list/conf_access = null //: list(num)
	var/one_access = 0 as num|null //if set to 1, door would receive req_one_access instead of req_access
	var/last_configurator = null as text|null
	var/locked = 1 as num
	var/emagged = 0 as num


MSG_DEF_SELF(airlock_electronics/hardened, "You don't appear to be able to bypass this hardened device!")
MSG_DEF_SELF(airlock_electronics/logged_out, "It is locked: log in first.")
MSG_DEF_SELF(airlock_electronics/cant_use, "You can't use that right now.")
MSG_DEF(airlock_electronics/emagged, "You remove the access restrictions on %T%!", "")

// The device is its own window: held and used on itself it opens the programming interface; its buttons are ops.

CAPABILITIES(/obj/item/airlock_electronics)
	interface("AirlockElectronics", title = "Airlock Electronics", input = in_hand())
	ui_shape(locked = bool(), one_access = bool(), last_configurator = schema_text(), all_selected = bool(), accesses = list_of(row(id = int(), name = schema_text(), selected = bool())))
	emag(list(needs(req(PROC_REF(not_hardened))), then(PROC_REF(emag_effect))), say = MSG(airlock_electronics/emagged))
	op("login", ui_act("login"), then(PROC_REF(ui_login)))
	op("logout", ui_act("logout"), needs(req(PROC_REF(logged_in))), then(PROC_REF(ui_logout)))
	op("one_access", ui_act("one_access"), needs(req(PROC_REF(logged_in))), then(PROC_REF(ui_one_access)))
	op("access_all", ui_act("access_all"), needs(req(PROC_REF(logged_in))), then(PROC_REF(ui_access_all)))
	op("access", ui_act("access", arg("access", int(0, 999))), needs(req(PROC_REF(logged_in))), then(PROC_REF(ui_access)))
	extend(TAG_UI, needs(req(PROC_REF(ui_user_ok)), any_of(req_actor_kind(/mob/living/carbon/human, because = MSG(airlock_electronics/cant_use)), req_actor_kind(/mob/living/silicon, because = MSG(airlock_electronics/cant_use)))))
	extend("ui_open", when(any_of(req_actor_kind(/mob/living/carbon/human), req_actor_kind(/mob/living/silicon/robot))))

/obj/item/airlock_electronics/proc/ui_user_ok(datum/act/op/A) /*returns: path*/
	var/mob/user = A.actor
	return (!user.stat && !user.restrained()) ? null : MSG(airlock_electronics/cant_use)

/obj/item/airlock_electronics/proc/logged_in(datum/act/A) /*returns: path*/
	return (!locked) ? null : MSG(airlock_electronics/logged_out)

/obj/item/airlock_electronics/proc/not_hardened(datum/act/A) /*returns: path*/
	return (!secure) ? null : MSG(airlock_electronics/hardened)

/// A cryptographic sequencer removes the access restrictions (a hardened device cannot be bypassed).
/obj/item/airlock_electronics/proc/emag_effect(datum/act/op/A) as num
	emagged = 1
	return OP_OK

/// The computed part of the window data.
/obj/item/airlock_electronics/ui_data(datum/act/eval/A)
	var/mob/user = A.actor
	var/list/data = list()
	data["locked"] = !!locked
	data["one_access"] = !!one_access
	data["last_configurator"] = last_configurator || ""
	data["all_selected"] = isnull(conf_access)
	var/list/access_list = list()
	var/list/avail = get_available_accesses(user)
	for(var/acc in avail)
		access_list += list(list(
			"id" = acc,
			"name" = SSaccess.get_access_desc(acc),
			"selected" = !!(conf_access && (acc in conf_access)),
		))
	data["accesses"] = access_list
	return data

/obj/item/airlock_electronics/proc/ui_login(datum/act/op/A) as num
	var/mob/user = A.actor
	if(emagged || (A.authority & AUTH_REMOTE_ACCESS))
		set_locked(0)
		set_last_configurator(user.name)
	else if(isliving(user))
		var/obj/item/card/id/id
		if(ishuman(user))
			var/mob/living/carbon/human/H = user
			id = H.get_idcard()
			if(id && check_access(id))
				set_locked(0)
				set_last_configurator(id.registered_name)
		if(locked)
			var/obj/item/I = user.get_active_hand()
			id = I?.GetID()
			if(id && check_access(id))
				set_locked(0)
				set_last_configurator(id.registered_name)
	return OP_OK

/obj/item/airlock_electronics/proc/ui_logout(datum/act/op/A) as num
	set_locked(1)
	return OP_OK

/obj/item/airlock_electronics/proc/ui_one_access(datum/act/op/A) as num
	set_one_access(!one_access)
	return OP_OK

/obj/item/airlock_electronics/proc/ui_access_all(datum/act/op/A) as num
	// Clears all access requirements; only allow users who may program any access.
	var/list/available = get_available_accesses(A.actor)
	if(length(available) && length(available) >= length(SSaccess.get_all_station_access()))
		set_conf_access(null)
	return OP_OK

/obj/item/airlock_electronics/proc/ui_access(datum/act/op/A, access as num) as num
	// Re-validate the client-supplied access against what this user may actually program.
	if(access in get_available_accesses(A.actor))
		toggle_access(access)
	return OP_OK

/obj/item/airlock_electronics/proc/toggle_access(req) as null
	// Copy: conf_access may be a door's interned access list (intern_access_lists()).
	var/list/access = conf_access ? conf_access.Copy() : list()

	if (!(req in access))
		access += req
	else
		access -= req
		if (!access.len)
			access = null
	set_conf_access(access)

/obj/item/airlock_electronics/proc/get_available_accesses(mob/user) as /list /*returns: list(num)*/
	var/obj/item/card/id/id = user?.airlock_programming_card()

	// Nothing
	if(!id || !id.GetAccess())
		return list()

	// Has engineer access, can put any access
	else if(has_access(null, apply_any_access, id.GetAccess()))
		return SSaccess.get_all_station_access()

	// Not an engineer, can only pick your own accesses to program
	else
		return id.GetAccess()

/obj/item/airlock_electronics/secure
	name = "secure airlock electronics"
	desc = "designed to be somewhat more resistant to hacking than standard electronics."
	secure = 1
