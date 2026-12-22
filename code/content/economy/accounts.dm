
/datum/money_account
	var/owner_name = "" as text
	var/account_number = 0 as num
	var/remote_access_pin = 0 as num
	var/money = 0 as num
	var/list/transaction_log //: list(/datum/transaction)
	var/suspended = 0 as num
	var/security_level = 0 as num	//0 - auto-identify from worn ID, require only account number
							//1 - require manual login / account number and pin
							//2 - require card and manual login
	var/offmap = FALSE as num //Should this account be hidden from station consoles?
	/// Stable department key for station budget accounts; null for personal accounts.
	var/department_id as text|null
	/// Budget accounts may be selected by procurement and Command allocation UIs.
	var/is_budget_account = FALSE as num
	/// Department policy controls, meaningful only for budget accounts.
	var/wage_multiplier = 1 as num
	/// Station-funded operating budget applied at the start of each 15-minute budget period.
	var/monthly_allocation = 0 as num
	/// Percentage of the recurring station operating pool assigned to this department.
	var/allocation_percent = 0 as num
	/// TRUE once Command has deliberately overridden the automatic policy share.
	var/allocation_configured = FALSE as num
	/// Results of the most recently completed payroll cycle.
	var/last_payroll_due = 0 as num
	var/last_payroll_paid = 0 as num
	/// Unspent operating funds retained across budget periods.
	var/savings = 0 as num
	/// Income and expenditure since the most recent budget rollover.
	var/monthly_income = 0 as num
	var/monthly_expenses = 0 as num
	var/last_month_income = 0 as num
	var/last_month_expenses = 0 as num
	/// Current-period income grouped by payer/source for Command reporting.
	var/list/monthly_income_sources //: list(text = num)
	var/list/last_month_income_sources //: list(text = num)
	var/export_share = 0.75 as num
	var/service_subsidy = 0 as num
	var/procurement_limit = 0 as num
	var/total_revenue = 0 as num
	var/total_expenses = 0 as num

CAPABILITIES(/datum/money_account)
	owns_many(nameof(transaction_log))

/// The account's login level. Hand-written because the station's own set_security_level() (the alert level) is a global proc of the same name.
/datum/money_account/proc/set_security_level(value as num) as num
	if(TRACKED_UNCHANGED(security_level, value))
		return FALSE
	security_level = value
	tracked_changed(src, nameof(security_level))
	return TRUE
SETTER(/datum/money_account, security_level)

/datum/money_account/proc/record_transaction(target as text, purpose as text, amount as num, terminal_id as text) as null
	var/datum/transaction/transaction = new
	transaction.target_name = target
	transaction.purpose = purpose
	transaction.amount = amount < 0 ? "([abs(amount)])" : "[amount]"
	transaction.date = GLOB.current_date_string
	transaction.time = stationtime2text()
	transaction.source_terminal = terminal_id
	rel_add(src, nameof(transaction_log), transaction)

/datum/money_account/proc/credit(amount as num, source_name as text, purpose as text, terminal_id = "Station budget ledger" as text, external = TRUE as num, allow_suspended = FALSE as num) as num
	if(!isnum(amount) || amount <= 0 || (suspended && !allow_suspended))
		return FALSE
	set_money(money + amount)
	record_transaction(source_name, purpose, amount, terminal_id)
	set_total_revenue(total_revenue + amount)
	if(tracks_budget_period())
		set_monthly_income(monthly_income + amount)
		LAZYINITLIST(monthly_income_sources)
		set_monthly_income_sources_at(source_name, (monthly_income_sources[source_name] || 0) + amount)
	if(external)
		SSsupply?.record_currency_created(amount, source_name)
	return TRUE

/datum/money_account/proc/debit(amount as num, target_name as text, purpose as text, terminal_id = "Station budget ledger" as text, external = TRUE as num) as num
	if(!isnum(amount) || amount <= 0 || suspended)
		return FALSE
	var/available = available_funds()
	if(available < amount)
		return FALSE
	var/operating_spend = min(money, amount)
	set_money(money - operating_spend)
	if(operating_spend < amount)
		set_savings(savings - (amount - operating_spend))
	record_transaction(target_name, purpose, -amount, terminal_id)
	set_total_expenses(total_expenses + amount)
	if(tracks_budget_period())
		set_monthly_expenses(monthly_expenses + amount)
	if(external)
		SSsupply?.record_currency_destroyed(amount, target_name)
	return TRUE

/datum/money_account/proc/available_funds() as num
	return money + (is_department_budget() ? savings : 0)

/datum/money_account/proc/is_department_budget() as num|text
	return is_budget_account && department_id && department_id != "Station" && department_id != "Vendor"

/datum/money_account/proc/tracks_budget_period() as num|text
	return is_budget_account && department_id && department_id != "Vendor"

/datum/money_account/proc/roll_accounting_period() as num
	if(!tracks_budget_period())
		return FALSE
	set_last_month_income(monthly_income)
	set_last_month_expenses(monthly_expenses)
	last_month_income_sources = monthly_income_sources
	set_monthly_income(0)
	set_monthly_expenses(0)
	set_monthly_income_sources(null)
	return TRUE

/datum/money_account/proc/roll_budget_period() as num
	if(!is_department_budget())
		return FALSE
	roll_accounting_period()
	if(money > 0)
		set_savings(savings + money)
		record_transaction(owner_name, "Unused operating funds moved to savings", 0, "Automated budget cycle")
		set_money(0)
	return TRUE

/proc/department_for_mob(mob/living/user) as text
	READS_FROM(user)
	if(!istype(user) || !user.job)
		return
	var/datum/department/department = SSjob.get_primary_department_of_job(user.job)
	if(read_once(department?.name in GLOB.department_accounts))
		return department.name

/// Quotes a personal account for station services. A subsidy may cover part of
/// the price, but the remaining amount must be available before checkout.
/proc/department_service_quote(datum/money_account/customer, department as text, amount as num) as /list /*returns: list(text = num)*/
	var/datum/money_account/provider = GLOB.department_accounts[department]
	if(!customer || !provider || customer.suspended || provider.suspended || !isnum(amount) || amount <= 0 || customer == provider)
		return
	amount = round(amount)
	var/subsidy = 0
	if(customer.money < SERVICE_HARDSHIP_THRESHOLD)
		// Hardship relief is capped per purchase so a stream of expensive orders
		// from an empty account cannot drain the station account.
		subsidy = min(amount, SERVICE_HARDSHIP_SUBSIDY_CAP, GLOB.station_account?.money || 0)
	else if(provider.service_subsidy > 0)
		subsidy = min(amount, round(amount * provider.service_subsidy), GLOB.station_account?.money || 0)
	var/remainder = amount - subsidy
	if(customer.money < remainder)
		return
	return list(
		"total" = amount,
		"subsidy" = subsidy,
		"personal" = remainder
	)

/proc/charge_department_service(datum/money_account/customer, department as text, amount as num, purpose as text, provider_name = "Station services" as text, list/result) as num
	var/datum/money_account/provider = GLOB.department_accounts[department]
	var/list/quote /*: list(text = num) */ = department_service_quote(customer, department, amount)
	if(!provider || !quote)
		return FALSE
	var/subsidy = num_or_null(quote["subsidy"])
	var/paid = num_or_null(quote["personal"])
	var/datum/money_account/station = GLOB.station_account
	if(!state_transaction(customer, TYPE_PROC_REF(/datum/money_account, settle_payment), list(provider, paid, purpose, provider_name, station, subsidy)))
		return FALSE
	if(subsidy > 0)
		SSsupply.service_subsidies += subsidy
		announce_account_transfer(station, provider, subsidy, "Subsidy: [purpose]", provider_name)
	if(result)
		result += quote
	return TRUE

/proc/charge_mob_for_department_service(mob/living/customer_mob, department as text, amount as num, purpose as text, provider_name as text) as num
	var/obj/item/card/id/id = customer_mob?.GetIdCard()
	var/datum/money_account/customer = id ? get_account(id.associated_account_number) : customer_mob?.mind?.initial_account()
	return charge_department_service(customer, department, amount, purpose, provider_name)

/proc/transfer_account_funds(datum/money_account/source, datum/money_account/target, amount as num, purpose as text, terminal_id = "Station budget ledger" as text) as num
	if(!state_transaction(source, TYPE_PROC_REF(/datum/money_account, settle_payment), list(target, amount, purpose, terminal_id)))
		return FALSE
	announce_account_transfer(source, target, amount, purpose, terminal_id)
	return TRUE

/datum/money_account/proc/checkpoint_payment(list/undo) as null
	state_undo(undo, src, PROC_REF(restore_payment), list(money, savings, total_revenue, total_expenses, monthly_income, monthly_expenses, monthly_income_sources?.Copy(), length(transaction_log)))

/datum/money_account/proc/restore_payment(balance as num, reserve as num, revenue as num, expenses as num, income as num, spent as num, list/sources, rows as num) as null
	set_money(balance)
	set_savings(reserve)
	set_total_revenue(revenue)
	set_total_expenses(expenses)
	set_monthly_income(income)
	set_monthly_expenses(spent)
	set_monthly_income_sources(sources)
	while(length(transaction_log) > rows)
		var/datum/transaction/entry = own_take_member(src, nameof(transaction_log), transaction_log[length(transaction_log)])
		if(!entry)
			CRASH("Failed to unwind ledger entry")
		qdel(entry)

/datum/money_account/proc/settle_payment(list/undo, datum/money_account/target, amount as num, purpose as text, terminal_id as text, datum/money_account/sponsor = null, subsidy = 0 as num) as num
	if(QDELETED(target) || target == src || suspended || target.suspended || !isnum(amount) || amount < 0 || subsidy < 0 || amount + subsidy <= 0 || available_funds() < amount)
		return FALSE
	if(subsidy && (QDELETED(sponsor) || sponsor == target || sponsor.suspended || sponsor.available_funds() < subsidy))
		return FALSE
	checkpoint_payment(undo)
	target.checkpoint_payment(undo)
	if(subsidy)
		if(sponsor != src)
			sponsor.checkpoint_payment(undo)
		if(!sponsor.debit(subsidy, target.owner_name, "Subsidy: [purpose]", terminal_id, FALSE) || !target.credit(subsidy, sponsor.owner_name, "Subsidy: [purpose]", terminal_id, FALSE))
			return FALSE
	return !amount || (debit(amount, target.owner_name, purpose, terminal_id, FALSE) && target.credit(amount, owner_name, purpose, terminal_id, FALSE))

/proc/announce_account_transfer(datum/money_account/source, datum/money_account/target, amount as num, purpose as text, terminal_id as text) as num
	emit_contract_event(CONTRACT_EVENT_MONEY_TRANSFERRED, list(
		"actor_account" = source.account_number,
		"actor_name" = source.owner_name,
		"actor_department" = source.department_id,
		"source_account" = source.account_number,
		"source_department" = source.department_id,
		"target_account" = target.account_number,
		"target_department" = target.department_id,
		"source_is_station" = source == GLOB.station_account,
		"target_is_department" = target.is_department_budget(),
		"purpose" = purpose,
		"terminal_id" = terminal_id,
		"metrics" = list("amount" = amount),
		"detail" = "Transferred [amount] Thalers from [source.owner_name] to [target.owner_name]",
	))
	return TRUE

/datum/transaction
	var/target_name = "" as text
	var/purpose = "" as text
	/// The amount moved, or the text shown for it (a negative amount in brackets).
	var/amount = 0 //: num|text
	var/date = "" as text
	var/time = "" as text
	var/source_terminal = "" as text

REGISTRY_MEMBERSHIP(/datum/money_account, REGISTRY_MONEY_ACCOUNTS)

/// A random account number no registered account already holds (two accounts sharing a number would answer each other's cards).
/proc/unused_account_number() as num
	READS_FROM() // the account registry is asked when a number is drawn, never cached
	var/number = rand(111111, 999999)
	while(get_account(number))
		number = rand(111111, 999999)
	return number

/proc/create_account(new_owner_name = "Default user" as text, starting_funds = 0 as num, obj/machinery/account_database/source_db, offmap = FALSE as num) as /datum/money_account

	//create a new account
	var/datum/money_account/M = new()
	M.offmap = offmap
	M.set_owner_name(new_owner_name)
	M.remote_access_pin = rand(1111, 111111)
	M.set_money(starting_funds)

	//create an entry in the account transaction log for when it was created
	var/datum/transaction/T = new()
	T.target_name = new_owner_name
	T.purpose = "Account creation"
	T.amount = starting_funds
	if(!source_db)
		//set a random date, time and location some time over the past few decades
		T.date = "[num2text(rand(1,28))] [pick("January","February","March","April","May","June","July","August","September","October","November","December")], 23[rand(12,19)]"
		T.time = "[rand(0,24)]:[rand(11,59)]"
		T.source_terminal = "NTGalaxyNet Terminal #[rand(111,1111)]"

		M.set_account_number(unused_account_number())
	else
		T.date = GLOB.current_date_string
		T.time = stationtime2text()
		T.source_terminal = source_db.machine_id

		while(get_account(GLOB.next_account_number))
			GLOB.next_account_number += rand(1,25)
		M.set_account_number(GLOB.next_account_number)
		GLOB.next_account_number += rand(1,25)

		//create a sealed package containing the account details
		var/obj/item/smallDelivery/P = new /obj/item/smallDelivery(source_db.loc)

		var/obj/item/paper/R = new /obj/item/paper(P)
		rel_set(P, nameof(P.wrapped), R)
		R.name = "Account information: [M.owner_name]"
		R.set_info(span_bold("Account details (confidential)") + "<br><hr><br>")
		R.set_info(R.info + ("<i>Account holder:</i> [M.owner_name]<br>"))
		R.set_info(R.info + ("<i>Account number:</i> [M.account_number]<br>"))
		R.set_info(R.info + ("<i>Account pin:</i> [M.remote_access_pin]<br>"))
		R.set_info(R.info + ("<i>Starting balance:</i> $[M.money]<br>"))
		R.set_info(R.info + ("<i>Date and time:</i> [stationtime2text()], [GLOB.current_date_string]<br><br>"))
		R.set_info(R.info + ("<i>Creation terminal ID:</i> [source_db.machine_id]<br>"))
		R.set_info(R.info + ("<i>Authorised NT officer overseeing creation:</i> [source_db.held_card.registered_name]<br>"))

		//stamp the paper
		if(!R.stamped)
			R.stamped = new
		R.stamped += /obj/item/stamp
		R.add_stamp_mark("paper_stamp-cent", 0, 0)
		R.set_stamps(R.stamps + ("<HR><i>This paper has been stamped by the Accounts Database.</i>"))

	//add the account
	rel_add(M, nameof(M.transaction_log), T)
	registry_join(REGISTRY_MONEY_ACCOUNTS, M)

	return M

/// Create an on-station account whose opening balance is transferred from the
/// station budget. The debit happens first so a suspended or underfunded
/// station account can never leave behind newly minted funds.
/proc/create_station_funded_account(new_owner_name as text, starting_funds as num, obj/machinery/account_database/source_db) as /datum/money_account
	if(!source_db || !new_owner_name || !isnum(starting_funds) || starting_funds < 0)
		return
	starting_funds = round(starting_funds)
	if(starting_funds > 0 && !GLOB.station_account?.debit(starting_funds, new_owner_name, "New account activation", source_db.machine_id, FALSE))
		return
	var/datum/money_account/account = create_account(new_owner_name, starting_funds, source_db)
	if(!account && starting_funds > 0)
		// This is restoration of already-owned internal money, so suspension must
		// freeze access rather than destroy the balance during rollback.
		GLOB.station_account?.credit(starting_funds, new_owner_name, "Reversal: new account activation", source_db.machine_id, FALSE, TRUE)
	return account

/proc/charge_to_account(attempt_account_number, source_name as text, purpose as text, terminal_id as text, amount as num) as num
	for(var/datum/money_account/D in REGISTRY_MEMBERS(REGISTRY_MONEY_ACCOUNTS))
		if(D.account_number == attempt_account_number && !D.suspended)
			if(amount > 0)
				return D.credit(amount, source_name, purpose, terminal_id)
			if(amount < 0)
				return D.debit(abs(amount), source_name, purpose, terminal_id)
			return TRUE

	return 0

//this returns the first account datum that matches the supplied accnum/pin combination, it returns null if the combination did not match any account
/proc/attempt_account_access(attempt_account_number as num, attempt_pin_number as num, security_level_passed = 0 as num) as /datum/money_account
	for(var/datum/money_account/D in REGISTRY_MEMBERS(REGISTRY_MONEY_ACCOUNTS))
		if(D.account_number == attempt_account_number)
			if( D.security_level <= security_level_passed && (!D.security_level || D.remote_access_pin == attempt_pin_number) )
				return D
			break

/proc/get_account(account_number as num) as /datum/money_account
	READS_FROM() // the account registry is asked when an action is chosen, never cached
	for(var/datum/money_account/D in REGISTRY_MEMBERS(REGISTRY_MONEY_ACCOUNTS))
		if(D.account_number == account_number)
			return D

/// Whether paying with this card needs its account PIN (ask it before paying: purchase_with_id_card() takes it).
/proc/id_card_needs_pin(obj/item/card/id/I) as num
	READS_FROM() // an account's security level is set when it is made and by its owner at a terminal: asked when a purchase is chosen, never cached
	var/datum/money_account/customer_account = get_account(I?.associated_account_number)
	return customer_account && customer_account.security_level != 0

//Performing purchases by ID card. `pin` is the PIN the customer entered, when the account needs one.
/proc/purchase_with_id_card(obj/item/card/id/I, mob/M, purchase_title = "Company" as text, purchase_terminal = "Terminal" as text, purchase_desc = "Purchase of Something" as text, price = 0 as num, datum/money_account/recipient, pin as num) as num
	// Check if account can pay at all
	var/datum/money_account/customer_account = get_account(I.associated_account_number)
	if(!customer_account)
		to_chat(M, span_warning("Error: Unable to access account. Please contact technical support if problem persists."))
		return FALSE
	if(customer_account.suspended)
		to_chat(M, span_warning("Unable to access account: account suspended."))
		return FALSE
	// Have the customer punch in the PIN before checking if there's enough money. Prevents people from figuring out acct is
	// empty at high security levels
	if(customer_account.security_level != 0) //If card requires pin authentication (ie seclevel 1 or 2)
		if(isnull(pin))
			to_chat(M, span_warning("Unable to access account: PIN required."))
			return FALSE
		customer_account = attempt_account_access(I.associated_account_number, pin, 2)
		if(!customer_account)
			to_chat(M, span_warning("Unable to access account: incorrect credentials."))
			return FALSE
	if(price > customer_account.money)
		to_chat(M, span_warning("Insufficient funds in account."))
		return FALSE
	if(price <= 0)
		return TRUE
	if(recipient)
		return transfer_account_funds(customer_account, recipient, price, purchase_desc, purchase_terminal)
	return customer_account.debit(price, "[purchase_title] (via [purchase_terminal])", purchase_desc, purchase_terminal)
