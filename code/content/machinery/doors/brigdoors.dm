#define CHARS_PER_LINE 5
#define FONT_SIZE "5pt"
#define FONT_COLOR "#09f"
#define FONT_STYLE "Small Fonts"

#define PRESET_SHORT 1 MINUTES
#define PRESET_MEDIUM 5 MINUTES
#define PRESET_LONG 10 MINUTES

///////////////////////////////////////////////////////////////////////////////////////////////
// Brig Door control displays.
//  Description: This is a controls the timer for the brig doors, displays the timer on itself and
//               has a popup window when used, allowing to set the timer.
//  Code Notes: Combination of old brigdoor.dm code from rev4407 and the status_display.dm code
//  Date: 01/September/2010
//  Programmer: Veryinky
/////////////////////////////////////////////////////////////////////////////////////////////////
/obj/machinery/door_timer
	name = "Door Timer"
	icon = 'icons/obj/status_display.dmi'
	icon_state = "frame"
	layer = ABOVE_WINDOW_LAYER
	desc = "A remote control for a door."
	req_access = list(ACCESS_BRIG)
	anchored = TRUE    		// can't pick it up
	density = FALSE       		// can walk through it.
	flags = WALL_ITEM
	var/id = null as text|null     		// id of door it controls.
	var/timer_duration = 0 as num
	/// Counting down: true while the timer runs.
	var/timing = FALSE as num

	/// Brig closets sharing our id, found by find_lockers() after init (a relation view: they leave when they die).
	var/list/obj/targets
	/// Brig doors and flashers sharing our id (keyed: linked when either end materializes).
	var/list/obj/machinery/door/window/brigdoor/brig_doors
	var/list/obj/machinery/flasher/brig_flashers

	maptext_height = 26
	maptext_width = 32

/// The seconds left the display shows while it counts: redraw() writes it each interval, so the display follows the clock.
/obj/machinery/door_timer/var/shown_seconds = 0 as num

// ---- what a door timer is, declared ----
//
// It closes and locks the brig doors and closets of its cell for as long as it is set to, then lets them go, and counts down on its display. Its
// window sets the time (to a number of seconds or a preset added on), starts and stops it and fires the cell's flashers, for whoever has access.

MSG_DEF_SELF(door_timer/denied, "Access denied.")

CAPABILITIES(/obj/machinery/door_timer)
	after_init(0, then(PROC_REF(find_lockers)))
	ref_many(nameof(targets), /obj/structure/closet/secure_closet/brig)
	ref_many(nameof(brig_doors), /obj/machinery/door/window/brigdoor, by = nameof(id))
	ref_many(nameof(brig_flashers), /obj/machinery/flasher, by = nameof(id))
	every(MACHINE_SERVICE_INTERVAL, then(PROC_REF(redraw)), when = nameof(timing))
	interface("BrigTimer", title = "Door Timer")
	ui_shape(timing = bool(), time_left = num(), max_time_left = num(), flash_found = bool(), flash_charging = bool(), preset_short = num(), preset_medium = num(), preset_long = num())
	op("time", ui_act("time", arg("time", int(0, MAX_TIMER))), then(PROC_REF(ui_time)))
	op("start", ui_act("start"), then(PROC_REF(ui_start)))
	op("stop", ui_act("stop"), then(PROC_REF(ui_stop)))
	op("flash", ui_act("flash"), then(PROC_REF(ui_flash)))
	op("preset", ui_act("preset", arg("preset", enum(list("short", "medium", "long")))), then(PROC_REF(ui_preset)))
	extend(TAG_UI, needs(req(PROC_REF(timer_access))))

/// Whoever has access works its window.
/obj/machinery/door_timer/proc/timer_access(datum/act/op/A) /*returns: path*/
	return (allowed(A.actor)) ? null : MSG(door_timer/denied)

/// Finds the brig lockers with its id, once the map around it exists.
/obj/machinery/door_timer/proc/find_lockers(datum/act/timer/A) as null
	// Brig closets are objects without a keyed index (outside this scope): still found by scan.
	for(var/obj/structure/closet/secure_closet/brig/C in REGISTRY_MEMBERS(REGISTRY_BRIG_CLOSETS))
		if(C.id == id)
			rel_add(src, nameof(targets), C)

	if(!LAZYLEN(targets) && !LAZYLEN(brig_doors) && !LAZYLEN(brig_flashers))
		atom_break()

//Main door timer loop, if it's timing and time is >0 reduce time by 1.
// if it's less than 0, open door, reset timer
// update the door_timer window and the icon
/// Redraws its display while it counts (the time left shows on it).
/obj/machinery/door_timer/proc/redraw(datum/act/A) as null
	set_shown_seconds(round(time_left(seconds = TRUE)))

/// The time is set to run out `timer_duration` from now.
/obj/machinery/door_timer/proc/arm_end() as null
	after(src, timer_duration, PROC_REF(timer_due), key = "end", clock = CLOCK_WORLD)

/// The time is up: the doors open and the timer resets. A timer with no power waits for it.
/obj/machinery/door_timer/proc/timer_due() as null
	if(!operable())
		after(src, MACHINE_SERVICE_INTERVAL, PROC_REF(timer_due), key = "end", clock = CLOCK_WORLD)
		return
	timer_end() // open doors, reset timer, clear status screen

// open/closedoor checks if door_timer has power, if so it checks if the
// linked door is open/closed (by density) then opens it/closes it.

// Closes and locks doors, power check
/obj/machinery/door_timer/proc/timer_start() as num
	if(!operable())
		return 0

	set_timing(TRUE)
	arm_end()
	redraw()

	for(var/obj/machinery/door/window/brigdoor/door as anything in brig_doors)
		if(door.density)
			continue
		door.close()

	for(var/obj/structure/closet/secure_closet/brig/C in targets)
		if(C.broken)
			continue
		if(C.opened && !C.close())
			continue
		C.force_lock(TRUE)
	return 1

/// Opens and unlocks doors, power check
/obj/machinery/door_timer/proc/timer_end(forced = FALSE as num) as num
	if(!operable())
		return 0

	set_timing(FALSE)
	cancel_after(src, "end")
	set_timer(0)

	for(var/obj/machinery/door/window/brigdoor/door as anything in brig_doors)
		if(!door.density)
			continue
		door.open()

	for(var/obj/structure/closet/secure_closet/brig/C in targets)
		if(C.broken)
			continue
		if(C.opened)
			continue
		C.force_lock(FALSE)

	return 1

/obj/machinery/door_timer/proc/time_left(seconds = FALSE as num) as num
	. = timing ? max(0, after_left(src, "end")) : timer_duration
	if(seconds)
		. /= 10

/obj/machinery/door_timer/proc/set_timer(value as num) as num
	var/new_time = clamp(value, 0, MAX_TIMER)
	. = new_time == timer_duration //return 1 on no change
	set_timer_duration(new_time)
	if(timer_duration && timing) // Setting it while active starts the time over
		arm_end()

/// The computed part of the window data.
/obj/machinery/door_timer/ui_data(datum/act/eval/A)
	var/list/data /*: list(text = null|num) */ = list()
	data["timing"] = !!timing
	data["time_left"] = time_left()
	data["max_time_left"] = MAX_TIMER
	data["flash_found"] = FALSE
	data["flash_charging"] = FALSE
	data["preset_short"] = PRESET_SHORT
	data["preset_medium"] = PRESET_MEDIUM
	data["preset_long"] = PRESET_LONG
	for(var/obj/machinery/flasher/F as anything in brig_flashers)
		data["flash_found"] = TRUE
		if(!COOLDOWN_FINISHED(F, flash_cooldown))
			data["flash_charging"] = TRUE
			break
	return data

/// Sets the time, in seconds.
/obj/machinery/door_timer/proc/ui_time(datum/act/op/A, new_time as num) as num
	if(isnum(new_time) && new_time)
		set_timer(new_time * 10)
	return OP_OK

/obj/machinery/door_timer/proc/ui_start(datum/act/op/A) as num
	timer_start()
	return OP_OK

/obj/machinery/door_timer/proc/ui_stop(datum/act/op/A) as num
	timer_end(forced = TRUE)
	return OP_OK

/obj/machinery/door_timer/proc/ui_flash(datum/act/op/A) as num
	for(var/obj/machinery/flasher/F as anything in brig_flashers)
		F.flash()
	return OP_OK

/// A preset is added to the time left.
/obj/machinery/door_timer/proc/ui_preset(datum/act/op/A, preset as text) as num
	var/preset_time = time_left()
	switch(preset)
		if("short")
			preset_time = PRESET_SHORT
		if("medium")
			preset_time = PRESET_MEDIUM
		if("long")
			preset_time = PRESET_LONG
	set_timer(timer_duration + preset_time)
	return OP_OK

/// What the timer shows: a dark frame without power, the blue screen when broken, else its cell and the time left while it counts.
/obj/machinery/door_timer/draw(datum/look/look)
	..()
	if(power_lost())
		look.state("frame")
		return
	look.state(initial(icon_state))
	if(broken_now())
		look.overlay(look_image('icons/obj/status_display.dmi', "ai_bsod"))
		return
	if(!timing)
		return
	var/disp2 = "[add_leading(num2text((shown_seconds / 60) % 60), 2, "0")]:[add_leading(num2text(shown_seconds % 60), 2, "0")]"
	if(length(disp2) > CHARS_PER_LINE)
		disp2 = "Error"
	look.overlay(look_maptext_image({"<div style="font-size:[FONT_SIZE];color:[FONT_COLOR];font:'[FONT_STYLE]';text-align:center;" valign="top">[uppertext(id)]<br>[uppertext(disp2)]</div>"}, initial(maptext_width), initial(maptext_height)))

/obj/machinery/door_timer/cell_1
	name = "Cell 1"
	id = "Cell 1"

/obj/machinery/door_timer/cell_2
	name = "Cell 2"
	id = "Cell 2"

/obj/machinery/door_timer/cell_3
	name = "Cell 3"
	id = "Cell 3"

/obj/machinery/door_timer/cell_4
	name = "Cell 4"
	id = "Cell 4"

/obj/machinery/door_timer/cell_5
	name = "Cell 5"
	id = "Cell 5"

/obj/machinery/door_timer/cell_6
	name = "Cell 6"
	id = "Cell 6"

/obj/machinery/door_timer/tactical_pet_storage // ition
	name = "Tactical Pet Storage"
	id = "tactical_pet_storage"
	desc = "Opens and Closes on a timer. This one seals away a tactical boost in morale."

#undef FONT_SIZE
#undef FONT_COLOR
#undef FONT_STYLE
#undef CHARS_PER_LINE

#undef PRESET_SHORT
#undef PRESET_MEDIUM
#undef PRESET_LONG

