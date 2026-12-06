// Differential semantics probe for the pinned BYOND 516.1687 runtime.
/world
    name = "RustyDream VM semantics probe"
    fps = 10

/proc/emit(label, value)
    world.log << "[label]=[value]"
    text2file("[label]=[value]\n", "observed-516.1687.log")

/datum/probe
    var/value = 7
    Del()
        emit("delete.del.enter", value)
        ..()

/proc/async_proc()
    set waitfor = FALSE
    emit("scheduler.async", world.time)
    return 99

/proc/async_delayed()
    set waitfor = FALSE
    sleep(1)
    emit("scheduler.async_delayed.body", world.time)
    return 88

/proc/scheduler_probe()
    emit("scheduler.start", world.time)
    spawn(0)
        emit("scheduler.spawn0", world.time)
    var/result = async_proc()
    emit("scheduler.async_return", isnull(result))
    var/delayed_result = async_delayed()
    emit("scheduler.async_delayed_return_null", isnull(delayed_result))
    sleep(0)
    emit("scheduler.after_sleep0", world.time)

/world/New()
    ..()
    fdel("observed-516.1687.log")
    emit("coerce.text2num.empty.null", isnull(text2num("")))
    emit("coerce.text2num.space.null", isnull(text2num(" ")))
    emit("coerce.text2num.decimal", text2num(" 12.5 "))
    emit("coerce.text2num.junk.null", isnull(text2num("12x")))
    emit("coerce.text2num.junk.value", text2num("12x"))
    emit("coerce.null.plus", null + 5)
    emit("coerce.string.truth.empty", !!"")
    emit("coerce.string.truth.zero", !!"0")

    var/list/L = list("first", "second")
    L["name"] = "associated"
    L[2] = "replaced"
    emit("list.len", L.len)
    emit("list.index1", L[1])
    emit("list.index2", L[2])
    emit("list.assoc", L["name"])
    emit("list.keys", jointext(L, ","))
    L += "third"
    emit("list.append.index", L[3])
    L -= "replaced"
    emit("list.remove.len", L.len)
    emit("list.remove.index2", L[2])

    var/datum/probe/D = new
    emit("delete.before.truth", !!D)
    del D
    emit("delete.after.isnull", isnull(D))
    emit("delete.after.truth", !!D)

    scheduler_probe()
    spawn(5)
        emit("scheduler.finish", world.time)
        shutdown()
