/obj/effect/decal/cleanable/liquid_fuel
	//Liquid fuel is used for things that used to rely on volatile fuels or phoron being contained to a couple tiles.
	icon = 'icons/effects/effects.dmi'
	icon_state = "fuel"
	plane = DIRTY_PLANE
	layer = DIRTY_LAYER
	anchored = TRUE
	var/amount = 1 as num
	generic_filth = TRUE
	persistent = FALSE

CAPABILITIES(/obj/effect/decal/cleanable/liquid_fuel)
	keeps_if(PROC_REF(lies_on_a_turf))
	setup(PROC_REF(join_or_spread))
	param(nameof(amount), pos = 1, overrides = TRUE)
	param(nameof(quiet_spill), pos = 2)

/// A spill that tells no admins (its constructor param).
/obj/effect/decal/cleanable/liquid_fuel/var/quiet_spill = TRUE as num

/// Spilled fuel lies on a turf.
/obj/effect/decal/cleanable/liquid_fuel/proc/lies_on_a_turf() as num
	return isturf(loc)

/// Spilled fuel joins the fuel already on its tile, or spreads.
/obj/effect/decal/cleanable/liquid_fuel/proc/join_or_spread() as null
	ignite_spill()
	if(!quiet_spill)
		message_admins("Liquid fuel has spilled in [loc.loc.name] ([loc.x],[loc.y],[loc.z]) (<A href='byond://?_src_=holder;[HREF_TOKEN_PLACEHOLDER];adminplayerobservecoodjump=1;X=[loc.x];Y=[loc.y];Z=[loc.z]'>JMP</a>)")
		log_game("Liquid fuel has spilled in [loc.loc.name] ([loc.x],[loc.y],[loc.z])")

	var/has_spread = 0
	//Be absorbed by any other liquid fuel in the tile.
	for(var/obj/effect/decal/cleanable/liquid_fuel/other in contents_of(loc))
		if(other != src)
			other.set_amount(other.amount + src.amount)
			other.Spread()
			has_spread = 1
			break

	if(!has_spread)
		Spread()

/// Plain fuel does not catch fire where it lands.
/obj/effect/decal/cleanable/liquid_fuel/proc/ignite_spill() as null
	return

/obj/effect/decal/cleanable/liquid_fuel/proc/Spread(exclude=list()) as null
	//Allows liquid fuels to sometimes flow into other tiles.
	if(amount < 15) return //lets suppose welder fuel is fairly thick and sticky. For something like water, 5 or less would be more appropriate.
	var/turf/simulated/S = loc
	if(!istype(S)) return
	for(var/d in GLOB.cardinal)
		var/turf/simulated/target = get_step(src,d)
		var/turf/simulated/origin = get_turf(src)
		if(origin.CanPass(src, target) && target.CanPass(src, origin))
			var/obj/effect/decal/cleanable/liquid_fuel/other_fuel = locate_on(target, /obj/effect/decal/cleanable/liquid_fuel)
			if(other_fuel)
				other_fuel.set_amount(other_fuel.amount + (amount*0.25))
				if(!(other_fuel in exclude))
					exclude += src
					other_fuel.Spread(exclude)
			else
				new/obj/effect/decal/cleanable/liquid_fuel(target, amount*0.25,1)
			set_amount(amount * 0.75)

/obj/effect/decal/cleanable/liquid_fuel/flamethrower_fuel
	icon_state = "mustard"
	anchored = FALSE

CAPABILITIES(/obj/effect/decal/cleanable/liquid_fuel/flamethrower_fuel)
	param(nameof(dir), pos = 2, overrides = TRUE)

/// Flamethrower fuel ignites its tile.
/obj/effect/decal/cleanable/liquid_fuel/flamethrower_fuel/ignite_spill()
	if(istype(loc, /turf/simulated))
		var/turf/simulated/T = loc
		T.hotspot_expose((T20C*2) + 380,500) //Ignite the fuel.

/obj/effect/decal/cleanable/liquid_fuel/flamethrower_fuel/Spread()
	//The spread for flamethrower fuel is much more precise, to create a wide fire pattern.
	if(amount <= 0.1)
		if(amount < 0.025) //Hopefully stops fuel spreading into unburnable puddles.
			consume(src)
		return
	var/turf/simulated/S = loc
	if(!istype(S)) return

	for(var/d in list(turn(dir,90),turn(dir,-90), dir))
		var/turf/simulated/O = get_step(S,d)
		if(locate_on(O, /obj/effect/decal/cleanable/liquid_fuel/flamethrower_fuel))
			continue
		if(O.CanPass(src, S) && S.CanPass(src, O))
			var/new_pool_amount = amount * 0.25
			if(new_pool_amount > 0.1)
				var/obj/effect/decal/cleanable/liquid_fuel/flamethrower_fuel/F = new(O, new_pool_amount, d)
				if(F.amount < 0.025) //Safety.
					consume(F)
					return
			O.hotspot_expose((T20C*2) + 380,500) //Light flamethrower fuel on fire immediately.

	set_amount(amount * 0.25)
