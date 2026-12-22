// LINDA atmospherics rewrite (commit 6fdac16ef1). gas_mixture var accesses (e.g. mix.total_moles) converted to proc calls (mix.total_moles()) for the LINDA engine API. Bulk rewrite by tools/verdigris/linda_rewrite_fluff_atmos.py.
// Bracketed at file-header rather than per-hunk because the
// edits are mechanical and span the whole file; the commit SHA
// is the source of truth for per-line diff context.

#define THROWER_MIN 50
#define THROWER_MAX 1000

/obj/item/flamethrower
	name = "flamethrower"
	desc = "You are a firestarter!"
	icon = 'icons/obj/flamethrower.dmi'
	icon_state = "flamethrowerbase"
	item_icons = list(
			slot_l_hand_str = 'icons/mob/items/lefthand_guns.dmi',
			slot_r_hand_str = 'icons/mob/items/righthand_guns.dmi',
			)
	item_state = "flamethrower_0"
	w_class = ITEMSIZE_NORMAL
	MATERIAL_BULK(MAT_STEEL, 500)
	var/status = FALSE as num
	var/throw_amount = THROWER_MIN as num
	COOLDOWN_DECLARE(operating)
	var/turf/previousturf
	var/obj/item/weldingtool/weldtool = null
	var/obj/item/assembly/igniter/igniter = null
	var/obj/item/tank/phoron/ptank = null
	var/volume_per_max_burn = 20 as num // gets divided by the intended burn ratio


CAPABILITIES(/obj/item/flamethrower)
	cell_grid(w = 1, h = 2, holds = nameof(ptank))
	configure(movable_motion(throw_range = 5, throw_speed = 1))
	configure(item_thrown(force = 10.0))
	configure(item_combat(force = 3.0))
	owns_one(nameof(igniter), /obj/item/assembly/igniter)
	owns_one(nameof(ptank), /obj/item/tank/phoron)
	owns_one(nameof(weldtool), /obj/item/weldingtool, starts = /obj/item/weldingtool, starts_set = list("status" = 0)) // for disassembly
	every(2 SECONDS, then(PROC_REF(flamethrower_step)), when = nameof(lit))
	interface("Flamethrower")
	ui_shape(lit = bool(), constructed = bool(), throw_amount = num(), has_tank = bool(), throw_min = num(), throw_max = num(), fuel_kpa = num())
	without("ui_open")
	op("light", ui_act("light"), then(PROC_REF(ui_act_light)))
	op("amount", ui_act("amount", arg("amount", num())), then(PROC_REF(ui_act_amount)))
	op("remove", ui_act("remove"), then(PROC_REF(ui_act_remove)))
	op("use_wrench", tool(TOOL_WRENCH), wait(0), then(PROC_REF(wrench_used)))
	op("use_screwdriver", tool(TOOL_SCREWDRIVER), wait(0), then(PROC_REF(screwdriver_used)))
	op("self", in_hand(), label("Use"), then(PROC_REF(interaction_self)))
	op("item", item(/obj/item), label("Use"), then(PROC_REF(interaction_item)))

CAPABILITIES(/obj/item/flamethrower/full)
	setup(PROC_REF(prepare_full_assembly))
	owns_one(nameof(igniter), /obj/item/assembly/igniter, starts = /obj/item/assembly/igniter, starts_set = list("secured" = FALSE)) // for disassembly

/// Declared setup: prepare full assembly, after its parents initialize.
/obj/item/flamethrower/full/proc/prepare_full_assembly() as null
	set_status(TRUE)

/// On or off: while lit it heats its turf every 2 s.
/obj/item/flamethrower/var/lit = FALSE as num

/obj/item/flamethrower/proc/flamethrower_step(datum/act/timer/A) as null
	var/turf/location = loc
	if(istype(location, /mob/))
		var/mob/living/M = location
		if(M.item_is_in_hands(src))
			location = M.loc
	if(isturf(location)) //start a fire if possible
		location.hotspot_expose(700, 2)
	return

/obj/item/flamethrower/draw(datum/look/look)
	..()
	if(igniter)
		look.overlay("+igniter[status]")
	if(ptank)
		look.overlay("+ptank")
	if(lit)
		look.overlay("+lit")
		look.held_state("flamethrower_1")
	else
		look.held_state("flamethrower_0")

/obj/item/flamethrower/afterattack(atom/target, mob/user, proximity as num, click_parameters as text, stance = I_HURT as text)
	if(!lit || !COOLDOWN_FINISHED(src, operating))
		return
	if(user && user.get_active_hand() == src)
		if(stance == I_HELP)
			to_chat(user, span_warning("You refrain from firing \the [src] as you are out of combat mode."))
			return
		if(check_fuel())
			// spawn projectile
			var/obj/item/projectile/P = new /obj/item/projectile/bullet/dragon/flamethrower(get_turf(src))
			P.submunition_spread_max = 90 + round(80*thrower_spew_percent())
			P.submunition_spread_min = 5 + round(50*thrower_spew_percent())
			P.submunitions = list(/obj/item/projectile/bullet/incendiary/dragonflame/flamethrower = 1 + round(thrower_spew_percent()*2))
			P.launch_projectile( target, BP_TORSO, user)

			// suck out fuel and burn it
			var/datum/gas_mixture/used_gas = ptank.air_contents.remove_ratio(volume_per_max_burn * thrower_spew_percent() / ptank.air_contents.return_volume())
			consumed(used_gas, src)
			if(!check_fuel())
				set_lit(FALSE)
		else
			to_chat(user, span_notice("There is not enough pressure in [src]'s tank!"))
			set_lit(FALSE)
		// prevent spam
		COOLDOWN_START(src, operating, 1.5 SECONDS)
	return

/obj/item/flamethrower/proc/thrower_spew_percent() as num
	return throw_amount / THROWER_MAX

/obj/item/flamethrower/proc/check_fuel() as num
	return ptank != null && ptank.air_contents.total_moles() > 5 // minimum fuel usage is five moles, for EXTREMELY hot mix or super low pressure

/// Old attackby.
/obj/item/flamethrower/proc/interaction_item(datum/act/op/A) as num
	var/mob/user = A.actor
	var/obj/item/W = A.held
	if(user.stat || user.restrained() || user.lying)
		return OP_PASS

	if(isigniter(W))
		var/obj/item/assembly/igniter/I = W
		if(I.secured)	return OP_PASS
		if(igniter)		return OP_PASS
		if(!move_into(src, nameof(src.igniter), I, user))
			return OP_PASS
		return OP_PASS

	if(istype(W,/obj/item/tank/phoron))
		if(ptank)
			to_chat(user, span_notice("There appears to already be a phoron tank loaded in [src]!"))
			return OP_PASS
		if(!move_into(src, nameof(src.ptank), W, user))
			return OP_PASS
		return OP_PASS

	return OP_DECLINE

/obj/item/flamethrower/proc/wrench_used(datum/act/op/A) as num
	var/mob/user = A.actor
	if(status || user.stat || user.restrained() || user.lying)
		return OP_OK
	if(loc?.release_refusal(src, user))
		return OP_OK
	var/turf/T = get_turf(src)
	if(weldtool)
		weldtool.forceMove(T)
		rel_take(src, nameof(weldtool))
	if(igniter)
		igniter.forceMove(T)
		rel_take(src, nameof(igniter))
	if(ptank)
		ptank.forceMove(T)
		rel_take(src, nameof(ptank))
	new /obj/item/stack/rods(T)
	consume(src, user)
	return OP_OK

/obj/item/flamethrower/proc/screwdriver_used(datum/act/op/A) as num
	var/mob/user = A.actor
	if(!igniter || lit || user.stat || user.restrained() || user.lying)
		return OP_OK
	set_status(!status)
	to_chat(user, span_notice("[igniter] is now [status ? "secured" : "unsecured"]!"))
	return OP_OK

/// Old attack_self.
/obj/item/flamethrower/proc/interaction_self(datum/act/op/A) as num
	var/mob/user = A.actor
	if(user.stat || user.restrained() || user.lying)
		return TRUE
	tgui_interact(user)
	return TRUE

/obj/item/flamethrower/ui_data(datum/act/eval/A)
	var/list/data = list()
	data["lit"] = lit
	data["constructed"] = status
	data["throw_amount"] = throw_amount
	var/list/merged_1 /*: list(text = null|num) */ = ui_data_obj_item_flamethrower(A.actor, null, null)
	if(islist(merged_1))
		for(var/merged_key_1 in merged_1)
			data[merged_key_1] = merged_1[merged_key_1]
	return data

/// /obj/item/flamethrower's window data.
/obj/item/flamethrower/proc/ui_data_obj_item_flamethrower(mob/user, datum/tgui/ui, datum/tgui_state/state) as /list /*returns: list(text = null|num)*/
	var/list/dat /*: list(text = null|num) */ = list()
	// Tank
	dat["has_tank"] = !isnull(ptank)
	dat["throw_min"] = THROWER_MIN
	dat["throw_max"] = THROWER_MAX
	dat["fuel_kpa"] = check_fuel() ? ptank.air_contents.return_pressure() : 0
	return dat

/obj/item/flamethrower/proc/ui_gate(datum/act/op/A) as num
	var/mob/user = A.actor
	if(user.stat || user.restrained() || user.lying)
		return FALSE
	return TRUE

/obj/item/flamethrower/proc/ui_act_light(datum/act/op/A) as num
	if(!ui_gate(A))
		return FALSE
	if(!check_fuel() || LINDA_GAS_AMT(ptank.air_contents, GAS_PHORON) < 1 || !status)
		return FALSE
	set_lit(!lit)
	if(lit)
		play_sfx(src, SFX_ITEMS_WELDERACTIVATE)
	else
		play_sfx(src, SFX_ITEMS_WELDERDEACTIVATE)
	return TRUE

/obj/item/flamethrower/proc/ui_act_amount(datum/act/op/A, amount as num) as num
	if(!ui_gate(A))
		return FALSE
	set_throw_amount(amount)
	set_throw_amount(clamp(throw_amount,THROWER_MIN,THROWER_MAX))
	return TRUE

/obj/item/flamethrower/proc/ui_act_remove(datum/act/op/A) as num
	var/mob/user = A.actor
	if(!ui_gate(A))
		return FALSE
	if(!ptank)
		return FALSE
	user.put_in_hands(ptank)
	rel_take(src, nameof(/obj/item/flamethrower::ptank))
	set_lit(0)
	return TRUE

// Projectile
/obj/item/projectile/bullet/dragon/flamethrower
	name = "flames"
	icon_state = "fireball2"
	submunitions = list(/obj/item/projectile/bullet/incendiary/dragonflame/flamethrower = 2)
	damage = 0
	hitsound_wall = null

/obj/item/projectile/bullet/incendiary/dragonflame/flamethrower
	name = "flames"
	icon_state = "fireball2"
	damage = 2
	hitsound_wall = null

#undef THROWER_MIN
#undef THROWER_MAX

/// Relation view: previousturf (reads null once it is gone).
/obj/item/flamethrower/proc/previousturf() as /turf
	return previousturf
