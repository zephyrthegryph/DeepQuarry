// Standalone compiler contract, with no game boot or FFI.
var/global/runtime_contract_global = 11

/datum/runtime_contract/base
    var/inherited_value = 3

/datum/runtime_contract/base/proc/measure(delta = 4)
    return inherited_value + delta

/datum/runtime_contract/alternate
    var/inherited_value = 21

/datum/runtime_contract/alternate/proc/measure(delta = 4)
    return inherited_value + delta

/datum/runtime_contract/base/child
    parent_type = /datum/runtime_contract/base

/datum/runtime_contract/base/child/measure(delta = 5)
    return ..(delta) + 10

// STRUCTURAL_EXTENSION_BEGIN
/datum/runtime_contract/base/child/proc/extra()
    return 0
// STRUCTURAL_EXTENSION_END

/proc/runtime_contract_defaults(left = 7, right = 2)
    return left + right

/proc/runtime_contract_tick()
    var/static/counter = 20
    counter++
    return counter

/proc/runtime_contract_new_type_values()
    return list(0, 0)

/world/New()
    ..()
    var/datum/runtime_contract/base/child/probe = new
    world.log << "PROBE_CONTRACT inherited [probe.inherited_value]"
    world.log << "PROBE_CONTRACT parent_default [probe.measure()]"
    world.log << "PROBE_CONTRACT parent_explicit [probe.measure(2)]"
    world.log << "PROBE_CONTRACT argument_defaults [runtime_contract_defaults()]"
    world.log << "PROBE_CONTRACT global [runtime_contract_global]"
    world.log << "PROBE_CONTRACT static_first [runtime_contract_tick()]"
    world.log << "PROBE_CONTRACT static_second [runtime_contract_tick()]"
    world.log << "PROBE_CONTRACT structural [probe.extra()]"
    world.log << "PROBE_CONTRACT resource [text2num(file2text('contract-resource.txt'))]"
    var/list/new_type_values = runtime_contract_new_type_values()
    world.log << "PROBE_CONTRACT new_type_inherited [new_type_values[1]]"
    world.log << "PROBE_CONTRACT new_type_own [new_type_values[2]]"
    world.log << "PROBE_CONTRACT finished"
    shutdown()
