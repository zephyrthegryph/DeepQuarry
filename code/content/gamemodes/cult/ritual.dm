//This file was auto-corrected by findeclaration.exe on 25.5.2012 20:42:32

GLOBAL_LIST_EMPTY(cultwords) //: list(text = text)
GLOBAL_VAR_INIT(runedec, 0) //: num|null
GLOBAL_LIST_INIT(engwords, list("travel", "blood", "join", "hell", "destroy", "technology", "self", "see", "other", "hide")) //: list(text)
GLOBAL_LIST_INIT(rnwords, list("ire","ego","nahlizet","certum","veri","jatkaa","mgar","balaq", "karazet", "geeri")) //: list(text)

ADMIN_VERB(check_words, R_ADMIN|R_EVENT, "Check Rune Words", "Check the rune-word meaning.", ADMIN_CATEGORY_SECRETS) // -- Urist
	if(!GLOB.cultwords["travel"])
		runerandom()
	for (var/word, rune in GLOB.engwords)
		to_chat(user, "[rune] is [word]")

/proc/runerandom() as null //randomizes word meaning
	var/list/runewords /*: list(text) */ = GLOB.rnwords.Copy() // GLOB.rnwords stays the full set; the words are handed out from a copy
	for (var/word in GLOB.engwords)
		GLOB.cultwords[word] = pick(runewords)
		runewords -= GLOB.cultwords[word]

/obj/effect/rune
	desc = "A strange collection of symbols drawn in blood."
	anchored = TRUE
	icon = 'icons/obj/rune.dmi'
	icon_state = "1"
	var/visibility = 0 as num
	layer = TURF_LAYER

	var/word1 //: text|null
	var/word2 //: text|null
	var/word3 //: text|null
	var/image/blood_image
	var/list/converting //: list(/mob|/datum/mind)

// Places these combos are mentioned: this file - twice in the rune code, once in imbued tome, once in tome's HTML runes.dm - in the imbue rune code. If you change a combination - dont forget to change it everywhere.

// travel self [word] - Teleport to random [rune with word destination matching]
// travel other [word] - Portal to rune with word destination matching - kinda doesnt work. At least the icon. No idea why.
// see blood Hell - Create a new tome
// join blood self - Incorporate person over the rune into the group
// Hell join self - Summon TERROR
// destroy see technology - EMP rune
// travel blood self - Drain blood
// see Hell join - See invisible
// blood join Hell - Raise dead

// hide see blood - Hide nearby runes
// blood see hide - Reveal nearby runes  - The point of this rune is that its reversed obscure rune. So you always know the words to reveal the rune once oyu have obscured it.

// Hell travel self - Leave your body and ghost around
// blood see travel - Manifest a ghost into a mortal body
// Hell tech join - Imbue a rune into a talisman
// Hell blood join - Sacrifice rune
// destroy travel self - Wall rune
// join other self - Summon cultist rune
// travel technology other - Freeing rune    //    other blood travel was freedom join other

// hide other see - Deafening rune     //     was destroy see hear
// destroy see other - Blinding rune
// destroy see blood - BLOOD BOIL

// self other technology - Communication rune  //was other hear blood
// join hide technology - stun rune. Rune color: bright pink.
REGISTRY_MEMBERSHIP(/obj/effect/rune, REGISTRY_RUNES)

/obj/effect/rune/proc/make_blood_image() as null
	blood_image = image(loc = src)
	blood_image.override = 1


// the rune's blood image comes off every AI client that was shown it.
/obj/effect/rune/lifecycle_prerelease()
	..()
	for(var/mob/living/silicon/ai/our_ai in REGISTRY_MEMBERS(REGISTRY_PLAYERS))
		if(our_ai.client)
			client_images_remove(our_ai.client, blood_image)

/obj/effect/rune/examine(mob/user)
	. = ..()
	if(iscultist(user))
		. += "This spell circle reads: <i>[word1] [word2] [word3]</i>."

CAPABILITIES(/obj/effect/rune)
	configure(movable_motion(unacidable = TRUE))
	setup(PROC_REF(make_blood_image))
	after_init(0, then(PROC_REF(show_to_ais))) // the AIs see the blood image once Initialize() returns (relations proposal D11)
	ref_one(nameof(manifest_user))
	ref_one(nameof(manifest_dummy))
	op("erase_rune", item(/obj/item/book/tome), label("Erase rune"), then(PROC_REF(interaction_erase_rune)))
	op("nullrod_rune", item(/obj/item/nullrod), label("Disrupt rune"), then(PROC_REF(interaction_nullrod_rune)))
	op("invoke_rune", hand(), label("Invoke"), then(PROC_REF(interaction_invoke_rune)))
	every(3 SECONDS, then(PROC_REF(manifest_tick)), when = nameof(manifesting))
	ref_many(nameof(converting))

/// Old attackby: a cultist's tome undoes the rune.
/obj/effect/rune/proc/interaction_erase_rune(datum/act/op/A) as num
	var/mob/user = A.actor
	if(!iscultist(user))
		return OP_PASS
	to_chat(user, "You retrace your steps, carefully undoing the lines of the rune.")
	consume(src, user)
	return OP_PASS

/// Old attackby: a null rod disrupts the rune.
/obj/effect/rune/proc/interaction_nullrod_rune(datum/act/op/A) as num
	var/mob/user = A.actor
	to_chat(user, span_notice("You disrupt the vile magic with the deadening field of the null rod!"))
	consume(src, user)
	return OP_PASS

/// Old attack_hand, as an op: speak the rune's words. The touch is used up whatever the rune does.
/obj/effect/rune/proc/interaction_invoke_rune(datum/act/op/A) as num
	var/mob/living/user = A.actor
	invoke_rune_words(user)
	return OP_OK

/// Speaks the rune's words.
/obj/effect/rune/proc/invoke_rune_words(mob/living/user) as num
	. = TRUE
	if(!iscultist(user))
		to_chat(user, "You can't mouth the arcane scratchings without fumbling over them.")
		return
	if(user.is_muzzled())
		to_chat(user, "You are unable to speak the words of the rune.")
		return
	if(!word1 || !word2 || !word3 || prob(user.injury_load(INJURY_CATEGORY_NEURAL)))
		return fizzle(user)
	if(word1 == GLOB.cultwords["travel"] && word2 == GLOB.cultwords["self"])
		return teleport(src.word3, user)
	if(word1 == GLOB.cultwords["see"] && word2 == GLOB.cultwords["blood"] && word3 == GLOB.cultwords["hell"])
		return tomesummon(user)
	if(word1 == GLOB.cultwords["hell"] && word2 == GLOB.cultwords["destroy"] && word3 == GLOB.cultwords["other"])
		return armor(user)
	if(word1 == GLOB.cultwords["join"] && word2 == GLOB.cultwords["blood"] && word3 == GLOB.cultwords["self"])
		return convert(user)
	if(word1 == GLOB.cultwords["hell"] && word2 == GLOB.cultwords["join"] && word3 == GLOB.cultwords["self"])
		return tearreality(user)
	if(word1 == GLOB.cultwords["destroy"] && word2 == GLOB.cultwords["see"] && word3 == GLOB.cultwords["technology"])
		return emp(src.loc,5,user)
	if(word1 == GLOB.cultwords["travel"] && word2 == GLOB.cultwords["blood"] && word3 == GLOB.cultwords["self"])
		return drain(user)
	if(word1 == GLOB.cultwords["see"] && word2 == GLOB.cultwords["hell"] && word3 == GLOB.cultwords["join"])
		return seer(user)
	if(word1 == GLOB.cultwords["blood"] && word2 == GLOB.cultwords["join"] && word3 == GLOB.cultwords["hell"])
		return raise(user)
	if(word1 == GLOB.cultwords["hide"] && word2 == GLOB.cultwords["see"] && word3 == GLOB.cultwords["blood"])
		return obscure(4, user)
	if(word1 == GLOB.cultwords["hell"] && word2 == GLOB.cultwords["travel"] && word3 == GLOB.cultwords["self"])
		return ajourney(user)
	if(word1 == GLOB.cultwords["blood"] && word2 == GLOB.cultwords["see"] && word3 == GLOB.cultwords["travel"])
		return manifest(user)
	if(word1 == GLOB.cultwords["hell"] && word2 == GLOB.cultwords["technology"] && word3 == GLOB.cultwords["join"])
		return talisman(user)
	if(word1 == GLOB.cultwords["hell"] && word2 == GLOB.cultwords["blood"] && word3 == GLOB.cultwords["join"])
		return sacrifice(user)
	if(word1 == GLOB.cultwords["blood"] && word2 == GLOB.cultwords["see"] && word3 == GLOB.cultwords["hide"])
		return revealrunes(src, user)
	if(word1 == GLOB.cultwords["destroy"] && word2 == GLOB.cultwords["travel"] && word3 == GLOB.cultwords["self"])
		return wall(user)
	if(word1 == GLOB.cultwords["travel"] && word2 == GLOB.cultwords["technology"] && word3 == GLOB.cultwords["other"])
		return freedom(user)
	if(word1 == GLOB.cultwords["join"] && word2 == GLOB.cultwords["other"] && word3 == GLOB.cultwords["self"])
		return cultsummon(user)
	if(word1 == GLOB.cultwords["hide"] && word2 == GLOB.cultwords["other"] && word3 == GLOB.cultwords["see"])
		return deafen(user)
	if(word1 == GLOB.cultwords["destroy"] && word2 == GLOB.cultwords["see"] && word3 == GLOB.cultwords["other"])
		return blind(user)
	if(word1 == GLOB.cultwords["destroy"] && word2 == GLOB.cultwords["see"] && word3 == GLOB.cultwords["blood"])
		return bloodboil(user)
	if(word1 == GLOB.cultwords["self"] && word2 == GLOB.cultwords["other"] && word3 == GLOB.cultwords["technology"])
		return communicate(user)
	if(word1 == GLOB.cultwords["travel"] && word2 == GLOB.cultwords["other"])
		return itemport(src.word3, user)
	if(word1 == GLOB.cultwords["join"] && word2 == GLOB.cultwords["hide"] && word3 == GLOB.cultwords["technology"])
		return runestun(null, user)
	else
		return fizzle(user)

/obj/effect/rune/proc/fizzle(mob/living/user) as null
	if(istype(src,/obj/effect/rune))
		user.say(pick("Hakkrutju gopoenjim.", "Nherasai pivroiashan.", "Firjji prhiv mazenhor.", "Tanah eh wakantahe.", "Obliyae na oraie.", "Miyf hon vnor'c.", "Wakabai hij fen juswix."))
	else
		user.whisper(pick("Hakkrutju gopoenjim.", "Nherasai pivroiashan.", "Firjji prhiv mazenhor.", "Tanah eh wakantahe.", "Obliyae na oraie.", "Miyf hon vnor'c.", "Wakabai hij fen juswix."))
	for (var/mob/V in exterior_viewers(src))
		V.show_message(span_warning("The markings pulse with a small burst of light, then fall dark."), 3, span_warning("You hear a faint fizzle."), 2)
	return

/obj/effect/rune/proc/check_icon() as null
	set_icon(get_uristrune_cult(word1, word2, word3))

/obj/item/book/tome
	name = "arcane tome"
	icon = 'icons/obj/weapons.dmi'
	item_icons = list(
		icon_l_hand = 'icons/mob/items/lefthand_books.dmi',
		icon_r_hand = 'icons/mob/items/righthand_books.dmi',
		)
	icon_state ="tome"
	item_state = "tome"
	w_class = ITEMSIZE_SMALL
	unique = 1
	var/tomedat = "" as text
	var/list/words //: list(text = text)
	occult_tier = 1

	tomedat = {"<html>
				<head>
				<style>
				h1 {font-size: 25px; margin: 15px 0px 5px;}
				h2 {font-size: 20px; margin: 15px 0px 5px;}
				li {margin: 2px 0px 2px 15px;}
				ul {list-style: none; margin: 5px; padding: 0px;}
				ol {margin: 5px; padding: 0px 15px;}
				</style>
				</head>
				<body>
				<h1>The scriptures of Nar-Sie, The One Who Sees, The Geometer of Blood.</h1>

				<i>The book is written in an unknown dialect, there are lots of pictures of various complex geometric shapes. You find some notes in english that give you basic understanding of the many runes written in the book. The notes give you an understanding what the words for the runes should be. However, you do not know how to write all these words in this dialect.</i><br>
				<i>Below is the summary of the runes.</i> <br>

				<h2>Contents</h2>
				<p>
				<b>Teleport self: </b>Travel Self (word)<br>
				<b>Teleport other: </b>Travel Other (word)<br>
				<b>Summon new tome: </b>See Blood Hell<br>
				<b>Convert a person: </b>Join Blood Self<br>
				<b>Summon Nar-Sie: </b>Hell Join Self<br>
				<b>Disable technology: </b>Destroy See Technology<br>
				<b>Drain blood: </b>Travel Blood Self<br>
				<b>Raise dead: </b>Blood Join Hell<br>
				<b>Hide runes: </b>Hide See Blood<br>
				<b>Reveal hidden runes: </b>Blood See Hide<br>
				<b>Leave your body: </b>Hell travel self<br>
				<b>Ghost Manifest: </b>Blood See Travel<br>
				<b>Imbue a talisman: </b>Hell Technology Join<br>
				<b>Sacrifice: </b>Hell Blood Join<br>
				<b>Create a wall: </b>Destroy Travel Self<br>
				<b>Summon cultist: </b>Join Other Self<br>
				<b>Free a cultist: </b>Travel technology other<br>
				<b>Deafen: </b>Hide Other See<br>
				<b>Blind: </b>Destroy See Other<br>
				<b>Blood Boil: </b>Destroy See Blood<br>
				<b>Communicate: </b>Self Other Technology<br>
				<b>Stun: </b>Join Hide Technology<br>
				<b>Summon Cultist Armor: </b>Hell Destroy Other<br>
				<b>See Invisible: </b>See Hell Join<br>
				</p>
				<h2>Rune Descriptions</h2>
				<h3>Teleport self</h3>
				Teleport rune is a special rune, as it only needs two words, with the third word being destination. Basically, when you have two runes with the same destination, invoking one will teleport you to the other one. If there are more than 2 runes, you will be teleported to a random one. Runes with different third words will create separate networks. You can imbue this rune into a talisman, giving you a great escape mechanism.<br>
				<h3>Teleport other</h3>
				Teleport other allows for teleportation for any movable object to another rune with the same third word. You need 3 cultists chanting the invocation for this rune to work.<br>
				<h3>Summon new tome</h3>
				Invoking this rune summons a new arcane tome.
				<h3>Convert a person</h3>
				This rune opens target's mind to the realm of Nar-Sie, which usually results in this person joining the cult. However, some people (mostly the ones who possess high authority) have strong enough will to stay true to their old ideals. <br>
				<h3>Summon Nar-Sie</h3>
				The ultimate rune. It summons the Avatar of Nar-Sie himself, tearing a huge hole in reality and consuming everything around it. Summoning it is the final goal of any cult.<br>
				<h3>Disable Technology</h3>
				Invoking this rune creates a strong electromagnetic pulse in a small radius, making it basically analogic to an EMP grenade. You can imbue this rune into a talisman, making it a decent defensive item.<br>
				<h3>Drain Blood</h3>
				This rune instantly heals you of some brute damage at the expense of a person placed on top of the rune. Whenever you invoke a drain rune, ALL drain runes on the station are activated, draining blood from anyone located on top of those runes. This includes yourself, though the blood you drain from yourself just comes back to you. This might help you identify this rune when studying words. One drain gives up to 25HP per each victim, but you can repeat it if you need more. Draining only works on living people, so you might need to recharge your "Battery" once its empty. Drinking too much blood at once might cause blood hunger.<br>
				<h3>Raise Dead</h3>
				This rune allows for the resurrection of any dead person. You will need a dead human body and a living human sacrifice. Make 2 raise dead runes. Put a living, awake human on top of one, and a dead body on the other one. When you invoke the rune, the life force of the living human will be transferred into the dead body, allowing a ghost standing on top of the dead body to enter it, instantly and fully healing it. Use other runes to ensure there is a ghost ready to be resurrected.<br>
				<h3>Hide runes</h3>
				This rune makes all nearby runes completely invisible. They are still there and will work if activated somehow, but you cannot invoke them directly if you do not see them.<br>
				<h3>Reveal runes</h3>
				This rune is made to reverse the process of hiding a rune. It reveals all hidden runes in a rather large area around it.
				<h3>Leave your body</h3>
				This rune gently rips your soul out of your body, leaving it intact. You can observe the surroundings as a ghost as well as communicate with other ghosts. Your body takes damage while you are there, so ensure your journey is not too long, or you might never come back.<br>
				<h3>Manifest a ghost</h3>
				Unlike the Raise Dead rune, this rune does not require any special preparations or vessels. Instead of using full lifeforce of a sacrifice, it will drain YOUR lifeforce. Stand on the rune and invoke it. If there's a ghost standing over the rune, it will materialise, and will live as long as you don't move off the rune or die. You can put a paper with a name on the rune to make the new body look like that person.<br>
				<h3>Imbue a talisman</h3>
				This rune allows you to imbue the magic of some runes into paper talismans. Create an imbue rune, then an appropriate rune beside it. Put an empty piece of paper on the imbue rune and invoke it. You will now have a one-use talisman with the power of the target rune. Using a talisman drains some health, so be careful with it. You can imbue a talisman with power of the following runes: summon tome, reveal, conceal, teleport, tisable technology, communicate, deafen, blind and stun.<br>
				<h3>Sacrifice</h3>
				Sacrifice rune allows you to sacrifice a living thing or a body to the Geometer of Blood. Monkeys and dead humans are the most basic sacrifices, they might or might not be enough to gain His favor. A living human is what a real sacrifice should be, however, you will need 3 people chanting the invocation to sacrifice a living person.
				<h3>Create a wall</h3>
				Invoking this rune solidifies the air above it, creating an an invisible wall. To remove the wall, simply invoke the rune again.
				<h3>Summon cultist</h3>
				This rune allows you to summon a fellow cultist to your location. The target cultist must be unhandcuffed ant not buckled to anything. You also need to have 3 people chanting at the rune to succesfully invoke it. Invoking it takes heavy strain on the bodies of all chanting cultists.<br>
				<h3>Free a cultist</h3>
				This rune unhandcuffs and unbuckles any cultist of your choice, no matter where he is. You need to have 3 people invoking the rune for it to work. Invoking it takes heavy strain on the bodies of all chanting cultists.<br>
				<h3>Deafen</h3>
				This rune temporarily deafens all non-cultists around you.<br>
				<h3>Blind</h3>
				This rune temporarily blinds all non-cultists around you. Very robust. Use together with the deafen rune to leave your enemies completely helpless.<br>
				<h3>Blood boil</h3>
				This rune boils the blood all non-cultists in visible range. The damage is enough to instantly critically hurt any person. You need 3 cultists invoking the rune for it to work. This rune is unreliable and may cause unpredicted effect when invoked. It also drains significant amount of your health when succesfully invoked.<br>
				<h3>Communicate</h3>
				Invoking this rune allows you to relay a message to all cultists on the station and nearby space objects.
				<h3>Stun</h3>
				Unlike other runes, this ons is supposed to be used in talisman form. When invoked directly, it simply releases some dark energy, briefly stunning everyone around. When imbued into a talisman, you can force all of its energy into one person, stunning him so hard he cant even speak. However, effect wears off rather fast.<br>
				<h3>Equip Armor</h3>
				When this rune is invoked, either from a rune or a talisman, it will equip the user with the armor of the followers of Nar-Sie. To use this rune to its fullest extent, make sure you are not wearing any form of headgear, armor, gloves or shoes, and make sure you are not holding anything in your hands.<br>
				<h3>See Invisible</h3>
				When invoked when standing on it, this rune allows the user to see the the world beyond as long as he does not move.<br>
				</body>
				</html>
				"}

/obj/item/book/tome/proc/learn_cultwords() as null
	if(!GLOB.cultwords["travel"])
		runerandom()
	for(var/V in GLOB.cultwords)
		words[GLOB.cultwords[V]] = V

/obj/item/book/tome/attack(mob/living/M, mob/living/user, target_zone as text, attack_modifier as num)
	add_attack_logs(user,M,"Hit with [name]")

	if(isobserver(M))
		var/mob/observer/dead/D = M
		D.manifest(user)
		return ITEM_INTERACT_SUCCESS
	if(!istype(M))
		return ITEM_INTERACT_FAILURE
	if(!iscultist(user))
		return ..()
	if(iscultist(M))
		return ITEM_INTERACT_FAILURE
	M.injure(INJURY_BURN, rand(5, 20), source = src) //really lucky - 5 hits for a crit
	for(var/mob/O in exterior_viewers(M, null))
		O.show_message(span_warning("\The [user] beats \the [M] with \the [src]!"), 1)
	to_chat(M, span_danger("You feel searing heat inside!"), type = MESSAGE_TYPE_WARNING)
	return ITEM_INTERACT_SUCCESS


CAPABILITIES(/obj/item/book/tome)
	per_type(nameof(words), PROC_REF(build_words), copy_on_write = TRUE)
	configure(movable_motion(throw_range = 5, throw_speed = 1))
	setup(PROC_REF(learn_cultwords))
	op("tome", in_hand(), label("Read"),
		asks(/datum/prompt/choice, fields = list("title" = "Tome", "question" = "You open the tome", "buttons" = TRUE, "choices" = list("Read it", "Scribe a rune", "Cancel"), "ask_flags" = ASK_HELD | ASK_CAPABLE, "timeout" = 0), step = "menu", when_proc = PROC_REF(tome_menu_ready)),
		then(PROC_REF(interaction_tome)))
	// The five seconds of drawing a rune (begin_drawing).
	op("scribe", ai(), takes("english", "chosen_rune", "destination"), wait(5 SECONDS), then(PROC_REF(rune_drawn)))

/// The tome menu is asked only when the book can be opened at all (the same checks as tome_menu_refused, silently).
/obj/item/book/tome/proc/tome_menu_ready(datum/act/op/A) as num
	var/mob/living/user = A.actor
	return !(!user.canmove || user.stat || user.restrained() || occult_tier > 1 || !iscultist(user) || !istype(user.loc, /turf))

/// TRUE when the tome cannot open its menu for the user; with `speak` the user is told why.
/obj/item/book/tome/proc/tome_menu_refused(mob/living/user, speak as num) as num
	if(!user.canmove || user.stat || user.restrained())
		return TRUE
	if(occult_tier > 1) //This is a low tier book. If it's a higher tier, use ITS parent call instead of  continuing.
		return TRUE
	if(!GLOB.cultwords["travel"])
		runerandom()
	if(!iscultist(user))
		if(speak)
			to_chat(user, "The book seems full of illegible scribbles. Is this a joke?")
		return TRUE
	var/C = 0
	for(var/obj/effect/rune/N in REGISTRY_MEMBERS(REGISTRY_RUNES))
		C++
	if (!istype(user.loc,/turf))
		if(speak)
			to_chat(user, span_warning("You do not have enough space to write a proper rune."))
		return TRUE
	if (C>=26 + GLOB.runedec + length(antag_cult().current_antagonists)) //including the useless rune at the secret room, shouldn't count against the limit of 25 runes - Urist
		if(speak)
			tgui_alert_async(user, "The cloth of reality can't take that much of a strain. Remove some runes first!")
		return TRUE
	return FALSE

/// Old attack_self: the menu's answer.
/obj/item/book/tome/proc/interaction_tome(datum/act/op/A) as null
	var/mob/living/user = A.actor
	if(tome_menu_refused(user, TRUE))
		return
	var/datum/request/answer = A.answer
	if(!answer)
		return
	switch(answer.value)
		if("Read it")
			// structured TGUI AdminReport.
			admin_report_html(user, "Arcane Tome", "[tomedat]")
		if("Scribe a rune")
			tome_scribe(user)

/obj/item/book/tome/proc/tome_scribe(mob/living/user) as null
	if(user.get_active_hand() != src)
		return
	var/list/english /*: list(text = text) */ = list()
	for (var/entry in words)
		if (words[entry] != entry)
			english[words[entry]] = entry
	var/list/scribewords /*: list(text) */ = list("none")
	var/list/dictionary /*: list(text = list(text)) */ = GLOB.tome_rune_dictionary
	for (var/entry in dictionary)
		var/list/required /*: list(text) */ = dictionary[entry]
		if (length(english & required) == required.len)
			scribewords += entry
	open_request(src, /datum/prompt/choice/tome_rune, PROC_REF(rune_picked), answerer = user, subject = src, english = english, choices = scribewords)

/// Scribing a rune: pick the rune (and a destination word for teleports), cut a finger, draw for five seconds, and the rune appears. Every
/// answer re-checks that the tome is still in the cultist's hands and they can act.
/datum/prompt/choice/tome_rune
	question = "Choose a rune to scribe."
	timeout = 0
	ask_flags = ASK_HELD | ASK_CAPABLE
	/// English word -> the round's rune word, for the words this tome knows.
	var/list/english //: list(text)
	/// The rune a destination word is asked for.
	var/chosen_rune //: text|null

/// The words each rune needs.
GLOBAL_LIST_INIT(tome_rune_dictionary, list( //: list(text = list(text))
	"convert" = list("join","blood","self"),
	"wall" = list("destroy","travel","self"),
	"blood boil" = list("destroy","see","blood"),
	"blood drain" = list("travel","blood","self"),
	"raise dead" = list("blood","join","hell"),
	"summon narsie" = list("hell","join","self"),
	"communicate" = list("self","other","technology"),
	"emp" = list("destroy","see","technology"),
	"manifest" = list("blood","see","travel"),
	"summon tome" = list("see","blood","hell"),
	"see invisible" = list("see","hell","join"),
	"hide" = list("hide","see","blood"),
	"reveal" = list("blood","see","hide"),
	"astral journey" = list("hell","travel","self"),
	"imbue" = list("hell","technology","join"),
	"sacrifice" = list("hell","blood","join"),
	"summon cultist" = list("join","other","self"),
	"free cultist" = list("travel","technology","other"),
	"deafen" = list("hide","other","see"),
	"blind" = list("destroy","see","other"),
	"stun" = list("join","hide","technology"),
	"armor" = list("hell","destroy","other"),
	"teleport" = list("travel","self"),
	"teleport other" = list("travel","other")
))

/obj/item/book/tome/proc/rune_picked(datum/act/request/A) as null
	var/datum/prompt/choice/tome_rune/asked = A.answer
	if(!asked)
		return
	var/mob/living/user = asked.answerer
	var/chosen_rune = asked.value
	if (chosen_rune == "none")
		to_chat(user, span_notice("You decide against scribing a rune, perhaps you should take this time to study your notes."))
		return
	if(chosen_rune == "teleport" || chosen_rune == "teleport other")
		open_request(src, /datum/prompt/choice/tome_rune, PROC_REF(destination_picked), answerer = user, subject = src, english = asked.english, chosen_rune = chosen_rune, question = "Choose a destination word", choices = asked.english)
		return
	begin_drawing(user, asked.english, chosen_rune, null)

/obj/item/book/tome/proc/destination_picked(datum/act/request/A) as null
	var/datum/prompt/choice/tome_rune/asked = A.answer
	if(!asked)
		return
	begin_drawing(asked.answerer, asked.english, asked.chosen_rune, asked.value)

/obj/item/book/tome/proc/begin_drawing(mob/living/user, list/english, chosen_rune, destination) as null
	for (var/mob/V in exterior_viewers(src))
		V.show_message(span_danger("\The [user] slices open a finger and begins to chant and paint symbols on the floor."), 3, span_danger("You hear chanting."), 2, chat_type = MESSAGE_TYPE_INFO)
	to_chat(user, span_danger("You slice open one of your fingers and begin drawing a rune on the floor whilst chanting the ritual that binds your life essence with the dark arcane energies flowing through the surrounding world."), type = MESSAGE_TYPE_INFO)
	user.injure(INJURY_CUT, (rand(9)+1)/10, user.hand ? BP_L_HAND : BP_R_HAND, src) // 0.1 to 1.0 damage
	perform_op(user, src, "scribe", src, ORIGIN_AI, AUTH_AI | AUTH_PHYSICAL, with = list("english" = english, "chosen_rune" = chosen_rune, "destination" = destination))

/obj/item/book/tome/proc/rune_drawn(datum/act/op/T) as num
	var/mob/living/user = T.actor
	var/list/english = T.arg("english")
	var/chosen_rune = T.arg("chosen_rune")
	var/destination = T.arg("destination")
	var/list/required = GLOB.tome_rune_dictionary[chosen_rune]
	if(destination)
		required = required + destination
	var/area/A = get_area(user)
	log_and_message_admins("created \an [chosen_rune] rune at \the [A.name] - [user.loc.x]-[user.loc.y]-[user.loc.z].", T.actor)
	var/obj/effect/rune/R = new /obj/effect/rune(user.loc)
	to_chat(user, span_notice("You finish drawing the arcane markings of the Geometer."))
	R.word1 = english[required[1]]
	R.word2 = english[required[2]]
	R.word3 = english[required[3]]
	R.check_icon()
	if(istype(user, /mob/living/carbon/human))
		var/mob/living/carbon/human/H = user
		R.add_blooddna(H.dna, H)
	return OP_OK

/obj/item/book/tome/examine(mob/user)
	. = ..()
	if(!iscultist(user))
		. += "An old, dusty tome with frayed edges and a sinister looking cover."
	else
		. += "The scriptures of Nar-Sie, The One Who Sees, The Geometer of Blood. Contains the details of every ritual his followers could think of. Most of these are useless, though."

/obj/item/book/tome/cultify()
	return

/obj/item/book/tome/imbued //admin tome, spawns working runes without waiting
	w_class = ITEMSIZE_SMALL
	occult_tier = 2
	var/cultistsonly = 1 as num
CAPABILITIES(/obj/item/book/tome/imbued)
	// An imbued tome only scribes: its use-in-hand is the rune picker, not the tome's reading menu (both took in_hand at one tier).
	without("tome")
	op("imbued", in_hand(), label("Scribe a rune"),
		asks(/datum/prompt/choice/imbued_rune/pick, fields = list("question" = "Choose a rune to scribe", "choices" = computed(PROC_REF(imbued_rune_choices))), step = "rune", when_proc = PROC_REF(imbued_askable)),
		asks(/datum/prompt/choice/imbued_rune, fields = list("question" = "Select the last rune", "choices" = list("ire", "ego", "nahlizet", "certum", "veri", "jatkaa", "balaq", "mgar", "karazet", "geeri")), step = "beacon", when_proc = PROC_REF(imbued_needs_beacon)),
		then(PROC_REF(interaction_imbued)))

GLOBAL_LIST_INIT(imbued_rune_choices, list("teleport", "itemport", "tome", "armor", "convert", "tear in reality", "emp", "drain", "seer", "raise", "obscure", "reveal", "astral journey", "manifest", "imbue talisman", "sacrifice", "wall", "freedom", "cultsummon", "deafen", "blind", "bloodboil", "communicate", "stun")) //: list(text)

/// Old attack_self: the admin tome scribes working runes at once. Its parent's self-use did nothing at this tier.
/obj/item/book/tome/imbued/proc/imbued_askable(datum/act/op/A) as num
	var/mob/user = A.actor
	return user && !(src.cultistsonly && !iscultist(user))

/obj/item/book/tome/imbued/proc/imbued_rune_choices(datum/act/op/A) as /list /*returns: list(text)*/
	return GLOB.imbued_rune_choices

/// A teleport or item-port rune takes a last word.
/obj/item/book/tome/imbued/proc/imbued_needs_beacon(datum/act/op/A) as num
	var/rune = A.step_value("rune")
	return rune == "teleport" || rune == "itemport"

/// The moment the rune question opens (before it is answered, as the old self-use did): the rune words are set and a lack of room is told.
/obj/item/book/tome/imbued/proc/rune_question_opening(datum/act/op/A) as null
	var/mob/user = A.actor
	if(!GLOB.cultwords["travel"])
		runerandom()
	if(!istype(user.loc, /turf))
		to_chat(user, span_notice("You do not have enough space to write a proper rune."))

/obj/item/book/tome/imbued/proc/interaction_imbued(datum/act/op/A) as null
	var/mob/user = A.actor
	var/rune = A.step_value("rune")
	if(isnull(rune) || !imbued_askable(A))
		return
	imbued_rune_chosen(user, rune, A.step_value("beacon"))

/// The admin tome's rune pick, then (for a teleport rune) its last word.
/datum/prompt/choice/imbued_rune
	title = "Rune Scribing"
	timeout = 30 SECONDS

/// The first rune question: opening it sets the rune words and tells a lack of room, before the answer.
/datum/prompt/choice/imbued_rune/pick

/datum/prompt/choice/imbued_rune/pick/prepare(datum/act/A)
	. = ..()
	var/datum/act/op/O = A
	var/obj/item/book/tome/imbued/tome = istype(O) ? O.holder : null
	if(istype(tome))
		tome.rune_question_opening(O)

/obj/item/book/tome/imbued/proc/imbued_rune_chosen(mob/user, r, beacon) as null
	var/obj/effect/rune/R = new /obj/effect/rune
	if(ishuman(user))
		var/mob/living/carbon/human/H = user
		R.add_blooddna(H.dna,H)
	var/area/A = get_area(user)
	log_and_message_admins("created \an [r] rune at \the [A.name] - [user.loc.x]-[user.loc.y]-[user.loc.z].", user)
	switch(r)
		if("teleport")
			R.word1=GLOB.cultwords["travel"]
			R.word2=GLOB.cultwords["self"]
			R.word3=beacon
			R.forceMove(user.loc)
			R.check_icon()
		if("itemport")
			R.word1=GLOB.cultwords["travel"]
			R.word2=GLOB.cultwords["other"]
			R.word3=beacon
			R.forceMove(user.loc)
			R.check_icon()
		if("tome")
			R.word1=GLOB.cultwords["see"]
			R.word2=GLOB.cultwords["blood"]
			R.word3=GLOB.cultwords["hell"]
			R.forceMove(user.loc)
			R.check_icon()
		if("armor")
			R.word1=GLOB.cultwords["hell"]
			R.word2=GLOB.cultwords["destroy"]
			R.word3=GLOB.cultwords["other"]
			R.forceMove(user.loc)
			R.check_icon()
		if("convert")
			R.word1=GLOB.cultwords["join"]
			R.word2=GLOB.cultwords["blood"]
			R.word3=GLOB.cultwords["self"]
			R.forceMove(user.loc)
			R.check_icon()
		if("tear in reality")
			R.word1=GLOB.cultwords["hell"]
			R.word2=GLOB.cultwords["join"]
			R.word3=GLOB.cultwords["self"]
			R.forceMove(user.loc)
			R.check_icon()
		if("emp")
			R.word1=GLOB.cultwords["destroy"]
			R.word2=GLOB.cultwords["see"]
			R.word3=GLOB.cultwords["technology"]
			R.forceMove(user.loc)
			R.check_icon()
		if("drain")
			R.word1=GLOB.cultwords["travel"]
			R.word2=GLOB.cultwords["blood"]
			R.word3=GLOB.cultwords["self"]
			R.forceMove(user.loc)
			R.check_icon()
		if("seer")
			R.word1=GLOB.cultwords["see"]
			R.word2=GLOB.cultwords["hell"]
			R.word3=GLOB.cultwords["join"]
			R.forceMove(user.loc)
			R.check_icon()
		if("raise")
			R.word1=GLOB.cultwords["blood"]
			R.word2=GLOB.cultwords["join"]
			R.word3=GLOB.cultwords["hell"]
			R.forceMove(user.loc)
			R.check_icon()
		if("obscure")
			R.word1=GLOB.cultwords["hide"]
			R.word2=GLOB.cultwords["see"]
			R.word3=GLOB.cultwords["blood"]
			R.forceMove(user.loc)
			R.check_icon()
		if("astral journey")
			R.word1=GLOB.cultwords["hell"]
			R.word2=GLOB.cultwords["travel"]
			R.word3=GLOB.cultwords["self"]
			R.forceMove(user.loc)
			R.check_icon()
		if("manifest")
			R.word1=GLOB.cultwords["blood"]
			R.word2=GLOB.cultwords["see"]
			R.word3=GLOB.cultwords["travel"]
			R.forceMove(user.loc)
			R.check_icon()
		if("imbue talisman")
			R.word1=GLOB.cultwords["hell"]
			R.word2=GLOB.cultwords["technology"]
			R.word3=GLOB.cultwords["join"]
			R.forceMove(user.loc)
			R.check_icon()
		if("sacrifice")
			R.word1=GLOB.cultwords["hell"]
			R.word2=GLOB.cultwords["blood"]
			R.word3=GLOB.cultwords["join"]
			R.forceMove(user.loc)
			R.check_icon()
		if("reveal")
			R.word1=GLOB.cultwords["blood"]
			R.word2=GLOB.cultwords["see"]
			R.word3=GLOB.cultwords["hide"]
			R.forceMove(user.loc)
			R.check_icon()
		if("wall")
			R.word1=GLOB.cultwords["destroy"]
			R.word2=GLOB.cultwords["travel"]
			R.word3=GLOB.cultwords["self"]
			R.forceMove(user.loc)
			R.check_icon()
		if("freedom")
			R.word1=GLOB.cultwords["travel"]
			R.word2=GLOB.cultwords["technology"]
			R.word3=GLOB.cultwords["other"]
			R.forceMove(user.loc)
			R.check_icon()
		if("cultsummon")
			R.word1=GLOB.cultwords["join"]
			R.word2=GLOB.cultwords["other"]
			R.word3=GLOB.cultwords["self"]
			R.forceMove(user.loc)
			R.check_icon()
		if("deafen")
			R.word1=GLOB.cultwords["hide"]
			R.word2=GLOB.cultwords["other"]
			R.word3=GLOB.cultwords["see"]
			R.forceMove(user.loc)
			R.check_icon()
		if("blind")
			R.word1=GLOB.cultwords["destroy"]
			R.word2=GLOB.cultwords["see"]
			R.word3=GLOB.cultwords["other"]
			R.forceMove(user.loc)
			R.check_icon()
		if("bloodboil")
			R.word1=GLOB.cultwords["destroy"]
			R.word2=GLOB.cultwords["see"]
			R.word3=GLOB.cultwords["blood"]
			R.forceMove(user.loc)
			R.check_icon()
		if("communicate")
			R.word1=GLOB.cultwords["self"]
			R.word2=GLOB.cultwords["other"]
			R.word3=GLOB.cultwords["technology"]
			R.forceMove(user.loc)
			R.check_icon()
		if("stun")
			R.word1=GLOB.cultwords["join"]
			R.word2=GLOB.cultwords["hide"]
			R.word3=GLOB.cultwords["technology"]
			R.forceMove(user.loc)
			R.check_icon()

/obj/effect/rune/wash(clean_types as num)
	. = ..()
	if (. || (clean_types & CLEAN_TYPE_RUNES))
		consume(src)
		return TRUE

/// Every AI with a client sees this rune's blood image.
/obj/effect/rune/proc/show_to_ais(datum/act/timer/A) as null
	for(var/mob/living/silicon/ai/our_ai in REGISTRY_MEMBERS(REGISTRY_PLAYERS))
		if(our_ai.client)
			client_images_add(our_ai.client, blood_image)

/obj/item/book/tome/proc/build_words() as /list /*returns: list(text = text)*/
	return list("ire" = "ire", "ego" = "ego", "nahlizet" = "nahlizet", "certum" = "certum", "veri" = "veri", "jatkaa" = "jatkaa", "balaq" = "balaq", "mgar" = "mgar", "karazet" = "karazet", "geeri" = "geeri")
