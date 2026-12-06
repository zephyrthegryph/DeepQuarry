world
    name = "RustyDream Sound Full Differential"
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
        src << sound('minimal-silence.wav', channel=1, volume=40)
    spawn(8)
        src << sound('minimal-silence.wav', repeat=1, channel=2, volume=40)
    spawn(11)
        src << sound('minimal-silence.wav', wait=1, channel=3, volume=40)
    spawn(14)
        var/sound/frequency_probe = sound('minimal-silence.wav', channel=4, volume=40)
        frequency_probe.frequency = 11025
        src << frequency_probe
    spawn(17)
        var/sound/pan_probe = sound('minimal-silence.wav', channel=5, volume=40)
        pan_probe.pan = 75
        src << pan_probe
    spawn(20)
        var/sound/priority_probe = sound('minimal-silence.wav', channel=6, volume=40)
        priority_probe.priority = 17
        src << priority_probe
    spawn(23)
        var/sound/environment_probe = sound('minimal-silence.wav', channel=7, volume=40)
        environment_probe.environment = 12
        src << environment_probe
    spawn(26)
        var/sound/spatial_probe = sound('minimal-silence.wav', channel=8, volume=40)
        spatial_probe.x = 1
        spatial_probe.y = -2
        spatial_probe.z = 3
        src << spatial_probe
    spawn(29)
        var/sound/mute_probe = sound('minimal-silence.wav', channel=9, volume=40)
        mute_probe.status = SOUND_MUTE
        src << mute_probe
    spawn(32)
        var/sound/paused_probe = sound('minimal-silence.wav', channel=10, volume=40)
        paused_probe.status = SOUND_PAUSED
        src << paused_probe
    spawn(35)
        var/sound/stream_probe = sound('minimal-silence.wav', channel=11, volume=40)
        stream_probe.status = SOUND_STREAM
        src << stream_probe
    spawn(38)
        var/sound/update_probe = sound('minimal-silence.wav', channel=12, volume=40)
        update_probe.status = SOUND_UPDATE
        src << update_probe
    spawn(41)
        src << sound(null, channel=1)
