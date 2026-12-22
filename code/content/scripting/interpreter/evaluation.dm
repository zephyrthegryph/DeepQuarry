/proc/isobject(x /*: json|/datum */) as num
	return !(isnum(x) || istext(x))

/datum/n_Interpreter/proc/Eval(datum/node/expression/exp) /*returns: json|/datum*/
	if(istype(exp, /datum/node/expression/FunctionCall))
		return RunFunction(exp)
	else if(istype(exp, /datum/node/expression/op))
		return EvalOperator(exp)
	else if(istype(exp, /datum/node/expression/value/literal))
		var/datum/node/expression/value/literal/lit=exp
		return lit.value
	else if(istype(exp, /datum/node/expression/value/reference))
		var/datum/node/expression/value/reference/ref=exp
		return ref.value()
	else if(istype(exp, /datum/node/expression/value/variable))
		var/datum/node/expression/value/variable/v=exp
		if(!v.object)
			return Eval(GetVariable(v.id.id_name))
		else
			var/datum/D
			if(istype(v.object, /datum/node/identifier))
				D=GetVariable(v.object:id_name)
			else
				D=v.object
			D=Eval(D)
			if(!isobject(D))
				return null
			if(!(v.id.id_name in D.vars))
				RaiseError(new/datum/runtimeError/UndefinedVariable("[v.object.ToString()].[v.id.id_name]"))
				return null
			return Eval(D.get_var_by_name(v.id.id_name))
	else if(istype(exp, /datum/node/expression))
		RaiseError(new/datum/runtimeError/UnknownInstruction())
	else
		return exp

/datum/n_Interpreter/proc/EvalOperator(datum/node/expression/op/exp) /*returns: json|/datum*/
	if(istype(exp, /datum/node/expression/op/binary))
		var/datum/node/expression/op/binary/bin=exp
		switch(bin.type)
			if(/datum/node/expression/op/binary/Equal)
				return Equal(Eval(bin.exp), Eval(bin.exp2))
			if(/datum/node/expression/op/binary/NotEqual)
				return NotEqual(Eval(bin.exp), Eval(bin.exp2))
			if(/datum/node/expression/op/binary/Greater)
				return Greater(Eval(bin.exp), Eval(bin.exp2))
			if(/datum/node/expression/op/binary/Less)
				return Less(Eval(bin.exp), Eval(bin.exp2))
			if(/datum/node/expression/op/binary/GreaterOrEqual)
				return GreaterOrEqual(Eval(bin.exp), Eval(bin.exp2))
			if(/datum/node/expression/op/binary/LessOrEqual)
				return LessOrEqual(Eval(bin.exp), Eval(bin.exp2))
			if(/datum/node/expression/op/binary/LogicalAnd)
				return LogicalAnd(Eval(bin.exp), Eval(bin.exp2))
			if(/datum/node/expression/op/binary/LogicalOr)
				return LogicalOr(Eval(bin.exp), Eval(bin.exp2))
			if(/datum/node/expression/op/binary/LogicalXor)
				return LogicalXor(Eval(bin.exp), Eval(bin.exp2))
			if(/datum/node/expression/op/binary/BitwiseAnd)
				return BitwiseAnd(Eval(bin.exp), Eval(bin.exp2))
			if(/datum/node/expression/op/binary/BitwiseOr)
				return BitwiseOr(Eval(bin.exp), Eval(bin.exp2))
			if(/datum/node/expression/op/binary/BitwiseXor)
				return BitwiseXor(Eval(bin.exp), Eval(bin.exp2))
			if(/datum/node/expression/op/binary/Add)
				return Add(Eval(bin.exp), Eval(bin.exp2))
			if(/datum/node/expression/op/binary/Subtract)
				return Subtract(Eval(bin.exp), Eval(bin.exp2))
			if(/datum/node/expression/op/binary/Multiply)
				return Multiply(Eval(bin.exp), Eval(bin.exp2))
			if(/datum/node/expression/op/binary/Divide)
				return Divide(Eval(bin.exp), Eval(bin.exp2))
			if(/datum/node/expression/op/binary/Power)
				return Power(Eval(bin.exp), Eval(bin.exp2))
			if(/datum/node/expression/op/binary/Modulo)
				return Modulo(Eval(bin.exp), Eval(bin.exp2))
			else
				RaiseError(new/datum/runtimeError/UnknownInstruction())
		return
	switch(exp.type)
		if(/datum/node/expression/op/unary/Minus)
			return Minus(Eval(exp.exp))
		if(/datum/node/expression/op/unary/LogicalNot)
			return LogicalNot(Eval(exp.exp))
		if(/datum/node/expression/op/unary/BitwiseNot)
			return BitwiseNot(Eval(exp.exp))
		if(/datum/node/expression/op/unary/group)
			return Eval(exp.exp)
		else
			RaiseError(new/datum/runtimeError/UnknownInstruction())


//Binary//
	//Comparison operators
/datum/n_Interpreter/proc/Equal(a /*: json|/datum */, b /*: json|/datum */) as num 			return a==b
/datum/n_Interpreter/proc/NotEqual(a /*: json|/datum */, b /*: json|/datum */) as num			return a!=b //LogicalNot(Equal(a, b))
/datum/n_Interpreter/proc/Greater(a /*: json|/datum */, b /*: json|/datum */) as num			return a>b
/datum/n_Interpreter/proc/Less(a /*: json|/datum */, b /*: json|/datum */) as num				return a<b
/datum/n_Interpreter/proc/GreaterOrEqual(a /*: json|/datum */, b /*: json|/datum */) as num	return a>=b
/datum/n_Interpreter/proc/LessOrEqual(a /*: json|/datum */, b /*: json|/datum */) as num		return a<=b
	//Logical Operators
/datum/n_Interpreter/proc/LogicalAnd(a /*: json|/datum */, b /*: json|/datum */) /*returns: json|/datum*/		return a&&b
/datum/n_Interpreter/proc/LogicalOr(a /*: json|/datum */, b /*: json|/datum */) /*returns: json|/datum*/			return a||b
/datum/n_Interpreter/proc/LogicalXor(a /*: json|/datum */, b /*: json|/datum */) as num|text
	return (a||b) && !(a&&b)
	//Bitwise Operators
/datum/n_Interpreter/proc/BitwiseAnd(a /*: json|/datum */, b /*: json|/datum */) as num		return a&b
/datum/n_Interpreter/proc/BitwiseOr(a /*: json|/datum */, b /*: json|/datum */) as num			return a|b
/datum/n_Interpreter/proc/BitwiseXor(a /*: json|/datum */, b /*: json|/datum */) as num		return a^b
	//Arithmetic Operators
/datum/n_Interpreter/proc/Add(a /*: json|/datum */, b /*: json|/datum */) /*returns: json|/datum*/
	if(istext(a)&&!istext(b)) 		b="[b]"
	else if(istext(b)&&!istext(a))	a="[a]"
	if(isobject(a) && !isobject(b))
		RaiseError(new/datum/runtimeError/TypeMismatch("+", a, b))
		return null
	else if(isobject(b) && !isobject(a))
		RaiseError(new/datum/runtimeError/TypeMismatch("+", a, b))
		return null
	return a+b
/datum/n_Interpreter/proc/Subtract(a /*: json|/datum */, b /*: json|/datum */) /*returns: json|/datum*/
	if(isobject(a) && !isobject(b))
		RaiseError(new/datum/runtimeError/TypeMismatch("-", a, b))
		return null
	else if(isobject(b) && !isobject(a))
		RaiseError(new/datum/runtimeError/TypeMismatch("-", a, b))
		return null
	return a-b
/datum/n_Interpreter/proc/Divide(a /*: json|/datum */, b /*: json|/datum */) as num
	if(isobject(a) && !isobject(b))
		RaiseError(new/datum/runtimeError/TypeMismatch("/", a, b))
		return null
	else if(isobject(b) && !isobject(a))
		RaiseError(new/datum/runtimeError/TypeMismatch("/", a, b))
		return null
	if(b==0)
		RaiseError(new/datum/runtimeError/DivisionByZero())
		return null
	return a/b
/datum/n_Interpreter/proc/Multiply(a /*: json|/datum */, b /*: json|/datum */) as num
	if(isobject(a) && !isobject(b))
		RaiseError(new/datum/runtimeError/TypeMismatch("*", a, b))
		return null
	else if(isobject(b) && !isobject(a))
		RaiseError(new/datum/runtimeError/TypeMismatch("*", a, b))
		return null
	return a*b
/datum/n_Interpreter/proc/Modulo(a /*: json|/datum */, b /*: json|/datum */) as num
	if(isobject(a) && !isobject(b))
		RaiseError(new/datum/runtimeError/TypeMismatch("%", a, b))
		return null
	else if(isobject(b) && !isobject(a))
		RaiseError(new/datum/runtimeError/TypeMismatch("%", a, b))
		return null
	return a%b
/datum/n_Interpreter/proc/Power(a /*: json|/datum */, b /*: json|/datum */) as num
	if(isobject(a) && !isobject(b))
		RaiseError(new/datum/runtimeError/TypeMismatch("**", a, b))
		return null
	else if(isobject(b) && !isobject(a))
		RaiseError(new/datum/runtimeError/TypeMismatch("**", a, b))
		return null
	return a**b

//Unary//
/datum/n_Interpreter/proc/Minus(a /*: json|/datum */) as num				return -a
/datum/n_Interpreter/proc/LogicalNot(a /*: json|/datum */) as num			return !a
/datum/n_Interpreter/proc/BitwiseNot(a /*: json|/datum */) as num			return ~a
