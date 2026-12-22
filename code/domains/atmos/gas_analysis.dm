/proc/analyze_gases_by(obj/tool, atom/A, mob/user) as num
	if(tool != A)
		act_message(user, tool, others = span_notice("%U% has used %T% on \the [A]"))

	A.add_fingerprint(user)
	var/list/result /*: list(text) */ = A.atmosanalyze(user)
	if(result && result.len)
		to_chat(user, span_notice("Results of the analysis[tool == A ? "" : " of \the [A]"]"))
		for(var/line in result)
			to_chat(user, span_notice("[line]"))
		return 1

	to_chat(user, span_warning("Your [tool] flashes a red light as it fails to analyze \the [A]."))
	return 0

/proc/atmosanalyzer_scan(atom/target, datum/gas_mixture/mixture, mob/user) as /list /*returns: list(text)*/
	var/list/results /*: list(text) */ = list()

	var/datum/gas_sample/S = gas_sample(mixture)
	if(S.total_moles > 0)
		var/pressure = S.pressure
		var/total_moles = S.total_moles
		results += span_notice("Pressure: [round(pressure,0.1)] kPa")
		for(var/mix in S.gas_ids())
			results += span_notice("[GLOB.gas_data.name[mix]]: [round((S.moles(mix) / total_moles) * 100)]% ([round(S.moles(mix), 0.01)] moles)")
		results += span_notice("Temperature: [round(S.temperature-T0C)]&deg;C")
		results += span_notice("Heat Capacity: [round(S.heat_capacity,0.1)]")
	else
		results += span_notice("\The [target] is empty!")

	return results

/turf/atmosanalyze(mob/user)
	return atmosanalyzer_scan(src, src.return_air(), user) // XGM src.air → LINDA return_air()

/atom/proc/atmosanalyze(mob/user) as /list /*returns: list(text)*/
	return

/obj/item/tank/atmosanalyze(mob/user)
	return atmosanalyzer_scan(src, src.air_contents, user)

/obj/machinery/portable_atmospherics/atmosanalyze(mob/user)
	return atmosanalyzer_scan(src, src.air_contents, user)

/obj/machinery/atmospherics/pipe/atmosanalyze(mob/user)
	if(parent && parent.air) //Sometimes we may have a pipe that has no parent. This seems to happen if you add a pipe onto a pipeline, causing it to delete the parent for every pipe on that pipeline...Yeah. It's complicated and a bug.
		return atmosanalyzer_scan(src, src.parent.air, user)

// This one is strange. The connector is not guaranteed to have a network (if you placed it down by itself)
// The network's one gas mixture is its `air`.
/obj/machinery/atmospherics/portables_connector/atmosanalyze(mob/user)
	if(network && network.air)
		return atmosanalyzer_scan(src, network.air, user)

/obj/machinery/atmospherics/unary/atmosanalyze(mob/user)
	return atmosanalyzer_scan(src, src.air_contents, user)

/obj/machinery/atmospherics/binary/atmosanalyze(mob/user)
	return atmosanalyzer_scan(src, src.air1, user)

/obj/machinery/atmospherics/trinary/atmos_filter/atmosanalyze(mob/user)
	return atmosanalyzer_scan(src, src.air1, user)

/obj/machinery/atmospherics/trinary/mixer/atmosanalyze(mob/user)
	return atmosanalyzer_scan(src, src.air3, user)

/obj/machinery/atmospherics/omni/atmos_filter/atmosanalyze(mob/user)
	return atmosanalyzer_scan(src, src.input.air, user)

/obj/machinery/atmospherics/omni/mixer/atmosanalyze(mob/user)
	return atmosanalyzer_scan(src, src.output.air, user)

/obj/machinery/meter/atmosanalyze(mob/user)
	var/datum/gas_mixture/mixture = null
	if(target_ref() && target_ref().parent)
		mixture = src.target_ref().parent.air
	return atmosanalyzer_scan(src, mixture, user)

/obj/machinery/power/rad_collector/atmosanalyze(mob/user)
	if(P)	return atmosanalyzer_scan(src, P.air_contents, user)

/obj/item/flamethrower/atmosanalyze(mob/user)
	if(ptank)	return atmosanalyzer_scan(src, ptank.air_contents, user)
