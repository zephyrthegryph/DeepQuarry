/obj/item/reagent_containers/food/drinks/cans
	volume = 40 //just over one and a half cups
	amount_per_transfer_from_this = 5
	open_at_start = FALSE //starts closed
	cant_chance = 1 //arbitrarily high for april fools; if it's not reverted in its entirety I suggest rolling it down to 2% or something
	is_can = TRUE

/// How many times this can has been shaken; it settles back down over time.
/obj/item/reagent_containers/food/drinks/cans/var/shaken = 0 as num

// A can is opened by using it, except in a hostile stance, where it is shaken (shaking a shut can makes it foam when it is opened).
CAPABILITIES(/obj/item/reagent_containers/food/drinks/cans)
	configure(item_sounds(drop = SFX_ITEMS_DROP_SODA, pickup = SFX_ITEMS_PICKUP_SODA))
	every(2 SECONDS, then(PROC_REF(cans_step)), when = nameof(shaken))
	extend("open", stance(I_HELP, I_DISARM, I_GRAB), then(PROC_REF(maybe_unlucky)))
	op("shake", in_hand(), stance(I_HURT), priority(OP_PRIORITY_NORMAL + 1), when(not(REAGENT_CONTAINER_LID_OPEN)), label("Shake it"), then(PROC_REF(shaken_up)))

/// The unlucky sometimes shake a can without meaning to.
/obj/item/reagent_containers/food/drinks/cans/proc/maybe_unlucky(datum/act/op/A) as num
	if(has_trait(A.actor, TRAIT_UNLUCKY) && prob(10)) // Because it's always funny
		set_shaken(shaken + 10)
	return OP_OK

/// Shaken in a hostile stance.
/obj/item/reagent_containers/food/drinks/cans/proc/shaken_up(datum/act/op/A) as num
	to_chat(A.actor, span_warning("You shake [src]."))
	set_shaken(shaken + 3)
	return OP_OK

/obj/item/reagent_containers/food/drinks/cans/open(mob/user)
	. = ..()
	if(!cant_open && shaken)
		to_chat(user, span_warning("[src] [(shaken > 50) ? "explodes" : "foams"] when you open it!"))
		var/obj/effect/effect/foam/foam = new /obj/effect/effect/foam(src.loc)
		foam.amount = (shaken > 50) ? 2 : 1
		reagents.splash(user, shaken/2)
		reagents.trans_to(foam, shaken/2)
		if(shaken > 50)
			if(has_trait(user, TRAIT_UNLUCKY) && prob(0.1))
				explosion(get_turf(src), -1, -1, -1, 7)
				user.gib()
			else
				explosion(get_turf(src), -1, -1, -1, 1)
			consume(src, user)

/// The can settles a little each step while it is shaken.
/obj/item/reagent_containers/food/drinks/cans/proc/cans_step(datum/act/timer/A) as null
	var/delta = 2 SECONDS
	set_shaken(max(0, shaken - delta / (1 SECONDS)))

//DRINKS

/obj/item/reagent_containers/food/drinks/cans/cola
	name = "\improper Space Cola"
	desc = "Reassuringly artificial. Contains caffeine."
	icon_state = "cola"

CAPABILITIES(/obj/item/reagent_containers/food/drinks/cans/cola)
	configure(atom_rules(price_tag = 1, description_fluff = "Space Cola is the most popular soft drink in known space.  It was invented by Nikolas Fedorov, a Martian-Russian immagrant to Tau Ceti.  He then went on to create Nikolas Beverages Inc., a soft drink corporation that is now part of Centauri Provisions."))
	configure(item_handling(center_x = 16, center_y = 10))
	configure(reagents(add = list(REAGENT_ID_COLA = 30)))

/obj/item/reagent_containers/food/drinks/cans/decaf_cola
	name = "\improper Space Cola Free"
	desc = "More reassuringly artificial than ever before."
	icon_state = "decafcola"

CAPABILITIES(/obj/item/reagent_containers/food/drinks/cans/decaf_cola)
	configure(atom_rules(description_fluff = "The 'Space' branding was originally added to the 'Alpha Cola' product line in order to justify selling cans for 50% higher prices to 'off-world' retailers. Despite being chemically identical, Space Cola proved so popular that Centauri Provisions eventually applied the name to the entire product line - price hike and all."))
	configure(item_handling(center_x = 16, center_y = 10))
	configure(reagents(add = list(REAGENT_ID_DECAFCOLA = 30)))

/obj/item/reagent_containers/food/drinks/cans/waterbottle
	name = "bottled water"
	desc = "Ice cold and utterly tasteless, this 'all-natural' mineral water comes 'fresh' from one of NanoTrasen's heavy-duty bottling plants in the Sivian poles."
	icon_state = "waterbottle"
	cant_chance = 0

CAPABILITIES(/obj/item/reagent_containers/food/drinks/cans/waterbottle)
	configure(atom_rules(price_tag = 2, description_fluff = "This is a generic, NanoTrasen branded bottle of water.  The company swears on the quality of the water, saying it comes from the Martian poles.  Most people disregard that and assume it's recycled from hydroponics trays."))
	configure(item_handling(center_x = 16, center_y = 8))
	configure(item_sounds(drop = SFX_ITEMS_DROP_DISK, pickup = SFX_ITEMS_PICKUP_DISK))
	configure(reagents(add = list(REAGENT_ID_WATER = 30)))

/obj/item/reagent_containers/food/drinks/cans/electrolyte
	name = "electrolyte drink"
	desc = "A can of oral rehydration drink: water, salt and sugar. Good for a cold, a hangover or a hard shift."
	icon_state = "waterbottle"
	cant_chance = 0

CAPABILITIES(/obj/item/reagent_containers/food/drinks/cans/electrolyte)
	configure(atom_rules(price_tag = 3))
	configure(item_handling(center_x = 16, center_y = 8))
	configure(item_sounds(drop = SFX_ITEMS_DROP_DISK, pickup = SFX_ITEMS_PICKUP_DISK))
	configure(reagents(add = list(REAGENT_ID_ELECTROLYTE = 30)))

/obj/item/reagent_containers/food/drinks/cans/space_mountain_wind
	name = "\improper Space Mountain Wind"
	desc = "Blows right through you like a space wind. Contains caffeine."
	icon_state = "space_mountain_wind"

CAPABILITIES(/obj/item/reagent_containers/food/drinks/cans/space_mountain_wind)
	configure(atom_rules(price_tag = 1, description_fluff = "This cola was allegedly made after Vasily Federov, the son of Nikolas Federov and the second CEO of Federov Beverages Inc., went on a climbing expedition to an arctic planet.  He then created this citris flavored soft drink.  Scientists claim that it can eat through styrafoam in a matter of weeks, but people drink it anyway."))
	configure(item_handling(center_x = 16, center_y = 8))
	configure(reagents(add = list(REAGENT_ID_SPACEMOUNTAINWIND = 30)))

/obj/item/reagent_containers/food/drinks/cans/thirteenloko
	name = "\improper Thirteen Loko"
	desc = "The Vir Health Board has advised consumers that consumption of Thirteen Loko may result in seizures, blindness, drunkenness, or even death. Please Drink Responsibly."
	icon_state = "thirteen_loko"

CAPABILITIES(/obj/item/reagent_containers/food/drinks/cans/thirteenloko)
	configure(atom_rules(description_fluff = "A beverage loved by college students.  The Thirteen Loko Company created this highly alcoholic beverage as an energy drink.  It is illegal in much of SolGov space and most of Skrell space.  This drink has been regulated more than any other in known space, and doctors strongly advise not to drink it."))
	configure(item_handling(center_x = 16, center_y = 10))
	configure(reagents(add = list(REAGENT_ID_THIRTEENLOKO = 30)))

/obj/item/reagent_containers/food/drinks/cans/dr_gibb
	name = "\improper Dr. Gibb"
	desc = "A delicious mixture of 42 different flavors. Contains caffine."
	icon_state = "dr_gibb"

CAPABILITIES(/obj/item/reagent_containers/food/drinks/cans/dr_gibb)
	configure(atom_rules(price_tag = 1, description_fluff = "Originally made by a doctor seeking to mix several different flavors, this soda has become widely popular in the past decade.  The drink has become so popular, in fact, that Nikolas Beverages bought it.  Ever since then, the drink has never been the same.  As a result, people all across known space beg for the old formula, but Nikolas Beverages does not appear to be listening."))
	configure(item_handling(center_x = 16, center_y = 8))
	configure(reagents(add = list(REAGENT_ID_DRGIBB = 30)))

/obj/item/reagent_containers/food/drinks/cans/dr_gibb_diet
	name = "\improper Diet Dr. Gibb"
	desc = "A delicious mixture of 42 different flavors, one of which is water. Contains caffeine."
	icon_state = "dr_gibb_diet"

CAPABILITIES(/obj/item/reagent_containers/food/drinks/cans/dr_gibb_diet)
	configure(atom_rules(description_fluff = "Following a 2490 lawsuit and a spate of deaths, Gilthari Exports reminds customers that the 'Dr.' legally stands for 'Drink'."))
	configure(item_handling(center_x = 16, center_y = 8))
	configure(reagents(add = list(REAGENT_ID_DIETDRGIBB = 30)))

/obj/item/reagent_containers/food/drinks/cans/starkist
	name = "\improper Star-kist"
	desc = "The taste of a star in liquid form. And, a bit of tuna...? Contains caffeine."
	icon_state = "starkist"

CAPABILITIES(/obj/item/reagent_containers/food/drinks/cans/starkist)
	configure(atom_rules(price_tag = 1, description_fluff = "Nikolas Beverages' attempt at an orange-flavored drink.  Advertised as a nice summer beverage.  The company tries to paint it as one of their more 'healthy' beverages due to its 'orange' and 'vitamins'."))
	configure(item_handling(center_x = 16, center_y = 8))
	configure(reagents(add = list(REAGENT_ID_BROWNSTAR = 30)))

/obj/item/reagent_containers/food/drinks/cans/starkistdecaf
	name = "\improper Star-kist Classic"
	desc = "The taste of a star in liquid form, in a special decaffineated blend. Still tastes faintly of tuna?"
	icon_state = "decafstarkist"

CAPABILITIES(/obj/item/reagent_containers/food/drinks/cans/starkistdecaf)
	configure(atom_rules(description_fluff = "A special variant of the Starkist brand soda introduced after popular outcry following a reformulation of the basic drink decades ago. This decaffineated variant outsells 'New' Starkist in many markets."))
	configure(item_handling(center_x = 16, center_y = 8))
	configure(reagents(add = list(REAGENT_ID_BROWNSTARDECAF = 30)))

/obj/item/reagent_containers/food/drinks/cans/space_up
	name = "\improper Space-Up"
	desc = "Tastes like a hull breach in your mouth."
	icon_state = "space-up"

CAPABILITIES(/obj/item/reagent_containers/food/drinks/cans/space_up)
	configure(atom_rules(price_tag = 1, description_fluff = "This drink is advertised as one of the most carbonated beverages on the market.  It's owned by Federov Beverages, and advertised for its carbonation, not its flavor.  Children will commonly make 'Space-Up Volcanoes' by dropping mints into a can of Space-Up and causing it to create a long stream of fizz upward."))
	configure(item_handling(center_x = 16, center_y = 8))
	configure(reagents(add = list(REAGENT_ID_SPACEUP = 30)))

/obj/item/reagent_containers/food/drinks/cans/lemon_lime
	name = "\improper Lemon-Lime"
	desc = "You wanted ORANGE. It gave you Lemon-Lime."
	icon_state = "lemon-lime"

CAPABILITIES(/obj/item/reagent_containers/food/drinks/cans/lemon_lime)
	configure(atom_rules(description_fluff = "This is a NanoTrasen branded can of Lemon-Lime juice.  NanoTrasen swears to their 'natural' beverage, but most people think differently."))
	configure(item_handling(center_x = 16, center_y = 8))
	configure(reagents(add = list(REAGENT_ID_LEMONLIME = 30)))

/obj/item/reagent_containers/food/drinks/cans/iced_tea
	name = "\improper Vrisk Serket Iced Tea"
	desc = "That sweet, refreshing southern earthy flavor. That's where it's from, right? South Earth? Contains caffeine."
	icon_state = "ice_tea_can"

CAPABILITIES(/obj/item/reagent_containers/food/drinks/cans/iced_tea)
	configure(atom_rules(price_tag = 1, description_fluff = "Vrisk Iced Tea is named after its creator, Penelope Vrisk.  She was a canner for Federov Beverages who wanted to create an authentic-tasting Southern iced tea.  After finishing her formula and managing to get it produced, the tea became an instant hit."))
	configure(item_handling(center_x = 16, center_y = 8))
	configure(reagents(add = list(REAGENT_ID_ICETEA = 30)))

/obj/item/reagent_containers/food/drinks/cans/grape_juice
	name = "\improper Grapel Juice"
	desc = "500 pages of rules of how to appropriately enter into a combat with this juice!"
	icon_state = "purple_can"

CAPABILITIES(/obj/item/reagent_containers/food/drinks/cans/grape_juice)
	configure(atom_rules(price_tag = 1, description_fluff = "This is a NanoTrasen branded can of grape juice.  NanoTrasen claims that they use the same grapes that this juice is made of to make their wine."))
	configure(item_handling(center_x = 16, center_y = 8))
	configure(reagents(add = list(REAGENT_ID_GRAPEJUICE = 30)))

/obj/item/reagent_containers/food/drinks/cans/tonic
	name = "\improper T-Borg's Tonic Water"
	desc = "Quinine tastes funny, but at least it'll keep the Malaria away."
	icon_state = "tonic"

CAPABILITIES(/obj/item/reagent_containers/food/drinks/cans/tonic)
	configure(atom_rules(description_fluff = "Endorsed by the popular positronic rapper, T-Borg, this drink is advertised as a 'high class' drink.  Most people just use it to mix with their gin, and not much can be said about the quality."))
	configure(item_handling(center_x = 16, center_y = 8))
	configure(reagents(add = list(REAGENT_ID_TONIC = 30)))

/obj/item/reagent_containers/food/drinks/cans/sodawater
	name = "soda water"
	desc = "A can of soda water. Still water's more refreshing cousin."
	icon_state = "sodawater"

CAPABILITIES(/obj/item/reagent_containers/food/drinks/cans/sodawater)
	configure(atom_rules(description_fluff = "This is a NanoTrasen branded can of soda water.  They use the same water for this that they use for the bottled water that they sell.  That may explain why the stuff isn't exactly flying off of the shelves."))
	configure(item_handling(center_x = 16, center_y = 8))
	configure(reagents(add = list(REAGENT_ID_SODAWATER = 30)))

/obj/item/reagent_containers/food/drinks/cans/gingerale
	name = "\improper Classic Ginger Ale"
	desc = "For when you need to be more retro than NanoTrasen already pays you for."
	icon_state = "gingerale"

CAPABILITIES(/obj/item/reagent_containers/food/drinks/cans/gingerale)
	configure(atom_rules(price_tag = 1, description_fluff = "Somehow, NanoTrasen wound up taking this ginger ale formula from Centauri Provisions, some say as payback for the DONKpocket incident. It tastes like ginger ale."))
	configure(item_handling(center_x = 16, center_y = 8))
	configure(reagents(add = list(REAGENT_ID_GINGERALE = 30)))

/obj/item/reagent_containers/food/drinks/cans/root_beer
	name = "\improper R&D Root Beer"
	desc = "Guaranteed to be both Rootin' and Tootin'."
	icon_state = "root_beer"

CAPABILITIES(/obj/item/reagent_containers/food/drinks/cans/root_beer)
	configure(atom_rules(description_fluff = "Despite centuries of humanity's expansion, this particular soda is still produced almost exclusively on Earth, in North America."))
	configure(item_handling(center_x = 16, center_y = 10))
	configure(reagents(add = list(REAGENT_ID_ROOTBEER = 30)))

/////////////////////////BODA VENDOR DRINKS/////////////////////////

/obj/item/reagent_containers/food/drinks/cans/kvass
	name = "\improper Kvass"
	desc = "A true Slavic soda."
	icon_state = "kvass"

CAPABILITIES(/obj/item/reagent_containers/food/drinks/cans/kvass)
	configure(atom_rules(description_fluff = "A classic Slavic beverage which many space-faring Slavs still enjoy to this day. Fun fact, it is actually considered a weak beer by non-Russians."))
	configure(item_handling(center_x = 16, center_y = 10))
	configure(reagents(add = list(REAGENT_ID_KVASS = 30)))

/obj/item/reagent_containers/food/drinks/cans/kompot
	name = "\improper Kompot"
	desc = "A taste of Russia in the summertime - canned for you consumption."
	icon_state = "kompot"

CAPABILITIES(/obj/item/reagent_containers/food/drinks/cans/kompot)
	configure(atom_rules(description_fluff = "A sweet and fruity beverage that was traditionally used to preserve fruits in harsh Russian winters that is now available for widespread consumption."))
	configure(item_handling(center_x = 16, center_y = 10))
	configure(reagents(add = list(REAGENT_ID_KOMPOT = 30)))

/obj/item/reagent_containers/food/drinks/cans/boda
	name = "\improper Boda"
	desc = "State regulated soda beverage. Enjoy comrades."
	icon_state = "boda"

CAPABILITIES(/obj/item/reagent_containers/food/drinks/cans/boda)
	configure(item_handling(center_x = 16, center_y = 8))
	configure(reagents(add = list(REAGENT_ID_SODAWATER = 30)))

/obj/item/reagent_containers/food/drinks/cans/bodaplus
	name = "\improper Boda-Plyus"
	desc = "State regulated soda beverage, now with added surplus flavoring. Enjoy comrades."
	icon_state = "bodaplus"

CAPABILITIES(/obj/item/reagent_containers/food/drinks/cans/bodaplus)
	configure(item_handling(center_x = 16, center_y = 8))
	rolls(nameof(flavouring), pick_one(list(REAGENT_ID_APPLEJUICE, REAGENT_ID_GRAPEJUICE, REAGENT_ID_LEMONJUICE, REAGENT_ID_LIMEJUICE, REAGENT_ID_WATERMELONJUICE, REAGENT_ID_BANANA, REAGENT_ID_BERRYJUICE, REAGENT_ID_PINEAPPLEJUICE)))
	configure(reagents(contents_proc = PROC_REF(flavouring_contents)))
	configure(reagents(add = list(REAGENT_ID_SODAWATER = 15)))

/obj/item/reagent_containers/food/drinks/cans/bodaplus
	/// The surplus flavouring it rolled (rolls()): 15 units.
	var/flavouring //: text|null

/obj/item/reagent_containers/food/drinks/cans/bodaplus/proc/flavouring_contents() as /list /*returns: list(text = num)*/
	return flavouring ? list("[flavouring]" = 15) : null

/obj/item/reagent_containers/food/drinks/cans/redarmy
	name = "\improper Red Army Twist"
	desc = "A taste of what keeps our glorious nation running! Served as Space Commissariat Stahlin prefers it! Luke warm."
	icon_state = "red_army"

CAPABILITIES(/obj/item/reagent_containers/food/drinks/cans/redarmy)
	configure(item_handling(center_x = 16, center_y = 8))
	configure(reagents(add = list(REAGENT_ID_POTATOJUICE = 15, REAGENT_ID_SODAWATER = 15)))

/obj/item/reagent_containers/food/drinks/cans/arstbru
	name = "\improper Arstotzka Brü"
	desc = "Just what any bureaucrat needs to get through the day. Keep stamping those papers!"
	icon_state = "arst_bru"

CAPABILITIES(/obj/item/reagent_containers/food/drinks/cans/arstbru)
	configure(item_handling(center_x = 16, center_y = 8))
	configure(reagents(add = list(REAGENT_ID_TURNIPJUICE = 30)))

/obj/item/reagent_containers/food/drinks/cans/terra_cola
	name = "\improper Terra-Cola"
	desc = "Made by the people. Served to the people."
	icon_state = "terra_cola"

CAPABILITIES(/obj/item/reagent_containers/food/drinks/cans/terra_cola)
	configure(atom_rules(description_fluff = "A can of the only soft drink state approved for the benefit of the people. Served at room temperature regardless of ambient temperatures thanks to innovative Terran insulation technology."))
	configure(item_handling(center_x = 16, center_y = 8))
	configure(reagents(add = list(REAGENT_ID_WATER = 25, REAGENT_ID_IRON = 5)))

/////////////////////////MISC VENDOR DRINKS/////////////////////////

/obj/item/reagent_containers/food/drinks/cans/straw_cola
	name = "\improper Superior Strawberry"
	desc = "Feel superior above all with Superior Strawberry!"
	icon_state = "strawcoke"

CAPABILITIES(/obj/item/reagent_containers/food/drinks/cans/straw_cola)
	configure(item_handling(center_x = 16, center_y = 8))
	configure(reagents(add = list(REAGENT_ID_STRAWSODA = 30)))

/obj/item/reagent_containers/food/drinks/cans/apple_cola
	name = "\improper Andromeda Apple"
	desc = "Look to the stars and prepare to explore with Andromeda Apple!"
	icon_state = "applecoke"

CAPABILITIES(/obj/item/reagent_containers/food/drinks/cans/apple_cola)
	configure(item_handling(center_x = 16, center_y = 8))
	configure(reagents(add = list(REAGENT_ID_APPLESODA = 30)))

/obj/item/reagent_containers/food/drinks/cans/lemon_cola
	name = "\improper Lunar Lemon"
	desc = "Feel back at home on the Lunar Colonies with this classic beverage straight from the source!"
	icon_state = "lemoncoke"

CAPABILITIES(/obj/item/reagent_containers/food/drinks/cans/lemon_cola)
	configure(item_handling(center_x = 16, center_y = 8))
	configure(reagents(add = list(REAGENT_ID_LEMONSODA = 30)))

/obj/item/reagent_containers/food/drinks/cans/sarsaparilla
	name = "\improper Starship Sarsaparilla"
	desc = "Take off and shoot for the stars with this classic cowboy cola!"
	icon_state = "sarsaparilla"

CAPABILITIES(/obj/item/reagent_containers/food/drinks/cans/sarsaparilla)
	configure(item_handling(center_x = 16, center_y = 8))
	configure(reagents(add = list(REAGENT_ID_SARSAPARILLA = 30)))

/obj/item/reagent_containers/food/drinks/cans/grape_cola
	name = "\improper Gravity Grape"
	desc = "Get down with Newton's favorite carbonated science experiment!"
	icon_state = "grapesoda"

CAPABILITIES(/obj/item/reagent_containers/food/drinks/cans/grape_cola)
	configure(item_handling(center_x = 16, center_y = 8))
	configure(reagents(add = list(REAGENT_ID_GRAPESODA = 30)))

/obj/item/reagent_containers/food/drinks/cans/orange_cola
	name = "\improper Orion Orange"
	desc = "Take a taste-tastic trip to Orion's Belt with Orion Orange!"
	icon_state = "orangesoda"

CAPABILITIES(/obj/item/reagent_containers/food/drinks/cans/orange_cola)
	configure(item_handling(center_x = 16, center_y = 8))
	configure(reagents(add = list(REAGENT_ID_ORANGESODA = 30)))

/obj/item/reagent_containers/food/drinks/cans/baconsoda
	name = "\improper Bacon Soda"
	desc = "Taste something out of this world with Bacon Soda!"
	icon_state = "porkcoke"

CAPABILITIES(/obj/item/reagent_containers/food/drinks/cans/baconsoda)
	configure(item_handling(center_x = 16, center_y = 8))
	configure(reagents(add = list(REAGENT_ID_PORKSODA = 30)))

/obj/item/reagent_containers/food/drinks/cans/bepis
	name = "\improper Bepis"
	desc = "It has a smell of 'off-brand' whenever you open it..."
	icon = 'icons/obj/drinks.dmi'
	icon_state = "bepis"

CAPABILITIES(/obj/item/reagent_containers/food/drinks/cans/bepis)
	configure(atom_rules(description_fluff = "Puts the 'B' in Best Soda! Bepis is the number one competitor to \
	Space Cola and has vendors scattered across the frontier. While the drink is not as \
	popular as Space Cola, many people across known space enjoy the sweet beverage."))
	configure(item_handling(center_x = 16, center_y = 10))
	configure(reagents(add = list(REAGENT_ID_BEPIS = 30)))

/obj/item/reagent_containers/food/drinks/cans/astrodew
	name = "\improper Astro Dew Spring Water"
	desc = "A can of refreshing 'spring' water! Or so the can claims."
	icon = 'icons/obj/drinks.dmi'
	icon_state = "watercan"

CAPABILITIES(/obj/item/reagent_containers/food/drinks/cans/astrodew)
	configure(item_handling(center_x = 16, center_y = 10))
	configure(reagents(add = list(REAGENT_ID_WATER = 30)))

/obj/item/reagent_containers/food/drinks/cans/icecoffee
	name = "\improper Café Del Consumir"
	desc = "A can of deliciously sweet iced coffee that originates from Earth."
	icon = 'icons/obj/drinks.dmi'
	icon_state = "coffeecan"

CAPABILITIES(/obj/item/reagent_containers/food/drinks/cans/icecoffee)
	configure(atom_rules(description_fluff = "Café Del Consumir originates from a small coffee brewery in México \
	that still operates to this day. Café Del Consumir prides itself on being true to form \
	and retaining its original recipe. They've been producing and selling their product across \
	the galaxy for decades without fail. NanoTrasen has attempted to by out the small company for \
	years now, however all attempts they've made have failed."))
	configure(item_handling(center_x = 16, center_y = 10))
	configure(reagents(add = list(REAGENT_ID_ICECOFFEE = 30)))

/obj/item/reagent_containers/food/drinks/cans/buzz
	name = "\improper Buzz Fuzz"
	desc = "Uses real honey, making it a sweet tooth's dream drink."
	icon = 'icons/obj/drinks.dmi'
	icon_state = "buzzfuzz"

CAPABILITIES(/obj/item/reagent_containers/food/drinks/cans/buzz)
	configure(item_handling(center_x = 16, center_y = 10))
	configure(reagents(add = list(REAGENT_ID_BUZZFUZZ = 30)))

/obj/item/reagent_containers/food/drinks/cans/shambler
	name = "\improper Shambler's Juice"
	desc = "~Shake me up some of that Shambler's Juice!~"
	icon = 'icons/obj/drinks.dmi'
	icon_state = "shambler"

CAPABILITIES(/obj/item/reagent_containers/food/drinks/cans/shambler)
	configure(item_handling(center_x = 16, center_y = 10))
	configure(reagents(add = list(REAGENT_ID_SHAMBLERS = 30)))

/obj/item/reagent_containers/food/drinks/cans/cranberry
	name = "\improper Sprited Cranberry"
	desc = "A delicious blend of fresh cranberry juice and various spices, the perfect drink."
	icon = 'icons/obj/drinks.dmi'
	icon_state = "cranberry"

CAPABILITIES(/obj/item/reagent_containers/food/drinks/cans/cranberry)
	configure(item_handling(center_x = 16, center_y = 10))
	configure(reagents(add = list(REAGENT_ID_SPRITEDCRANBERRY = 30)))

/////////////////////////CANNED BOOZE DRINKS/////////////////////////

/obj/item/reagent_containers/food/drinks/cans/beercan
	name = "\improper Sunshine Brew"
	desc = "Beat the heat with this refreshing brewed beverage."
	icon_state = "beercan"

CAPABILITIES(/obj/item/reagent_containers/food/drinks/cans/beercan)
	configure(item_handling(center_x = 16, center_y = 8))
	configure(reagents(add = list(REAGENT_ID_BEER = 30)))

/obj/item/reagent_containers/food/drinks/cans/alecan
	name = "\improper Spacecastle Pale Ale"
	desc = "A delicious IPA that's canned for your pleasure. Drink up!"
	icon_state = "alecan"

CAPABILITIES(/obj/item/reagent_containers/food/drinks/cans/alecan)
	configure(item_handling(center_x = 16, center_y = 8))
	configure(reagents(add = list(REAGENT_ID_ALE = 30)))

/////////////////////////ENERGY DRINKS/////////////////////////

/obj/item/reagent_containers/food/drinks/cans/nukie_peach
	name = "\improper Nukies - Peach Blaster"
	desc = "Harness the power of the atom with this over-caffinated energy drink."
	icon_state = "nukie_peach"
	volume = 60

CAPABILITIES(/obj/item/reagent_containers/food/drinks/cans/nukie_peach)
	configure(item_handling(center_x = 16, center_y = 8))
	configure(reagents(add = list(REAGENT_ID_NUKIEPEACH = 60)))

/obj/item/reagent_containers/food/drinks/cans/nukie_pear
	name = "\improper Nukies - Great Pear"
	desc = "Harness the power of the atom with this over-caffinated energy drink."
	icon_state = "nukie_pear"
	volume = 60

CAPABILITIES(/obj/item/reagent_containers/food/drinks/cans/nukie_pear)
	configure(item_handling(center_x = 16, center_y = 8))
	configure(reagents(add = list(REAGENT_ID_NUKIEPEAR = 60)))

/obj/item/reagent_containers/food/drinks/cans/nukie_cherry
	name = "\improper Nukies - Popping Cherry"
	desc = "Harness the power of the atom with this over-caffinated energy drink."
	icon_state = "nukie_cherry"
	volume = 60

CAPABILITIES(/obj/item/reagent_containers/food/drinks/cans/nukie_cherry)
	configure(item_handling(center_x = 16, center_y = 8))
	configure(reagents(add = list(REAGENT_ID_NUKIECHERRY = 60)))

/obj/item/reagent_containers/food/drinks/cans/nukie_melon
	name = "\improper Nukies - Melon Squirter"
	desc = "Harness the power of the atom with this over-caffinated energy drink."
	icon_state = "nukie_melon"
	volume = 60

CAPABILITIES(/obj/item/reagent_containers/food/drinks/cans/nukie_melon)
	configure(item_handling(center_x = 16, center_y = 8))
	configure(reagents(add = list(REAGENT_ID_NUKIEMELON = 60)))

/obj/item/reagent_containers/food/drinks/cans/nukie_banana
	name = "\improper Nukies - Bursting Banana"
	desc = "Harness the power of the atom with this over-caffinated energy drink."
	icon_state = "nukie_banana"
	volume = 60

CAPABILITIES(/obj/item/reagent_containers/food/drinks/cans/nukie_banana)
	configure(item_handling(center_x = 16, center_y = 8))
	configure(reagents(add = list(REAGENT_ID_NUKIEBANANA = 60)))

/obj/item/reagent_containers/food/drinks/cans/nukie_rose
	name = "\improper Nukies - Insatiable Rose"
	desc = "Harness the power of the atom with this over-caffinated energy drink."
	icon_state = "nukie_rose"
	volume = 60

CAPABILITIES(/obj/item/reagent_containers/food/drinks/cans/nukie_rose)
	configure(item_handling(center_x = 16, center_y = 8))
	configure(reagents(add = list(REAGENT_ID_NUKIEROSE = 60)))

/obj/item/reagent_containers/food/drinks/cans/nukie_lemon
	name = "\improper Nukies - Citrus Got Real"
	desc = "Harness the power of the atom with this over-caffinated energy drink."
	icon_state = "nukie_lemon"
	volume = 60

CAPABILITIES(/obj/item/reagent_containers/food/drinks/cans/nukie_lemon)
	configure(item_handling(center_x = 16, center_y = 8))
	configure(reagents(add = list(REAGENT_ID_NUKIELEMON = 60)))

/obj/item/reagent_containers/food/drinks/cans/nukie_fruit
	name = "\improper Nukies - Swelling Fruit"
	desc = "Harness the power of the atom with this over-caffinated energy drink."
	icon_state = "nukie_fruit"
	volume = 60

CAPABILITIES(/obj/item/reagent_containers/food/drinks/cans/nukie_fruit)
	configure(item_handling(center_x = 16, center_y = 8))
	configure(reagents(add = list(REAGENT_ID_NUKIEFRUIT = 60)))

/obj/item/reagent_containers/food/drinks/cans/nukie_special
	name = "\improper Nukies - Limited Edition"
	desc = "Harness the power of the atom with this over-caffinated energy drink."
	icon_state = "nukie_special"
	volume = 60

CAPABILITIES(/obj/item/reagent_containers/food/drinks/cans/nukie_special)
	configure(item_handling(center_x = 16, center_y = 8))
	configure(reagents(add = list(REAGENT_ID_NUKIESPECIAL = 60)))

/////////////////////////MEGA NUKIES/////////////////////////
//Rare loot energy drinks with special properties, for the funnies.

/obj/item/reagent_containers/food/drinks/cans/nukie_mega_sight
	name = "\improper Nukies Mega - Plum Peeper"
	desc = "Harness the power of the atom with this illegal, unfit for organic consumption and absolutely not regulator approved energy drink."
	icon_state = "nukie_mega_sight"
	volume = 60

CAPABILITIES(/obj/item/reagent_containers/food/drinks/cans/nukie_mega_sight)
	configure(item_handling(center_x = 16, center_y = 8))
	configure(reagents(add = list(REAGENT_ID_NUKIEMEGASIGHT = 60)))

/obj/item/reagent_containers/food/drinks/cans/nukie_mega_heart
	name = "\improper Nukies Mega - Juice Pumper"
	desc = "Harness the power of the atom with this illegal, unfit for organic consumption and absolutely not regulator approved energy drink."
	icon_state = "nukie_mega_heart"
	volume = 60

CAPABILITIES(/obj/item/reagent_containers/food/drinks/cans/nukie_mega_heart)
	configure(item_handling(center_x = 16, center_y = 8))
	configure(reagents(add = list(REAGENT_ID_NUKIEMEGAHEART = 60)))

/obj/item/reagent_containers/food/drinks/cans/nukie_mega_sleep
	name = "\improper Nukies Nega - Vibrating Nights"
	desc = "Harness the power of the atom with this illegal, unfit for organic consumption and absolutely not regulator approved energy drink."
	icon_state = "nukie_mega_sleep"
	volume = 60

CAPABILITIES(/obj/item/reagent_containers/food/drinks/cans/nukie_mega_sleep)
	configure(item_handling(center_x = 16, center_y = 8))
	configure(reagents(add = list(REAGENT_ID_NUKIEMEGASLEEP = 60)))

/obj/item/reagent_containers/food/drinks/cans/nukie_mega_shock
	name = "\improper Nukies Mega - Jolt Railer"
	desc = "Harness the power of the atom with this illegal, unfit for organic consumption and absolutely not regulator approved energy drink."
	icon_state = "nukie_mega_strong"
	volume = 60

CAPABILITIES(/obj/item/reagent_containers/food/drinks/cans/nukie_mega_shock)
	configure(item_handling(center_x = 16, center_y = 8))
	configure(reagents(add = list(REAGENT_ID_NUKIEMEGASHOCK = 60)))

/obj/item/reagent_containers/food/drinks/cans/nukie_mega_fast
	name = "\improper Nukies Mega - Rapid Rager"
	desc = "Harness the power of the atom with this illegal, unfit for organic consumption and absolutely not regulator approved energy drink."
	icon_state = "nukie_mega_fast"
	volume = 60

CAPABILITIES(/obj/item/reagent_containers/food/drinks/cans/nukie_mega_fast)
	configure(item_handling(center_x = 16, center_y = 8))
	configure(reagents(add = list(REAGENT_ID_NUKIEMEGAFAST = 60)))

/obj/item/reagent_containers/food/drinks/cans/nukie_mega_high
	name = "\improper Nukies Mega - Diamond Sky"
	desc = "Harness the power of the atom with this illegal, unfit for organic consumption and absolutely not regulator approved energy drink."
	icon_state = "nukie_mega_high"
	volume = 60

CAPABILITIES(/obj/item/reagent_containers/food/drinks/cans/nukie_mega_high)
	configure(item_handling(center_x = 16, center_y = 8))
	configure(reagents(add = list(REAGENT_ID_NUKIEMEGAHIGH = 60)))

/obj/item/reagent_containers/food/drinks/cans/nukie_mega_shrink
	name = "\improper Nukies Mega - Shrinking Flower"
	desc = "Harness the power of the atom with this illegal, unfit for organic consumption and absolutely not regulator approved energy drink."
	icon_state = "nukie_mega_shrink"
	volume = 60

CAPABILITIES(/obj/item/reagent_containers/food/drinks/cans/nukie_mega_shrink)
	configure(item_handling(center_x = 16, center_y = 8))
	configure(reagents(add = list(REAGENT_ID_NUKIEMEGASHRINK = 60)))

/obj/item/reagent_containers/food/drinks/cans/nukie_mega_grow
	name = "\improper Nukies Mega - Growing Geyser"
	desc = "Harness the power of the atom with this illegal, unfit for organic consumption and absolutely not regulator approved energy drink."
	icon_state = "nukie_mega_grow"
	volume = 60

CAPABILITIES(/obj/item/reagent_containers/food/drinks/cans/nukie_mega_grow)
	configure(item_handling(center_x = 16, center_y = 8))
	configure(reagents(add = list(REAGENT_ID_NUKIEMEGAGROWTH = 60)))

////////////////////////Event Only Nukie//////////////////////////////////

/obj/item/reagent_containers/food/drinks/cans/nukie_one
	name = "\improper Nukies One"
	desc = "The final. The ultimate nukeform. Power not meant to be supplied to mortal creatures. Legit."
	icon_state = "nukie_one"
	volume = 60

CAPABILITIES(/obj/item/reagent_containers/food/drinks/cans/nukie_one)
	configure(item_handling(center_x = 16, center_y = 8))
	configure(reagents(add = list(REAGENT_ID_NUKIEONE = 60)))

/obj/item/reagent_containers/food/drinks/cans/waterbottle/wataur
	name = "bottled wataur"
	desc = "Double it's size and double it's grip, this bottle is as mean and large as a taur itself."
	icon = 'icons/obj/food_ch.dmi'
	icon_state = "wataur"
	volume = 150

CAPABILITIES(/obj/item/reagent_containers/food/drinks/cans/waterbottle/wataur)
	configure(item_sounds(drop = SFX_ITEMS_DROP_FOOD))
	configure(reagents(add = list(REAGENT_ID_WATER = 120)))
