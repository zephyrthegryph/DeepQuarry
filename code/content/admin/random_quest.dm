/proc/quest_from_above(mob/target, specific_quest, mob/actor) as null
	var/list/quests /*: list(text) */ = list("Search",
							"Collect",
							"Drink",
							"Eat",
							"Visit",
							"Clean",
							"Wear",
							"Pet")
	var/list/searchables /*: list(text) */ = list("Trash Piles",
								"Lockers",
								"Backpacks",
								"Trash Cans and Disposal Units",
								"Co-worker's Pockets")
	var/list/collectables /*: list(text) */ = list("Rare Coins",
								"Figurines",
								"Protein Shakes",
								"Non-Lethal Weapons",
								"Sunglasses",
								"Mega Nukies",
								"Kinky Toys",
								"Plushies")
	var/list/locations /*: list(text) */ = list("Redgate Locations",
								"High Security Areas",
								"Medbay Rooms",
								"Security Rooms",
								"Maintenance Rooms",
								"Command Rooms",
								"Engineering Rooms",
								"Deep Space Locations",
								"Research Rooms")
	var/list/pets /*: list(text) */ = list("Mice",
						"Mothroaches",
						"Canines",
						"Plushies",
						"Felines",
						"Lizards",
						"Co-workers")
	var/complete_quest
	if(!specific_quest)
		var/chosen_one = pick(quests)
		var/chosen_two
		var/number_of_times
		switch(chosen_one)
			if("Search")
				chosen_two = pick(searchables)
				number_of_times = rand(4,10)
				complete_quest = "[chosen_one] [number_of_times] [chosen_two]!"
			if("Collect")
				chosen_two = pick(collectables)
				number_of_times = rand(3,10)
				complete_quest = "[chosen_one] [number_of_times] [chosen_two]!"
			if("Drink")
				var/list/drink_list /*: list(path) */ = typesof(/obj/item/reagent_containers/food/drinks)
				var/obj/item/reagent_containers/food/drinks/pick_drink = pick(drink_list)
				chosen_two = pick_drink.name
				number_of_times = rand(2,6)
				complete_quest = "[chosen_one] [number_of_times] [chosen_two]s!"
			if("Eat")
				var/list/snack_list /*: list(path) */ = typesof(/obj/item/reagent_containers/food/snacks)
				var/obj/item/reagent_containers/food/snacks/pick_snack = pick(snack_list)
				chosen_two = pick_snack.name
				number_of_times = rand(2,6)
				complete_quest = "[chosen_one] [number_of_times] [chosen_two]s!"
			if("Visit","Clean")
				chosen_two = pick(locations)
				number_of_times = rand(2,8)
				complete_quest = "[chosen_one] [number_of_times] [chosen_two]!"
			if("Wear")
				var/list/clothing_options = typesof(/obj/item/clothing)
				var/obj/item/clothing/clothing_one /*: path /obj/item/clothing */ = pick(clothing_options)
				var/obj/item/clothing/clothing_two /*: path /obj/item/clothing */ = pick(clothing_options)
				var/obj/item/clothing/clothing_three /*: path /obj/item/clothing */ = pick(clothing_options)
				complete_quest = "[chosen_one] as many of the following as you can find: [clothing_one.name], [clothing_two.name] and [clothing_three.name]!"
			if("Pet")
				chosen_two = pick(pets)
				number_of_times = rand(2,5)
				complete_quest = "[chosen_one] [number_of_times] [chosen_two]!"
	else
		complete_quest = specific_quest

	to_chat(target, span_notice(span_huge("You have been granted a quest from above!")))
	to_chat(target, span_notice("From somewhere deep inside yourself, a quest has been conjured. You feel a compulsion to complete the following activity:"))
	to_chat(target, span_boldnotice("[complete_quest]"))
	to_chat(target, span_notice(span_small("Please note that this is just a bit of fun, you should not use this an excuse to break rules or cause major disruptions for other players.")))

	log_and_message_admins("[target.ckey] playing as [target.name] has been given the quest: [complete_quest]", actor)
