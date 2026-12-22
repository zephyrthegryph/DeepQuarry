#if defined(UNIT_TESTS) || defined(SPACEMAN_DMM)

/datum/state_batch_fixture
	var/left = 0 as num
	var/right = 0 as num

STAT(/datum/state_batch_fixture, state_batch_sum, SUM)

CAPABILITIES(/datum/state_batch_fixture)
	contributes(STAT_STATE_BATCH_SUM, PROC_REF(sum_value))

/datum/state_batch_fixture/proc/sum_value(datum/act/A) as num
	return left + right

/datum/state_batch_fixture/proc/build_slice(index as num) as num
	set_left(index)
	set_right(index)
	return index < 3 ? index + 1 : null

/datum/state_batch_fixture/proc/restore_left(previous as num) as null
	set_left(previous)

/datum/state_batch_fixture/proc/write_pair(list/undo, outcome as num) as num
	state_undo(undo, src, PROC_REF(restore_left), list(left))
	set_left(5)
	state_undo(undo, src, PROC_REF(restore_left), list(left))
	set_left(8)
	if(outcome < 0)
		throw EXCEPTION("transaction test")
	return outcome

/datum/unit_test/state_transaction_rollback
	boot_needs = list()

/datum/unit_test/state_transaction_rollback/Run()
	var/datum/state_batch_fixture/F = allocate(/datum/state_batch_fixture)
	TEST_ASSERT(!state_transaction(F, TYPE_PROC_REF(/datum/state_batch_fixture, write_pair), list(0)), "refusal")
	TEST_ASSERT_EQUAL(F.left, 0, "reverse order")
	var/caught = FALSE
	try
		state_transaction(F, TYPE_PROC_REF(/datum/state_batch_fixture, write_pair), list(-1))
	catch(var/exception/fault)
		caught = !!fault
	TEST_ASSERT(caught && !F.left, "rollback before rethrow")
	TEST_ASSERT(state_transaction(F, TYPE_PROC_REF(/datum/state_batch_fixture, write_pair), list(1)), "commit")
	TEST_ASSERT_EQUAL(F.left, 8, "commit keeps writes")
	TEST_ASSERT_EQUAL(GLOB.state_batch_depth, 0, "no open state scope")
	TEST_ASSERT_EQUAL(GLOB.rel_write_batch_depth, 0, "no open relation scope")

/datum/unit_test/service_payment_rollback/Run()
	var/datum/money_account/payer = allocate(/datum/money_account)
	var/datum/money_account/provider = allocate(/datum/money_account)
	payer.set_money(100)
	// Both legs are affordable individually but not together. The second
	// debit fails after a successful sponsor payment from the same account.
	TEST_ASSERT(!state_transaction(payer, TYPE_PROC_REF(/datum/money_account, settle_payment), list(provider, 80, "Test", "Checkout", payer, 40)), "overdraw refused")
	TEST_ASSERT_EQUAL(payer.money, 100, "returned subsidy")
	TEST_ASSERT_EQUAL(provider.money, 0, "no proceeds")
	TEST_ASSERT_EQUAL(payer.total_expenses, 0, "no phantom expense")
	TEST_ASSERT_EQUAL(provider.total_revenue, 0, "no phantom revenue")
	TEST_ASSERT_EQUAL(length(payer.transaction_log), 0, "no debit row")
	TEST_ASSERT_EQUAL(length(provider.transaction_log), 0, "no credit row")
	TEST_ASSERT(state_transaction(payer, TYPE_PROC_REF(/datum/money_account, settle_payment), list(provider, 60, "Test", "Checkout", payer, 40)), "exact payment accepted")
	TEST_ASSERT_EQUAL(provider.money, 100, "both legs settled")
	TEST_ASSERT_EQUAL(payer.money, 0, "charged once")

/datum/unit_test/state_publication_batch_cursor
	boot_needs = list()

/datum/unit_test/state_publication_batch_cursor/Run()
	var/datum/state_batch_fixture/F = allocate(/datum/state_batch_fixture)
	stat_value(F, STAT_STATE_BATCH_SUM)
	job_cursor(F, TYPE_PROC_REF(/datum/state_batch_fixture, build_slice), 1, now = TRUE, batch_writes = TRUE)
	TEST_ASSERT_EQUAL(stat_value(F, STAT_STATE_BATCH_SUM), 6, "all slices published")
	TEST_ASSERT_EQUAL(GLOB.rel_write_batch_depth, 0, "no open relation scope")
	TEST_ASSERT_EQUAL(GLOB.state_batch_depth, 0, "no open state scope")

/datum/state_batch_fixture/proc/faulting_completion() as null
	throw EXCEPTION("Expected cursor completion fault")

/datum/unit_test/state_publication_cursor_fault

/datum/unit_test/state_publication_cursor_fault/Run()
	test_driver_begin()
	set_var(kernel(), "processing", TRUE)
	var/datum/state_batch_fixture/bad = allocate(/datum/state_batch_fixture)
	var/datum/state_batch_fixture/good = allocate(/datum/state_batch_fixture)
	var/before = SSkernel_jobs.faulted
	var/list/saved_capture = GLOB.caught_capture
	GLOB.caught_capture = list()
	var/datum/kernel_job/first = job_cursor(bad, TYPE_PROC_REF(/datum/state_batch_fixture, build_slice), 3, on_done = TYPE_PROC_REF(/datum/state_batch_fixture, faulting_completion), batch_writes = TRUE)
	var/datum/kernel_job/second = job_cursor(good, TYPE_PROC_REF(/datum/state_batch_fixture, build_slice), 3, batch_writes = TRUE)
	test_time(1)
	var/list/caught = GLOB.caught_capture
	GLOB.caught_capture = saved_capture
	TEST_ASSERT_EQUAL(length(caught), 1, "completion reported once")
	TEST_ASSERT_EQUAL(SSkernel_jobs.faulted - before, 1, "completion fault counted")
	TEST_ASSERT_EQUAL(good.right, 3, "jobs after a failed completion still run in the same pass")
	TEST_ASSERT(!(first in SSkernel_jobs.jobs) && !(second in SSkernel_jobs.jobs), "both cursors retired")
	test_driver_end()

/datum/state_batch_fixture/proc/outer_write() as null
	set_left(1)
	state_batch(src, PROC_REF(inner_write))
	set_left(3)

/datum/state_batch_fixture/proc/inner_write() as null
	set_right(2)
	set_left(2)

/datum/state_batch_fixture/proc/throwing_write() as null
	set_left(4)
	throw EXCEPTION("Expected state batch writer failure")

/datum/state_batch_fixture/proc/deleted_write() as null
	set_left(1)
	lifeform_end(src, END_SCOPE)

/datum/state_batch_fixture/proc/pure_write() as null
	set_left(5)

/datum/unit_test/state_publication_batch_nested
	boot_needs = list()

/datum/unit_test/state_publication_batch_nested/Run()
	var/datum/state_batch_fixture/F = allocate(/datum/state_batch_fixture)
	TEST_ASSERT_EQUAL(stat_value(F, STAT_STATE_BATCH_SUM), 0, "the actual derived stat is not initialized to its real inputs")
	var/before = GLOB.stat_evals
	state_batch(F, TYPE_PROC_REF(/datum/state_batch_fixture, outer_write))
	TEST_ASSERT_EQUAL(F.left, 3, "outer writer did not retain its last actual setter value")
	TEST_ASSERT_EQUAL(F.right, 2, "nested writer's actual setter value was lost")
	TEST_ASSERT_EQUAL(stat_value(F, STAT_STATE_BATCH_SUM), 5, "the real dependent stat did not settle from the completed cohort")
	TEST_ASSERT_EQUAL(GLOB.stat_evals - before, 2, "the repeated nested left writes published more than one actual input key")
	TEST_ASSERT_EQUAL(GLOB.state_batch_depth, 0, "nested completion left the publication batch open")
	TEST_ASSERT(!GLOB.state_batch_flushing && !length(GLOB.state_batch_pending), "nested completion left a delivery or pending queue behind")

/datum/unit_test/state_publication_batch_exception
	boot_needs = list()

/datum/unit_test/state_publication_batch_exception/Run()
	var/datum/state_batch_fixture/F = allocate(/datum/state_batch_fixture)
	stat_value(F, STAT_STATE_BATCH_SUM)
	var/caught = FALSE
	try
		state_batch(F, TYPE_PROC_REF(/datum/state_batch_fixture, throwing_write), relations = TRUE)
	catch(var/exception/fault)
		caught = findtext(fault.name, "Expected state batch writer failure") > 0
	TEST_ASSERT(caught, "the writer's real exception did not propagate")
	TEST_ASSERT_EQUAL(F.left, 4, "a completed setter was silently rolled back on writer failure")
	TEST_ASSERT_EQUAL(stat_value(F, STAT_STATE_BATCH_SUM), 4, "exception cleanup dropped the completed setter's publication")
	TEST_ASSERT_EQUAL(GLOB.rel_write_batch_depth, 0, "writer failure left a relation scope open")
	TEST_ASSERT_EQUAL(GLOB.state_batch_depth, 0, "writer failure left the batch depth raised")
	TEST_ASSERT(!GLOB.state_batch_flushing && !length(GLOB.state_batch_pending), "writer failure left publication work or flags behind")
	F.set_right(2)
	TEST_ASSERT_EQUAL(stat_value(F, STAT_STATE_BATCH_SUM), 6, "a later real setter did not publish after exception cleanup")

/datum/unit_test/state_publication_batch_dead_receiver
	boot_needs = list()

/datum/unit_test/state_publication_batch_dead_receiver/Run()
	var/datum/state_batch_fixture/F = allocate(/datum/state_batch_fixture)
	state_batch(F, TYPE_PROC_REF(/datum/state_batch_fixture, deleted_write))
	TEST_ASSERT(QDELETED(F), "the real queued receiver was not deleted inside the writer")
	TEST_ASSERT_EQUAL(GLOB.state_batch_depth, 0, "deleted receiver left its batch open")
	TEST_ASSERT(!GLOB.state_batch_flushing && !length(GLOB.state_batch_pending), "deleted receiver retained weak publication records")

/datum/unit_test/state_publication_batch_purity
	boot_needs = list()

/datum/unit_test/state_publication_batch_purity/Run()
	var/datum/state_batch_fixture/F = allocate(/datum/state_batch_fixture)
	stat_value(F, STAT_STATE_BATCH_SUM)
	set_global(nameof(GLOB.op_pure_expected), TRUE)
	set_global(nameof(GLOB.op_pure_violations), list())
	op_pure_begin()
	state_batch(F, TYPE_PROC_REF(/datum/state_batch_fixture, pure_write))
	op_pure_end()
	TEST_ASSERT(length(GLOB.op_pure_violations) > 0, "batching suppressed the real setter's condition-purity guard")
	TEST_ASSERT_EQUAL(GLOB.op_pure_depth, 0, "batch completion changed the caller's balanced purity scope")
	TEST_ASSERT_EQUAL(GLOB.state_batch_depth, 0, "purity diagnostic left the publication batch open")

#endif

#if defined(UNIT_TESTS) || defined(SPACEMAN_DMM)

// A real status-source hook is synchronous, effectful, and not fault-swallowed.
// This exercises state_changed -> stat input recompute -> stat_status_changed.
/datum/state_batch_hook_fixture
	parent_type = /datum/state_batch_fixture
	var/datum/batch_peer

STAT(/datum/state_batch_hook_fixture, state_batch_pulse, MAX, base = 0, units = LIFE_CYCLE, virtual = TRUE)
CAPABILITIES(/datum/state_batch_hook_fixture)
	ref_one(nameof(batch_peer))
	contributes(STAT_STATE_BATCH_PULSE, PROC_REF(pulse_value))

/datum/state_batch_hook_fixture/proc/pulse_value(datum/act/A) as num
	return batch_peer ? 1 : left

/datum/state_batch_hook_fixture/fault/stat_status_changed(id as num, active as num)
	. = ..()
	if(id == STAT_STATE_BATCH_PULSE && active)
		throw EXCEPTION("Expected batch delivery status-hook failure")

/datum/unit_test/state_publication_batch_delivery_fault/proc/write_receivers(datum/state_batch_fixture/first, datum/state_batch_fixture/second) as null
	first.set_left(1)
	second.set_left(2)

/datum/unit_test/state_publication_batch_delivery_fault
	boot_needs = list()

/datum/unit_test/state_publication_batch_delivery_fault/Run()
	set_global("status_policies", GLOB.status_policies)
	var/datum/state_batch_hook_fixture/fault/first = allocate(/datum/state_batch_hook_fixture/fault)
	var/datum/state_batch_fixture/second = allocate(/datum/state_batch_fixture)
	stat_value(first, STAT_STATE_BATCH_PULSE)
	stat_value(second, STAT_STATE_BATCH_SUM)
	var/prior_settle_depth = GLOB.stat_settle_depth
	var/prior_writing = GLOB.stat_writing
	var/caught = FALSE
	try
		state_batch(src, PROC_REF(write_receivers), list(first, second))
	catch(var/exception/fault)
		caught = findtext(fault.name, "Expected batch delivery status-hook failure") > 0
	TEST_ASSERT_EQUAL(GLOB.stat_settle_depth, prior_settle_depth, "Delivery fault leaked the real stat settle nesting depth")
	TEST_ASSERT_EQUAL(GLOB.stat_writing, prior_writing, "Delivery fault leaked the stat publication guard")
	TEST_ASSERT(caught, "The actual synchronous status-hook delivery fault was swallowed")
	TEST_ASSERT_EQUAL(stat_value(first, STAT_STATE_BATCH_PULSE), 1, "First receiver's real settled contribution was lost")
	TEST_ASSERT_EQUAL(stat_value(second, STAT_STATE_BATCH_SUM), 2, "A later live receiver lost its publication after the first delivery fault")
	TEST_ASSERT_EQUAL(GLOB.state_batch_depth, 0, "Delivery fault left the writer boundary raised")
	TEST_ASSERT(!GLOB.state_batch_flushing && !length(GLOB.state_batch_pending), "Delivery fault left queued publication work")
	second.set_right(3)
	TEST_ASSERT_EQUAL(stat_value(second, STAT_STATE_BATCH_SUM), 5, "Subsequent ordinary publication stopped after the fault")

/datum/state_batch_hook_fixture/reentrant
	var/active_edges = 0

/datum/state_batch_hook_fixture/reentrant/stat_status_changed(id as num, active as num)
	. = ..()
	if(id == STAT_STATE_BATCH_PULSE && active)
		active_edges++
		state_batch(src, PROC_REF(write_right))

/datum/state_batch_hook_fixture/reentrant/proc/write_left() as null
	set_left(1)

/datum/state_batch_hook_fixture/reentrant/proc/write_right() as null
	set_right(2)

/datum/unit_test/state_publication_batch_reentrant_delivery
	boot_needs = list()

/datum/unit_test/state_publication_batch_reentrant_delivery/Run()
	set_global("status_policies", GLOB.status_policies)
	var/datum/state_batch_hook_fixture/reentrant/F = allocate(/datum/state_batch_hook_fixture/reentrant)
	var/list/inherited_reads = change_read_keys(F, "sum_value")
	TEST_ASSERT((nameof(F.left) in inherited_reads) && (nameof(F.right) in inherited_reads), "An explicit parent_type must preserve the inherited contribution's actual read keys")
	stat_value(F, STAT_STATE_BATCH_PULSE)
	stat_value(F, STAT_STATE_BATCH_SUM)
	state_batch(F, TYPE_PROC_REF(/datum/state_batch_hook_fixture/reentrant, write_left))
	TEST_ASSERT_EQUAL(F.active_edges, 1, "Real status-source delivery did not execute exactly once")
	TEST_ASSERT_EQUAL(F.right, 2, "Reentrant status-hook writer never installed its tracked value")
	TEST_ASSERT_EQUAL(stat_value(F, STAT_STATE_BATCH_SUM), 3, "Reentrant publication cohort was replaced or lost during flush")
	TEST_ASSERT_EQUAL(GLOB.state_batch_depth, 0, "Reentrant delivery left a nested boundary open")
	TEST_ASSERT(!GLOB.state_batch_flushing && !length(GLOB.state_batch_pending), "Reentrant delivery left the second cohort undelivered")
	F.set_right(4)
	TEST_ASSERT_EQUAL(stat_value(F, STAT_STATE_BATCH_SUM), 5, "Normal tracked publication failed after reentrant delivery")

/datum/unit_test/state_publication_relation_fault
	boot_needs = list()

/datum/unit_test/state_publication_relation_fault/proc/write_links(datum/state_batch_hook_fixture/first, datum/state_batch_hook_fixture/second) as null
	rel_set(first, nameof(first.batch_peer), src)
	rel_set(second, nameof(second.batch_peer), src)
	first.set_right(3)

/datum/unit_test/state_publication_relation_fault/Run()
	set_global("status_policies", GLOB.status_policies)
	var/datum/state_batch_hook_fixture/fault/first = allocate(/datum/state_batch_hook_fixture/fault)
	var/datum/state_batch_hook_fixture/reentrant/second = allocate(/datum/state_batch_hook_fixture/reentrant)
	stat_value(first, STAT_STATE_BATCH_PULSE)
	stat_value(first, STAT_STATE_BATCH_SUM)
	stat_value(second, STAT_STATE_BATCH_PULSE)
	stat_value(second, STAT_STATE_BATCH_SUM)
	var/caught = FALSE
	try
		state_batch(src, PROC_REF(write_links), list(first, second), relations = TRUE)
	catch(var/exception/fault)
		caught = findtext(fault.name, "Expected batch delivery status-hook failure") > 0
	TEST_ASSERT(caught, "first relation publication fault propagated")
	TEST_ASSERT_EQUAL(second.active_edges, 1, "the later relation delivered once")
	TEST_ASSERT_EQUAL(stat_value(first, STAT_STATE_BATCH_SUM), 3, "queued state flushed even after a relation fault")
	TEST_ASSERT_EQUAL(stat_value(second, STAT_STATE_BATCH_SUM), 2, "reentrant state flushed too")
	TEST_ASSERT_EQUAL(GLOB.rel_write_batch_depth, 0, "no leaked relation scope")
	TEST_ASSERT_EQUAL(GLOB.state_batch_depth, 0, "no leaked writer scope")
	TEST_ASSERT(!GLOB.rel_write_batch && !GLOB.state_batch_pending && !GLOB.state_batch_flushing, "both publication queues drained")

#endif
