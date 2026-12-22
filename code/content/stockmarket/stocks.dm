/datum/borrow
	var/broker = "" as text
	var/borrower = "" as text
	var/tmp/datum/stock/stock
	COOLDOWN_DECLARE(lease_expires)
	var/lease_time = 0 as num
	var/grace_time = 0 as num
	var/grace_expires = 0 as num
	var/share_amount = 0 as num
	var/share_debt = 0 as num
	var/deposit = 0 as num
	var/offer_expires = 0 as num

/datum/stock
	var/name = "Stock" as text
	var/short_name = "STK" as text
	var/desc = "A company that does not exist." as text
	var/list/values = list() /* ALLOW(instance_list): d: stock market singleton state */ //: list(num)
	var/current_value = 10 as num
	var/last_value = 10 as num
	var/list/products = list() /* ALLOW(instance_list): d: stock market singleton state */ //: list(null|text)

	var/performance = 0 as num						// The current performance of the company. Tends itself to 0 when no events happen.

	// These variables determine standard fluctuational patterns for this stock.
	var/fluctuational_coefficient = 1 as num		// How much the price fluctuates on an average daily basis
	var/average_optimism = 0 as num				// The history of shareholder optimism of this stock
	var/current_trend = 0 as num
	var/last_trend = 0 as num
	var/speculation = 0 as num
	var/bankrupt = 0 as num

	var/disp_value_change = 0 as num
	var/optimism = 0 as num
	var/last_unification = 0 as num
	var/average_shares = 100 as num
	var/outside_shareholders = 10000 as num		// The amount of offstation people holding shares in this company. The higher it is, the more fluctuation it causes.
	var/available_shares = 500000 as num

	var/list/borrow_brokers //: list(/datum/borrow)
	var/list/shareholders //: list(text = num)
	var/list/borrows //: list(/datum/borrow)
	var/list/events = list() /* ALLOW(instance_list): d: stock market singleton state */ //: list(/datum/stockEvent)
	var/list/articles //: list(/datum/article)
	/// Account -> world.time that account last read this stock's news (plain data).
	var/list/last_read //: list(text = num)
	var/fluctuation_rate = 15 as num
	var/fluctuation_counter = 0 as num
	var/datum/industry/industry = null

CAPABILITIES(/datum/stock)
	owns_one(nameof(industry), /datum/industry)
	owns_many(nameof(articles))
	owns_many(nameof(borrow_brokers))
	owns_many(nameof(borrows))
	owns_many(nameof(events))

/datum/stock/proc/addEvent(datum/stockEvent/E) as null
	rel_add(src, nameof(events), E)

/datum/stock/proc/addArticle(datum/article/A) as null
	if (!(A in articles))
		rel_add(src, nameof(articles), A) // appended: newest article is last
	STAMP(A, ticks, CLOCK_WORLD)

/datum/stock/proc/generateEvents() as null
	var/list/types /*: list(path) */ = typesof(/datum/stockEvent) - /datum/stockEvent
	for (var/T in types)
		generateEvent(T)

/datum/stock/proc/generateEvent(T) as null
	var/datum/stockEvent/E = new T(src)
	addEvent(E)

/datum/stock/proc/affectPublicOpinion(boost) as null
	optimism += rand(0, 500) / 500 * boost
	average_optimism += rand(0, 150) / 5000 * boost
	speculation += rand(-1, 50) / 10 * boost
	performance += rand(0, 150) / 100 * boost

/datum/stock/proc/generateIndustry() as null
	if (findtext(name, "Farms"))
		rel_set(src, nameof(industry), new /datum/industry/agriculture)
	else if (findtext(name, "Software") || findtext(name, "Programming")  || findtext(name, "IT Group") || findtext(name, "Electronics") || findtext(name, "Electric") || findtext(name, "Nanotechnology"))
		rel_set(src, nameof(industry), new /datum/industry/it)
	else if (findtext(name, "Mobile") || findtext(name, "Communications"))
		rel_set(src, nameof(industry), new /datum/industry/communications)
	else if (findtext(name, "Pharmaceuticals") || findtext(name, "Health"))
		rel_set(src, nameof(industry), new /datum/industry/health)
	else if (findtext(name, "Wholesale") || findtext(name, "Stores"))
		rel_set(src, nameof(industry), new /datum/industry/consumer)
	else
		var/list/ts = typesof(/datum/industry) - /datum/industry
		var/in_t = pick(ts)
		rel_set(src, nameof(industry), new in_t)
	for (var/i = 0, i < rand(2, 5), i++)
		add_products(industry.generateProductName(name))

/datum/stock/proc/frc(amt as num) as num
	var/shares = available_shares + outside_shareholders * average_shares
	var/fr = amt / 100 / shares * fluctuational_coefficient * fluctuation_rate * max(-(current_trend / 100), 1)
	if ((fr < 0 && speculation < 0) || (fr > 0 && speculation > 0))
		fr *= max(abs(speculation) / 5, 1)
	else
		fr /= max(abs(speculation) / 5, 1)
	return fr

/datum/stock/proc/supplyGrowth(amt as num) as null
	var/fr = frc(amt)
	set_available_shares(available_shares + amt)
	if (abs(fr) < 0.0001)
		return
	set_current_value(current_value - (fr * current_value))

/datum/stock/proc/supplyDrop(amt as num) as null
	supplyGrowth(-amt)

/datum/stock/proc/fluctuate() as null
	var/change = rand(-100, 100) / 10 + optimism * rand(200) / 10
	optimism -= (optimism - average_optimism) * (rand(10,80) / 1000)
	var/shift_score = change + current_trend
	var/as_score = abs(shift_score)
	var/sh_change_dev = rand(-10, 10) / 10
	var/sh_change = shift_score / (as_score + 100) + sh_change_dev
	var/shareholder_change = round(sh_change)
	outside_shareholders += shareholder_change
	var/share_change = shareholder_change * average_shares
	if (as_score > 20 && prob(as_score / 4))
		var/avg_change_dev = rand(-10, 10) / 10
		var/avg_change = shift_score / (as_score + 100) + avg_change_dev
		average_shares += avg_change
		share_change += outside_shareholders * avg_change

	var/cv = last_value
	supplyDrop(share_change)
	set_available_shares(available_shares + share_change) // temporary

	if (prob(25))
		average_optimism = max(min(average_optimism + (rand(-3, 3) - current_trend * 0.15) / 100, 1), -1)

	var/aspec = abs(speculation)
	if (prob((aspec - 75) * 2))
		speculation += rand(-4, 4)
	else
		if (prob(50))
			speculation += rand(-4, 4)
		else
			speculation += rand(-400, 0) / 1000 * speculation
			if (prob(1) && prob(5)) // pop that bubble
				speculation += rand(-4000, 0) / 1000 * speculation

	if (current_value < 5)
		set_current_value(5)

	if (performance != 0)
		performance = rand(900,1050) / 1000 * performance
		if (abs(performance) < 0.2)
			performance = 0

	set_disp_value_change((cv < current_value) ? 1 : ((cv > current_value) ? -1 : 0))
	last_value = current_value
	if (values.len >= 50)
		values.Cut(1,2)
	values.Add(current_value)

	if (current_value < 10)
		unifyShares()

	last_trend = current_trend
	current_trend += rand(-200, 200) / 100 + optimism * rand(200) / 10 + max(50 - abs(speculation), 0) / 50 * rand(0, 200) / 1000 * (-current_trend) + max(speculation - 50, 0) * rand(0, 200) / 1000 * speculation / 400

/datum/stock/proc/unifyShares() as null
	for (var/I in shareholders)
		var/shr = LAZYACCESS(shareholders, I)
		if (shr % 2)
			sellShares(I, 1)
		shr -= 1
		set_shareholders_at(I, shareholders[I] / 2)
		if (!LAZYACCESS(shareholders, I))
			remove_shareholders(I)
	for (var/datum/borrow/B in borrow_brokers)
		B.share_amount = round(B.share_amount / 2)
		B.share_debt = round(B.share_debt / 2)
	for (var/datum/borrow/B in borrows)
		B.share_amount = round(B.share_amount / 2)
		B.share_debt = round(B.share_debt / 2)
	average_shares /= 2
	set_available_shares(available_shares / 2)
	set_current_value(current_value * 2)
	STAMP(src, last_unification, CLOCK_WORLD)

/datum/stock/proc/stock_tick(elapsed_steps = 1 as num) as null
	for (var/B in borrows)
		var/datum/borrow/borrow = B
		if (ELAPSED(borrow, grace_expires, CLOCK_WORLD) > 0)
			modifyAccount(borrow.borrower, -max(current_value * borrow.share_debt, 0), 1)
			if (borrow.borrower in GLOB.FrozenAccounts)
				GLOB.FrozenAccounts[borrow.borrower] -= entity_handle_of(borrow)
				if (length(GLOB.FrozenAccounts[borrow.borrower]) == 0)
					GLOB.FrozenAccounts?.Remove(borrow.borrower)
			rel_remove(src, nameof(borrows), borrow)
		else if (ELAPSED(borrow, lease_expires, CLOCK_WORLD) > 0)
			if (borrow.borrower in shareholders)
				var/amt = num_or_null(LAZYACCESS(shareholders, borrow.borrower))
				if (amt > borrow.share_debt)
					set_shareholders_at(borrow.borrower, shareholders[borrow.borrower] - borrow.share_debt)
					if (borrow.borrower in GLOB.FrozenAccounts)
						GLOB.FrozenAccounts[borrow.borrower] -= entity_handle_of(borrow)
					if (length(GLOB.FrozenAccounts[borrow.borrower]) == 0)
						GLOB.FrozenAccounts?.Remove(borrow.borrower)
					rel_remove(src, nameof(borrows), borrow)
				else
					remove_shareholders(borrow.borrower)
					borrow.share_debt -= amt
	if (bankrupt)
		return
	for (var/B in borrow_brokers)
		var/datum/borrow/borrow = B
		if (ELAPSED(borrow, offer_expires, CLOCK_WORLD) > 0)
			rel_remove(src, nameof(borrow_brokers), borrow)
	if (prob(100 * (1 - (0.95 ** elapsed_steps))))
		generateBrokers()
	fluctuation_counter += elapsed_steps
	if (fluctuation_counter >= fluctuation_rate)
		for (var/E in events)
			var/datum/stockEvent/EV = E
			EV.event_tick()
		fluctuation_counter = 0
		fluctuate()

/datum/stock/proc/generateBrokers() as null
	if (length(borrow_brokers) > 2)
		return
	if (!length(GLOB.stockExchange.stockBrokers))
		GLOB.stockExchange.generateBrokers()
	var/broker = DEFAULTPICK(GLOB.stockExchange.stockBrokers, null)
	var/datum/borrow/B = new
	var/broker_name = text_or_null(broker)
	B.broker = broker_name
	rel_set(B, nameof(B.stock), src)
	B.lease_time = rand(4, 7) * 600
	B.grace_time = rand(1, 3) * 600
	B.share_amount = rand(1, 10) * 100
	B.deposit = rand(20, 70) / 100
	B.share_debt = B.share_amount
	B.offer_expires = rand(5, 10) * 600 + world.time
	rel_add(src, nameof(borrow_brokers), B)

/datum/stock/proc/modifyAccount(whose as text, by as num, force=0 as num) as num
	var/datum/money_account/account = GLOB.department_accounts[DEPARTMENT_CARGO]
	if(!account || (by < 0 && account.money + by < 0 && !force))
		return 0
	if(!SSsupply.adjust_budget(by, "Stock exchange transaction"))
		return 0
	GLOB.stockExchange.balanceLog(whose, by)
	return 1

/datum/stock/proc/borrow(datum/borrow/B, who as text) as num
	if (B.lease_expires)
		return 0
	COOLDOWN_START(B, lease_expires, B.lease_time)
	var/old_d = B.deposit
	var/d_amt = B.deposit * current_value * B.share_amount
	if (!modifyAccount(who, -d_amt))
		B.lease_expires = 0
		B.deposit = old_d
		return 0
	B.deposit = d_amt
	if (!(who in shareholders))
		set_shareholders_at(who, B.share_amount)
	else
		LAZYADDASSOC(shareholders, who, B.share_amount)
	rel_move(src, nameof(borrow_brokers), src, nameof(borrows), B) // an accepted offer: still the stock's to delete
	B.borrower = who
	B.grace_expires = B.lease_expires + B.grace_time
	if (!(who in GLOB.FrozenAccounts))
		GLOB.FrozenAccounts[who] = list(handle_of(B))
	else
		GLOB.FrozenAccounts[who] += handle_of(B)
	return 1

/datum/stock/proc/buyShares(who as text, howmany as num) as num
	if (howmany <= 0)
		return
	howmany = round(howmany)
	var/loss = howmany * current_value
	if (available_shares < howmany)
		return 0
	if (modifyAccount(who, -loss))
		supplyDrop(howmany)
		if (!(who in shareholders))
			set_shareholders_at(who, howmany)
		else
			LAZYADDASSOC(shareholders, who, howmany)
		return 1
	return 0

/datum/stock/proc/sellShares(whose as text, howmany as num) as num
	if (howmany < 0)
		return
	howmany = round(howmany)
	var/gain = howmany * current_value
	if (LAZYACCESS(shareholders, whose) < howmany)
		return 0
	if (modifyAccount(whose, gain))
		supplyGrowth(howmany)
		set_shareholders_at(whose, shareholders[whose] - howmany)
		if (LAZYACCESS(shareholders, whose) <= 0)
			remove_shareholders(whose)
		return 1
	return 0

// displayValues body relocated to code/modules/admin/admin_report_panel.dm (structured StockChart TGUI).
/datum/stock/proc/displayValues(mob/user) as null
	return  // body provided by modular override


/// the stock this refers to (a relation view: null once it is deleted).
/datum/borrow/proc/stock() as /datum/stock
	return stock

CAPABILITIES(/datum/borrow)
	ref_one(nameof(stock))

