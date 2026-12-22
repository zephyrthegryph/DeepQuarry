///////////////////////////////////////////////Alchohol bottles! -Agouri //////////////////////////
//Functionally identical to regular drinks. The only difference is that the default bottle size is 100. - Darem
//Bottles now weaken and break when smashed on people's heads. - Giacom

/obj/item/reagent_containers/food/drinks/bottle
	amount_per_transfer_from_this = 10
	volume = 100
	item_state = "broken_beer" //Generic held-item sprite until unique ones are made.
	var/smash_duration = 5 as num //Directly relates to the 'weaken' duration. Lowered by armor (i.e. helmets)
	var/isGlass = 1 as num //Whether the 'bottle' is made of glass or not so that milk cartons dont shatter when someone gets hit by it

	var/obj/item/reagent_containers/glass/rag/rag = null
	var/rag_underlay = "rag" as text
	var/violent_throw = FALSE as num
	special_handling = TRUE

/obj/item/reagent_containers/food/drinks/bottle/on_reagent_change() return // To suppress price updating. Bottles have their own price tags.

/obj/item/reagent_containers/food/drinks/bottle/proc/prepare_glass_bottle() as null
	if(isGlass)
		set_unacidable(TRUE)
		set_drop_sound(SFX_ITEMS_DROP_BOTTLE)
		set_pickup_sound(SFX_ITEMS_PICKUP_BOTTLE)


//when thrown on impact, bottles smash and spill their contents
/obj/item/reagent_containers/food/drinks/bottle/throw_at(atom/target, range as num, speed as num, mob/thrower, spin = TRUE as num, then /*: /proc|text */ = null, datum/then_owner = null, list/then_with /*: list(/datum|num|text|path|list(json)) */ = null)
	PROC_SLOT(then)
	. = ..()
	if(istype(thrower) && thrower.combat_mode)
		violent_throw = TRUE
		STATE_REF_SET(src, movable_misc, throw_source, get_turf(thrower))

/obj/item/reagent_containers/food/drinks/bottle/throw_impact(atom/hit_atom)
	..()

	if(isGlass && violent_throw)
		var/throw_dist = exterior_dist(movable_throw_source(src), loc)
		if(smash_check(throw_dist)) //not as reliable as smashing directly
			if(reagents)
				hit_atom.visible_message(span_notice("The contents of \the [src] splash all over [hit_atom]!"))
				reagents.splash(hit_atom, reagents.total_volume)
			src.smash(loc, hit_atom)

	violent_throw = FALSE
	STATE_REF_SET(src, movable_misc, throw_source, null)

/obj/item/reagent_containers/food/drinks/bottle/proc/smash_check(distance as num) as num
	if(!isGlass || !smash_duration)
		return 0

	var/static/list/chance_table /*: list(num) */ = list(100, 95, 90, 85, 75, 55, 35) //starting from distance 0
	var/idx = max(distance + 1, 1) //since list indices start at 1
	if(idx > chance_table.len)
		return 0
	return prob(chance_table[idx])

/obj/item/reagent_containers/food/drinks/bottle/proc/smash(newloc /*: /atom */, atom/against = null) as /obj/item/broken_bottle
	if(ismob(loc))
		var/mob/M = loc
		M.drop_from_inventory(src)

	//Creates a shattering noise and replaces the bottle with a broken_bottle
	var/obj/item/broken_bottle/B = new /obj/item/broken_bottle(newloc)
	if(prob(33))
		new/obj/item/material/shard(newloc) // Create a glass shard at the target's location!
	B.set_icon_state(src.icon_state)

	var/icon/I = new('icons/obj/drinks.dmi', src.icon_state)
	I.Blend(B.broken_outline, ICON_OVERLAY, rand(5), 1)
	I.SwapColor(rgb(255, 0, 220, 255), rgb(0, 0, 0, 0))
	B.set_icon(I)

	if(rag && rag.rag_lit && isliving(against))
		rag.forceMove(loc)
		var/mob/living/L = against
		L.ignite_mob()

	play_sfx(src, SFX_SHATTER)
	src.transfer_fingerprints_to(B)

	replace_with(src, B)
	return B

/// The dense things next to the actor the bottle can be smashed on.
/obj/item/reagent_containers/food/drinks/bottle/proc/smash_choices(datum/act/op/A) as /list /*returns: list(/atom)*/
	var/mob/user = A.actor
	var/list/things_to_smash_on /*: list(/atom) */ = list()
	for(var/atom/T in range (1, user))
		if(T.density && user.Adjacent(T) && !istype(T, /mob))
			things_to_smash_on += T
	return things_to_smash_on

/obj/item/reagent_containers/food/drinks/bottle/proc/smash_bottle_effect(datum/act/op/A) as num
	var/mob/user = A.actor
	var/atom/choice = A.step_value("target")
	if(!choice)
		return OP_DECLINE
	if(!(choice.density && user.Adjacent(choice)))
		to_chat(user, span_warning("You must stay close to your target! You moved away from \the [choice]"))
		return OP_DECLINE

	user.put_in_hands(src.smash(user.loc, choice))
	act_message(user, src, others = span_danger("%U% smashed %T% on \the [choice]!"))
	to_chat(user, span_danger("You smash \the [src] on \the [choice]!"))
	return OP_OK

// A bottle is opened (or its rag pulled out) by bottle_self(), the legacy entry below, and not by the drinks' own open op.
CAPABILITIES(/obj/item/reagent_containers/food/drinks/bottle)
	setup(PROC_REF(prepare_glass_bottle))
	configure(item_combat(force = 6))
	without("open")
	op("bottle_self", in_hand(), then(PROC_REF(bottle_self)))
	op("bottle_item", item(/obj/item), then(PROC_REF(bottle_item)))
	op("spin", menu(button = "Spin The Bottle"), label("Spin The Bottle"), then(PROC_REF(spin_bottle_effect)))
	op("smash", menu(button = "Smash Bottle"), label("Smash Bottle"), needs(carried()),
		asks(/datum/prompt/choice, fields = list("question" = "Select what you want to smash the bottle on.", "title" = "SMASH!", "choices" = computed(PROC_REF(smash_choices)), "timeout" = 0), step = "target"),
		then(PROC_REF(smash_bottle_effect)))
	owns_one(nameof(rag), on_destroy = ON_DESTROY_SPILL)

/// Old attackby. A decline falls to the drinks handling, as the old ..() did.
/obj/item/reagent_containers/food/drinks/bottle/proc/bottle_item(datum/act/op/A) as num
	var/mob/user = A.actor
	var/obj/item/W = A.held
	if(!rag && istype(W, /obj/item/reagent_containers/glass/rag))
		insert_rag(W, user)
		return OP_PASS
	if(rag && istype(W, /obj/item/flame))
		rag.light_with(W, user)
		return OP_PASS
	return OP_DECLINE

/// Old attack_self: pull the rag out, else open the bottle (forced past special_handling).
/obj/item/reagent_containers/food/drinks/bottle/proc/bottle_self(datum/act/op/A) as num
	var/mob/user = A.actor
	if(rag)
		remove_rag(user)
	else if(!is_open_container())
		open(user)
	return OP_OK

/obj/item/reagent_containers/food/drinks/bottle/proc/insert_rag(obj/item/reagent_containers/glass/rag/R, mob/user) as null
	if(!isGlass || rag) return
	if(move_into(src, nameof(src.rag), R, user))
		to_chat(user, span_notice("You stuff [R] into [src]."))
		cap_key_set(src, REAGENT_CONTAINER_LID_OPEN, FALSE)

/obj/item/reagent_containers/food/drinks/bottle/proc/remove_rag(mob/user) as null
	if(!rag) return
	user.put_in_hands(rag)
	rel_take(src, nameof(rag))
	cap_key_set(src, REAGENT_CONTAINER_LID_OPEN, open_at_start)

/obj/item/reagent_containers/food/drinks/bottle/open(mob/user)
	if(rag) return
	..()

/// The rag stuffed in the neck shows under the bottle, and burns while it is lit.
/obj/item/reagent_containers/food/drinks/bottle/draw(datum/look/look)
	..()
	if(rag)
		look.watch(rag)
		look.underlay(look_image('icons/obj/drinks.dmi', rag.rag_lit ? "[rag_underlay]_lit" : rag_underlay))
		look.glow(glow_of(rag).range, glow_of(rag).power, glow_of(rag).color)
	else
		look.glow(GLOW_OFF)

/obj/item/reagent_containers/food/drinks/bottle/apply_hit_effect(mob/living/target, mob/living/user, hit_zone as text, attack_modifier as num, stance = I_HURT as text)
	var/blocked = ..()

	if(stance != I_HURT)
		return
	if(!smash_check(1))
		return //won't always break on the first hit

	// You are going to knock someone out for longer if they are not wearing a helmet.
	var/weaken_duration = 0
	if(blocked < 100)
		weaken_duration = smash_duration + min(0, combat_of(src).force - target.injury_armor(INJURY_BLUNT, hit_zone) + 10)

	if(hit_zone == "head" && istype(target, /mob/living/carbon/))
		act_message(user, src, others = span_danger("%U% smashes %T% over [target]'s head!"))
		if(weaken_duration)
			target.apply_effect(min(weaken_duration, 5), WEAKEN, blocked) // Never weaken more than a flash!
	else
		act_message(user, src, others = span_danger("%U% smashes %T% into [target]!"))

	//The reagents in the bottle splash all over the target, thanks for the idea Nodrak
	if(reagents)
		user.visible_message(span_notice("The contents of \the [src] splash all over [target]!"))
		reagents.splash(target, reagents.total_volume)

	//Finally, smash the bottle. This kills (qdel) the bottle.
	var/obj/item/broken_bottle/B = smash(target.loc, target)
	user.put_in_active_hand(B)

/obj/item/reagent_containers/food/drinks/bottle/proc/spin_bottle_effect(datum/act/op/A) as num
	var/mob/user = A.actor
	if(isobserver(user) || user.stat)
		return OP_DECLINE
	if(!isturf(loc))
		to_chat(user, span_warning("\The [src] needs to be on the floor to spin"))
		return OP_DECLINE

	var/spin_rotation = (rand(0,359))
	act_message(user, src, MSG_SELF(span_notice("You spin %T%!")), MSG_OTHERS(span_warning("%U% spins %T%!")))
	SpinAnimation(3,10)
	after(src, 3 SECONDS, PROC_REF(finish_spin), with = list(spin_rotation))
	return OP_OK

//Keeping this here for now, I'll ask if I should keep it here.
/obj/item/broken_bottle
	name = "Broken Bottle"
	desc = "A bottle with a sharp broken bottom."
	icon = 'icons/obj/drinks.dmi'
	icon_state = "broken_bottle"
	item_state = "beer"
	flags = NOCONDUCT
	var/icon/broken_outline = icon('icons/obj/drinks.dmi', "broken")

CAPABILITIES(/obj/item/broken_bottle)
	configure(item_combat(injury_kind = INJURY_PIERCE))
	configure(movable_motion(throw_range = 5, throw_speed = 3))
	configure(item_thrown(force = 5))
	configure(item_combat(force = 10, attack_verbs = list("stabbed", "slashed", "attacked"), sharp = TRUE, edge = FALSE))

/obj/item/broken_bottle/attack(mob/living/M, mob/living/user, target_zone as text, attack_modifier as num)
	play_sfx(src, SFX_WEAPONS_BLADESLICE)
	return ..()

/obj/item/reagent_containers/food/drinks/bottle/gin
	name = "Griffeater Gin"
	desc = "A bottle of high quality gin, produced in Alpha Centauri."
	icon_state = "ginbottle"

CAPABILITIES(/obj/item/reagent_containers/food/drinks/bottle/gin)
	configure(atom_rules(price_tag = 15, description_fluff = "Griffeater Gin was originally an independent disillery in Alpha Centauri, but financial troubles obligated them to sell out to Centauri Provisions. It's said that Centauri ruined the brew, but it's pretty much impossible to tell."))
	configure(item_handling(center_x = 16, center_y = 4))
	configure(reagents(add = list(REAGENT_ID_GIN = 100)))

/obj/item/reagent_containers/food/drinks/bottle/whiskey
	name = "Uncle Git's Special Reserve"
	desc = "A premium single-malt whiskey, gently matured in a highly classified location."
	icon_state = "whiskeybottle1"

CAPABILITIES(/obj/item/reagent_containers/food/drinks/bottle/whiskey)
	configure(atom_rules(price_tag = 15, description_fluff = "Uncle Git's is a product of Abel's Rest, supply shortages and ubiqtuous observation during the occupation giving Takeshi 'Uncle' Git a chance to perfect this refinement of the common bathtub whiskey."))
	configure(item_handling(center_x = 16, center_y = 3))
	configure(reagents(add = list(REAGENT_ID_WHISKEY = 100)))

/obj/item/reagent_containers/food/drinks/bottle/specialwhiskey
	name = REAGENT_SPECIALWHISKEY
	desc = "Just when you thought regular station whiskey was good... This silky, amber goodness has to come along and ruin everything."
	icon_state = "whiskeybottle2"

CAPABILITIES(/obj/item/reagent_containers/food/drinks/bottle/specialwhiskey)
	configure(atom_rules(price_tag = 15, description_fluff = "Nobody knows what Special Blend Whiskey really is, how it's made, or where it comes from. It's an expensive Gilthari product, for only the most luxurious, but NanoTrasen managed to secure a supply deal."))
	configure(item_handling(center_x = 16, center_y = 3))
	configure(reagents(add = list(REAGENT_ID_SPECIALWHISKEY = 100)))

/obj/item/reagent_containers/food/drinks/bottle/vodka
	name = "Tunguska Triple Distilled"
	desc = "Aah, vodka. Prime choice of drink and fuel by Russians worldwide."
	icon_state = "vodkabottle"

CAPABILITIES(/obj/item/reagent_containers/food/drinks/bottle/vodka)
	configure(atom_rules(price_tag = 15, description_fluff = "Centauri Provisions claims that their vodka wins in blind taste-tests against traditional mixes from Earth, but they're not fooling anyone."))
	configure(item_handling(center_x = 17, center_y = 3))
	configure(reagents(add = list(REAGENT_ID_VODKA = 100)))

/obj/item/reagent_containers/food/drinks/bottle/tequila
	name = "Caccavo Guaranteed Quality Tequilla"
	desc = "Made from premium petroleum distillates, pure thalidomide and other fine quality ingredients!"
	icon_state = "tequilabottle"

CAPABILITIES(/obj/item/reagent_containers/food/drinks/bottle/tequila)
	configure(atom_rules(price_tag = 15, description_fluff = "This tequila comes from the 'Cancer Craze' of the 20's, where consumer products would openly advertize their blatently carcinogenic nature to a burgeoning middle class with newfound access to cloned organs."))
	configure(item_handling(center_x = 16, center_y = 3))
	configure(reagents(add = list(REAGENT_ID_TEQUILA = 100)))

/obj/item/reagent_containers/food/drinks/bottle/bottleofnothing
	name = "Bottle of Nothing"
	desc = "A bottle filled with nothing"
	icon_state = "bottleofnothing"

CAPABILITIES(/obj/item/reagent_containers/food/drinks/bottle/bottleofnothing)
	configure(atom_rules(price_tag = 15))
	configure(item_handling(center_x = 17, center_y = 5))
	configure(reagents(add = list(REAGENT_ID_NOTHING = 100)))

/obj/item/reagent_containers/food/drinks/bottle/patron
	name = "Wrapp Artiste Patron"
	desc = "Silver laced tequila, served in night clubs across the galaxy."
	icon_state = "patronbottle"

CAPABILITIES(/obj/item/reagent_containers/food/drinks/bottle/patron)
	configure(atom_rules(price_tag = 15, description_fluff = "This emerged as a response to Caccavo, with Patron advertising claiming to be even more toxic and dangerous. Unfortunately, when the Cancer Craze ended, Patron's stocks nosedived and they now operate only a handful of distilleries."))
	configure(item_handling(center_x = 16, center_y = 6))
	configure(reagents(add = list(REAGENT_ID_PATRON = 100)))

/obj/item/reagent_containers/food/drinks/bottle/rum
	name = "Captain Pete's Cuban Spiced Rum"
	desc = "This isn't just rum, oh no. It's practically Cuba in a bottle."
	icon_state = "rumbottle"

CAPABILITIES(/obj/item/reagent_containers/food/drinks/bottle/rum)
	configure(atom_rules(price_tag = 15, description_fluff = "Captain Pete's was involved in a long, expensive lawsuit against Gilthari concerning their claims to be from Cuba. They're actually owned and operated by none other than Centauri Provisions, with no distillaries on Earth to speak of."))
	configure(item_handling(center_x = 16, center_y = 8))
	configure(reagents(add = list(REAGENT_ID_RUM = 100)))

/obj/item/reagent_containers/food/drinks/bottle/holywater
	name = "Flask of Holy Water"
	desc = "A flask of the chaplain's holy water."
	icon_state = "holyflask"

CAPABILITIES(/obj/item/reagent_containers/food/drinks/bottle/holywater)
	configure(item_handling(center_x = 17, center_y = 10))
	configure(reagents(add = list(REAGENT_ID_HOLYWATER = 100)))

/obj/item/reagent_containers/food/drinks/bottle/vermouth
	name = "Goldeneye Vermouth"
	desc = "Sweet, sweet dryness~"
	icon_state = "vermouthbottle"

CAPABILITIES(/obj/item/reagent_containers/food/drinks/bottle/vermouth)
	configure(atom_rules(price_tag = 25, description_fluff = "One of Gilthari's less expensive products, Goldeneye Vermouth still manages to sell itself as a drink for only the richest and most successful; giving any number of poseurs a swollen head in the process."))
	configure(item_handling(center_x = 17, center_y = 3))
	configure(reagents(add = list(REAGENT_ID_VERMOUTH = 100)))

/obj/item/reagent_containers/food/drinks/bottle/kahlua
	name = "Robert Robust's Coffee Liqueur"
	desc = "A widely known, Mexican coffee-flavoured liqueur. In production since 1936."
	icon_state = "kahluabottle"

CAPABILITIES(/obj/item/reagent_containers/food/drinks/bottle/kahlua)
	configure(atom_rules(price_tag = 15, description_fluff = "One of Centauri Provision's least successful products, this coffee liquour continues to be produced for the handful of mixed drinks requiring it. Surprisingly energizing!"))
	configure(item_handling(center_x = 17, center_y = 3))
	configure(reagents(add = list(REAGENT_ID_KAHLUA = 100)))

/obj/item/reagent_containers/food/drinks/bottle/goldschlager
	name = "College Girl Goldschlager"
	desc = "Because they are the only ones who will drink 100 proof cinnamon schnapps."
	icon_state = "goldschlagerbottle"

CAPABILITIES(/obj/item/reagent_containers/food/drinks/bottle/goldschlager)
	configure(atom_rules(price_tag = 15, description_fluff = "Drinks laced with gold and other precious metals are a common indulgence among those who live on planets where these metals are still somewhat rare and expensive. On asteroid colonies and better-developed regions, they're seen as a ridiculous waste of materials."))
	configure(item_handling(center_x = 15, center_y = 3))
	configure(reagents(add = list(REAGENT_ID_GOLDSCHLAGER = 100)))

/obj/item/reagent_containers/food/drinks/bottle/cognac
	name = "Chateau De Baton Premium Cognac"
	desc = "A sweet and strongly alcoholic drink, made after numerous distillations and years of maturing."
	icon_state = "cognacbottle"

CAPABILITIES(/obj/item/reagent_containers/food/drinks/bottle/cognac)
	configure(atom_rules(price_tag = 25, description_fluff = "Another Gilthari product, Chataeu du Baton is one of the few brandies to still be produced using traditional methods, instead of chemical synthesizers."))
	configure(item_handling(center_x = 16, center_y = 6))
	configure(reagents(add = list(REAGENT_ID_COGNAC = 100)))

/obj/item/reagent_containers/food/drinks/bottle/absinthe
	name = "Jailbreaker Verte"
	desc = "One sip of this and you just know you're gonna have a good time."
	icon_state = "absinthebottle"

CAPABILITIES(/obj/item/reagent_containers/food/drinks/bottle/absinthe)
	configure(atom_rules(price_tag = 15, description_fluff = "A product of the anarchists of Casini's Reach, Jailebreaker Verte is an open-source synthesized liquour that has actually managed to succeed over traditional absinthes. Gilthari is livid."))
	configure(item_handling(center_x = 16, center_y = 6))
	configure(reagents(add = list(REAGENT_ID_ABSINTHE = 100)))

/obj/item/reagent_containers/food/drinks/bottle/melonliquor //MODIFIED ON 04/21/2021
	name = "Emeraldine Melon Liqueur"
	desc = "A bottle of 46 proof Emeraldine Melon Liquor. Sweet and light."
	icon_state = "melon_liqueur"

CAPABILITIES(/obj/item/reagent_containers/food/drinks/bottle/melonliquor)
	configure(atom_rules(price_tag = 15, description_fluff = "Melon liquor, formerly an obscure drink, took off when young Skrell started dabbling in alcohol. This brand is owned by Vey-Med, one of their few diversified holdings."))
	configure(item_handling(center_x = 16, center_y = 6))
	configure(reagents(add = list(REAGENT_ID_MELONLIQUOR = 100)))

/obj/item/reagent_containers/food/drinks/bottle/bluecuracao //MODIFIED ON 04/21/2021
	name = "Miss Blue Curacao"
	desc = "A fruity, exceptionally azure drink. Does not allow the imbiber to use the fifth magic."
	icon_state = "blue_curacao"

CAPABILITIES(/obj/item/reagent_containers/food/drinks/bottle/bluecuracao)
	configure(atom_rules(price_tag = 15, description_fluff = "Centauri Provisions is currently marketing Miss Blue as the next big thing in mixed drinks. Analysts suggest that they're mistaken."))
	configure(item_handling(center_x = 16, center_y = 6))
	configure(reagents(add = list(REAGENT_ID_BLUECURACAO = 100)))

/obj/item/reagent_containers/food/drinks/bottle/redeemersbrew
	name = REAGENT_UNATHILIQUOR
	desc = "Just opening the top of this bottle makes you feel a bit tipsy. Not for the faint of heart."
	icon_state = "redeemersbrew"

CAPABILITIES(/obj/item/reagent_containers/food/drinks/bottle/redeemersbrew)
	configure(item_handling(center_x = 16, center_y = 3))
	configure(reagents(add = list(REAGENT_ID_UNATHILIQUOR = 100)))

/obj/item/reagent_containers/food/drinks/bottle/peppermintschnapps
	name = "Dr. Bone's Peppermint Schnapps"
	desc = "A flavoured grain liqueur with a fresh, minty taste."
	icon_state = "schnapps_pep"

CAPABILITIES(/obj/item/reagent_containers/food/drinks/bottle/peppermintschnapps)
	configure(item_handling(center_x = 16, center_y = 3))
	configure(reagents(add = list(REAGENT_ID_SCHNAPPSPEP = 100)))

/obj/item/reagent_containers/food/drinks/bottle/peachschnapps
	name = "Dr. Bone's Peach Schnapps"
	desc = "A flavoured grain liqueur with a fruity peach taste."
	icon_state = "schnapps_pea"

CAPABILITIES(/obj/item/reagent_containers/food/drinks/bottle/peachschnapps)
	configure(item_handling(center_x = 16, center_y = 3))
	configure(reagents(add = list(REAGENT_ID_SCHNAPPSPEA = 100)))

/obj/item/reagent_containers/food/drinks/bottle/lemonadeschnapps
	name = "Dr. Bone's Lemonade Schnapps"
	desc = "A flavoured grain liqueur with a sweetish, lemon taste."
	icon_state = "schnapps_lem"

CAPABILITIES(/obj/item/reagent_containers/food/drinks/bottle/lemonadeschnapps)
	configure(item_handling(center_x = 16, center_y = 3))
	configure(reagents(add = list(REAGENT_ID_SCHNAPPSLEM = 100)))

/obj/item/reagent_containers/food/drinks/bottle/jager
	name = "Schusskonig"
	desc = "A complex tasting digestif. Thank god the original's trademark lapsed."
	icon_state = "jager_bottle"

CAPABILITIES(/obj/item/reagent_containers/food/drinks/bottle/jager)
	configure(atom_rules(price_tag = 25))
	configure(item_handling(center_x = 16, center_y = 3))
	configure(reagents(add = list(REAGENT_ID_JAGER = 100)))

/////////////////////////WINES/////////////////////////

/obj/item/reagent_containers/food/drinks/bottle/wine
	name = "Doublebeard Bearded Special Red"
	desc = "Cheap cooking wine pretending to be drinkable."
	icon_state = "winebottle"

CAPABILITIES(/obj/item/reagent_containers/food/drinks/bottle/wine)
	configure(atom_rules(price_tag = 25, description_fluff = "NanoTrasen makes this wine, which is generally regarded as better used for cooking than actually drinking. Morpheus specifically names Doublebeard in their recipe for Twobread."))
	configure(item_handling(center_x = 16, center_y = 4))
	configure(reagents(add = list(REAGENT_ID_REDWINE = 100)))

/obj/item/reagent_containers/food/drinks/bottle/whitewine
	name = "Doublebeard Bearded Special White"
	desc = "Cooking wine pretending to be drinkable."
	icon_state = "whitewinebottle"

CAPABILITIES(/obj/item/reagent_containers/food/drinks/bottle/whitewine)
	configure(item_handling(center_x = 16, center_y = 4))
	configure(reagents(add = list(REAGENT_ID_WHITEWINE = 100)))

/obj/item/reagent_containers/food/drinks/bottle/carnoth //anagram of 'ntcahors' where the bottle sprite originated from
	name = "NanoTrasen Carnoth Red"
	desc = "A NanoTrasen branded wine given to high ranking staff as gifts. Made special on the agricultural planet Carnoth."
	icon_state = "carnoth"

CAPABILITIES(/obj/item/reagent_containers/food/drinks/bottle/carnoth)
	configure(item_handling(center_x = 16, center_y = 4))
	configure(reagents(add = list(REAGENT_ID_CARNOTH = 100)))

/obj/item/reagent_containers/food/drinks/bottle/pwine
	name = "Warlock's Velvet"
	desc = "What a delightful packaging for a surely high quality wine! The vintage must be amazing!"
	icon_state = "pwinebottle"

CAPABILITIES(/obj/item/reagent_containers/food/drinks/bottle/pwine)
	configure(atom_rules(price_tag = 25, description_fluff = "You've never heard of this before, but it looks vaguely Gilthari, so it's probably good, right?"))
	configure(item_handling(center_x = 16, center_y = 4))
	configure(reagents(add = list(REAGENT_ID_PWINE = 100)))

/obj/item/reagent_containers/food/drinks/bottle/champagne
	name = "Gilthari Luxury Champagne"
	desc = "For those special occassions."
	icon_state = "champagne"

CAPABILITIES(/obj/item/reagent_containers/food/drinks/bottle/champagne)
	configure(item_handling(center_x = 16, center_y = 3))
	configure(reagents(add = list(REAGENT_ID_CHAMPAGNE = 100)))

/obj/item/reagent_containers/food/drinks/bottle/sake
	name = "Mono-No-Aware Luxury Sake"
	desc = "Dry alcohol made from rice, a favorite of businessmen."
	icon_state = "sakebottle"

CAPABILITIES(/obj/item/reagent_containers/food/drinks/bottle/sake)
	configure(atom_rules(price_tag = 25, description_fluff = "An export from New Kyoto, Mono-no-Aware promises to show to the drinker the beautiful transience of all life. Mostly it just tastes like dry booze."))
	configure(item_handling(center_x = 16, center_y = 3))
	configure(reagents(add = list(REAGENT_ID_SAKE = 100)))

//////////////////////////JUICES AND STUFF///////////////////////

/obj/item/reagent_containers/food/drinks/bottle/cola
	name = "\improper two-liter Space Cola"
	desc = "Cola. In space. Contains caffeine."
	icon_state = "colabottle"

CAPABILITIES(/obj/item/reagent_containers/food/drinks/bottle/cola)
	configure(atom_rules(price_tag = 6))
	configure(item_handling(center_x = 16, center_y = 6))
	configure(reagents(add = list(REAGENT_ID_COLA = 100)))

/obj/item/reagent_containers/food/drinks/bottle/decaf_cola
	name = "\improper two-liter Space Cola Free"
	desc = "Cola. In space. Caffeine free."
	icon_state = "decafcolabottle"

CAPABILITIES(/obj/item/reagent_containers/food/drinks/bottle/decaf_cola)
	configure(item_handling(center_x = 16, center_y = 6))
	configure(reagents(add = list(REAGENT_ID_DECAFCOLA = 100)))

/obj/item/reagent_containers/food/drinks/bottle/space_up
	name = "\improper two-liter Space-Up"
	desc = "Tastes like a hull breach in your mouth."
	icon_state = "space-up_bottle"

CAPABILITIES(/obj/item/reagent_containers/food/drinks/bottle/space_up)
	configure(atom_rules(price_tag = 6))
	configure(item_handling(center_x = 16, center_y = 6))
	configure(reagents(add = list(REAGENT_ID_SPACEUP = 100)))

/obj/item/reagent_containers/food/drinks/bottle/space_mountain_wind
	name = "\improper two-liter Space Mountain Wind"
	desc = "Blows right through you like a space wind. Contains caffeine."
	icon_state = "space_mountain_wind_bottle"

CAPABILITIES(/obj/item/reagent_containers/food/drinks/bottle/space_mountain_wind)
	configure(atom_rules(price_tag = 6))
	configure(item_handling(center_x = 16, center_y = 6))
	configure(reagents(add = list(REAGENT_ID_SPACEMOUNTAINWIND = 100)))

/obj/item/reagent_containers/food/drinks/bottle/dr_gibb
	name = "\improper two-liter Dr. Gibb"
	desc = "A delicious mixture of 42 different flavors. Contains caffeine."
	icon_state = "dr_gibb_bottle"

CAPABILITIES(/obj/item/reagent_containers/food/drinks/bottle/dr_gibb)
	configure(item_handling(center_x = 16, center_y = 6))
	configure(reagents(add = list(REAGENT_ID_DRGIBB = 100)))

/obj/item/reagent_containers/food/drinks/bottle/orangejuice
	name = "Orange Juice"
	desc = "Full of vitamins and deliciousness!"
	icon_state = "orangejuice"
	item_state = "carton"
	isGlass = 0

CAPABILITIES(/obj/item/reagent_containers/food/drinks/bottle/orangejuice)
	configure(atom_rules(price_tag = 6))
	configure(item_handling(center_x = 16, center_y = 7))
	configure(reagents(add = list(REAGENT_ID_ORANGEJUICE = 100)))

/obj/item/reagent_containers/food/drinks/bottle/applejuice
	name = REAGENT_APPLEJUICE
	desc = "Squeezed, pressed and ground to perfection!"
	icon_state = "applejuice"
	item_state = "carton"
	isGlass = 0

CAPABILITIES(/obj/item/reagent_containers/food/drinks/bottle/applejuice)
	configure(atom_rules(price_tag = 6))
	configure(item_handling(center_x = 16, center_y = 7))
	configure(reagents(add = list(REAGENT_ID_APPLEJUICE = 100)))

/obj/item/reagent_containers/food/drinks/bottle/milk
	name = "Large Milk Carton"
	desc = "It's milk. This carton's large enough to serve your biggest milk drinkers."
	icon_state = "milk"
	item_state = "carton"
	isGlass = 0

CAPABILITIES(/obj/item/reagent_containers/food/drinks/bottle/milk)
	configure(item_handling(center_x = 16, center_y = 9))
	configure(reagents(add = list(REAGENT_ID_MILK = 100)))

/obj/item/reagent_containers/food/drinks/bottle/cream
	name = "Milk Cream"
	desc = "It's cream. Made from milk. What else did you think you'd find in there?"
	icon_state = "cream"
	item_state = "carton"
	isGlass = 0

CAPABILITIES(/obj/item/reagent_containers/food/drinks/bottle/cream)
	configure(atom_rules(price_tag = 6))
	configure(item_handling(center_x = 16, center_y = 8))
	configure(reagents(add = list(REAGENT_ID_CREAM = 100)))

/obj/item/reagent_containers/food/drinks/bottle/tomatojuice
	name = REAGENT_TOMATOJUICE
	desc = "Well, at least it LOOKS like tomato juice. You can't tell with all that redness."
	icon_state = "tomatojuice"
	item_state = "carton"
	isGlass = 0

CAPABILITIES(/obj/item/reagent_containers/food/drinks/bottle/tomatojuice)
	configure(atom_rules(price_tag = 6, description_fluff = "Morpheus used to sell 'Tomato Juice' that was actually synthetic blood in a carton, until they got sued for damages."))
	configure(item_handling(center_x = 16, center_y = 8))
	configure(reagents(add = list(REAGENT_ID_TOMATOJUICE = 100)))

/obj/item/reagent_containers/food/drinks/bottle/limejuice
	name = REAGENT_LIMEJUICE
	desc = "Sweet-sour goodness."
	icon_state = "limejuice"
	item_state = "carton"
	isGlass = 0

CAPABILITIES(/obj/item/reagent_containers/food/drinks/bottle/limejuice)
	configure(atom_rules(price_tag = 6))
	configure(item_handling(center_x = 16, center_y = 8))
	configure(reagents(add = list(REAGENT_ID_LIMEJUICE = 100)))

/obj/item/reagent_containers/food/drinks/bottle/lemonjuice
	name = REAGENT_LEMONJUICE
	desc = "Sweet-sour goodness. Minus the sweet."
	icon_state = "lemonjuice"
	item_state = "carton"
	isGlass = 0

CAPABILITIES(/obj/item/reagent_containers/food/drinks/bottle/lemonjuice)
	configure(item_handling(center_x = 16, center_y = 8))
	configure(reagents(add = list(REAGENT_ID_LEMONJUICE = 100)))

/obj/item/reagent_containers/food/drinks/bottle/grenadine
	name = "Briar Rose Grenadine Syrup"
	desc = "Sweet and tangy, a bar syrup used to add color or flavor to drinks."
	icon_state = "grenadinebottle"

CAPABILITIES(/obj/item/reagent_containers/food/drinks/bottle/grenadine)
	configure(atom_rules(price_tag = 15))
	configure(item_handling(center_x = 16, center_y = 6))
	configure(reagents(add = list(REAGENT_ID_GRENADINE = 100)))

/obj/item/reagent_containers/food/drinks/bottle/grapejuice
	name = "Special Blend Grapejuice"
	desc = "A delicious blend of various grape species in one succulent blend."
	icon_state = "grapejuicebottle"

CAPABILITIES(/obj/item/reagent_containers/food/drinks/bottle/grapejuice)
	configure(item_handling(center_x = 16, center_y = 3))
	configure(reagents(add = list(REAGENT_ID_GRAPEJUICE = 100)))

//////////////////////////SMALL BOTTLES///////////////////////

/obj/item/reagent_containers/food/drinks/bottle/small
	volume = 50
	smash_duration = 1
	open_at_start = FALSE //starts closed
	rag_underlay = "rag_small"

/obj/item/reagent_containers/food/drinks/bottle/small/beer
	name = "Spacer beer"
	desc = "A remarkably unremarkable pale lager. Barley malt, hops and yeast."
	icon_state = "beer"

CAPABILITIES(/obj/item/reagent_containers/food/drinks/bottle/small/beer)
	configure(atom_rules(price_tag = 3, description_fluff = "Getting synthesized booze to taste decent is always a challenge, but Space Beer is a resounding success. As the most popular drink in human space, it'd have to be."))
	configure(item_handling(center_x = 16, center_y = 12))
	configure(reagents(add = list(REAGENT_ID_BEER = 50)))

/obj/item/reagent_containers/food/drinks/bottle/small/beer/silverdragon
	name = "Silver Dragon pilsner"
	desc = "An earthy pale lager produced exclusively on Nisp, best served cold."
	icon_state = "beer2"

CAPABILITIES(/obj/item/reagent_containers/food/drinks/bottle/small/beer/silverdragon)
	configure(atom_rules(description_fluff = "Brewed using locally grown hops, with hints of local flora, Silver Dragon has a reputation as the beer of the frontier hunter - and those trying to look just as tough."))

/obj/item/reagent_containers/food/drinks/bottle/small/beer/meteor
	name = "Meteor beer"
	desc = "A strong, premium beer with a hint of maize."
	icon_state = "beerprem"

CAPABILITIES(/obj/item/reagent_containers/food/drinks/bottle/small/beer/meteor)
	configure(atom_rules(description_fluff = "Sold across human space, Meteor beer has won more awards than any single variety in history. It should be noted that Meteor's parent company Gilthari Exports, owns most alcohol awards agencies."))

/obj/item/reagent_containers/food/drinks/bottle/small/litebeer
	name = "Lite-Speed Lite beer"
	desc = "A reduced-alcohol, reduced-calorie beer for the drunk on a diet."
	icon_state = "beerlite"

CAPABILITIES(/obj/item/reagent_containers/food/drinks/bottle/small/litebeer)
	configure(atom_rules(description_fluff = "Lite-Speed is Spacer Beer's light brand, and despite being widely considered inferior in every regard, it's still pretty cheap. The lower alcohol content also appeals to some Skrell, for whom full-strength beer is too strong."))
	configure(reagents(add = list(REAGENT_ID_LITEBEER = 50)))

/obj/item/reagent_containers/food/drinks/bottle/small/cider
	name = "Crisp's Cider"
	desc = "Fermented apples never tasted this good."
	icon_state = "cider"

CAPABILITIES(/obj/item/reagent_containers/food/drinks/bottle/small/cider)
	configure(item_handling(center_x = 16, center_y = 12))
	configure(reagents(add = list(REAGENT_ID_CIDER = 50)))

/obj/item/reagent_containers/food/drinks/bottle/small/ale
	name = "\improper Magm-Ale"
	desc = "A true dorf's drink of choice."
	icon_state = "alebottle"
	item_state = "beer"

CAPABILITIES(/obj/item/reagent_containers/food/drinks/bottle/small/ale)
	configure(atom_rules(price_tag = 3, description_fluff = "A product of Titan and enjoyed widely among the hydrocarbon workers of the oil moon. Often described as 'Beer, but better.'"))
	configure(item_handling(center_x = 16, center_y = 10))
	configure(reagents(add = list(REAGENT_ID_ALE = 50)))

/obj/item/reagent_containers/food/drinks/bottle/small/ale/hushedwhisper
	name = "Hushed Whisper IPA"
	desc = "A popular Sivian pale ale named for an infamous space pirate."
	icon_state = "alebottle2"

CAPABILITIES(/obj/item/reagent_containers/food/drinks/bottle/small/ale/hushedwhisper)
	configure(atom_rules(description_fluff = "Named for one of history's most infamous pirates, Qar’raqel, who ruled over Natuna before suffering a mysterious fate. This ale is brewed on Sif by a small company... Owned by Centauri Provisions."))
	configure(reagents(add = list(REAGENT_ID_ALE = 50)))

//////////////////////////SMALL BOTTLED SODA///////////////////////

/obj/item/reagent_containers/food/drinks/bottle/small/cola
	name = REAGENT_COLA
	desc = "Cola. In space."
	icon_state = "colabottle2"

CAPABILITIES(/obj/item/reagent_containers/food/drinks/bottle/small/cola)
	configure(item_handling(center_x = 16, center_y = 6))
	configure(reagents(add = list(REAGENT_ID_COLA = 50)))

/obj/item/reagent_containers/food/drinks/bottle/small/space_up
	name = REAGENT_SPACEUP
	desc = "Tastes like a hull breach in your mouth."
	icon_state = "space-up_bottle2"

CAPABILITIES(/obj/item/reagent_containers/food/drinks/bottle/small/space_up)
	configure(item_handling(center_x = 16, center_y = 6))
	configure(reagents(add = list(REAGENT_ID_SPACEUP = 50)))

/obj/item/reagent_containers/food/drinks/bottle/small/space_mountain_wind
	name = "Space Mountain Wind"
	desc = "Blows right through you like a space wind."
	icon_state = "space_mountain_wind_bottle2"

CAPABILITIES(/obj/item/reagent_containers/food/drinks/bottle/small/space_mountain_wind)
	configure(item_handling(center_x = 16, center_y = 6))
	configure(reagents(add = list(REAGENT_ID_SPACEMOUNTAINWIND = 50)))

/obj/item/reagent_containers/food/drinks/bottle/small/dr_gibb
	name = REAGENT_DRGIBB
	desc = "A delicious mixture of 42 different flavors."
	icon_state = "dr_gibb_bottle2"

CAPABILITIES(/obj/item/reagent_containers/food/drinks/bottle/small/dr_gibb)
	configure(item_handling(center_x = 16, center_y = 6))
	configure(reagents(add = list(REAGENT_ID_DRGIBB = 50)))

/obj/item/reagent_containers/food/drinks/bottle/snaps
	name = REAGENT_SNAPS
	desc = "This could go well with lunch."
	icon = 'icons/obj/drinks.dmi'
	icon_state = "snapsbottle"

CAPABILITIES(/obj/item/reagent_containers/food/drinks/bottle/snaps)
	configure(atom_rules(description_fluff = "Its a wonder how such an ancient and obscure drink from Earth made it all the way out here."))
	configure(item_handling(center_x = 17, center_y = 3))
	configure(reagents(add = list(REAGENT_ID_SNAPS = 100)))

/obj/item/reagent_containers/food/drinks/bottle/proc/finish_spin(spin_rotation) as null
	STATE_SET(src, movable_misc, icon_rotation, spin_rotation)
	update_transform()

