/// Cargo market listing, bid and transaction numbers ("MKT-L-3"), one sequence; the market restarts it when it is rebuilt.
SERIAL_DEF(market, 1, FALSE)

/// A reusable description of goods an external buyer will accept. Market
/// demand is expressed as ordinary type paths and economic provenance; it does
/// not require dedicated export items or shipment machinery.
/datum/cargo_market_profile
	abstract_type = /datum/cargo_market_profile
	var/id as text|null
	var/name = "General freight" as text
	var/description = "Commercially useful station freight." as text
	var/minimum_units = 4 as num
	var/maximum_units = 12 as num
	var/base_price_multiplier = 1.25 as num

TYPE_TABLE_DECLARE(/datum/cargo_market_profile, accepted_type_paths, list())
TYPE_TABLE_DECLARE(/datum/cargo_market_profile, accepted_departments, list())

/datum/cargo_market_profile/proc/matches(obj/item) as num
	if(!istype(item))
		return FALSE
	var/list/type_paths = TYPE_TABLE_GET(src, accepted_type_paths)
	if(length(type_paths))
		var/type_match = FALSE
		for(var/type_path in type_paths)
			if(istype(item, type_path))
				type_match = TRUE
				break
		if(!type_match)
			return FALSE
	var/list/departments /*: list(text) */ = TYPE_TABLE_GET(src, accepted_departments)
	if(length(departments) && !(STATE_PEEK(item, economy, economic_department) in departments))
		return FALSE
	return length(type_paths) || STATE_PEEK(item, economy, economic_export_value) > 0

/datum/cargo_market_profile/materials
	id = "materials"
	name = "Bulk construction materials"
	description = "Processed material stacks suitable for industrial resale."
	minimum_units = 20
	maximum_units = 80
	base_price_multiplier = 1.3

TYPE_TABLE(/datum/cargo_market_profile/materials, accepted_type_paths, list(/obj/item/stack/material))

/datum/cargo_market_profile/research_goods
	id = "research_goods"
	name = "Research prototypes"
	description = "Traceable devices manufactured by the Research department."
	minimum_units = 3
	maximum_units = 8
	base_price_multiplier = 1.45

TYPE_TABLE(/datum/cargo_market_profile/research_goods, accepted_departments, list(DEPARTMENT_RESEARCH))

/datum/cargo_market_profile/engineering_goods
	id = "engineering_goods"
	name = "Engineering assemblies"
	description = "Station-built technical equipment with Engineering provenance."
	minimum_units = 3
	maximum_units = 9
	base_price_multiplier = 1.35

TYPE_TABLE(/datum/cargo_market_profile/engineering_goods, accepted_departments, list(DEPARTMENT_ENGINEERING))

/datum/cargo_market_profile/medical_goods
	id = "medical_goods"
	name = "Medical and biological products"
	description = "Preserved organs, vaccines, and other clinical products."
	minimum_units = 3
	maximum_units = 10
	base_price_multiplier = 1.5

TYPE_TABLE(/datum/cargo_market_profile/medical_goods, accepted_type_paths, list( \
		/obj/item/organ/internal, \
		/obj/item/reagent_containers/glass/beaker/vial/vaccine, \
	))

/datum/cargo_market_profile/food
	id = "food"
	name = "Prepared provisions"
	description = "Prepared meals and packaged food for off-station distribution."
	minimum_units = 6
	maximum_units = 18
	base_price_multiplier = 1.3

TYPE_TABLE(/datum/cargo_market_profile/food, accepted_type_paths, list(/obj/item/reagent_containers/food))

/datum/cargo_market_profile/weapons
	id = "weapons"
	name = "Controlled armaments"
	description = "Weapons and ammunition accepted under the buyer's own end-user certification."
	minimum_units = 2
	maximum_units = 7
	base_price_multiplier = 1.55

TYPE_TABLE(/datum/cargo_market_profile/weapons, accepted_type_paths, list( \
		/obj/item/gun, \
		/obj/item/ammo_casing, \
		/obj/item/ammo_magazine, \
	))

/datum/cargo_market_profile/frontier_salvage
	id = "frontier_salvage"
	name = "Frontier salvage and samples"
	description = "Recovered salvage and catalogued research samples."
	minimum_units = 3
	maximum_units = 12
	base_price_multiplier = 1.4

TYPE_TABLE(/datum/cargo_market_profile/frontier_salvage, accepted_type_paths, list( \
		/obj/item/salvage, \
		/obj/item/research_sample, \
		/obj/item/storage/sample_container, \
	))

/datum/cargo_market_profile/general_manufactured
	id = "general_manufactured"
	name = "Station-manufactured goods"
	description = "Traceable station products from any operational department."
	minimum_units = 4
	maximum_units = 12
	base_price_multiplier = 1.25

/// One persistent external market participant. Listings and bids are temporary
/// round objects generated from these capabilities.
/datum/cargo_market_counterparty
	abstract_type = /datum/cargo_market_counterparty
	var/id as text|null
	var/name as text|null
	var/faction_id as text|null
	var/description as text|null
	var/seller_price_multiplier = 1 as num
	var/buyer_price_multiplier = 1 as num
	var/covert = FALSE as num
	var/allows_contraband = FALSE as num
	var/legal_class = CARGO_MARKET_LEGAL_PUBLIC as text
	var/active_cover_name //: text|null
	/// The trader's own regard for the station, earned deal by deal (one of the three standing layers that set its prices).
	var/trader_standing = REPUTATION_NEUTRAL as num

TYPE_TABLE_DECLARE(/datum/cargo_market_counterparty, seller_groups, list())

TYPE_TABLE_DECLARE(/datum/cargo_market_counterparty, buyer_profiles, list())

/// Names a covert counterparty trades under (one is picked per rotation). Null: its own name.
TYPE_TABLE_DECLARE(/datum/cargo_market_counterparty, cargo_cover_names, null)

/datum/cargo_market_counterparty/proc/change_trader_standing(delta as num) as null
	trader_standing = CLAMP(trader_standing + delta, REPUTATION_MINIMUM, REPUTATION_MAXIMUM)

/datum/cargo_market_counterparty/proc/rotate_cover() as null
	var/list/names /*: list(text) */ = TYPE_TABLE_GET(src, cargo_cover_names)
	active_cover_name = length(names) ? pick(names) : name

/datum/cargo_market_counterparty/nanotrasen
	id = "nt_logistics"
	name = "NanoTrasen Central Logistics"
	faction_id = REPUTATION_FACTION_NANOTRASEN
	description = "The station operator's broad internal procurement and resale network."
	seller_price_multiplier = 0.95
	buyer_price_multiplier = 1.05

TYPE_TABLE(/datum/cargo_market_counterparty/nanotrasen, seller_groups, list("Supplies", "Engineering", "Security", "Vendor Refills"))

TYPE_TABLE(/datum/cargo_market_counterparty/nanotrasen, buyer_profiles, list(/datum/cargo_market_profile/general_manufactured, /datum/cargo_market_profile/materials))

/datum/cargo_market_counterparty/solgov
	id = "solgov_procurement"
	name = "SolGov Civil Procurement Office"
	faction_id = REPUTATION_FACTION_SOLGOV
	description = "A regulated public-sector buyer and emergency-equipment supplier."

TYPE_TABLE(/datum/cargo_market_counterparty/solgov, seller_groups, list("Security", "Medical", "Atmospherics"))

TYPE_TABLE(/datum/cargo_market_counterparty/solgov, buyer_profiles, list(/datum/cargo_market_profile/medical_goods, /datum/cargo_market_profile/food))

/datum/cargo_market_counterparty/xion
	id = "xion_industrial"
	name = "Xion Industrial Leasing Exchange"
	faction_id = REPUTATION_FACTION_XION
	description = "A leasing exchange for industrial and frontier equipment, with a standing appetite for fabricated hardware."
	seller_price_multiplier = 1.05
	buyer_price_multiplier = 1.1

TYPE_TABLE(/datum/cargo_market_counterparty/xion, seller_groups, list("Engineering", "Robotics"))

TYPE_TABLE(/datum/cargo_market_counterparty/xion, buyer_profiles, list(/datum/cargo_market_profile/engineering_goods, /datum/cargo_market_profile/materials))

/datum/cargo_market_counterparty/eclipse
	id = "eclipse_acquisitions"
	name = "Eclipse Advanced Acquisitions"
	faction_id = REPUTATION_FACTION_ECLIPSE
	description = "A high-technology broker purchasing prototypes and supplying specialist hardware."
	seller_price_multiplier = 1.15
	buyer_price_multiplier = 1.15
	legal_class = CARGO_MARKET_LEGAL_RESTRICTED

TYPE_TABLE(/datum/cargo_market_counterparty/eclipse, seller_groups, list("Science", "Robotics", "Munitions"))

TYPE_TABLE(/datum/cargo_market_counterparty/eclipse, buyer_profiles, list(/datum/cargo_market_profile/research_goods, /datum/cargo_market_profile/weapons))

/datum/cargo_market_counterparty/syndicate
	id = "syndicate_brokerage"
	name = "Red Ledger Brokerage"
	faction_id = REPUTATION_FACTION_SYNDICATE
	description = "An encrypted grey-market clearinghouse with no recognized legal identity."
	seller_price_multiplier = 1.25
	buyer_price_multiplier = 1.25
	covert = TRUE
	allows_contraband = TRUE
	legal_class = CARGO_MARKET_LEGAL_COVERT

TYPE_TABLE(/datum/cargo_market_counterparty/syndicate, cargo_cover_names, list( \
	"Grey Meridian Medical", \
	"Helix Transit Cooperative", \
	"Kestrel Industrial Recovery", \
	"Orpheus Research Brokerage", \
	"Redwood Frontier Logistics", \
))

TYPE_TABLE(/datum/cargo_market_counterparty/syndicate, seller_groups, list("Munitions", "Miscellaneous", "Supplies"))

TYPE_TABLE(/datum/cargo_market_counterparty/syndicate, buyer_profiles, list(/datum/cargo_market_profile/weapons, /datum/cargo_market_profile/research_goods, /datum/cargo_market_profile/medical_goods))

/datum/cargo_market_counterparty/traders_guild
	id = "itg_exchange"
	name = "Interstellar Traders' Guild Exchange"
	faction_id = REPUTATION_FACTION_TRADERS_GUILD
	description = "A competitive clearinghouse for independent merchants and freeport wholesalers."
	seller_price_multiplier = 0.9
	buyer_price_multiplier = 1.1

TYPE_TABLE(/datum/cargo_market_counterparty/traders_guild, seller_groups, list("Miscellaneous", "Materials", "Recreation", "Costumes"))

TYPE_TABLE(/datum/cargo_market_counterparty/traders_guild, buyer_profiles, list(/datum/cargo_market_profile/general_manufactured, /datum/cargo_market_profile/frontier_salvage))

/datum/cargo_market_counterparty/talon
	id = "talon_outfitters"
	name = "TALON Frontier Outfitters"
	faction_id = REPUTATION_FACTION_TALON
	description = "A frontier outfitter trading in field equipment, salvage, and expedition supplies."

TYPE_TABLE(/datum/cargo_market_counterparty/talon, seller_groups, list("Hardsuits", "Voidsuits", "Engineering", "Atmospherics"))

TYPE_TABLE(/datum/cargo_market_counterparty/talon, buyer_profiles, list(/datum/cargo_market_profile/frontier_salvage, /datum/cargo_market_profile/engineering_goods))

/datum/cargo_market_counterparty/workers_union
	id = "union_cooperative"
	name = "Workers' Union Cooperative"
	faction_id = REPUTATION_FACTION_WORKERS_UNION
	description = "A worker-owned purchasing cooperative focused on tools, provisions, and locally made goods."
	seller_price_multiplier = 0.95

TYPE_TABLE(/datum/cargo_market_counterparty/workers_union, seller_groups, list("Materials", "Supplies", "Hospitality"))

TYPE_TABLE(/datum/cargo_market_counterparty/workers_union, buyer_profiles, list(/datum/cargo_market_profile/food, /datum/cargo_market_profile/engineering_goods, /datum/cargo_market_profile/general_manufactured))

/datum/cargo_market_counterparty/veymed
	id = "veymed_distribution"
	name = "Vey-Medical Distribution"
	faction_id = REPUTATION_FACTION_VEYMED
	description = "Vey-Medical's clinical supply and biological product exchange."
	seller_price_multiplier = 1.05
	buyer_price_multiplier = 1.15

TYPE_TABLE(/datum/cargo_market_counterparty/veymed, seller_groups, list("Medical", "Robotics"))

TYPE_TABLE(/datum/cargo_market_counterparty/veymed, buyer_profiles, list(/datum/cargo_market_profile/medical_goods, /datum/cargo_market_profile/research_goods))

/datum/cargo_market_listing
	var/id as text|null
	var/counterparty_id as text|null
	var/datum/supply_pack/pack
	var/unit_price = 0 as num
	var/stock = 0 as num
	COOLDOWN_DECLARE(expires_at)
	var/cover_name //: text|null
	var/reservation_key as text|null
	var/reserved_account = 0 as num
	var/retired = FALSE as num

/datum/cargo_market_bid
	var/id as text|null
	var/counterparty_id as text|null
	var/datum/cargo_market_profile/profile
	var/target_units = 0 as num
	var/fulfilled_units = 0 as num
	var/price_multiplier = 1 as num
	COOLDOWN_DECLARE(expires_at)
	var/completed_at = 0 as num
	var/cover_name //: text|null
	var/reservation_key as text|null
	var/reserved_account = 0 as num

CAPABILITIES(/datum/cargo_market_bid)
	owns_one(nameof(profile), /datum/cargo_market_profile)


/datum/cargo_market_bid/proc/remaining_units() as num
	return max(0, target_units - fulfilled_units)

/datum/cargo_market_transaction
	var/id as text|null
	var/transaction_type as text|null
	var/counterparty_id as text|null
	var/cover_name //: text|null
	var/description as text|null
	var/value = 0 as num
	var/account_number = 0 as num
	var/principal_account = 0 as num
	var/occurred_at = 0 as num
	var/covert = FALSE as num
	var/trace_strength = 0 as num
	var/detected = FALSE as num
	var/detected_account = 0 as num
	var/detected_contact_account = 0 as num
	var/list/audited_accounts //: list(text = num)
	var/reservation_key as text|null

/datum/cargo_market_transaction/New()
	. = ..()
	audited_accounts = list()

/obj/structure/closet/crate
	/// Optional routing selected at the Cargo console. Unmatched contents still
	/// receive the ordinary spot-market price rather than being destroyed.
	var/cargo_market_bid_id as text|null
	var/cargo_market_router_account = 0 as num
	var/cargo_market_contract_key as text|null

/datum/exported_crate
	var/market_bid_id //: text|null
	var/market_counterparty_id //: text|null
	var/market_router_account = 0 as num
	var/market_premium = 0 as num
	var/market_cover_name //: text|null
	var/market_contract_key //: text|null

/datum/supply_order
	var/market_listing_id //: text|null
	var/market_counterparty_id //: text|null
	var/market_requester_account = 0 as num
	var/quoted_price = 0 as num
	var/market_stock_reserved = FALSE as num
	var/market_cover_name //: text|null
	var/market_contract_key //: text|null
	var/market_contract_funded = FALSE as num

/datum/system/supply
	var/list/market_counterparties //: list(text = /datum/cargo_market_counterparty)
	var/list/market_listings //: list(text = /datum/cargo_market_listing)
	var/list/market_bids //: list(text = /datum/cargo_market_bid)
	var/list/market_transactions //: list(/datum/cargo_market_transaction)
	COOLDOWN_DECLARE(next_market_refresh)
	var/market_generation = 0 as num

/datum/system/supply/proc/initialize_cargo_market() as null
	rel_clear(src, nameof(market_counterparties))
	rel_clear(src, nameof(market_listings))
	rel_clear(src, nameof(market_bids))
	rel_clear(src, nameof(market_transactions))
	rel_take_all(src, nameof(market_counterparties))
	rel_take_all(src, nameof(market_listings))
	rel_take_all(src, nameof(market_bids))
	rel_take_all(src, nameof(market_transactions))
	serial_reset(market)
	market_generation = 0
	initialize_trade_ships()
	for(var/counterparty_type /*: path /datum/cargo_market_counterparty */ as anything in subtypesof(/datum/cargo_market_counterparty))
		if(is_abstract(counterparty_type))
			continue
		var/datum/cargo_market_counterparty/counterparty = new counterparty_type
		counterparty.rotate_cover()
		rel_add(src, nameof(market_counterparties), counterparty, counterparty.id)
	refresh_cargo_market()

/// The three layers of standing that set a trader's prices for the station: the station's standing with the trader's faction,
/// the trading department's standing with that faction, and the trader's own regard for the station (earned deal by deal).
/// Each layer moves prices by up to its weight at full standing (Revered or Hated). Returns one row per layer.
/datum/system/supply/proc/trade_standing_layers(datum/cargo_market_counterparty/counterparty, department = DEPARTMENT_CARGO as text) as /list /*returns: list(record(layer = text, label = text, standing = num, tier = text, effect = num))*/
	var/list/layers /*: list(record(layer = text, label = text, standing = num, tier = text, effect = num)) */ = list()
	if(!counterparty)
		return layers
	var/station_standing = counterparty.faction_id ? get_station_faction_reputation(counterparty.faction_id) : REPUTATION_NEUTRAL
	var/department_standing = counterparty.faction_id ? get_department_faction_reputation(department, counterparty.faction_id) : null
	if(!isnum(department_standing))
		department_standing = station_standing
	layers += list(trade_standing_layer(TRADE_STANDING_STATION, "Station", station_standing, TRADE_STANDING_STATION_WEIGHT))
	layers += list(trade_standing_layer(TRADE_STANDING_DEPARTMENT, department, department_standing, TRADE_STANDING_DEPARTMENT_WEIGHT))
	layers += list(trade_standing_layer(TRADE_STANDING_TRADER, "Trader", counterparty.trader_standing, TRADE_STANDING_TRADER_WEIGHT))
	return layers

/datum/system/supply/proc/trade_standing_layer(layer as text, label as text, standing as num, weight as num) as /list /*returns: record(layer = text, label = text, standing = num, tier = text, effect = num)*/
	var/clamped = CLAMP(standing, REPUTATION_HATED, REPUTATION_REVERED)
	return list(
		"layer" = layer,
		"label" = label,
		"standing" = round(standing),
		"tier" = reputation_rank(standing),
		"effect" = round(clamped / REPUTATION_REVERED * weight, 0.001),
	)

/// The combined price effect of the three standing layers, -0.15..+0.15: buying is that much cheaper, selling that much dearer.
/datum/system/supply/proc/trade_standing_effect(datum/cargo_market_counterparty/counterparty, department = DEPARTMENT_CARGO as text) as num
	. = 0
	for(var/list/layer as anything in trade_standing_layers(counterparty, department))
		. += layer["effect"]

/// The layers and their sum as one log fragment.
/datum/system/supply/proc/trade_standing_log_text(datum/cargo_market_counterparty/counterparty, department = DEPARTMENT_CARGO as text) as text
	var/list/parts /*: list(text) */ = list()
	var/total = 0
	for(var/list/layer as anything in trade_standing_layers(counterparty, department))
		parts += "[layer["label"]] [layer["standing"]] ([layer["effect"] >= 0 ? "+" : ""][round(layer["effect"] * 100, 0.1)]%)"
		total += layer["effect"]
	return "standing [jointext(parts, ", ")] = [total >= 0 ? "+" : ""][round(total * 100, 0.1)]%"

/// The standing layers for a console window: each layer's standing, tier and price effect in percent, and the total.
/datum/system/supply/proc/trade_standing_ui_data(datum/cargo_market_counterparty/counterparty, department = DEPARTMENT_CARGO as text) as /list /*returns: list(text = list(list(text = null|num|text))|num)*/
	var/list/rows = list()
	var/total = 0
	for(var/list/layer as anything in trade_standing_layers(counterparty, department))
		rows += list(list(
			"layer" = layer["layer"],
			"label" = layer["label"],
			"standing" = layer["standing"],
			"tier" = layer["tier"],
			"effect" = round(layer["effect"] * 100, 0.1),
		))
		total += layer["effect"]
	return list("layers" = rows, "effect" = round(total * 100, 0.1))

/// Change a trader's own regard for the station by `delta` (logged with why).
/datum/system/supply/proc/adjust_trader_standing(datum/cargo_market_counterparty/counterparty, delta as num, reason as text) as null
	if(!counterparty || !delta)
		return
	var/before = counterparty.trader_standing
	counterparty.change_trader_standing(delta)
	log_game("Trade standing: [counterparty.name] ([counterparty.id]) trader standing [before] -> [counterparty.trader_standing] ([delta > 0 ? "+" : ""][delta], [reason]).")

/datum/system/supply/proc/cargo_market_seller_price(datum/cargo_market_counterparty/counterparty, datum/supply_pack/pack) as num
	var/reputation_factor = 1 - trade_standing_effect(counterparty)
	var/market_factor = rand(90, 115) / 100
	return max(1, round(pack_price(pack) * counterparty.seller_price_multiplier * reputation_factor * market_factor))

/datum/system/supply/proc/cargo_market_buyer_multiplier(datum/cargo_market_counterparty/counterparty, datum/cargo_market_profile/profile) as num
	var/reputation_factor = 1 + trade_standing_effect(counterparty)
	var/market_factor = rand(90, 115) / 100
	return max(1.05, round(profile.base_price_multiplier * counterparty.buyer_price_multiplier * reputation_factor * market_factor, 0.01))

/datum/system/supply/proc/refresh_cargo_market() as null
	var/list/listing_ids /*: list(text = /datum/cargo_market_listing) */ = market_listings?.Copy()
	for(var/listing_id in listing_ids)
		var/datum/cargo_market_listing/existing_listing = market_listings?[listing_id]
		if(trade_ship_holds(existing_listing.visit_id))
			continue
		if(!(existing_listing.reservation_key && existing_listing.stock > 0 && COOLDOWN_RUNNING(existing_listing, expires_at)))
			rel_add(src, nameof(market_listings), null, listing_id) // disposes of the owned listing
	var/list/bid_ids /*: list(text = /datum/cargo_market_bid) */ = market_bids?.Copy()
	for(var/bid_id in bid_ids)
		var/datum/cargo_market_bid/existing_bid = market_bids?[bid_id]
		if(trade_ship_holds(existing_bid.visit_id))
			continue
		if(!(existing_bid.reservation_key && !existing_bid.completed_at && COOLDOWN_RUNNING(existing_bid, expires_at)))
			rel_add(src, nameof(market_bids), null, bid_id) // disposes of the owned bid
	market_generation++
	var/expiry = world.time + CARGO_MARKET_REFRESH_INTERVAL
	for(var/counterparty_id in market_counterparties)
		var/datum/cargo_market_counterparty/counterparty = market_counterparties?[counterparty_id]
		counterparty.rotate_cover()
		var/list/eligible_packs /*: list(/datum/supply_pack) */ = list()
		var/list/groups /*: list(text) */ = TYPE_TABLE_GET(counterparty, seller_groups)
		for(var/pack_name in supply_pack)
			var/datum/supply_pack/pack = supply_pack[pack_name]
			if(!(pack.group in groups) || (!counterparty.allows_contraband && pack.contraband))
				continue
			eligible_packs += pack
		for(var/listing_index in 1 to min(CARGO_MARKET_LISTINGS_PER_PARTY, length(eligible_packs)))
			var/datum/supply_pack/selected_pack = pick_n_take(eligible_packs)
			var/datum/cargo_market_listing/listing = new
			listing.id = "MKT-L-[next_serial(market)]"
			listing.counterparty_id = counterparty.id
			listing.pack = selected_pack
			listing.unit_price = cargo_market_seller_price(counterparty, selected_pack)
			listing.stock = rand(1, 4)
			listing.expires_at = expiry
			listing.cover_name = counterparty.active_cover_name
			rel_add(src, nameof(market_listings), listing, listing.id)
		var/list/profile_paths = TYPE_TABLE_COPY(counterparty, buyer_profiles)
		for(var/bid_index in 1 to min(CARGO_MARKET_BIDS_PER_PARTY, length(profile_paths)))
			var/profile_path = pick_n_take(profile_paths)
			var/datum/cargo_market_profile/profile = new profile_path
			var/datum/cargo_market_bid/bid = new
			bid.id = "MKT-B-[next_serial(market)]"
			bid.counterparty_id = counterparty.id
			rel_set(bid, nameof(bid.profile), profile)
			bid.target_units = rand(profile.minimum_units, profile.maximum_units)
			bid.price_multiplier = cargo_market_buyer_multiplier(counterparty, profile)
			bid.expires_at = expiry
			bid.cover_name = counterparty.active_cover_name
			rel_add(src, nameof(market_bids), bid, bid.id)
	next_market_refresh = expiry

/datum/system/supply/proc/process_cargo_market() as null
	process_trade_ships()
	if(COOLDOWN_LAPSED(src, next_market_refresh))
		refresh_cargo_market()

/datum/system/supply/proc/market_counterparty_visible(datum/cargo_market_counterparty/counterparty, mob/living/user, console_unlocked = FALSE as num) as num
	if(!counterparty?.covert)
		return TRUE
	return console_unlocked || has_faction_market_access(user, counterparty.faction_id)

/datum/system/supply/proc/market_true_identity_visible(datum/cargo_market_counterparty/counterparty, mob/living/user) as num
	if(!counterparty?.covert)
		return TRUE
	var/datum/money_account/account = contract_account_for_mob(user)
	var/datum/faction_agent_record/record = account && GLOB.station_faction_relations.get_agent_record(account.account_number)
	return record?.faction_id == counterparty.faction_id

/datum/system/supply/proc/market_display_name(datum/cargo_market_counterparty/counterparty, mob/living/user, cover_name as text) as text
	if(!counterparty)
		return "Spot market"
	if(market_true_identity_visible(counterparty, user))
		return counterparty.name
	return cover_name || counterparty.active_cover_name || "Independent brokerage"

/datum/system/supply/proc/market_reserved_access(reserved_account as num, mob/living/user, reservation_key as text) as num
	if(!reserved_account)
		return TRUE
	var/datum/money_account/account = contract_account_for_mob(user)
	if(!account)
		return FALSE
	if(account.account_number == reserved_account)
		return TRUE
	var/datum/contract/faction_agent/contact_contract = SScontracts?.agent_contact_contract(account.account_number, null, reservation_key)
	return contact_contract?.owner_account_number == reserved_account

/datum/system/supply/proc/market_counterparty_access(datum/cargo_market_counterparty/counterparty, mob/living/user, console_unlocked = FALSE as num) as num
	if(!counterparty)
		return FALSE
	if(counterparty.legal_class == CARGO_MARKET_LEGAL_COVERT)
		return console_unlocked || has_faction_market_access(user, counterparty.faction_id)
	return TRUE

/datum/system/supply/proc/market_listing(listing_id as text) as /datum/cargo_market_listing
	return market_listings?[listing_id]

/datum/system/supply/proc/market_bid(bid_id as text) as /datum/cargo_market_bid
	return market_bids?[bid_id]

/datum/system/supply/proc/order_price(datum/supply_order/order) as num
	return order?.quoted_price > 0 ? order.quoted_price : pack_price(order.supply_pack_of())

/datum/system/supply/proc/market_contract_funding(reservation_key as text, mob/living/user, price as num) as /datum/contract/faction_agent
	if(!reservation_key || !isnum(price) || price <= 0)
		return null
	var/datum/money_account/account = contract_account_for_mob(user)
	for(var/datum/contract/faction_agent/contract in SScontracts?.active_contracts)
		if(contract.offer_key != reservation_key || !market_reserved_access(contract.owner_account_number, user, reservation_key))
			continue
		if(contract.market_allowance - contract.market_spend >= price && account)
			return contract
	return null

/datum/system/supply/proc/request_market_order(datum/cargo_market_listing/listing, mob/living/user, reason as text, console_unlocked = FALSE as num, personal_funding = FALSE as num, contract_funding = FALSE as num) /*returns: num|/datum/supply_order*/
	var/datum/cargo_market_counterparty/counterparty = market_counterparties?[listing?.counterparty_id]
	if(!listing || listing.retired || !counterparty || listing.stock <= 0 || COOLDOWN_LAPSED(listing, expires_at) || !market_counterparty_access(counterparty, user, console_unlocked) || !market_reserved_access(listing.reserved_account, user, listing.reservation_key))
		return FALSE
	var/datum/contract/faction_agent/funding_contract
	if(contract_funding)
		funding_contract = market_contract_funding(listing.reservation_key, user, listing.unit_price)
		if(!funding_contract)
			return FALSE
	listing.stock--
	var/datum/supply_order/order = create_order(
		listing.pack,
		user,
		reason,
		personal_funding && !contract_funding,
		listing.id,
		counterparty.id,
		listing.unit_price,
	)
	if(!order)
		listing.stock++
		return FALSE
	order.market_stock_reserved = TRUE
	order.set_market_cover_name(listing.cover_name)
	order.market_contract_key = listing.reservation_key
	if(funding_contract)
		funding_contract.market_spend += listing.unit_price
		order.set_personal_order(TRUE)
		order.funding_account_number = funding_contract.owner_account_number
		order.set_paid_amount(listing.unit_price)
		order.set_market_contract_funded(TRUE)
	for(var/datum/supply_order/admin_order in adm_order_history)
		if(admin_order.ordernum == order.ordernum)
			admin_order.market_stock_reserved = TRUE
			admin_order.set_market_cover_name(listing.cover_name)
			admin_order.market_contract_key = listing.reservation_key
			admin_order.set_personal_order(order.personal_order)
			admin_order.funding_account_number = order.funding_account_number
			admin_order.set_paid_amount(order.paid_amount)
			admin_order.set_market_contract_funded(order.market_contract_funded)
			break
	return order

/datum/system/supply/proc/release_market_contract_funding(datum/supply_order/order) as num
	if(!order?.market_contract_funded || !order.market_contract_key || order.paid_amount <= 0)
		return FALSE
	for(var/datum/contract/faction_agent/contract in SScontracts?.active_contracts + SScontracts?.grace_contracts)
		if(contract.offer_key != order.market_contract_key)
			continue
		contract.market_spend = max(0, contract.market_spend - order.paid_amount)
		break
	order.set_market_contract_funded(FALSE)
	return TRUE

/datum/system/supply/proc/release_market_order_reservation(datum/supply_order/order) as num
	if(!order?.market_stock_reserved)
		return FALSE
	var/datum/cargo_market_listing/listing = market_listing(order.market_listing_id)
	if(listing && !listing.retired && COOLDOWN_RUNNING(listing, expires_at))
		listing.stock++
	order.market_stock_reserved = FALSE
	return TRUE

/datum/system/supply/proc/complete_market_order(datum/supply_order/order) as num
	if(!order?.market_counterparty_id)
		return FALSE
	order.market_stock_reserved = FALSE
	var/datum/cargo_market_counterparty/counterparty = market_counterparties?[order.market_counterparty_id]
	var/datum/cargo_market_listing/listing = market_listing(order.market_listing_id)
	if(!counterparty)
		return FALSE
	var/datum/cargo_market_transaction/transaction = record_market_transaction(CARGO_MARKET_BUY, counterparty.id, "Purchased [order.supply_pack_of().name] (order #[order.ordernum])", order.paid_amount, order.market_requester_account, order.market_cover_name, order.market_contract_key)
	adjust_station_faction_reputation(counterparty.faction_id, 1)
	adjust_department_faction_reputation(order.funding_department, counterparty.faction_id, 2)
	adjust_trader_standing(counterparty, TRADE_TRADER_STANDING_PURCHASE, "order #[order.ordernum] completed")
	if(order.market_requester_account)
		adjust_personal_faction_reputation(order.market_requester_account, counterparty.faction_id, 4)
	var/datum/supply_pack/order_pack = order.supply_pack_of()
	emit_contract_event(CONTRACT_EVENT_CARGO_MARKET_PURCHASE, list(
		"actor_account" = order.market_requester_account,
		"principal_account" = listing?.reserved_account,
		"department" = order.funding_department,
		"funding_department" = order.funding_department,
		"counterparty_id" = counterparty.id,
		"faction_id" = counterparty.faction_id,
		"listing_id" = order.market_listing_id,
		"market_contract_key" = order.market_contract_key,
		"market_transaction_id" = transaction?.id,
		"market_funding" = order.market_contract_funded ? CARGO_MARKET_FUNDING_CONTRACT : (order.personal_order ? CARGO_MARKET_FUNDING_PERSONAL : CARGO_MARKET_FUNDING_DEPARTMENT),
		"order_id" = order.ordernum,
		"pack_type" = order.supply_pack_of().type,
		"pack_group" = order.supply_pack_of().group,
		"contraband" = !!order_pack.contraband,
		"fact_id" = "market-purchase:[order.ordernum]",
		"fact_revision" = 1,
		"fact_active" = TRUE,
		"metrics" = list("value" = order.paid_amount, "quantity" = 1),
		"detail" = "External market order #[order.ordernum] arrived.",
	), "market-purchase:[order.ordernum]")
	return TRUE

/datum/system/supply/proc/record_market_transaction(transaction_type as text, counterparty_id as text, description as text, value as num, account_number = 0 as num, cover_name as text, reservation_key as text) as /datum/cargo_market_transaction
	var/datum/cargo_market_transaction/transaction = new
	transaction.id = "MKT-T-[next_serial(market)]"
	transaction.transaction_type = transaction_type
	transaction.counterparty_id = counterparty_id
	transaction.cover_name = cover_name
	transaction.description = description
	transaction.value = max(0, round(value))
	transaction.account_number = account_number
	STAMP(transaction, occurred_at, CLOCK_WORLD)
	transaction.reservation_key = reservation_key
	var/datum/cargo_market_counterparty/counterparty = market_counterparties?[counterparty_id]
	var/datum/contract/faction_agent/agent_contract = SScontracts?.agent_contract_for_market_key(reservation_key)
	transaction.principal_account = agent_contract?.owner_account_number || account_number
	transaction.covert = counterparty?.legal_class == CARGO_MARKET_LEGAL_COVERT || agent_contract?.red_contract || agent_contact_risk_rank(agent_contract?.contact_mode) >= 2
	if(transaction.covert)
		var/risk_multiplier = agent_contract ? agent_contact_risk_rank(agent_contract.contact_mode) : 1
		transaction.trace_strength = CLAMP(round((8 + sqrt(max(0, transaction.value)) / 3 + (reservation_key ? 5 : 0)) * risk_multiplier), 1, CARGO_MARKET_TRACE_LIMIT)
		GLOB.station_faction_relations.add_agent_exposure(transaction.principal_account, counterparty.faction_id, max(1, round(transaction.trace_strength / 5)), "Encrypted market traffic accumulated forensic metadata.", transaction.id)
	log_game("Cargo market [transaction.id]: [transaction_type] [transaction.value] Thalers with [counterparty?.name || counterparty_id] by account [account_number || "unknown"] (cover: [transaction.cover_name || "none"], reservation: [reservation_key || "none"]).")
	rel_add(src, nameof(market_transactions), transaction)
	if(length(market_transactions) > CARGO_MARKET_TRANSACTION_LIMIT)
		var/datum/cargo_market_transaction/oldest = market_transactions?[1]
		rel_remove(src, nameof(market_transactions), oldest)
	return transaction

/datum/system/supply/proc/apply_market_demand(obj/item, datum/exported_crate/export, list/export_row /*: list(text = null|num|text) */) as num
	if(!istype(item) || !export?.market_bid_id || !islist(export_row))
		return FALSE
	var/datum/cargo_market_bid/bid = market_bid(export.market_bid_id)
	var/datum/cargo_market_counterparty/counterparty = market_counterparties?[bid?.counterparty_id]
	if(!bid || !counterparty || bid.completed_at || COOLDOWN_LAPSED(bid, expires_at) || !bid.profile.matches(item))
		return FALSE
	var/reported_quantity = export_row["quantity"]
	var/quantity = isnum(reported_quantity) ? max(1, num_or_null(reported_quantity)) : 1
	var/matched_quantity = min(quantity, bid.remaining_units())
	if(matched_quantity <= 0)
		return FALSE
	var/base_value = max(0, export_row["value"])
	var/matched_base_value = base_value * matched_quantity / quantity
	var/market_value = round(matched_base_value * bid.price_multiplier)
	var/premium = max(0, market_value - matched_base_value)
	export_row["value"] = base_value + premium
	export_row["buyer"] = bid.cover_name || counterparty.active_cover_name
	export_row["market"] = bid.profile.name
	export_row["premium"] = premium
	export.set_market_counterparty_id(counterparty.id)
	export.set_market_cover_name(bid.cover_name)
	export.market_contract_key = bid.reservation_key
	export.set_market_premium(export.market_premium + premium)
	bid.fulfilled_units += matched_quantity
	var/contributor_account = export.market_router_account || STATE_PEEK(item, economy, economic_producer_account)
	var/datum/contract/faction_agent/agent_contract = SScontracts?.agent_contract_for_market_key(bid.reservation_key)
	var/contact_commission = 0
	if(agent_contract?.contact_account_number == contributor_account)
		contact_commission = agent_contract.pay_contact_market_commission(export_revenue(premium))
	var/datum/cargo_market_transaction/transaction = record_market_transaction(CARGO_MARKET_SELL, counterparty.id, "Sold [item.name] against [bid.profile.name]", export_revenue(market_value), contributor_account, bid.cover_name, bid.reservation_key)
	emit_contract_event(CONTRACT_EVENT_CARGO_MARKET_EXPORT, list(
		"actor_account" = contributor_account,
		"principal_account" = bid.reserved_account,
		"department" = DEPARTMENT_CARGO,
		"origin_department" = STATE_PEEK(item, economy, economic_department),
		"counterparty_id" = counterparty.id,
		"faction_id" = counterparty.faction_id,
		"bid_id" = bid.id,
		"market_contract_key" = bid.reservation_key,
		"market_transaction_id" = transaction?.id,
		"profile_id" = bid.profile.id,
		"item_type" = item.type,
		"item_name" = item.name,
		"fact_id" = "market-export:[REF(item)]",
		"fact_revision" = 1,
		"fact_active" = TRUE,
		"metrics" = list(
			"quantity" = matched_quantity,
			"value" = export_revenue(market_value),
			"premium" = export_revenue(premium),
			"contact_commission" = contact_commission,
		),
		"detail" = "An external buyer accepted [item.name] against [bid.profile.name].",
	), "market-export:[REF(item)]:[bid.id]", item)
	if(bid.fulfilled_units >= bid.target_units && !bid.completed_at)
		STAMP(bid, completed_at, CLOCK_WORLD)
		adjust_station_faction_reputation(counterparty.faction_id, 2)
		adjust_department_faction_reputation(DEPARTMENT_CARGO, counterparty.faction_id, 6)
		adjust_trader_standing(counterparty, TRADE_TRADER_STANDING_BID, "bid [bid.id] filled")
		if(export.market_router_account)
			adjust_personal_faction_reputation(export.market_router_account, counterparty.faction_id, 8)
	return TRUE

/datum/system/supply/proc/crate_is_on_supply_shuttle(obj/structure/closet/crate/crate) as num
	if(!crate || !shuttle)
		return FALSE
	var/area/crate_area = get_area(crate)
	return crate_area && (crate_area in shuttle.shuttle_area)

/datum/system/supply/proc/route_market_crate(obj/structure/closet/crate/crate, bid_id as text, mob/living/user, console_unlocked = FALSE as num) as num
	if(!crate_is_on_supply_shuttle(crate))
		return FALSE
	if(!bid_id)
		crate.cargo_market_bid_id = null
		crate.cargo_market_router_account = 0
		crate.cargo_market_contract_key = null
		return TRUE
	var/datum/cargo_market_bid/bid = market_bid(bid_id)
	var/datum/cargo_market_counterparty/counterparty = market_counterparties?[bid?.counterparty_id]
	if(!bid || bid.reservation_key || bid.completed_at || COOLDOWN_LAPSED(bid, expires_at) || !market_counterparty_access(counterparty, user, console_unlocked) || !market_reserved_access(bid.reserved_account, user, bid.reservation_key))
		return FALSE
	crate.cargo_market_bid_id = bid.id
	crate.cargo_market_router_account = contract_account_for_mob(user)?.account_number || 0
	crate.cargo_market_contract_key = bid.reservation_key
	return TRUE

/datum/system/supply/proc/cargo_market_profile_path(profile_id) /*returns: path*/
	for(var/profile_path /*: path /datum/cargo_market_profile */ as anything in subtypesof(/datum/cargo_market_profile))
		if(is_abstract(profile_path))
			continue
		var/datum/cargo_market_profile/profile = new profile_path
		if(profile.id == profile_id)
			spent(profile)
			return profile_path
		spent(profile)
	return /datum/cargo_market_profile/general_manufactured

/datum/system/supply/proc/create_reserved_market_listing(datum/cargo_market_counterparty/counterparty, reserved_account as num, reservation_key as text, expires_at as num, excluded_group as text) as /datum/cargo_market_listing
	var/list/eligible_packs /*: list(/datum/supply_pack) */ = list()
	var/list/groups /*: list(text) */ = TYPE_TABLE_GET(counterparty, seller_groups)
	for(var/pack_name in supply_pack)
		var/datum/supply_pack/pack = supply_pack[pack_name]
		if((excluded_group && pack.group == excluded_group) || !(pack.group in groups) || (!counterparty.allows_contraband && pack.contraband))
			continue
		eligible_packs += pack
	if(!length(eligible_packs))
		return null
	var/datum/supply_pack/selected_pack = pick(eligible_packs)
	var/datum/cargo_market_listing/listing = new
	listing.id = "MKT-L-[next_serial(market)]"
	listing.counterparty_id = counterparty.id
	listing.pack = selected_pack
	listing.unit_price = cargo_market_seller_price(counterparty, selected_pack)
	listing.stock = max(4, CEILING(1300 / max(1, listing.unit_price), 1))
	listing.expires_at = expires_at
	listing.cover_name = counterparty.active_cover_name
	listing.reservation_key = reservation_key
	listing.reserved_account = reserved_account
	rel_add(src, nameof(market_listings), listing, listing.id)
	return listing

/datum/system/supply/proc/create_reserved_market_bid(datum/cargo_market_counterparty/counterparty, profile_id, reserved_account as num, reservation_key as text, expires_at as num, target_units = 12 as num) as /datum/cargo_market_bid
	var/profile_path = cargo_market_profile_path(profile_id)
	var/datum/cargo_market_profile/profile = new profile_path
	var/datum/cargo_market_bid/bid = new
	bid.id = "MKT-B-[next_serial(market)]"
	bid.counterparty_id = counterparty.id
	rel_set(bid, nameof(bid.profile), profile)
	bid.target_units = max(profile.minimum_units, target_units)
	bid.price_multiplier = cargo_market_buyer_multiplier(counterparty, profile)
	bid.expires_at = expires_at
	bid.cover_name = counterparty.active_cover_name
	bid.reservation_key = reservation_key
	bid.reserved_account = reserved_account
	rel_add(src, nameof(market_bids), bid, bid.id)
	return bid

/datum/system/supply/proc/reserve_agent_contract_market(datum/contract/faction_agent/contract) as num
	if(!contract?.offer_key || !contract.agent_faction)
		return FALSE
	var/datum/cargo_market_counterparty/counterparty
	for(var/counterparty_id in market_counterparties)
		var/datum/cargo_market_counterparty/candidate = market_counterparties?[counterparty_id]
		if(candidate.faction_id == contract.agent_faction)
			counterparty = candidate
			break
	if(!counterparty)
		return FALSE
	var/expiry = COOLDOWN_RUNNING(contract, deadline) ? contract.deadline : world.time + 30 MINUTES
	var/needs_purchase_route = FALSE
	var/needs_export_route = FALSE
	for(var/datum/contract_requirement/requirement in contract.requirements)
		needs_purchase_route = needs_purchase_route || (CONTRACT_EVENT_CARGO_MARKET_PURCHASE in requirement.event_types)
		needs_export_route = needs_export_route || (CONTRACT_EVENT_CARGO_MARKET_EXPORT in requirement.event_types)
	if(needs_purchase_route)
		var/datum/cargo_market_listing/first = create_reserved_market_listing(counterparty, contract.owner_account_number, contract.offer_key, expiry)
		if(first)
			LAZYADD(contract.market_reservation_ids, first.id)
		if(contract.operation_kind == AGENT_OPERATION_SERVICE)
			var/datum/cargo_market_listing/second = create_reserved_market_listing(counterparty, contract.owner_account_number, contract.offer_key, expiry, first?.pack?.group)
			if(second)
				LAZYADD(contract.market_reservation_ids, second.id)
	if(needs_export_route)
		var/profile_id = contract.offer_context?["profile_id"] || agent_target_profile(contract.agent_faction)
		var/datum/cargo_market_bid/bid = create_reserved_market_bid(counterparty, profile_id, contract.owner_account_number, contract.offer_key, expiry, contract.red_contract ? 18 : 12)
		if(bid)
			LAZYADD(contract.market_reservation_ids, bid.id)
	return (!needs_purchase_route && !needs_export_route) || length(contract.market_reservation_ids)

/datum/system/supply/proc/release_agent_contract_market(datum/contract/faction_agent/contract) as num
	if(!contract)
		return FALSE
	for(var/market_id in contract.market_reservation_ids)
		var/datum/cargo_market_listing/listing = market_listings?[market_id]
		if(listing)
			listing.stock = 0
			listing.retired = TRUE
			listing.reservation_key = null
			listing.reserved_account = 0
			listing.expires_at = min(listing.expires_at, next_market_refresh)
			continue
		var/datum/cargo_market_bid/bid = market_bids?[market_id]
		if(bid)
			STAMP(bid, completed_at, CLOCK_WORLD)
			bid.reservation_key = null
			bid.reserved_account = 0
			bid.expires_at = min(bid.expires_at, next_market_refresh)
	contract.market_reservation_ids.Cut()
	return TRUE

/datum/system/supply/proc/market_security_auditor(mob/living/user) as num
	if(issilicon(user))
		return TRUE
	var/obj/item/card/id/id_card = user?.GetIdCard()
	return id_card && ((ACCESS_SECURITY in id_card.access) || (ACCESS_HEADS in id_card.access))

/datum/system/supply/proc/audit_market_transaction(transaction_id as text, mob/living/user) as num
	if(!market_security_auditor(user))
		return FALSE
	var/datum/money_account/auditor = contract_account_for_mob(user)
	var/datum/cargo_market_transaction/transaction
	for(var/datum/cargo_market_transaction/candidate in market_transactions)
		if(candidate.id == transaction_id)
			transaction = candidate
			break
	var/auditor_key = "[auditor?.account_number || user.ckey]"
	if(!transaction?.covert || transaction.audited_accounts[auditor_key])
		return FALSE
	transaction.audited_accounts[auditor_key] = TRUE
	var/datum/cargo_market_counterparty/counterparty = market_counterparties?[transaction.counterparty_id]
	var/datum/faction_agent_record/record = GLOB.station_faction_relations.get_agent_record(transaction.principal_account)
	var/datum/contract/faction_agent/agent_contract = SScontracts?.agent_contract_for_market_key(transaction.reservation_key)
	var/score = transaction.trace_strength + (record?.exposure || 0)
	if(score >= FACTION_AGENT_INVESTIGATION_THRESHOLD)
		transaction.detected = TRUE
		transaction.detected_account = record?.account_number || transaction.principal_account
		transaction.detected_contact_account = transaction.account_number != transaction.detected_account ? transaction.account_number : 0
		agent_contract?.advance_discovery(AGENT_DISCOVERY_IDENTIFIED, "A Supply-console forensic audit correlated the settlement with its principal and contact.", 15)
	else if(score >= round(FACTION_AGENT_INVESTIGATION_THRESHOLD * 0.5))
		agent_contract?.advance_discovery(AGENT_DISCOVERY_TRACED, "A Security audit recovered a strong trace but could not yet identify its participants.")
	else
		agent_contract?.advance_discovery(AGENT_DISCOVERY_SUSPECTED, "A Security audit confirmed suspicious settlement metadata without identifying its participants.")
	emit_contract_event(CONTRACT_EVENT_COVERT_MARKET_AUDIT, list(
		"actor_account" = auditor?.account_number,
		"department" = DEPARTMENT_SECURITY,
		"transaction_id" = transaction.id,
		"detected" = transaction.detected,
		"suspect_account" = transaction.detected_account,
		"contact_account" = transaction.detected_contact_account,
		"channel" = "settlement_ledger",
		"faction_id" = transaction.detected ? counterparty?.faction_id : null,
		"fact_id" = "market-audit:[transaction.id]",
		"fact_revision" = length(transaction.audited_accounts),
		"fact_active" = TRUE,
		"metrics" = list("score" = score, "value" = transaction.value),
		"detail" = transaction.detected ? "The audit correlated an encrypted trade with an account identity." : "The audit preserved a trace but could not identify an account.",
	), "market-audit:[transaction.id]:[auditor_key]")
	return TRUE

/// Re-publish already established forensic facts when an investigation is
/// accepted. This makes offer timing irrelevant without making the auditor
/// repeat an IC action or adding a polling requirement.
/datum/system/supply/proc/replay_market_audit_evidence(datum/contract/covert_market_investigation/contract) as num
	if(!contract?.suspect_account || contract.state != CONTRACT_ACTIVE)
		return FALSE
	var/replayed = 0
	for(var/datum/cargo_market_transaction/transaction in market_transactions)
		if(!transaction.detected || transaction.detected_account != contract.suspect_account)
			continue
		var/datum/cargo_market_counterparty/counterparty = market_counterparties?[transaction.counterparty_id]
		emit_contract_event(CONTRACT_EVENT_COVERT_MARKET_AUDIT, list(
			"actor_account" = contract.accepted_by_account,
			"department" = DEPARTMENT_SECURITY,
			"contract_id" = contract.id,
			"transaction_id" = transaction.id,
			"detected" = TRUE,
			"suspect_account" = transaction.detected_account,
			"faction_id" = counterparty?.faction_id,
			"fact_id" = "market-audit:[transaction.id]",
			"fact_revision" = length(transaction.audited_accounts),
			"fact_active" = TRUE,
			"metrics" = list("score" = transaction.trace_strength, "value" = transaction.value),
			"detail" = "A preserved market trace correlates with the investigation target.",
		), "market-audit-replay:[transaction.id]:[contract.id]")
		replayed++
	var/datum/faction_agent_record/record = GLOB.station_faction_relations.get_agent_record(contract.suspect_account)
	for(var/fact_id in record?.investigation_facts)
		var/list/fact /*: list(text = num|text) */ = record.investigation_facts[fact_id]
		emit_contract_event(CONTRACT_EVENT_COVERT_MARKET_AUDIT, list(
			"actor_account" = contract.accepted_by_account,
			"department" = DEPARTMENT_SECURITY,
			"contract_id" = contract.id,
			"transaction_id" = fact_id,
			"channel" = "physical_document",
			"detected" = TRUE,
			"suspect_account" = contract.suspect_account,
			"contact_account" = fact["contact_account"],
			"fact_id" = "agent-evidence:[fact_id]",
			"fact_revision" = 1,
			"fact_active" = TRUE,
			"detail" = fact["detail"],
		), "agent-evidence-replay:[fact_id]:[contract.id]")
		replayed++
	return replayed > 0

/datum/system/supply/proc/cargo_market_ui_data(mob/living/user, console_unlocked = FALSE as num, station_trade_authorized = FALSE as num) as /list /*returns: list(text = json)*/
	var/list/parties = list()
	var/list/listings /*: list(list(text = null|num|text)) */ = list()
	var/list/bids /*: list(list(text = null|num|text)) */ = list()
	var/list/transactions /*: list(list(text = null|num|text)) */ = list()
	var/list/outbound_crates /*: list(list(text = null|num|text)) */ = list()
	var/datum/money_account/viewer_account = contract_account_for_mob(user)
	var/is_auditor = market_security_auditor(user)
	for(var/counterparty_id in market_counterparties)
		var/datum/cargo_market_counterparty/counterparty = market_counterparties?[counterparty_id]
		if(!market_counterparty_visible(counterparty, user, console_unlocked))
			continue
		var/datum/reputation_faction/faction = GLOB.reputation_factions[counterparty.faction_id]
		parties.Add(list(list(
			"id" = counterparty.id,
			"name" = market_display_name(counterparty, user, counterparty.active_cover_name),
			"description" = counterparty.covert && !market_true_identity_visible(counterparty, user) ? "An encrypted broker offering privately authenticated commercial routes." : counterparty.description,
			"faction" = counterparty.covert && !market_true_identity_visible(counterparty, user) ? "Private network" : (faction?.short_name || counterparty.faction_id),
			"color" = faction?.color || "#888888",
			"standing" = trade_standing_ui_data(counterparty),
			"covert" = counterparty.covert,
		)))
	for(var/listing_id in market_listings)
		var/datum/cargo_market_listing/listing = market_listings?[listing_id]
		var/datum/cargo_market_counterparty/counterparty = market_counterparties?[listing.counterparty_id]
		if(listing.retired || listing.stock <= 0 || COOLDOWN_LAPSED(listing, expires_at) || !market_counterparty_visible(counterparty, user, console_unlocked) || !market_reserved_access(listing.reserved_account, user, listing.reservation_key))
			continue
		var/can_access_listing = market_counterparty_access(counterparty, user, console_unlocked)
		var/datum/contract/faction_agent/funding_contract = market_contract_funding(listing.reservation_key, user, listing.unit_price)
		listings.Add(list(list(
			"id" = listing.id,
			"counterparty_id" = counterparty.id,
			"counterparty" = market_display_name(counterparty, user, listing.cover_name),
			"name" = listing.pack.name,
			"description" = listing.pack.desc,
			"group" = listing.pack.group,
			"ship" = trade_ship(listing.visit_id)?.name,
			"price" = listing.unit_price,
			"stock" = listing.stock,
			"contraband" = !!listing.pack.contraband,
			"reserved" = !!listing.reservation_key,
			"can_department" = can_access_listing && station_trade_authorized,
			"can_personal" = can_access_listing && !!viewer_account,
			"can_contract" = can_access_listing && !!funding_contract,
			"contract_allowance" = funding_contract ? funding_contract.market_allowance - funding_contract.market_spend : 0,
			"expires" = DisplayTimeText(max(0, listing.expires_at - world.time), 1),
		)))
	for(var/bid_id in market_bids)
		var/datum/cargo_market_bid/bid = market_bids?[bid_id]
		var/datum/cargo_market_counterparty/counterparty = market_counterparties?[bid.counterparty_id]
		if(bid.completed_at || bid.remaining_units() <= 0 || COOLDOWN_LAPSED(bid, expires_at) || !market_counterparty_visible(counterparty, user, console_unlocked) || !market_reserved_access(bid.reserved_account, user, bid.reservation_key))
			continue
		bids.Add(list(list(
			"id" = bid.id,
			"counterparty_id" = counterparty.id,
			"counterparty" = market_display_name(counterparty, user, bid.cover_name),
			"name" = bid.profile.name,
			"description" = bid.profile.description,
			"fulfilled" = bid.fulfilled_units,
			"target" = bid.target_units,
			"remaining" = bid.remaining_units(),
			"multiplier" = bid.price_multiplier,
			"ship" = trade_ship(bid.visit_id)?.name,
			"reserved" = !!bid.reservation_key,
			"can_route" = !bid.reservation_key && (station_trade_authorized || has_faction_market_access(user, counterparty.faction_id)),
			"expires" = DisplayTimeText(max(0, bid.expires_at - world.time), 1),
		)))
	for(var/datum/cargo_market_transaction/transaction in market_transactions)
		var/datum/cargo_market_counterparty/counterparty = market_counterparties?[transaction.counterparty_id]
		var/transaction_visible = market_counterparty_visible(counterparty, user, console_unlocked)
		if(!transaction_visible && !(is_auditor && transaction.covert))
			continue
		var/reveal_identity = transaction_visible && market_true_identity_visible(counterparty, user)
		var/datum/money_account/detected_account = transaction.detected_account ? get_account(transaction.detected_account) : null
		transactions.Insert(1, list(list(
			"id" = transaction.id,
			"type" = transaction.transaction_type,
			"counterparty" = reveal_identity ? counterparty.name : (transaction.cover_name || "Encrypted clearing route"),
			"description" = transaction.covert && !reveal_identity ? "Encrypted external market settlement" : transaction.description,
			"value" = transaction.value,
			"time" = worldtime2stationtime(transaction.occurred_at),
			"covert" = transaction.covert,
			"auditable" = FALSE,
			"detected" = transaction.detected,
			"suspect" = transaction.detected && is_auditor ? (detected_account?.owner_name || "Account [transaction.detected_account]") : null,
			"trace" = 0,
		)))
		if(length(transactions) >= 20)
			break
	if(shuttle)
		for(var/area/subarea in shuttle.shuttle_area)
			for(var/obj/structure/closet/crate/crate in subarea)
				if(crate.anchored)
					continue
				var/datum/cargo_market_bid/assigned_bid = market_bid(crate.cargo_market_bid_id)
				var/datum/cargo_market_counterparty/assigned_counterparty = market_counterparties?[assigned_bid?.counterparty_id]
				var/assigned_visible = assigned_bid && assigned_counterparty && market_counterparty_visible(assigned_counterparty, user, console_unlocked)
				var/assigned_active = assigned_visible && market_reserved_access(assigned_bid.reserved_account, user, assigned_bid.reservation_key) && !assigned_bid.completed_at && COOLDOWN_RUNNING(assigned_bid, expires_at)
				outbound_crates.Add(list(list(
					"ref" = handle_of(crate),
					"name" = crate.name,
					"contents" = length(crate.contents),
					"bid_id" = assigned_active ? assigned_bid.id : null,
					"route" = assigned_active ? "[market_display_name(assigned_counterparty, user, assigned_bid.cover_name)] — [assigned_bid.profile.name]" : (assigned_bid && !assigned_visible ? "Encrypted private route" : "Spot market"),
				)))
	return list(
		"generation" = market_generation,
		"refresh_in" = DisplayTimeText(max(0, next_market_refresh - world.time), 1),
		"counterparties" = parties,
		"listings" = listings,
		"bids" = bids,
		"transactions" = transactions,
		"outbound_crates" = outbound_crates,
		"is_auditor" = is_auditor,
		"trade_ships" = trade_ship_ui_data(user, station_trade_authorized, console_unlocked),
	)



