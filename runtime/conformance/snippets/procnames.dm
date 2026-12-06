/datum/pn
/datum/pn/proc/under_score_name(x)
    return "u[x]"
/proc/snip_procnames_call_underscore()
    var/datum/pn/o = new
    var/n = "under_score_name"
    world.log << call(o, n)(1)
    world.log << hascall(o, n)
