// Shared input adapter registry and the downstream topic and drag hooks.

LIFECYCLE_KEEP_UNLESS_FORCED(/datum/input_adapter)
/datum/input_adapter
	var/name = "abstract" as text

/// Adapters are singletons; GLOB.input_adapters maps type -> instance.
GLOBAL_LIST_INIT(input_adapters, init_input_adapters()) //: list(path = /datum/input_adapter)

/proc/init_input_adapters() as /list /*returns: list(path = /datum/input_adapter)*/
	var/list/adapters /*: list(path = /datum/input_adapter) */ = list()
	for(var/datum/input_adapter/adapter_type /*: path /datum/input_adapter */ as anything in subtypesof(/datum/input_adapter))
		adapters[adapter_type] = new adapter_type
	return adapters


GLOBAL_DATUM(input_compatibility, /datum/input_adapter)

/mob/proc/input_adapter() as /datum/input_adapter
	return input_compatibility()

/// Delivers a driver-built href that no native topic op answered through the downstream topic table.
/datum/input_adapter/proc/compatibility_topic(datum/holder, mob/actor, list/href_list /*: list(text = text) */) as num
	return

/proc/input_compatibility() as /datum/input_adapter
	if(!GLOB.input_compatibility)
		GLOB.input_compatibility = new /datum/input_adapter
	return GLOB.input_compatibility
