// Supplement the existing devour/digest order coverage with the remaining consent branches.
/datum/unit_test/requirement_burndown_consent/Run()
	var/list/pair = vore_test_pair()
	var/mob/living/carbon/human/predator = pair[1]
	var/mob/living/carbon/human/prey = pair[2]
	pref_set(prey, PREF_HEAL, PREF_NO)
	TEST_ASSERT_EQUAL(vore_consent_refusal(PREF_HEAL, predator, prey), PREF_REFUSAL, "The actual healing preference supplies its exact refusal")
	pref_set(prey, PREF_HEAL, PREF_YES)
	TEST_ASSERT_NULL(vore_consent_refusal(PREF_HEAL, predator, prey), "A live consenting prey allows healing")
	pref_set(prey, PREF_STRIP, PREF_NO)
	TEST_ASSERT_EQUAL(vore_consent_refusal(PREF_STRIP, predator, prey), PREF_REFUSAL, "The actual stripping preference supplies its exact refusal")
	TEST_ASSERT(!vore_consents(PREF_STRIP, predator, prey), "The effect's boolean consumer agrees with the refusal")
	pref_set(prey, PREF_STRIP, PREF_YES)
	TEST_ASSERT_NULL(vore_consent_refusal(PREF_STRIP, predator, prey), "The actual preference recovers stripping permission")
	TEST_ASSERT(vore_consents(PREF_STRIP, predator, prey), "The effect's boolean consumer agrees with recovery")
