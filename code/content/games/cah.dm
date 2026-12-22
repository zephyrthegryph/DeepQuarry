// This is a parody of Cards Against Humanity (https://en.wikipedia.org/wiki/Cards_Against_Humanity)
// which is licensed under CC BY-NC-SA 2.0, the full text of which can be found at the following URL:
// https://creativecommons.org/licenses/by-nc-sa/2.0/legalcode

/obj/item/deck/cah
	name = "\improper CAG deck (white)"
	desc = "The ever-popular Cards Against The Galaxy word game. Warning: may include traces of broken fourth wall. This is the white deck."
	icon_state = "cag_white"
	var/blanks = 5 as num

CAPABILITIES(/obj/item/deck/cah)
	owns_many(nameof(cards), starts = PROC_REF(starting_cards))

/obj/item/deck/cah/black
	name = "\improper CAG deck (black)"
	desc = "The ever-popular Cards Against The Galaxy word game. Warning: may include traces of broken fourth wall. This is the black deck."
	icon_state = "cag_black"
	blanks = 0

/// The cards it starts with (owns_many(starts =)).
/obj/item/deck/cah/proc/starting_cards() as /list /*returns: list(/datum/playingcard)*/
	var/datum/playingcard/P
	. = list()
	for(var/cardtext in card_text_list)
		P = new()
		P.name = "[cardtext]"
		P.set_card_icon("[icon_state]_card")
		P.set_back_icon("[icon_state]_card_back")
		. += P
	if(!blanks)
		return
	for(var/x=1 to blanks)
		P = new()
		P.name = "Blank Card"
		P.set_card_icon("[icon_state]_card_back")
		P.set_back_icon("[icon_state]_card_back")
		. += P
