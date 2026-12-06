world
    name = "RustyDream Sound Spatial Followup"
    maxx = 1
    maxy = 1
    maxz = 1
    turf = /turf/probe
    mob = /mob/probe

client
    authenticate = 0

turf/probe

mob/probe/Login()
    ..()
    loc = locate(1, 1, 1)
    spawn(5)
        var/sound/default_falloff = sound('minimal-silence.wav', channel=13, volume=40)
        default_falloff.x = 1
        src << default_falloff
    spawn(8)
        var/sound/low_falloff = sound('minimal-silence.wav', channel=14, volume=40)
        low_falloff.x = 1
        low_falloff.falloff = 0.25
        src << low_falloff
    spawn(11)
        var/sound/high_falloff = sound('minimal-silence.wav', channel=15, volume=40)
        high_falloff.x = 1
        high_falloff.falloff = 2.5
        src << high_falloff
    spawn(14)
        src << sound('minimal-silence.wav', repeat=1, wait=1, channel=16, volume=40)
    spawn(17)
        var/sound/combined_status = sound('minimal-silence.wav', channel=17, volume=40)
        combined_status.status = SOUND_MUTE | SOUND_UPDATE
        src << combined_status
