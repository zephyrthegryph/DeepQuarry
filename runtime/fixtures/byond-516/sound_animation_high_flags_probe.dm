world
    name = "RustyDream sound animation high flags probe"
    maxx = 1
    maxy = 1
    maxz = 1
    turf = /turf/probe
    mob = /mob/probe

client
    authenticate = 0

turf/probe

obj/probe
    icon = 'probe-icon.dmi'
    icon_state = "red"

mob/probe/Login()
    ..()
    loc = locate(1, 1, 1)
    var/obj/probe/O = new(locate(1, 1, 1))

    spawn(5)
        src << sound('minimal-silence.wav', channel=3, volume=40)
    spawn(10)
        src << sound('minimal-silence.wav', channel=3, status=SOUND_MUTE)
    spawn(15)
        src << sound('minimal-silence.wav', channel=3, status=SOUND_PAUSED)
    spawn(20)
        src << sound('minimal-silence.wav', channel=3, status=SOUND_UPDATE, x=1, y=-2, z=3)
    spawn(25)
        animate(O, pixel_x=2, time=5, flags=ANIMATION_RELATIVE)
    spawn(30)
        animate(O, pixel_y=3, time=5, flags=ANIMATION_CONTINUE)
    spawn(35)
        animate(O, alpha=100, time=5, flags=ANIMATION_RELATIVE|ANIMATION_CONTINUE)
