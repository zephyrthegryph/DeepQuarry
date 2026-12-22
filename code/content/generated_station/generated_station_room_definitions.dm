/// Placement vocabulary shared by room features, groups, and authored fragments.
/datum/generated_room_constraint
	var/hard = TRUE as num
	var/weight = 1 as num
	var/subject_id //: num|text|null
	var/target_id //: text|null
	var/radius = 0 as num
	var/utility_id //: text|null

/datum/generated_room_constraint/New(new_subject_id = null as num|text, new_target_id = null as text, new_hard = TRUE as num, new_weight = 1 as num)
	..()
	subject_id = new_subject_id
	target_id = new_target_id
	hard = new_hard
	weight = max(0, new_weight)

/datum/generated_room_constraint/against_wall
/datum/generated_room_constraint/in_corner
/datum/generated_room_constraint/faces_room
/datum/generated_room_constraint/faces_feature
/datum/generated_room_constraint/visible_from_entrance
/datum/generated_room_constraint/near_feature
/datum/generated_room_constraint/clear_radius
/datum/generated_room_constraint/clear_frontage
/datum/generated_room_constraint/requires_utility
/datum/generated_room_constraint/requires_access_path
/datum/generated_room_constraint/separated_from
/datum/generated_room_constraint/behind_access_boundary

/// One independently placeable object and the contracts needed to use it.
/datum/generated_room_feature
	var/id = "feature" as text
	var/atom_type //: path|null
	var/placement_kind = "floor" as text
	var/interaction_clearance = 0 as num
	var/weight = 1 as num
	var/list/constraints //: list(/datum/generated_room_constraint)
	var/list/utility_requirements //: list(text)
	var/list/variant_options //: list(path)

CAPABILITIES(/datum/generated_room_feature)
	owns_many(nameof(constraints))

/datum/generated_room_feature/New()
	..()
	for(var/datum/generated_room_constraint/built_constraint in build_constraints())
		rel_add(src, nameof(constraints), built_constraint)
	var/list/cached_utility_requirements /*: list(text) */ = TYPE_TABLE_GET(src, build_utility_requirements)
	utility_requirements = cached_utility_requirements
	variant_options = build_variant_options()


/datum/generated_room_feature/proc/build_constraints() as /list /*returns: list(/datum/generated_room_constraint)*/
	return list()

TYPE_TABLE_DECLARE(/datum/generated_room_feature, build_utility_requirements, list())

/datum/generated_room_feature/proc/build_variant_options() as /list /*returns: list(path /datum/generated_room_variant)*/
	return list()

/datum/generated_room_feature/surgery_table
	id = "surgery-table"
	atom_type = /obj/machinery/optable
	interaction_clearance = 1

/datum/generated_room_feature/surgery_table/build_constraints()
	return list(
		new /datum/generated_room_constraint/visible_from_entrance(id, null, FALSE, 3),
		new /datum/generated_room_constraint/clear_radius(id, null, TRUE, 1),
		new /datum/generated_room_constraint/requires_access_path(id),
	)

TYPE_TABLE(/datum/generated_room_feature/surgery_table, build_utility_requirements, list("power"))

/datum/generated_room_feature/operating_computer
	id = "operating-computer"
	atom_type = /obj/machinery/computer/operating
	placement_kind = "wall"

/datum/generated_room_feature/operating_computer/build_constraints()
	var/datum/generated_room_constraint/near_feature/near_table = new(id, "surgery-table", TRUE, 3)
	near_table.radius = 3
	return list(new /datum/generated_room_constraint/against_wall(id), near_table)

TYPE_TABLE(/datum/generated_room_feature/operating_computer, build_utility_requirements, list("power", "data"))

/datum/generated_room_feature/medical_storage
	id = "medical-storage"
	atom_type = /obj/structure/closet/secure_closet/medical1
	placement_kind = "wall"

/datum/generated_room_feature/medical_storage/build_constraints()
	return list(new /datum/generated_room_constraint/against_wall(id))

/datum/generated_room_feature/reception_desk
	id = "reception-desk"
	atom_type = /obj/structure/table

/datum/generated_room_feature/reception_desk/build_constraints()
	return list(new /datum/generated_room_constraint/visible_from_entrance(id, null, TRUE, 4))

/datum/generated_room_feature/reception_chair
	id = "reception-chair"
	atom_type = /obj/structure/bed/chair

/datum/generated_room_feature/reception_chair/build_constraints()
	return list(
		new /datum/generated_room_constraint/faces_feature(id, "reception-desk"),
		new /datum/generated_room_constraint/requires_access_path(id),
	)

/datum/generated_room_feature/waiting_chair
	id = "waiting-chair"
	atom_type = /obj/structure/bed/chair

/datum/generated_room_feature/waiting_chair/build_constraints()
	return list(
		new /datum/generated_room_constraint/faces_room(id),
		new /datum/generated_room_constraint/clear_frontage(id),
	)

/datum/generated_room_feature/work_table
	id = "work-table"
	atom_type = /obj/structure/table/standard

/datum/generated_room_feature/work_table/build_constraints()
	return list(new /datum/generated_room_constraint/requires_access_path(id))

/datum/generated_room_feature/work_chair
	id = "work-chair"
	atom_type = /obj/structure/bed/chair/office

/datum/generated_room_feature/work_chair/build_constraints()
	return list(new /datum/generated_room_constraint/faces_feature(id, "work-table"), new /datum/generated_room_constraint/clear_frontage(id))

/datum/generated_room_feature/operator_chair
	id = "operator-chair"
	atom_type = /obj/structure/bed/chair/office
	interaction_clearance = 1

/datum/generated_room_feature/operator_chair/build_constraints()
	return list(new /datum/generated_room_constraint/faces_room(id), new /datum/generated_room_constraint/clear_frontage(id))

/datum/generated_room_feature/communications_console
	id = "communications-console"
	atom_type = /obj/machinery/computer/communications
	placement_kind = "wall"

/datum/generated_room_feature/communications_console/build_constraints()
	return list(new /datum/generated_room_constraint/against_wall(id), new /datum/generated_room_constraint/requires_access_path(id))

/datum/generated_room_feature/security_console
	id = "security-console"
	atom_type = /obj/machinery/computer/security
	placement_kind = "wall"

/datum/generated_room_feature/security_console/build_constraints()
	return list(new /datum/generated_room_constraint/against_wall(id), new /datum/generated_room_constraint/requires_access_path(id))

/datum/generated_room_feature/recharger
	id = "equipment-recharger"
	atom_type = /obj/machinery/recharger
	placement_kind = "wall"

/datum/generated_room_feature/recharger/build_constraints()
	return list(new /datum/generated_room_constraint/against_wall(id), new /datum/generated_room_constraint/clear_frontage(id))

/datum/generated_room_feature/security_locker
	id = "security-locker"
	atom_type = /obj/structure/closet/secure_closet/security
	placement_kind = "wall"

/datum/generated_room_feature/security_locker/build_constraints()
	return list(new /datum/generated_room_constraint/against_wall(id), new /datum/generated_room_constraint/behind_access_boundary(id, "public-area"))

/datum/generated_room_feature/electrical_locker
	id = "electrical-locker"
	atom_type = /obj/structure/closet/secure_closet/engineering_electrical
	placement_kind = "wall"

/datum/generated_room_feature/electrical_locker/build_constraints()
	return list(new /datum/generated_room_constraint/against_wall(id), new /datum/generated_room_constraint/clear_frontage(id))

/datum/generated_room_feature/atmos_locker
	id = "atmospherics-locker"
	atom_type = /obj/structure/closet/secure_closet/engineering_welding
	placement_kind = "wall"

/datum/generated_room_feature/atmos_locker/build_constraints()
	return list(new /datum/generated_room_constraint/against_wall(id), new /datum/generated_room_constraint/clear_frontage(id))

/datum/generated_room_feature/patient_bed
	id = "patient-bed"
	atom_type = /obj/structure/bed
	placement_kind = "wall"

/datum/generated_room_feature/patient_bed/build_constraints()
	return list(new /datum/generated_room_constraint/against_wall(id), new /datum/generated_room_constraint/clear_frontage(id), new /datum/generated_room_constraint/requires_access_path(id))

/datum/generated_room_feature/sleeper
	id = "medical-sleeper"
	atom_type = /obj/machinery/sleeper
	placement_kind = "wall"

/datum/generated_room_feature/sleeper/build_constraints()
	return list(new /datum/generated_room_constraint/against_wall(id), new /datum/generated_room_constraint/clear_frontage(id))

/datum/generated_room_feature/iv_drip
	id = "iv-drip"
	atom_type = /obj/machinery/iv_drip
	interaction_clearance = 1

/datum/generated_room_feature/iv_drip/build_constraints()
	return list(new /datum/generated_room_constraint/clear_frontage(id), new /datum/generated_room_constraint/requires_access_path(id))

/datum/generated_room_feature/brig_bed
	id = "brig-bed"
	atom_type = /obj/structure/bed
	placement_kind = "wall"

/datum/generated_room_feature/brig_bed/build_constraints()
	return list(new /datum/generated_room_constraint/against_wall(id), new /datum/generated_room_constraint/behind_access_boundary(id, "security-desk"))

/datum/generated_room_feature/supply_console
	id = "supply-console"
	atom_type = /obj/machinery/computer/supplycomp
	placement_kind = "wall"

/datum/generated_room_feature/supply_console/build_constraints()
	return list(new /datum/generated_room_constraint/against_wall(id), new /datum/generated_room_constraint/requires_access_path(id))

/datum/generated_room_feature/cargo_locker
	id = "cargo-locker"
	atom_type = /obj/structure/closet/secure_closet/cargotech
	placement_kind = "wall"

/datum/generated_room_feature/cargo_locker/build_constraints()
	return list(new /datum/generated_room_constraint/against_wall(id), new /datum/generated_room_constraint/clear_frontage(id))

/datum/generated_room_feature/cargo_crate
	id = "cargo-crate"
	atom_type = /obj/structure/closet/crate
	placement_kind = "wall"

/datum/generated_room_feature/cargo_crate/build_constraints()
	return list(new /datum/generated_room_constraint/against_wall(id), new /datum/generated_room_constraint/requires_access_path(id))

/datum/generated_room_feature/internals_crate
	id = "internals-crate"
	atom_type = /obj/structure/closet/crate/internals
	placement_kind = "wall"

/datum/generated_room_feature/internals_crate/build_constraints()
	return list(new /datum/generated_room_constraint/against_wall(id), new /datum/generated_room_constraint/clear_frontage(id))

/datum/generated_room_feature/shuttle_seat
	id = "shuttle-seat"
	atom_type = /obj/structure/bed/chair/shuttle
	placement_kind = "wall"

/datum/generated_room_feature/shuttle_seat/build_constraints()
	return list(new /datum/generated_room_constraint/against_wall(id), new /datum/generated_room_constraint/faces_room(id), new /datum/generated_room_constraint/clear_frontage(id))

/// A functional arrangement whose member features are solved together.
/datum/generated_room_feature_group
	var/id = "group" as text
	var/list/feature_types //: list(path /datum/generated_room_feature)
	var/list/constraints //: list(/datum/generated_room_constraint)
	var/min_instances = 1 as num
	var/max_instances = 1 as num
	/// Approximate usable floor area supported by one complete activity cluster.
	var/tiles_per_instance = 0 as num

CAPABILITIES(/datum/generated_room_feature_group)
	owns_many(nameof(constraints))

/datum/generated_room_feature_group/New()
	..()
	var/list/cached_feature_types = TYPE_TABLE_GET(src, build_group_feature_types)
	feature_types = cached_feature_types
	for(var/datum/generated_room_constraint/built_constraint in build_constraints())
		rel_add(src, nameof(constraints), built_constraint)


TYPE_TABLE_DECLARE(/datum/generated_room_feature_group, build_group_feature_types, list())

/datum/generated_room_feature_group/proc/build_constraints() as /list /*returns: list(/datum/generated_room_constraint/separated_from)*/
	return list()

/datum/generated_room_feature_group/operating_theatre
	id = "operating-theatre"

TYPE_TABLE(/datum/generated_room_feature_group/operating_theatre, build_group_feature_types, list(/datum/generated_room_feature/surgery_table, /datum/generated_room_feature/operating_computer))

/datum/generated_room_feature_group/waiting_area
	id = "waiting-area"
	min_instances = 1
	max_instances = 3

TYPE_TABLE(/datum/generated_room_feature_group/waiting_area, build_group_feature_types, list(/datum/generated_room_feature/waiting_chair))

/datum/generated_room_feature_group/waiting_area/build_constraints()
	return list(new /datum/generated_room_constraint/separated_from(id, "staff-area", FALSE, 2))

/datum/generated_room_feature_group/command_desk
	id = "command-desk"
	max_instances = 3
	tiles_per_instance = 24

TYPE_TABLE(/datum/generated_room_feature_group/command_desk, build_group_feature_types, list(/datum/generated_room_feature/work_table, /datum/generated_room_feature/work_chair))

/datum/generated_room_feature_group/security_post
	id = "security-post"
	max_instances = 2
	tiles_per_instance = 30

TYPE_TABLE(/datum/generated_room_feature_group/security_post, build_group_feature_types, list(/datum/generated_room_feature/security_console, /datum/generated_room_feature/recharger, /datum/generated_room_feature/security_locker))

/datum/generated_room_feature_group/patient_bay
	id = "patient-bay"
	min_instances = 1
	max_instances = 4
	tiles_per_instance = 18

TYPE_TABLE(/datum/generated_room_feature_group/patient_bay, build_group_feature_types, list(/datum/generated_room_feature/patient_bed, /datum/generated_room_feature/sleeper, /datum/generated_room_feature/iv_drip))

/datum/generated_room_feature_group/cargo_stack
	id = "cargo-stack"
	min_instances = 2
	max_instances = 6
	tiles_per_instance = 12

TYPE_TABLE(/datum/generated_room_feature_group/cargo_stack, build_group_feature_types, list(/datum/generated_room_feature/cargo_crate))

/datum/generated_room_feature_group/berth_seating
	id = "berth-seating"
	min_instances = 2
	max_instances = 6
	tiles_per_instance = 12

TYPE_TABLE(/datum/generated_room_feature_group/berth_seating, build_group_feature_types, list(/datum/generated_room_feature/shuttle_seat))

/datum/generated_room_feature_group/workstation_bank
	id = "workstation-bank"
	min_instances = 1
	max_instances = 4
	tiles_per_instance = 20

TYPE_TABLE(/datum/generated_room_feature_group/workstation_bank, build_group_feature_types, list(/datum/generated_room_feature/work_table, /datum/generated_room_feature/work_chair))

/datum/generated_room_feature_group/communications_bank
	id = "communications-bank"
	min_instances = 1
	max_instances = 3
	tiles_per_instance = 24

TYPE_TABLE(/datum/generated_room_feature_group/communications_bank, build_group_feature_types, list(/datum/generated_room_feature/communications_console, /datum/generated_room_feature/operator_chair))

/datum/generated_room_feature_group/security_console_bank
	id = "security-console-bank"
	min_instances = 1
	max_instances = 3
	tiles_per_instance = 24

TYPE_TABLE(/datum/generated_room_feature_group/security_console_bank, build_group_feature_types, list(/datum/generated_room_feature/security_console, /datum/generated_room_feature/operator_chair))

/datum/generated_room_feature_group/engineering_bench
	id = "engineering-bench"
	min_instances = 1
	max_instances = 3
	tiles_per_instance = 24

TYPE_TABLE(/datum/generated_room_feature_group/engineering_bench, build_group_feature_types, list(/datum/generated_room_feature/work_table, /datum/generated_room_feature/recharger, /datum/generated_room_feature/electrical_locker))

/datum/generated_room_feature_group/atmospherics_bench
	id = "atmospherics-bench"
	min_instances = 1
	max_instances = 3
	tiles_per_instance = 24

TYPE_TABLE(/datum/generated_room_feature_group/atmospherics_bench, build_group_feature_types, list(/datum/generated_room_feature/work_table, /datum/generated_room_feature/recharger, /datum/generated_room_feature/atmos_locker))

/datum/generated_room_feature_group/medical_storage_bank
	id = "medical-storage-bank"
	min_instances = 1
	max_instances = 4
	tiles_per_instance = 18

TYPE_TABLE(/datum/generated_room_feature_group/medical_storage_bank, build_group_feature_types, list(/datum/generated_room_feature/medical_storage))

/datum/generated_room_feature_group/electrical_storage_bank
	id = "electrical-storage-bank"
	min_instances = 1
	max_instances = 4
	tiles_per_instance = 18

TYPE_TABLE(/datum/generated_room_feature_group/electrical_storage_bank, build_group_feature_types, list(/datum/generated_room_feature/electrical_locker))

/datum/generated_room_feature_group/security_storage_bank
	id = "security-storage-bank"
	min_instances = 1
	max_instances = 4
	tiles_per_instance = 18

TYPE_TABLE(/datum/generated_room_feature_group/security_storage_bank, build_group_feature_types, list(/datum/generated_room_feature/security_locker))

/datum/generated_room_feature_group/brig_bunks
	id = "brig-bunks"
	min_instances = 1
	max_instances = 4
	tiles_per_instance = 16

TYPE_TABLE(/datum/generated_room_feature_group/brig_bunks, build_group_feature_types, list(/datum/generated_room_feature/brig_bed))

/datum/generated_room_feature_group/cargo_workstation
	id = "cargo-workstation"
	min_instances = 1
	max_instances = 3
	tiles_per_instance = 24

TYPE_TABLE(/datum/generated_room_feature_group/cargo_workstation, build_group_feature_types, list(/datum/generated_room_feature/work_table, /datum/generated_room_feature/operator_chair, /datum/generated_room_feature/cargo_crate))

/// Connection exposed by a fragment to its containing room.
/datum/generated_room_fragment_socket
	var/id //: num|text|null
	var/kind = "access" as text
	var/edge = NORTH as num|null
	var/offset = 1 as num
	var/required = TRUE as num

/datum/generated_room_fragment_socket/New(new_id as num|text, new_kind = "access" as text, new_edge = NORTH as num, new_offset = 1 as num, new_required = TRUE as num)
	..()
	id = new_id
	kind = new_kind
	edge = new_edge
	offset = new_offset
	required = new_required

/// Metadata for a small authored arrangement embedded inside a generated shell.
/datum/generated_room_fragment
	var/id = "fragment" as text
	var/template_path //: text|null
	var/width = 1 as num
	var/height = 1 as num
	var/allow_rotation = TRUE as num
	var/allow_mirroring = FALSE as num
	var/anchor_kind = "wall" as text
	var/anchor_edge = 0 as num|null
	var/list/sockets //: list(/datum/generated_room_fragment_socket)
	var/list/constraints //: list(/datum/generated_room_constraint)
	var/list/occupied_offsets //: list(list(num))

CAPABILITIES(/datum/generated_room_fragment)
	owns_many(nameof(constraints))
	owns_many(nameof(sockets))

/datum/generated_room_fragment/New()
	..()
	for(var/datum/generated_room_fragment_socket/built_socket in build_sockets())
		rel_add(src, nameof(sockets), built_socket)
	for(var/datum/generated_room_constraint/built_constraint in build_constraints())
		rel_add(src, nameof(constraints), built_constraint)
	var/list/cached_occupied_offsets /*: list(list(num)) */ = TYPE_TABLE_GET(src, build_occupied_offsets)
	occupied_offsets = cached_occupied_offsets


/datum/generated_room_fragment/proc/build_sockets() as /list /*returns: list(/datum/generated_room_fragment_socket)*/
	return list()

/datum/generated_room_fragment/proc/build_constraints() as /list /*returns: list(/datum/generated_room_constraint)*/
	return list()

/// Every tile of the fragment's width x height footprint (the default occupied offsets).
TYPE_TABLE_DECLARE(/datum/generated_room_fragment, build_occupied_offsets, generated_room_fragment_grid_offsets(width, height)) //: list(path = list(list(num)))

/proc/generated_room_fragment_grid_offsets(width as num, height as num) as /list /*returns: list(list(num))*/
	var/list/offsets /*: list(list(num)) */ = list()
	for(var/x in 1 to width)
		for(var/y in 1 to height)
			offsets += list(list(x, y))
	return offsets

/// Atom types contributed by an authored fragment for composition/diversity
/// validation. Map-backed fragments may leave this empty when their contents
/// are not statically described.
/datum/generated_room_fragment/proc/composition_atom_types() as /list /*returns: list(path)*/
	return list()

/// Fragments reserve and score their footprint even when their authored map is unavailable.
/datum/generated_room_fragment/proc/materialize(turf/origin, rotation as num, mirrored as num, datum/generated_station_materialization/owner) as num
	if(!origin || !owner || !template_path || rotation || mirrored)
		return FALSE
	var/list/existing /*: list(/atom/movable = num) */ = list()
	for(var/turf/T in block(origin, locate(origin.x + width - 1, origin.y + height - 1, origin.z)))
		for(var/atom/movable/movable in contents_of(T))
			existing[movable] = TRUE
	var/datum/map_template/template = new(template_path, "generated room fragment [id]", TRUE)
	if(template.width != width || template.height != height)
		spent(template)
		return FALSE
	template.load(origin)
	var/created = FALSE
	for(var/turf/T in block(origin, locate(origin.x + width - 1, origin.y + height - 1, origin.z)))
		for(var/atom/movable/movable in contents_of(T))
			if(existing[movable])
				continue
			// A door is owned as a door; register_furnishing() then only lists it (it skips what is owned).
			if(istype(movable, /obj/machinery/door))
				rel_add(owner, nameof(owner.doors), movable)
			owner.register_furnishing(movable)
			created = TRUE
	spent(template)
	return created

/datum/generated_room_fragment/reception_corner
	id = "reception-corner"
	width = 5
	height = 4
	allow_rotation = FALSE
	allow_mirroring = FALSE
	anchor_kind = "corner"
	// The desk backs onto the north wall while its public sockets face south
	// into the room's clear circulation zone.
	anchor_edge = NORTH

/datum/generated_room_fragment/reception_corner/build_sockets()
	return list(
		new /datum/generated_room_fragment_socket("public-frontage", "circulation", SOUTH, 2),
		new /datum/generated_room_fragment_socket("staff-door", "access", SOUTH, 2),
		new /datum/generated_room_fragment_socket("power", "utility", NORTH, 3),
	)

TYPE_TABLE(/datum/generated_room_fragment/reception_corner, build_occupied_offsets, list(list(2, 2), list(3, 2), list(4, 2), list(3, 3)))

/datum/generated_room_fragment/reception_corner/materialize(turf/origin, rotation as num, mirrored as num, datum/generated_station_materialization/owner)
	if(!origin || !owner || rotation || mirrored)
		return FALSE
	var/turf/left_desk = locate(origin.x + 1, origin.y + 1, origin.z)
	var/turf/center_desk = locate(origin.x + 2, origin.y + 1, origin.z)
	var/turf/right_desk = locate(origin.x + 3, origin.y + 1, origin.z)
	var/turf/seat_turf = locate(origin.x + 2, origin.y + 2, origin.z)
	if(!left_desk || !center_desk || !right_desk || !seat_turf)
		return FALSE
	owner.register_furnishing(new /obj/structure/table/standard(left_desk))
	owner.register_furnishing(new /obj/structure/table/standard(center_desk))
	owner.register_furnishing(new /obj/structure/table/standard(right_desk))
	var/obj/structure/bed/chair/office/seat = new(seat_turf)
	seat.set_dir(SOUTH)
	owner.register_furnishing(seat)
	var/turf/access_turf = locate(origin.x + 4, origin.y + 1, origin.z)
	if(!access_turf)
		return FALSE
	var/obj/machinery/door/window/access = new(access_turf)
	access.set_dir(EAST)
	rel_add(owner, nameof(owner.doors), access)
	owner.register_furnishing(access)
	return TRUE

/datum/generated_room_fragment/reception_corner/build_constraints()
	return list(
		new /datum/generated_room_constraint/in_corner(id),
		new /datum/generated_room_constraint/visible_from_entrance(id),
		new /datum/generated_room_constraint/clear_frontage(id),
	)

/// A complete operator position reused by control, monitoring, and dispatch rooms.
/datum/generated_room_fragment/operator_nook
	id = "operator-nook"
	width = 4
	height = 3
	allow_rotation = FALSE
	anchor_kind = "wall"
	anchor_edge = NORTH

TYPE_TABLE(/datum/generated_room_fragment/operator_nook, build_occupied_offsets, list(list(2, 1), list(3, 1), list(2, 2), list(3, 2)))

/datum/generated_room_fragment/operator_nook/materialize(turf/origin, rotation as num, mirrored as num, datum/generated_station_materialization/owner)
	if(!origin || !owner || rotation || mirrored)
		return FALSE
	var/turf/left = locate(origin.x + 1, origin.y, origin.z)
	var/turf/right = locate(origin.x + 2, origin.y, origin.z)
	var/turf/left_seat = locate(origin.x + 1, origin.y + 1, origin.z)
	var/turf/right_seat = locate(origin.x + 2, origin.y + 1, origin.z)
	if(!left || !right || !left_seat || !right_seat)
		return FALSE
	owner.register_furnishing(new /obj/machinery/computer/security(left))
	owner.register_furnishing(new /obj/machinery/computer/communications(right))
	var/obj/structure/bed/chair/office/first_chair = new(left_seat)
	first_chair.set_dir(NORTH)
	owner.register_furnishing(first_chair)
	var/obj/structure/bed/chair/office/second_chair = new(right_seat)
	second_chair.set_dir(NORTH)
	owner.register_furnishing(second_chair)
	return TRUE

/// Compact treatment cluster with a bed, IV stand, and accessible medical storage.
/datum/generated_room_fragment/treatment_bay
	id = "treatment-bay"
	width = 4
	height = 4
	allow_rotation = FALSE
	anchor_kind = "wall"
	anchor_edge = NORTH

TYPE_TABLE(/datum/generated_room_fragment/treatment_bay, build_occupied_offsets, list(list(1, 1), list(2, 1), list(3, 1), list(2, 2)))

/datum/generated_room_fragment/treatment_bay/materialize(turf/origin, rotation as num, mirrored as num, datum/generated_station_materialization/owner)
	if(!origin || !owner || rotation || mirrored)
		return FALSE
	owner.register_furnishing(new /obj/structure/closet/secure_closet/medical1(origin))
	owner.register_furnishing(new /obj/structure/bed(locate(origin.x + 1, origin.y, origin.z)))
	owner.register_furnishing(new /obj/machinery/iv_drip(locate(origin.x + 2, origin.y, origin.z)))
	owner.register_furnishing(new /obj/machinery/sleeper(locate(origin.x + 1, origin.y + 1, origin.z)))
	return TRUE

/// Dense storage/loading motif used by cargo, equipment, and secure stores.
/datum/generated_room_fragment/storage_bay
	id = "storage-bay"
	width = 4
	height = 3
	allow_rotation = FALSE
	anchor_kind = "wall"
	anchor_edge = NORTH

TYPE_TABLE(/datum/generated_room_fragment/storage_bay, build_occupied_offsets, list(list(1, 1), list(2, 1), list(3, 1), list(3, 2)))

/datum/generated_room_fragment/storage_bay/materialize(turf/origin, rotation as num, mirrored as num, datum/generated_station_materialization/owner)
	if(!origin || !owner || rotation || mirrored)
		return FALSE
	owner.register_furnishing(new /obj/structure/closet/crate(origin))
	owner.register_furnishing(new /obj/structure/closet/crate(locate(origin.x + 1, origin.y, origin.z)))
	owner.register_furnishing(new /obj/structure/closet/crate/internals(locate(origin.x + 2, origin.y, origin.z)))
	owner.register_furnishing(new /obj/machinery/recharger(locate(origin.x + 2, origin.y + 1, origin.z)))
	return TRUE

/// Content modifier selected by station faction and architectural style.
/datum/generated_room_variant
	var/id = "default" as text
	var/list/faction_ids //: list(text)
	var/list/style_ids //: list(text)
	var/weight = 1 as num
	var/list/added_feature_types //: list(path /datum/generated_room_feature)
	var/list/removed_feature_ids //: list(text)
	var/list/added_group_types //: list(path /datum/generated_room_feature_group)
	var/list/added_fragment_types //: list(path /datum/generated_room_fragment)

/datum/generated_room_variant/New()
	..()
	var/list/cached_faction_ids /*: list(text) */ = TYPE_TABLE_GET(src, build_faction_ids)
	faction_ids = cached_faction_ids
	var/list/cached_style_ids /*: list(text) */ = TYPE_TABLE_GET(src, build_style_ids)
	style_ids = cached_style_ids
	added_feature_types = build_added_feature_types()
	removed_feature_ids = build_removed_feature_ids()
	added_group_types = build_added_group_types()
	added_fragment_types = build_added_fragment_types()

TYPE_TABLE_DECLARE(/datum/generated_room_variant, build_faction_ids, list())

TYPE_TABLE_DECLARE(/datum/generated_room_variant, build_style_ids, list())

/datum/generated_room_variant/proc/build_added_feature_types() as /list /*returns: list(path)*/
	return list()

/datum/generated_room_variant/proc/build_removed_feature_ids() as /list /*returns: list(text)*/
	return list()

/datum/generated_room_variant/proc/build_added_group_types() as /list /*returns: list(path)*/
	return list()

/datum/generated_room_variant/proc/build_added_fragment_types() as /list /*returns: list(path)*/
	return list()

/datum/generated_room_variant/proc/matches(faction_id as text, style_id as text) as num
	return (!length(faction_ids) || (faction_id in faction_ids)) && (!length(style_ids) || (style_id in style_ids))

/datum/generated_room_variant/sterile_research
	id = "sterile-research"
	weight = 3

TYPE_TABLE(/datum/generated_room_variant/sterile_research, build_faction_ids, list("research", "corporate"))

TYPE_TABLE(/datum/generated_room_variant/sterile_research, build_style_ids, list("sterile"))

/datum/generated_room_variant/salvage_industrial
	id = "salvage-industrial"
	weight = 2

TYPE_TABLE(/datum/generated_room_variant/salvage_industrial, build_faction_ids, list("salvage"))

TYPE_TABLE(/datum/generated_room_variant/salvage_industrial, build_style_ids, list("industrial"))

/// Deterministic, geometry-independent content request consumed by a room solver.
/datum/generated_room_content_plan
	var/definition_id as text|null
	var/variant_id = "default" as text
	var/list/feature_types //: list(path /datum/generated_room_feature)
	var/list/group_types //: list(path)
	var/list/fragment_types //: list(path /datum/generated_room_fragment)

/datum/generated_room_content_plan/New()
	..()
	feature_types = list()
	group_types = list()
	fragment_types = list()

/// Visual language for a generated room, independent of its functional contents.
/datum/generated_room_style
	var/floor_type = /turf/simulated/floor/tiled //: path
	var/accent_color = COLOR_WHITE as text
	var/aesthetic_id = "general" as text
	var/trim_density = 0.18 as num
	var/decoration_density = 0.14 as num

/datum/generated_room_style/proc/is_valid() as num|text
	return ispath(floor_type, /turf/simulated/floor) && accent_color && aesthetic_id && trim_density >= 0 && trim_density <= 1 && decoration_density >= 0 && decoration_density <= 1

/datum/generated_room_style/command
	floor_type = /turf/simulated/floor/tiled/neutral
	accent_color = COLOR_COMMAND_BLUE
	aesthetic_id = "command"
	decoration_density = 0.18

/datum/generated_room_style/ai
	floor_type = /turf/simulated/floor/tiled/techfloor/grid
	accent_color = COLOR_CYAN_BLUE
	aesthetic_id = "ai"
	trim_density = 0.28
	decoration_density = 0.12

/datum/generated_room_style/ai/support
	floor_type = /turf/simulated/floor/tiled/techfloor
	aesthetic_id = "ai-support"

/datum/generated_room_style/security
	floor_type = /turf/simulated/floor/tiled/dark
	accent_color = COLOR_RED_GRAY
	aesthetic_id = "security"
	decoration_density = 0.16

/datum/generated_room_style/security/brig
	floor_type = /turf/simulated/floor/tiled/red
	aesthetic_id = "security-brig"

/datum/generated_room_style/medical
	floor_type = /turf/simulated/floor/tiled/white
	accent_color = COLOR_BLUE_GRAY
	aesthetic_id = "medical"
	decoration_density = 0.18

/datum/generated_room_style/engineering
	floor_type = /turf/simulated/floor/tiled/eris/steel/techfloor
	accent_color = COLOR_DARK_ORANGE
	aesthetic_id = "engineering"
	trim_density = 0.25
	decoration_density = 0.16

/datum/generated_room_style/engineering/atmospherics
	floor_type = /turf/simulated/floor/tiled/steel_grid
	aesthetic_id = "engineering-atmospherics"

/datum/generated_room_style/cargo
	floor_type = /turf/simulated/floor/tiled/eris/steel/cargo
	accent_color = COLOR_YELLOW_GRAY
	aesthetic_id = "cargo"
	trim_density = 0.24
	decoration_density = 0.17

/datum/generated_room_style/cargo/processing
	floor_type = /turf/simulated/floor/tiled/steel_grid
	aesthetic_id = "cargo-processing"

/datum/generated_room_style/docking
	floor_type = /turf/simulated/floor/tiled/eris/steel/panels
	accent_color = COLOR_DARK_GUNMETAL
	aesthetic_id = "docking"
	decoration_density = 0.15

/datum/generated_room_style/docking/control
	floor_type = /turf/simulated/floor/tiled
	aesthetic_id = "docking-control"

/// Functional contract used to synthesize one room inside an authored shell.
/datum/generated_room_definition
	var/id = "room" as text
	var/name = "Generated Room" as text
	var/min_width = 5 as num
	var/max_width = 12 as num
	var/min_height = 5 as num
	var/max_height = 12 as num
	var/ideal_usable_tiles = 36 as num
	var/min_short_side = 3 as num
	var/max_aspect_ratio_millis = 3000 as num
	var/requires_center_activity = FALSE as num
	var/min_entrances = 1 as num
	var/max_entrances = 2 as num
	var/density_min = 0.12 as num
	var/density_max = 0.42 as num
	var/wall_utilization_target = 0.35 as num
	var/circulation_min = 0.25 as num
	var/allow_narrow_irregular = FALSE as num
	var/list/required_features //: list(path /datum/generated_room_feature)
	var/list/required_groups //: list(path /datum/generated_room_feature_group)
	var/list/optional_groups //: list(path /datum/generated_room_feature_group/waiting_area)
	var/list/fragment_options //: list(path /datum/generated_room_fragment)
	var/list/constraints //: list(/datum/generated_room_constraint)
	var/list/variant_options //: list(path /datum/generated_room_variant)
	var/datum/generated_room_style/room_style

CAPABILITIES(/datum/generated_room_definition)
	owns_one(nameof(room_style), /datum/generated_room_style)
	owns_many(nameof(constraints))

/datum/generated_room_definition/New()
	..()
	var/list/cached_required_features = TYPE_TABLE_GET(src, build_required_features)
	required_features = cached_required_features
	var/list/cached_required_groups = TYPE_TABLE_GET(src, build_required_groups)
	required_groups = cached_required_groups
	var/list/cached_optional_groups /*: list(path /datum/generated_room_feature_group/waiting_area) */ = TYPE_TABLE_GET(src, build_optional_groups)
	optional_groups = cached_optional_groups
	var/list/cached_fragment_options /*: list(path /datum/generated_room_fragment/reception_corner) */ = TYPE_TABLE_GET(src, build_fragment_options)
	fragment_options = cached_fragment_options
	for(var/datum/generated_room_constraint/built_constraint in build_constraints())
		rel_add(src, nameof(constraints), built_constraint)
	var/list/cached_variant_options /*: list(path /datum/generated_room_variant/salvage_industrial|path /datum/generated_room_variant/sterile_research) */ = TYPE_TABLE_GET(src, build_variant_options)
	variant_options = cached_variant_options
	rel_set(src, nameof(room_style), build_room_style())


TYPE_TABLE_DECLARE(/datum/generated_room_definition, build_required_features, list())

TYPE_TABLE_DECLARE(/datum/generated_room_definition, build_required_groups, list())

TYPE_TABLE_DECLARE(/datum/generated_room_definition, build_optional_groups, list())

TYPE_TABLE_DECLARE(/datum/generated_room_definition, build_fragment_options, list())

/datum/generated_room_definition/proc/build_constraints() as /list /*returns: list(/datum/generated_room_constraint/behind_access_boundary|/datum/generated_room_constraint/requires_utility)*/
	return list()

TYPE_TABLE_DECLARE(/datum/generated_room_definition, build_variant_options, list())

/datum/generated_room_definition/proc/build_room_style() as /datum/generated_room_style
	return new /datum/generated_room_style

/datum/generated_room_definition/proc/is_contract_valid() as num|text
	if(!id || min_width < 3 || min_height < 3 || max_width < min_width || max_height < min_height)
		return FALSE
	if(ideal_usable_tiles <= 0 || ideal_usable_tiles > max_width * max_height || min_short_side < 3 || max_aspect_ratio_millis < 1000)
		return FALSE
	if(min_entrances < 1 || max_entrances < min_entrances)
		return FALSE
	if(density_min < 0 || density_max > 1 || density_max < density_min)
		return FALSE
	return circulation_min >= 0 && circulation_min <= 1 && wall_utilization_target >= 0 && wall_utilization_target <= 1 && room_style?.is_valid()

/// Returns whether an inclusive room footprint obeys this program's geometry contract.
/datum/generated_room_definition/proc/accepts_dimensions(width as num, height as num) as num
	var/grid_slack = 3
	var/direct = width >= min_width - 1 && width <= max_width + grid_slack && height >= min_height - 1 && height <= max_height + grid_slack
	var/rotated = height >= min_width - 1 && height <= max_width + grid_slack && width >= min_height - 1 && width <= max_height + grid_slack
	return direct || rotated

/// Prefers balanced footprints near the center of the authored size range.
/datum/generated_room_definition/proc/dimension_score(width as num, height as num) as num
	if(!accepts_dimensions(width, height))
		return -1
	var/ideal_width = (min_width + max_width) / 2
	var/ideal_height = (min_height + max_height) / 2
	return 100 - abs(width - ideal_width) - abs(height - ideal_height) - abs(width - height) * 0.25

/datum/generated_room_definition/proc/build_content_plan(seed as num, faction_id as text, style_id as text) as /datum/generated_room_content_plan
	var/datum/generated_room_content_plan/plan = new
	plan.definition_id = id
	plan.feature_types = required_features.Copy()
	plan.group_types = required_groups.Copy()
	var/cohesive_fragment = FALSE
	// Every authored room receives one cohesive motif. The solver may reject a
	// footprint that cannot preserve the motif and its circulation contract;
	// Rust should have assigned that program to compatible geometry instead.
	if(length(fragment_options))
		var/datum/generated_station_prng/fragment_prng = new(seed + 3571)
		var/fragment_type = fragment_options[fragment_prng.next_range(1, length(fragment_options))]
		LAZYADD(plan.fragment_types, fragment_type)
		if(ispath(fragment_type, /datum/generated_room_fragment/activity_motif))
			cohesive_fragment = TRUE
			var/datum/generated_room_fragment/activity_motif/motif = new fragment_type
			for(var/required_type in plan.feature_types.Copy())
				var/datum/generated_room_feature/required_feature = new required_type
				for(var/motif_type in motif.feature_types)
					var/datum/generated_room_feature/motif_feature = new motif_type
					if(motif_feature.atom_type == required_feature.atom_type)
						if(plan.feature_types)
							plan.feature_types -= required_type
					spent(motif_feature)
				spent(required_feature)
			spent(motif)
		spent(fragment_prng)
	var/list/matches /*: list(/datum/generated_room_variant) */ = list()
	var/total_weight = 0
	for(var/variant_type in variant_options)
		var/datum/generated_room_variant/variant = new variant_type
		if(variant.matches(faction_id, style_id) && variant.weight > 0)
			matches += variant
			total_weight += variant.weight
		else
			spent(variant)
	if(total_weight)
		var/datum/generated_station_prng/prng = new(seed)
		var/roll = prng.next_range(1, total_weight)
		spent(prng)
		for(var/datum/generated_room_variant/variant in matches)
			roll -= variant.weight
			if(roll > 0)
				continue
			plan.variant_id = variant.id
			LAZYOR(plan.feature_types, variant.added_feature_types)
			LAZYOR(plan.group_types, variant.added_group_types)
			LAZYOR(plan.fragment_types, variant.added_fragment_types)
			break
	QDEL_LIST(matches)
	if(length(optional_groups) && !cohesive_fragment)
		var/datum/generated_station_prng/optional_prng = new(seed + 7919)
		var/optional_group = optional_groups[optional_prng.next_range(1, length(optional_groups))]
		LAZYOR(plan.group_types, optional_group)
		spent(optional_prng)
	return plan

/datum/generated_room_definition/surgery
	id = "medical-surgery"
	name = "Surgery"
	min_width = 7
	max_width = 11
	min_height = 7
	max_height = 12
	density_min = 0.16
	density_max = 0.38

TYPE_TABLE(/datum/generated_room_definition/surgery, build_required_features, list(/datum/generated_room_feature/medical_storage, /datum/generated_room_feature/sleeper))

TYPE_TABLE(/datum/generated_room_definition/surgery, build_required_groups, list(/datum/generated_room_feature_group/operating_theatre, /datum/generated_room_feature_group/medical_storage_bank))

TYPE_TABLE(/datum/generated_room_definition/surgery, build_variant_options, list(/datum/generated_room_variant/sterile_research, /datum/generated_room_variant/salvage_industrial))

/datum/generated_room_definition/surgery/build_room_style()
	return new /datum/generated_room_style/medical

/datum/generated_room_definition/surgery/dedicated
	id = "medical-dedicated-surgery"
	name = "Surgical Theatre"

/datum/generated_room_definition/reception
	id = "public-reception"
	name = "Reception"
	min_width = 8
	max_width = 13
	min_height = 6
	max_height = 12
	density_min = 0.18
	density_max = 0.45

TYPE_TABLE(/datum/generated_room_definition/reception, build_required_features, list(/datum/generated_room_feature/reception_desk, /datum/generated_room_feature/reception_chair))

TYPE_TABLE(/datum/generated_room_definition/reception, build_optional_groups, list(/datum/generated_room_feature_group/waiting_area))

TYPE_TABLE(/datum/generated_room_definition/reception, build_fragment_options, list(/datum/generated_room_fragment/reception_corner))

/datum/generated_room_definition/reception/build_constraints()
	return list(new /datum/generated_room_constraint/behind_access_boundary("staff-area", "public-area"))

/datum/generated_room_definition/command_operations
	id = "command-operations"
	name = "Command Operations"
	min_width = 6
	max_width = 10
	min_height = 6
	density_min = 0.16
	density_max = 0.4

TYPE_TABLE(/datum/generated_room_definition/command_operations, build_required_groups, list(/datum/generated_room_feature_group/command_desk, /datum/generated_room_feature_group/communications_bank))

TYPE_TABLE(/datum/generated_room_definition/command_operations, build_optional_groups, list(/datum/generated_room_feature_group/waiting_area))

TYPE_TABLE(/datum/generated_room_definition/command_operations, build_fragment_options, list(/datum/generated_room_fragment/reception_corner))

TYPE_TABLE(/datum/generated_room_definition/command_operations, build_variant_options, list(/datum/generated_room_variant/sterile_research, /datum/generated_room_variant/salvage_industrial))

/datum/generated_room_definition/command_operations/build_room_style()
	return new /datum/generated_room_style/command

/datum/generated_room_definition/command_communications
	id = "command-communications"
	name = "Communications Center"
	density_min = 0.14
	density_max = 0.38

TYPE_TABLE(/datum/generated_room_definition/command_communications, build_required_features, list(/datum/generated_room_feature/internals_crate))

TYPE_TABLE(/datum/generated_room_definition/command_communications, build_required_groups, list(/datum/generated_room_feature_group/communications_bank, /datum/generated_room_feature_group/workstation_bank))

/datum/generated_room_definition/command_communications/build_room_style()
	return new /datum/generated_room_style/command

/datum/generated_room_definition/ai_core
	id = "ai-core"
	name = "AI Core Control"
	density_min = 0.12
	density_max = 0.34

TYPE_TABLE(/datum/generated_room_definition/ai_core, build_required_features, list(/datum/generated_room_feature/recharger))

TYPE_TABLE(/datum/generated_room_definition/ai_core, build_required_groups, list(/datum/generated_room_feature_group/security_console_bank, /datum/generated_room_feature_group/electrical_storage_bank))

/datum/generated_room_definition/ai_core/build_constraints()
	return list(new /datum/generated_room_constraint/behind_access_boundary("ai-control", "public-area"), new /datum/generated_room_constraint/requires_utility("ai-control", null, TRUE, 1))

/datum/generated_room_definition/ai_core/build_room_style()
	return new /datum/generated_room_style/ai

/datum/generated_room_definition/ai_support
	id = "ai-support"
	name = "AI Support"
	density_min = 0.14
	density_max = 0.38

TYPE_TABLE(/datum/generated_room_definition/ai_support, build_required_features, list(/datum/generated_room_feature/recharger))

TYPE_TABLE(/datum/generated_room_definition/ai_support, build_required_groups, list(/datum/generated_room_feature_group/engineering_bench, /datum/generated_room_feature_group/electrical_storage_bank))

/datum/generated_room_definition/ai_support/build_room_style()
	return new /datum/generated_room_style/ai/support

/datum/generated_room_definition/security_operations
	id = "security-operations"
	name = "Security Operations"
	density_min = 0.18
	density_max = 0.45

TYPE_TABLE(/datum/generated_room_definition/security_operations, build_required_groups, list(/datum/generated_room_feature_group/security_post, /datum/generated_room_feature_group/security_console_bank, /datum/generated_room_feature_group/workstation_bank))

/datum/generated_room_definition/security_operations/build_room_style()
	return new /datum/generated_room_style/security

/datum/generated_room_definition/security_brig
	id = "security-brig"
	name = "Brig"
	density_min = 0.12
	density_max = 0.36

TYPE_TABLE(/datum/generated_room_definition/security_brig, build_required_features, list(/datum/generated_room_feature/work_table))

TYPE_TABLE(/datum/generated_room_definition/security_brig, build_required_groups, list(/datum/generated_room_feature_group/brig_bunks, /datum/generated_room_feature_group/security_console_bank))

/datum/generated_room_definition/security_brig/build_constraints()
	return list(new /datum/generated_room_constraint/behind_access_boundary("cell", "security-desk"))

/datum/generated_room_definition/security_brig/build_room_style()
	return new /datum/generated_room_style/security/brig

/datum/generated_room_definition/medical_ward
	id = "medical-ward"
	name = "Patient Ward"
	density_min = 0.15
	density_max = 0.4

TYPE_TABLE(/datum/generated_room_definition/medical_ward, build_required_groups, list(/datum/generated_room_feature_group/patient_bay, /datum/generated_room_feature_group/medical_storage_bank))

TYPE_TABLE(/datum/generated_room_definition/medical_ward, build_required_features, list(/datum/generated_room_feature/medical_storage))

/datum/generated_room_definition/medical_ward/build_room_style()
	return new /datum/generated_room_style/medical

/datum/generated_room_definition/engineering_power
	id = "engineering-power"
	name = "Power Control"
	density_min = 0.16
	density_max = 0.42

TYPE_TABLE(/datum/generated_room_definition/engineering_power, build_required_features, list(/datum/generated_room_feature/recharger))

TYPE_TABLE(/datum/generated_room_definition/engineering_power, build_required_groups, list(/datum/generated_room_feature_group/engineering_bench, /datum/generated_room_feature_group/electrical_storage_bank))

/datum/generated_room_definition/engineering_power/build_constraints()
	return list(new /datum/generated_room_constraint/requires_utility("power-control", null, TRUE, 1))

/datum/generated_room_definition/engineering_power/build_room_style()
	return new /datum/generated_room_style/engineering

/datum/generated_room_definition/engineering_atmospherics
	id = "engineering-atmospherics"
	name = "Atmospherics Workshop"
	density_min = 0.15
	density_max = 0.42

TYPE_TABLE(/datum/generated_room_definition/engineering_atmospherics, build_required_features, list(/datum/generated_room_feature/internals_crate))

TYPE_TABLE(/datum/generated_room_definition/engineering_atmospherics, build_required_groups, list(/datum/generated_room_feature_group/atmospherics_bench))

/datum/generated_room_definition/engineering_atmospherics/build_constraints()
	return list(new /datum/generated_room_constraint/requires_utility("atmos-workshop", null, TRUE, 1))

/datum/generated_room_definition/engineering_atmospherics/build_room_style()
	return new /datum/generated_room_style/engineering/atmospherics

/datum/generated_room_definition/logistics_cargo
	id = "logistics-cargo"
	name = "Cargo Office"
	density_min = 0.18
	density_max = 0.48

TYPE_TABLE(/datum/generated_room_definition/logistics_cargo, build_required_features, list(/datum/generated_room_feature/supply_console, /datum/generated_room_feature/cargo_locker))

TYPE_TABLE(/datum/generated_room_definition/logistics_cargo, build_required_groups, list(/datum/generated_room_feature_group/cargo_stack))

/datum/generated_room_definition/logistics_cargo/build_room_style()
	return new /datum/generated_room_style/cargo

/datum/generated_room_definition/logistics_processing
	id = "logistics-processing"
	name = "Freight Processing"
	density_min = 0.16
	density_max = 0.46

TYPE_TABLE(/datum/generated_room_definition/logistics_processing, build_required_features, list())

TYPE_TABLE(/datum/generated_room_definition/logistics_processing, build_required_groups, list(/datum/generated_room_feature_group/cargo_stack, /datum/generated_room_feature_group/cargo_workstation))

/datum/generated_room_definition/logistics_processing/build_room_style()
	return new /datum/generated_room_style/cargo/processing

/datum/generated_room_definition/docking_control
	id = "docking-control"
	name = "Dock Control"
	density_min = 0.15
	density_max = 0.4

TYPE_TABLE(/datum/generated_room_definition/docking_control, build_required_features, list(/datum/generated_room_feature/internals_crate))

TYPE_TABLE(/datum/generated_room_definition/docking_control, build_required_groups, list(/datum/generated_room_feature_group/communications_bank, /datum/generated_room_feature_group/workstation_bank))

/datum/generated_room_definition/docking_control/build_room_style()
	return new /datum/generated_room_style/docking/control

/datum/generated_room_definition/docking_berth
	id = "docking-berth"
	name = "Docking Concourse"
	density_min = 0.14
	density_max = 0.4

TYPE_TABLE(/datum/generated_room_definition/docking_berth, build_required_features, list(/datum/generated_room_feature/internals_crate, /datum/generated_room_feature/communications_console))

TYPE_TABLE(/datum/generated_room_definition/docking_berth, build_required_groups, list(/datum/generated_room_feature_group/berth_seating))

/datum/generated_room_definition/docking_berth/build_room_style()
	return new /datum/generated_room_style/docking

/proc/generated_room_definition_catalog() as /list /*returns: list(/datum/generated_room_definition)*/
	return list(
		new /datum/generated_room_definition/command_operations,
		new /datum/generated_room_definition/command_communications,
		new /datum/generated_room_definition/ai_core,
		new /datum/generated_room_definition/ai_support,
		new /datum/generated_room_definition/security_operations,
		new /datum/generated_room_definition/security_brig,
		new /datum/generated_room_definition/surgery,
		new /datum/generated_room_definition/medical_ward,
		new /datum/generated_room_definition/engineering_power,
		new /datum/generated_room_definition/engineering_atmospherics,
		new /datum/generated_room_definition/logistics_cargo,
		new /datum/generated_room_definition/logistics_processing,
		new /datum/generated_room_definition/docking_control,
		new /datum/generated_room_definition/docking_berth,
	)

/// Physical program envelope derived from authored Southern Cross room scale.
/// Rust consumes the same values used by the DM solver, so a semantic room is
/// never assigned to an incompatible anonymous footprint.
/proc/generated_room_geometry_for(department_id as text, role as text) as /list /*returns: list(text = num)*/
	var/list/geometry /*: list(text = num) */ = list(
		"min_width" = 3,
		"min_height" = 7,
		"max_width" = 11,
		"max_height" = 11,
		"ideal_area" = 21,
		"min_short_side" = 3,
		"max_aspect_ratio_millis" = 2400,
		"center_activity" = FALSE,
	)
	switch("[department_id]/[role]")
		if("command/operations", "command/communications", "command/meeting", "command/briefing", "ai/core", "ai/robotics", "security/operations", "medical/ward", "engineering/power", "engineering/atmospherics", "logistics/cargo", "logistics/processing", "docking/control", "docking/berth")
			geometry["min_width"] = 7
			geometry["min_height"] = 7
			geometry["max_width"] = 11
			geometry["max_height"] = 11
			geometry["ideal_area"] = 61
			geometry["max_aspect_ratio_millis"] = 1800
			geometry["center_activity"] = TRUE
		if("security/brig")
			geometry["min_width"] = 7
			geometry["min_height"] = 7
			geometry["max_width"] = 11
			geometry["max_height"] = 15
			geometry["ideal_area"] = 77
			geometry["max_aspect_ratio_millis"] = 2200
			geometry["center_activity"] = TRUE
		if("medical/pharmacy", "medical/recovery", "engineering/workshop", "engineering/equipment", "logistics/warehouse", "logistics/sorting", "docking/lounge", "security/armory", "security/locker-room")
			geometry["min_width"] = 7
			geometry["min_height"] = 7
			geometry["max_width"] = 11
			geometry["max_height"] = 11
			geometry["ideal_area"] = 49
			geometry["max_aspect_ratio_millis"] = 1900
			geometry["center_activity"] = TRUE
		if("medical/treatment", "medical/surgery")
			geometry["min_height"] = 7
			geometry["max_width"] = 7
			geometry["max_height"] = 11
			geometry["ideal_area"] = 25
			geometry["max_aspect_ratio_millis"] = 2600
			geometry["center_activity"] = TRUE
		if("command/reception", "ai/foyer", "security/reception", "medical/reception", "engineering/foyer", "logistics/reception", "docking/reception")
			geometry["max_width"] = 11
			geometry["max_height"] = 7
			geometry["ideal_area"] = 33
			geometry["max_aspect_ratio_millis"] = 3800
		if("command/records", "command/liaison", "ai/satellite", "ai/support", "ai/monitoring", "security/interrogation", "security/evidence", "medical/storage", "engineering/maintenance", "engineering/storage", "logistics/dispatch", "logistics/storage", "docking/security", "docking/customs", "docking/equipment")
			geometry["max_width"] = 11
			geometry["max_height"] = 7
			geometry["ideal_area"] = 29
			geometry["max_aspect_ratio_millis"] = 3800
		if("command/archive", "ai/secure-storage", "ai/server-closet", "security/checkpoint", "medical/exam", "engineering/tool-room", "logistics/inventory", "docking/supply")
			geometry["max_width"] = 11
			geometry["max_height"] = 11
			geometry["ideal_area"] = 15
			geometry["max_aspect_ratio_millis"] = 2400
	return geometry

/proc/generated_room_finalize_definition(datum/generated_room_definition/definition, department_id as text, role as text) as /datum/generated_room_definition
	if(!definition)
		return null
	var/list/geometry = generated_room_geometry_for(department_id, role)
	definition.min_width = num_or_null(geometry["min_width"])
	definition.min_height = num_or_null(geometry["min_height"])
	definition.max_width = num_or_null(geometry["max_width"])
	definition.max_height = num_or_null(geometry["max_height"])
	definition.ideal_usable_tiles = num_or_null(geometry["ideal_area"])
	definition.min_short_side = num_or_null(geometry["min_short_side"])
	definition.max_aspect_ratio_millis = num_or_null(geometry["max_aspect_ratio_millis"])
	definition.requires_center_activity = num_or_null(geometry["center_activity"])
	definition.allow_narrow_irregular = definition.min_short_side <= 3
	// A functional station room should read as a deliberately composed workplace,
	// not a four-object motif floating in an empty footprint. Individual room
	// definitions may ask for more, but never less than this visual baseline.
	definition.density_min = max(definition.density_min, 0.3)
	definition.density_max = max(definition.density_max, 0.56)
	var/list/semantic_fragments = generated_room_semantic_fragment_options(department_id, role)
	if(length(semantic_fragments))
		definition.fragment_options = semantic_fragments
	return definition

/// Returns a fresh functional contract for a department module when one is authored.
/proc/generated_room_definition_for(department_id as text, role as text) as /datum/generated_room_definition
	if(!(role in generated_station_rust_room_roles(department_id)))
		return null
	switch("[department_id]/[role]")
		if("command/operations")
			return generated_room_finalize_definition(new /datum/generated_room_definition/command_operations, department_id, role)
		if("command/communications")
			return generated_room_finalize_definition(new /datum/generated_room_definition/command_communications, department_id, role)
		if("ai/core")
			return generated_room_finalize_definition(new /datum/generated_room_definition/ai_core, department_id, role)
		if("ai/support")
			return generated_room_finalize_definition(new /datum/generated_room_definition/ai_support, department_id, role)
		if("security/operations")
			return generated_room_finalize_definition(new /datum/generated_room_definition/security_operations, department_id, role)
		if("security/brig")
			return generated_room_finalize_definition(new /datum/generated_room_definition/security_brig, department_id, role)
		if("medical/treatment")
			return generated_room_finalize_definition(new /datum/generated_room_definition/surgery, department_id, role)
		if("medical/surgery")
			return generated_room_finalize_definition(new /datum/generated_room_definition/surgery/dedicated, department_id, role)
		if("medical/ward")
			return generated_room_finalize_definition(new /datum/generated_room_definition/medical_ward, department_id, role)
		if("engineering/power")
			return generated_room_finalize_definition(new /datum/generated_room_definition/engineering_power, department_id, role)
		if("engineering/atmospherics")
			return generated_room_finalize_definition(new /datum/generated_room_definition/engineering_atmospherics, department_id, role)
		if("logistics/cargo")
			return generated_room_finalize_definition(new /datum/generated_room_definition/logistics_cargo, department_id, role)
		if("logistics/processing")
			return generated_room_finalize_definition(new /datum/generated_room_definition/logistics_processing, department_id, role)
		if("docking/control")
			return generated_room_finalize_definition(new /datum/generated_room_definition/docking_control, department_id, role)
		if("docking/berth")
			return generated_room_finalize_definition(new /datum/generated_room_definition/docking_berth, department_id, role)
	var/datum/generated_room_definition/fallback = new
	fallback.id = "[department_id]-[role]"
	fallback.name = capitalize(replacetext(role, "-", " "))
	own_clear(fallback, nameof(fallback.room_style), OWN_DELETE)
	switch(department_id)
		if("command")
			rel_set(fallback, nameof(fallback.room_style), new /datum/generated_room_style/command)
		if("ai")
			rel_set(fallback, nameof(fallback.room_style), new /datum/generated_room_style/ai/support)
		if("security")
			rel_set(fallback, nameof(fallback.room_style), new /datum/generated_room_style/security)
		if("medical")
			rel_set(fallback, nameof(fallback.room_style), new /datum/generated_room_style/medical)
		if("engineering")
			rel_set(fallback, nameof(fallback.room_style), new /datum/generated_room_style/engineering)
		if("logistics")
			rel_set(fallback, nameof(fallback.room_style), new /datum/generated_room_style/cargo)
		if("docking")
			rel_set(fallback, nameof(fallback.room_style), new /datum/generated_room_style/docking)
		else
			rel_set(fallback, nameof(fallback.room_style), new /datum/generated_room_style)
	fallback.density_min = 0.2
	fallback.density_max = 0.5
	switch("[department_id]/[role]")
		if("command/reception", "security/reception", "medical/reception", "logistics/reception", "docking/reception", "ai/foyer", "engineering/foyer")
			fallback.required_features = list(/datum/generated_room_feature/reception_desk, /datum/generated_room_feature/reception_chair)
			fallback.required_groups = list(/datum/generated_room_feature_group/waiting_area)
			fallback.fragment_options = list(/datum/generated_room_fragment/reception_corner)
		if("command/meeting", "command/briefing")
			fallback.required_groups = list(/datum/generated_room_feature_group/workstation_bank, /datum/generated_room_feature_group/berth_seating)
			fallback.fragment_options = list(/datum/generated_room_fragment/operator_nook)
		if("command/records")
			fallback.required_features = list(/datum/generated_room_feature/internals_crate)
			fallback.required_groups = list(/datum/generated_room_feature_group/workstation_bank, /datum/generated_room_feature_group/cargo_stack)
		if("command/liaison", "command/archive")
			fallback.required_groups = list(/datum/generated_room_feature_group/workstation_bank, /datum/generated_room_feature_group/communications_bank)
			fallback.fragment_options = list(/datum/generated_room_fragment/operator_nook)
		if("ai/satellite", "ai/monitoring")
			fallback.required_features = list(/datum/generated_room_feature/recharger)
			fallback.required_groups = list(/datum/generated_room_feature_group/security_console_bank, /datum/generated_room_feature_group/electrical_storage_bank)
			fallback.fragment_options = list(/datum/generated_room_fragment/operator_nook)
		if("ai/robotics", "ai/server-closet")
			fallback.required_groups = list(/datum/generated_room_feature_group/engineering_bench, /datum/generated_room_feature_group/workstation_bank)
		if("ai/secure-storage")
			fallback.required_groups = list(/datum/generated_room_feature_group/electrical_storage_bank)
			fallback.fragment_options = list(/datum/generated_room_fragment/storage_bay)
		if("security/armory", "security/evidence", "security/locker-room")
			fallback.required_features = list(/datum/generated_room_feature/recharger)
			fallback.required_groups = list(/datum/generated_room_feature_group/security_storage_bank, /datum/generated_room_feature_group/cargo_stack)
			fallback.fragment_options = list(/datum/generated_room_fragment/storage_bay)
		if("security/interrogation", "security/checkpoint")
			fallback.required_groups = list(/datum/generated_room_feature_group/workstation_bank, /datum/generated_room_feature_group/security_console_bank)
		if("medical/pharmacy", "medical/storage")
			fallback.required_groups = list(/datum/generated_room_feature_group/medical_storage_bank, /datum/generated_room_feature_group/workstation_bank)
			fallback.fragment_options = list(/datum/generated_room_fragment/treatment_bay)
		if("medical/recovery")
			fallback.required_groups = list(/datum/generated_room_feature_group/patient_bay, /datum/generated_room_feature_group/medical_storage_bank)
			fallback.fragment_options = list(/datum/generated_room_fragment/treatment_bay)
		if("medical/exam")
			fallback.required_features = list(/datum/generated_room_feature/medical_storage)
			fallback.required_groups = list(/datum/generated_room_feature_group/workstation_bank)
		if("engineering/workshop", "engineering/equipment", "engineering/maintenance", "engineering/tool-room")
			fallback.required_groups = list(/datum/generated_room_feature_group/engineering_bench, /datum/generated_room_feature_group/electrical_storage_bank)
		if("engineering/storage")
			fallback.required_groups = list(/datum/generated_room_feature_group/electrical_storage_bank, /datum/generated_room_feature_group/cargo_stack)
			fallback.fragment_options = list(/datum/generated_room_fragment/storage_bay)
		if("logistics/warehouse", "logistics/sorting", "logistics/storage", "logistics/inventory")
			fallback.required_groups = list(/datum/generated_room_feature_group/cargo_stack, /datum/generated_room_feature_group/cargo_workstation)
			fallback.fragment_options = list(/datum/generated_room_fragment/storage_bay)
		if("logistics/dispatch")
			fallback.required_features = list(/datum/generated_room_feature/supply_console)
			fallback.required_groups = list(/datum/generated_room_feature_group/workstation_bank, /datum/generated_room_feature_group/cargo_stack)
			fallback.fragment_options = list(/datum/generated_room_fragment/operator_nook)
		if("docking/security")
			fallback.required_groups = list(/datum/generated_room_feature_group/security_console_bank, /datum/generated_room_feature_group/security_storage_bank)
			fallback.fragment_options = list(/datum/generated_room_fragment/operator_nook)
		if("docking/customs")
			fallback.required_groups = list(/datum/generated_room_feature_group/workstation_bank, /datum/generated_room_feature_group/security_console_bank)
		if("docking/lounge")
			fallback.required_groups = list(/datum/generated_room_feature_group/berth_seating, /datum/generated_room_feature_group/waiting_area)
		if("docking/equipment", "docking/supply")
			fallback.required_features = list(/datum/generated_room_feature/internals_crate)
			fallback.required_groups = list(/datum/generated_room_feature_group/cargo_stack, /datum/generated_room_feature_group/berth_seating)
			fallback.fragment_options = list(/datum/generated_room_fragment/storage_bay)
	// Role-level flooring makes adjacent rooms readable even when they belong to
	// the same department. Borders remain department-colored and are never scattered.
	switch(role)
		if("reception", "foyer", "lounge") fallback.room_style.floor_type = /turf/simulated/floor/tiled/neutral
		if("operations", "control", "monitoring", "dispatch") fallback.room_style.floor_type = /turf/simulated/floor/tiled/techfloor/grid
		if("storage", "warehouse", "equipment", "secure-storage", "armory", "evidence") fallback.room_style.floor_type = /turf/simulated/floor/tiled/eris/steel/cargo
		if("treatment", "recovery", "pharmacy") fallback.room_style.floor_type = /turf/simulated/floor/tiled/white
		if("maintenance", "workshop", "sorting", "processing") fallback.room_style.floor_type = /turf/simulated/floor/tiled/steel_grid
	// The authored role program is authoritative. Legacy generic bundles combined
	// unrelated workstation, cargo, and storage groups and routinely overfilled
	// Southern Cross-sized rooms.
	fallback.required_features = list()
	fallback.required_groups = list()
	fallback.optional_groups = list()
	fallback.fragment_options = list()
	generated_room_apply_authored_role_program(fallback, department_id, role)
	switch(role)
		if("reception", "foyer") fallback.fragment_options = list(/datum/generated_room_fragment/reception_corner)
		if("meeting", "briefing", "monitoring", "dispatch", "control") fallback.fragment_options = list(/datum/generated_room_fragment/operator_nook)
		if("storage", "warehouse", "equipment", "secure-storage", "armory", "evidence", "supply") fallback.fragment_options = list(/datum/generated_room_fragment/storage_bay)
		if("treatment", "recovery", "pharmacy", "exam") fallback.fragment_options = list(/datum/generated_room_fragment/treatment_bay)
	return generated_room_finalize_definition(fallback, department_id, role)

/// Returns a lightweight department-styled contract for a footprint too small
/// to support the full functional room assigned to that space.
/proc/generated_compact_room_definition_for(department_id as text, role as text) as /datum/generated_room_definition
	var/datum/generated_room_definition/compact = generated_room_definition_for(department_id, role)
	compact.id = "[department_id]-compact-[role]"
	compact.name = "Compact [capitalize(replacetext(role, "-", " "))]"
	compact.min_width = 3
	compact.min_height = 3
	compact.max_width = 12
	compact.max_height = 12
	compact.allow_narrow_irregular = TRUE
	// Compact rooms retain every independently required fixture and the defining
	// fixture from each activity group. Role signatures are independently required,
	// so this reduction cannot erase the room's purpose.
	var/list/compact_features = generated_room_compact_authored_features(department_id, role)
	if(!length(compact_features))
		compact_features = compact.required_features.Copy()
		if(length(compact_features) > 2)
			compact_features.Cut(3)
		if(length(compact_features) < 2)
			for(var/group_type in compact.required_groups)
				var/datum/generated_room_feature_group/group = new group_type
				if(length(group.feature_types))
					compact_features |= group.feature_types[1]
				spent(group)
				if(length(compact_features) >= 2)
					break
	compact.required_features = compact_features
	compact.required_groups = list()
	compact.optional_groups = list()
	compact.fragment_options = list()
	// A 2xN service room can have all but two tiles reserved by its door path
	// and utility sockets. Two role-defining fixtures are intentionally dense
	// in that geometry even when they occupy only 20% of the full footprint.
	compact.density_min = 0.25
	compact.density_max = 0.7
	compact.circulation_min = 0.2
	return compact

/// Authored contract for a true 2x2 service pocket. It retains the role's
/// signature fixture rather than becoming an empty, department-colored shell.
/proc/generated_micro_room_definition_for(department_id as text, role as text) as /datum/generated_room_definition
	var/datum/generated_room_definition/micro = generated_room_definition_for(department_id, role)
	if(!micro)
		return null
	var/list/signature_features = generated_room_compact_authored_features(department_id, role)
	if(!length(signature_features))
		spent(micro)
		return null
	micro.id = "[department_id]-micro-[role]"
	micro.name = "Micro [capitalize(replacetext(role, "-", " "))]"
	micro.min_width = 1
	micro.min_height = 1
	micro.max_width = 5
	micro.max_height = 5
	micro.allow_narrow_irregular = TRUE
	micro.required_features = list(signature_features[1])
	micro.required_groups = list()
	micro.optional_groups = list()
	micro.fragment_options = list()
	micro.density_min = 0.1
	micro.density_max = 0.75
	micro.circulation_min = 0
	return micro
