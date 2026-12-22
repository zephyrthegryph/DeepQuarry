/// Authored department contract shared by generated station specifications.
/datum/generated_station_department_definition
	var/id //: text|null
	var/name = "Unnamed department" as text
	var/minimum_area = 1 as num
	var/maximum_area = 0 as num
	var/list/requirements //: list(/datum/generated_station_capability_requirement)
	var/list/provisions //: list(/datum/generated_station_capability_provision)
	var/critical = FALSE as num

CAPABILITIES(/datum/generated_station_department_definition)
	owns_many(nameof(provisions))
	owns_many(nameof(requirements))

/datum/generated_station_department_definition/New()
	..()
	rel_take_all(src, nameof(requirements))
	rel_take_all(src, nameof(provisions))


/// A capability consumed by a department. Providers may be implemented later
/// by rooms, machinery, networks, or another department.
/datum/generated_station_capability_requirement
	var/capability_id //: text|null
	var/amount = 1 as num
	var/optional = FALSE as num

/datum/generated_station_capability_requirement/New(new_capability_id as text, new_amount = 1 as num, new_optional = FALSE as num)
	..()
	capability_id = new_capability_id
	amount = new_amount
	optional = new_optional

/// A capability made available to the station dependency graph.
/datum/generated_station_capability_provision
	var/capability_id //: text|null
	var/amount = 1 as num

/datum/generated_station_capability_provision/New(new_capability_id as text, new_amount = 1 as num)
	..()
	capability_id = new_capability_id
	amount = new_amount

/// Per-station realization of an authored department definition.
/datum/generated_station_department_instance
	var/id as text|null
	/// Relation view: this department's definition (owned by the spec's department_definitions).
	var/tmp/datum/generated_station_department_definition/definition_static
	var/desired_area = 1 as num
	var/layout_node_id //: text|null

CAPABILITIES(/datum/generated_station_department_instance)
	ref_one(nameof(definition_static), /datum/generated_station_department_definition)

/// Abstract layout vertex. Geometry generation consumes this graph later.
/datum/generated_station_layout_node
	var/id as text|null
	var/kind = GENERATED_STATION_NODE_DEPARTMENT as num
	var/department_instance_id //: text|null
	var/desired_area = 1 as num
	var/x = 0 as num
	var/y = 0 as num
	var/width = 0 as num
	var/height = 0 as num
	/// Circulation-facing tile selected before this department claims any floor area.
	var/frontage_x = 0 as num
	var/frontage_y = 0 as num
	var/frontage_spine_vertical = FALSE as num
	var/frontage_spine_coordinate = 0 as num
	/// Sparse set of planner-local tiles owned by this department.
	var/list/territory //: list(text = num)
	/// Walkable department-local circulation. These cells never belong to a room.
	var/list/local_circulation //: list(text = num)
	/// One-cell structural partitions between rooms and local circulation.
	var/list/partition_walls //: list(text = num)
	/// Door sockets connecting the department to public circulation.
	var/list/frontage_sockets //: list(/datum/generated_station_door_socket)
	/// Exterior EVA vestibules reserved before room partitioning.
	var/list/eva_vestibules //: list(/datum/generated_station_eva_vestibule)
	/// Semantic rooms partitioned from the remaining usable territory.
	var/list/room_program //: list(/datum/generated_station_room_allocation)

CAPABILITIES(/datum/generated_station_layout_node)
	owns_many(nameof(eva_vestibules))
	owns_many(nameof(frontage_sockets))
	owns_many(nameof(room_program))

/datum/generated_station_layout_node/New()
	..()
	territory = list()
	local_circulation = list()
	partition_walls = list()
	rel_take_all(src, nameof(frontage_sockets))
	rel_take_all(src, nameof(eva_vestibules))
	rel_take_all(src, nameof(room_program))


/datum/generated_station_layout_node/proc/owns_tile(x, y) as num
	return territory["[x],[y]"]

/// A room allocation is geometry owned by the planner, not a live-map carving instruction.
/datum/generated_station_room_allocation
	var/id as text|null
	/// Native numeric identifier used by the Rust content blueprint.
	var/rust_room_id //: num|null
	var/department_node_id as text|null
	var/role //: text|null
	/// Exact authored program selected by Rust for this footprint.
	var/definition_id //: text|null
	var/frontage_x //: num|null
	var/frontage_y //: num|null
	/// Walkable room cells; walls and door cells are represented separately.
	var/list/tiles //: list(text = num)
	/// Openings through the room boundary into department-local circulation.
	var/list/door_sockets //: list(/datum/generated_station_door_socket)
	/// Exact content program emitted by Rust. DM materialization must not
	/// re-solve these positions.
	var/selected_variant //: text|null
	var/area_name //: text|null
	var/aesthetic_id as text|null
	var/floor_style //: num|text|null
	var/accent_style //: num|text|null
	var/activity_center_x //: num|null
	var/activity_center_y //: num|null
	var/list/content_circulation //: list(text = num)
	var/list/fixture_ids //: list(num)
	var/occupancy_micros as num|null

CAPABILITIES(/datum/generated_station_room_allocation)
	owns_many(nameof(door_sockets))

/datum/generated_station_room_allocation/New()
	..()
	tiles = list()
	rel_take_all(src, nameof(door_sockets))
	content_circulation = list()
	fixture_ids = list()


/// One exact Rust-authored furnishing or service endpoint.
/datum/generated_station_fixture_placement
	var/id //: num|null
	var/fixture_id as text|null
	var/x //: num|null
	var/y //: num|null
	var/direction as num|null
	var/layer //: text|null
	var/department_numeric_id //: num|null
	var/room_numeric_id //: num|null
	var/network_id //: text|null
	var/variant //: num|null
	var/blocks_movement = FALSE as num
	var/list/required_access //: list(text = num)

/datum/generated_station_fixture_placement/New()
	..()
	required_access = list()

/// Exact utility topology emitted with the Rust content blueprint.
/datum/generated_station_network_blueprint
	var/id //: text|null
	var/kind //: text|null
	var/list/backbone //: list(list(num))
	var/list/endpoint_fixture_ids //: list(num)

/datum/generated_station_network_blueprint/New()
	..()
	backbone = list()
	endpoint_fixture_ids = list()

/// Planner-owned opening through a structural boundary.
/datum/generated_station_door_socket
	var/x //: num|null
	var/y //: num|null
	var/direction //: num|null
	var/kind = "room" as text
	var/from_zone_id //: text|null
	var/to_zone_id //: text|null

/datum/generated_station_door_socket/New(new_x as num, new_y as num, new_direction as num, new_kind = "room" as text, new_from_zone_id = null as text, new_to_zone_id = null as text)
	..()
	x = new_x
	y = new_y
	direction = new_direction
	kind = new_kind
	from_zone_id = new_from_zone_id
	to_zone_id = new_to_zone_id

/// Semantic maintenance opening emitted by the authoritative layout planner.
/datum/generated_station_maintenance_door
	var/direction //: num|null
	var/owner_node_id //: text|null
	var/from_zone_id //: text|null
	var/to_zone_id //: text|null

/datum/generated_station_maintenance_door/New(new_direction as num, new_owner_node_id as text, new_from_zone_id as text, new_to_zone_id as text)
	..()
	direction = new_direction
	owner_node_id = new_owner_node_id
	from_zone_id = new_from_zone_id
	to_zone_id = new_to_zone_id

/// Reserved pressure-safe transition at an exterior-facing department boundary.
/datum/generated_station_eva_vestibule
	var/id //: text|null
	var/department_node_id as text|null
	var/list/tiles //: list(text = num)
	var/list/door_sockets //: list(/datum/generated_station_door_socket)

CAPABILITIES(/datum/generated_station_eva_vestibule)
	owns_many(nameof(door_sockets))

/datum/generated_station_eva_vestibule/New()
	..()
	tiles = list()
	rel_take_all(src, nameof(door_sockets))


/// Abstract relationship between two layout vertices.
/datum/generated_station_layout_edge
	var/id //: text|null
	var/from_node_id //: text|null
	var/to_node_id //: text|null
	var/kind = GENERATED_STATION_EDGE_ADJACENT as num
	var/service_id //: text|null
	var/minimum_width = 1 as num
	var/required = TRUE as num
	/// Public circulation hierarchy used by materialization and diagnostics.
	var/corridor_class = "connector" as text
	var/list/path //: list(list(num))

/datum/generated_station_layout_edge/New()
	..()
	path = list()

/// One actionable validation finding.
/datum/generated_station_validation_issue
	var/severity = GENERATED_STATION_ISSUE_ERROR as num
	var/code //: text|null
	var/message //: text|null
	var/subject_id //: text|null

/datum/generated_station_validation_issue/New(new_severity as num, new_code as text, new_message as text, new_subject_id as text)
	..()
	severity = new_severity
	code = new_code
	message = new_message
	subject_id = new_subject_id

/// Immutable-by-convention result returned by station specification validation.
/datum/generated_station_validation_result
	var/list/issues //: list(/datum/generated_station_validation_issue)

CAPABILITIES(/datum/generated_station_validation_result)
	owns_many(nameof(issues))

/datum/generated_station_validation_result/New()
	..()
	rel_take_all(src, nameof(issues))


/datum/generated_station_validation_result/proc/add(severity as num, code as text, message as text, subject_id = null as text) as null
	rel_add(src, nameof(issues), new /datum/generated_station_validation_issue(severity, code, message, subject_id))

/datum/generated_station_validation_result/proc/is_valid() as num
	for(var/datum/generated_station_validation_issue/issue in issues)
		if(issue.severity == GENERATED_STATION_ISSUE_ERROR)
			return FALSE
	return TRUE

/datum/generated_station_validation_result/proc/count_severity(severity as num) as num
	var/count = 0
	for(var/datum/generated_station_validation_issue/issue in issues)
		if(issue.severity == severity)
			count++
	return count

/// Complete declarative input to a future station layout/materialization pass.
/datum/generated_station_spec
	var/list/workplace_cells //: list(text = list(json))
	var/list/workplace_anchors //: list(text = list(num))
	var/list/workplace_history //: list(text = json)
	var/list/workplace_fixtures //: list(list(json))
	var/id //: text|null
	var/name = "Generated Station" as text
	var/seed as num|null
	var/maximum_area = 0 as num
	var/grid_width = 0 as num
	var/grid_height = 0 as num
	var/architecture_style = "industrial" as text
	var/faction_id = "independent" as text
	var/security_tier = 1 as num
	var/size_class = "standard" as text
	/// Macro circulation pattern selected by the layout candidate scorer.
	var/layout_archetype = "offset_loop" as text
	/// Unitless quality score used for diagnostics and deterministic candidate selection.
	var/layout_aesthetic_score = 0 as num
	var/list/department_definitions //: list(/datum/generated_station_department_definition)
	var/list/departments //: list(/datum/generated_station_department_instance)
	var/list/layout_nodes //: list(/datum/generated_station_layout_node)
	var/list/layout_edges //: list(/datum/generated_station_layout_edge)
	/// Immutable-by-convention public circulation mask established before departments.
	var/list/circulation_tiles //: list(text = num)
	/// Back-of-house walkable topology, physically distinct from public halls.
	var/list/maintenance_tiles //: list(text = num)
	/// Maintenance floor coordinates containing access airlocks.
	var/list/maintenance_doors //: list(text = /datum/generated_station_maintenance_door)
	/// Interstitial coordinates deliberately classified as structural mass.
	var/list/structural_tiles //: list(text = num)
	/// Rust-authored exact furnishing and service network instructions.
	var/list/fixture_blueprint //: list(/datum/generated_station_fixture_placement)
	var/list/network_blueprint //: list(/datum/generated_station_network_blueprint)
	var/list/content_quality //: list(text = json)
	/// Stable Rust fixture ID -> compile-time DM type path. This registry never
	/// crosses JSON; it is rebuilt from the authored catalog on the DM side.
	var/list/fixture_type_registry //: list(text = path)

CAPABILITIES(/datum/generated_station_spec)
	owns_many(nameof(department_definitions))
	owns_many(nameof(departments))
	owns_many(nameof(fixture_blueprint))
	owns_many(nameof(layout_edges))
	owns_many(nameof(layout_nodes))
	owns_many(nameof(network_blueprint))
	owns_many(nameof(maintenance_doors))

/datum/generated_station_spec/New()
	..()
	rel_take_all(src, nameof(departments))
	rel_take_all(src, nameof(layout_nodes))
	rel_take_all(src, nameof(layout_edges))
	circulation_tiles = list()
	maintenance_tiles = list()
	rel_take_all(src, nameof(maintenance_doors))
	structural_tiles = list()
	rel_take_all(src, nameof(fixture_blueprint))
	rel_take_all(src, nameof(network_blueprint))
	content_quality = list()
	fixture_type_registry = list()


/datum/generated_station_spec/proc/validate() as /datum/generated_station_validation_result
	var/datum/generated_station_validation_result/result = new
	var/list/department_ids /*: list(text = num) */ = list()
	var/list/node_ids /*: list(text = num) */ = list()
	var/list/edge_ids /*: list(text = num) */ = list()
	var/list/provided_capabilities = list()
	var/list/territory_owners /*: list(text = text) */ = list()
	var/total_area = 0
	for(var/datum/generated_station_department_instance/department in departments)
		if(!department.id || department_ids[department.id])
			result.add(GENERATED_STATION_ISSUE_ERROR, "department-id", "Department instance IDs must be present and unique.", department.id)
		else
			department_ids[department.id] = TRUE
		if(!department.definition()?.id)
			result.add(GENERATED_STATION_ISSUE_ERROR, "department-definition", "Department instance has no valid definition.", department.id)
			continue
		if(department.desired_area < department.definition().minimum_area)
			result.add(GENERATED_STATION_ISSUE_ERROR, "department-area-minimum", "Department area is below its definition minimum.", department.id)
		if(department.definition().maximum_area > 0 && department.desired_area > department.definition().maximum_area)
			result.add(GENERATED_STATION_ISSUE_ERROR, "department-area-maximum", "Department area exceeds its definition maximum.", department.id)
		total_area += max(0, department.desired_area)
		for(var/datum/generated_station_capability_provision/provision in department.definition().provisions)
			if(provision.capability_id && provision.amount > 0)
				provided_capabilities[provision.capability_id] = (provided_capabilities[provision.capability_id] || 0) + provision.amount
	for(var/datum/generated_station_layout_node/node in layout_nodes)
		if(!node.id || node_ids[node.id])
			result.add(GENERATED_STATION_ISSUE_ERROR, "layout-node-id", "Layout node IDs must be present and unique.", node.id)
		else
			node_ids[node.id] = TRUE
		if(node.kind == GENERATED_STATION_NODE_DEPARTMENT && !department_ids[node.department_instance_id])
			result.add(GENERATED_STATION_ISSUE_ERROR, "layout-node-department", "Department node references an unknown department instance.", node.id)
		if(node.width <= 0 || node.height <= 0 || node.x < 1 || node.y < 1 || (grid_width > 0 && node.x + node.width - 1 > grid_width) || (grid_height > 0 && node.y + node.height - 1 > grid_height))
			result.add(GENERATED_STATION_ISSUE_ERROR, "layout-node-bounds", "Layout node rectangle is invalid or outside the station grid.", node.id)
		if(!length(node.territory))
			result.add(GENERATED_STATION_ISSUE_ERROR, "layout-node-territory", "Department node has no spatial territory.", node.id)
		if(!node.owns_tile(node.frontage_x, node.frontage_y))
			result.add(GENERATED_STATION_ISSUE_ERROR, "layout-node-frontage", "Department frontage is not owned by its territory.", node.id)
		var/list/room_owners /*: list(text = text) */ = list()
		var/list/classified_tiles /*: list(text = text) */ = list()
		for(var/tile_key in node.local_circulation)
			if(!node.territory[tile_key])
				result.add(GENERATED_STATION_ISSUE_ERROR, "circulation-outside-territory", "Department circulation leaves its territory at [tile_key].", node.id)
			classified_tiles[tile_key] = "circulation"
		for(var/tile_key in node.partition_walls)
			if(!node.territory[tile_key])
				result.add(GENERATED_STATION_ISSUE_ERROR, "partition-outside-territory", "Department partition leaves its territory.", node.id)
			if(classified_tiles[tile_key])
				result.add(GENERATED_STATION_ISSUE_ERROR, "spatial-class-overlap", "A department tile has conflicting spatial classifications.", node.id)
			classified_tiles[tile_key] = "partition"
		for(var/datum/generated_station_eva_vestibule/vestibule in node.eva_vestibules)
			for(var/tile_key in vestibule.tiles)
				if(!node.territory[tile_key])
					result.add(GENERATED_STATION_ISSUE_ERROR, "eva-outside-territory", "EVA vestibule leaves its department territory.", vestibule.id)
				if(classified_tiles[tile_key])
					result.add(GENERATED_STATION_ISSUE_ERROR, "spatial-class-overlap", "Department tile [tile_key] is already classified as [classified_tiles[tile_key]] before EVA reservation.", vestibule.id)
				classified_tiles[tile_key] = "eva"
		for(var/datum/generated_station_room_allocation/room in node.room_program)
			if(!length(room.tiles))
				result.add(GENERATED_STATION_ISSUE_ERROR, "room-program-empty", "Planned room has no owned floor tiles.", room.id)
			for(var/tile_key in room.tiles)
				if(!node.territory[tile_key])
					result.add(GENERATED_STATION_ISSUE_ERROR, "room-outside-territory", "Planned room claims a tile outside its department.", room.id)
				if(room_owners[tile_key])
					result.add(GENERATED_STATION_ISSUE_ERROR, "room-overlap", "Two planned rooms claim the same tile.", node.id)
				if(classified_tiles[tile_key])
					result.add(GENERATED_STATION_ISSUE_ERROR, "spatial-class-overlap", "A room consumes a reserved circulation, wall, or EVA tile.", room.id)
				room_owners[tile_key] = room.id
				classified_tiles[tile_key] = "room"
		for(var/tile_key in node.territory)
			if(territory_owners[tile_key])
				result.add(GENERATED_STATION_ISSUE_ERROR, "territory-overlap", "Two departments claim the same spatial tile.", node.id)
			territory_owners[tile_key] = node.id
			if(!classified_tiles[tile_key])
				result.add(GENERATED_STATION_ISSUE_ERROR, "territory-unclassified", "Department tile [tile_key] has no room, circulation, wall, or vestibule classification.", node.id)
	for(var/datum/generated_station_department_instance/department in departments)
		if(!department.layout_node_id || !node_ids[department.layout_node_id])
			result.add(GENERATED_STATION_ISSUE_ERROR, "department-layout-node", "Department instance references an unknown layout node.", department.id)
		if(!department.definition())
			continue
		for(var/datum/generated_station_capability_requirement/requirement in department.definition().requirements)
			if(!requirement.capability_id || requirement.amount <= 0)
				result.add(GENERATED_STATION_ISSUE_ERROR, "capability-requirement", "Capability requirement is malformed.", department.id)
				continue
			if((provided_capabilities[requirement.capability_id] || 0) < requirement.amount)
				var/severity = requirement.optional ? GENERATED_STATION_ISSUE_WARNING : GENERATED_STATION_ISSUE_ERROR
				result.add(severity, "capability-missing", "Required station capability '[requirement.capability_id]' is not sufficiently provided.", department.id)
	for(var/datum/generated_station_layout_edge/edge in layout_edges)
		if(!edge.id || edge_ids[edge.id])
			result.add(GENERATED_STATION_ISSUE_ERROR, "layout-edge-id", "Layout edge IDs must be present and unique.", edge.id)
		else
			edge_ids[edge.id] = TRUE
		if(!node_ids[edge.from_node_id] || !node_ids[edge.to_node_id])
			result.add(GENERATED_STATION_ISSUE_ERROR, "layout-edge-endpoint", "Layout edge references an unknown endpoint.", edge.id)
		if(edge.from_node_id == edge.to_node_id)
			result.add(GENERATED_STATION_ISSUE_ERROR, "layout-edge-self", "Layout edge cannot connect a node to itself.", edge.id)
		if(edge.kind == GENERATED_STATION_EDGE_TRANSIT && !length(edge.path))
			result.add(GENERATED_STATION_ISSUE_ERROR, "layout-edge-route", "Transit edge has no routed corridor path.", edge.id)
	var/list/reachable /*: list(text = num) */ = list()
	if(length(layout_nodes))
		var/datum/generated_station_layout_node/start = layout_nodes?[1]
		var/list/frontier /*: list(text) */ = list(start.id)
		reachable[start.id] = TRUE
		while(length(frontier))
			var/current = frontier[1]
			frontier.Cut(1, 2)
			for(var/datum/generated_station_layout_edge/edge in layout_edges)
				if(edge.kind != GENERATED_STATION_EDGE_TRANSIT)
					continue
				var/other
				if(edge.from_node_id == current)
					other = edge.to_node_id
				else if(edge.to_node_id == current)
					other = edge.from_node_id
				if(other && !reachable[other])
					reachable[other] = TRUE
					frontier += other
		if(length(reachable) != length(layout_nodes))
			result.add(GENERATED_STATION_ISSUE_ERROR, "layout-disconnected", "Transit graph does not connect every layout node.", id)
	if(maximum_area > 0 && total_area > maximum_area)
		result.add(GENERATED_STATION_ISSUE_ERROR, "station-area-maximum", "Department area exceeds the station specification maximum.", id)
	return result
#define GENERATED_STATION_TILE_EXTERIOR "exterior"
#define GENERATED_STATION_TILE_FLOOR "floor"
#define GENERATED_STATION_TILE_HULL "hull"

/// This department's definition (a relation view; the spec owns the definitions).
/datum/generated_station_department_instance/proc/definition() as /datum/generated_station_department_definition
	return definition_static
