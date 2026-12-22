// The foundation forms of the lifecycle declarations (G4), the look library without layer/behind args (G12)
// and coalesced UI pushes with ui_rights (G14): doc/rewrite/lifecycle.md "Starting state",
// doc/rewrite/look.md, doc/rewrite/operations_and_actions.md "UI".

#define REGISTRY_FORMS_PLAIN "forms_plain"
#define REGISTRY_FORMS_COND "forms_cond"
REGISTRY_DECLARE(forms_plain, REGISTRY_FORMS_PLAIN)
REGISTRY_DECLARE_CONDITIONAL(forms_cond, REGISTRY_FORMS_COND)

// ---- fixtures ----

/obj/item/fixture_forms_part
	name = "forms part"

/obj/item/fixture_forms_part/better
	name = "better forms part"

/// A relation's starting occupant (rel_one / rel_many with starts =).
/obj/item/fixture_forms_holder
	name = "forms holder"
	var/obj/item/fixture_forms_part/part
	var/part_type = /obj/item/fixture_forms_part
	var/list/spares


/// A subtype (or a map edit) of the type var picks the occupant.
/obj/item/fixture_forms_holder/better
	part_type = /obj/item/fixture_forms_part/better

/// No type in the var: nothing starts there.
/obj/item/fixture_forms_holder/empty
	part_type = null

/// A test APC that starts no cell and keeps out of its area's power and network (no terminal, no area registration), so a test
/// can allocate one anywhere and take it back whole.
/obj/machinery/power/apc/dx_test
	cell_type = null

/obj/machinery/power/apc/dx_test/init()
	return

/// An APC whose relation starts a high-capacity cell (starts = nameof(cell_type)).
/obj/machinery/power/apc/dx_test/cell_start
	cell_type = /obj/item/cell/high

/// reagents() + configure(reagents(add = | starts = | volume =)) + without(CAP_REAGENTS) (code/library/reagents/reagents.dm).
/obj/item/fixture_forms_flask
	name = "forms flask"
	var/volume = 40 as num

CAPABILITIES(/obj/item/fixture_forms_flask)
	reagents(volume_proc = PROC_REF(flask_volume), starts = list(REAGENT_ID_WATER = 10))

/// The volume per instance: a holder proc (reagents(volume_proc = PROC_REF(...))).
/obj/item/fixture_forms_flask/proc/flask_volume() as num
	return volume

CAPABILITIES(/obj/item/fixture_forms_flask/spiked)
	configure(reagents(add = list(REAGENT_ID_WATER = 5, REAGENT_ID_ETHANOL = 5), volume = 60))

/// starts = replaces the inherited contents.
CAPABILITIES(/obj/item/fixture_forms_flask/replaced)
	configure(reagents(starts = list(REAGENT_ID_ETHANOL = 3)))

/// add = on a grandchild merges after the parent's replacement; volume = replaces the volume only.
CAPABILITIES(/obj/item/fixture_forms_flask/replaced/topped)
	configure(reagents(add = list(REAGENT_ID_WATER = 2), volume = 25))

/// A volume named by nameof(): read from the holder's var at init (a mapped volume).
/obj/item/fixture_forms_flask/by_var
	volume = 55

CAPABILITIES(/obj/item/fixture_forms_flask/by_var)
	configure(reagents(volume = nameof(volume)))

CAPABILITIES(/obj/item/fixture_forms_flask/dry)
	without(CAP_REAGENTS)

CAPABILITIES(/obj/item/fixture_forms_flask/tinted)
	configure(reagents(volume = 20, starts = list(REAGENT_ID_ETHANOL = 5), tint = TRUE))

/// A reagent named by holder vars (the old DECLARE_REAGENT_FROM_VAR).
/obj/item/fixture_forms_flask/from_var
	var/reagent_id = REAGENT_ID_ETHANOL
	var/reagent_amount = 7

CAPABILITIES(/obj/item/fixture_forms_flask/from_var)
	configure(reagents(volume = 30, starts = list(), starts_from = list(nameof(reagent_id) = nameof(reagent_amount))))

/// Computed amounts and data: a var-read amount summed with a subtype's number, data from a var and from a proc.
/obj/item/fixture_forms_flask/computed
	var/units = 4
	var/list/taste = list("forms" = 1)

/obj/item/fixture_forms_flask/computed/proc/blood_units() as num
	return 6

/obj/item/fixture_forms_flask/computed/proc/blood_data() as /list
	return list("blood_type" = "O-")

CAPABILITIES(/obj/item/fixture_forms_flask/computed)
	configure(reagents(starts = list(REAGENT_ID_NUTRIMENT = nameof(units), REAGENT_ID_BLOOD = proc_value(PROC_REF(blood_units))), data = list(REAGENT_ID_NUTRIMENT = nameof(taste), REAGENT_ID_BLOOD = proc_value(PROC_REF(blood_data)))))

/obj/item/fixture_forms_flask/computed/more

CAPABILITIES(/obj/item/fixture_forms_flask/computed/more)
	configure(reagents(add = list(REAGENT_ID_NUTRIMENT = 2)))

/// A holder of a /datum/reagents subtype.
CAPABILITIES(/obj/item/fixture_forms_flask/distilling)
	configure(reagents(holder = /datum/reagents/distilling))

/// gas_store(): a mixture made at init and owned.
/obj/item/fixture_forms_tank
	name = "forms tank"
	var/datum/gas_mixture/air_contents

/obj/item/fixture_forms_tank/declared_capabilities(list/into /*: list(/datum/entry) */)
	..()
	into += gas_store(nameof(air_contents), 70, T20C, list(GAS_O2 = ONE_ATMOSPHERE))

/// membership(joins =): an ordinary and a conditional registry.
/obj/item/fixture_forms_member
	name = "forms member"

/obj/item/fixture_forms_member/declared_capabilities(list/into /*: list(/datum/entry) */)
	..()
	into += membership(joins = list(REGISTRY_FORMS_PLAIN, REGISTRY_FORMS_COND))

/// after_init(): a one-shot timer armed at init; the delay may be a holder var.
/obj/item/fixture_forms_timer
	name = "forms timer"
	var/fuse = 2 SECONDS
	var/fired = 0

CAPABILITIES(/obj/item/fixture_forms_timer)
	after_init(nameof(fuse), then(PROC_REF(go_off)))

/obj/item/fixture_forms_timer/proc/go_off(datum/act/A) as null
	fired++

/// type_verb(..., login = TRUE).
/mob/living/simple_mob/fixture_forms_login

/mob/living/simple_mob/fixture_forms_login/type_verbs()
	. = ..()
	. += type_verb(/mob/living/simple_mob/fixture_forms_login/proc/forms_player_verb, login = TRUE)
	. += /mob/living/simple_mob/fixture_forms_login/proc/forms_always_verb

/mob/living/simple_mob/fixture_forms_login/proc/forms_player_verb() as null
	set name = "FluffStation forms player verb"
	return

/mob/living/simple_mob/fixture_forms_login/proc/forms_always_verb() as null
	set name = "FluffStation forms always verb"
	return

/// A window stand-in: counts coalesced pushes (no client, no window).
/datum/tgui/forms_probe
	var/pushes = 0

/datum/tgui/forms_probe/New()
	return

/datum/tgui/forms_probe/push_coalesced()
	pushes++
	return TRUE

/datum/forms_ui_host

/datum/forms_ui_host/admin
	ui_rights = R_ADMIN

// ---- G4 ----

/// rel_one / rel_many (kind = RELK_OWNED, starts =) make the starting occupant at init, from the type var; the
/// relation's policy still decides teardown.
/datum/unit_test/forms_relation_starts/Run()
	var/turf/T = containment_floor()
	var/obj/item/fixture_forms_holder/H = allocate(/obj/item/fixture_forms_holder, T)
	TEST_ASSERT(istype(H.part, /obj/item/fixture_forms_part) && !istype(H.part, /obj/item/fixture_forms_part/better), "the starting occupant is the type var's type")
	TEST_ASSERT_EQUAL(H.part.loc, H, "made inside its holder")
	TEST_ASSERT_EQUAL(length(H.spares), 2, "a list relation starts with list(type = count)")
	var/obj/item/fixture_forms_holder/better/B = allocate(/obj/item/fixture_forms_holder/better, T)
	TEST_ASSERT(istype(B.part, /obj/item/fixture_forms_part/better), "a subtype's type var picks another occupant")
	var/obj/item/fixture_forms_holder/empty/E = allocate(/obj/item/fixture_forms_holder/empty, T)
	TEST_ASSERT_NULL(E.part, "a null type var starts nothing")
	TEST_ASSERT_EQUAL(own_entry(H, nameof(H.part))?[OWNE_KIND], OWNK_OWN, "the occupant is owned")
	TEST_ASSERT(own_table_of(H).start_vars?[nameof(H.part)], "the table lists the starting occupant")
	var/obj/item/fixture_forms_part/spilled = H.part
	qdel(H)
	TEST_ASSERT(!QDELETED(spilled) && spilled.loc == T, "OWN_SPILL drops the part when the holder goes")
	qdel(spilled)

/// The APC's cell is its relation's starting occupant (starts = nameof(cell_type)).
/datum/unit_test/forms_apc_cell_starts/Run()
	var/turf/T = containment_floor()
	var/obj/machinery/power/apc/dx_test/cell_start/A = allocate(/obj/machinery/power/apc/dx_test/cell_start, T)
	TEST_ASSERT(istype(A.cell, /obj/item/cell/high), "the APC starts with its cell_type")
	TEST_ASSERT_EQUAL(A.cell.loc, A, "inside the APC")
	var/obj/machinery/power/apc/dx_test/none = allocate(/obj/machinery/power/apc/dx_test, T)
	TEST_ASSERT_NULL(none.cell, "cell_type = null starts no cell")

/// owns_one(starts =) lands in the ownership table's starting occupants and makes the child.
/datum/unit_test/forms_default_child_wrapper/Run()
	var/obj/item/fixture_decl_probe/probe = allocate(/obj/item/fixture_decl_probe, containment_floor())
	var/list/starts = own_table_of(probe).start_vars
	TEST_ASSERT(starts?[nameof(probe.part)], "owns_one(starts =) lands in the ownership table's starting occupants")
	TEST_ASSERT(istype(probe.part, /obj/item/fixture_decl_part), "and the child is made")
	TEST_ASSERT(istype(probe.mapped_part, /obj/item/fixture_decl_part/better), "a path held in the var still wins")

/// reagents(): a holder filled at init; configure(reagents(add =)) merges, starts = replaces, volume = replaces the volume; without() drops it.
/datum/unit_test/forms_reagents/Run()
	var/turf/T = containment_floor()
	var/obj/item/fixture_forms_flask/F = allocate(/obj/item/fixture_forms_flask, T)
	TEST_ASSERT_EQUAL(F.reagents?.maximum_volume, 40, "volume answered by the holder proc")
	TEST_ASSERT_EQUAL(F.reagents.get_reagent_amount(REAGENT_ID_WATER), 10, "starting contents")
	var/obj/item/fixture_forms_flask/spiked/S = allocate(/obj/item/fixture_forms_flask/spiked, T)
	TEST_ASSERT_EQUAL(S.reagents.maximum_volume, 60, "configure(volume =) replaces the volume")
	TEST_ASSERT_EQUAL(S.reagents.get_reagent_amount(REAGENT_ID_WATER), 15, "configure(add =) merges into the inherited contents")
	TEST_ASSERT_EQUAL(S.reagents.get_reagent_amount(REAGENT_ID_ETHANOL), 5, "and brings its own")
	var/obj/item/fixture_forms_flask/replaced/R = allocate(/obj/item/fixture_forms_flask/replaced, T)
	TEST_ASSERT_EQUAL(R.reagents.get_reagent_amount(REAGENT_ID_WATER), 0, "configure(starts =) replaces the inherited contents")
	TEST_ASSERT_EQUAL(R.reagents.get_reagent_amount(REAGENT_ID_ETHANOL), 3, "with its own")
	TEST_ASSERT_EQUAL(R.reagents.maximum_volume, 40, "and keeps the inherited volume")
	var/obj/item/fixture_forms_flask/replaced/topped/top = allocate(/obj/item/fixture_forms_flask/replaced/topped, T)
	TEST_ASSERT_EQUAL(top.reagents.get_reagent_amount(REAGENT_ID_ETHANOL), 3, "an inherited replacement still applies")
	TEST_ASSERT_EQUAL(top.reagents.get_reagent_amount(REAGENT_ID_WATER), 2, "and the subtype's add goes after it")
	TEST_ASSERT_EQUAL(top.reagents.maximum_volume, 25, "volume = replaces the volume")
	var/obj/item/fixture_forms_flask/by_var/BV = allocate(/obj/item/fixture_forms_flask/by_var, T)
	TEST_ASSERT_EQUAL(BV.reagents.maximum_volume, 55, "nameof(var) reads the holder's var")
	TEST_ASSERT_EQUAL(BV.reagents.get_reagent_amount(REAGENT_ID_WATER), 10, "and keeps the inherited contents")
	var/obj/item/fixture_forms_flask/dry/D = allocate(/obj/item/fixture_forms_flask/dry, T)
	TEST_ASSERT_NULL(D.reagents, "without(CAP_REAGENTS) drops the holder")
	var/obj/item/fixture_forms_flask/tinted/tint = allocate(/obj/item/fixture_forms_flask/tinted, T)
	TEST_ASSERT_EQUAL(uppertext(copytext(tint.color, 1, 8)), uppertext(copytext(tint.reagents.get_color(), 1, 8)), "tint colours from the reagents")
	var/obj/item/fixture_forms_flask/from_var/V = allocate(/obj/item/fixture_forms_flask/from_var, T)
	TEST_ASSERT_EQUAL(V.reagents.get_reagent_amount(REAGENT_ID_ETHANOL), 7, "starts_from reads the id and amount vars")
	TEST_ASSERT_EQUAL(V.reagents.get_reagent_amount(REAGENT_ID_WATER), 0, "starts = list() empties the inherited contents")
	var/obj/item/fixture_forms_flask/computed/C = allocate(/obj/item/fixture_forms_flask/computed, T)
	TEST_ASSERT_EQUAL(C.reagents.get_reagent_amount(REAGENT_ID_NUTRIMENT), 4, "an amount named by nameof() reads the var")
	TEST_ASSERT_EQUAL(C.reagents.get_reagent_amount(REAGENT_ID_BLOOD), 6, "an amount named by PROC_REF() asks the holder")
	var/list/blood = C.reagents.get_data(REAGENT_ID_BLOOD)
	TEST_ASSERT_EQUAL(blood?["blood_type"], "O-", "data = gives the reagent the proc's data")
	var/obj/item/fixture_forms_flask/computed/more/CM = allocate(/obj/item/fixture_forms_flask/computed/more, T)
	TEST_ASSERT_EQUAL(CM.reagents.get_reagent_amount(REAGENT_ID_NUTRIMENT), 6, "a subtype's add sums with an inherited computed amount")
	var/obj/item/fixture_forms_flask/distilling/DS = allocate(/obj/item/fixture_forms_flask/distilling, T)
	TEST_ASSERT(istype(DS.reagents, /datum/reagents/distilling), "holder = picks the holder type")
	// Memory: one shared capability per declaration, nothing per instance but the holder itself.
	var/obj/item/fixture_forms_flask/F2 = allocate(/obj/item/fixture_forms_flask, T)
	TEST_ASSERT(table_cap_defs(table_of(F), CAP_REAGENTS, null)[1] == table_cap_defs(table_of(F2), CAP_REAGENTS, null)[1], "the capability is one flyweight per declaration")
	TEST_ASSERT_NULL(capability_data(F), "no per-instance capability data")
	var/obj/item/fixture_forms_part/plain_part = allocate(/obj/item/fixture_forms_part, T)
	TEST_ASSERT_NULL(plain_part.reagents, "a type without the capability allocates nothing")
	// The worked conversion: the reagent tanks.
	var/obj/structure/reagent_dispensers/watertank/high/W = allocate(/obj/structure/reagent_dispensers/watertank/high, T)
	TEST_ASSERT_EQUAL(W.reagents.maximum_volume, 5000, "the tank's volume")
	TEST_ASSERT_EQUAL(W.reagents.get_reagent_amount(REAGENT_ID_WATER), 5000, "a high-capacity tank adds its water to the plain tank's")

/// type_verb(..., login = TRUE): only once a player has had the mob; plain type_verbs() entries from init.
/datum/unit_test/forms_login_verbs/Run()
	var/mob/living/simple_mob/fixture_forms_login/M = allocate(/mob/living/simple_mob/fixture_forms_login, containment_floor())
	var/player_verb = /mob/living/simple_mob/fixture_forms_login/proc/forms_player_verb
	var/always_verb = /mob/living/simple_mob/fixture_forms_login/proc/forms_always_verb
	TEST_ASSERT(player_verb in type_verbs_login(M), "the login entry is split out")
	TEST_ASSERT(!(player_verb in type_verbs_always(M)), "and is not an always verb")
	TEST_ASSERT(always_verb in M.verbs, "a plain type verb is there from init")
	TEST_ASSERT(!(player_verb in M.verbs), "an NPC never carries a login verb")
	TEST_ASSERT(!verb_store_wants(M, M, player_verb), "the store refuses it without a player")
	// The worked conversion and the wrapper: /mob/living's player verbs (login.dm) and DECLARE_LOGIN_VERB.
	TEST_ASSERT(/mob/living/proc/escapeOOC in type_verbs_login(M), "living mobs' player verbs are login entries")
	TEST_ASSERT(!(/mob/living/proc/escapeOOC in M.verbs), "and not on an NPC")

/// gas_store(): the mixture exists at init with the declared gases, owned by the holder.
/datum/unit_test/forms_gas_store/Run()
	var/turf/T = containment_floor()
	var/obj/item/fixture_forms_tank/K = allocate(/obj/item/fixture_forms_tank, T)
	TEST_ASSERT(istype(K.air_contents, /datum/gas_mixture), "the mixture is made at init")
	TEST_ASSERT_EQUAL(K.air_contents.return_volume(), 70, "its volume")
	var/expected = ONE_ATMOSPHERE * 70 / (R_IDEAL_GAS_EQUATION * T20C)
	TEST_ASSERT(abs(K.air_contents.get_moles(GAS_O2) - expected) < 0.01, "its oxygen (P V / R T)")
	TEST_ASSERT_EQUAL(own_entry(K, nameof(K.air_contents))?[OWNE_KIND], OWNK_OWN, "owned by the holder")
	var/obj/structure/transit_tube_pod/pod = allocate(/obj/structure/transit_tube_pod, T)
	TEST_ASSERT(istype(pod.air_contents, /datum/gas_mixture), "the worked conversion: the transit pod carries its air")

/// membership(joins =): in both registries while materialized (the conditional one too), out when deleted.
/datum/unit_test/forms_membership/Run()
	var/obj/item/fixture_forms_member/M = allocate(/obj/item/fixture_forms_member, containment_floor())
	TEST_ASSERT(registry_has(REGISTRY_FORMS_PLAIN, M), "an ordinary registry is joined")
	TEST_ASSERT(registry_has(REGISTRY_FORMS_COND, M), "a conditional registry is joined at materialize")
	registry_leave(REGISTRY_FORMS_COND, M)
	TEST_ASSERT(!registry_has(REGISTRY_FORMS_COND, M), "code may still leave the conditional one")
	qdel(M)
	TEST_ASSERT(!registry_has(REGISTRY_FORMS_PLAIN, M), "deleted: out of the registry")
	var/obj/item/taperecorder/R = allocate(/obj/item/taperecorder, containment_floor())
	TEST_ASSERT(registry_has(REGISTRY_LISTENING_OBJECTS, R), "the worked conversion: a tape recorder listens")

/// after_init(): the timer is armed when the holder initializes and fires once, after its delay.
/datum/unit_test/forms_after_init/Run()
	scheduler_test_begin()
	var/obj/item/fixture_forms_timer/timer = new(containment_floor())
	TEST_ASSERT_EQUAL(timer.fired, 0, "the timer waits")
	scheduler_advance(1)
	TEST_ASSERT_EQUAL(timer.fired, 0, "still waiting at half its delay")
	scheduler_advance(2)
	TEST_ASSERT_EQUAL(timer.fired, 1, "it fired once")
	scheduler_advance(3)
	TEST_ASSERT_EQUAL(timer.fired, 1, "and only once")
	qdel(timer)
	scheduler_test_end()
	var/obj/item/broken_gun/wreck = allocate(/obj/item/broken_gun, containment_floor())
	TEST_ASSERT(after_pending(wreck, "after_init:1"), "the worked conversion: a broken gun arms its self-check")

/// Native traits preserve radiation protection and its examine output.
/datum/unit_test/forms_type_trait/Run()
	var/mob/living/carbon/human/H = allocate(/mob/living/carbon/human, containment_floor())
	var/obj/item/clothing/suit/radiation/S = allocate(/obj/item/clothing/suit/radiation, containment_floor())
	TEST_ASSERT(has_trait(S, TRAIT_RADIATION_PROTECTED_CLOTHING), "the trait is there from init")
	TEST_ASSERT(span_notice(RADIATION_CLOTHING_EXAMINE) in examine_collect(S, H), "and its examine line")
	var/obj/item/clothing/head/radiation/hood = allocate(/obj/item/clothing/head/radiation, containment_floor())
	TEST_ASSERT(has_trait(hood, TRAIT_RADIATION_PROTECTED_CLOTHING), "the actual hood also starts protected")
	TEST_ASSERT(span_notice(RADIATION_CLOTHING_EXAMINE) in examine_collect(hood, H), "the hood retains its examine line")

// ---- G14 ----

/// changed() UI marks and ui_push_mark() deliver at most one push per open window per pass.
/datum/unit_test/forms_ui_push_coalesced/Run()
	var/datum/forms_ui_host/host = new
	var/datum/tgui/forms_probe/probe = new
	host.add_open_tguis(probe)
	ui_push_flush()
	TEST_ASSERT_EQUAL(ui_push_mark(host), 1, "one window queued")
	ui_push_mark(host)
	refresh_ui(host)
	TEST_ASSERT_EQUAL(length(SSui_push.pending), 1, "marked three times, queued once")
	ui_push_flush()
	TEST_ASSERT_EQUAL(probe.pushes, 1, "one push delivered")
	TEST_ASSERT_NULL(SSui_push.pending, "the queue is empty after the pass")
	refresh_mark(host, DEP_UI)
	refresh_mark(host, DEP_UI)
	refresh_flush()
	TEST_ASSERT_EQUAL(probe.pushes, 2, "two refresh marks in one frame: one more push")
	host.remove_open_tguis(probe)

/// ui_rights: the admin state, and a refused (audited) action for anyone without the rights.
/datum/unit_test/forms_ui_rights/Run()
	var/mob/living/carbon/human/H = allocate(/mob/living/carbon/human, containment_floor())
	var/datum/tgui/forms_probe/window = new
	rel_set(window, nameof(window.user), H)
	var/datum/forms_ui_host/plain = new
	var/datum/forms_ui_host/admin/panel = new
	TEST_ASSERT_EQUAL(panel.tgui_state(H), ADMIN_STATE(R_ADMIN), "ui_rights gives the admin state")
	TEST_ASSERT_EQUAL(plain.tgui_state(H), GLOB.tgui_default_state, "no ui_rights: the default state")
	rel_clear(window, nameof(window.user))
	qdel(window) // a window left to the collector is freed without qdel() while the relation layer still holds a handle to it
	var/datum/round_status_panel/rsp = new
	TEST_ASSERT_EQUAL(rsp.ui_interface(null), "RoundStatusPanel", "the converted panel opens by tgui_id")
	TEST_ASSERT_EQUAL(rsp.tgui_state(null), ADMIN_STATE(R_ADMIN | R_EVENT | R_SERVER), "and gates by ui_rights")
	qdel(rsp)

#undef REGISTRY_FORMS_PLAIN
#undef REGISTRY_FORMS_COND

/// keeps_if(): an atom whose condition fails at init is discarded (INITIALIZE_HINT_QDEL); one whose condition holds is kept.
/obj/item/fixture_forms_keeps
	name = "forms keeps"

/obj/item/fixture_forms_keeps/proc/on_a_mob() as num
	return ismob(loc)

CAPABILITIES(/obj/item/fixture_forms_keeps)
	keeps_if(PROC_REF(on_a_mob))

/datum/unit_test/forms_keeps_if/Run()
	var/turf/T = containment_floor()
	var/obj/item/fixture_forms_keeps/loose = new(T)
	TEST_ASSERT(QDELETED(loose), "a failed keeps_if() discards the atom at init")
	var/mob/living/carbon/human/H = allocate(/mob/living/carbon/human, T)
	var/obj/item/fixture_forms_keeps/held = allocate(/obj/item/fixture_forms_keeps, H)
	TEST_ASSERT(!QDELETED(held), "a holding keeps_if() keeps it")
	TEST_ASSERT(!init_discard_pending?[held], "and leaves no mark")

/// Counts how many were made (its keeps_if() always holds).
GLOBAL_VAR_INIT(forms_keeps_children_made, 0) //: num|null
/obj/item/fixture_forms_keeps_child

/obj/item/fixture_forms_keeps_child/proc/count_made() as num
	GLOB.forms_keeps_children_made++
	return TRUE

CAPABILITIES(/obj/item/fixture_forms_keeps_child)
	keeps_if(PROC_REF(count_made))

/// A keeps_if() holder with starting contents.
/obj/item/fixture_forms_keeps_parent
	var/obj/item/fixture_forms_keeps_child/child

/obj/item/fixture_forms_keeps_parent/proc/on_a_mob() as num
	return ismob(loc)

CAPABILITIES(/obj/item/fixture_forms_keeps_parent)
	keeps_if(PROC_REF(on_a_mob))
	owns_one(nameof(child), /obj/item/fixture_forms_keeps_child, starts = /obj/item/fixture_forms_keeps_child)

/// An atom a failed keeps_if() discards skips the rest of lifeform_init() (registries, radio, adjacency) and is still discarded cleanly.
/datum/unit_test/forms_keeps_if_stops_init/Run()
	var/turf/T = containment_floor()
	var/obj/item/fixture_forms_keeps_parent/loose = new(T)
	TEST_ASSERT(QDELETED(loose), "a failed keeps_if() discards the atom")
	TEST_ASSERT(!loose.child || QDELETED(loose.child), "and what it already owned goes with it")
	TEST_ASSERT(!init_discard_pending?[loose], "and leaves no mark")
	var/mob/living/carbon/human/H = allocate(/mob/living/carbon/human, T)
	var/obj/item/fixture_forms_keeps_parent/held = allocate(/obj/item/fixture_forms_keeps_parent, H)
	TEST_ASSERT(!QDELETED(held) && held.child, "a kept one still gets its contents")

/// owns_one(starts_set =, on_lost =): the occupant is configured once built; the holder hears it leave.
/obj/item/fixture_forms_set_child
	var/tuned = 0
	var/via_setter = 0

/obj/item/fixture_forms_set_child/proc/set_via_setter(value as num) as null
	via_setter = value * 10

/obj/item/fixture_forms_set_holder
	var/obj/item/fixture_forms_set_child/child
	var/lost_count = 0

/obj/item/fixture_forms_set_holder/proc/child_lost(obj/item/fixture_forms_set_child/C) as null
	lost_count++

CAPABILITIES(/obj/item/fixture_forms_set_holder)
	owns_one(nameof(child), /obj/item/fixture_forms_set_child, starts = /obj/item/fixture_forms_set_child, starts_set = list("tuned" = 3, "via_setter" = 2), on_lost = PROC_REF(child_lost))

/datum/unit_test/forms_starts_set_on_lost/Run()
	var/turf/T = containment_floor()
	var/obj/item/fixture_forms_set_holder/H = allocate(/obj/item/fixture_forms_set_holder, T)
	TEST_ASSERT_NOTNULL(H.child, "the occupant is built before the type's own init")
	TEST_ASSERT_EQUAL(H.child.tuned, 3, "starts_set writes a var")
	TEST_ASSERT_EQUAL(H.child.via_setter, 20, "starts_set goes through set_<var>() when there is one")
	qdel(H.child)
	TEST_ASSERT_NULL(H.child, "a deleted occupant leaves the var")
	TEST_ASSERT_EQUAL(H.lost_count, 1, "on_lost hears it")

/// owns_one(starts_after =): a declared dependency builds first, whatever the declaration order.
/obj/item/fixture_forms_order_holder
	var/obj/item/fixture_forms_set_child/second
	var/obj/item/fixture_forms_set_child/first

CAPABILITIES(/obj/item/fixture_forms_order_holder)
	owns_one(nameof(second), /obj/item/fixture_forms_set_child, starts = /obj/item/fixture_forms_set_child, starts_after = nameof(first))
	owns_one(nameof(first), /obj/item/fixture_forms_set_child, starts = /obj/item/fixture_forms_set_child)

/datum/unit_test/forms_starts_after/Run()
	var/obj/item/fixture_forms_order_holder/H = allocate(/obj/item/fixture_forms_order_holder, containment_floor())
	var/list/order = own_table_of(H).start_vars
	// /obj/item starts occupants of its own (its identity): only the order of the two this type declares is pinned.
	TEST_ASSERT(order.Find(nameof(H.first)), "the dependency is a starting occupant")
	TEST_ASSERT(order.Find(nameof(H.second)), "so is the occupant that names it")
	TEST_ASSERT(order.Find(nameof(H.first)) < order.Find(nameof(H.second)), "the dependency builds first, then the occupant that names it (order [json_encode(order)])")
	TEST_ASSERT_NOTNULL(H.second, "both are built")

/// spawns_many(): one child per offset, owned, naming its parent, configured by each(); finds(): the adjacent thing after init.
/obj/item/fixture_forms_spawn_child
	var/obj/item/fixture_forms_spawner/parent
	var/size = 0

CAPABILITIES(/obj/item/fixture_forms_spawn_child)
	ref_one(nameof(parent), /obj/item/fixture_forms_spawner)

/obj/item/fixture_forms_spawner
	var/list/children
	var/obj/item/fixture_forms_spawn_child/neighbour

/obj/item/fixture_forms_spawner/proc/child_placed(obj/item/fixture_forms_spawn_child/C, list/offset) as null
	C.size = offset[3]

CAPABILITIES(/obj/item/fixture_forms_spawner)
	owns_many(nameof(children))
	spawns_many(nameof(children), /obj/item/fixture_forms_spawn_child, at = list(list(0, 0, 1), list(1, 0, 3)), back = nameof(/obj/item/fixture_forms_spawn_child::parent), each = PROC_REF(child_placed))

/obj/item/fixture_forms_finder
	var/obj/item/fixture_forms_spawn_child/neighbour

CAPABILITIES(/obj/item/fixture_forms_finder)
	ref_one(nameof(neighbour), /obj/item/fixture_forms_spawn_child)
	finds(nameof(neighbour), /obj/item/fixture_forms_spawn_child, near = NEAR_CARDINAL)

/datum/unit_test/forms_spawns_and_finds/Run()
	var/turf/T = containment_floor()
	var/obj/item/fixture_forms_spawner/S = allocate(/obj/item/fixture_forms_spawner, T)
	TEST_ASSERT_EQUAL(length(S.children), 2, "one child per offset")
	var/obj/item/fixture_forms_spawn_child/far = S.children[2]
	TEST_ASSERT_EQUAL(far.size, 3, "each() configures it from its offset")
	TEST_ASSERT_EQUAL(far.parent, S, "back = names the parent")
	TEST_ASSERT_EQUAL(get_turf(far), locate(T.x + 1, T.y, T.z), "placed at its offset")
	var/turf/west = locate(T.x - 1, T.y, T.z)
	var/obj/item/fixture_forms_finder/F = allocate(/obj/item/fixture_forms_finder, west)
	TEST_ASSERT(istype(F.neighbour, /obj/item/fixture_forms_spawn_child), "finds() links the adjacent child")
	for(var/obj/item/fixture_forms_spawn_child/C as anything in S.children.Copy())
		qdel(C)

/// setup() and name_prefix(): run when Initialize() returns, in declaration order, after the type's own code after ..().
/obj/item/fixture_forms_setup
	name = "probe"
	var/list/order

/obj/item/fixture_forms_setup/proc/first_hook() as null
	LAZYADD(order, "first")

/obj/item/fixture_forms_setup/proc/second_hook() as null
	LAZYADD(order, "second")

/obj/item/fixture_forms_setup/Initialize(mapload as num)
	. = ..()
	LAZYADD(order, "init")

CAPABILITIES(/obj/item/fixture_forms_setup)
	setup(PROC_REF(first_hook))
	setup(PROC_REF(second_hook))
	name_prefix("empty")

/datum/unit_test/forms_setup_hooks/Run()
	var/obj/item/fixture_forms_setup/S = allocate(/obj/item/fixture_forms_setup, containment_floor())
	TEST_ASSERT_EQUAL(jointext(S.order, ","), "init,first,second", "the hooks run after Initialize(), in order")
	TEST_ASSERT_EQUAL(S.name, "empty probe", "name_prefix() prefixes the name")

/// setup(PROC_REF(x), mapload = TRUE): x(mapload) at the setup phase, its init hint honoured.
/obj/item/fixture_forms_hint
	name = "hint probe"
	var/list/order
	var/saw_mapload //: num|null
	var/want_hint = INITIALIZE_HINT_NORMAL as num

/obj/item/fixture_forms_hint/proc/plain_a() as null
	LAZYADD(order, "plain_a")

/obj/item/fixture_forms_hint/proc/hinted(mapload as num) as num
	LAZYADD(order, "hinted")
	saw_mapload = mapload ? TRUE : FALSE
	return want_hint

/obj/item/fixture_forms_hint/proc/plain_b() as null
	LAZYADD(order, "plain_b")

/obj/item/fixture_forms_hint/Initialize(mapload as num)
	. = ..()
	LAZYADD(order, "init")

CAPABILITIES(/obj/item/fixture_forms_hint)
	setup(PROC_REF(plain_a))
	setup(PROC_REF(hinted), mapload = TRUE)
	setup(PROC_REF(plain_b))

/obj/item/fixture_forms_hint/discard
	want_hint = INITIALIZE_HINT_QDEL

/// A subtype that declares nothing inherits the hook.
/obj/item/fixture_forms_hint/child

/// Made with a map (mapload TRUE) or at runtime (FALSE), a type's hint hook is handed what Initialize() got.
/datum/unit_test/proc/forms_hint_make(type /*: path /atom */, mapload as num)
	if(!mapload)
		return new type(containment_floor())
	var/list/made = list()
	SSatoms.map_loader_begin("fixture_forms_hint")
	made += new type(containment_floor())
	SSatoms.map_loader_stop("fixture_forms_hint")
	SSatoms.InitializeAtoms(made.Copy())
	return made[1]

/datum/unit_test/forms_setup_hint/Run()
	var/obj/item/fixture_forms_hint/runtime = forms_hint_make(/obj/item/fixture_forms_hint, FALSE)
	TEST_ASSERT_EQUAL(runtime.saw_mapload, FALSE, "the hook gets mapload FALSE for an instance made at runtime")
	TEST_ASSERT_EQUAL(jointext(runtime.order, ","), "init,plain_a,hinted,plain_b", "the hook runs after Initialize(), among plain setup() hooks in declaration order")
	var/obj/item/fixture_forms_hint/mapped = forms_hint_make(/obj/item/fixture_forms_hint, TRUE)
	TEST_ASSERT_EQUAL(mapped.saw_mapload, TRUE, "the hook gets mapload TRUE for a map-loaded instance")
	TEST_ASSERT_EQUAL(jointext(mapped.order, ","), "init,plain_a,hinted,plain_b", "the order is the same when map loaded")
	var/obj/item/fixture_forms_hint/child/kid = forms_hint_make(/obj/item/fixture_forms_hint/child, TRUE)
	TEST_ASSERT_EQUAL(kid.saw_mapload, TRUE, "a subtype inherits the hook and gets mapload")
	TEST_ASSERT_EQUAL(jointext(kid.order, ","), "init,plain_a,hinted,plain_b", "a subtype runs the inherited hooks once, in order")
	qdel(runtime)
	qdel(mapped)
	qdel(kid)

/datum/unit_test/forms_setup_hint_qdel/Run()
	for(var/mapload in list(FALSE, TRUE))
		var/obj/item/fixture_forms_hint/discard/D = forms_hint_make(/obj/item/fixture_forms_hint/discard, mapload)
		TEST_ASSERT(QDELETED(D), "INITIALIZE_HINT_QDEL from the hook deletes the instance (mapload [mapload])")
		TEST_ASSERT_EQUAL(jointext(D.order, ","), "init,plain_a,hinted", "the hooks after the one that returned QDEL do not run (mapload [mapload])")
		TEST_ASSERT(!D.loc, "a discarded instance is out of the world (mapload [mapload])")

CAPABILITIES(/obj/item/fixture_forms_holder)
	owns_one(nameof(part), /obj/item/fixture_forms_part, on_destroy = ON_DESTROY_SPILL, starts = nameof(part_type))
	owns_many(nameof(spares), /obj/item/fixture_forms_part, count = 2)
