// The size gun's size window closes when it is submitted, and a chemical dispenser starts with every cartridge full.

/datum/unit_test/hc_tgui/sizegun_submit_closes_window

/datum/unit_test/hc_tgui/sizegun_submit_closes_window/run_gate()
	var/mob/living/carbon/human/H = hct_actor()
	var/obj/item/gun/energy/sizegun/gun = allocate(/obj/item/gun/energy/sizegun, hct_spot())
	var/datum/request/asked = open_request(gun, /datum/prompt/number/sizegun_size, TYPE_PROC_REF(/obj/item/gun/energy/sizegun, size_selected), answerer = H, question = "Size?", default = gun.size_set_to * 100)
	var/datum/prompt/number/sizegun_size/prompt = asked
	TEST_ASSERT(istype(prompt), "the size question is a size prompt")
	var/datum/tgui_input_number/prompt/box = prompt.present(H)
	TEST_ASSERT(istype(box), "the prompt makes a number window")
	rel_set(prompt, nameof(prompt.window), box)
	var/datum/tgui/ui = hct_window(src, H, box)
	var/datum/op_result/result = test_ui(H, box, "submit", list("entry" = 150))
	TEST_ASSERT_NOTNULL(result, "the submit button is an op of the window")
	TEST_ASSERT_EQUAL(gun.size_set_to, 1.5, "the size is set")
	TEST_ASSERT(!prompt.is_open(), "the question is answered")
	TEST_ASSERT(QDELETED(ui) || !SStgui.get_open_ui(H, box), "the window is closed by the submit")
	log_world("TEST sizegun: ui deleted [QDELETED(ui)] status [ui?.status] box deleted [QDELETED(box)]")

/datum/unit_test/hc_tgui/chem_dispensers_start_with_full_cartridges

/datum/unit_test/hc_tgui/chem_dispensers_start_with_full_cartridges/run_gate()
	var/mob/living/carbon/human/H = hct_actor()
	var/checked = 0
	for(var/type in subtypesof(/obj/machinery/chemical_dispenser))
		var/obj/machinery/chemical_dispenser/proto = type
		if(!initial(proto.spawn_cartridges))
			continue
		var/obj/machinery/chemical_dispenser/D = allocate(type, hct_spot())
		for(var/label in D.cartridges)
			var/obj/item/reagent_containers/chem_disp_cartridge/C = D.cartridges[label]
			TEST_ASSERT(abs(C.reagents.total_volume - CARTRIDGE_VOLUME_LARGE) < 0.01, "[type] starts with [label] at [C.reagents.total_volume]u, not [CARTRIDGE_VOLUME_LARGE]u")
			checked++
		var/list/data = data_of(D, H)
		for(var/list/row in data["chemicals"])
			TEST_ASSERT(abs(row["volume"] - CARTRIDGE_VOLUME_LARGE) < 0.01, "[type] shows [row["name"]] as [row["volume"]]u in its grid")
	TEST_ASSERT(checked > 20, "the dispenser presets were checked ([checked] cartridges)")

/// What a number box shows as its starting value: the static window data the window opens with.
/datum/unit_test/hc_tgui/proc/hct_box_start(datum/tgui_input_number/box, mob/viewer)
	var/list/shown = present_tgui_static_data(box, viewer)
	return shown ? shown["init_value"] : null

// A size set through the gun's question is what the gun then shows: its examine text, its look, and the start of the next question.
/datum/unit_test/hc_tgui/sizegun_shows_the_size_it_was_set_to

/datum/unit_test/hc_tgui/sizegun_shows_the_size_it_was_set_to/run_gate()
	var/mob/living/carbon/human/H = hct_actor()
	var/obj/item/gun/energy/sizegun/gun = allocate(/obj/item/gun/energy/sizegun, hct_spot())
	for(var/pct in list(150, 40))
		test_prompts_reset()
		gun.select_size(H)
		var/datum/prompt/number/sizegun_size/prompt = locate(/datum/prompt/number/sizegun_size) in GLOB.test_prompts
		GLOB.test_prompts = null
		TEST_ASSERT(istype(prompt), "the gun asks for a size")
		var/datum/tgui_input_number/prompt/box = prompt.present(H)
		rel_set(prompt, nameof(prompt.window), box)
		hct_window(src, H, box)
		TEST_ASSERT_EQUAL(hct_box_start(box, H), gun.size_set_to * 100, "the question starts at the size the gun is set to")
		test_ui(H, box, "submit", list("entry" = pct))
		TEST_ASSERT(abs(gun.size_set_to - pct / 100) < 0.001, "the size is set to [pct]%")
		var/list/lines = gun.examine(H)
		TEST_ASSERT("[lines.Join(" ")]" != "" && findtext("[lines.Join(" ")]", "[pct]%"), "the examine text shows [pct]%")
	// the next question starts at what was set last
	test_prompts_reset()
	gun.select_size(H)
	var/datum/prompt/number/sizegun_size/again = locate(/datum/prompt/number/sizegun_size) in GLOB.test_prompts
	GLOB.test_prompts = null
	var/datum/tgui_input_number/prompt/second = again.present(H)
	TEST_ASSERT_EQUAL(hct_box_start(second, H), 40, "the next question starts at the size just set")
