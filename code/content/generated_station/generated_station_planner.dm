/// Deterministic PRNG used for DM-side content selection after Rust has fixed
/// the authoritative station geometry.
/datum/generated_station_prng
	var/state = 1 as num

/datum/generated_station_prng/New(seed as num)
	..()
	state = max(1, abs(round(seed || 1)) % 2147483647)

/datum/generated_station_prng/proc/next() as num
	var/high = round(state / 44488)
	var/low = state % 44488
	var/next_state = 48271 * low - 3399 * high
	state = next_state > 0 ? next_state : next_state + 2147483647
	return state

/datum/generated_station_prng/proc/next_range(minimum as num, maximum as num) as num
	var/span = maximum - minimum + 1
	if(span <= 1)
		return minimum
	return minimum + min(span - 1, round((next() / 2147483647) * span))

/// Returns the stable public designation shared by a generated station and its areas.
/proc/generated_station_designation(seed as num) as text
	var/static/list/station_names /*: list(text) */ = list("Theta", "Sigma", "Kappa", "Vega", "Orion", "Lyra", "Cygnus", "Draco")
	var/normalized_seed = max(1, abs(round(seed || 1)))
	var/station_name_index = (normalized_seed % length(station_names)) + 1
	return "Station [station_names[station_name_index]]-[(normalized_seed % 99) + 1]"

/proc/generated_station_department_catalog() as /list /*returns: list(/datum/generated_station_department_definition)*/
	var/list/catalog /*: list(/datum/generated_station_department_definition) */ = list()
	var/static/list/rows /*: list(tuple(text, text, num, list(text), list(text))) */ = list(
		list("command", "Command", TRUE, list("power", "atmosphere"), list("coordination")),
		list("ai", "AI Core", TRUE, list("power", "data"), list("data")),
		list("security", "Security", TRUE, list("power", "coordination", "data"), list("security")),
		list("medical", "Medical", TRUE, list("power", "atmosphere"), list("medical")),
		list("engineering", "Engineering", TRUE, list("logistics"), list("power", "atmosphere")),
		list("logistics", "Logistics", FALSE, list("power"), list("logistics")),
		list("docking", "Docking", TRUE, list("power", "security"), list("docking")),
	)
	for(var/list/row in rows)
		var/datum/generated_station_department_definition/definition = new
		definition.id = row[1]
		definition.name = text_or_null(row[2])
		definition.critical = num_or_null(row[3])
		definition.minimum_area = definition.critical ? 48 : 36
		definition.maximum_area = 100
		for(var/capability in row[4])
			rel_add(definition, nameof(definition.requirements), new /datum/generated_station_capability_requirement(capability))
		for(var/capability in row[5])
			rel_add(definition, nameof(definition.provisions), new /datum/generated_station_capability_provision(capability))
		catalog += definition
	return catalog


/// DM supplies semantic room and department contracts; Rust exclusively owns
/// every spatial decision in the returned station specification.
/datum/generated_station_planner
	var/workplace = FALSE as num
	var/list/workplace_brief //: list(text = num|text)
	var/error_message as text|null

/// The pending plan_async() job's state; plan_poll() polls it every tick while set (every()).
/datum/generated_station_planner/var/tmp/list/poll_state //: list(text = null|num|text)
/// plan_async()'s continuation: after(then_owner, 0, then, with = then_with + the spec). `then` is a proc-ref slot field (plan_async()'s slot).
/datum/generated_station_planner/var/tmp/then as text|null
/datum/generated_station_planner/var/tmp/datum/then_owner
/datum/generated_station_planner/var/tmp/list/then_with //: list(/datum|num|text|path|list(json))
/// TRUE when plan_async() was given an owner: a gone owner drops the continuation (as after() on a deleted owner did).
/datum/generated_station_planner/var/tmp/then_owned = FALSE as num

CAPABILITIES(/datum/generated_station_planner)
	ref_one(nameof(then_owner))
	every(PROC_REF(poll_delay), then(PROC_REF(plan_poll)), when = nameof(poll_state))

/datum/generated_station_planner/proc/poll_delay(datum/act/A) as num
	return world.tick_lag

/datum/generated_station_planner/proc/plan(seed as num, width = 160 as num, height = 160 as num) as /datum/generated_station_spec
	error_message = null
	seed = generated_station_plan_seed(seed)
	var/request_json = plan_request(seed, width, height)
	var/job_id = native_station_layout_submit(request_json)
	var/list/state /*: list(text = null|num|text) */ = list("job" = job_id, "request" = request_json, "seed" = seed)
	if(!job_id)
		return plan_failed(null, request_json, seed, "Rust planner did not return a job handle")
	// Blocking callers (tests, admin tools) wait on the Rust worker thread; the live game uses
	// plan_async(), which polls on a timer instead.
	var/status = native_job_poll(job_id)
	while(status == "PENDING")
		status = native_job_poll(job_id)
	if(!plan_ready(state, status))
		return state["spec"]
	while(!isnull(plan_fetch_slice(state)))
		continue
	return state["spec"]

/// plan() for the live game: the Rust job is polled on a timer and its result read back as lane
/// work (object_model_core.md §4.11), so nothing sleeps. When it ends, after(owner, 0, then, with = with + the spec, or
/// null: error_message says why) runs.
/datum/generated_station_planner/proc/plan_async(seed as num, width = 160 as num, height = 160 as num, then = null as text, datum/owner = null, list/with = null) as null
	PROC_SLOT(then)
	error_message = null
	src.then = then
	then_owned = !isnull(owner)
	if(owner)
		rel_set(src, nameof(then_owner), owner)
	then_with = with
	seed = generated_station_plan_seed(seed)
	var/request_json = plan_request(seed, width, height)
	var/job_id = native_station_layout_submit(request_json)
	var/list/state /*: list(text = null|num|text) */ = list("job" = job_id, "request" = request_json, "seed" = seed)
	if(!job_id)
		return plan_async_end(state, plan_failed(null, request_json, seed, "Rust planner did not return a job handle"))
	// The worker owns only immutable Rust data; the game keeps its ticks until the result is ready.
	set_poll_state(state)

/// Polls the pending Rust job (every() while poll_state is set); once it is done, reads it back.
/datum/generated_station_planner/proc/plan_poll(datum/act/timer/A) as null
	var/list/state /*: list(text = null|num|text) */ = poll_state
	if(!state)
		return
	var/status = native_job_poll(state["job"])
	if(status == "PENDING")
		return
	set_poll_state(null)
	if(plan_ready(state, status))
		job_cursor(src, PROC_REF(plan_fetch_slice), state)

/// The job finished: TRUE with the header read and the pages ready to fetch; FALSE when it failed
/// (the failure is handed on).
/datum/generated_station_planner/proc/plan_ready(list/state, status as text) as num
	if(findtext(status, "ERROR:") == 1)
		plan_async_end(state, plan_failed(state["job"], state["request"], state["seed"], copytext(status, 7)))
		return FALSE
	if(status == "CANCELLED")
		plan_async_end(state, plan_failed(state["job"], state["request"], state["seed"], "Rust planning job was cancelled"))
		return FALSE
	try
		state["root"] = json_decode(native_station_layout_section(state["job"], "header", "0", "0"))
	catch(var/exception/error) // ALLOW(silent_catch): the failure is returned through plan_failed()
		plan_async_end(state, plan_failed(state["job"], state["request"], state["seed"], "[error]"))
		return FALSE
	state["section"] = 1
	state["offset"] = 0
	state["rows"] = list()
	return TRUE

/// One page of the finished plan, so no json_decode call monopolizes a tick. Returns the state to
/// carry on with, or null once the plan is read (and handed on).
/datum/generated_station_planner/proc/plan_fetch_slice(list/state /*: list(text = null|num|text) */) as /list /*returns: list(text = null|num|text)*/
	var/list/progress = state["decode"]
	if(progress)
		var/list/errors = list()
		var/datum/generated_station_spec/spec = generated_workplace_decode(state["root"], errors, progress)
		if(length(errors))
			error_message = jointext(errors, "; ")
			log_world("Generated station Rust plan rejected for seed [state["seed"]]: [error_message]")
		else if(progress["more"])
			return state
		plan_async_end(state, spec)
		return null
	var/list/sections /*: list(text) */ = GLOB.generated_station_plan_sections
	var/section = sections[state["section"]]
	var/page_size = section == "tile_rows" ? 4 : 24
	var/list/page /*: json */
	try
		page = json_decode(native_station_layout_section(state["job"], section, num2text(state["offset"], 20), num2text(page_size, 20)))
	catch(var/exception/error) // ALLOW(silent_catch): the failure is returned through plan_failed()
		plan_async_end(state, plan_failed(state["job"], state["request"], state["seed"], "[error]"))
		return null
	if(length(page))
		var/list/rows = state["rows"]
		rows += page
		state["offset"] += length(page)
		return state
	var/list/root = state["root"]
	root[section] = state["rows"]
	if(state["section"] < length(sections))
		state["section"]++
		state["offset"] = 0
		state["rows"] = list()
		return state
	native_job_finish(state["job"])
	var/list/work = root["major"] == 2 ? list() : null
	var/datum/generated_station_spec/complete = plan_from_response(root, state["request"], state["seed"], work)
	if(work?["more"])
		state["decode"] = work
		return state
	plan_async_end(state, complete)
	return null

/datum/generated_station_planner/proc/plan_async_end(list/state /*: list(text = null|num|text) */, datum/generated_station_spec/spec) as null
	state["spec"] = spec
	if(then && (then_owner || !then_owned))
		after(then_owner, 0, then, with = (then_with || list()) + list(spec))
	then = null
	rel_clear(src, nameof(then_owner))
	then_with = null

/// The plan's array sections, read a page at a time by plan_fetch_slice().
GLOBAL_LIST_INIT(generated_station_plan_sections, list("departments", "nodes", "rooms", "doors", "edges", "tile_rows", "content_rooms", "fixtures", "networks")) //: list(text)

/// BYOND numbers cannot preserve every integer above 24 bits or serialize them without
/// scientific notation. Keep the public seed in its exact range before it crosses the strict
/// Rust JSON contract.
/proc/generated_station_plan_seed(seed as num) as num
	return max(1, abs(round(seed || 1)) % 16000000)

/datum/generated_station_planner/proc/plan_request(seed as num, width as num, height as num) as text
	if(workplace)
		var/list/brief = list("schema" = "station.catalog", "major" = 2, "seed" = num2text(round(seed), 20), "width" = width, "height" = height, "settings" = (workplace_brief || list("expedition" = 1)))
		brief["catalog_hash"] = rustg_hash_string(RUSTG_HASH_SHA256, json_encode(brief))
		return json_encode(brief)
	. = generated_station_rust_catalog_request(seed, width, height)
	#ifdef CITESTING
	rustg_file_write(., "[GLOB.log_directory]/generated-station-rust-request-[num2text(round(seed), 20)].json")
	#endif

/datum/generated_station_planner/proc/plan_failed(job_id as text, request_json as text, seed as num, message as text) as null
	if(job_id)
		native_job_finish(job_id)
	rustg_file_write(request_json, "[GLOB.log_directory]/generated-station-rust-request-[num2text(round(seed), 20)].json")
	log_world("Generated station Rust planner failed for seed [seed]: [message]")
	error_message = "[message]"
	return null

/// The spec for a finished Rust plan, or null (error_message says why).
/datum/generated_station_planner/proc/plan_from_response(list/response, request_json /*: num|text */, seed /*: num|text */, list/progress = null) as /datum/generated_station_spec
	var/list/request /*: json */ = json_decode(request_json)
	var/list/errors = list()
	var/datum/generated_station_spec/spec = generated_station_spec_from_rust_json(response, request["catalog_hash"], errors, progress)
	if(progress?["more"])
		return null
	if(!spec)
		log_world("Generated station Rust plan rejected for seed [seed]: [jointext(errors, "; ")]")
		error_message = jointext(errors, "; ")
		return null
	// Workplaces resolve concrete types as each fixture is installed.
	if(response["major"] != 2)
		spec.fixture_type_registry = generated_station_rust_fixture_registry()
	return spec
