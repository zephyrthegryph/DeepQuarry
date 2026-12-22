/datum/persistent/paper
	name = "paper"
	entries_expire_at = 50
	has_admin_data = TRUE
	var/paper_type = /obj/item/paper //: path
	var/requires_noticeboard = TRUE as num

/datum/persistent/paper/CheckTurfContents(turf/T, list/token /*: list(text = json) */)
	if(requires_noticeboard && !(locate_on(T, /obj/structure/noticeboard)))
		new /obj/structure/noticeboard(T)
	. = ..()

/datum/persistent/paper/CreateEntryInstance(turf/creating, list/token /*: list(text = json) */)
	var/obj/structure/noticeboard/board = locate_on(creating, /obj/structure/noticeboard)
	if(requires_noticeboard && LAZYLEN(board.notices) >= board.max_notices)
		return
	var/obj/item/paper/paper = new paper_type(creating)
	paper.set_info(text_or_null(token["message"]))
	paper.name = text_or_null(token["name"])
	if(!paper.name)
		paper.name = "No Title"
	paper.last_modified_ckey = text_or_null(token["author"])
	var/prior_age = num_or_null(token["age"])
	paper.age = prior_age+1
	if(requires_noticeboard)
		board.add_paper(paper)
	if(!paper.was_maploaded) // If we were created/loaded when the map was made, skip us!
		SSpersistence.track_value(paper, type)
	return paper

/datum/persistent/paper/GetEntryAge(atom/entry)
	var/obj/item/paper/paper = entry
	return paper.age

/datum/persistent/paper/CompileEntry(atom/entry, write_file)
	. = ..()
	var/obj/item/paper/paper = entry
	LAZYADDASSOC(., "author", "[paper.last_modified_ckey ? paper.last_modified_ckey : "unknown"]")
	LAZYADDASSOC(., "message", "[paper.info]")
	LAZYADDASSOC(., "name", "[paper.name]")

/datum/persistent/paper/GetAdminDataStringFor(thing /*: /obj/item/paper */, can_modify as num, mob/user)
	var/obj/item/paper/paper = thing
	if(can_modify)
		. = "<td style='background-color:[paper.color]'>[paper.info]</td><td>[paper.name]</td><td>[paper.last_modified_ckey]</td><td><a href='byond://?src=[REF(src)];[HrefToken(user)];caller=[REF(user)];remove_entry=[REF(thing)]'>Destroy</a></td>"
	else
		. = "<td colspan = 2;style='background-color:[paper.color]'>[paper.info]</td><td>[paper.name]</td><td>[paper.last_modified_ckey]</td>"

/datum/persistent/paper/RemoveValue(atom/value)
	var/obj/structure/noticeboard/board = value.loc
	if(istype(board))
		board.remove_paper(value)
	spent(value)
