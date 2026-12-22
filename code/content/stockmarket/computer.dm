/obj/machinery/computer/stockexchange
	name = "stock exchange computer"
	desc = "A console that connects to the galactic stock market. Stocks trading involves substantial risk of loss and is not suitable for every cargo technician."
	icon = 'icons/obj/computer.dmi'
	icon_state = "stockmarket"
	icon_screen = "stocks"
	icon_keyboard = "stockmarket_key"
	var/logged_in = "Cargo Department" as text|null
	var/vmode = 1 as num

	var/screen = "stocks" as text
	var/tmp/datum/stock/current_stock


/obj/machinery/computer/stockexchange/proc/interaction_attackby(datum/act/op/A) as num
	SStgui.update_uis(src)
	return OP_DECLINE

/obj/machinery/computer/stockexchange/proc/interaction_use(datum/act/op/A) as num
	var/mob/user = A.actor
	if(!operable())
		return OP_OK
	tgui_interact(user)
	return OP_OK

/obj/machinery/computer/stockexchange/proc/balance() as num
	if (!logged_in)
		return 0
	return SSsupply.budget_balance()

///// MAIN TGUI SCREEN /////

/obj/machinery/computer/stockexchange/proc/ui_act_logout(datum/act/op/A) as null
	add_fingerprint(A.actor)
	set_logged_in(null)

/obj/machinery/computer/stockexchange/proc/ui_act_stocks_buy(datum/act/op/A, share as text) as num
	var/mob/user = A.actor
	add_fingerprint(A.actor)
	var/datum/stock/S = ui_member(share, ui_source_glob_stockexchange_stocks(), /datum/stock)
	if(!S)
		return FALSE
	if (S)
		buy_some_shares(S, user)

/obj/machinery/computer/stockexchange/proc/ui_act_stocks_sell(datum/act/op/A, share as text) as num
	var/mob/user = A.actor
	add_fingerprint(A.actor)
	var/datum/stock/S = ui_member(share, ui_source_glob_stockexchange_stocks(), /datum/stock)
	if(!S)
		return FALSE
	if (S)
		sell_some_shares(S, user)

/obj/machinery/computer/stockexchange/proc/ui_act_stocks_check(datum/act/op/A) as null
	add_fingerprint(A.actor)
	set_screen("logs")

/obj/machinery/computer/stockexchange/proc/ui_act_stocks_archive(datum/act/op/A, share as text) as null
	add_fingerprint(A.actor)
	var/datum/stock/S = ui_member(share, ui_source_glob_stockexchange_stocks(), /datum/stock)
	if(S)
		rel_set(src, nameof(/obj/machinery/computer/stockexchange::current_stock), S)
		set_screen("archive")

/obj/machinery/computer/stockexchange/proc/ui_act_stocks_history(datum/act/op/A, share as text) as num
	var/mob/user = A.actor
	add_fingerprint(A.actor)
	var/datum/stock/S = ui_member(share, ui_source_glob_stockexchange_stocks(), /datum/stock)
	if(!S)
		return FALSE
	if (S)
		S.displayValues(user)

/obj/machinery/computer/stockexchange/proc/ui_act_stocks_backbutton(datum/act/op/A) as null
	add_fingerprint(A.actor)
	rel_clear(src, nameof(/obj/machinery/computer/stockexchange::current_stock))
	set_screen("stocks")

/obj/machinery/computer/stockexchange/proc/ui_act_stocks_cycle_view(datum/act/op/A) as null
	add_fingerprint(A.actor)
	set_vmode(vmode + 1)
	if (vmode > 1)
		set_vmode(0)

/// The stocks the window lists: a handle names one of these and nothing else.
/obj/machinery/computer/stockexchange/proc/ui_source_glob_stockexchange_stocks() as /list /*returns: list(/datum/stock)*/
	return GLOB.stockExchange.stocks

/obj/machinery/computer/stockexchange/ui_data(datum/act/eval/A)
	var/list/data = list()
	data["screen"] = screen
	var/list/merged_1 = ui_data_obj_machinery_computer_stockexchange(A.actor, null, null)
	if(islist(merged_1))
		for(var/merged_key_1 in merged_1)
			data[merged_key_1] = merged_1[merged_key_1]
	return data

/// /obj/machinery/computer/stockexchange's window data.
/obj/machinery/computer/stockexchange/proc/ui_data_obj_machinery_computer_stockexchange(mob/user, datum/tgui/ui, datum/tgui_state/state) as /list /*returns: list(text = json)*/
	var/list/data = list()

	data["stationName"] = using_map.station_name
	data["balance"] = balance()
	data["viewMode"] = vmode ? "Full" : "Compressed"
	data["stocks"] = list()
	data["logs"] = list()
	data["name"] = null
	data["events"] = list()
	data["articles"] = list()
	data["maxValue"] = 100
	data["values"] = list()

	switch(screen)
		// Main Stocks List
		if("stocks")
			for (var/datum/stock/S in GLOB.stockExchange.stocks)
				if (!S.last_read)
					S.set_last_read(list())
				if (!(logged_in in S.last_read))
					S.set_last_read_at(logged_in, 0)

			data["stocks"] = list()

			for (var/datum/stock/S in GLOB.stockExchange.stocks)
				var/mystocks = 0
				if (logged_in && (logged_in in S.shareholders))
					mystocks = LAZYACCESS(S.shareholders, logged_in)

				var/value = 0
				if (!S.bankrupt)
					value = S.current_value

				var/unification = "0"
				if (S.last_unification)
					unification = DisplayTimeText(world.time - S.last_unification)

				data["stocks"] += list(list(
					"REF" = handle_of(S),
					"valueChange" = S.disp_value_change, // > 0 is +, < 0 is -, else its =
					"bankrupt" = !!S.bankrupt,
					"ID" = S.short_name,
					"Name" = S.name,
					"Value" = value,
					"Owned" = mystocks,
					"Avail" = S.available_shares,
					"Unification" = unification,
					"Products" = S.products,
				))

		// Stocks Logs Screen
		if("logs")
			for(var/D in GLOB.stockExchange.logs)
				var/datum/stock_log/L = D

				if (istype(L, /datum/stock_log/buy))
					data["logs"] += list(list(
							"type" = "transaction_bought",
							"time" = L.time,
							"user_name" = L.user_name,
							"stocks" = L.stocks,
							"shareprice" = L.shareprice,
							"money" = L.money,
							"company_name" = L.company_name,
					))
				else if (istype(L, /datum/stock_log/sell))
					data["logs"] += list(list(
							"type" = "transaction_sold",
							"time" = L.time,
							"user_name" = L.user_name,
							"stocks" = L.stocks,
							"shareprice" = L.shareprice,
							"money" = L.money,
							"company_name" = L.company_name,
					))
				else if (istype(L, /datum/stock_log/borrow))
					data["logs"] += list(list(
							"type" = "borrow",
							"time" = L.time,
							"user_name" = L.user_name,
							"stocks" = L.stocks,
							"shareprice" = null,
							"money" = L.money,
							"company_name" = L.company_name,
					))

		// Archive Screen
		if("archive")
			data["name"] = current_stock().name

			for (var/datum/stockEvent/E in current_stock().events)
				if (E.hidden)
					continue
				data["events"] += list(list(
						"current_title" = E.current_title,
						"current_desc" = E.current_desc,
				))

			var/list/stock_articles /*: list(/datum/article) */ = current_stock().articles
			for (var/article_index = length(stock_articles), article_index >= 1, article_index--) // articles are appended oldest first; show newest first
				var/datum/article/A = stock_articles[article_index]
				data["articles"] += list(list(
						"headline" = A.headline,
						"subtitle" = A.subtitle,
						"article" = A.article,
						"author" = A.author,
						"spacetime" = A.spacetime,
						"outlet" = A.outlet,
				))

		// Stock Graph
		if("graph")
			data["name"] = current_stock().name
			data["values"] = current_stock().values

	return data

CAPABILITIES(/obj/machinery/computer/stockexchange)
	configure(light_glow(color = LIGHT_COLOR_GREEN))
	interface("StockExchange")
	ui_shape(screen = schema_text(), stationName = schema_text(), balance = num(), viewMode = schema_text(), stocks = list_of(row(REF = schema_text(), valueChange = num(), bankrupt = bool(), ID = schema_text(), Name = schema_text(), Value = num(), Owned = num(), Avail = num(), Unification = schema_text(), Products = list_of(schema_text()))), logs = list_of(row(type = schema_text(), time = schema_text(), user_name = schema_text(), stocks = num(), shareprice = nullable(num()), money = num(), company_name = schema_text())), name = nullable(schema_text()), events = list_of(row(current_title = schema_text(), current_desc = schema_text())), articles = list_of(row(headline = schema_text(), subtitle = schema_text(), article = schema_text(), author = schema_text(), spacetime = schema_text(), outlet = schema_text())), maxValue = num(), values = list_of(num()))
	without("ui_open")
	op("logout", ui_act("logout"), then(PROC_REF(ui_act_logout)))
	op("stocks_buy", ui_act("stocks_buy", arg("share", schema_text(32))), then(PROC_REF(ui_act_stocks_buy)))
	op("stocks_sell", ui_act("stocks_sell", arg("share", schema_text(32))), then(PROC_REF(ui_act_stocks_sell)))
	op("stocks_check", ui_act("stocks_check"), then(PROC_REF(ui_act_stocks_check)))
	op("stocks_archive", ui_act("stocks_archive", arg("share", schema_text(32))), then(PROC_REF(ui_act_stocks_archive)))
	op("stocks_history", ui_act("stocks_history", arg("share", schema_text(32))), then(PROC_REF(ui_act_stocks_history)))
	op("stocks_backbutton", ui_act("stocks_backbutton"), then(PROC_REF(ui_act_stocks_backbutton)))
	op("stocks_cycle_view", ui_act("stocks_cycle_view"), then(PROC_REF(ui_act_stocks_cycle_view)))
	op("attackby", item(/obj/item), priority(OP_PRIORITY_DEFAULT - 1), label("Use"), then(PROC_REF(interaction_attackby)))
	op("use", hand(), priority(OP_PRIORITY_DEFAULT - 1), label("Use"), then(PROC_REF(interaction_use)))
	ref_one(nameof(current_stock))
	configure(machine_rules(circuit_type = VARIANT(/obj/item/circuitboard/stockexchange)))

///// PROCS /////

/obj/machinery/computer/stockexchange/proc/sell_some_shares(datum/stock/S, mob/user) as null
	if (!user || !S)
		return
	var/li = logged_in
	if (!li)
		to_chat(user, span_danger("No active account on the console!"), type = MESSAGE_TYPE_WARNING)
		return
	SSsupply.budget_balance()
	var/avail = LAZYACCESS(S.shareholders, logged_in)
	if (!avail)
		to_chat(user, span_danger("This account does not own any shares of [S.name]!"), type = MESSAGE_TYPE_WARNING)
		return
	var/price = S.current_value
	open_request(S, /datum/prompt/number/stock_sell, TYPE_PROC_REF(/datum/stock, sell_shares_answered), answerer = user, subject = src, question = "How many shares? \n(Have: [avail], unit price: [price])", title = "Sell shares in [S.name]", default = 0)

/obj/machinery/computer/stockexchange/proc/sell_shares_apply(datum/stock/S, mob/user, amount as num) as null
	var/amt = min(round(amount), LAZYACCESS(S.shareholders, logged_in))
	var/total = amt * S.current_value
	if (!S.sellShares(logged_in, amt))
		to_chat(user, span_danger("Could not complete transaction."), type = MESSAGE_TYPE_WARNING)
		return
	to_chat(user, span_notice("Sold [amt] shares of [S.name] at [S.current_value] a share for [total] credits."))
	GLOB.stockExchange.add_log(/datum/stock_log/sell, user.name, S.name, amt, S.current_value, total)

/obj/machinery/computer/stockexchange/proc/buy_some_shares(datum/stock/S, mob/user) as null
	if (!user || !S)
		return
	var/li = logged_in
	if (!li)
		to_chat(user, span_danger("No active account on the console!"), type = MESSAGE_TYPE_WARNING)
		return
	var/b = balance()
	if (!isnum(b))
		to_chat(user, span_danger("No active account on the console!"), type = MESSAGE_TYPE_WARNING)
		return
	var/avail = S.available_shares
	var/price = S.current_value
	var/canbuy = round(b / price)
	open_request(S, /datum/prompt/number/stock_buy, TYPE_PROC_REF(/datum/stock, buy_shares_answered), answerer = user, subject = src, question = "How many shares? \n(Available: [avail], unit price: [price], can buy: [canbuy])", title = "Buy shares in [S.name]", default = 0)

/obj/machinery/computer/stockexchange/proc/buy_shares_apply(datum/stock/S, mob/user, amount as num) as null
	var/amt = min(round(amount), S.available_shares, round(balance() / S.current_value))
	if (!S.buyShares(logged_in, amt))
		to_chat(user, span_danger("Could not complete transaction."), type = MESSAGE_TYPE_WARNING)
		return

	var/total = amt * S.current_value
	to_chat(user, span_notice("Bought [amt] shares of [S.name] at [S.current_value] a share for [total] credits."))
	GLOB.stockExchange.add_log(/datum/stock_log/buy, user.name, S.name, amt, S.current_value,  total)

/// the current_stock this refers to (a relation view: null once it is deleted).
/obj/machinery/computer/stockexchange/proc/current_stock() as /datum/stock
	return current_stock

/datum/prompt/number/stock_sell
	timeout = 0
	recheck_on_open = TRUE

/datum/prompt/number/stock_sell/recheck_extra()
	if(QDELETED(owner) || QDELETED(subject) || QDELETED(answerer))
		return "gone"
	var/datum/stock/S = owner
	var/obj/machinery/computer/stockexchange/console = subject
	if(!console.logged_in)
		return "No active account on the console!"
	if(!LAZYACCESS(S.shareholders, console.logged_in))
		return "This account does not own any shares of [S.name]!"
	if(isnull(value))
		return null
	var/amt = min(round(value), LAZYACCESS(S.shareholders, console.logged_in))
	if((!(answerer in exterior_range(1, console)) && iscarbon(answerer)) || !amt)
		return "silent"
	if(!isnum(SSsupply.budget_balance()))
		return "No active account on the console!"

/datum/stock/proc/sell_shares_answered(datum/act/request/A) as null
	var/datum/request/request = A.request
	var/obj/machinery/computer/stockexchange/console = request.subject
	if(QDELETED(console) || QDELETED(request.answerer) || isnull(request.value))
		return
	if(A.answer)
		console.sell_shares_apply(src, request.answerer, request.value)
	else if(request.last_error && !(request.last_error in list("gone", "silent")))
		to_chat(request.answerer, span_danger(request.last_error), type = MESSAGE_TYPE_WARNING)
	SStgui.update_uis(console)

/datum/prompt/number/stock_buy
	timeout = 0
	recheck_on_open = TRUE

/datum/prompt/number/stock_buy/recheck_extra()
	if(QDELETED(owner) || QDELETED(subject) || QDELETED(answerer))
		return "gone"
	var/datum/stock/S = owner
	var/obj/machinery/computer/stockexchange/console = subject
	if(!console.logged_in)
		return "No active account on the console!"
	if(!isnum(console.balance()))
		return "No active account on the console!"
	if(isnull(value))
		return null
	if(!(answerer in exterior_range(1, console)) && iscarbon(answerer))
		return "silent"
	if(!isnum(console.balance()))
		return "No active account on the console!"
	if(!min(round(value), S.available_shares, round(console.balance() / S.current_value)))
		return "silent"

/datum/stock/proc/buy_shares_answered(datum/act/request/A) as null
	var/datum/request/request = A.request
	var/obj/machinery/computer/stockexchange/console = request.subject
	if(QDELETED(console) || QDELETED(request.answerer) || isnull(request.value))
		return
	if(A.answer)
		console.buy_shares_apply(src, request.answerer, request.value)
	else if(request.last_error && !(request.last_error in list("gone", "silent")))
		to_chat(request.answerer, span_danger(request.last_error), type = MESSAGE_TYPE_WARNING)
	SStgui.update_uis(console)
