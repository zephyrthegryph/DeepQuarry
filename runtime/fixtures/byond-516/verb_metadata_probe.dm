world
    name="RustyDream verb metadata probe"; maxx=1; maxy=1; maxz=1; turf=/turf/probe; mob=/mob/probe
client
    authenticate=0
turf/probe
mob/probe/Login()
    ..(); loc=locate(1,1,1)
    spawn(10) verbs -= /mob/probe/verb/categorized
    spawn(20) verbs += /mob/probe/verb/categorized
mob/probe/verb/plain()
    set name="Verb Plain"
mob/probe/verb/categorized()
    set name="Verb Categorized"
    set category="Tools"
    set desc="Category description"
mob/probe/verb/instant()
    set name="Verb Instant"
    set instant=1
mob/probe/verb/no_popup(target as mob in view())
    set name="Verb Target"
    set category="Targets"
    set popup_menu=0
mob/probe/verb/hidden_one()
    set name="Verb Hidden"
    set hidden=1
