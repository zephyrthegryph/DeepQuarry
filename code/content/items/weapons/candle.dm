/obj/item/flame/candle
	name = "red candle"
	desc = "a red pillar candle. Its specially-formulated fuel-oxidizer wax mixture allows continued combustion in airless environments."
	icon = 'icons/obj/candle.dmi'
	icon_state = "candle1"
	w_class = ITEMSIZE_TINY
	var/wax = 7200 as num // FOUR HOUR burn time, taking into account process only calling once every two seconds or so.
	var/icon_type = "candle" as text


/// 1 (fresh) to 3 (nearly gone) by remaining wax.
/obj/item/flame/candle/proc/appearance_wax_stage() as num
	if(wax > 3600) // Icon update to match 4 hour burn
		return 1
	if(wax > 800)
		return 2
	return 3

/obj/item/flame/candle/draw(datum/look/look)
	..()
	look.state(look_state())

/// The icon state of the candle as it burns.
/obj/item/flame/candle/proc/look_state() as text
	return "[icon_type][appearance_wax_stage()][lit ? "_lit" : ""]"

CAPABILITIES(/obj/item/flame/candle)
	configure(light_glow(color = "#E09D37"))
	configure(item_sounds(drop = SFX_ITEMS_DROP_GLOVES, pickup = SFX_ITEMS_PICKUP_GLOVES))
	op("snuff", in_hand(), then(PROC_REF(snuffed)))
	op("light_from", item(/obj/item), passes(), when(req(PROC_REF(offers_flame))), then(PROC_REF(lit_from)))
	op("use_welder", tool(TOOL_WELDER), wait(0), costs(RES_FUEL, 0), then(PROC_REF(welder_used)))


/// The held thing is a flame that burns: a lit lighter, match or candle.
/obj/item/flame/candle/proc/offers_flame(datum/act/op/A) /*returns: path*/
	var/obj/item/W = A.held
	if(istype(W, /obj/item/flame/lighter) || istype(W, /obj/item/flame/match) || istype(W, /obj/item/flame/candle))
		var/obj/item/flame/F = W
		return (!!F.lit) ? null : /datum/msg/req_failed
	return /datum/msg/req_failed

/// A burning flame lights the candle, and the click goes on to the ordinary attack.
/obj/item/flame/candle/proc/lit_from(datum/act/op/A) as num
	light(user = A.actor)
	return OP_OK

/obj/item/flame/candle/proc/welder_used(datum/act/op/A) as num
	var/mob/user = A.actor
	var/obj/item/W = A.held
	var/obj/item/weldingtool/WT = W.get_welder()
	if(WT.isOn())
		light(span_notice("\The [user] casually lights the [src] with [W]."))
	return OP_OK


/obj/item/flame/candle/proc/light(flavor_text as text, mob/user) as null
	if(!lit)
		if(isnull(flavor_text))
			flavor_text = user ? span_notice("\The [user] lights the [src].") : span_notice("\The [src] lights up.")
		set_lit(TRUE)
		visible_message(flavor_text)
		set_glow(src, GLOW(CANDLE_LUM, null, null))

/obj/item/flame/candle/flame_step(datum/act/timer/A)
	if(wax > 0)
		set_wax(wax - 1)
	if(wax <= 0) // never below zero: a candle set to 0 wax burns out on its next step instead of counting into negatives
		burn_out()
		return
	if(istype(loc, /turf)) //start a fire if possible
		var/turf/T = loc
		T.hotspot_expose(700, 5)

/// Out of wax: the candle is spent.
/obj/item/flame/candle/proc/burn_out() as null
	if(istype(src.loc, /mob))
		src.dropped(src.loc)
	replace_with(src, /obj/item/trash/candle)

/// Using a lit candle in the hand snuffs it.
/obj/item/flame/candle/proc/snuffed(datum/act/op/A) as num
	if(lit)
		set_lit(FALSE)
		set_glow(src, GLOW(0, null, null))
	return OP_OK

/obj/item/flame/candle/small
	name = "small red candle"
	desc = "a small red candle, for more intimate candle occasions."
	icon = 'icons/obj/candle.dmi'
	icon_state = "smallcandle"
	icon_type = "smallcandle"
	w_class = ITEMSIZE_SMALL

/obj/item/flame/candle/white
	name = "white candle"
	desc = "a white pillar candle. Its specially-formulated fuel-oxidizer wax mixture allows continued combustion in airless environments."
	icon = 'icons/obj/candle.dmi'
	icon_state = "whitecandle"
	icon_type = "whitecandle"
	w_class = ITEMSIZE_SMALL

/obj/item/flame/candle/black
	name = "black candle"
	desc = "a black pillar candle. Ominous."
	icon = 'icons/obj/candle.dmi'
	icon_state = "blackcandle"
	icon_type = "blackcandle"
	w_class = ITEMSIZE_SMALL

/obj/item/flame/candle/candelabra
	name = "candelabra"
	desc = "a small gold candelabra. The cups that hold the candles save some of the wax from dripping off, allowing the candles to burn longer."
	icon = 'icons/obj/candle.dmi'
	icon_state = "candelabra"
	w_class = ITEMSIZE_SMALL
	wax = 20000

/// The candelabra's cups keep it: out of wax it goes out and shows melted, it is not replaced by a spent candle.
/obj/item/flame/candle/candelabra/burn_out()
	set_lit(FALSE)
	set_glow(src, GLOW(0, null, null))

/obj/item/flame/candle/candelabra/proc/appearance_candelabra_suffix() as text
	if(wax <= 0)
		return "_melted"
	return lit ? "_lit" : ""

/obj/item/flame/candle/candelabra/look_state()
	return "candelabra[appearance_candelabra_suffix()]"

/obj/item/flame/candle/everburn
	wax = 99999

/// Declared setup: light everburn, after its parents initialize.
/obj/item/flame/candle/everburn/proc/light_everburn() as null
	light(span_notice("\The [src] mysteriously lights itself!."))

/obj/item/flame/candle/candelabra/everburn
	wax = 99999

/// Declared setup: light everburn, after its parents initialize.
/obj/item/flame/candle/candelabra/everburn/proc/light_everburn() as null
	light(span_notice("\The [src] mysteriously lights itself!."))

/obj/item/flame/candle/everburn/flame_step(datum/act/timer/A)
	// The permanent light has no fuel state to advance. Burning its step as a lit candle
	// exposed its turf as a 700 K hotspot forever, keeping whole atmos regions awake.
	return

/obj/item/flame/candle/candelabra/everburn/flame_step(datum/act/timer/A)
	return

CAPABILITIES(/obj/item/flame/candle/everburn)
	setup(PROC_REF(light_everburn))

CAPABILITIES(/obj/item/flame/candle/candelabra/everburn)
	setup(PROC_REF(light_everburn))
