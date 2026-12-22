/obj/item/gun/energy
	name = "energy gun"
	desc = "A basic energy-based gun."
	icon_state = "energy"
	fire_sound_text = "laser blast"

	var/obj/item/cell/power_supply //What type of power cell this uses
	var/charge_cost = 240 as num //How much energy is needed to fire.

	var/accept_cell_type = /obj/item/cell/device //: path
	var/cell_type = /obj/item/cell/device/weapon //: path /obj/item/cell|null
	projectile_type = /obj/item/projectile/beam/practice

	var/modifystate as text|null
	var/charge_meter = 1 as num	//if set, the icon state will be chosen based on the current charge

	reload_time = 5		//Energy weapons are slower to reload than ballistics by default, but this is no change from current values

	//self-recharge
	var/use_external_power = 0 as num //if set, the weapon will look for an external power source to draw from, otherwise it recharges magically
	var/use_organic_power = 0 as num // If set, the weapon will draw from nutrition or blood.
	var/recharge_time = 4 as num
	var/charge_tick = 0 as num
	var/charge_delay = 75 as num	//delay between firing and charging
	/// Self-recharge is held off until charge_delay after the last shot.
	COOLDOWN_DECLARE(recharge_cooldown)
	var/shot_counter = TRUE as num // does this gun tell you how many shots it has?

	var/battery_lock = 0 as num	//If set, weapon cannot switch batteries
	var/random_start_ammo = FALSE as num	//if TRUE, the weapon will spawn with randomly-determined ammo

//if set, the weapon will recharge itself
/obj/item/gun/energy/var/self_recharge = 0 as num
/// TRUE while a self-recharging gun may be below full: firing raises it, a step that finds the cell full drops it.
/obj/item/gun/energy/var/tmp/recharge_due = TRUE as num

/obj/item/gun/energy/proc/gun_energy_setup() as null
	//random starting power! gives us a random number of shots in the battery between 0 and the max possible
	if(random_start_ammo && cell_type)
		power_supply.set_charge(charge_cost*rand(0,power_supply.maxcharge/charge_cost))

/// The gun starts with its own spatial cell; this view never owns a borrowed generator cell.
/obj/item/gun/energy/proc/start_power_supply(current /*: /datum|path|null */, mapload as num) /*returns: path*/
	return self_recharge ? /obj/item/cell/device/weapon : cell_type

/obj/item/gun/energy/get_cell()
	return power_supply

/// Self-recharge: full, it parks; firing wakes it after a discharge.
/obj/item/gun/energy/proc/energy_gun_recharge_step(datum/act/timer/A) as null
	if(self_recharge) //Every [recharge_time] ticks, recharge a shot for the battery
		if(COOLDOWN_FINISHED(src, recharge_cooldown))	//Doesn't work if you've fired recently
			if(!power_supply || power_supply.charge >= power_supply.maxcharge)
				set_recharge_due(FALSE)
				return

			charge_tick++
			if(charge_tick < recharge_time) return
			charge_tick = 0

			var/rechargeamt = power_supply.maxcharge*0.2

			if(use_external_power)
				var/obj/item/cell/external = get_external_power_supply()
				if(!external || !external.use(rechargeamt)) //Take power from the borg...
					return

			if(use_organic_power)
				var/mob/living/carbon/human/H
				if(ishuman(loc))
					H = loc

				if(istype(loc, /obj/item/organ))
					var/obj/item/organ/O = loc
					if(O.owner)
						H = O.owner

				if(istype(H))
					var/start_nutrition = nutrition_of(H)
					var/end_nutrition = 0

					H.adjust_nutrition(-rechargeamt / 15)

					end_nutrition = nutrition_of(H)

					var/deficit = (rechargeamt / 15) - (start_nutrition - max(0, end_nutrition))
					if(deficit > 0)
						// The shortfall is drawn from the host. Biology decides the cost:
						// the power fault only lands on synthetic parts, and bloodless
						// bodies lose no blood.
						H.injure(INJURY_ELECTRIC, deficit, BP_TORSO, src, affliction = /datum/affliction/synthetic/power_fault, flags = INJURE_SILENT)
						H.remove_blood(H.blood_share(deficit))

			power_supply.give(rechargeamt) //... to recharge 1/5th the battery
			var/mob/living/M = loc // TGMC Ammo HUD
			if(istype(M)) // TGMC Ammo HUD
				M.hud_used?.update_ammo_hud(M, src) // TGMC Ammo HUD
		else
			charge_tick = 0

/obj/item/gun/energy/consume_next_projectile()
	if(!power_supply) return null
	if(!ispath(projectile_type)) return null
	var/output_envelope = power_supply.material_output_envelope(charge_cost)
	var/enhanced_cost = charge_cost * output_envelope
	if(!power_supply.checked_use(enhanced_cost)) return null
	power_supply.material_record_enhanced_output(charge_cost, output_envelope)
	// Charge was drawn: wake the recharge.
	set_recharge_due(TRUE)
	var/mob/living/M = loc // TGMC Ammo HUD
	if(istype(M)) // TGMC Ammo HUD
		M?.hud_used?.update_ammo_hud(M, src)
	var/obj/item/projectile/projectile = new projectile_type(src)
	if(output_envelope > 1)
		projectile.damage *= output_envelope
		projectile.set_armor_penetration(combat_of(projectile).armor_penetration + (round((output_envelope - 1) * 20)))
		projectile.set_color("#88ddff")
	return projectile

MSG_DEF_SELF(energy_gun/no_port, span_notice("%T% does not have a battery port."))
MSG_DEF_SELF(energy_gun/unfitted, span_notice("This cell is not fitted for %T%."))
MSG_DEF_SELF(energy_gun/has_cell, span_notice("%T% already has a power cell."))
MSG_DEF(energy_gun/cell_loading, span_notice("You start to insert %I% into %T%."), "%U% is reloading %T%.")
MSG_DEF(energy_gun/cell_loaded, span_notice("You insert %I% into %T%."), "%U% inserts %I% into %T%.")

/// Whether the cell is the kind this gun takes.
/obj/item/gun/energy/proc/cell_fits(obj/item/cell/P) as num
	return istype(P, accept_cell_type)

/// Refuses a cell the gun cannot take (no port, wrong kind, one already fitted) before the wait begins.
/obj/item/gun/energy/proc/cell_load_started(datum/act/op/A) /*returns: path*/
	var/obj/item/cell/P = A.held
	if(self_recharge || battery_lock)
		return MSG(energy_gun/no_port)
	if(!cell_fits(P))
		return MSG(energy_gun/unfitted)
	if(power_supply)
		return MSG(energy_gun/has_cell)

/obj/item/gun/energy/proc/cell_load_time(datum/act/op/A) as num
	var/obj/item/cell/P = A.held
	return reload_time * P.w_class

/obj/item/gun/energy/proc/cell_load_done(datum/act/op/A) as null
	var/mob/user = A.actor
	var/obj/item/cell/P = A.held
	if(power_supply)
		return
	user.remove_from_mob(P)
	rel_set(src, nameof(power_supply), P)
	P.forceMove(src)
	act_message_t(user, src, /datum/msg/energy_gun/cell_loaded, P)
	play_sfx(src, SFX_WEAPONS_FLIPBLADE)
	user.hud_used?.update_ammo_hud(user, src) // TGMC Ammo HUD

/obj/item/gun/energy/proc/unload_ammo(mob/user) as null
	if(self_recharge || battery_lock)
		to_chat(user, span_notice("[src] does not have a battery port."))
		return
	if(power_supply)
		user.put_in_hands(power_supply)
		act_message(user, src, MSG_SELF(span_notice("You remove [power_supply] from %T%.")), MSG_OTHERS("%U% removes [power_supply] from %T%."))
		rel_clear(src, nameof(power_supply))
		play_sfx(src, SFX_WEAPONS_EMPTY)
		user.hud_used?.update_ammo_hud(user, src) // TGMC Ammo HUD
	else
		to_chat(user, span_notice("[src] does not have a power cell."))

// power_supply names the cell in the gun's contents (the contents own it and it goes with the gun), or, for
// the shield generator's gun, the generator's cell: a relation view across the hierarchy.
CAPABILITIES(/obj/item/gun/energy)
	ref_one(nameof(power_supply), starts = PROC_REF(start_power_supply))
	setup(PROC_REF(gun_energy_setup))
	every(2 SECONDS, then(PROC_REF(energy_gun_recharge_step)), when = all_of(nameof(self_recharge), nameof(recharge_due)))
	op("interaction_hand", hand(), then(PROC_REF(interaction_hand)))
	op("load_cell", item(/obj/item/cell), priority(OP_PRIORITY_PART), label("Insert cell"), starts(PROC_REF(cell_load_started)), begins(MSG(energy_gun/cell_loading)), wait(PROC_REF(cell_load_time)), then(PROC_REF(cell_load_done)))

/// Old attack_hand.
/obj/item/gun/energy/proc/interaction_hand(datum/act/op/A) as num
	var/mob/user = A.actor
	if(user.get_inactive_hand() == src)
		unload_ammo(user)
	else
		return OP_DECLINE
	return TRUE

/obj/item/gun/energy/proc/get_external_power_supply() as /obj/item/cell
	if(isrobot(src.loc))
		var/mob/living/silicon/robot/R = src.loc
		return R.cell
	if(istype(src.loc, /obj/item/rig_module))
		var/obj/item/rig_module/module = src.loc
		if(module.holder && module.holder.wearer())
			var/mob/living/carbon/human/H = module.holder.wearer()
			if(istype(H) && H.get_rig())
				var/obj/item/rig/suit = H.get_rig()
				if(istype(suit))
					return suit.cell
	return null

/obj/item/gun/energy/examine(mob/user)
	. = ..()
	if(shot_counter)
		if(power_supply)
			if(charge_cost)
				var/shots_remaining = round(power_supply.charge / max(1, charge_cost))	// Paranoia
				. += "Has [shots_remaining] shot\s remaining."
			else
				. += "Has infinite shots remaining."
		else
			. += "Does not have a power cell."

/// The look: the charge meter state, over what the capabilities and the gun base drew.
/obj/item/gun/energy/draw(datum/look/look)
	..()
	look.watch(power_supply) // a view, not a child: its charge changes redraw the gun
	draw_charge_state(look)

/// The base name of the gun's charge states ("laser" for laser100): the fire mode's state, else the icon's own.
/obj/item/gun/energy/proc/charge_state_name() /*returns: text|list(text)*/
	return modifystate ? modifystate : initial(icon_state)

/// The charge meter state (a quarter step of the cell, at least a quarter while a shot is left), or the open state without a cell.
/// A gun that draws its charge as overlays instead overrides this.
/obj/item/gun/energy/proc/draw_charge_state(datum/look/look) as null
	var/base = charge_state_name()
	if(!power_supply)
		look.state("[base]_open")
	else if(charge_meter)
		var/ratio = power_supply.maxcharge > 0 ? power_supply.charge / power_supply.maxcharge : 0
		//make sure that rounding down will not give us the empty state even if we have charge for a shot left.
		if(power_supply.charge < charge_cost)
			ratio = 0
		else
			ratio = max(round(ratio, 0.25) * 100, 25)
		look.state("[base][ratio]")
	else
		look.state(base)

/obj/item/gun/energy/proc/start_recharge() as null
	if(power_supply == null)
		rel_set(src, nameof(power_supply), new /obj/item/cell/device/weapon(src))
	set_self_recharge(1)

/obj/item/gun/energy/get_description_interaction(mob/viewer)
	var/list/results = list()

	if(!battery_lock && !self_recharge)
		if(power_supply)
			results += "[desc_panel_image("offhand", viewer)]to remove the weapon cell."
		else
			results += "[desc_panel_image("weapon cell", viewer)]to add a new weapon cell."

	results += ..(viewer)

	return results

// TGMC AMMO HUD
/obj/item/gun/energy/has_ammo_counter()
	return TRUE

/obj/item/gun/energy/get_ammo_type()
	if(!projectile_type)
		return list("unknown", "unknown")
	else
		var/obj/item/projectile/P /*: path /obj/item/projectile */ = projectile_type
		return list(initial(P.hud_state), initial(P.hud_state_empty))

/obj/item/gun/energy/get_ammo_count()
	if(!power_supply)
		return 0
	else
		return FLOOR(power_supply.charge / max(charge_cost, 1), 1)


/obj/item/gun/energy/note_shot()
	..()
	COOLDOWN_START(src, recharge_cooldown, charge_delay)
