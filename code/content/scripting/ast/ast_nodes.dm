/*
	File: AST Nodes
	An abstract syntax tree (AST) is a representation of source code in a computer-friendly format. It is composed of nodes,
	each of which represents a certain part of the source code. For example, an <IfStatement> node represents an if statement in the
	script's source code. Because it is a representation of the source code in memory, it is independent of any specific scripting language.
	This allows a script in any language for which a parser exists to be run by the interpreter.

	The AST is produced by an <n_Parser> object. It consists of a <GlobalBlock> with an arbitrary amount of statements. These statements are
	run in order by an <n_Interpreter> object. A statement may in turn run another block (such as an if statement might if its condition is
	met).

	Articles:
	- <http://en.wikipedia.org/wiki/Abstract_syntax_tree>
*/

/*
	Constants: Operator Precedence
	OOP_OR				- Logical or
	OOP_AND				- Logical and
	OOP_BIT				- Bitwise operations
	OOP_EQUAL			- Equality checks
	OOP_COMPARE		- Greater than, less then, etc
	OOP_ADD				- Addition and subtraction
	OOP_MULTIPLY	- Multiplication and division
	OOP_POW				- Exponents
	OOP_UNARY			- Unary Operators
	OOP_GROUP			- Parentheses
*/

/*
	Class: node
*/
/datum/node/proc/ToString() /*returns: json|/datum|null*/
	return "[src.type]"
/*
	Class: identifier
*/
/datum/node/identifier
	var/id_name //: text|null

/datum/node/identifier/New(id /*: text|null */)
	.=..()
	src.id_name=id

/datum/node/identifier/ToString()
	return id_name

/*
	Class: expression
*/
/datum/node/expression
/*
	Class: operator
	See <Binary Operators> and <Unary Operators> for subtypes.
*/
/datum/node/expression/op
	var/datum/node/expression/exp
	var/tmp/name as text|null
	var/tmp/precedence as num|null

CAPABILITIES(/datum/node/expression/op)
	owns_one(nameof(exp), /datum/node/expression)

/datum/node/expression/op/New()
	.=..()
	if(!src.name) src.name="[src.type]"

/datum/node/expression/op/ToString()
	return "operator: [name]"

/*
	Class: FunctionCall
*/
/datum/node/expression/FunctionCall
	//Function calls can also be expressions or statements.
	var/func_name //: /proc|text|null
	var/datum/node/identifier/object
	var/list/parameters = list() /* ALLOW(instance_list): d: script AST node state */ //: list(/datum/node/expression)

CAPABILITIES(/datum/node/expression/FunctionCall)
	owns_one(nameof(object), /datum/node/identifier)
	owns_many(nameof(parameters))

/*
	Class: literal
*/
/datum/node/expression/value/literal
	var/value //: json|/datum|null

/datum/node/expression/value/literal/New(value /*: json|/datum|null */)
	.=..()
	src.value=value

/datum/node/expression/value/literal/ToString()
	return src.value

/*
	Class: variable
*/
/datum/node/expression/value/variable
	var/datum/node/object		//Either a node/identifier or another node/expression/value/variable which points to the object
	var/datum/node/identifier/id

CAPABILITIES(/datum/node/expression/value/variable)
	owns_one(nameof(id), /datum/node/identifier)
	owns_one(nameof(object), /datum/node)


/datum/node/expression/value/variable/New(ident)
	.=..()
	rel_set(src, nameof(id), istext(ident) ? new /datum/node/identifier(ident) : ident)

/datum/node/expression/value/variable/ToString()
	return src.id.ToString()

/*
	Class: reference
*/
/datum/node/expression/value/reference
	var/tmp/datum/value

/datum/node/expression/value/reference/New(value)
	.=..()
	rel_set(src, nameof(value), value)

/datum/node/expression/value/reference/ToString()
	return "ref: [src.value()] ([src.value().type])"




/// The value (a relation view).
/datum/node/expression/value/reference/proc/value() as /datum
	return value

CAPABILITIES(/datum/node/expression/value/reference)
	ref_one(nameof(value))
