/*
	File: Errors
*/
/*
	Class: scriptError
	An error scanning or parsing the source code.
*/
/datum/scriptError
	var/message /* / A message describing the problem. */ //: text|null
/datum/scriptError/New(msg /*: text */=null)
	if(msg)message=msg

/datum/scriptError/BadToken
	message="Unexpected token: "
	var/tmp/datum/token/token_ref
/datum/scriptError/BadToken/New(datum/token/t)
	rel_set(src, nameof(token_ref), t)
	if(t&&t.line) message="[t.line]: [message]"
	if(istype(t))message+="[t.value]"
	else message+="[t]"

/datum/scriptError/InvalidID
	parent_type=/datum/scriptError/BadToken
	message="Invalid identifier name: "

/datum/scriptError/ReservedWord
	parent_type=/datum/scriptError/BadToken
	message="Identifer using reserved word: "

/datum/scriptError/BadNumber
	parent_type=/datum/scriptError/BadToken
	message = "Bad number: "

/datum/scriptError/BadReturn
	var/tmp/datum/token/token_ref
	message = "Unexpected return statement outside of a function."
/datum/scriptError/BadReturn/New(datum/token/t)
	rel_set(src, nameof(token_ref), t)

/datum/scriptError/EndOfFile
	message = "Unexpected end of file."

/datum/scriptError/ExpectedToken
	message="Expected: '"
/datum/scriptError/ExpectedToken/New(id /*: text */, datum/token/T)
	if(T && T.line) message="[T.line]: [message]"
	message+="[id]'. "
	if(T)message+="Found '[T.value]'."


/datum/scriptError/UnterminatedComment
	message="Unterminated multi-line comment statement: expected */"

/datum/scriptError/DuplicateFunction
	message="Function defined twice."
/datum/scriptError/DuplicateFunction/New(name as text, datum/token/t)
	message="Function '[name]' defined twice."

/*
	Class: runtimeError
	An error thrown by the interpreter in running the script.
*/
/datum/runtimeError
	var/name as text|null
	var/message as text|null /// A basic description as to what went wrong.
	var/datum/stack/stack

CAPABILITIES(/datum/runtimeError)
	owns_one(nameof(stack), /datum/stack)

/**
 * Proc: ToString
 * Returns a description of the error suitable for showing to the user.
 */
/datum/runtimeError/proc/ToString() as text
	. = "[name]: [message]"
	if(!stack.Top()) return
	.+="\nStack:"
	while(stack.Top())
		var/datum/node/statement/FunctionCall/stmt=stack.Pop()
		. += "\n\t [stmt.func_name]()"

/datum/runtimeError/TypeMismatch
	name="TypeMismatchError"
/datum/runtimeError/TypeMismatch/New(op /*: text */, a /*: json|/datum */, b /*: json|/datum */)
	message="Type mismatch: '[a]' [op] '[b]'"

/datum/runtimeError/UnexpectedReturn
	name="UnexpectedReturnError"
	message="Unexpected return statement."

/datum/runtimeError/UnknownInstruction
	name="UnknownInstructionError"
	message="Unknown instruction type. This may be due to incompatible compiler and interpreter versions or a lack of implementation."

/datum/runtimeError/UndefinedVariable
	name="UndefinedVariableError"
/datum/runtimeError/UndefinedVariable/New(variable /*: text */)
	message="Variable '[variable]' has not been declared."

/datum/runtimeError/UndefinedFunction
	name="UndefinedFunctionError"
/datum/runtimeError/UndefinedFunction/New(function /*: text */)
	message="Function '[function]()' has not been defined."

/datum/runtimeError/DuplicateVariableDeclaration
	name="DuplicateVariableError"
/datum/runtimeError/DuplicateVariableDeclaration/New(variable /*: text */)
	message="Variable '[variable]' was already declared."

/datum/runtimeError/IterationLimitReached
	name="MaxIterationError"
	message="A loop has reached its maximum number of iterations."

/datum/runtimeError/RecursionLimitReached
	name="MaxRecursionError"
	message="The maximum amount of recursion has been reached."

/datum/runtimeError/DivisionByZero
	name="DivideByZeroError"
	message="Division by zero attempted."

/datum/runtimeError/MaxCPU
	name="MaxComputationalUse"
	message="Maximum amount of computational cycles reached (>= 1000)."


/// A strong internal reference (tmp): this holder is what keeps it alive.
/datum/scriptError/BadToken/proc/token() as /datum/token
	return token_ref

/// A strong internal reference (tmp): this holder is what keeps it alive.
/datum/scriptError/BadReturn/proc/token() as /datum/token
	return token_ref

CAPABILITIES(/datum/scriptError/BadReturn)
	ref_one(nameof(token_ref))

CAPABILITIES(/datum/scriptError/BadToken)
	ref_one(nameof(token_ref))

