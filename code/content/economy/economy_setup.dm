//---- The following corporations are friendly with NanoTrasen and loosely enable trade and travel:
//Corporation NanoTrasen - Generalised / high tech research and phoron exploitation.
//Corporation Vessel Contracting - Ship and station construction, materials research.
//Corporation Osiris Atmospherics - Atmospherics machinery construction and chemical research.
//Corporation Second Red Cross Society - 26th century Red Cross reborn as a dominating economic force in biomedical science (research and materials).
//Corporation Blue Industries - High tech and high energy research, in particular into the mysteries of bluespace manipulation and power generation.
//Corporation Kusanagi Robotics - Founded by robotics legend Kaito Kusanagi in the 2070s, they have been on the forefront of mechanical augmentation and robotics development ever since.
//Corporation Free traders - Not so much a corporation as a loose coalition of spacers, Free Traders are a roving band of smugglers, traders and fringe elements following a rigid (if informal) code of loyalty and honour. Mistrusted by most corporations, they are tolerated because of their uncanny ability to smell out a profit.

//---- Descriptions of destination types
//Space stations can be purpose built for a number of different things, but generally require regular shipments of essential supplies.
//Corvettes are small, fast warships generally assigned to border patrol or chasing down smugglers.
//Battleships are large, heavy cruisers designed for slugging it out with other heavies or razing planets.
//Yachts are fast civilian craft, often used for pleasure or smuggling.
//Destroyers are medium sized vessels, often used for escorting larger ships but able to go toe-to-toe with them if need be.
//Frigates are medium sized vessels, often used for escorting larger ships. They will rapidly find themselves outclassed if forced to face heavy warships head on.

GLOBAL_VAR(current_date_string) //: text|null

GLOBAL_DATUM(vendor_account, /datum/money_account)
GLOBAL_DATUM(station_account, /datum/money_account)
GLOBAL_LIST_EMPTY_TYPED(department_accounts, /datum/money_account)
GLOBAL_VAR_INIT(num_financial_terminals, 1) //: num|null
GLOBAL_VAR_INIT(next_account_number, 0) //: num
GLOBAL_VAR_INIT(economy_init, 0) //: num|null

/proc/setup_economy() as num
	if(GLOB.economy_init)
		return 2

	GLOB.news_network.CreateFeedChannel("The Gibson Gazette", "Editor Mike Hammers", 1, 1)
	GLOB.news_network.CreateFeedChannel("Oculum Content Aggregator", "Oculus v6rev7", 1, 1)

	for(var/loc_type /*: path /datum/trade_destination */ in subtypesof(/datum/trade_destination))
		var/datum/trade_destination/D = new loc_type
		GLOB.weighted_randomevent_locations[D] = length(D.viable_random_events)
		GLOB.weighted_mundaneevent_locations[D] = D.mundane_probability

	create_station_account()

	for(var/department in GLOB.station_departments)
		create_department_account(department)
	create_department_account("Vendor")
	rel_set(GLOB, nameof(GLOB.vendor_account), GLOB.department_accounts["Vendor"])

	for(var/obj/item/retail_scanner/RS in REGISTRY_MEMBERS(REGISTRY_TRANSACTION_DEVICES))
		if(RS.account_to_connect)
			RS.till.link_provider(GLOB.department_accounts[RS.account_to_connect])
	for(var/obj/machinery/cash_register/CR in REGISTRY_MEMBERS(REGISTRY_TRANSACTION_DEVICES))
		if(CR.account_to_connect)
			CR.till.link_provider(GLOB.department_accounts[CR.account_to_connect])
	for(var/obj/machinery/department_storefront/store in REGISTRY_MEMBERS(REGISTRY_TRANSACTION_DEVICES))
		rel_set(store, nameof(store.linked_account), GLOB.department_accounts[store.department_id])

	GLOB.current_date_string = "[num2text(rand(1,31))] [pick("January","February","March","April","May","June","July","August","September","October","November","December")], [GLOB.game_year]"

	GLOB.economy_init = 1
	return 1

/proc/create_station_account() as null
	if(!GLOB.station_account)
		GLOB.next_account_number = rand(111111, 999999)

		rel_set(GLOB, nameof(GLOB.station_account), new /datum/money_account)
		GLOB.station_account.set_owner_name("[station_name()] Station Account")
		GLOB.station_account.set_account_number(rand(111111, 999999))
		GLOB.station_account.remote_access_pin = rand(1111, 111111)
		GLOB.station_account.set_money(75000)
		GLOB.station_account.set_department_id("Station")
		GLOB.station_account.set_is_budget_account(TRUE)

		//create an entry in the account transaction log for when it was created
		var/datum/transaction/T = new()
		T.target_name = GLOB.station_account.owner_name
		T.purpose = "Account creation"
		T.amount = 75000
		T.date = "2nd April, 2555"
		T.time = "11:24"
		T.source_terminal = "Biesel GalaxyNet Terminal #277"

		//add the account
		rel_add(GLOB.station_account, nameof(/datum/money_account::transaction_log), T)
		registry_join(REGISTRY_MONEY_ACCOUNTS, GLOB.station_account)

/proc/create_department_account(department as text) as null
	GLOB.next_account_number = rand(111111, 999999)

	var/datum/money_account/department_account = new()
	department_account.set_owner_name("[department] Account")
	department_account.set_account_number(unused_account_number())
	department_account.remote_access_pin = rand(1111, 111111)
	department_account.set_money(5000)
	department_account.set_department_id(department)
	department_account.set_is_budget_account(TRUE)

	//create an entry in the account transaction log for when it was created
	var/datum/transaction/T = new()
	T.target_name = department_account.owner_name
	T.purpose = "Account creation"
	T.amount = department_account.money
	T.date = "2nd April, 2555"
	T.time = "11:24"
	T.source_terminal = "Biesel GalaxyNet Terminal #277"

	//add the account
	rel_add(department_account, nameof(department_account.transaction_log), T)
	registry_join(REGISTRY_MONEY_ACCOUNTS, department_account)

	GLOB.department_accounts[department] = department_account
