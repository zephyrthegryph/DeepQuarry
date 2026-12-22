/*****************Marker Beacons**************************/
GLOBAL_LIST_INIT(marker_beacon_colors, list( //: list(text=text)
	"Burgundy" = LIGHT_COLOR_FLARE,
	"Bronze" = LIGHT_COLOR_ORANGE,
	"Yellow" = LIGHT_COLOR_YELLOW,
	"Lime" = LIGHT_COLOR_SLIME_LAMP,
	"Olive" = LIGHT_COLOR_GREEN,
	"Jade" = LIGHT_COLOR_BLUEGREEN,
	"Teal" = LIGHT_COLOR_LIGHT_CYAN,
	"Cerulean" = LIGHT_COLOR_BLUE,
	"Indigo" = LIGHT_COLOR_DARK_BLUE,
	"Purple" = LIGHT_COLOR_PURPLE,
	"Violet" = LIGHT_COLOR_LAVENDER,
	"Fuchsia" = LIGHT_COLOR_PINK
))

/obj/item/stack/marker_beacon
	name = "marker beacons"
	singular_name = "marker beacon"
	desc = "Prismatic path illumination devices. Used by explorers and miners to mark paths and warn of danger."
	icon = 'icons/obj/lighting.dmi'
	icon_state = "markerrandom"
	max_amount = 100
	no_variants = TRUE
	w_class = ITEMSIZE_SMALL
	var/icon_base = "marker" as text
	var/picked_color = "random" as text


CAPABILITIES(/obj/item/stack/marker_beacon)
	without("ui_open")
	op("place", in_hand(), label("Place"), needs(req(PROC_REF(can_place))), then(PROC_REF(marker_beacon_self)))
	op("recolor", hand(), gesture(GESTURE_ALT), label("Color"),
		asks(/datum/prompt/choice, fields = list("title" = "Beacon Color", "question" = "Choose a color.", "choices" = computed(PROC_REF(color_choices)), "ask_flags" = ASK_NEAR_SUBJECT | ASK_CAPABLE, "timeout" = 0), step = "color", when_proc = PROC_REF(recolor_askable)),
		then(PROC_REF(recolor_asked)))

MSG_DEF_SELF(marker_beacon/no_space, "You need more space to place a marker beacon here.")
MSG_DEF_SELF(marker_beacon/already_there, "There is already a marker beacon here.")

/obj/item/stack/marker_beacon/ten
	amount = 10

/obj/item/stack/marker_beacon/thirty
	amount = 30

/obj/item/stack/marker_beacon/hundred
	amount = 100

/obj/item/stack/marker_beacon/examine(mob/user)
	. = ..()
	. += span_notice("Use in-hand to place a [singular_name].")
	. += span_notice("Alt-click to select a color. Current color is [picked_color].")

/obj/item/stack/marker_beacon/draw(datum/look/look)
	..()
	look.state(look_state())

/// The pile shows its colour.
/obj/item/stack/marker_beacon/look_state()
	return "[icon_base][lowertext(picked_color)]"

/// Placing needs open floor with no beacon on it already.
/obj/item/stack/marker_beacon/proc/can_place(datum/act/op/A) /*returns: path*/
	var/mob/user = A.actor
	if(!isturf(user.loc))
		return /datum/msg/marker_beacon/no_space
	if(locate_within(user.loc, /obj/structure/marker_beacon))
		return /datum/msg/marker_beacon/already_there
	return null

/// Why it cannot be placed: no floor to stand on, or a beacon already there.
/// Using the stack in the hand places a beacon.
/obj/item/stack/marker_beacon/proc/marker_beacon_self(datum/act/op/A) as num
	var/mob/user = A.actor
	if(use(1))
		to_chat(user, span_notice("You activate and anchor [amount ? "a":"the"] [singular_name] in place."))
		play_sfx(src, SFX_MACHINES_CLICK)
		var/obj/structure/marker_beacon/M = new(user.loc, picked_color)
		transfer_fingerprints_to(M)
	return OP_OK

/// The colours a beacon can take, and "Random", which is not a true colour and picks one.
/proc/marker_beacon_color_choices() as /list /*returns: list(text)*/
	var/list/options /*: list(text) */ = list()
	for(var/color_name in GLOB.marker_beacon_colors)
		options += color_name
	options += "Random"
	return options

/// The alt-click asks which colour the beacons should be, from within reach.
/obj/item/stack/marker_beacon/proc/recolor_askable(datum/act/op/A) as num
	return in_range(src, A.actor)

/obj/item/stack/marker_beacon/proc/color_choices(datum/act/op/A) as /list /*returns: list(text)*/
	return marker_beacon_color_choices()

/// The colour the question was answered with.
/obj/item/stack/marker_beacon/proc/recolor_asked(datum/act/op/A) as num
	var/datum/request/answer = A.answer
	if(answer?.value)
		set_picked_color(text_or_null(answer.value))
	return OP_OK

/obj/structure/marker_beacon
	name = "marker beacon"
	desc = "A prismatic path illumination device. It is anchored in place and glowing steadily."
	icon = 'icons/obj/lighting.dmi'
	icon_state = "markerrandom"
	anchored = TRUE
	var/icon_base = "marker" as text
	var/remove_speed = 15 as num
	var/picked_color as text|null
	var/perma = FALSE as num
	var/mapped_in_color as text|null


CAPABILITIES(/obj/structure/marker_beacon)
	configure(light_glow(range = 2, power = 0.8))
	op("pick_up", hand(), ungated(), needs(req(PROC_REF(removable), silent = TRUE)), begins(MSG(marker_beacon/picking_up)), wait(PROC_REF(remove_wait)), then(PROC_REF(picked_up_by_hand)))
	op("pick_up_into", item(/obj/item/stack/marker_beacon), passes(), needs(req(PROC_REF(removable), silent = TRUE)), begins(MSG(marker_beacon/picking_up)), wait(PROC_REF(remove_wait)), then(PROC_REF(picked_up_into_stack)))
	op("recolor", hand(), gesture(GESTURE_ALT), label("Color"),
		asks(/datum/prompt/choice, fields = list("title" = "Beacon Color", "question" = "Choose a color.", "choices" = computed(PROC_REF(color_choices)), "ask_flags" = ASK_NEAR_SUBJECT | ASK_CAPABLE, "timeout" = 0), step = "color", when_proc = PROC_REF(recolor_askable)),
		then(PROC_REF(recolor_asked)))
	param(nameof(color_at_make), pos = 1, apply = PROC_REF(light_beacon))

/// The colour a beacon is set down with (its constructor param).
/obj/structure/marker_beacon/var/color_at_make //: list(num)|text|null

/// Applied at init from its constructor param (param(apply =), code/engine/lifeforms/params.dm). A beacon set down takes its colour, or the one it was mapped with.
/obj/structure/marker_beacon/proc/light_beacon(set_color as text) as null
	if(set_color)
		set_picked_color(set_color)
	else if(mapped_in_color)
		set_picked_color(mapped_in_color)

/// A beacon with no colour (or one the table does not know) picks one when it enters the world.
/obj/structure/marker_beacon/on_materialize()
	. = ..()
	if(!picked_color || !GLOB.marker_beacon_colors[picked_color])
		set_picked_color(pick(GLOB.marker_beacon_colors))

/obj/structure/marker_beacon/examine(mob/user)
	. = ..()
	if(!perma)
		. += span_notice("Alt-click to select a color. Current color is [picked_color].")

/obj/structure/marker_beacon/draw(datum/look/look)
	..()
	look.state("[icon_base][lowertext(picked_color)]-on")
	look.glow(glow_of(src).range, glow_of(src).power, GLOB.marker_beacon_colors[picked_color])

MSG_DEF_SELF(marker_beacon/picking_up, span_notice("You start picking %T% up..."))

/// Requirement: a permanent beacon stays.
/obj/structure/marker_beacon/proc/removable(datum/act/op/A) /*returns: path*/
	return (!read_once(perma)) ? null : /datum/msg/req_silent // a beacon is permanent from the day it is made

/// How long picking the beacon up takes.
/obj/structure/marker_beacon/proc/remove_wait(datum/act/op/A) as num
	return remove_speed

/// An empty hand takes the beacon up after a wait (a permanent one stays).
/obj/structure/marker_beacon/proc/picked_up_by_hand(datum/act/op/A) as num
	var/mob/user = A.actor
	var/obj/item/stack/marker_beacon/M = new(loc)
	M.set_picked_color(picked_color)
	transfer_fingerprints_to(M)
	if(user.put_in_hands(M))
		play_sfx(src, SFX_ITEMS_DECONSTRUCT)
		replace_with(src, M)
	else
		consume(M, user)
	return OP_OK

/// A beacon stack held against a placed beacon takes it back into the stack after a wait (a permanent one stays).
/obj/structure/marker_beacon/proc/picked_up_into_stack(datum/act/op/A) as num
	var/obj/item/stack/marker_beacon/M = A.held
	if(!(M.get_amount() + 1 <= M.max_amount))
		return OP_OK
	M.add(1)
	play_sfx(src, SFX_ITEMS_DECONSTRUCT)
	consume(src)
	return OP_OK

/// The alt-click asks which colour the beacon should be, from within reach (a permanent one ignores it silently).
/obj/structure/marker_beacon/proc/recolor_askable(datum/act/op/A) as num
	return !perma && in_range(src, A.actor)

/obj/structure/marker_beacon/proc/color_choices(datum/act/op/A) as /list /*returns: list(text)*/
	return marker_beacon_color_choices()

/// The colour the question was answered with.
/obj/structure/marker_beacon/proc/recolor_asked(datum/act/op/A) as num
	var/datum/request/answer = A.answer
	if(!answer?.value)
		return OP_OK
	var/chosen = answer.value
	if(!GLOB.marker_beacon_colors[chosen]) // "Random" is not a true colour: it picks one
		chosen = pick(GLOB.marker_beacon_colors)
	set_picked_color(text_or_null(chosen))
