

//SDQL2 datumized, /tg/station special!

/*
Welcome admins, badmins and coders alike, to Structured Datum Query Language.
SDQL allows you to powerfully run code on batches of objects (or single objects, it's still unmatched
even there.)
When I say "powerfully" I mean it you're in for a ride.

Ok so say you want to get a list of every mob. How does one do this?
"SELECT /mob"
This will open a list of every object in world that is a /mob.
And you can VV them if you need.

What if you want to get every mob on a *specific z-level*?
"SELECT /mob WHERE z == 4"

What if you want to select every mob on even numbered z-levels?
"SELECT /mob WHERE z % 2 == 0"

Can you see where this is going? You can select objects with an arbitrary expression.
These expressions can also do variable access and proc calls (yes, both on-object and globals!)
Keep reading!

Ok. What if you want to get every machine in the machine registry? Looping through world is kinda
slow.

"SELECT * IN GLOB.registry_members['machines']"

Here "*" as type functions as a wildcard.
We know everything in the global GLOB.registry_members['machines'] list is a machine.

You can specify "IN <expression>" to return a list to operate on.
This can be any list that you can wizard together from global variables and global proc calls.
Every variable/proc name in the "IN" block is global.
It can also be a single object, in which case the object is wrapped in a list for you.
So yeah SDQL is unironically better than VV for complex single-object operations.

You can of course combine these.
"SELECT * IN GLOB.registry_members['machines'] WHERE z == 4"
"SELECT * IN GLOB.registry_members['machines'] WHERE stat & 2" // (2 is NOPOWER, can't use defines from SDQL. Sorry!)
"SELECT * IN GLOB.registry_members['machines'] WHERE stat & 2 && z == 4"

The possibilities are endless (just don't crash the server, ok?).

Oh it gets better.

You can use "MAP <expression>" to run some code per object and use the result. For example:

"SELECT /obj/machinery/power/smes MAP [charge / capacity * 100, RCon_tag, src]"

This will give you a list of all the APCs, their charge AND RCon tag. Useful eh?

[] being a list here. Yeah you can write out lists directly without > lol lists in VV. Color matrix
shenanigans inbound.

After the "MAP" segment is executed, the rest of the query executes as if it's THAT object you just made
(here the list).
Yeah, by the way, you can chain these MAP / WHERE things FOREVER!

"SELECT /mob WHERE client MAP client WHERE holder MAP holder"

What if some dumbass admin spawned a bajillion spiders and you need to kill them all?
Oh yeah you'd rather not delete all the spiders in maintenace. Only that one room the spiders were
spawned in.

"DELETE /mob/living/carbon/superior_animal/giant_spider WHERE loc.loc == marked"

Here I used VV to mark the area they were in, and since loc.loc = area, voila.
Only the spiders in a specific area are gone.

Or you know if you want to catch spiders that crawled into lockers too (how even?)

"DELETE /mob/living/carbon/superior_animal/giant_spider WHERE global.get_area(src) == marked"

What else can you do?

Well suppose you'd rather gib those spiders instead of simply flat deleting them...

"CALL gib() ON /mob/living/carbon/superior_animal/giant_spider WHERE global.get_area(src) == marked"

Or you can have some fun..

"CALL forceMove(marked) ON /mob/living/carbon/superior_animal"

You can also run multiple queries sequentially:

"CALL forceMove(marked) ON /mob/living/carbon/superior_animal; CALL gib() ON
/mob/living/carbon/superior_animal"

And finally, you can directly modify variables on objects.

"UPDATE /mob WHERE client SET client.color = [0, 1, 0, 0, 1, 0, 0, 0, 0, 0, 1, 0, 0, 0, 0, 0]"

Don't crash the server, OK?

A quick recommendation: before you run something like a DELETE or another query.. Run it through SELECT
first.
You'd rather not gib every player on accident.
Or crash the server.

By the way, queries are slow and take a while. Be patient.
They don't hang the entire server though.

With great power comes great responsability.

Here's a slightly more formal quick reference.

The 4 queries you can do are:

"SELECT <selectors>"
"CALL <proc call> ON <selectors>"
"UPDATE <selectors> SET var=<value>,var2=<value>"
"DELETE <selectors>"

"<selectors>" in this context is "<type> [IN <source>] [chain of MAP/WHERE modifiers]"

"IN" (or "FROM", that works too but it's kinda weird to read),
is the list of objects to work on. This defaults to world if not provided.
But doing something like "IN REGISTRY_MEMBERS(REGISTRY_LIVING_MOBS)" is quite handy and can optimize your query.
All names inside the IN block are global scope, so you can do REGISTRY_MEMBERS(REGISTRY_LIVING_MOBS) (a global var) easily.
You can also run it on a single object. Because SDQL is that convenient even for single operations.

<type> filters out objects of, well, that type easily. "*" is a wildcard and just takes everything in
the source list.

And then there's the MAP/WHERE chain.
These operate on each individual object being ran through the query.
They're both expressions like IN, but unlike it the expression is scoped *on the object*.
So if you do "WHERE z == 4", this does "src.z", effectively.
If you want to access global variables, you can do `REGISTRY_MEMBERS(REGISTRY_LIVING_MOBS)`.
Same goes for procs.

MAP "changes" the object into the result of the expression.
WHERE "drops" the object if the expression is falsey (0, null or "")

What can you do inside expressions?

* Proc calls
* Variable reads
* Literals (numbers, strings, type paths, etc...)
* \ref referencing: {0x30000cc} grabs the object with \ref [0x30000cc]
* Lists: [a, b, c] or [a: b, c: d]
* Math and stuff.
* A few special variables: src (the object currently scoped on), usr (your mob),
marked (your marked datum), global(global scope)

TG ADDITIONS START:
Add USING keyword to the front of the query to use options system
The defaults aren't necessarily implemented, as there is no need to.
Available options: (D) means default
PROCCALL = (D)ASYNC, BLOCKING
SELECT = FORCE_NULLS, (D)SKIP_NULLS
PRIORITY = HIGH, (D) NORMAL
AUTOGC = (D) AUTOGC, KEEP_ALIVE

Example: USING PROCCALL = BLOCKING, SELECT = FORCE_NULLS, PRIORITY = HIGH SELECT /mob FROM world WHERE z == 1

*/

#define SDQL2_STATE_ERROR 0
#define SDQL2_STATE_IDLE 1
#define SDQL2_STATE_PRESEARCH 2
#define SDQL2_STATE_SEARCHING 3
#define SDQL2_STATE_EXECUTING 4
#define SDQL2_STATE_SWITCHING 5
#define SDQL2_STATE_HALTING 6

#define SDQL2_OPTION_SELECT_OUTPUT_SKIP_NULLS			(1<<0)
#define SDQL2_OPTION_BLOCKING_CALLS						(1<<1)
#define SDQL2_OPTION_HIGH_PRIORITY						(1<<2)		//High priority SDQL query, allow using almost all of the tick.
#define SDQL2_OPTION_DO_NOT_AUTOGC						(1<<3)

#define SDQL2_OPTIONS_DEFAULT		(SDQL2_OPTION_SELECT_OUTPUT_SKIP_NULLS)

#define SDQL2_IS_RUNNING (state == SDQL2_STATE_EXECUTING || state == SDQL2_STATE_SEARCHING || state == SDQL2_STATE_SWITCHING || state == SDQL2_STATE_PRESEARCH)
#define SDQL2_HALT_CHECK if(!SDQL2_IS_RUNNING) {state = SDQL2_STATE_HALTING; return FALSE;};

#define SDQL2_TICK_CHECK ((options & SDQL2_OPTION_HIGH_PRIORITY)? CHECK_TICK_HIGH_PRIORITY : CHECK_TICK)

#define SDQL2_STAGE_SWITCH_CHECK if(state != SDQL2_STATE_SWITCHING){\
		if(state == SDQL2_STATE_HALTING){\
			state = SDQL2_STATE_IDLE;\
			return FALSE}\
		state = SDQL2_STATE_ERROR;\
		CRASH("SDQL2 fatal error");};

ADMIN_VERB(sdql2_query, R_DEBUG, "SDQL2 Query", "Run a SDQL2 query.", ADMIN_CATEGORY_DEBUG_GAME, query_text as message)
	// Only this verb's actual ended native request supplies replay answers.
	var/list/replay_answers = list()
	if(length(args) >= 3)
		var/datum/request/resumed = args[3]
		if((istype(resumed, /datum/prompt/choice/admin_sdql_replay)) && resumed.owner == src && resumed.answerer == user.mob && resumed.outcome == REQ_ANSWERED && !resumed.is_open() && !QDELETED(resumed) && resumed.handler == PROC_REF(sdql2_query_replay_answered) && query_text == resumed.captured["original_query_text"])
			replay_answers = resumed.captured.Copy()
			replay_answers[resumed.step_name] = resumed.value
	if(!("a1" in replay_answers))
		replay_answers["original_query_text"] = args[2]
		open_request(src, /datum/prompt/choice/admin_sdql_replay, PROC_REF(sdql2_query_replay_answered), answerer = user.mob, captured = replay_answers.Copy(), step_name = "a1", buttons = TRUE, question = "Run SDQL2 Query?", title = "SDQL2", choices = list("Yes", "Cancel"))
		return
	var/prompt = replay_answers["a1"]
	if(isnull(prompt))
		return
	if (prompt != "Yes")
		return
	var/list/results = world.SDQL2_query(query_text, key_name_admin(user), "[key_name(user)]", user)
	if(length(results) == 3)
		for(var/I in 1 to 3)
			to_chat(user, span_admin(results[I]), confidential = TRUE)

/world/proc/SDQL2_query(query_text as text, log_entry1 as text, log_entry2 as text, mob/user = null) as /list /*returns: list(text)*/
	var/query_log = "executed SDQL query(s): \"[query_text]\"."
	message_admins("[log_entry1] [query_log]")
	query_log = "[log_entry2] [query_log]"
	log_game(query_log)

	var/start_time_total = REALTIMEOFDAY

	if(!length(query_text))
		return
	var/list/query_list /*: list(text) */ = SDQL2_tokenize(query_text, user)
	if(!length(query_list))
		return
	var/list/querys = SDQL_parse(query_list, user)
	if(!length(querys))
		return
	var/list/datum/SDQL2_query/running = list()
	for(var/list/query_tree in querys)
		var/datum/SDQL2_query/query = new /datum/SDQL2_query(query_tree, FALSE, TRUE, SDQL2_OPTIONS_DEFAULT, FALSE, user)
		if(QDELETED(query))
			continue
		if(user)
			query.show_next_to_key = user.ckey
		running += query
		var/msg = "Starting query #[query.id] - [query.get_query_text()]."
		if(user)
			to_chat(user, span_admin("[msg]"))
		log_admin(msg)
		query.ARun()
	var/finished = FALSE
	var/objs_all = 0
	var/objs_eligible = 0
	var/selectors_used = FALSE
	var/alist/combined_refs = alist()
	do
		CHECK_TICK
		finished = TRUE
		for(var/datum/SDQL2_query/query as anything in running)
			if(QDELETED(query))
				running -= query
				continue
			else if(query.state != SDQL2_STATE_IDLE)
				finished = FALSE
			else if(query.state == SDQL2_STATE_ERROR)
				if(user)
					to_chat(user, span_admin("SDQL query [query.get_query_text()] errored. It will NOT be automatically garbage collected. Please remove manually."))
				running -= query
			else
				if(query.finished)
					objs_all += islist(query.obj_count_all)? length(query.obj_count_all) : query.obj_count_all
					objs_eligible += islist(query.obj_count_eligible)? length(query.obj_count_eligible) : query.obj_count_eligible
					selectors_used |= query.where_switched
					for(var/select_key in query.select_refs)
						combined_refs[select_key] = TRUE
					running -= query
					//if(!CHECK_BITFIELD(query.options, SDQL2_OPTION_DO_NOT_AUTOGC))
						//QDEL_IN(query, 50) Maybe when vorestation finally ports timers..
				else
					if(user)
						to_chat(user, span_admin("SDQL query [query.get_query_text()] was halted. It will NOT be automatically garbage collected. Please remove manually."))
					running -= query
	while(!finished)

	var/end_time_total = REALTIMEOFDAY - start_time_total
	var/list/combined /*: list(text) */ = list(span_admin("SDQL query combined results: [query_text]"),\
		span_admin("SDQL query completed: [objs_all] objects selected by path, and [selectors_used ? objs_eligible : objs_all] objects executed on after WHERE filtering/MAPping if applicable."),\
		span_admin("SDQL combined querys took [DisplayTimeText(end_time_total)] to complete."))
	for(var/select_key in combined_refs)
		combined += "[select_key]"
	return combined

REGISTRY_MEMBERSHIP(/datum/SDQL2_query, REGISTRY_SDQL2_QUERIES)
/// The stat-panel button of the SDQL2 tab, made on first use: a statclick takes its name as a param(), which the lifecycle forms cannot apply
/// while the globals are still being made.
GLOBAL_DATUM(sdql2_vv_statobj, /obj/effect/statclick/SDQL2_VV_all)

/proc/sdql2_vv_statobj() as /obj/effect/statclick/SDQL2_VV_all
	if(!GLOB.sdql2_vv_statobj)
		rel_set(GLOB, nameof(GLOB.sdql2_vv_statobj), new /obj/effect/statclick/SDQL2_VV_all(null, "VIEW VARIABLES (all)", null))
	return GLOB.sdql2_vv_statobj

/// SDQL query numbers.
SERIAL_DEF(sdql_query, 1, FALSE)

/datum/SDQL2_query
	/// The actor whose usr/marked values and diagnostics this query uses; a relation view.
	var/mob/requester
	var/list/query_tree //: list(json|path)
	var/state = SDQL2_STATE_IDLE as num
	var/options = SDQL2_OPTIONS_DEFAULT as num
	var/superuser = FALSE as num		//Run things like proccalls without using admin protections
	var/allow_admin_interact = TRUE as num		//Allow admins to do things to this excluding varedit these two vars
	var/id = 0 as num //: num

	var/qdel_on_finish = FALSE as num

	//Last run
		//General
	var/finished = FALSE as num
	var/start_time as num|null
	var/end_time as num|null
	var/where_switched = FALSE as num
	var/show_next_to_key as text|null
		//Select query only
	var/alist/select_refs //: alist(num|text = num)
	var/list/select_text //: list(text)
		//Runtime tracked
			//These three are weird. For best performance, they are only a number when they're not being changed by the SDQL searching/execution code. They only become numbers when they finish changing.
	/// The counts of objects the query ran over (a number, or the list of them while a step builds it).
	var/obj_count_all = 0 //: num|list(/datum)
	var/obj_count_eligible = 0 //: num|list(/datum)
	var/obj_count_finished = 0 //: num|alist(num|text = num)

	//Statclick
	var/obj/effect/statclick/SDQL2_delete/delete_click
	var/obj/effect/statclick/SDQL2_action/action_click

CAPABILITIES(/datum/SDQL2_query)
	ref_one(nameof(requester), /mob)
	owns_one(nameof(action_click), /obj/effect/statclick/SDQL2_action)
	owns_one(nameof(delete_click), /obj/effect/statclick/SDQL2_delete)

/datum/SDQL2_query/New(list/tree /*: list(json|path) */, SU = FALSE as num, admin_interact = TRUE as num, _options = SDQL2_OPTIONS_DEFAULT as num, finished_qdel = FALSE as num, mob/user = null)
	rel_set(src, nameof(requester), user)
	join_registries()
	superuser = SU
	allow_admin_interact = admin_interact
	query_tree = tree
	options = _options
	id = next_serial(sdql_query)
	qdel_on_finish = finished_qdel
	..()

// a running query halts.
/datum/SDQL2_query/on_destroy(force as num)
	state = SDQL2_STATE_HALTING
	..()

/datum/SDQL2_query/proc/get_query_text() as text
	var/list/out = list()
	recursive_list_print(out, query_tree)
	return out.Join()

/proc/recursive_list_print(list/output = list(), list/input, datum/callback/datum_handler, datum/callback/atom_handler) as null
	output += "\[ "
	for(var/i in 1 to input.len)
		var/final = i == input.len
		var/key = input[i]

		//print the key
		if(islist(key))
			recursive_list_print(output, key, datum_handler, atom_handler)
		else if(is_proper_datum(key) && (datum_handler || (istype(key, /atom) && atom_handler)))
			if(istype(key, /atom) && atom_handler)
				output += atom_handler.Invoke(key)
			else
				output += datum_handler.Invoke(key)
		else
			output += "[key]"

		//print the value
		var/is_value = (!isnum(key) && !isnull(input[key]))
		if(is_value)
			var/value = input[key]
			if(islist(value))
				recursive_list_print(output, value, datum_handler, atom_handler)
			else if(is_proper_datum(value) && (datum_handler || (istype(value, /atom) && atom_handler)))
				if(istype(value, /atom) && atom_handler)
					output += atom_handler.Invoke(value)
				else
					output += datum_handler.Invoke(value)
			else
				output += " = [value]"

		if(!final)
			output += " , "

	output += " \]"

/datum/SDQL2_query/proc/text_state() as text
	switch(state)
		if(SDQL2_STATE_ERROR)
			return "###ERROR"
		if(SDQL2_STATE_IDLE)
			return "####IDLE"
		if(SDQL2_STATE_PRESEARCH)
			return "PRESEARCH"
		if(SDQL2_STATE_SEARCHING)
			return "SEARCHING"
		if(SDQL2_STATE_EXECUTING)
			return "EXECUTING"
		if(SDQL2_STATE_SWITCHING)
			return "SWITCHING"
		if(SDQL2_STATE_HALTING)
			return "##HALTING"

/datum/SDQL2_query/proc/generate_stat() as /list /*returns: list(list(null|text))*/
	if(!allow_admin_interact)
		return
	if(!delete_click)
		rel_set(src, nameof(delete_click), make(/obj/effect/statclick/SDQL2_delete, at = null, name = "INITIALIZING", target = src))
	if(!action_click)
		rel_set(src, nameof(action_click), make(/obj/effect/statclick/SDQL2_action, at = null, name = "INITIALIZNG", target = src))
	var/list/L /*: list(list(null|text)) */ = list()
	L[++L.len] = list("[id] ", "[delete_click.update("DELETE QUERY | STATE : [text_state()] | ALL/ELIG/FIN \
	[islist(obj_count_all)? length(obj_count_all) : (isnull(obj_count_all)? "0" : obj_count_all)]/\
	[islist(obj_count_eligible)? length(obj_count_eligible) : (isnull(obj_count_eligible)? "0" : obj_count_eligible)]/\
	[islist(obj_count_finished)? length(obj_count_finished) : (isnull(obj_count_finished)? "0" : obj_count_finished)] - [get_query_text()]")]", REF(delete_click))
	L[++L.len] = list(" ", "[action_click.update("[SDQL2_IS_RUNNING? "HALT" : "RUN"]")]", REF(action_click))
	return L

/datum/SDQL2_query/proc/delete_click(mob/user) as null
	admin_del(user)

/datum/SDQL2_query/proc/action_click(mob/user) as null
	if(SDQL2_IS_RUNNING)
		admin_halt(user)
	else
		admin_run(user)

/datum/SDQL2_query/proc/admin_halt(mob/user) as null
	if(!SDQL2_IS_RUNNING)
		return
	var/msg = "[key_name(user)] has halted query #[id]"
	message_admins(msg)
	log_admin(msg)
	state = SDQL2_STATE_HALTING

/datum/SDQL2_query/proc/admin_run(mob/user) as null
	if(SDQL2_IS_RUNNING)
		return
	var/msg = "[key_name(user)] has (re)started query #[id]"
	message_admins(msg)
	log_admin(msg)
	rel_set(src, nameof(requester), user)
	show_next_to_key = user.ckey
	ARun()

/datum/SDQL2_query/proc/admin_del(mob/user) as null
	var/msg = "[key_name(user)] has stopped + deleted query #[id]"
	message_admins(msg)
	log_admin(msg)
	spent(src, user)

/datum/SDQL2_query/proc/set_option(name as text, value) as null
	switch(name)
		if("select")
			switch(value)
				if("force_nulls")
					DISABLE_BITFIELD(options, SDQL2_OPTION_SELECT_OUTPUT_SKIP_NULLS)
		if("proccall")
			switch(value)
				if("blocking")
					ENABLE_BITFIELD(options, SDQL2_OPTION_BLOCKING_CALLS)
		if("priority")
			switch(value)
				if("high")
					ENABLE_BITFIELD(options, SDQL2_OPTION_HIGH_PRIORITY)
		if("autogc")
			switch(value)
				if("keep_alive")
					ENABLE_BITFIELD(options, SDQL2_OPTION_DO_NOT_AUTOGC)

/datum/SDQL2_query/proc/ARun() as null
	INVOKE_ASYNC(src, PROC_REF(Run)) // ALLOW(scheduler): SDQL Run is a long yielding query

/datum/SDQL2_query/proc/Run() as num
	if(SDQL2_IS_RUNNING)
		return FALSE
	if(query_tree["options"])
		for(var/name in query_tree["options"])
			var/value = query_tree["options"][name]
			set_option(name, value)
	select_refs = alist()
	select_text = null
	obj_count_all = 0
	obj_count_eligible = 0
	obj_count_finished = 0
	start_time = REALTIMEOFDAY

	state = SDQL2_STATE_PRESEARCH
	var/list/search_tree = PreSearch()
	SDQL2_STAGE_SWITCH_CHECK

	state = SDQL2_STATE_SEARCHING
	var/list/found = Search(search_tree)
	SDQL2_STAGE_SWITCH_CHECK

	state = SDQL2_STATE_EXECUTING
	Execute(found)
	SDQL2_STAGE_SWITCH_CHECK

	end_time = REALTIMEOFDAY
	state = SDQL2_STATE_IDLE
	finished = TRUE
	. = TRUE
	if(show_next_to_key)
		var/client/C = GLOB.directory[show_next_to_key]
		if(C)
			var/mob/showmob = C.mob
			to_chat(showmob, span_admin("SDQL query results: [get_query_text()]<br>\
			SDQL query completed: [islist(obj_count_all)? length(obj_count_all) : obj_count_all] objects selected by path, and \
			[where_switched? "[islist(obj_count_eligible)? length(obj_count_eligible) : obj_count_eligible] objects executed on after WHERE keyword selection." : ""]<br>\
			SDQL query took [DisplayTimeText(end_time - start_time)] to complete."))
			if(length(select_text))
				var/text = islist(select_text)? select_text.Join() : select_text
				// structured TGUI AdminReport.
				admin_report_html(showmob, "SDQL Result", text)
		show_next_to_key = null
	if(qdel_on_finish)
		spent(src)

/datum/SDQL2_query/proc/PreSearch() /*returns: json|path*/
	SDQL2_HALT_CHECK
	switch(query_tree[1])
		if("explain")
			SDQL_testout(query_tree["explain"], user = requester)
			state = SDQL2_STATE_HALTING
			return
		if("call")
			. = query_tree["on"]
		if("select", "delete", "update")
			. = query_tree[query_tree[1]]
	state = SDQL2_STATE_SWITCHING

/datum/SDQL2_query/proc/Search(list/tree) /*returns: num|list(/datum)*/
	SDQL2_HALT_CHECK
	var/type = tree[1]
	var/list/from = tree[2]
	var/list/objs = SDQL_from_objs(from)
	SDQL2_TICK_CHECK
	SDQL2_HALT_CHECK
	objs = SDQL_get_all(type, objs)
	SDQL2_TICK_CHECK
	SDQL2_HALT_CHECK

	// 1 and 2 are type and FROM.
	var/i = 3
	while (i <= tree.len)
		var/key = tree[i++]
		var/list/expression = tree[i++]
		switch (key)
			if ("map")
				for(var/j = 1 to objs.len)
					var/x = objs[j]
					objs[j] = SDQL_expression(x, expression)
					SDQL2_TICK_CHECK
					SDQL2_HALT_CHECK

			if ("where")
				where_switched = TRUE
				var/list/out = list()
				obj_count_eligible = out
				for(var/x in objs)
					if(SDQL_expression(x, expression))
						out += x
					SDQL2_TICK_CHECK
					SDQL2_HALT_CHECK
				objs = out
	if(islist(obj_count_eligible))
		obj_count_eligible = objs.len
	else
		obj_count_eligible = obj_count_all
	. = objs
	state = SDQL2_STATE_SWITCHING

/datum/SDQL2_query/proc/SDQL_from_objs(list/tree) /*returns: json|path|/datum|/world|/client|/file|/icon|/proc|/image|/mutable_appearance*/
	if("world" in tree)
		return world
	return SDQL_expression(world, tree)

/datum/SDQL2_query/proc/SDQL_get_all(type, location) /*returns: num|list(/datum)*/
	var/list/out /*: list(/datum) */ = list()
	obj_count_all = out

// If only a single object got returned, wrap it into a list so the for loops run on it.
	if(!islist(location) && location != world)
		location = list(location)

	if(type == "*")
		for(var/datum/d as anything in location)
			if(d.can_vv_get() || superuser)
				out += d
			SDQL2_TICK_CHECK
			SDQL2_HALT_CHECK
		return out
	if(istext(type))
		type = text2type(type)
	var/typecache = typecacheof(type)

	if(ispath(type, /mob))
		for(var/mob/d in location)
			if(typecache[d.type] && (d.can_vv_get() || superuser))
				out += d
			SDQL2_TICK_CHECK
			SDQL2_HALT_CHECK

	else if(ispath(type, /turf))
		for(var/turf/d in location)
			if(typecache[d.type] && (d.can_vv_get() || superuser))
				out += d
			SDQL2_TICK_CHECK
			SDQL2_HALT_CHECK

	else if(ispath(type, /obj))
		for(var/obj/d in location)
			if(typecache[d.type] && (d.can_vv_get() || superuser))
				out += d
			SDQL2_TICK_CHECK
			SDQL2_HALT_CHECK

	else if(ispath(type, /area))
		for(var/area/d in location)
			if(typecache[d.type] && (d.can_vv_get() || superuser))
				out += d
			SDQL2_TICK_CHECK
			SDQL2_HALT_CHECK

	else if(ispath(type, /atom))
		for(var/atom/d in location)
			if(typecache[d.type] && (d.can_vv_get() || superuser))
				out += d
			SDQL2_TICK_CHECK
			SDQL2_HALT_CHECK

	else if(ispath(type, /datum))
		if(location == world) //snowflake for byond shortcut
			for(var/datum/d) //stupid byond trick to have it not return atoms to make this less laggy
				if(typecache[d.type] && (d.can_vv_get() || superuser))
					out += d
				SDQL2_TICK_CHECK
				SDQL2_HALT_CHECK
		else
			for(var/datum/d in location)
				if(typecache[d.type] && (d.can_vv_get() || superuser))
					out += d
				SDQL2_TICK_CHECK
				SDQL2_HALT_CHECK
	obj_count_all = out.len
	return out

/datum/SDQL2_query/proc/Execute(list/found /*: list(/datum) */) as num
	SDQL2_HALT_CHECK
	select_refs = alist()
	select_text = list()
	switch(query_tree[1])
		if("call")
			for(var/i in found)
				if(!is_proper_datum(i))
					continue
				world.SDQL_var(i, query_tree["call"][1], null, i, superuser, src)
				obj_count_finished += 1
				SDQL2_TICK_CHECK
				SDQL2_HALT_CHECK

		if("delete")
			for(var/datum/d in found)
				lifeform_end(d, END_ENGINE)
				obj_count_finished += 1
				SDQL2_TICK_CHECK
				SDQL2_HALT_CHECK

		if("select")
			var/list/text_list = list()
			var/print_nulls = !(options & SDQL2_OPTION_SELECT_OUTPUT_SKIP_NULLS)
			obj_count_finished = select_refs
			for(var/i in found)
				SDQL_print(i, text_list, print_nulls)
				select_refs[handle_of(i) || "[i]"] = TRUE
				SDQL2_TICK_CHECK
				SDQL2_HALT_CHECK
			select_text = text_list

		if("update")
			if("set" in query_tree)
				var/list/set_list = query_tree["set"]
				for(var/matched_datum in found)
					if(!is_proper_datum(matched_datum))
						continue
					SDQL_internal_vv(matched_datum, set_list)
					obj_count_finished += 1
					SDQL2_TICK_CHECK
					SDQL2_HALT_CHECK
	if(islist(obj_count_finished))
		obj_count_finished = obj_count_finished.len
	state = SDQL2_STATE_SWITCHING

/datum/SDQL2_query/proc/SDQL_print(object, list/text_list, print_nulls = TRUE as num) as null
	if(is_proper_datum(object))
		text_list += "<A href='byond://?_src_=vars;[HREF_TOKEN_PLACEHOLDER];Vars=[REF(object)]'>[REF(object)]</A> : [object]"
		if(istype(object, /atom))
			var/atom/A = object
			var/turf/T = A.loc
			var/area/a
			if(istype(T))
				text_list += span_gray(" at") + " [T] [ADMIN_COORDJMP(T)]"
				a = T.loc
			else
				var/turf/final = get_turf(T)		//Recursive, hopefully?
				if(istype(final))
					text_list += span_gray(" at") + " [final] [ADMIN_COORDJMP(final)]"
					a = final.loc
				else
					text_list += span_gray(" at") + " nonexistant location"
			if(a)
				text_list += span_gray(" in") + " area [a]"
				if(T.loc != a)
					text_list += span_gray(" inside") + " [T]"
		text_list += "<br>"
	else if(islist(object))
		var/list/L = object
		var/first = TRUE
		text_list += "\["
		for (var/x in L)
			if (!first)
				text_list += ", "
			first = FALSE
			SDQL_print(x, text_list)
			if (!isnull(x) && !isnum(x) && L[x] != null)
				text_list += " -> "
				SDQL_print(L[L[x]])
		text_list += "]<br>"
	else
		if(isnull(object))
			if(print_nulls)
				text_list += "NULL<br>"
		else
			text_list += "[object]<br>"

/datum/SDQL2_query/CanProcCall()
	if(!allow_admin_interact)
		return FALSE
	return ..()

/datum/SDQL2_query/vv_edit_var(var_name as text, var_value /*: json|path|/datum|/client|/icon|/file|/proc|/image|/mutable_appearance */)
	if(!allow_admin_interact)
		return FALSE
	if(var_name == NAMEOF(src, superuser) || var_name == NAMEOF(src, allow_admin_interact) || var_name == NAMEOF(src, query_tree))
		return FALSE
	return ..()

/datum/SDQL2_query/proc/SDQL_internal_vv(d /*: /datum */, list/set_list) as null
	for(var/list/sets in set_list)
		var/datum/temp = d
		var/i = 0
		for(var/v in sets)
			if(++i == sets.len)
				if(superuser)
					if((v in temp.vars))
						temp.set_var_by_name(v, SDQL_expression(d, set_list[sets]))
					else if(vv_slot_named(temp, v))
						vv_slot_write(temp, vv_slot_named(temp, v), SDQL_expression(d, set_list[sets]))
					else if(type_trait_field_named(temp, v))
						vars_write(temp, v, SDQL_expression(d, set_list[sets]))
				else
					temp.vv_edit_var(v, SDQL_expression(d, set_list[sets]))
				break
			if((v in temp.vars) && (istype(temp.get_var_by_name(v), /datum) || istype(temp.get_var_by_name(v), /client)))
				temp = temp.get_var_by_name(v)
			else
				break

/datum/SDQL2_query/proc/SDQL_function_blocking(datum/object, procname as text, list/arguments, source /*: /datum */) /*returns: json|path|/datum|/world|/client|/file|/icon|/proc|/image|/mutable_appearance*/
	var/list/new_args = list()
	for(var/arg in arguments)
		new_args[++new_args.len] = SDQL_expression(source, arg)
	if(object == GLOB) // Global proc.
		sdql_center_default(procname, new_args)
		if(superuser)
			if(sdql_call_refused(null, procname, new_args, TRUE))
				return null
			return admin_global_call(procname, new_args)
		return WrapAdminProcCall(GLOBAL_PROC, "/proc/[procname]", new_args, requester)
	if(superuser)
		if(sdql_call_refused(object, procname, new_args))
			return null
		return call_named_admin(object, procname, new_args)
	return WrapAdminProcCall(object, procname, new_args, requester)

/// The guard of a call named at run time, for a superuser's CALL: shows and logs a refusal (`named_call_admin_refusal()`).
/datum/SDQL2_query/proc/sdql_call_refused(datum/object, procname as text, list/arguments, global_proc = FALSE as num) as num
	var/refusal = global_proc ? admin_global_call_refusal(procname, arguments) : named_call_admin_refusal(object, procname, arguments)
	if(!refusal)
		return FALSE
	to_chat(requester, span_warning("SDQL2: CALL refused: [refusal]"), type = MESSAGE_TYPE_WARNING)
	log_admin("[key_name(requester)] SDQL2 CALL refused: [procname]: [refusal]")
	return TRUE

/// The range wrappers (_range, _view, ...) centre on the query's requester when the query names no centre.
/datum/SDQL2_query/proc/sdql_center_default(procname as text, list/new_args) as null
	var/static/list/center_slot /*: list(text = num) */ = list("_hearers" = 2, "_ohearers" = 2, "_orange" = 2, "_oview" = 2, "_oviewers" = 2, "_range" = 2)
	var/slot = center_slot[procname]
	if(!slot || length(new_args) >= slot)
		return
	if(procname == "_hearers" && !length(new_args))
		new_args += world.view // the wrapper's own default depth
	while(length(new_args) < slot - 1)
		new_args += null
	new_args += requester

/datum/SDQL2_query/proc/SDQL_function_async(datum/object, procname as text, list/arguments, source /*: /datum */) /*returns: json|path|/datum|/world|/client|/file|/icon|/proc|/image|/mutable_appearance*/
	set waitfor = FALSE // ALLOW(scheduler): SDQL async() runs an arbitrary admin-chosen proc
	return SDQL_function_blocking(object, procname, arguments, source)

/datum/SDQL2_query/proc/SDQL_expression(datum/object, list/expression, start = 1 as num) /*returns: json|path|/datum|/world|/client|/file|/icon|/proc|/image|/mutable_appearance*/
	var/result = 0
	var/val

	for(var/i = start, i <= expression.len, i++)
		var/op = ""

		if(i > start)
			op = expression[i]
			i++

		var/list/ret = SDQL_value(object, expression, i)
		val = ret["val"]
		i = ret["i"]

		if(op != "")
			switch(op)
				if("+")
					result = (result + val)
				if("-")
					result = (result - val)
				if("*")
					result = (result * val)
				if("/")
					result = (result / val)
				if("&")
					result = (result & val)
				if("|")
					result = (result | val)
				if("^")
					result = (result ^ val)
				if("%")
					result = (result % val)
				if("=", "==")
					result = (result == val)
				if("!=", "<>")
					result = (result != val)
				if("<")
					result = (result < val)
				if("<=")
					result = (result <= val)
				if(">")
					result = (result > val)
				if(">=")
					result = (result >= val)
				if("and", "&&")
					result = (result && val)
				if("or", "||")
					result = (result || val)
				else
					to_chat(requester, span_danger("SDQL2: Unknown op [op]"), type = MESSAGE_TYPE_WARNING)
					result = null
		else
			result = val

	return result

/datum/SDQL2_query/proc/SDQL_value(datum/object, list/expression, start = 1 as num) as /list /*returns: record(val = json|path|/datum|null, i = num)*/
	var/i = start
	var/val = null

	if(i > expression.len)
		return list("val" = null, "i" = i)

	if(istype(expression[i], /list))
		val = SDQL_expression(object, expression[i])

	else if(expression[i] == "TRUE")
		val = TRUE

	else if(expression[i] == "FALSE")
		val = FALSE

	else if(expression[i] == "!")
		var/list/ret = SDQL_value(object, expression, i + 1)
		val = !ret["val"]
		i = ret["i"]

	else if(expression[i] == "~")
		var/list/ret = SDQL_value(object, expression, i + 1)
		val = ~ret["val"]
		i = ret["i"]

	else if(expression[i] == "-")
		var/list/ret = SDQL_value(object, expression, i + 1)
		val = -ret["val"]
		i = ret["i"]

	else if(expression[i] == "null")
		val = null

	else if(isnum(expression[i]))
		val = expression[i]

	else if(ispath(expression[i]))
		val = expression[i]

	else if(copytext(expression[i], 1, 2) in list("'", "\""))
		val = copytext(expression[i], 2, length(expression[i]))

	else if(expression[i] == "\[")
		var/list/expressions_list = expression[++i]
		val = list()
		for(var/list/expression_list in expressions_list)
			var/result = SDQL_expression(object, expression_list)
			var/assoc
			if(expressions_list[expression_list] != null)
				assoc = SDQL_expression(object, expressions_list[expression_list])
			if(assoc != null)
				// Need to insert the key like this to prevent duplicate keys fucking up.
				var/list/dummy = list()
				dummy[result] = assoc
				result = dummy
			val += result
	else
		val = world.SDQL_var(object, expression, i, object, superuser, src)
		i = expression.len

	return list("val" = val, "i" = i)

/proc/SDQL_parse(list/query_list, mob/user = null) as /list /*returns: list(list(json|path))*/
	var/datum/SDQL_parser/parser = new()
	var/list/querys = list()
	var/list/query_tree = list()
	var/pos = 1
	var/querys_pos = 1
	var/do_parse = 0

	for(var/val in query_list)
		if(val == ";")
			do_parse = 1
		else if(pos >= query_list.len)
			query_tree += val
			do_parse = 1

		if(do_parse)
			parser.query = query_tree
			var/list/parsed_tree
			parsed_tree = parser.parse(user)
			if(parsed_tree.len > 0)
				querys.len = querys_pos
				querys[querys_pos] = parsed_tree
				querys_pos++
			else //There was an error so don't run anything, and tell the user which query has errored.
				to_chat(user, span_danger("Parsing error on [querys_pos]\th query. Nothing was executed."), type = MESSAGE_TYPE_WARNING)
				return list()
			query_tree = list()
			do_parse = 0
		else
			query_tree += val
		pos++

	spent(parser, user)
	return querys

/proc/SDQL_testout(list/query_tree, indent = 0 as num, mob/user = null) as null
	var/static/whitespace = "&nbsp;&nbsp;&nbsp; "
	var/spaces = ""
	for(var/s = 0, s < indent, s++)
		spaces += whitespace

	for(var/item in query_tree)
		if(istype(item, /list))
			to_chat(user, "[spaces](")
			SDQL_testout(item, indent + 1, user)
			to_chat(user, "[spaces])")

		else
			to_chat(user, "[spaces][item]")

		if(!isnum(item) && query_tree[item])

			if(istype(query_tree[item], /list))
				to_chat(user, "[spaces][whitespace](")
				SDQL_testout(query_tree[item], indent + 2, user)
				to_chat(user, "[spaces][whitespace])")

			else
				to_chat(user, "[spaces][whitespace][query_tree[item]]")

//Staying as a world proc as this is called too often for changes to offset the potential IsAdminAdvancedProcCall checking overhead.
/world/proc/SDQL_var(object /*: /datum|/world */, list/expression /*: list(text) */, start = 1 as num, source /*: /datum */, superuser as num, datum/SDQL2_query/query) /*returns: json|path|/datum|/world|/client|/file|/icon|/proc|/image|/mutable_appearance*/
	var/v
	var/mob/user = query?.requester
	var/static/list/exclude /*: list(text) */ = list("usr", "src", "marked", "global")
	var/long = start < expression.len
	var/datum/D
	if(is_proper_datum(object))
		D = object

	if (object == world && (!long || expression[start + 1] == ".") && !(expression[start] in exclude))
		to_chat(user, span_danger("World variables are not allowed to be accessed. Use global."), type = MESSAGE_TYPE_WARNING)
		return null

	else if(expression [start] == "{" && long)
		if(lowertext(copytext(expression[start + 1], 1, 3)) != "0x")
			to_chat(user, span_danger("Invalid pointer syntax: [expression[start + 1]]"), type = MESSAGE_TYPE_WARNING)
			return null
		v = locate("\[[expression[start + 1]]]")
		if(!v)
			to_chat(user, span_danger("Invalid pointer: [expression[start + 1]]"), type = MESSAGE_TYPE_WARNING)
			return null
		start++
		long = start < expression.len
	else if(D != null && (!long || expression[start + 1] == ".") && (expression[start] in D.vars))
		if(D.can_vv_get(expression[start]) || superuser)
			v = D.get_var_by_name(expression[start])
		else
			v = "SECRET"
	else if(D != null && (!long || expression[start + 1] == ".") && vv_slot_named(D, expression[start]))
		v = vv_slot_value(D, vv_slot_named(D, expression[start]))
	else if(D != null && (!long || expression[start + 1] == ".") && !(expression[start] in D.vars) && type_trait_field_named(D, expression[start]))
		v = vv_var_value(D, expression[start])
	else if(D != null && long && expression[start + 1] == ":" && hascall(D, expression[start]))
		v = expression[start]
	else if(!long || expression[start + 1] == ".")
		switch(expression[start])
			if("usr")
				v = user
			if("src")
				v = source
			if("marked")
				if(user?.client?.admin_datum()?.marked_datum())
					v = user.client.admin_datum().marked_datum()
				else
					return null
			if("world")
				v = world
			if("global")
				v = GLOB
			if("MC")
				v = Kernel
			if("FS")
				v = Kernel.watchdog
			if("CFG")
				v = config
			else
				return null
	else if(object == GLOB) // Shitty ass hack kill me.
		v = expression[start]
	if(long)
		if(expression[start + 1] == ".")
			return SDQL_var(v, expression[start + 2], null, source, superuser, query)
		else if(expression[start + 1] == ":")
			return (query.options & SDQL2_OPTION_BLOCKING_CALLS)? query.SDQL_function_async(object, v, expression[start + 2], source) : query.SDQL_function_blocking(object, v, expression[start + 2], source)
		else if(expression[start + 1] == "\[" && islist(v))
			var/list/L = v
			var/index = query.SDQL_expression(source, expression[start + 2])
			if(isnum(index) && (!(round(index) == index) || L.len < index))
				to_chat(user, span_danger("Invalid list index: [index]"), type = MESSAGE_TYPE_WARNING)
				return null
			return L[index]
	return v

/proc/SDQL2_tokenize(query_text as text, mob/user = null) as /list /*returns: list(text)*/

	var/list/whitespace /*: list(text) */ = list(" ", "\n", "\t")
	var/list/single /*: list(text) */ = list("(", ")", ",", "+", "-", ".", "\[", "]", "{", "}", ";", ":")
	var/static/list/multi /*: list(text = list(text)) */ = list(
					"=" = list("", "="),
					"<" = list("", "=", ">"),
					">" = list("", "="),
					"!" = list("", "="))

	var/word = ""
	var/list/query_list /*: list(text) */ = list()
	var/len = length(query_text)

	for(var/i = 1, i <= len, i++)
		var/char = copytext(query_text, i, i + 1)

		if(char in whitespace)
			if(word != "")
				query_list += word
				word = ""

		else if(char in single)
			if(word != "")
				query_list += word
				word = ""

			query_list += char

		else if(char in multi)
			if(word != "")
				query_list += word
				word = ""

			var/char2 = copytext(query_text, i + 1, i + 2)

			if(char2 in multi[char])
				query_list += "[char][char2]"
				i++

			else
				query_list += char

		else if(char == "'")
			if(word != "")
				to_chat(user, span_red("SDQL2: You have an error in your SDQL syntax, unexpected ' in query: \"[span_gray("[query_text]")]\" following \"[span_gray("[word]")]\". Please check your syntax, and try again."))
				return null

			word = "'"

			for(i++, i <= len, i++)
				char = copytext(query_text, i, i + 1)

				if(char == "'")
					if(copytext(query_text, i + 1, i + 2) == "'")
						word += "'"
						i++

					else
						break

				else
					word += char

			if(i > len)
				to_chat(user, span_red("SDQL2: You have an error in your SDQL syntax, unmatched ' in query: \"[span_gray("[query_text]")]\". Please check your syntax, and try again."))
				return null

			query_list += "[word]'"
			word = ""

		else if(char == "\"")
			if(word != "")
				to_chat(user, span_red("SDQL2: You have an error in your SDQL syntax, unexpected \" in query: \"[span_gray("[query_text]")]\" following \"[span_gray("[word]")]\". Please check your syntax, and try again."))
				return null

			word = "\""

			for(i++, i <= len, i++)
				char = copytext(query_text, i, i + 1)

				if(char == "\"")
					if(copytext(query_text, i + 1, i + 2) == "'")
						word += "\""
						i++

					else
						break

				else
					word += char

			if(i > len)
				to_chat(user, span_red("SDQL2: You have an error in your SDQL syntax, unmatched \" in query: \"[span_gray("[query_text]")]\". Please check your syntax, and try again."))
				return null

			query_list += "[word]\""
			word = ""

		else
			word += char

	if(word != "")
		query_list += word
	return query_list

/proc/is_proper_datum(thing /*: /datum|/world */) as num
	return istype(thing, /datum) || istype(thing, /client)

CAPABILITIES(/obj/effect/statclick/SDQL2_delete)
	click_on(PROC_REF(click_input))

/// The native Click's actor and arguments, handed over by the engine (click_on(), code/engine/lifeforms/input.dm).
/obj/effect/statclick/SDQL2_delete/proc/click_input(datum/act/input/A) as num
	var/datum/SDQL2_query/Q = target
	Q.delete_click(A.actor)
	return TRUE

CAPABILITIES(/obj/effect/statclick/SDQL2_action)
	click_on(PROC_REF(click_input))

/// The native Click's actor and arguments, handed over by the engine (click_on(), code/engine/lifeforms/input.dm).
/obj/effect/statclick/SDQL2_action/proc/click_input(datum/act/input/A) as num
	var/datum/SDQL2_query/Q = target
	Q.action_click(A.actor)
	return TRUE

LIFECYCLE_KEEP_UNLESS_FORCED(/obj/effect/statclick/SDQL2_VV_all)
/obj/effect/statclick/SDQL2_VV_all
	name = "VIEW VARIABLES"

/obj/effect/statclick/SDQL2_VV_all/proc/queries_clicked(datum/act/input/A) as null
	A.actor.client.debug_variables(REGISTRY_MEMBERS(REGISTRY_SDQL2_QUERIES))



#undef SDQL2_STATE_ERROR
#undef SDQL2_STATE_IDLE
#undef SDQL2_STATE_PRESEARCH
#undef SDQL2_STATE_SEARCHING
#undef SDQL2_STATE_EXECUTING
#undef SDQL2_STATE_SWITCHING
#undef SDQL2_STATE_HALTING

// 2 undefs missing here still because of SDQL_2_parser

#undef SDQL2_OPTION_SELECT_OUTPUT_SKIP_NULLS
#undef SDQL2_OPTION_BLOCKING_CALLS
#undef SDQL2_OPTION_HIGH_PRIORITY
#undef SDQL2_OPTION_DO_NOT_AUTOGC

#undef SDQL2_OPTIONS_DEFAULT

#undef SDQL2_IS_RUNNING
#undef SDQL2_HALT_CHECK

#undef SDQL2_TICK_CHECK

#undef SDQL2_STAGE_SWITCH_CHECK

/datum/prompt/choice/admin_sdql_replay
	timeout = 0
	rights = R_DEBUG
	recheck_on_open = TRUE

/datum/prompt/choice/admin_sdql_replay/recheck_extra()
	if(!owner || QDELETED(owner) || !answerer || QDELETED(answerer))
		return "gone"
	return admin_can(answerer.client, 0) ? null : "no admin rights"

/datum/prompt/choice/admin_sdql_replay/normalize(given as text)
	return istext(given) ? given : null

/datum/prompt/choice/admin_sdql_replay/refusal(given as text)
	return null

/datum/admin_verb/sdql2_query/proc/sdql2_query_replay_answered(datum/act/request/A) as null
	if(!A.answer)
		return
	var/mob/actor = A.request.answerer
	var/client/user = actor?.client
	if(!user)
		return
	world.push_usr(actor, new /datum/callback(SSadmin_verbs, TYPE_PROC_REF(/datum/system/admin_verbs, dynamic_invoke_verb)), user, src.type, A.answer.captured["original_query_text"], A.answer)

CAPABILITIES(/obj/effect/statclick/SDQL2_VV_all)
	click_on(PROC_REF(queries_clicked))
