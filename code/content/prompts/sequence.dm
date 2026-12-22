// Question sequences on native requests: a list of prompts asked one after another (doc/rewrite/final_api.html section 13). Moved off
// the engine's flows when it was retired; an op asks the same thing with several asks() steps.
//
//	start_ask_sequence(/datum/ask_sequence/pin_value, user, null, list(question_step("type_name", /datum/prompt/choice, question = "Type?", choices = types), ask_call(PROC_REF(value_ask))), PROC_REF(value_entered), pin = src)
//
// `steps`: each is an question_step() spec, null (skipped), or ask_call(PROC_REF(x)): a proc on the owner called as (sequence) that returns a spec, null to skip, or
// ASK_STOP to end there. Each answer (the request's value) lands in the sequence var named by its step's key when the type declares one,
// else in `answers` under the key (default: the step's index), read with get(key); later steps can depend on earlier answers. A step
// whose fields name an `answerer` asks that mob instead (consent from the other party). An optional step's cancel stores null and goes
// on; any other cancel, a "no" or a failed re-check ends the sequence and calls on_stop on the owner as (sequence, reason). When the last
// step is answered, on_done runs on the owner as (sequence). The owner is the caller's src; a /proc/ path is called globally with the
// same arguments. The sequence is deleted when it ends: its typed state is the owner's to copy in on_done.

/datum/ask_sequence
	var/list/steps //: list(list(text = json|/datum|path))
	var/step_index = 0 as num
	/// The spec of the question open now (a step proc's answer is stored under the key and flags of the spec it returned).
	var/list/open_step //: list(text = json|/datum|path)
	/// key -> answer, for keys the type declares no var for.
	var/list/answers //: list(text = json|path|/datum)
	/// What step procs, on_done and on_stop run on (a plain reference: the sequence lives only while a question is open).
	var/datum/owner
	/// Proc-ref slot fields: filled only by ask_sequence_begin() from its slots (the proc_slots lint).
	var/on_done as text|null
	var/on_stop as text|null
	/// Who answers by default, as its handle (handle_of(): never kept alive by the sequence; a client's handle ends with its connection).
	var/answerer_h //: num|text|null
	/// What the questions are about (wrapped), or null.
	var/subject_w //: list(text = num|text)|text|/datum|null
	/// Fields every step's request also gets (rights, ask_flags, usable_state: the re-checks of the whole sequence).
	var/list/common_fields //: list(text = num)
	var/done = FALSE as num
	/// TRUE when the step procs are procs of the sequence itself (called without the sequence argument): a self-contained set of questions.
	var/self_owned = FALSE as num
	/// TRUE when the owner's procs run with the answerer as usr (admin tools whose code still reads usr).
	var/as_actor = FALSE as num
	/// The sequence waiting for this one (wrapped), and the key this one's `result` is stored under in it.
	var/parent_w //: num|text|null
	var/result_key //: text|null
	/// The caller's own state for its on_done (a list the sequence never reads).
	var/list/kept //: list(text = json|path|/datum)

CAPABILITIES(/datum/ask_sequence)
	ref_one(nameof(owner))

/// The default answerer, or null when they are gone.
/datum/ask_sequence/proc/actor() as /mob
	return handle_get(answerer_h)

/// What the questions are about, or null.
/datum/ask_sequence/proc/subject() /*returns: text|list(json|path|/datum|/client|/file|/icon)|/client|/datum*/
	return rerun_unwrap(subject_w)

/// An answer so far, by key: the declared var, else from `answers`.
/datum/ask_sequence/proc/get(key as text) /*returns: json|path|/datum*/
	if(answers && (key in answers))
		return answers[key]
	if(sequence_var(key))
		return get_var_by_name(key)
	return null

/// Stores an answer: in the declared var named `key`, else in `answers`.
/datum/ask_sequence/proc/put(key as text, value) as null
	if(sequence_var(key))
		set_var_by_name(key, value)
		return
	LAZYINITLIST(answers)
	answers[key] = value

/// TRUE when `key` names a var a subtype declares (its typed state).
/datum/ask_sequence/proc/sequence_var(key as text) as num
	var/static/list/base_vars
	if(!base_vars)
		var/datum/ask_sequence/plain = new
		base_vars = list()
		for(var/name in plain.vars)
			base_vars += name
	return istext(key) && (key in vars) && !(key in base_vars)

/// The steps a sequence type asks when its starter names none (a self-contained set of questions).
/datum/ask_sequence/proc/initial_steps() as /list /*returns: list(list(text = json|/datum|path))*/
	return null

/// A step that is a proc (ask_call(PROC_REF(x))): proc_ref is a proc-ref slot field, filled only by New()'s slot.
/datum/ask_call
	var/proc_ref //: text|/proc|null

/datum/ask_call/New(step_proc /*: /proc|text */)
	PROC_SLOT(step_proc)
	proc_ref = step_proc

/// A step proc of a sequence's steps: ask_call(PROC_REF(x)).
/proc/ask_call(step_proc as text) as /datum/ask_call
	PROC_SLOT(step_proc)
	return new /datum/ask_call(step_proc)

/datum/ask_sequence/proc/call_owner(proc_ref as text, ...) /*returns: num|text|/datum/ask_call|list(json|path|/datum|/client)*/
	PROC_SLOT(proc_ref)
	return call_on_owner(FALSE, proc_ref, args.Copy(2))

/// Calls a step proc: on the sequence itself when it is self_owned, else like call_owner().
/datum/ask_sequence/proc/call_step(proc_ref /*: /proc|text */) /*returns: num|text|/datum/ask_call|list(json|path|/datum|/client)*/
	PROC_SLOT(proc_ref)
	return call_on_owner(self_owned, proc_ref, list())

/// proc_ref is a proc-ref slot (a step's ask_call(), on_done or on_stop: the proc_slots lint), so the call is planned, not guarded:
/// with_actor() and run_owner_proc() are modelled at this call by runtime/crates/type-infer.
/datum/ask_sequence/proc/call_on_owner(on_self as num, proc_ref as text, list/rest) /*returns: num|text|/datum/ask_call|list(json|path|/datum|/client)*/
	PROC_SLOT(proc_ref)
	var/list/call_args = on_self ? rest : list(src) + rest
	var/global_proc = copytext("[proc_ref]", 1, 7) == "/proc/"
	var/datum/target = on_self ? src : owner
	if(!global_proc && (!target || QDELETED(target)))
		return null
	var/mob/who = as_actor ? actor() : null
	if(who)
		return with_actor(who, global_proc ? GLOBAL_PROC : target, proc_ref, call_args)
	return run_owner_proc(global_proc ? GLOBAL_PROC : target, proc_ref, call_args)

/// call_on_owner() without an actor: calls proc_ref on target (GLOBAL_PROC for a global proc) with call_args.
/datum/ask_sequence/proc/run_owner_proc(target /*: /datum|text */, proc_ref as text, list/call_args /*: list(json|path|/datum|/client|/file|/proc|/icon|/image) */) /*returns: dispatch(target,proc_ref)*/
	PROC_SLOT(proc_ref)
	if(target == GLOBAL_PROC)
		return PLANNED_CALL_GLOBAL(proc_ref)(arglist(call_args))
	return PLANNED_CALL(target, proc_ref)(arglist(call_args))

/// Asks the next step, or runs on_done after the last.
/datum/ask_sequence/proc/next_step() as null
	if(done)
		return
	var/mob/user = actor()
	if(!user)
		return stop("gone")
	while(step_index < length(steps))
		step_index++
		var/list/step = steps[step_index]
		if(isnull(step))
			continue
		if(istype(step, /datum/ask_call))
			var/datum/ask_call/step_call = step
			var/asked = call_step(step_call.proc_ref)
			if(asked == ASK_STOP)
				return stop("stopped")
			if(asked == ASK_WAIT) // a child sequence answers; it calls resume()
				return
			if(asked == ASK_FINISH)
				return finish()
			if(isnull(asked))
				continue
			step = asked
		open_step = step
		var/list/fields = (common_fields ? common_fields.Copy() : list()) + step["fields"]
		if(isnull(fields["timeout"]))
			fields["timeout"] = 0
		if(isnull(fields["answerer"]))
			fields["answerer"] = user
		if(isnull(fields["subject"]) && subject())
			fields["subject"] = subject()
		// The fields are a list made at run time: written by name, through the by-name boundary (request_set_by_name(), requests.dm).
		if(!request_open(request_new(src, step["type"])?.request_set_by_name(fields), TYPE_PROC_REF(/datum/ask_sequence, step_answered)))
			stop("not asked")
		return
	finish()

/// Ends the sequence successfully: on_done runs on the owner, then the sequence waiting for this one goes on.
/datum/ask_sequence/proc/finish() as null
	if(done)
		return
	done = TRUE
	if(on_done)
		call_owner(on_done)
	deliver(TRUE)

/// Goes on to the next step (a step that returned ASK_WAIT, once its child sequence is answered).
/datum/ask_sequence/proc/resume() as null
	if(done)
		return
	next_step()

/// Puts `more` (steps) right after the step open now.
/datum/ask_sequence/proc/add_steps(list/more /*: list(/datum/ask_call|null) */) as null
	steps = steps.Copy(1, step_index + 1) + more + steps.Copy(step_index + 1)

/// A step proc's way to ask a whole other set of questions of the same answerer: starts `child_type` (it asks its initial_steps()), and the child's `result` lands under `key` here
/// when it finishes; a child that stops stops this sequence. Returns ASK_WAIT: the step returns it.
/datum/ask_sequence/proc/ask_child(child_type /*: path */, key as text, list/params) as text
	var/list/child_params = params ? params.Copy() : list()
	child_params["parent_w"] = rerun_wrap(src)
	child_params["result_key"] = key
	var/started = ask_sequence_begin(owner, child_type, actor(), subject(), null, null, null, common_fields, child_params)
	if(istext(started))
		stop(started)
	return ASK_WAIT

/// What this sequence hands the sequence waiting for it (kept as the answer "result", read with get("result")).
/datum/ask_sequence/proc/set_result(value) as null
	put("result", value)

/// Hands the end of this sequence to the one waiting for it.
/datum/ask_sequence/proc/deliver(ok as num, reason as text) as null
	if(isnull(parent_w))
		return
	var/datum/ask_sequence/waiting = rerun_unwrap(parent_w)
	parent_w = null
	if(!istype(waiting))
		return
	if(!ok)
		return waiting.stop(reason)
	waiting.put(result_key, get("result"))
	waiting.resume()

/datum/ask_sequence/proc/step_answered(datum/act/request/A) as null
	if(done)
		return
	var/list/step = open_step
	var/key = step?["key"] || "[step_index]"
	if(!A.answer)
		if(step?["optional"])
			put(key, null)
			return next_step()
		return stop(A.request.outcome == REQ_TIMED_OUT ? "timed out" : "cancelled")
	if(ispath(A.request.type, /datum/prompt/yes_no) && !A.answer.value)
		return stop("declined")
	put(key, A.answer.value)
	next_step()

/// Ends the sequence early: on_stop runs once.
/datum/ask_sequence/proc/stop(reason = "stopped" as text) as null
	if(done)
		return
	done = TRUE
	if(on_stop)
		call_owner(on_stop, reason)
	deliver(FALSE, reason)

/// ask_sequence()'s body. `owner` is the caller's src. Returns the sequence, or a text reason it didn't start.
/proc/ask_sequence_begin(datum/owner, sequence /*: /datum/ask_sequence/gear_tweak|path */, mob/answerer, datum/subject, list/steps, on_done as text, on_stop as text, list/common_fields /*: list(text = num) */, list/params) /*returns: text|/datum/ask_sequence*/
	PROC_SLOT(on_done)
	PROC_SLOT(on_stop)
	if(istype(answerer, /client))
		var/client/C = answerer
		answerer = C.mob
	if(!ismob(answerer))
		return "gone"
	var/datum/ask_sequence/S = ispath(sequence) ? new sequence : sequence
	if(!istype(S))
		CRASH("ask_sequence: [sequence] is not a /datum/ask_sequence")
	for(var/key in params)
		if(!(key in S.vars))
			CRASH("ask_sequence: [S.type] has no var [key]")
		S.set_var_by_name(key, params[key])
	rel_set(S, nameof(S.owner), owner)
	S.steps = steps || S.initial_steps()
	S.on_done = on_done
	S.on_stop = on_stop
	S.common_fields = common_fields
	S.answerer_h = answerer ? handle_of(answerer) : null
	S.subject_w = subject ? rerun_wrap(subject) : null
	S.next_step()
	return S

/// The answers of an admin verb's questions (ask_steps()), read with get(key).
/datum/ask_sequence/admin_verb

/// Starts the questions of an ADMIN_VERB body (`src` is the verb): the verb's rights are re-checked as each question opens and is answered. `on_done` is a PROC_REF
/// on the verb called as (sequence); the verb's code after the questions lives there, and reads the answers with sequence.get(key).
/datum/admin_verb/proc/ask_steps(client/user, sequence /*: path */, list/steps, on_done as text, list/params /*: list(text = /sound) */) /*returns: text|/datum/ask_sequence*/
	PROC_SLOT(on_done)
	if(!user?.mob)
		return "gone"
	var/started = ask_sequence_begin(src, sequence, user.mob, null, steps, on_done, null, list("rights" = permissions, "recheck_on_open" = TRUE), params)
	if(istext(started))
		log_admin("[key_name(user)]: [type] did not ask its questions ([started])")
	return started
