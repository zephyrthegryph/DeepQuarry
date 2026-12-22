/*
 * Cardmon trading card game
 */
/obj/item/pack/cardemon
	name = "cardemon booster pack"
	desc = "Finally! A children's card game in space!"
	icon_state = "card_pack_cardemon"
	parentdeck = "cardemon"

CAPABILITIES(/obj/item/pack/cardemon)
	owns_many(nameof(cards), starts = PROC_REF(starting_cards))

/// The cards it starts with (owns_many(starts =)).
/obj/item/pack/cardemon/proc/starting_cards() as /list /*returns: list(/datum/playingcard)*/
	var/datum/playingcard/P
	var/i
	. = list()
	for(i=0; i<5; i++)
		var/rarity
		if(prob(10))
			if(prob(5))
				if(prob(5))
					rarity = "Plasteel"
				else
					rarity = "Platinum"
			else
				rarity = "Silver"

		var/nam = pick("Death","Life","Plant","Leaf","Air","Earth","Fire","Water","Killer","Holy", "God", "Ordinary","Demon","Angel", "Plasteel", "Phoron", "Mad", "Insane", "Metal", "Steel", "Secret")
		var/nam2 = pick("Carp", "Corgi", "Cat", "Mouse", "Octopus", "Lizard", "Monkey", "Plant", "Duck", "Demon", "Spider", "Bird", "Slime", "Sheep", "Fish")

		P = new()
		P.name = "[nam] [nam2]"
		P.set_card_icon("card_cardemon")
		if(rarity)
			P.name = "[rarity] [P.name]"
			P.set_card_icon(P.card_icon + ("_[rarity]"))
		P.set_back_icon("card_back_cardemon")
		. += P
