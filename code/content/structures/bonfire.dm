/// A structure that burns logs from its fuel slot, lights what stands in it and warms the air: the bonfire and the fireplace.
/obj/structure/fuel_fire
	anchored = TRUE
	resistance_flags = FIRE_PROOF
	/// When the next piece of fuel is eaten to sustain the fire.
	COOLDOWN_DECLARE(next_fuel_consumption)
	var/set_temperature = T0C + 20 as num	//K
	var/heating_power = 40000 as num

/obj/structure/fuel_fire/var/burning = FALSE as num
CAPABILITIES(/obj/structure/fuel_fire)
	cell_grid(w = 12, h = 4, slot = CONTAINER_SLOT_FUEL)
	slot(CONTAINER_SLOT_FUEL)
	every(2 SECONDS, then(PROC_REF(fire_step)), when = nameof(burning))
	op("item", item(/obj/item), label("Use"), then(PROC_REF(interaction_item)))
	op("hand", hand(), label("Use"), then(PROC_REF(interaction_hand)))

/// Old attackby: add wood or logs as fuel, or ignite it with a hot item.
/obj/structure/fuel_fire/proc/interaction_item(datum/act/op/A) as num
	var/mob/user = A.actor
	var/obj/item/W = A.held
	if(istype(W, /obj/item/stack/material/wood) || istype(W, /obj/item/stack/material/log) )
		add_fuel(W, user)

	else if(W.is_hot())
		ignite()
	return OP_OK

/// Old attack_hand: take the fuel out.
/obj/structure/fuel_fire/proc/interaction_hand(datum/act/op/A) as num
	remove_fuel(A.actor)
	return OP_OK

/obj/structure/fuel_fire/proc/get_fuel_amount() as num
	var/F = 0
	for(var/kind in slot_kinds(CONTAINER_SLOT_FUEL, /obj/item/stack/material))
		if(ispath(kind, /obj/item/stack/material/wood))
			F += 0.5
		if(ispath(kind, /obj/item/stack/material/log))
			F += 1.0
	return F

/obj/structure/fuel_fire/proc/remove_fuel(mob/user) as null
	if(get_fuel_amount())
		var/atom/movable/AM = pop(contents)
		AM.forceMove(get_turf(src))
		to_chat(user, span_notice("You take \the [AM] out of \the [src] before it has a chance to burn away."))

/obj/structure/fuel_fire/proc/add_fuel(atom/movable/new_fuel, mob/user) as num
	if(get_fuel_amount() >= 10)
		to_chat(user, span_warning("\The [src] already has enough fuel!"))
		return FALSE
	if(istype(new_fuel, /obj/item/stack/material/wood) || istype(new_fuel, /obj/item/stack/material/log) )
		var/obj/item/stack/F = new_fuel
		var/obj/item/stack/S = F.split(1)
		if(S)
			move_into(src, null, S, user)
			to_chat(user, span_warning("You add \the [new_fuel] to \the [src]."))
			return TRUE
		return FALSE
	else
		to_chat(user, span_warning("\The [src] needs raw wood to burn, \a [new_fuel] won't work."))
		return FALSE

/obj/structure/fuel_fire/proc/consume_fuel(obj/item/stack/consumed_fuel) as num
	if(!istype(consumed_fuel))
		consume(consumed_fuel) // Don't know, don't care.
		return FALSE

	if(istype(consumed_fuel, /obj/item/stack/material/log))
		COOLDOWN_START(src, next_fuel_consumption, 6 MINUTES)
		consume(consumed_fuel)
		return TRUE

	else if(istype(consumed_fuel, /obj/item/stack/material/wood)) // One log makes two planks of wood.
		COOLDOWN_START(src, next_fuel_consumption, 3 MINUTES)
		consume(consumed_fuel)
		return TRUE
	return FALSE

/obj/structure/fuel_fire/proc/check_oxygen() as num
	var/datum/gas_mixture/G = loc.return_air()
	if(LINDA_GAS_AMT(G, GAS_O2) < 1)
		return FALSE
	return TRUE

/obj/structure/fuel_fire/extinguish()
	. = ..()
	if(burning)
		set_burning(FALSE)
		visible_message(span_infoplain(span_bold("\The [src]") + " stops burning."))

/obj/structure/fuel_fire/proc/ignite() as null
	if(!burning && get_fuel_amount())
		set_burning(TRUE)
		visible_message(span_warning("\The [src] starts burning!"))

/// Sets what lies on the tile alight.
/obj/structure/fuel_fire/proc/burn_surroundings() as null
	var/turf/current_location = get_turf(src)
	current_location.hotspot_expose(1000, 500)
	for(var/A in current_location)
		if(A == src)
			continue
		if(isobj(A))
			var/obj/O = A
			O.fire_act(1000, 500)

/// What else a hot fire does to those near it, once per heating step.
/obj/structure/fuel_fire/proc/warm_nearby() as null
	return

/obj/structure/fuel_fire/proc/fire_step(datum/act/timer/A) as null
	if(!check_oxygen())
		extinguish()
		return
	if(COOLDOWN_LAPSED(src, next_fuel_consumption))
		if(!consume_fuel(pop(contents)))
			extinguish()
			return
	burn_surroundings()

	if(burning)
		var/W = get_fuel_amount()
		if(W >= 5)
			var/datum/gas_mixture/env = loc.return_air()
			if(env && abs(env.return_temperature() - set_temperature) > 0.1)
				var/transfer_moles = 0.25 * env.total_moles()
				var/datum/gas_mixture/removed = env.remove(transfer_moles)

				if(removed)
					var/heat_transfer = removed.get_thermal_energy_change(set_temperature)
					if(heat_transfer > 0)
						heat_transfer = min(heat_transfer , heating_power)

						heat_add(removed, heat_transfer, HEAT_SOURCE_FIRE)

				warm_nearby()
				env.merge(removed)

/// Heat behaviour rule: fire lights the fire.
/obj/structure/fuel_fire/proc/rule_light(datum/rule/rule) as null
	ignite()

/obj/structure/fuel_fire/water_act(amount as num)
	if(prob(amount * 10))
		extinguish()

/obj/structure/bonfire
	parent_type = /obj/structure/fuel_fire
	name = "bonfire"
	desc = "For grilling, broiling, charring, smoking, heating, roasting, toasting, simmering, searing, melting, and occasionally burning things."
	icon = 'icons/obj/structures.dmi'
	icon_state = "bonfire"
	density = FALSE
	anchored = TRUE
	var/grill = FALSE as num
	var/datum/material/material
	set_temperature = T0C + 30	//K
	heating_power = 80000

CAPABILITIES(/obj/structure/bonfire)
	configure(buckle_rules(lying = FALSE))
	param(nameof(fuel_material), pos = 1, apply = PROC_REF(build_of))
	op("build", item(/obj/item/stack/rods), label("Use"), when(not(nameof(can_buckle))), when(not(nameof(grill))),
		asks(/datum/prompt/choice, fields = list("title" = "Bonfire", "question" = "What would you like to construct?", "choices" = list("Stake", "Grill"), "timeout" = 0)),
		then(PROC_REF(construction_chosen)))
	op("dismantle", hand(), label("Dismantle"), priority(OP_PRIORITY_TAKE_OUT), when(req_empty_hand()), when(req(PROC_REF(ready_to_dismantle))),
		needs(req(PROC_REF(not_burning))), begins(MSG(bonfire/dismantling)), wait(5 SECONDS), then(PROC_REF(dismantle_done)))

MSG_DEF(bonfire/dismantling, "You start dismantling %T%.", "%U% starts dismantling %T%.")
MSG_DEF_SELF(bonfire/still_burning, span_warning("%T% is still burning. Extinguish it first if you want to dismantle it."))

TYPE_TABLE_DECLARE_AS(/obj/structure/bonfire, forced_bonfire_material, as text, null)

/// The fuel's material (its constructor param, or the type's forced one).
/obj/structure/bonfire/var/fuel_material = MAT_WOOD as text

/// Applied at init from its constructor param (param(apply =), code/engine/lifeforms/params.dm).
/obj/structure/bonfire/proc/build_of(material_name /*: text */) as null
	var/forced_material = TYPE_TABLE_GET(src, forced_bonfire_material)
	if(forced_material)
		material_name = forced_material
	material = get_material_by_name("[material_name || MAT_WOOD]")
	if(!material)
		stack_trace("Material of type: [material_name] does not exist.")
		spent(src)
		return
	set_color(material.icon_colour)

// Blue wood.
TYPE_TABLE(/obj/structure/bonfire/sifwood, forced_bonfire_material, MAT_SIFWOOD)

CAPABILITIES(/obj/structure/bonfire/permanent)
	after_init(0, then(PROC_REF(init_ignite)))

/obj/structure/bonfire/permanent/proc/init_ignite(datum/act/timer/A) as null
	ignite()


TYPE_TABLE(/obj/structure/bonfire/permanent/sifwood, forced_bonfire_material, MAT_SIFWOOD)

// ition Start

/obj/structure/bonfire/examine(mob/user)
	. = ..()
	var/X = get_fuel_amount()
	. += "The fire has [X] logs in it."
	if(grill)
		. += "[src] has a crude grill plate over it."
	if(can_buckle)
		. += "[src] has a makeshift stake built in it, perfect for witches and space templars."
// ition end

/// Old attackby with rods: build a stake or a grill into it (the rods held throughout).
/obj/structure/bonfire/proc/construction_chosen(datum/act/op/A) as num
	var/datum/request/P = A.answer
	if(!P)
		return OP_OK
	var/mob/user = A.actor
	var/obj/item/stack/rods/R = A.held
	switch(P.value)
		if("Stake")
			R.use(1)
			set_can_buckle(TRUE)
			set_buckle_require_restraints(TRUE)
			to_chat(user, span_notice("You add a rod to \the [src]."))
			var/mutable_appearance/rod_underlay = mutable_appearance('icons/obj/structures.dmi', "bonfire_rod")
			rod_underlay.pixel_y = 16
			rod_underlay.appearance_flags = RESET_COLOR|PIXEL_SCALE|TILE_BOUND
			underlays += rod_underlay
		if("Grill")
			R.use(1)
			set_grill(TRUE)
			to_chat(user, span_notice("You add a grill to \the [src]."))
	return OP_OK

/// An empty bonfire can be taken apart (what lies in it is fixed while the click is decided).
/obj/structure/bonfire/proc/ready_to_dismantle(datum/act/op/A) /*returns: path*/
	return read_once(get_fuel_amount()) ? MSG(req_failed) : null

/obj/structure/bonfire/permanent/ready_to_dismantle(datum/act/op/A)
	return null

/obj/structure/bonfire/proc/not_burning(datum/act/op/A) /*returns: path*/
	return (!burning) ? null : MSG(bonfire/still_burning)

/obj/structure/bonfire/proc/dismantle_done(datum/act/op/A) as num
	var/mob/user = A.actor
	for(var/i = 1 to 5)
		material.place_dismantled_product(get_turf(src))
	act_message(user, src, MSG_SELF("You dismantle %T%."), MSG_OTHERS("%U% dismantles down %T%."))
	consume(src, user)
	return OP_OK

/obj/structure/bonfire/permanent/get_fuel_amount()
	return 10

/obj/structure/bonfire/permanent/add_fuel(atom/movable/new_fuel, mob/user)
	to_chat(user, span_warning("\The [src] has plenty of fuel and doesn't need more fuel."))
	return FALSE

/obj/structure/bonfire/permanent/consume_fuel()
	return TRUE

/// A bonfire also sets alight what stands in it (unless it carries a grill).
/obj/structure/bonfire/burn_surroundings()
	if(grill)
		return
	..()
	var/turf/current_location = get_turf(src)
	for(var/mob/living/L in current_location)
		if(get_fuel_amount() > 4 && !L.is_incorporeal())
			L.adjust_fire_stacks(get_fuel_amount() / 4)
			L.ignite_mob()

/obj/structure/bonfire/warm_nearby()
	for(var/mob/living/L in exterior_seen(3, src))
		L.apply_body_effect(/datum/body_effect/endothermic, 10 SECONDS, null, TRUE)

	for(var/obj/item/stack/wetleather/WL in exterior_seen(2, src))
		if(WL.wetness >= 0)
			WL.dry()
			continue

		WL.set_wetness(max(0, WL.wetness - rand(1, 4)))

/obj/structure/bonfire/draw(datum/look/look)
	..()
	if(burning)
		var/fuel = get_fuel_amount()
		var/state
		switch(fuel)
			if(0 to 4.5)
				state = "bonfire_warm"
			if(4.6 to 10)
				state = "bonfire_hot"
		look.overlay(look_appearance(icon, state, appearance_flags = RESET_COLOR))
		if(has_buckled_mobs() && fuel >= 5)
			look.overlay(look_overlay_image(icon, "bonfire_intense", layer = MOB_LAYER + 0.1, pixel_y = 13, appearance_flags = RESET_COLOR))
		var/light_strength = max(fuel / 2, 2)
		look.glow(light_strength, light_strength, "#FF9933")
	else
		look.glow(GLOW_OFF)
	if(grill)
		look.overlay(look_appearance(icon, "bonfire_grill", appearance_flags = RESET_COLOR))

/obj/structure/bonfire/post_buckle_mob(mob/living/M)
	if(M?.buckled_to() == src) // Just buckled someone
		M.set_pixel_y(M.pixel_y + 13)
	else // Just unbuckled someone
		M.set_pixel_y(M.pixel_y - 13)

/obj/structure/fireplace //more like a space heater than a bonfire. A cozier alternative to both.
	parent_type = /obj/structure/fuel_fire
	name = "fireplace"
	desc = "The sound of the crackling hearth reminds you of home."
	icon = 'icons/obj/fireplace.dmi'
	icon_state = "fireplace"
	density = TRUE
	anchored = TRUE

/obj/structure/fireplace/draw(datum/look/look)
	..()
	look_parts(look)

/// What this chain's providers drew: each type's own part of the look, a subtype replacing or extending it (..()).
/obj/structure/fireplace/proc/look_parts(datum/look/look) as null
	var/drawn_state = look.state_so_far(src)
	if(burning)
		var/state
		switch(get_fuel_amount())
			if(0 to 1)
				state = "[drawn_state]_fire0"
			if(2 to 4)
				state = "[drawn_state]_fire1"
			if(4 to 6)
				state = "[drawn_state]_fire2"
			if(6 to 8)
				state = "[drawn_state]_fire3"
			if(8 to 10)
				state = "[drawn_state]_fire4"
		look.overlay(mutable_appearance(icon, state))
		look.overlay(emissive_appearance(icon, state))
		look.overlay(mutable_appearance(icon, "[drawn_state]_glow"))
		look.overlay(emissive_appearance(icon, "[drawn_state]_glow"))

		var/light_strength = max(get_fuel_amount() / 2, 2)
		look.glow(light_strength, light_strength, "#FF9933")
	else
		look.glow(GLOW_OFF)

/obj/structure/fireplace/barrel
	name = "barrel fire pit"
	desc = "Seems like this barrel might make an ideal fire pit."
	icon_state = "barrelfire"
	density = TRUE
	anchored = FALSE

/obj/structure/fireplace/barrel/look_parts(datum/look/look)
	if(burning)
		look.state("[initial(icon_state)]1")
		var/light_strength = max(get_fuel_amount() / 2, 2)
		look.glow(light_strength, light_strength, "#FF9933")
	else
		look.state(initial(icon_state))
		look.glow(GLOW_OFF)
