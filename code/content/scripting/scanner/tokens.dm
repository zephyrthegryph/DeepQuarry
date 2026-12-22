//This file was auto-corrected by findeclaration.exe on 25.5.2012 20:42:33

/*
	Class: Token
	Represents an entity and position in the source code.
*/
/datum/token
	var/value //: text|num|null
	var/line as num|null
	var/column as num|null

/datum/token/New(v as num|text, l=0 as num, c=0 as num)
	value=v
	line=l
	column=c

/datum/token/string
/datum/token/symbol
/datum/token/word
/datum/token/keyword
/datum/token/number/New()
	.=..()
	if(!isnum(value))
		value=text2num(value)
		ASSERT(!isnull(value))
/datum/token/accessor
	var/object //: text|/datum/token/accessor|null
	var/member //: text|null

/datum/token/accessor/New(object /*: text|/datum/token/accessor */, member as text, l=0 as num, c=0 as num)
	src.object=object
	src.member=member
	src.value="[object].[member]" //for debugging only
	src.line=l
	src.column=c

/datum/token/end
