/proc/consonant() as text
	return pick("B","C","D","F","G","H","J","K","L","M","N","P","Q","R","S","T","V","W","X","Y","Z")

/proc/vowel() as text
	return pick("A", "E", "I", "O", "U")

/proc/ucfirst(S as text) as text
	return "[uppertext(ascii2text(text2ascii(S, 1)))][copytext(S, 2)]"

/proc/ucfirsts(S as text) as text
	var/list/L /*: list(text) */ = splittext(S, " ")
	var/list/M /*: list(null|text) */ = list()
	for (var/P in L)
		M += ucfirst(P)
	return jointext(M, " ")

/// Borrower -> list of the entity handles of their open borrows (handles: a borrow that goes away stops resolving).
GLOBAL_LIST_EMPTY(FrozenAccounts) //: list(text = list(null|num|text)|null|num|text)

/proc/list_frozen(mob/user) as null
	for (var/A in GLOB.FrozenAccounts)
		to_chat(user, "[A]: [length(GLOB.FrozenAccounts[A])] borrows")

/datum/article
	var/headline = "Something big is happening" as text //: text
	var/subtitle = "Investors panic as stock market collapses"
	var/article = "God, it's going to be fun to randomly generate this." as text
	var/author = "P. Pubbie" as text
	var/spacetime = "" as text
	var/opinion = 0 as num
	var/ticks = 0 as num
	var/tmp/datum/stock/about
	var/outlet = "" as text
	var/static/list/outlets = list() //: list(text = list(text)|text)
	var/static/list/default_tokens = list( //: list(text = list(text))
		"buy" = list("buy!", "buy, buy, buy!", "get in now!", "ride the share value to the stars!"), \
		"company" = list("company", "corporation", "conglomerate", "enterprise", "venture"), \
		"complete" = list("complete", "total", "absolute", "incredible"), \
		"country" = list("Space", "Argentina", "Hungary", "United States of America", "United Space", "Space Federation", "Nanotrasen", "The Wizard Federation", "United Kingdom", "Poland", "The Syndicate", "Australia", "Serbia", "The European Union", "The Illuminati", "The New World Order", "Eurasian Union", "Asian Union", "United Arab Emirates", "Arabian League", "United States of Africa", "Mars Federation", "Allied Colonies of Jupiter", "Saturn's Ring", "Fringe Republic of Formerly Planet Pluto"), \
		"development" = list("development", "unfolding of events", "turn of events", "new shit"), \
		"dip" = list("dip", "fall", "plunge", "decrease"), \
		"excited" = list("excited", "euphoric", "exhilarated", "thrilled", "stimulated"), \
		"expand_influence" = list("expands their influence over", "continues to dominate", "gains traction in", "rolls their new product line out in"), \
		"failure" = list("failure", "meltdown", "breakdown", "crash", "defeat", "wreck"), \
		"famous" = list("famous", "prominent", "leading", "renowned", "expert"), \
		"hit_shelves" = list("hit the shelves", "appeared on the market", "came out", "was released"), \
		"industry" = list("industry", "sector"), \
		"industrial" = list("industrial"), \
		"jobs" = list("workers"), \
		"negative_outcome" = list("it's not leaving the shelves", "nobody seems to care", "it's a huge money sink", "they have already pulled all advertising and marketing support"), \
		"neutral_outcome" = list("it's not lifting off as expected", "it's not selling according to expectations", "it's only generating enough profit to cover the marketing and manufacturing costs", "it does not look like it will become a massive success", "it's experiencing modest sales"), \
		"positive_outcome" = list("it's already sold out", "it has already sold over one billion units", "suppliers cannot keep up with the wild demand", "several companies using this new technology are already reporting a projected increase in profits"), \
		"resounding" = list("resounding", "tremendous", "total", "massive", "terrific", "colossal"), \
		"rise" = list("rise", "increase", "fly off the positive side of the charts", "skyrocket", "lift off"), \
		"sell" = list("sell!", "sell, sell, sell!", "bail!", "abandon ship!", "get out before it's too late!", "evacuate!", "withdraw!"), \
		"signifying" = list("signifying", "indicating", "implying", "displaying", "suggesting"), \
		"sneak_peek" = list("review", "sneak peek", "preview", "exclusive look"), \
		"stock_market" = list("stock market", "stock exchange"), \
		"stockholder" = list("stockholder", "shareholder"), \
		"success" = list("success", "triumph", "victory"), \
		"this_time" = list("this week", "last week", "this month", "yesterday", "today", "a few days ago") \
	)

/datum/article/New()
	..()
	if ((outlets.len && !prob(100 / (outlets.len + 1))) || !outlets.len)
		var/ON = generateOutletName()
		if (!(ON in outlets))
			outlets[ON] = list()
		outlet = ON
	else
		var/chosen_outlet = text_or_null(pick(outlets))
		outlet = chosen_outlet

	var/list/authors = outlets[outlet]
	if ((authors.len && !prob(100 / (authors.len + 1))) || !authors.len)
		var/AN = generateAuthorName()
		outlets[outlet] += AN
		author = AN
	else
		var/chosen_author = text_or_null(pick(authors))
		author = chosen_author

	STAMP(src, ticks, CLOCK_WORLD)

/datum/article/proc/generateOutletName() as text
	var/list/locations /*: list(text) */ = list("Earth", "Luna", "Mars", "Saturn", "Jupiter", "Uranus", "Pluto", "Europa", "Io", "Phobos", "Deimos", "Space", "Venus", "Neptune", "Mercury", "Kalliope", "Ganymede", "Callisto", "Amalthea", "Himalia", "Orion", "Sybil", "Basil", "Badger", "Terry", "Artyom")
	var/list/nouns /*: list(text) */ = list("Post", "Herald", "Sun", "Tribune", "Mail", "Times", "Journal", "Report")
	var/list/timely /*: list(text) */ = list("Daily", "Hourly", "Weekly", "Biweekly", "Monthly", "Yearly")

	switch(rand(1,2))
		if (1)
			return "The [pick(locations)] [pick(nouns)]"
		if (2)
			return "The [pick(timely)] [pick(nouns)]"

/datum/article/proc/generateAuthorName() as text
	switch(rand(1,3))
		if (1)
			return "[consonant()]. [pick(GLOB.last_names)]"
		if (2)
			return "[prob(50) ? pick(GLOB.first_names_male) : pick(GLOB.first_names_female)] [consonant()].[prob(50) ? "[consonant()]. " : null] [pick(GLOB.last_names)]"
		if (3)
			return "[prob(50) ? pick(GLOB.first_names_male) : pick(GLOB.first_names_female)] \"[prob(50) ? pick(GLOB.first_names_male) : pick(GLOB.first_names_female)]\" [pick(GLOB.last_names)]"

/datum/article/proc/formatSpacetime() as null
	var/ticksc = round(ticks/100)
	ticksc = ticksc % 100000
	var/ticksp = "[ticksc]"
	while (length(ticksp) < 5)
		ticksp = "0[ticksp]"
	spacetime = "[ticksp][time2text(world.realtime, "MM")][time2text(world.realtime, "DD")][text2num(time2text(world.realtime, "YYYY"))+540]"

/datum/article/proc/detokenize(token_string as text, list/industry_tokens /*: list(text = list(text)) */, list/product_tokens /*: list(text = text) */ = list()) as text
	var/list/T_list = default_tokens.Copy()
	for (var/I in industry_tokens)
		T_list[I] = industry_tokens[I]
	for (var/I in product_tokens)
		T_list[I] = list(product_tokens[I])
	for (var/I in T_list)
		token_string = replacetext(token_string, "%[I]%", pick(T_list[I]))
	return ucfirst(token_string)

/// the about this refers to (a relation view: null once it is deleted).
/datum/article/proc/about() as /datum/stock
	return about

CAPABILITIES(/datum/article)
	ref_one(nameof(about))
