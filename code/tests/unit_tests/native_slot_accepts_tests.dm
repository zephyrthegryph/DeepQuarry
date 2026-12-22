// Native declared-slot evaluation and real equipment custody regression coverage.
/obj/fixture_native_slot_accepts
	var/admission_ready = FALSE
CAPABILITIES(/obj/fixture_native_slot_accepts)
	slot("native-slot", accepts = list(req(PROC_REF(admission_reason)), req(PROC_REF(context_reason))))
/obj/fixture_native_slot_accepts/proc/admission_reason(datum/act/op/A) as text
	return admission_ready ? null : "slot not ready"
/obj/fixture_native_slot_accepts/proc/context_reason(datum/act/op/A) as text
	return A.destination == src && A.holder == src && A.slot_id == "native-slot" && A.actor == A.mover && A.target ? null : "wrong slot query context"

/datum/unit_test/native_declared_slot_accepts/Run()
	var/turf/T = run_loc_floor_bottom_left
	var/obj/fixture_native_slot_accepts/H = allocate(/obj/fixture_native_slot_accepts, T)
	var/obj/fixture_native_slot_accepts/H2 = allocate(/obj/fixture_native_slot_accepts, T)
	var/obj/item/pen/I = allocate(/obj/item/pen, T)
	var/mob/living/simple_mob/e0_fixture/M = allocate(/mob/living/simple_mob/e0_fixture, T)
	var/datum/ledger/L = ledger_probe(H)
	var/datum/relation_definition/slot/D = L.def_by_id("native-slot")
	TEST_ASSERT(D, "Actual declared native slot was compiled")
	TEST_ASSERT_EQUAL(D, ledger_probe(H2).def_by_id("native-slot"), "Declared slot definition is immutable shared flyweight")
	TEST_ASSERT_EQUAL(D.refusal(H, I, M), "slot not ready", "Declared native slot preserves first exact refusal")
	var/list/reads = D.admission_read_keys(H, I, M)
	var/found = FALSE
	for(var/list/pair as anything in reads)
		if(pair[1] == H && pair[2] == nameof(H.admission_ready))
			found = TRUE
	TEST_ASSERT(found, "Refused native slot still exposes actual holder dependency")
	H.set_admission_ready(TRUE)
	TEST_ASSERT_NULL(D.refusal(H, I, M), "Real setter permits candidate with correct mover/destination/slot context")
	TEST_ASSERT_EQUAL(D.refusal(H2, I, M), "slot not ready", "Shared definition never binds state to first holder")
	TEST_ASSERT(move_into(H, "native-slot", I, M), "Native requirement permits real transfer")
	TEST_ASSERT_EQUAL(I.loc, H, "Real insertion changes custody")
	var/datum/ledger/after_insert = ledger_probe(H)
	var/list/insert_record = after_insert.entries[slot_known(I)]
	TEST_ASSERT_NOTNULL(insert_record, "Actual physical insertion has a ledger record; holder ledger stable=[after_insert == L], tracked=[after_insert.tracked]")
	TEST_ASSERT_EQUAL(insert_record[LEDGER_E_SLOT], "native-slot", "Actual insertion preserves requested slot id")
	TEST_ASSERT(I in after_insert.slots["native-slot"], "Actual ledger slot contains candidate; recorded=[insert_record[LEDGER_E_SLOT]], slots=[english_list(after_insert.slots)]")
	H2.set_admission_ready(TRUE)
	TEST_ASSERT(move_into(H2, "native-slot", I, M), "Real transfer to another holder removes candidate from old slot")
	TEST_ASSERT_EQUAL(I.loc, H2, "Real removal/adoption updates custody")
	var/datum/ledger/old_ledger = ledger_probe(H)
	TEST_ASSERT(!(I in old_ledger.slots["native-slot"]), "Actual old ledger slot is empty")

/datum/unit_test/native_equipment_wearer_mover/Run()
	var/turf/T = run_loc_floor_bottom_left
	var/mob/living/carbon/human/wearer = allocate(/mob/living/carbon/human, T)
	var/mob/living/carbon/human/mover = allocate(/mob/living/carbon/human, T)
	wearer.set_species(SPECIES_HUMAN)
	mover.set_species(SPECIES_HUMAN)
	var/obj/item/clothing/under/color/grey/U = allocate(/obj/item/clothing/under/color/grey, T)
	var/obj/item/pen/I = allocate(/obj/item/pen, T)
	var/obj/item/storage/wallet/B = allocate(/obj/item/storage/wallet, T)
	TEST_ASSERT(GLOB.native_equipment_acceptance, "Catalog singleton exists before native query")
	TEST_ASSERT(mover.equip_to_slot(U, SLOT_ID_UNIFORM), "Only actual mover initially wears uniform")
	var/datum/relation_definition/slot/D = ledger_probe(wearer).def_by_id(SLOT_ID_POCKET_L)
	TEST_ASSERT_EQUAL(D.refusal(wearer, I, mover), "you need a jumpsuit first", "Native catalog checks wearer rather than dressed mover")
	TEST_ASSERT(!move_into(wearer, SLOT_ID_POCKET_L, I, mover), "Real transfer refuses naked wearer despite dressed mover")
	TEST_ASSERT_EQUAL(I.loc, T, "Refusal leaves real custody untouched")
	TEST_ASSERT_NULL(wearer.get_equipped_item(SLOT_ID_POCKET_L), "Refusal leaves actual destination empty")
	TEST_ASSERT(mover.unEquip(U), "Actual uniform removal succeeds")
	TEST_ASSERT(wearer.equip_to_slot(U, SLOT_ID_UNIFORM), "Actual wearer now wears uniform")
	TEST_ASSERT_NULL(mover.get_equipped_item(SLOT_ID_UNIFORM), "Actual mover no longer wears uniform")
	TEST_ASSERT_NULL(D.refusal(wearer, I, mover), "Native catalog now permits dressed wearer with naked mover")
	TEST_ASSERT(move_into(wearer, SLOT_ID_POCKET_L, I, mover), "Distinct mover performs allowed real insertion")
	TEST_ASSERT_EQUAL(wearer.get_equipped_item(SLOT_ID_POCKET_L), I, "Actual wearer pocket contains candidate")
	TEST_ASSERT_EQUAL(I.loc, wearer, "Actual custody is wearer, not mover")
	TEST_ASSERT(move_into(B, CONTAINER_SLOT_STORAGE, I, mover), "Distinct mover performs real removal into actual storage")
	TEST_ASSERT_NULL(wearer.get_equipped_item(SLOT_ID_POCKET_L), "Actual wearer slot empties after removal")
	TEST_ASSERT_EQUAL(I.loc, B, "Actual removed candidate reaches storage")
