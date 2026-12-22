/obj/machinery/shield
	name = "emergency energy shield"
	desc = "An energy shield used to contain hull breaches."
	icon = 'icons/effects/effects.dmi'
	icon_state = "shield-old"
	density = TRUE
	opacity = 0
	anchored = TRUE
	can_atmos_pass = ATMOS_PASS_NO
	max_integrity = 200 //The shield can only take so much beating (prevents perma-prisons)
	var/shield_generate_power = 7500 as num	//how much power we use when regenerating
	var/shield_idle_power = 1500 as num		//how much power we use when just being sustained.
	/// The generator that projects this tile (it owns the tile in deployed_shields).
	var/obj/machinery/shieldgen/our_owner

/obj/machinery/shield/malfai
	name = "emergency forcefield"
	desc = "A weak forcefield which seems to be projected by the station's emergency atmosphere containment field"

/obj/machinery/shield/malfai/proc/apply_initial_damage() as null
	update_integrity(max_integrity/2) // Half health, it's not suposed to resist much.

// Its periodic work: work_step() while it is started (code/library/machine/started_work.dm).
CAPABILITIES(/obj/machinery/shield/malfai)
	setup(PROC_REF(apply_initial_damage))
	started_work(step = PROC_REF(work_step))

/obj/machinery/shield/malfai/proc/work_step(datum/act/timer/A) as null
	take_damage(0.5, sound_effect = FALSE) // Slowly lose integrity over time

// A depleted shield dissipates.
/obj/machinery/shield/atom_destruction(damage_flag as num|text)
	. = ..()
	visible_message(span_boldnotice("\The [src]") + " dissipates!")
	destroyed(src)

/obj/machinery/shield/proc/refresh_initial_atmos() as null
	update_nearby_tiles(need_rebuild=1)

// leaves its generator's deployed shields (the generator is a handle).

/obj/machinery/shield/on_destroy(force as num)
	set_opacity(0)
	set_density(FALSE)
	update_nearby_tiles()
	..()

CAPABILITIES(/obj/machinery/shield)
	configure(atom_rules(emp_integrity_factor = 2))
	configure(movable_motion(unacidable = TRUE))
	setup(PROC_REF(refresh_initial_atmos))
	rolls(nameof(dir), pick_one(list(1, 2, 3, 4)))
	on_notice(/datum/notice/hit/projectile, then(PROC_REF(shield_flash_opaque)))
	extend(/datum/act/hit, instead(then(PROC_REF(shield_thrown_hit))))
	op("hit", item(/obj/item), priority(OP_PRIORITY_DEFAULT - 1), label("Hit"), then(PROC_REF(interaction_hit)))
	ref_one(nameof(our_owner))

/obj/machinery/shield/proc/interaction_hit(datum/act/op/A) as num
	var/mob/user = A.actor
	var/obj/item/W = A.held
	//Play a fitting sound
	play_sfx(src, SFX_EFFECTS_EMPULSE, 0.75)

	//Calculate damage
	if(W.obj_damage_type())
		receive_weapon_hit(W, user)

	set_opacity(1)
	after(src, 2 SECONDS, TYPE_PROC_REF(/atom, set_opacity), with = list(0))
	return OP_DECLINE

/// The shield flickers opaque for a moment after absorbing a hit (purely aesthetic).
/obj/machinery/shield/proc/shield_flash_opaque(datum/act/A) as null
	set_opacity(1)
	after(src, 2 SECONDS, TYPE_PROC_REF(/atom, set_opacity), with = list(0))

/// A thrown hit is announced and flickers the shield, then lands as usual.
/obj/machinery/shield/proc/shield_thrown_hit(datum/act/hit/A) as text
	if(A.packet.entry != DAMAGE_ENTRY_THROWN)
		return HOOK_DECLINE
	//Let everyone know we've been hit!
	visible_message(span_danger("\The [src] was hit by [A.packet.source]."))

	//This seemed to be the best sound for hitting a force field.
	play_sfx(src, SFX_EFFECTS_EMPULSE)

	//The shield becomes dense to absorb the blow.. purely asthetic.
	shield_flash_opaque(A)
	return HOOK_DECLINE

/obj/machinery/shieldgen
	name = "Emergency shield projector"
	desc = "Used to seal minor hull breaches."
	icon = 'icons/obj/objects.dmi'
	icon_state = "shieldoff"
	density = TRUE
	opacity = 0
	anchored = FALSE
	pressure_resistance = 2*ONE_ATMOSPHERE
	req_access = list(ACCESS_ENGINE)
	max_integrity = 100
	var/obj/item/cell/cell
	var/cell_type = /obj/item/cell/high //: path /obj/item/cell
	active = 0
	var/malfunction = 0 as num //Malfunction causes parts of the shield to slowly dissapate
	var/list/deployed_shields //: list(/obj/machinery/shield)
	var/is_open = 0 as num //Whether or not the wires are exposed
	locked = 0
	var/check_delay = 60 as num	//periodically recheck if we need to rebuild a shield
	var/power_efficiency = 1 as num //Inverse. The lower, the more power efficient we are.
	use_power = USE_POWER_OFF



MSG_DEF_SELF(shieldgen/rewiring, span_notice("You begin to replace the wires."))

MSG_DEF_SELF(shieldgen/hatch_shut, "The hatch must be open to reach the power cell.")

CAPABILITIES(/obj/machinery/shieldgen)
	cell_grid(w = 1, h = 2, holds = nameof(cell), access = needs(req_is(nameof(is_open), TRUE, because = MSG(shieldgen/hatch_shut))))
	on_notice(/datum/notice/machinery_broken, then(PROC_REF(shieldgen_broken)))
	configure(atom_rules(integrity_failure = 0.3, emp_integrity_factor = 1))
	configure(uses_power(idle = 0))
	started_work(step = PROC_REF(work_step), starts = TRUE, when = nameof(active), wakes_on = list(nameof(active)))
	owns_many(nameof(deployed_shields))
	climb()
	owns_one(nameof(cell), /obj/item/cell, starts = nameof(cell_type))
	op("use_wrench", tool(TOOL_WRENCH), priority(OP_PRIORITY_DEFAULT), wait(0), then(PROC_REF(wrench_used)))
	op("use_screwdriver", tool(TOOL_SCREWDRIVER), priority(OP_PRIORITY_DEFAULT), wait(0), then(PROC_REF(screwdriver_used)))
	op("shieldgen_repair", stack(/obj/item/stack/cable_coil, 1), priority(OP_PRIORITY_DEFAULT - 1), label("Repair wiring"), when(req(PROC_REF(needs_repair_holds))), begins(MSG(shieldgen/rewiring)), wait(3 SECONDS), then(PROC_REF(rewire_done)))
	op("shieldgen_toggle_lock", inputs(item(/obj/item/card/id), item(/obj/item/pda)), priority(OP_PRIORITY_DEFAULT - 1), label("Toggle lock"), then(PROC_REF(interaction_toggle_lock)))
	op("shieldgen_insert_cell", item(/obj/item/cell), priority(OP_PRIORITY_DEFAULT - 1), label("Insert cell"), then(PROC_REF(interaction_insert_cell)))
	op("shieldgen_toggle", hand(), ungated(), priority(OP_PRIORITY_DEFAULT - 1), label("Toggle"), needs(req(PROC_REF(unlocked_holds)), req(PROC_REF(panel_closed_holds))), then(PROC_REF(interaction_toggle)))
	on_notice(/datum/notice/hit/explosion, then(PROC_REF(shieldgen_blast_malfunction)))
	extend(/datum/act/hit/emp, instead(then(PROC_REF(emp_scramble))))
	emag(then(PROC_REF(on_emag)), repeatable = TRUE, powered = FALSE)

// its shields collapse.
/obj/machinery/shieldgen/on_destroy(force as num)
	collapse_shields()
	..()

/obj/machinery/shieldgen/examine(mob/user)
	. = ..()
	. += "The generator is [active ? "on" : "off"] and the hatch is [is_open ? "open" : "closed"]."
	if(panel_open)
		. += "The power cell is [cell ? "installed" : "missing"]."
	else
		. += "The charge meter reads [cell ? round(cell.percent(),1) : 0]%"

/obj/machinery/shieldgen/proc/shields_up() as num
	if(active) return 0 //If it's already turned on, how did this get called?

	set_active(TRUE)

	create_shields()

	var/new_power_usage = 0
	for(var/obj/machinery/shield/shield_tile in deployed_shields)
		new_power_usage += shield_tile.shield_idle_power

/obj/machinery/shieldgen/proc/shields_down() as num
	if(!active) return 0 //If it's already off, how did this get called?

	set_active(FALSE)

	collapse_shields()

/obj/machinery/shieldgen/proc/create_shields() as null
	for(var/turf/target_tile in exterior_range(2, src))
		if (is_type_in_list(target_tile,GLOB.shieldgen_blockedturfs) && !(locate_within(target_tile, /obj/machinery/shield)))
			if (malfunction && prob(33) || !malfunction)
				var/obj/machinery/shield/S = new/obj/machinery/shield(target_tile)
				rel_add(src, nameof(deployed_shields), S) // a destroyed tile leaves the list by itself
				rel_set(S, nameof(S.our_owner), src)
				use_power(S.shield_generate_power)

/obj/machinery/shieldgen/proc/collapse_shields() as null
	rel_clear(src, nameof(deployed_shields))

/obj/machinery/shieldgen/proc/work_step(datum/act/timer/A) as null
	if(cell && cell.charge)
		var/power_usage = 0
		for(var/obj/machinery/shield/shield_tile in deployed_shields)
			power_usage += shield_tile.shield_idle_power
		cell.use(power_usage*CELLRATE)
		if(check_delay <= 0)
			create_shields()
			check_delay = 60
		else
			check_delay--
	else
		shields_down()

	if(malfunction)
		if(length(deployed_shields) && prob(5))
			spent(DEFAULTPICK(deployed_shields, null))

// Dropping below 30% integrity makes the generator start to malfunction.
/obj/machinery/shieldgen/proc/shieldgen_broken(datum/act/A) as null
	set_malfunction(TRUE)

// Integrity zero blows the generator apart.
/obj/machinery/shieldgen/atom_destruction(damage_flag as num|text)
	var/turf/explosion_turf = get_turf(src)
	explosion(explosion_turf, 0, 0, 1, 0, 0, 0)
	return ..()


/// A heavy blast can knock the generator into malfunctioning.
/obj/machinery/shieldgen/proc/shieldgen_blast_malfunction(datum/notice/hit/explosion/A) as null
	var/datum/notice/hit/explosion/N = A
	var/datum/damage_packet/packet = N.packet
	if(packet.severity == 2 && prob(15))
		set_malfunction(TRUE)

/// EMPs eat into the generator's remaining integrity and scramble it (instead of the plain ionic hit).
/obj/machinery/shieldgen/proc/emp_scramble(datum/act/hit/emp/A) as num
	var/datum/damage_packet/packet = A.packet
	switch(packet.severity)
		if(1)
			deal_damage(DAMAGE_IONIC, get_integrity() / 2, flags = DAMAGE_PACKET_SILENT) //cut health in half
			set_malfunction(1)
			set_locked(pick(0,1))
		if(2)
			if(prob(50))
				deal_damage(DAMAGE_IONIC, get_integrity() * 0.7, flags = DAMAGE_PACKET_SILENT) //chop off a third of the health
				set_malfunction(1)
	return OP_OK

/// Requirement: answers null to allow or a reason.
/obj/machinery/shieldgen/proc/needs_repair_holds(datum/act/op/A) /*returns: path*/
	var/answer = needs_repair(A.actor, src, A.held)
	return (!istext(answer) && !!answer) ? null : /datum/msg/req_failed

/// Requirement: answers null to allow or a reason.
/obj/machinery/shieldgen/proc/unlocked_holds(datum/act/op/A) /*returns: text|path|/datum/msg*/
	var/answer = unlocked(A.actor, src, A.held)
	if(!istext(answer) && answer)
		return null
	return req_refusal_value(answer, "the machine is locked, you are unable to use it")

/// Why unlocked_holds refuses: the legacy check's text, else the clause's own reason.
/// Requirement: answers null to allow or a reason.
/obj/machinery/shieldgen/proc/panel_closed_holds(datum/act/op/A) /*returns: text|path|/datum/msg*/
	var/answer = panel_closed(A.actor, src, A.held)
	if(!istext(answer) && answer)
		return null
	return req_refusal_value(answer, "the panel must be closed before operating this machine")

/// Why panel_closed_holds refuses: the legacy check's text, else the clause's own reason.
/obj/machinery/shieldgen/proc/unlocked(mob/actor, atom/target, obj/item/held) as num
	return !locked

/obj/machinery/shieldgen/proc/panel_closed(mob/actor, atom/target, obj/item/held) as num
	return !is_open

/obj/machinery/shieldgen/proc/interaction_toggle(datum/act/op/A) as num
	var/mob/user = A.actor
	if (active)
		act_message(user, null, MSG_SELF(span_blue("[icon2html(src,user.client)] You deactivate the shield generator.")), \
			MSG_OTHERS(span_blue("[icon2html(src,exterior_viewers(src))] %U% deactivated the shield generator.")), \
			MSG_BLIND("You hear heavy droning fade out."))
		shields_down()
	else
		if(anchored)
			act_message(user, null, MSG_SELF(span_blue("[icon2html(src, user.client)] You activate the shield generator.")), \
				MSG_OTHERS(span_blue("[icon2html(src,exterior_viewers(src))] %U% activated the shield generator.")), \
				MSG_BLIND("You hear heavy droning."))
			shields_up()
		else
			to_chat(user, "The device must first be secured to the floor.")
	return OP_OK

/obj/machinery/shieldgen/proc/on_emag(datum/act/op/A) as num
	if(!malfunction)
		set_malfunction(TRUE)
		return OP_OK
	return OP_DECLINE

/obj/machinery/shieldgen/proc/needs_repair(mob/actor, atom/target, obj/item/held) as num
	return malfunction && is_open

/obj/machinery/shieldgen/proc/rewire_done(datum/act/op/A) as null
	var/mob/user = A.actor
	repair_damage(max_integrity)
	set_malfunction(0)
	to_chat(user, span_notice("You repair the [src]!"))

/obj/machinery/shieldgen/proc/interaction_toggle_lock(datum/act/op/A) as num
	var/mob/user = A.actor
	if(allowed(user))
		set_locked(!locked)
		to_chat(user, "The controls are now [locked ? "locked." : "unlocked."]")
	else
		to_chat(user, span_red("Access denied."))
	return OP_OK

/obj/machinery/shieldgen/proc/interaction_insert_cell(datum/act/op/A) as num
	var/mob/user = A.actor
	if(is_open)
		if(cell)
			to_chat(user, "There is already a power cell inside.")
			return OP_OK
		// insert cell
		var/obj/item/held_item = user.get_active_hand()
		if(istype(held_item, /obj/item/cell))
			var/obj/item/cell/C = held_item
			if(!move_into(src, nameof(src.cell), C, user))
				return OP_OK
			C.add_fingerprint(user)

			act_message(user, src, MSG_SELF(span_notice("You insert the power cell into %T%.")), MSG_OTHERS(span_notice("%U% inserts a power cell into %T%.")))
			power_change()
	else
		to_chat(user, "The hatch must be open to insert a power cell.")
		return OP_OK
	return OP_OK

/obj/machinery/shieldgen/proc/screwdriver_used(datum/act/op/A) as num
	var/mob/user = A.actor
	var/obj/item/W = A.held
	playsound(src, sounds_of(W).use, 100, 1)
	set_is_open(!is_open)
	to_chat(user, span_blue("You [is_open ? "open the panel and expose the wiring" : "close the panel"]."))
	return OP_OK

/obj/machinery/shieldgen/proc/wrench_used(datum/act/op/A) as num
	var/mob/user = A.actor
	var/obj/item/W = A.held
	if(locked)
		to_chat(user, "The bolts are covered, unlocking this would retract the covers.")
		return OP_OK
	if(anchored)
		playsound(src, sounds_of(W).use, 100, 1)
		to_chat(user, span_blue("You unsecure the [src] from the floor!"))
		if(active)
			to_chat(user, span_blue("The [src] shuts off!"))
			shields_down()
		set_anchored(FALSE)
	else
		if(istype(get_turf(src), /turf/space))
			return OP_OK
		playsound(src, sounds_of(W).use, 100, 1)
		to_chat(user, span_blue("You secure the [src] to the floor!"))
		set_anchored(TRUE)
	return OP_OK

/// Appearance reader: projecting (active and powered).
/obj/machinery/shieldgen/proc/appearance_projecting() as num
	return active && !power_lost()

/// The look (the draw sweep: from its template).
/obj/machinery/shieldgen/draw(datum/look/look)
	..()
	look.state("shield[appearance_projecting() ? "on" : "off"][malfunction ? "br" : ""]")
