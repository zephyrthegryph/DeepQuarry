//backpack item
/obj/item/medigun_backpack
	name = "protoype bluespace medigun backpack"
	desc = "Contains a bluespace medigun, this portable unit digitizes and stores chems and battery power used by the attached gun."
	icon = 'icons/obj/borkmedigun.dmi'
	icon_override = 'icons/obj/borkmedigun.dmi'
	icon_state = "mg-backpack"
	item_state = "mg-backpack-onmob"
	w_class = ITEMSIZE_HUGE

	var/medigun_path = /obj/item/bork_medigun/linked //: path
	var/obj/item/cell/bcell
	/// The type bcell starts as (owns_one(starts = nameof(bcell_type))).
	var/bcell_type = /obj/item/cell //: path /obj/item/cell|null
	var/obj/item/cell/ccell = null
	var/obj/item/stock_parts/matter_bin/sbin
	/// The type sbin starts as (owns_one(starts = nameof(sbin_type))).
	var/sbin_type = /obj/item/stock_parts/matter_bin //: path /obj/item/stock_parts/matter_bin|null
	var/obj/item/stock_parts/scanning_module/smodule
	/// The type smodule starts as (owns_one(starts = nameof(smodule_type))).
	var/smodule_type = /obj/item/stock_parts/scanning_module //: path /obj/item/stock_parts/scanning_module|null
	var/obj/item/stock_parts/manipulator/smanipulator
	/// The type smanipulator starts as (owns_one(starts = nameof(smanipulator_type))).
	var/smanipulator_type = /obj/item/stock_parts/manipulator //: path /obj/item/stock_parts/manipulator|null
	var/obj/item/stock_parts/capacitor/scapacitor
	/// The type scapacitor starts as (owns_one(starts = nameof(scapacitor_type))).
	var/scapacitor_type = /obj/item/stock_parts/capacitor //: path /obj/item/stock_parts/capacitor|null
	var/obj/item/stock_parts/micro_laser/slaser
	/// The type slaser starts as (owns_one(starts = nameof(slaser_type))).
	var/slaser_type = /obj/item/stock_parts/micro_laser //: path /obj/item/stock_parts/micro_laser|null
	var/charging = FALSE as num
	var/brutecharge = 0 as num
	var/toxcharge = 0 as num
	var/burncharge = 0 as num
	var/brutevol = 0 as num
	var/toxvol = 0 as num
	var/burnvol = 0 as num
	var/chemcap = 60 as num
	var/tankmax = 30 as num
	var/maintenance = FALSE as num
	var/smaniptier = 1 as num
	var/sbintier = 1 as num
	var/gridstatus = 0 as num
	var/chargecap = 1000 as num


CAPABILITIES(/obj/item/medigun_backpack)
	setup(PROC_REF(tether_medigun))
	configure(movable_motion(unacidable = TRUE))
	configure(item_handling(preserve = TRUE))
	configure(item_worn(slots = SLOT_BACK))
	configure(item_thrown(force = 6))
	configure(item_combat(force = 5))
	setup(PROC_REF(link_medigun))
	// Recharges its tanks and cell every 2 s while its manipulator, capacitor and matter bin are all fitted.
	every(2 SECONDS, then(PROC_REF(medigun_backpack_step)), when = all_of(nameof(smanipulator), nameof(scapacitor), nameof(sbin)))
	owns_one(nameof(scapacitor), /obj/item/stock_parts/capacitor, starts = nameof(scapacitor_type))
	owns_one(nameof(slaser), /obj/item/stock_parts/micro_laser, starts = nameof(slaser_type))
	owns_one(nameof(smanipulator), /obj/item/stock_parts/manipulator, starts = nameof(smanipulator_type))
	owns_one(nameof(smodule), /obj/item/stock_parts/scanning_module, starts = nameof(smodule_type))
	owns_one(nameof(bcell), starts = nameof(bcell_type), starts_set = list("charge" = 0)) // starts empty
	interface("Medigun")
	ui_shape(maintenance = bool(), generator = num(), gridstatus = int(), tankmax = num(), power_cell_status = nullable(num()), cell_status = nullable(num()), bruteheal_charge = nullable(num()), burnheal_charge = nullable(num()), toxheal_charge = nullable(num()), bruteheal_vol = nullable(num()), burnheal_vol = nullable(num()), toxheal_vol = nullable(num()), patient_name = nullable(schema_text()), patient_health = nullable(num()), patient_diagnosis = nullable(diagnosis_report()), blood_status = nullable(row(volume = num(), max_volume = num())), patient_status = nullable(int()), organ_damage = nullable(bool()), inner_bleeding = nullable(bool()), examine_data = row(smodule = nullable(row(name = schema_text(), range = num(), rating = num())), smanipulator = nullable(row(name = schema_text(), rating = num())), slaser = nullable(row(name = schema_text(), rating = num())), scapacitor = nullable(row(name = schema_text(), chargecap = num(), rating = num())), sbin = nullable(row(name = schema_text(), chemcap = num(), tankmax = num(), rating = num())))) // patient_diagnosis is a /datum/diagnosis report_data(); its TS type is common/Diagnosis
	without("ui_open")
	op("celleject", ui_act("celleject"), then(PROC_REF(ui_act_celleject)))
	op("cancel_healing", ui_act("cancel_healing"), then(PROC_REF(ui_act_cancel_healing)))
	op("toggle_maintenance", ui_act("toggle_maintenance"), then(PROC_REF(ui_act_toggle_maintenance)))
	op("rem_smodule", ui_act("rem_smodule"), then(PROC_REF(ui_act_rem_smodule)))
	op("rem_mani", ui_act("rem_mani"), then(PROC_REF(ui_act_rem_mani)))
	op("rem_laser", ui_act("rem_laser"), then(PROC_REF(ui_act_rem_laser)))
	op("rem_cap", ui_act("rem_cap"), then(PROC_REF(ui_act_rem_cap)))
	op("rem_bin", ui_act("rem_bin"), then(PROC_REF(ui_act_rem_bin)))
	op("hand", hand(), label("Use"), then(PROC_REF(interaction_hand)))
	op("item", item(/obj/item), label("Use"), then(PROC_REF(interaction_item)))
	on_notice(/datum/notice/hit/emp, then(PROC_REF(medigun_backpack_emp)))
	drag_onto(PROC_REF(drop_input))
	owns_one(nameof(ccell), on_destroy = ON_DESTROY_CONTAINED)
	owns_one(nameof(sbin), starts = nameof(sbin_type), on_destroy = ON_DESTROY_CONTAINED)

//backpack item
/obj/item/medigun_backpack/cmo
	name = "prototype bluespace medigun backpack - CMO"
	desc = "Contains a compact version of the bluespace medigun able to be used one handed, this portable unit digitizes and stores chems and battery power used by the attached gun."
	icon_state = "mg-backpack_cmo"
	item_state = "mg-backpack_cmo-onmob"
	scapacitor_type = /obj/item/stock_parts/capacitor
	smanipulator_type = /obj/item/stock_parts/manipulator
	smodule_type = /obj/item/stock_parts/scanning_module
	slaser_type = /obj/item/stock_parts/micro_laser
	bcell_type = /obj/item/cell/apc
	tankmax = 60
	brutecharge = 60
	toxcharge = 60
	burncharge = 60
	chemcap = 120
	brutevol = 120
	toxvol = 120
	burnvol = 120
	chargecap = 5000

/obj/item/medigun_backpack/proc/is_twohanded() as num
	return TRUE

// --- Treatment modes ----------------------------------------------------------
// Each tank is a mode: it provides treatment tags and the medigun mends only
// the tags the patient's automated triage demands. Nothing reads injury loads.

#define MEDIGUN_TANK_BRUTE 1
#define MEDIGUN_TANK_BURN 2
#define MEDIGUN_TANK_TOX 3
#define MEDIGUN_TANK_COUNT 3

/// TREAT_* -> the tank (MEDIGUN_TANK_*) that powers it.
TYPE_TABLE_DECLARE(/obj/item/medigun_backpack, medigun_mode_tags, list( \
		TREAT_TISSUE_REPAIR = MEDIGUN_TANK_BRUTE, \
		TREAT_HEMOSTATIC = MEDIGUN_TANK_BRUTE, \
		TREAT_BURN_CARE = MEDIGUN_TANK_BURN, \
		TREAT_ANTITOXIN = MEDIGUN_TANK_TOX, \
	))

/obj/item/medigun_backpack/proc/tank_charge(tank as num) as num
	switch(tank)
		if(MEDIGUN_TANK_BRUTE)
			return brutecharge
		if(MEDIGUN_TANK_BURN)
			return burncharge
		if(MEDIGUN_TANK_TOX)
			return toxcharge
	return 0

/obj/item/medigun_backpack/proc/drain_tank(tank as num, amount as num) as null
	switch(tank)
		if(MEDIGUN_TANK_BRUTE)
			set_brutecharge(max(0, brutecharge - amount))
		if(MEDIGUN_TANK_BURN)
			set_burncharge(max(0, burncharge - amount))
		if(MEDIGUN_TANK_TOX)
			set_toxcharge(max(0, toxcharge - amount))

/// Mend what `H`'s automated triage demands from the tanks' tags, up to
/// `strength` per tank this cycle. Returns the total amount treated.
/obj/item/medigun_backpack/proc/treat_demand(mob/living/H, strength as num) as num
	. = 0
	var/list/demand /*: list(text = null|text) */ = H.treatment_demand(/datum/diagnostic_profile/automation)
	if(!demand || strength <= 0)
		return
	var/list/tags /*: list(text = num) */ = TYPE_TABLE_GET(src, medigun_mode_tags)
	var/list/spent = new /list(MEDIGUN_TANK_COUNT)
	for(var/tag in tags)
		if(!demand[tag])
			continue
		var/tank = tags[tag]
		var/budget = min(strength - spent[tank], tank_charge(tank))
		if(budget <= 0)
			continue
		var/treated = min(H.mend(tag, budget), budget)
		if(treated <= 0)
			continue
		spent[tank] += treated
		drain_tank(tank, treated)
		. += treated
	if(.)
		log_game("MEDIGUN: [src] treated [key_name(H)] for [round(., 0.1)] (brute [round(spent[MEDIGUN_TANK_BRUTE], 0.1)], burn [round(spent[MEDIGUN_TANK_BURN], 0.1)], tox [round(spent[MEDIGUN_TANK_TOX], 0.1)]).")

#undef MEDIGUN_TANK_BRUTE
#undef MEDIGUN_TANK_BURN
#undef MEDIGUN_TANK_TOX
#undef MEDIGUN_TANK_COUNT

/obj/item/medigun_backpack/cmo/is_twohanded()
	return FALSE

/obj/item/medigun_backpack/proc/apc_charge() as num
	set_gridstatus(0)
	var/area/A = get_area(src)
	if(!istype(A) || !A.powered(EQUIP))
		return FALSE
	set_gridstatus(1)
	if(bcell && (bcell.charge < bcell.maxcharge))
		var/cur_charge = bcell.charge
		var/delta = min(50, bcell.maxcharge-cur_charge)
		bcell.give(delta)
		A.use_power_oneoff(delta*100, EQUIP)
		set_gridstatus(2)
	return TRUE

/obj/item/medigun_backpack/proc/adjust_brutevol(modifier as num) as null
	if(modifier > brutevol)
		modifier = brutevol
	if(modifier > (tankmax - brutecharge))
		modifier = tankmax - brutecharge
	set_brutevol(brutevol - modifier)
	set_brutecharge(brutecharge + modifier)

/obj/item/medigun_backpack/proc/adjust_burnvol(modifier as num) as null
	if(modifier > burnvol)
		modifier = burnvol
	if(modifier > (tankmax - burncharge))
		modifier = tankmax - burncharge
	set_burnvol(burnvol - modifier)
	set_burncharge(burncharge + modifier)

/obj/item/medigun_backpack/proc/adjust_toxvol(modifier as num) as null
	if(modifier > toxvol)
		modifier = toxvol
	if(modifier > (tankmax - toxcharge))
		modifier = tankmax - toxcharge
	set_toxvol(toxvol - modifier)
	set_toxcharge(toxcharge + modifier)

/obj/item/medigun_backpack/proc/medigun_backpack_step(datum/act/timer/A) as null
	if(!bcell)
		return

	var/obj/item/bork_medigun/medigun = get_medigun()

	if(bcell.charge >= 10)
		if(brutecharge < tankmax && brutevol > 0 && (bcell.checked_use(smaniptier * 2)))
			adjust_brutevol(smaniptier * 2)
		if(burncharge < tankmax && burnvol > 0 && (bcell.checked_use(smaniptier * 2)))
			adjust_burnvol(smaniptier * 2)
		if(toxcharge < tankmax && toxvol > 0 && (bcell.checked_use(smaniptier * 2)))
			adjust_toxvol(smaniptier * 2)
		//Alien tier
		if(sbintier >= 5 && medigun.busy == MEDIGUN_IDLE && (bcell.charge >= 10))
			if(brutevol < chemcap && (bcell.checked_use(10)))
				set_brutevol(brutevol + 1)
			if(burnvol < chemcap && (bcell.checked_use(10)))
				set_burnvol(burnvol + 1)
			if(toxvol < chemcap && (bcell.checked_use(10)))
				set_toxvol(toxvol + 1)


	if(scapacitor.get_rating() >= 5)
		if(apc_charge())
			set_charging(FALSE)
			return
		set_charging(TRUE)

	if(!charging || !ccell)
		return

	var/scaptier = scapacitor.get_rating()
	var/missing = min(scaptier*25, bcell.amount_missing())

	if(missing > 0)
		if(ccell && ccell.checked_use(missing))
			bcell.give(missing)
			return

		if(ismob(loc))
			to_chat(loc, span_notice("The [ccell] runs out of power.."))
		set_charging(FALSE)

/obj/item/medigun_backpack/get_cell()
	return bcell

/obj/item/medigun_backpack/draw(datum/look/look)
	..()
	if((bcell.percent() <= 5 ))
		look.overlay(image('icons/obj/borkmedigun.dmi', "no_battery"))
	else if((bcell.percent() <= 25 && bcell.percent() > 5))
		look.overlay(image('icons/obj/borkmedigun.dmi', "low_battery"))

	if(brutevol <= 0 && brutecharge > 0)
		look.overlay(image('icons/obj/borkmedigun.dmi', "red"))
	else if(brutecharge <= 0 && brutevol <= 0)
		look.overlay(image('icons/obj/borkmedigun.dmi', "redstrike-blink"))

	if(toxvol <= 0 && toxcharge > 0)
		look.overlay(image('icons/obj/borkmedigun.dmi', "green"))
	else if(toxcharge <= 0 && toxvol <= 0)
		look.overlay(image('icons/obj/borkmedigun.dmi', "greenstrike-blink"))

	if(burnvol <= 0 && burncharge > 0)
		look.overlay(image('icons/obj/borkmedigun.dmi', "orange"))
	else if(burncharge <= 0 && burnvol <= 0)
		look.overlay(image('icons/obj/borkmedigun.dmi', "orangestrike-blink"))

/obj/item/medigun_backpack/proc/replace_icon(inhand) as null
	var/obj/item/bork_medigun/medigun = get_medigun()
	if(inhand)
		set_icon_state("mg-backpack-deployed")
		set_item_state("mg-backpack-deployed-onmob")
		if(is_twohanded())
			medigun.set_icon_state("medblaster")
			medigun.set_base_icon_state("medblaster")
			medigun.wielded_item_state = "medblaster-wielded"
		else
			medigun.set_icon_state("medblaster_cmo")
			medigun.set_base_icon_state("medblaster_cmo")
			medigun.wielded_item_state = ""
	else if(is_twohanded())
		set_icon_state("mg-backpack")
		set_item_state("mg-backpack-onmob")
		medigun.set_icon_state("medblaster")
		medigun.set_base_icon_state("medblaster")
	else
		set_icon_state("mg-backpack_cmo")
		set_item_state("mg-backpack_cmo-onmob")
		medigun.set_icon_state("medblaster_cmo")
		medigun.set_base_icon_state("medblaster_cmo")


/// Its setup hook (before link_medigun): the backpack makes its gun.
/obj/item/medigun_backpack/proc/tether_medigun() as null
	make_tethered(medigun_path)

/// The backpack links its gun to itself and sets the gun up for a one-handed pack once it is made.
/obj/item/medigun_backpack/proc/link_medigun() as null
	var/obj/item/bork_medigun/linked/medigun = get_medigun()
	rel_set(medigun, nameof(medigun.medigun_base_unit), src)

	if(!is_twohanded())
		medigun.beam_range = 4
		medigun.set_icon_state("medblaster_cmo")
		medigun.set_base_icon_state("medblaster_cmo")
		medigun.wielded_item_state = ""


/obj/item/medigun_backpack/proc/get_medigun() as /obj/item
	return tethered_handheld()

/// The pulse reaches the cell.
/obj/item/medigun_backpack/proc/medigun_backpack_emp(datum/notice/hit/emp/A) as null
	var/datum/notice/hit/emp/N = A
	var/datum/damage_packet/packet = N.packet
	if(bcell)
		bcell.emp_act(packet.severity)

/// Old attack_hand.
/obj/item/medigun_backpack/proc/interaction_hand(datum/act/op/A) as num
	var/mob/user = A.actor
	// See important note in code/datums/behaviours/tethered_item.dm
	if(tether_swap(user))
		return TRUE
	return OP_DECLINE

/// The native drop's actor and arguments, handed over by the engine (drag_onto(), code/engine/lifeforms/input.dm). The worn pack is dragged into its wearer's hands.
/obj/item/medigun_backpack/proc/drop_input(datum/act/input/A) as num
	drag_backpack_with_actor(A.actor)
	return TRUE

/obj/item/medigun_backpack/proc/drag_backpack_with_actor(mob/user) as null
	if(ismob(src.loc))
		if(!CanMouseDrop(src, user))
			return
		var/mob/M = src.loc
		if(!M.unEquip(src))
			return
		src.add_fingerprint(user)
		M.put_in_any_hand_if_possible(src)

/// Old attackby.
/obj/item/medigun_backpack/proc/interaction_item(datum/act/op/A) as num
	var/mob/user = A.actor
	var/obj/item/W = A.held
	if(refill_reagent(W, user))
		return OP_PASS

	var/obj/item/bork_medigun/medigun = get_medigun()

	if(W.has_tool_quality(TOOL_CROWBAR) && maintenance)
		if(smodule )
			smodule.forceMove(get_turf(loc))
			rel_take(src, nameof(smodule))

		if(smanipulator)
			smanipulator.forceMove(get_turf(loc))
			rel_take(src, nameof(smanipulator))
			set_smaniptier(0)

		if(slaser)
			slaser.forceMove(get_turf(loc))
			rel_take(src, nameof(slaser))

		if(scapacitor)
			scapacitor.forceMove(get_turf(loc))
			rel_take(src, nameof(scapacitor))

		if(sbin)
			sbin.forceMove(get_turf(loc))
			rel_take(src, nameof(sbin))
			sbintier = 0

		to_chat(user, span_notice("You remove the Components from \the [src]."))
		return TRUE

	if(W.has_tool_quality(TOOL_SCREWDRIVER))
		if(!maintenance)
			set_maintenance(TRUE)
			to_chat(user, span_notice("You open the maintenance hatch on \the [src]."))
			return OP_PASS

		set_maintenance(FALSE)
		to_chat(user, span_notice("You close the maintenance hatch on \the [src]."))
		return OP_PASS

	if(istype(W, /obj/item/cell))
		if(ccell)
			to_chat(user, span_notice("You swap the [W] for \the [ccell]."))
		if(!move_into(src, nameof(src.ccell), W, user))
			return OP_PASS
		to_chat(user, span_notice("You install the [W] into \the [src]."))
		set_charging(TRUE)
		return OP_PASS

	if(maintenance)
		if(istype(W, /obj/item/stock_parts/scanning_module))
			if(smodule)
				to_chat(user, span_notice("\The [src] already has a scanning module."))
			else
				if(!move_into(src, nameof(src.smodule), W, user))
					return OP_PASS
				to_chat(user, span_notice("You install the [W] into \the [src]."))
				medigun.beam_range = 3+smodule.get_rating()
				return OP_PASS

		if(istype(W, /obj/item/stock_parts/manipulator))
			if(smanipulator)
				to_chat(user, span_notice("\The [src] already has a manipulator."))
				return OP_PASS
			if(!move_into(src, nameof(src.smanipulator), W, user))
				return OP_PASS
			set_smaniptier(smanipulator.get_rating())
			to_chat(user, span_notice("You install the [W] into \the [src]."))
			return OP_PASS

		if(istype(W, /obj/item/stock_parts/micro_laser))
			if(slaser)
				to_chat(user, span_notice("\The [src] already has a micro laser."))
				return OP_PASS
			if(!move_into(src, nameof(src.slaser), W, user))
				return OP_PASS
			to_chat(user, span_notice("You install the [W] into \the [src]."))
			return OP_PASS

		if(istype(W, /obj/item/stock_parts/capacitor))
			if(scapacitor)
				to_chat(user, span_notice("\The [src] already has a capacitor."))
				return OP_PASS
			if(!move_into(src, nameof(src.scapacitor), W, user))
				return OP_PASS
			var/scaptier = scapacitor.get_rating()
			if(scaptier == 1)
				set_chargecap(1000)
				bcell.set_maxcharge(1000)
				if(bcell.charge > chargecap)
					bcell.set_charge(chargecap)
			else if(scaptier == 2)
				set_chargecap(2000)
				bcell.set_maxcharge(2000)
				if(bcell.charge > chargecap)
					bcell.set_charge(chargecap)
			else if(scaptier == 3)
				set_chargecap(3000)
				bcell.set_maxcharge(3000)
				if(bcell.charge > chargecap)
					bcell.set_charge(chargecap)
			else if(scaptier == 4)
				set_chargecap(4000)
				bcell.set_maxcharge(4000)
				if(bcell.charge > chargecap)
					bcell.set_charge(chargecap)
			else if(scaptier == 5)
				set_chargecap(5000)
				bcell.set_maxcharge(5000)
				if(bcell.charge > chargecap)
					bcell.set_charge(chargecap)

			to_chat(user, span_notice("You install the [W] into \the [src]."))
			return OP_PASS

		if(istype(W, /obj/item/stock_parts/matter_bin))
			if(sbin)
				to_chat(user, span_notice("\The [src] already has a matter bin."))
				return OP_PASS
			if(!move_into(src, nameof(src.sbin), W, user))
				return OP_PASS
			sbintier = sbin.get_rating()
			if(sbintier >= 5)
				set_chemcap(300)
				set_tankmax(150)
			else
				set_chemcap(60*(sbintier))
				set_tankmax(30*sbintier)
			if(brutecharge > chemcap)
				set_brutecharge(chemcap)
			if(burncharge > chemcap)
				set_burncharge(chemcap)
			if(toxcharge > chemcap)
				set_toxcharge(chemcap)
			if(brutecharge > tankmax)
				set_brutecharge(tankmax)
			if(burncharge > tankmax)
				set_burncharge(tankmax)
			if(toxcharge > tankmax)
				set_toxcharge(tankmax)
			to_chat(user, span_notice("You install the [W] into \the [src]."))
			return OP_PASS

	return OP_DECLINE

/obj/item/medigun_backpack/proc/refill_reagent(obj/item/container, mob/user) as num
	. = FALSE
	if(!maintenance && (istype(container, /obj/item/reagent_containers/glass/beaker) || istype(container, /obj/item/reagent_containers/glass/bottle)))

		if(!container.is_open_container())
			to_chat(user, span_warning("You need to open the [container] first!"))
			return

		var/list/reagentwhitelist = list(REAGENT_ID_BICARIDINE, REAGENT_ID_ANTITOXIN, REAGENT_ID_KELOTANE, REAGENT_ID_DERMALINE)//"tricordrazine")

		for(var/G in container.reagents.reagent_list)
			var/datum/reagent/R = G
			var/modifier = 1
			var/room_left = 0
			var/name = ""

			if(R.id in reagentwhitelist)
				switch(R.id)
					if(REAGENT_ID_BICARIDINE)
						name = "bruteheal"
						modifier = 4
						room_left = chemcap - brutevol
					if(REAGENT_ID_ANTITOXIN)
						name = "toxheal"
						modifier = 4
						room_left = chemcap - toxvol
					if(REAGENT_ID_KELOTANE)
						name = "burnheal"
						modifier = 4
						room_left = chemcap - burnvol
					if(REAGENT_ID_DERMALINE)
						name = "burnheal"
						modifier = 8
						room_left = chemcap - burnvol
				if(room_left <= 0)
					to_chat(user, span_notice("The [src] cannot accept anymore [name]!"))
				var/totransfer = min(room_left, container.reagents.get_reagent_amount(R.id) * modifier)

				switch(R.id)
					if(REAGENT_ID_BICARIDINE)
						set_brutevol(brutevol + totransfer)
					if(REAGENT_ID_ANTITOXIN)
						set_toxvol(toxvol + totransfer)
					if(REAGENT_ID_KELOTANE)
						set_burnvol(burnvol + totransfer)
					if(REAGENT_ID_DERMALINE)
						set_burnvol(burnvol + totransfer)
				if(totransfer > 0)
					if(R.id != "tricordrazine")
						to_chat(user, span_notice("You add [totransfer / modifier] units of [R.name] to the [src]. \n The [src] stores [round(totransfer)] U of [name]."))
					container.reagents.remove_reagent(R.id, totransfer / modifier)
					play_sfx(src, SFX_WEAPONS_EMPTY)
				. = TRUE
	return

/obj/item/medigun_backpack/dropped(mob/user, equipping as num, slot as text)
	..()
	replace_icon()

/obj/item/medigun_backpack/proc/checked_use(charge_amt as num) as num
	return (bcell && bcell.checked_use(charge_amt))

