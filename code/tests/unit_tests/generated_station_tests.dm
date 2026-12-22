/datum/unit_test/generated_station_valid_contract

/datum/unit_test/generated_station_valid_contract/Run()
	var/datum/generated_station_department_definition/engineering = new
	engineering.id = "engineering"
	engineering.minimum_area = 20
	rel_add(engineering, nameof(engineering.provisions), new /datum/generated_station_capability_provision("power", 2))
	var/datum/generated_station_department_definition/medical = new
	medical.id = "medical"
	medical.minimum_area = 10
	rel_add(medical, nameof(medical.requirements), new /datum/generated_station_capability_requirement("power", 1))
	var/datum/generated_station_department_instance/engineering_instance = new
	engineering_instance.id = "engineering-1"
	rel_set(engineering_instance, nameof(engineering_instance.definition_static), engineering)
	engineering_instance.desired_area = 24
	engineering_instance.layout_node_id = "engineering-node"
	var/datum/generated_station_department_instance/medical_instance = new
	medical_instance.id = "medical-1"
	rel_set(medical_instance, nameof(medical_instance.definition_static), medical)
	medical_instance.desired_area = 12
	medical_instance.layout_node_id = "medical-node"
	var/datum/generated_station_layout_node/engineering_node = new
	engineering_node.id = "engineering-node"
	engineering_node.department_instance_id = engineering_instance.id
	engineering_node.x = 2
	engineering_node.y = 2
	engineering_node.width = 6
	engineering_node.height = 6
	var/datum/generated_station_layout_node/medical_node = new
	medical_node.id = "medical-node"
	medical_node.department_instance_id = medical_instance.id
	medical_node.x = 12
	medical_node.y = 2
	medical_node.width = 5
	medical_node.height = 5
	var/datum/generated_station_layout_edge/hall = new
	hall.id = "main-hall"
	hall.from_node_id = engineering_node.id
	hall.to_node_id = medical_node.id
	hall.kind = GENERATED_STATION_EDGE_TRANSIT
	hall.path = list(list(7, 4), list(8, 4), list(9, 4), list(10, 4), list(11, 4), list(12, 4))
	// A department node owns its rectangle as territory, every tile of it classified (here all local
	// circulation), and faces the hall from a tile of it: the validator requires all three
	// (layout-node-territory, territory-unclassified, layout-node-frontage). The planner fills these; this fixture by hand.
	for(var/datum/generated_station_layout_node/node as anything in list(engineering_node, medical_node))
		for(var/tile_x in node.x to node.x + node.width - 1)
			for(var/tile_y in node.y to node.y + node.height - 1)
				node.territory["[tile_x],[tile_y]"] = 1
				node.local_circulation["[tile_x],[tile_y]"] = 1
	engineering_node.frontage_x = 7
	engineering_node.frontage_y = 4
	medical_node.frontage_x = 12
	medical_node.frontage_y = 4
	var/datum/generated_station_spec/spec = new
	spec.maximum_area = 50
	spec.grid_width = 20
	spec.grid_height = 12
	own_clear(spec, nameof(spec.departments), OWN_DELETE)
	rel_add(spec, nameof(spec.departments), engineering_instance)
	rel_add(spec, nameof(spec.departments), medical_instance)
	own_clear(spec, nameof(spec.layout_nodes), OWN_DELETE)
	rel_add(spec, nameof(spec.layout_nodes), engineering_node)
	rel_add(spec, nameof(spec.layout_nodes), medical_node)
	own_clear(spec, nameof(spec.layout_edges), OWN_DELETE)
	rel_add(spec, nameof(spec.layout_edges), hall)
	var/datum/generated_station_validation_result/result = spec.validate()
	var/list/found /*: list(text) */ = list()
	for(var/datum/generated_station_validation_issue/issue as anything in result.issues)
		found += "[issue.severity]:[issue.code]:[issue.message]@[issue.subject_id]"
	TEST_ASSERT(result.is_valid(), "A complete station contract failed validation: [json_encode(found)]")
	qdel(result)
	qdel(spec)
	qdel(engineering)
	qdel(medical)

/datum/unit_test/generated_station_reports_contract_gaps

/datum/unit_test/generated_station_reports_contract_gaps/Run()
	var/datum/generated_station_department_definition/department_definition = new
	department_definition.id = "isolated"
	department_definition.minimum_area = 10
	rel_add(department_definition, nameof(department_definition.requirements), new /datum/generated_station_capability_requirement("atmosphere", 1))
	rel_add(department_definition, nameof(department_definition.requirements), new /datum/generated_station_capability_requirement("optional-network", 1, TRUE))
	var/datum/generated_station_department_instance/department = new
	department.id = "isolated-1"
	rel_set(department, nameof(department.definition_static), department_definition)
	department.desired_area = 5
	department.layout_node_id = "missing-node"
	var/datum/generated_station_spec/spec = new
	rel_add(spec, nameof(spec.departments), department)
	var/datum/generated_station_validation_result/result = spec.validate()
	TEST_ASSERT(!result.is_valid(), "An invalid station contract passed validation")
	TEST_ASSERT(result.count_severity(GENERATED_STATION_ISSUE_ERROR) >= 3, "Validation omitted required contract errors")
	TEST_ASSERT_EQUAL(result.count_severity(GENERATED_STATION_ISSUE_WARNING), 1, "Optional missing capability was not reported as one warning")
	qdel(result)
	qdel(spec)
	qdel(department_definition)
