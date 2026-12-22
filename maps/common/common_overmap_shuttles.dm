//Stargazer
/datum/shuttle/autodock/overmap/stargazer
	name = "Stargazer"
	warmup_time = 1
	current_location_tag = "stargazer_dock"
	transfer_berth_tag = "stargazer_dock" // its carrier hangar is walled on every side: no lane out (shuttle.dm, transfer_berth_tag)
	docking_controller_tag = "stargazer"
	shuttle_area = list(/area/shuttle/stargazer)
	fuel_consumption = 2
	move_direction = NORTH

/obj/effect/overmap/visitable/ship/landable/stargazer
	name = "Stargazer"
	desc = "Southern Cross' humanoid transport vessel."
	vessel_mass = 3000
	vessel_size = SHIP_SIZE_SMALL
	shuttle = "Stargazer"

/obj/machinery/computer/shuttle_control/explore/stargazer
	name = "flight operations console"
	shuttle_tag = "Stargazer"

//Baby_Mammoth
/datum/shuttle/autodock/overmap/baby_mammoth
	name = "Baby_mammoth"
	warmup_time = 5
	current_location_tag = "baby_mammoth_dock"
	transfer_berth_tag = "baby_mammoth_dock" // its carrier hangar is walled on every side: no lane out (shuttle.dm, transfer_berth_tag)
	docking_controller_tag = "baby_mammoth"
	shuttle_area = list(/area/shuttle/baby_mammoth)
	fuel_consumption = 2
	move_direction = NORTH

/obj/effect/overmap/visitable/ship/landable/baby_mammoth
	name = "Baby_mammoth"
	desc = "Southern Cross' humanoid exploration vessel."
	vessel_mass = 6000
	vessel_size = SHIP_SIZE_SMALL
	shuttle = "Baby_mammoth"

/obj/machinery/computer/shuttle_control/explore/baby_mammoth
	name = "flight operations console"
	shuttle_tag = "Baby_mammoth"

//Ursula
/datum/shuttle/autodock/overmap/ursula
	name = "Ursula"
	warmup_time = 2
	current_location_tag = "ursula_dock"
	transfer_berth_tag = "ursula_dock" // its carrier hangar is walled on every side: no lane out (shuttle.dm, transfer_berth_tag)
	docking_controller_tag = "ursula"
	shuttle_area = list(/area/shuttle/ursula)
	fuel_consumption = 2
	move_direction = NORTH

/obj/effect/overmap/visitable/ship/landable/ursula
	name = "Ursula"
	desc = "Southern Cross' humanoid science vessel."
	vessel_mass = 3500
	vessel_size = SHIP_SIZE_SMALL
	shuttle = "Ursula"

/obj/machinery/computer/shuttle_control/explore/ursula
	name = "flight operations console"
	shuttle_tag = "Ursula"

//Needle
/datum/shuttle/autodock/overmap/needle
	name = "Needle"
	warmup_time = 0
	current_location_tag = "needle_dock"
	transfer_berth_tag = "needle_dock" // its carrier hangar is walled on every side: no lane out (shuttle.dm, transfer_berth_tag)
	docking_controller_tag = "needle"
	shuttle_area = list(/area/shuttle/needle)
	fuel_consumption = 1
	move_direction = NORTH

/obj/effect/overmap/visitable/ship/landable/needle
	name = "Needle"
	desc = "Southern Cross' humanoid scouting vessel."
	vessel_mass = 1500
	vessel_size = SHIP_SIZE_SMALL
	shuttle = "Needle"

/obj/machinery/computer/shuttle_control/explore/needle
	name = "flight operations console"
	shuttle_tag = "Needle"

//Echidna
/datum/shuttle/autodock/overmap/echidna
	name = "Echidna"
	warmup_time = 4
	current_location_tag = "echidna_dock"
	transfer_berth_tag = "echidna_dock" // its carrier hangar is walled on every side: no lane out (shuttle.dm, transfer_berth_tag)
	docking_controller_tag = "echidna"
	shuttle_area = list(/area/shuttle/echidna)
	fuel_consumption = 2
	move_direction = NORTH

/obj/effect/overmap/visitable/ship/landable/echidna
	name = "Echidna"
	desc = "Southern Cross' humanoid mining vessel."
	vessel_mass = 5500
	vessel_size = SHIP_SIZE_SMALL
	shuttle = "Echidna"

/obj/machinery/computer/shuttle_control/explore/echidna
	name = "flight operations console"
	shuttle_tag = "Echidna"

//Spacebus
/datum/shuttle/autodock/overmap/spacebus
	name = "Space Bus"
	warmup_time = 4
	current_location_tag = "hangar_2"
	docking_controller_tag = "spacebus"
	shuttle_area = list(/area/shuttle/spacebus)
	fuel_consumption = 1
	move_direction = NORTH


/obj/machinery/computer/shuttle_control/explore/spacebus
	name = "flight operations console"
	shuttle_tag = "Space Bus"

//POI Junker
/datum/shuttle/autodock/overmap/junker
	name = "Junker"
	warmup_time = 4
	current_location_tag = "junkspawn"
	docking_controller_tag = "junker"
	shuttle_area = list(/area/shuttle/junker)
	fuel_consumption = 1
	move_direction = NORTH


/obj/machinery/computer/shuttle_control/explore/junker
	name = "flight operations console"
	shuttle_tag = "Junker"

