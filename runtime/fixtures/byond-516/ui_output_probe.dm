world
    name = "RustyDream UI Output Probe"
    maxx = 1
    maxy = 1
    maxz = 1
    turf = /turf/probe
    mob = /mob/probe

client
    authenticate = 0

turf/probe

mob/probe
    Login()
        ..()
        loc = locate(1, 1, 1)
        spawn(10)
            src << output("TARGET alpha", "probe.output")
        spawn(15)
            src << browse("<b>BROWSE one</b>", "window=probe-browser;size=240x120")
        spawn(20)
            src << browse("<i>BROWSE two</i>", "window=probe-browser")
        spawn(25)
            src << browse(null, "window=probe-browser")
        spawn(30)
            winset(src, "probe-control", "text=WINSET alpha;is-visible=true")
        spawn(35)
            src << sound('minimal-silence.wav', repeat = 1, channel = 7, volume = 42)
        spawn(40)
            src << sound('minimal-silence.wav', channel = 7, volume = 10)
        spawn(45)
            src << sound(null, channel = 7)
        spawn(50)
            var/sound/panned = sound('minimal-silence.wav', channel = 8, volume = 50)
            panned.pan = -50
            src << panned
        spawn(55)
            var/sound/pitched = sound('minimal-silence.wav', channel = 9, volume = 50)
            pitched.frequency = 16000
            src << pitched
        spawn(60)
            var/sound/prioritized = sound('minimal-silence.wav', channel = 10, volume = 50)
            prioritized.priority = 200
            src << prioritized
        spawn(65)
            var/sound/environmental = sound('minimal-silence.wav', channel = 11, volume = 50)
            environmental.environment = 5
            src << environmental

    Stat()
        statpanel("Probe Panel")
        stat("Label", "STAT alpha")
