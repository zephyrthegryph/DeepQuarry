world
    name = "RustyDream 516.1687 Multi Resource Probe"

client
    authenticate = 0

mob/Login()
    ..()
    src << browse_rsc('probe-resource-v4.txt', "probe-resource-v4.txt")
    src << browse_rsc('probe-resource-v5.txt', "probe-resource-v5.txt")
