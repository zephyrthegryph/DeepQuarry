/*****************************Coin********************************/

/obj/item/coin
	icon = 'icons/obj/coins.dmi'
	name = "Coin"
	desc = "A simple coin you can flip."
	icon_state = "coin"
	w_class = ITEMSIZE_TINY
	var/string_attached as num|null
	var/sides = 2 as num

/obj/item/coin/gold
	name = MAT_GOLD + " coin"
	desc = "A shiny " + MAT_GOLD + " coin. Just like in the old movies with pirates!"
	icon_state = "coin_gold"
	MATERIAL_BULK(MAT_GOLD, 250)

/obj/item/coin/silver
	name = MAT_SILVER + " coin"
	desc = "A shiny " + MAT_SILVER + " coin. You can almost see your reflection in it. Unless you're a vampire."
	icon_state = "coin_silver"
	MATERIAL_BULK(MAT_SILVER, 250)

/obj/item/coin/copper
	name = MAT_COPPER + " coin"
	desc = "A sturdy " + MAT_COPPER + " coin. The preferred tender of people who like to make other people count a lot."
	icon_state = "coin_copper"
	MATERIAL_BULK(MAT_COPPER, 250)

/obj/item/coin/diamond
	name = MAT_DIAMOND + " coin"
	desc = "A coin made of solid " + MAT_DIAMOND + ". Carbon, really, but who's counting?" // me, I'm counting
	icon_state = "coin_diamond"
	MATERIAL_BULK(MAT_DIAMOND, 250)

/obj/item/coin/graphite
	name = MAT_GRAPHITE + " coin"
	desc = "A small pressed plaque of " + MAT_GRAPHITE + ". This seems... impractical. Maybe you could use it as a pencil in a pinch?"
	icon_state = "coin_graphite"
	MATERIAL_BULK(MAT_GRAPHITE, 250)

/obj/item/coin/iron
	name = MAT_IRON + " coin"
	desc = "A dull " + MAT_IRON + " coin. Not that it's boring, it's just a bit plain."
	icon_state = "coin_iron"
	MATERIAL_BULK(MAT_IRON, 250)

/obj/item/coin/steel
	name = MAT_STEEL + " coin"
	desc = "A plain " + MAT_STEEL + " coin. You'd think they'd make more coins out of this, considering how plentiful it is."
	icon_state = "coin_steel"
	MATERIAL_BULK(MAT_STEEL, 250)

/obj/item/coin/durasteel
	name = MAT_DURASTEEL + " coin"
	desc = "A shiny " + MAT_DURASTEEL + " coin. Keep it in your breast pocket, maybe it'll stop a bullet someday."
	icon_state = "coin_durasteel"
	MATERIAL_BULK(MAT_DURASTEEL, 250)

/obj/item/coin/plasteel
	name = MAT_PLASTEEL + " coin"
	desc = "Someone made a coin out of " + MAT_PLASTEEL + ". Now why would they do that?"
	icon_state = "coin_plasteel"
	MATERIAL_BULK(MAT_PLASTEEL, 250)

/obj/item/coin/titanium
	name = MAT_TITANIUM + " coin"
	desc = "A shiny " + MAT_TITANIUM + " coin with some commemorative markings."
	icon_state = "coin_titanium"
	MATERIAL_BULK(MAT_TITANIUM, 250)

/obj/item/coin/lead
	name = MAT_LEAD + " coin"
	desc = "A heavy coin indeed. Shame it's worthless as anything other than a paperweight."
	icon_state = "coin_lead"
	MATERIAL_BULK(MAT_LEAD, 250)

/obj/item/coin/phoron
	name = "solid " + MAT_PHORON + " coin"
	desc = "Solid " + MAT_PHORON + ", pressed into a coin and laminated for safety. Go ahead, lick it."
	icon_state = "coin_phoron"
	MATERIAL_BULK(MAT_PHORON, 250)

/obj/item/coin/uranium
	name = MAT_URANIUM + " coin"
	desc = "A " + MAT_URANIUM + " coin. You probably don't want to store this in your pants pocket..."
	icon_state = "coin_uranium"
	MATERIAL_BULK(MAT_URANIUM, 250)
	COOLDOWN_DECLARE(event_cooldown)
	var/active = 0 as num

CAPABILITIES(/obj/item/coin/uranium)
	every(2 SECONDS, then(PROC_REF(uranium_coin_step)))

/// Radiates only while a mob is close enough to be affected; with none near, the run does nothing.
/obj/item/coin/uranium/proc/uranium_coin_step(datum/act/timer/A) as null
	if(!mob_near(world.view))
		return
	radiate()

/obj/item/coin/uranium/proc/radiate() as null
	if(active)
		return
	if(!COOLDOWN_FINISHED(src, event_cooldown))
		return
	active = TRUE
	radiation_pulse(
		src,
		max_range = 1,
		threshold = RAD_LIGHT_INSULATION,
		chance = URANIUM_IRRADIATION_CHANCE,
		minimum_exposure_time = URANIUM_RADIATION_MINIMUM_EXPOSURE_TIME,
		strength = 2
	)
	COOLDOWN_START(src, event_cooldown, 1.5 SECONDS)
	active = FALSE

/obj/item/coin/platinum
	name = MAT_PLATINUM + " coin"
	desc = "A shiny " + MAT_PLATINUM + " coin. Truth is, the game was rigged from the start."
	icon_state = "coin_platinum"
	MATERIAL_BULK(MAT_GOLD, 250)

/obj/item/coin/morphium
	name = MAT_MORPHIUM + " coin"
	desc = "Solid " + MAT_MORPHIUM + ", made into a coin. Extravagant is putting it lightly."
	icon_state = "coin_morphium"
	MATERIAL_BULK(MAT_MORPHIUM, 250)

/obj/item/coin/aluminium
	name = MAT_ALUMINIUM + " coin"
	desc = "Someone decided to make a coin out of" + MAT_ALUMINIUM + ". Now your wallet can be lighter than ever."
	icon_state = "coin_aluminium"
	MATERIAL_BULK(MAT_ALUMINIUM, 250)

/obj/item/coin/verdantium
	name = MAT_VERDANTIUM + " coin"
	desc = "Shiny green " + MAT_VERDANTIUM + ", pressed into a coin. It almost seems to glimmer under starlight."
	icon_state = "coin_verdantium"
	MATERIAL_BULK(MAT_VERDANTIUM, 250)

/// Old attackby.
/obj/item/coin/proc/interaction_item(datum/act/op/A) as num
	var/mob/user = A.actor
	var/obj/item/W = A.held
	if(istype(W,/obj/item/stack/cable_coil))
		var/obj/item/stack/cable_coil/CC = W
		if(string_attached)
			balloon_alert(user, "there is a string already attached to \the [src]")
			return OP_PASS
		if (CC.use(1))
			set_string_attached(1)
			balloon_alert(user, "string attached to \the [src]")
		else
			balloon_alert(user, "the coil seems to be empty...")
		return OP_PASS
	else
		return OP_DECLINE

/obj/item/coin/proc/wirecutter_used(datum/act/op/A) as num
	var/mob/user = A.actor
	if(!string_attached)
		return OP_DECLINE
	new /obj/item/stack/cable_coil(user.loc, 1)
	set_string_attached(null)
	balloon_alert(user, "string detached")
	return OP_OK

/obj/item/coin/draw(datum/look/look)
	..()
	look.overlay("coin_string_overlay", when = string_attached)

CAPABILITIES(/obj/item/coin)
	configure(item_handling(randpixel = 8))
	configure(item_worn(slots = SLOT_EARS))
	configure(item_thrown(force = 0.0))
	configure(item_combat(force = 0.0))
	configure(item_sounds(drop = SFX_ITEMS_DROP_RING, pickup = SFX_ITEMS_PICKUP_RING))
	op("flip", in_hand(), label("Flip coin"), then(PROC_REF(coin_flip_requested)))
	rolls(ROLL_PIXEL, PIXEL_JITTER(PROC_REF(randpixel_range)))
	op("item", item(/obj/item), label("Use"), then(PROC_REF(interaction_item)))
	op("use_wirecutter", tool(TOOL_WIRECUTTER), wait(0), then(PROC_REF(wirecutter_used)))

/obj/item/coin/proc/coin_flip_requested(datum/act/op/A) as num
	var/mob/user = A.actor
	var/result = rand(1, sides)
	var/comment = ""
	if(result == 1)
		comment = "tails"
	else if(result == 2)
		comment = "heads"
	act_message(user, src, MSG_SELF(span_notice("You throw %T%. It lands on [comment]!")), \
		MSG_OTHERS(span_notice("%U% has thrown %T%. It lands on [comment]!")))
	balloon_alert_visible("\the [src] lands on [comment]!", "\the [src] lands on [comment]!")
	return OP_OK

//Weird coins that I would prefer didn't work with normal vending machines. Might use them to make weird vending machines later.

/obj/item/aliencoin
	icon = 'icons/obj/aliencoins.dmi'
	name = "curious coin"
	desc = "A curious triangular coin made primarily of some kind of dark, smooth metal. "
	icon_state = "triangle"
	w_class = ITEMSIZE_TINY
	var/sides = 2 as num
	var/value = 1 as num

/obj/item/aliencoin/basic

/obj/item/aliencoin/gold
	name = "curious coin"
	icon_state = "triangle-g"
	desc = "A curious triangular coin made primarily of some kind of dark, smooth metal. This one's markings appear to reveal a golden material underneath."
	value = 10

/obj/item/aliencoin/silver
	name = "curious coin"
	icon_state = "triangle-s"
	desc = "A curious triangular coin made primarily of some kind of dark, smooth metal. This one's markings appear to reveal a silver material underneath."
	value = 5

/obj/item/aliencoin/phoron
	name = "curious coin"
	icon_state = "triangle-p"
	desc = "A curious triangular coin made primarily of some kind of dark, smooth metal. This one's markings appear to reveal a purple material underneath."
	value = 20

CAPABILITIES(/obj/item/aliencoin)
	configure(item_handling(randpixel = 8))
	configure(item_worn(slots = SLOT_EARS))
	configure(item_thrown(force = 0.5))
	configure(item_combat(force = 0.5))
	configure(item_sounds(drop = SFX_ITEMS_DROP_RING, pickup = SFX_ITEMS_PICKUP_RING))
	op("flip", in_hand(), label("Flip coin"), then(PROC_REF(alien_coin_flip_requested)))
	rolls(ROLL_PIXEL, PIXEL_JITTER(PROC_REF(randpixel_range)))

/obj/item/aliencoin/proc/alien_coin_flip_requested(datum/act/op/A) as num
	var/mob/user = A.actor
	var/result = rand(1, sides)
	var/comment = ""
	if(result == 1)
		comment = "tails"
	else if(result == 2)
		comment = "heads"
	act_message(user, src, others = span_notice("%U% has thrown %T%. It lands on [comment]! "), runemessage = "[src] landed on [comment]")
	if(rand(1,20) == 1)
		act_message(user, src, others = span_notice("%U% fumbled %T%!"), runemessage = "fumbles [src]")
		user.remove_from_mob(src)
	return OP_OK

/obj/item/aliencoin/examine(mob/user)
	. = ..()
	if(Adjacent(user))
		. += span_notice("It has some writing along its edge that seems to be some language that you are not familiar with. The face of the coin is very smooth, with what appears to be some kind of angular logo along the left side, and a couple of lines of the alien text along the opposite side. The reverse side is similarly smooth, the top of it features what appears to be some kind of vortex, surrounded by six stars, three on either side, with further swirls and intricate patterns along the bottom sections of this face. Looking closely, you can see that there is more text hidden among the swirls.")
