
/// The one instance is a global made at world setup and never deleted in a round (relations proposal wave 2).
LIFECYCLE_KEEP_UNLESS_FORCED(/datum/stockMarket)
/datum/stockMarket
	var/list/stocks = list() //: list(/datum/stock)
	var/list/balances //: list(text = num)
	var/list/stockBrokers //: list(text)
	var/list/logs //: list(/datum/stock_log)

CAPABILITIES(/datum/stockMarket)
	owns_many(nameof(logs))
	owns_many(nameof(stocks))

/datum/stockMarket/New()
		..()
		generateBrokers()
		generateStocks()
		schedule_process()

/datum/stockMarket/proc/schedule_process() as null
	if(QDELETED(src) || after_pending(src, "process_timer"))
		return
	after(src, 10 SECONDS, PROC_REF(market_tick), key = "process_timer")

/datum/stockMarket/proc/balanceLog(whose as text, net as num) as null
	if (!(whose in balances))
		LAZYSET(balances, whose, net)
	else
		LAZYADDASSOC(balances, whose, net)
/datum/stockMarket/proc/generateBrokers() as null
	stockBrokers = list()
	var/list/fnames /*: list(text) */ = list("Goldman", "Edward", "James", "Luis", "Alexander", "Walter", "Eugene", "Mary", "Morgan", "Jane", "Elizabeth", "Xavier", "Hayden", "Samuel", "Lee")
	var/list/names /*: list(text) */ = list("Johnson", "Rothschild", "Sachs", "Stanley", "Hepburn", "Brown", "McColl", "Fischer", "Edwards", "Becker", "Witter", "Walker", "Lambert", "Smith", "Montgomery", "Lynch", "Roosevelt", "Lehman")
	var/list/locations /*: list(text) */ = list("Earth", "Luna", "Mars", "Saturn", "Jupiter", "Uranus", "Pluto", "Europa", "Io", "Phobos", "Deimos", "Space", "Venus", "Neptune", "Mercury", "Kalliope", "Ganymede", "Callisto", "Amalthea", "Himalia", "Sybil", "Basil", "Badger", "Terry", "Artyom")
	var/list/first /*: list(text) */ = list("The", "First", "Premier", "Finest", "Prime")
	var/list/company /*: list(text) */ = list("Investments", "Securities", "Corporation", "Bank", "Brokerage", "& Co.", "Brothers", "& Sons", "Investement Firm", "Union", "Partners", "Capital", "Trade", "Holdings")
	for(var/i in 1 to 5)
		var/pname = ""
		switch (rand(1,5))
			if (1)
				pname = "[prob(10) ? pick(first) + " " : null][pick(names)] [pick(company)]"
			if (2)
				pname = "[pick(names)] & [pick(names)][prob(25) ? " " + pick(company) : null]"
			if (3)
				pname = "[prob(45) ? pick(first) + " " : null][pick(locations)] [pick(company)]"
			if (4)
				pname = "[prob(10) ? "The " : null][pick(names)] [pick(locations)] [pick(company)]"
			if (5)
				pname = "[prob(10) ? "The " : null][pick(fnames)] [pick(names)][prob(10) ? " " + pick(company) : null]"
		if (pname in stockBrokers)
			i--
			continue
		LAZYADD(stockBrokers, pname)

/datum/stockMarket/proc/generateDesignation(name as text) as text
	if (length(name) <= 4)
		return uppertext(name)
	var/list/w /*: list(text) */ = splittext(name, " ")
	if (w.len >= 2)
		var/d = ""
		for(var/i in 1 to min(5, w.len))
			d += uppertext(ascii2text(text2ascii(w[i], 1)))
		return d
	else
		var/d = uppertext(ascii2text(text2ascii(name, 1)))
		for(var/i in 2 to length(name))
			if (prob(100 / i))
				d += uppertext(ascii2text(text2ascii(name, i)))
		return d

/datum/stockMarket/proc/generateStocks(amt = 15 as num) as null
	var/list/fruits /*: list(text) */ = list("Banana", "Mimana", "Watermelon", "Ambrosia", "Pomegranate", "Reishi", "Papaya", "Mango", "Tomato", "Conkerberry", "Wood", "Lychee", "Mandarin", "Harebell", "Pumpkin", "Rhubarb", "Tamarillo", "Yantok", "Ziziphus", "Oranges", "Gatfruit", "Daisy", "Kudzu")
	var/list/tech_prefix /*: list(text) */ = list("Nano", "Cyber", "Funk", "Astro", "Fusion", "Tera", "Exo", "Star", "Virtual", "Plasma", "Robust", "Bit", "Future", "Hugbox", "Carbon", "Nerf", "Buff", "Nova", "Space", "Meta", "Cyber")
	var/list/tech_short /*: list(text) */ = list("soft", "tech", "prog", "tec", "tek", "ware", "", "gadgets", "nics", "tric", "trasen", "tronic", "coin")
	var/list/random_nouns /*: list(text) */ = list("Johnson", "Cluwne", "General", "Specific", "Master", "King", "Queen", "Table", "Rupture", "Dynamic", "Massive", "Mega", "Giga", "Certain", "Singulo", "State", "National", "International", "Interplanetary", "Sector", "Planet", "Burn", "Robust", "Exotic", "Solar", "Lunar", "Chelp", "Corgi", "Lag", "Lizard")
	var/list/company /*: list(text) */ = list("Company", "Factory", "Incorporated", "Industries", "Group", "Consolidated", "GmbH", "LLC", "Ltd", "Inc.", "Association", "Limited", "Software", "Technology", "Programming", "IT Group", "Electronics", "Nanotechnology", "Farms", "Stores", "Mobile", "Motors", "Electric", "Designs", "Energy", "Pharmaceuticals", "Communications", "Wholesale", "Holding", "Health", "Machines", "Astrotech", "Gadgets", "Kinetics")
	for (var/i = 1, i <= amt, i++)
		var/datum/stock/S = new
		var/sname = ""
		switch (rand(1,6))
			if(1)
				while (sname == "" || sname == "FAG") // honestly it's a 0.6% chance per round this happens - or once in 166 rounds - so i'm accounting for it before someone yells at me
					sname = "[consonant()][vowel()][consonant()]"
			if (2)
				sname = "[pick(tech_prefix)][pick(tech_short)][prob(20) ? " " + pick(company) : null]"
			if (3 to 4)
				var/fruit = pick(fruits)
				fruits -= fruit
				sname = "[prob(10) ? "The " : null][fruit][prob(40) ? " " + pick(company): null]"
			if (5 to 6)
				var/pname = pick(random_nouns)
				random_nouns -= pname
				switch (rand(1,3))
					if (1)
						sname = "[pname] & [pname]"
					if (2)
						sname = "[pname] [pick(company)]"
					if (3)
						sname = "[pname]"
		S.set_name(sname)
		S.set_short_name(generateDesignation(S.name))
		S.set_current_value(rand(10, 125))
		var/dv = rand(10, 40) / 10
		S.fluctuational_coefficient = prob(50) ? (1 / dv) : dv
		S.average_optimism = rand(-10, 10) / 100
		S.optimism = S.average_optimism + (rand(-40, 40) / 100)
		S.current_trend = rand(-200, 200) / 10
		S.last_trend = S.current_trend
		S.set_disp_value_change(rand(-1, 1))
		S.speculation = rand(-20, 20)
		S.average_shares = round(rand(500, 10000) / 10)
		S.outside_shareholders = rand(1000, 30000)
		S.set_available_shares(rand(200000, 800000))
		S.fluctuation_rate = rand(6, 20)
		S.generateIndustry()
		S.generateEvents()
		rel_add(src, nameof(stocks), S)
		S.set_last_read(list())

/datum/stockMarket/proc/market_tick() as null
	for (var/stock in stocks)
		var/datum/stock/S = stock
		S.stock_tick(5)
	schedule_process()

/datum/stockMarket/proc/add_log(log_type /*: path */, user as text, company_name as text, stocks as num, shareprice as num, money as num) as null
	var/datum/stock_log/L = new log_type
	L.set_user_name(user)
	L.set_company_name(company_name)
	L.set_stocks(stocks)
	L.set_shareprice(shareprice)
	L.set_money(money)
	L.set_time(time2text(world.timeofday, "hh:mm"))
	rel_add(src, nameof(logs), L)

GLOBAL_DATUM_INIT(stockExchange, /datum/stockMarket, new)
// plotBarGraph deleted; StockChart TGUI panel renders typed values directly.

