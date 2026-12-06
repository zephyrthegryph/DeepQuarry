var/global/g = 1

/proc/fixture_increment(value)
    return value + 1

/proc/fixture_flow(value)
    var/local_value = value * 2
    if (local_value > 3)
        g = local_value
    return fixture_increment(g)
