// E3, stats: the gate fixtures of doc/rewrite/final_api.html section 19 "E3, stats" (code/tests/unit_tests/e3_stats_tests.dm).
//
// /obj/e3_rules carries one stat of each combine rule, and a FORMULA that reads one of them. /obj/e3_machine is the gated-contribution case
// (operable from broken, draw from on) and a status. /obj/e3_apc and /obj/e3_load are the fan-out of the spike: one channel var, 50 readers.
// /obj/e3_wire contributes to the stat of the entity its relation names.

/// Every rule once, so a table-driven test reads each one's base value, tie-break and override.
/obj/e3_rules
	name = "e3 rules"
	var/e3_seed = 1 as num

STAT(/obj/e3_rules, e3_all, ALL)
STAT(/obj/e3_rules, e3_any, ANY)
STAT(/obj/e3_rules, e3_sum, SUM)
STAT(/obj/e3_rules, e3_product, PRODUCT)
/obj/e3_rules/var/e3_max = null as num|null
STAT(/obj/e3_rules, e3_max, MAX)
/obj/e3_rules/var/e3_min = null as num|null
STAT(/obj/e3_rules, e3_min, MIN)
/obj/e3_rules/var/e3_top = null as text|null
STAT(/obj/e3_rules, e3_top, TOP)
/obj/e3_rules/var/e3_set = null //: list(text)|null
STAT(/obj/e3_rules, e3_set, SET)
STAT(/obj/e3_rules, e3_mask_and, MASK_AND, base = 15)
STAT(/obj/e3_rules, e3_mask_or, MASK_OR)
/obj/e3_rules/var/e3_keyed = null //: list(text = num)|null
STAT(/obj/e3_rules, e3_keyed, SUM_PER_KEY)
/obj/e3_rules/var/e3_formula = null as num|null
STAT(/obj/e3_rules, e3_formula, FORMULA, formula = PROC_REF(compute_formula), reads = list("e3_seed", "e3_sum"))


/obj/e3_rules/proc/compute_formula(datum/act/A) as num
	return e3_seed * 2 + e3_sum

/// A machine whose stats come from its own state: operable is not broken, draw is 2 while idle and 10 more while on, can_run reads operable.
/obj/e3_machine
	name = "e3 machine"
	var/broken = FALSE
	var/e3_on = FALSE

STAT(/obj/e3_machine, e3_operable, ALL)
STAT(/obj/e3_machine, e3_draw, SUM)
STAT(/obj/e3_machine, e3_can_run, ALL)
/obj/e3_machine/var/e3_stun = null as num|null
STAT(/obj/e3_machine, e3_stun, MAX, base = 0, units = LIFE_CYCLE, reapply = REAPPLY_MAX)


CAPABILITIES(/obj/e3_machine)
	contributes(STAT_E3_OPERABLE, not(nameof(broken)))
	contributes(STAT_E3_DRAW, 2)
	when(nameof(e3_on), contributes(STAT_E3_DRAW, 10))
	contributes(STAT_E3_CAN_RUN, STAT_E3_OPERABLE)
	immune_to(STATUS_E3_STUN, when = nameof(broken))

/// An immune subtype: always.
/obj/e3_machine/stoic
	name = "e3 stoic machine"

CAPABILITIES(/obj/e3_machine/stoic)
	immune_to(STATUS_E3_STUN)

/// A thing that is only a source of holds (a datum or an object, both work).
/obj/e3_source
	name = "e3 source"

/// The fan-out of the spike: an APC channel read by its loads through a relation.
/obj/e3_apc
	name = "e3 apc"
	var/channel_on = TRUE as num
	var/list/loads


CAPABILITIES(/obj/e3_apc)
	ref_many(nameof(loads), /obj/e3_load)

/obj/e3_load
	name = "e3 load"
	var/obj/e3_apc/apc

STAT(/obj/e3_load, e3_powered, ALL)

CAPABILITIES(/obj/e3_load)
	ref_one(nameof(apc), /obj/e3_apc)
	contributes(STAT_E3_POWERED, PROC_REF(apc_channel), reads = list("apc.channel_on"))

/obj/e3_load/proc/apc_channel(datum/act/A) as num
	return apc ? apc.channel_on : TRUE

/// Contributes to the stat of what its relation names (a single-valued edge: inline).
/obj/e3_wire
	name = "e3 wire"
	var/obj/e3_machine/plugged
	var/live = TRUE as num


CAPABILITIES(/obj/e3_wire)
	ref_one(nameof(plugged), /obj/e3_machine)
	when(nameof(live), contributes_to(nameof(plugged), STAT_E3_DRAW, 7))

/// Contributes to the stat of what its relation names behind a holder-proc gate (a machine's draws_equip() shape) and a var gate.
/obj/e3_pipe
	name = "e3 pipe"
	var/obj/e3_machine/plugged
	var/live = TRUE as num
	var/wide = FALSE as num


CAPABILITIES(/obj/e3_pipe)
	ref_one(nameof(plugged), /obj/e3_machine)
	when_proc(PROC_REF(draws_narrow), contributes_to(nameof(plugged), STAT_E3_DRAW, 5, reads = list("live", "wide")), reads = list("live", "wide"))
	when(nameof(wide), contributes_to(nameof(plugged), STAT_E3_DRAW, 11, key = "wide_draw"))

/obj/e3_pipe/proc/draws_narrow(datum/act/A) as num
	return live && !wide

/// A real machine, for the base stats declared on /obj/machinery.
/obj/machinery/e3_probe
	name = "e3 probe"

/// A FORMULA that throws while its fuse is lit: the marked drain's fault isolation (one row's runtime must not lose the rest of the batch).
/obj/e3_bomb
	name = "e3 bomb"
	var/e3_fuse = 0

/obj/e3_bomb/var/e3_boom = null as num|null
STAT(/obj/e3_bomb, e3_boom, FORMULA, formula = PROC_REF(compute_boom), reads = list("e3_fuse"))

/obj/e3_bomb/proc/compute_boom(datum/act/A) as num
	if(e3_fuse)
		CRASH("deliberate stat recompute fault")
	return 0
