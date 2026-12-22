/*
	File: Block Types
*/
/*
	Class: BlockDefinition
	An object representing a set of actions to perform independently from the rest of the script. Blocks are basically just
	lists of statements to execute which also contain some local variables and methods. Note that since functions are local to a block,
	it is possible to have a function definition inside of any type of block (such as in an if statement or another function),
	and not just in the global scope as in many languages.
*/
/datum/node/BlockDefinition
	var/list/statements //: list(/datum/node/statement)
	var/list/functions  = list() /* ALLOW(instance_list): d: script AST node state */ //: list(text = /datum/node/statement/FunctionDefinition)
	var/list/initial_variables //: list(text = /datum/n_Interpreter/TCS_Interpreter|/datum/signal|null)

CAPABILITIES(/datum/node/BlockDefinition)
	ref_many(nameof(functions), /datum/node/statement/FunctionDefinition)
	ref_many(nameof(statements), /datum/node/statement)

/// Appends a statement to the block, in order.
/datum/node/BlockDefinition/proc/add_statement(datum/node/statement/stmt) as null
	rel_add(src, nameof(statements), stmt)

/*
	Proc: SetVar
	Defines a permanent variable. The variable will not be deleted when it goes out of scope.

	Notes:
	Since all pre-existing temporary variables are deleted, it is not generally desirable to use this proc after the interpreter has been instantiated.
	Instead, use <n_Interpreter.SetVar()>.

	See Also:
	- <n_Interpreter.SetVar()>
*/
/datum/node/BlockDefinition/proc/SetVar(name as text, value /*: /datum/n_Interpreter/TCS_Interpreter|/datum/signal */) as null
	LAZYSET(initial_variables, name, value)


/*
	Class: GlobalBlock
	A block object representing the global scope.
*/
//
/datum/node/BlockDefinition/GlobalBlock/New()
	LAZYSET(initial_variables, "null", null)
	return ..()

/*
	Class: FunctionBlock
	A block representing a function body.
*/
//
/datum/node/BlockDefinition/FunctionBlock
