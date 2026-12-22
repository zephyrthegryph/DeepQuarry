/**
* Abstract-ness is a meta-property of a class that is used to indicate
* that the class is intended to be used as a base class for others, and
* should not (or cannot) be instantiated.
* We have no such language concept in DM, and so we provide a datum member
* that can be used to hint at abstractness for circumstances where we would
* like that to be the case, such as base behavior providers.
*/

/// If set, a path at/above this one that expects not to be instantiated.
/datum/var/tmp/abstract_type //: path|null

/// Passed a path or instance, returns whether it is abstract. Otherwise null.
/proc/is_abstract(datum/thing /*: path|/datum */) as num
	if (ispath(thing))
		return thing == initial(thing.abstract_type)
	if (istype(thing))
		return thing.type == thing.abstract_type
