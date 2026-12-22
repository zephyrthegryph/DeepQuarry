// Attack messages reach admins in chat with no preference: an admin or moderator record receives them, a record with neither right does not,
// and a player (no record, no client) is not a recipient. A clientless fixture holder with the rights a test gives it.

#if defined(UNIT_TESTS) || defined(SPACEMAN_DMM)

/datum/admins/attack_log_fixture
	var/fixture_rights = NONE as num

/datum/admins/attack_log_fixture/rank_flags()
	return fixture_rights

/datum/unit_test/engine/attack_log_recipients

/datum/unit_test/engine/attack_log_recipients/run_engine(list/made /*: list(/datum) */)
	set_global("admin_datums", GLOB.admin_datums.Copy())
	set_global("deadmins", GLOB.deadmins.Copy())
	var/datum/admins/attack_log_fixture/holder = allocate(/datum/admins/attack_log_fixture, list(), "attack_log_recipients")
	GLOB.admin_datums -= "attack_log_recipients"
	holder.fixture_rights = R_ADMIN
	TEST_ASSERT(holder.receives_attack_logs(), "an admin receives attack messages")
	holder.fixture_rights = R_MOD
	TEST_ASSERT(holder.receives_attack_logs(), "a moderator receives attack messages")
	holder.fixture_rights = R_FUN
	TEST_ASSERT(!holder.receives_attack_logs(), "a record with neither right does not")
	var/client/nobody = null
	TEST_ASSERT_NULL(admin_holder_of(nobody), "a player has no record")
	// the sender runs for the (here empty) admin set without error
	msg_admin_attack("a test attack")

#endif
