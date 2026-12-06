world
    name = "RustyDream 516.1687 Verb Arguments Probe"
    maxx = 1
    maxy = 1
    maxz = 1
    turf = /turf/probe
    mob = /mob/probe

client
    authenticate = 0

    Topic(href, href_list)
        src << "ARGS topic=[href]"
        return ..()

turf/probe

mob/probe
    Login()
        ..()
        loc = locate(1, 1, 1)
        src << "ARGS login"

    verb/zero_arg()
        set name = "Args Zero"
        src << "ARGS zero"

    verb/text_arg(value as text)
        set name = "Args Text"
        src << "ARGS text=[value]"

    verb/number_arg(value as num)
        set name = "Args Number"
        src << "ARGS number=[value]"

    verb/mob_arg(value as mob|null)
        set name = "Args Mob"
        src << "ARGS mob-null=[isnull(value)]"

    verb/choice_arg(value in list("red", "blue"))
        set name = "Args Choice"
        src << "ARGS choice=[value]"

    verb/optional_text_arg(value as text|null)
        set name = "Args Optional Text"
        src << "ARGS optional-null=[isnull(value)] value=[value]"

    verb/default_text_arg(value = "fallback" as text)
        set name = "Args Default Text"
        src << "ARGS default=[value]"

    verb/two_optional_args(first as text|null, second as num|null)
        set name = "Args Two Optional"
        src << "ARGS two-optional first-null=[isnull(first)] second-null=[isnull(second)]"

    verb/two_default_args(first = "alpha" as text, second = 7 as num)
        set name = "Args Two Defaults"
        src << "ARGS two-defaults first=[first] second=[second]"
