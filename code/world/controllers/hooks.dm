/**
 * @file hooks.dm
 * Implements hooks, a simple way to run code on pre-defined events.
 */

/** @page hooks Code hooks
 * @section hooks Hooks
 * A hook is defined under /hook in the type tree.
 *
 * To add some code to be called by the hook, define a proc under the type, as so:
 * @code
/hook/foo/proc/bar() as num
	if(1)
		return 1 //Sucessful
	else
		return 0 //Error, or runtime.
 * @endcode
 * All hooks must return nonzero on success, as runtimes will force return null.
 */

/**
 * Calls a hook, executing every piece of code that's attached to it.
 * @param hook	Identifier of the hook to call.
 * @returns		1 if all hooked code runs successfully, 0 otherwise.
 */
GLOBAL_LIST_EMPTY(hooks_called) /* every hook proc callHook() has run, in order: startup_hooks_exist_and_run reads it */ //: list(/proc)

/proc/callHook(hook as text, list/arguments /*: list(/obj/item/card/id) */=null) as num
	var/hook_path = hook_type_of(hook)
	var/list/hook_procs = hook_procs_of(hook)
	if(!hook_path || !hook_procs)
		log_world("## ERROR Invalid hook '/hook/[hook]' called.")
		return 0

	var/requester = new hook_path
	var/status = 1
	for(var/P in hook_procs)
		LAZYADD(GLOB.hooks_called, P)
		if(!call_named_list(requester, P, arguments))
			log_world("## ERROR Hook '[P]' failed or runtimed.")
			status = 0

	return status

/// The type of a hook (a closed table, like hook_procs_of()).
/proc/hook_type_of(hook as text) /*returns: path*/
	switch(hook)
		if("startup")
			return /hook/startup
		if("roundend")
			return /hook/roundend
	return null

/// The procs a hook runs: one literal typesof() per hook type, so the procs a hook can call are the ones the program names (a
/// typesof() of a computed text could list any proc: runtime/docs/typed_contracts.md section 8). A new /hook type adds its line here.
/proc/hook_procs_of(hook as text) as /list /*returns: list(/proc)*/
	switch(hook)
		if("startup")
			return typesof("/hook/startup/proc")
		if("roundend")
			return typesof("/hook/roundend/proc")
	return null
