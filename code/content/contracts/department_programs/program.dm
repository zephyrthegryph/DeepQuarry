/datum/contract_definition/social/program
	abstract_type = /datum/contract_definition/social/program
	expected_duration = 25 MINUTES
	max_simultaneous = 1
	var/station_reputation = 8 as num
	var/department_reputation = 24 as num
	var/staff_reputation = 12 as num

/datum/contract_definition/social/program/configure_contract(datum/contract/social/contract, list/context /*: list(text = json|path|/datum) */)
	..()
	contract.deadline_duration = expected_duration
	configure_social_identity(contract, station_reputation, department_reputation, staff_reputation)
