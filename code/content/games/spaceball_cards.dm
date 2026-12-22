/*
 * Spaceball collectable cards
 */
/obj/item/pack/spaceball
	name = "spaceball booster pack"
	desc = "Officially licensed to take your money."
	icon_state = "card_pack_spaceball"
	parentdeck = "spaceball"

CAPABILITIES(/obj/item/pack/spaceball)
	owns_many(nameof(cards), starts = PROC_REF(starting_cards))

/// The cards it starts with (owns_many(starts =)).
/obj/item/pack/spaceball/proc/starting_cards() as /list /*returns: list(/datum/playingcard)*/
	var/datum/playingcard/P
	var/i
	var/year = 300 + text2num(time2text(world.timeofday, "YYYY"))
	. = list()
	for(i=0;i<5;i++)
		P = new()
		if(prob(1))
			P.name = "Spaceball Jones, [year] Brickburn Galaxy Trekers"
			P.set_card_icon("spaceball_jones")
		else
			var/language_type = pick(/datum/language/human,/datum/language/diona_local,/datum/language/tajaran,/datum/language/unathi)
			var/datum/language/L = new language_type()
			var/team = pick("Brickburn Galaxy Trekers","Mars Rovers", "Qerrbalak Saints", "Moghes Rockets", "Meralar Lightning", "[using_map.starsys_name] Vixens", "Euphoric-Earth Alligators")
			P.name = "[L.get_random_name(pick(MALE,FEMALE))], [year - rand(0,50)] [team]"
			P.set_card_icon("spaceball_standard")
		P.set_back_icon("card_back_spaceball")

		. += P
