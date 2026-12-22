/obj/item/rig_module/mounted

	name = "mounted laser cannon"
	desc = "A shoulder-mounted battery-powered laser cannon mount."
	selectable = 1
	usable = 1
	module_cooldown = 0
	icon_state = "lcannon"

	engage_string = "Configure"

	interface_name = "mounted laser cannon"
	interface_desc = "A shoulder-mounted cell-powered laser cannon."

	var/gun_type = /obj/item/gun/energy/lasercannon/mounted //: path
	var/obj/item/gun/gun

CAPABILITIES(/obj/item/rig_module/mounted)
	owns_one(nameof(gun), starts = nameof(gun_type), starts_set = list("mounted_gun" = TRUE))

/obj/item/rig_module/mounted/engage(atom/target, notify_ai as num, mob/user)

	if(!..())
		return 0

	if(!target)
		gun.attack_self(holder.wearer())
		return

	gun.Fire(target,holder.wearer())
	return 1

/obj/item/rig_module/mounted/egun

	name = "mounted energy gun"
	desc = "A forearm-mounted energy projector."
	icon_state = "egun"

	interface_name = "mounted energy gun"
	interface_desc = "A forearm-mounted suit-powered energy gun."

	gun_type = /obj/item/gun/energy/gun/mounted

/obj/item/rig_module/mounted/taser

	name = "mounted taser"
	desc = "A palm-mounted nonlethal energy projector."
	icon_state = "taser"

	usable = 0

	suit_overlay_active = "mounted-taser"
	suit_overlay_inactive = "mounted-taser"

	interface_name = "mounted taser"
	interface_desc = "A shoulder-mounted cell-powered taser."

	gun_type = /obj/item/gun/energy/taser/mounted

/obj/item/rig_module/mounted/energy_blade

	name = "energy blade projector"
	desc = "A powerful cutting beam projector."
	icon_state = "eblade"

	activate_string = "Project Blade"
	deactivate_string = "Cancel Blade"

	interface_name = "spider fang blade"
	interface_desc = "A lethal energy projector that can shape a blade projected from the hand of the wearer or launch radioactive darts."

	usable = 0
	selectable = 1
	toggleable = 1
	use_power_cost = 50
	active_power_cost = 10
	passive_power_cost = 0

	gun_type = /obj/item/gun/energy/crossbow/ninja

/obj/item/rig_module/mounted/energy_blade/module_tick()

	if(holder && holder.wearer())
		if(!(locate_in_list(holder.wearer(), /obj/item/melee/energy/blade)))
			deactivate()
			return 0

	return ..()

/obj/item/rig_module/mounted/energy_blade/activate(skip_engage = 0 as num, mob/user)

	..()

	var/mob/living/M = holder.wearer()

	if(M.get_equipped_item(SLOT_ID_HAND_L) && M.get_equipped_item(SLOT_ID_HAND_R))
		to_chat(M, span_danger("Your hands are full."), type = MESSAGE_TYPE_WARNING)
		deactivate(FALSE, user)
		return

	var/obj/item/melee/energy/blade/blade = new(M)
	rel_set(blade, nameof(blade.creator), M)
	M.put_in_hands(blade)

/obj/item/rig_module/mounted/energy_blade/deactivate(forced = FALSE as num, mob/user)

	..()

	var/mob/living/M = holder.wearer()

	if(!M)
		return

	for(var/obj/item/melee/energy/blade/blade in contents_of(M))
		consume(blade, M)

/obj/item/rig_module/mounted/mop

	name = "mop projector"
	desc = "A powerful mop projector."
	icon_state = "generic"

	activate_string = "Project Mop"
	deactivate_string = "Cancel Mop"

	interface_name = "mop projector"
	interface_desc = "A mop that can be deployed from the hand of the wearer."

	usable = 1
	selectable = 1
	toggleable = 1
	use_power_cost = 5
	active_power_cost = 0
	passive_power_cost = 0

	gun_type = /obj/item/gun/energy/temperature/mounted

/obj/item/rig_module/mounted/mop/module_tick()

	if(holder && holder.wearer())
		if(!(locate_in_list(holder.wearer(), /obj/item/mop_deploy)))
			deactivate()
			return 0

	return ..()

/obj/item/rig_module/mounted/mop/activate(skip_engage = 0 as num, mob/user)

	..()

	var/mob/living/M = holder.wearer()

	if(M.get_equipped_item(SLOT_ID_HAND_L) && M.get_equipped_item(SLOT_ID_HAND_R))
		to_chat(M, span_danger("Your hands are full."), type = MESSAGE_TYPE_WARNING)
		deactivate(FALSE, user)
		return

	var/obj/item/mop_deploy/blade = new(M)
	rel_set(blade, nameof(blade.creator), M)
	M.put_in_hands(blade)

/obj/item/rig_module/mounted/mop/deactivate(forced = FALSE as num, mob/user)

	..()

	var/mob/living/M = holder.wearer()

	if(!M)
		return

	for(var/obj/item/mop_deploy/blade in contents_of(M))
		consume(blade, M)


/obj/item/rig_module/mounted/sizegun
	icon = 'icons/obj/rig_modules_vr.dmi'
	icon_state = "sizegun"
	name = "mounted size gun"
	desc = "A size gun to be mounted on a rig suit. Features interface-based target size adjustment for hands-free size-altering shenanigans."

	engage_string = "Select Size"

	interface_name = "mounted sizegun"
	interface_desc = "A wrist-mounted, hardsuit cell-powered, size gun. Features interface-based target size adjustment for hands-free size-altering shenanigans."

	gun_type = /obj/item/gun/energy/sizegun/mounted


/obj/item/rig_module/mounted/phase
	name = "mounted phase rifle"
	desc = "A forearm-mounted phase rifle."
	icon_state = "taser"
	usable = 0
	interface_name = "mounted phase rifle"
	interface_desc = "A forearm-mounted suit-powered phase rifle."
	gun_type = /obj/item/gun/energy/locked/phasegun/rifle/unlocked/mounted

