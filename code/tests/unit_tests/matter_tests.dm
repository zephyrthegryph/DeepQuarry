// Composition: per-type material blueprints (templates) with per-instance overrides.
// See code/modules/material_science/material_templates.dm and material_construction.dm.

// ---- Fixtures ----

MATERIAL_MIX(/obj/item/fixture_matter_test, list(MAT_STEEL = 100, MAT_GLASS = 50))
/obj/item/fixture_matter_test
	name = "matter test item"

/// Inherits its parent's mix without redeclaring it.
/obj/item/fixture_matter_test/child

/obj/item/fixture_matter_test/cleared
	MATERIAL_NONE

/obj/item/fixture_matter_test/single
	MATERIAL_BULK(MAT_STEEL, 300)

/obj/item/fixture_matter_test/tool
	material_template = /datum/material_template/tool
	material_total = 1000

/// Whether two material lists hold the same materials and amounts (within float noise).
/// Null and empty are the same: made of nothing.
/proc/matter_lists_equal(list/a, list/b /*: list(text = num) */) as num
	if(!length(a) || !length(b))
		return !length(a) && !length(b)
	if(length(a) != length(b))
		return FALSE
	for(var/mat in a)
		if(!(mat in b))
			return FALSE
		if(abs(a[mat] - b[mat]) > 0.001 * max(1, abs(a[mat])))
			return FALSE
	return TRUE

/proc/matter_text(list/L) as text
	return length(L) ? json_encode(L) : "nothing"

/proc/matter_sum(list/L) as num
	. = 0
	for(var/mat in L)
		. += L[mat]

// ---- Blueprints, overrides and copy-on-write ----

/datum/unit_test/matter_blueprints

/datum/unit_test/matter_blueprints/Run()
	// A mix: shared by every instance and inherited by a subtype.
	var/obj/item/fixture_matter_test/a = allocate(/obj/item/fixture_matter_test)
	var/obj/item/fixture_matter_test/b = allocate(/obj/item/fixture_matter_test)
	var/obj/item/fixture_matter_test/child/child = allocate(/obj/item/fixture_matter_test/child)
	TEST_ASSERT(matter_lists_equal(a.material_totals(), list(MAT_STEEL = 100, MAT_GLASS = 50)), "a mix item is made of its declared mix, got [matter_text(a.material_totals())]")
	TEST_ASSERT_NULL(material_build_view(a).overrides, "a fresh instance stores no overrides")
	TEST_ASSERT_NULL(material_build_view(a).mix, "a fresh instance stores no list of its own")
	TEST_ASSERT(a.get_material_template() == b.get_material_template(), "instances share one mix template")
	TEST_ASSERT(child.get_material_template() == a.get_material_template(), "a subtype without a declaration shares its parent's")
	TEST_ASSERT(matter_lists_equal(type_material_totals(/obj/item/fixture_matter_test/child), list(MAT_STEEL = 100, MAT_GLASS = 50)), "per-type reads inherit the mix")
	TEST_ASSERT(a.material_totals() != a.material_totals(), "totals are derived on demand, never a shared list")

	// Clearing, and a single plain material with no lists at all.
	var/obj/item/fixture_matter_test/cleared/cleared = allocate(/obj/item/fixture_matter_test/cleared)
	TEST_ASSERT(!length(cleared.material_totals()), "MATERIAL_NONE clears the parent's composition")
	TEST_ASSERT_NULL(type_material_totals(/obj/item/fixture_matter_test/cleared), "and per type")
	TEST_ASSERT_NULL(type_material_totals(/obj/item), "the base item has no composition")
	var/obj/item/fixture_matter_test/single/single = allocate(/obj/item/fixture_matter_test/single)
	TEST_ASSERT(matter_lists_equal(single.material_totals(), list(MAT_STEEL = 300)), "a bulk item is made of its one material")

	// A functional blueprint: amounts are fraction x total, overrides are per role.
	var/obj/item/fixture_matter_test/tool/t1 = allocate(/obj/item/fixture_matter_test/tool)
	var/obj/item/fixture_matter_test/tool/t2 = allocate(/obj/item/fixture_matter_test/tool)
	var/obj/item/fixture_matter_test/tool/t3 = allocate(/obj/item/fixture_matter_test/tool)
	TEST_ASSERT(matter_lists_equal(t1.material_totals(), list(MAT_STEEL = 700, MAT_PLASTIC = 300)), "the tool blueprint splits 1000 units 70/30, got [matter_text(t1.material_totals())]")
	t1.set_construction_material(MATERIAL_ROLE_GRIP, MAT_WOOD)
	TEST_ASSERT_EQUAL(t1.material_for_role(MATERIAL_ROLE_GRIP)?.name, MAT_WOOD, "the override fills its role")
	TEST_ASSERT(matter_lists_equal(t1.material_totals(), list(MAT_STEEL = 700, MAT_WOOD = 300)), "the override changes the owner's totals")
	TEST_ASSERT(matter_lists_equal(t2.material_totals(), list(MAT_STEEL = 700, MAT_PLASTIC = 300)), "another instance is unchanged")
	TEST_ASSERT_NULL(material_build_view(t2).overrides, "another instance gains no overrides")
	TEST_ASSERT(matter_lists_equal(type_material_totals(/obj/item/fixture_matter_test/tool), list(MAT_STEEL = 700, MAT_PLASTIC = 300)), "the type blueprint is unchanged")
	t3.set_construction_material(MATERIAL_ROLE_GRIP, MAT_WOOD)
	TEST_ASSERT(material_build_view(t1).overrides == material_build_view(t3).overrides, "identical overrides share one interned list")
	var/list/shared = material_build_view(t1).overrides
	t3.set_construction_material(MATERIAL_ROLE_WORKING, MAT_GOLD)
	TEST_ASSERT(material_build_view(t1).overrides == shared && length(shared) == 1, "writing one instance never edits a shared list")
	t1.set_construction_material(MATERIAL_ROLE_GRIP, MAT_PLASTIC)
	TEST_ASSERT_NULL(material_build_view(t1).overrides, "going back to the default drops the override")

	// Exact conservation: the last role takes the rounding remainder.
	var/datum/material_template/cell = material_template_singleton(/datum/material_template/cell)
	for(var/total in list(1, 7, 333, 1001, 2 * SHEET_MATERIAL_AMOUNT + 1))
		TEST_ASSERT_EQUAL(matter_sum(cell.role_amounts(total)), total, "cell roles must sum to exactly [total]")

	// Bulk holders: an arbitrary mix is genuine per-instance state.
	var/obj/item/fixture_matter_test/single/holder = allocate(/obj/item/fixture_matter_test/single)
	holder.add_materials(list(MAT_GLASS = 25))
	TEST_ASSERT(matter_lists_equal(holder.material_totals(), list(MAT_STEEL = 300, MAT_GLASS = 25)), "adding keeps what the item was made of")
	TEST_ASSERT(matter_lists_equal(single.material_totals(), list(MAT_STEEL = 300)), "adding to one item leaves another alone")
	holder.set_material_mix(null)
	TEST_ASSERT(!length(holder.material_totals()), "an empty mix means made of nothing")
	var/obj/item/fixture_matter_test/tool/scaled = allocate(/obj/item/fixture_matter_test/tool)
	scaled.scale_materials(0.5)
	TEST_ASSERT_EQUAL(matter_sum(scaled.material_totals()), 500, "scaling a blueprint scales its total")

	// Material sheets: made of their material, per sheet, with nothing stored per stack.
	var/obj/item/stack/material/steel/sheet = allocate(/obj/item/stack/material/steel)
	TEST_ASSERT(matter_lists_equal(sheet.material_totals(), sheet.material.get_matter()), "a sheet is made of its material")
	TEST_ASSERT(isnull(material_build_view(sheet).mix) && isnull(material_build_view(sheet).overrides), "a sheet stack keeps no list of its own")
