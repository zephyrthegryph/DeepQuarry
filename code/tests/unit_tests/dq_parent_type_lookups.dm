// Every walk up a type's inheritance goes through type_parent_of(), which honours parent_type. type2parent() splits the path text, so a type
// that sets parent_type (the fixtures /datum/dq_table_reparented under /datum/dq_table_reparent_base, in dq_declare_every_block.dm) was
// followed to /datum and lost every row declared on its real parents.

/// A grinding row on a tube type is found for an item that sits under /obj/item by path and under the tubes by parent_type.
/obj/item/dq_pt_tube
	parent_type = /obj/item/light/tube

/// A material that sits under /datum/material by path and under steel by parent_type.
/datum/material/dq_pt_steel
	parent_type = /datum/material/steel
	name = "dq_pt_steel"

/// A stage that sits under /datum/work_stage by path and under the root stage by parent_type: its family is the root.
/datum/work_stage/dq_pt_root
	registry_skip = TRUE
	of = /datum/test_work_stage_member

/datum/work_stage/dq_pt_child
	parent_type = /datum/work_stage/dq_pt_root

/datum/unit_test/dq_parent_type_lookups_chain

/datum/unit_test/dq_parent_type_lookups_chain/Run()
	var/list/chain = rel_keyed_type_chain(/datum/dq_table_reparented)
	TEST_ASSERT_EQUAL(length(chain), 2, "the keyed-relation chain has the type and its parent_type parent, got [json_encode(chain)]")
	TEST_ASSERT_EQUAL(chain[2], "[/datum/dq_table_reparent_base]", "the keyed-relation chain follows parent_type")
	TEST_ASSERT_EQUAL(definition_type_depth(/datum/dq_table_reparented), 2, "the definition depth counts the parent_type hop")
	var/list/by_type = list()
	by_type[/datum/dq_table_reparent_base] = 5
	TEST_ASSERT_EQUAL(_dq_resolve_typed_default(/datum/dq_table_reparented, by_type, list(), 0), 5, "a typed default is found on the parent_type parent")

/datum/unit_test/dq_parent_type_lookups_variants

/datum/unit_test/dq_parent_type_lookups_variants/Run()
	GLOB.dq_variant_tables[/datum/dq_table_reparent_base] = "dq_variants_property_test"
	var/list/found = dq_variant_table(/datum/dq_table_reparented)
	GLOB.dq_variant_tables -= /datum/dq_table_reparent_base
	TEST_ASSERT_EQUAL(found, GLOB.dq_variants_property_test, "the variant table of the parent_type parent covers the child")

/datum/unit_test/dq_parent_type_lookups_content

/datum/unit_test/dq_parent_type_lookups_content/Run()
	var/datum/xform/tube_rule = grinding_item_rule_for(/obj/item/light/tube)
	TEST_ASSERT(tube_rule, "the light tubes have a grinding row")
	TEST_ASSERT_EQUAL(grinding_item_rule_for(/obj/item/dq_pt_tube), tube_rule, "an item under the tubes by parent_type finds the tubes' row")
	var/datum/material/steel/real = new
	var/datum/material/dq_pt_steel/fixture = new
	TEST_ASSERT_EQUAL(length(stack_material_recipes(fixture)), length(stack_material_recipes(real)), "a material under steel by parent_type gets steel's recipes")
	qdel(real)
	qdel(fixture)

/datum/unit_test/dq_parent_type_lookups_stage_family

/datum/unit_test/dq_parent_type_lookups_stage_family/Run()
	var/datum/definition_registry/reg = new
	reg.include_skipped = TRUE
	reg.build_stages()
	var/datum/work_stage/root = reg.stage_by_type[/datum/work_stage/dq_pt_root]
	TEST_ASSERT(root, "the fixture root stage is built")
	TEST_ASSERT_EQUAL(root?.family, /datum/work_stage/dq_pt_root, "a root stage is its own family")
	var/datum/work_stage/child = reg.stage_by_type[/datum/work_stage/dq_pt_child]
	TEST_ASSERT(child, "the fixture child stage is built")
	TEST_ASSERT_EQUAL(child?.family, /datum/work_stage/dq_pt_root, "a stage under another by parent_type belongs to its family")
