// Offline-audited differential probe for startup-critical DM semantics.
// Do not attach expected values to ORACLE labels without an official capture.

/world
    name = "RustyDream startup semantics probe"
    fps = 10

/proc/emit(label, value)
    world.log << "[label]=[value]"

/datum/init_base
    var/marker = "field-default"

    New()
        emit("init.base.new", marker)
        ..()

/datum/init_child
    parent_type = /datum/init_base

    New()
        emit("init.child.before_parent", marker)
        ..()
        emit("init.child.after_parent", marker)

/datum/dispatch_base
    proc/check(expected)
        emit("dispatch.parent.src", src == expected)

/datum/dispatch_child
    parent_type = /datum/dispatch_base

    check(expected)
        emit("dispatch.child.enter.src", src == expected)
        ..()
        emit("dispatch.child.after_parent.src", src == expected)

var/datum/init_child/global_constructed = new
var/global_ready = "ready"

/world/New()
    ..()
    emit("init.global.before_world_new", global_constructed && global_ready == "ready")

    var/list/original = list("alpha", "beta")
    original["key"] = "value"
    var/list/alias = original
    emit("list.numeric.one", original[1])
    emit("list.numeric.two", original[2])
    emit("list.assoc.lookup", original["key"])
    alias[2] = "changed"
    alias["key"] = "changed-assoc"
    emit("list.alias.numeric_mutation", original[2])
    emit("list.alias.assoc_mutation", original["key"])
    emit("list.identity_preserved", original == alias)

    emit("text2num.empty_is_null", isnull(text2num("")))
    emit("text2num.decimal", text2num(" 12.5 "))
    emit("text2num.trailing_junk_prefix", text2num("12x"))
    emit("copytext.ascii.middle", copytext("abcdef", 2, 5))
    emit("round.positive.integer", round(4.75))

    // ORACLE: exact boundary behavior is intentionally not locally asserted.
    emit("copytext.negative_bounds", copytext("abcdef", -4, 0))
    emit("round.negative_half", round(-1.5))
    emit("round.quantum_half", round(1.25, 0.5))

    var/datum/dispatch_child/D = new
    D.check(D)

    emit("scheduler.start", world.time)
    spawn(0)
        emit("scheduler.spawn0", world.time)
    spawn(-1)
        emit("scheduler.spawn_negative", world.time)
    spawn(0.5)
        emit("scheduler.spawn_fractional", world.time)
    sleep(0)
    emit("scheduler.after_sleep0", world.time)
    sleep(0.5)
    emit("scheduler.after_sleep_fractional", world.time)

    spawn(5)
        shutdown()
