/// The live cargo shuttle, used by status displays and the cargo/PDA controls.
/datum/system/supply/proc/cargo_shuttle() as /datum/shuttle/autodock/ferry/supply
	return shuttle

SETTER(/datum/system/supply, shuttle)
/// The one write of the cargo shuttle relation: a window's requirement reads whether the shuttle exists, so the change is published.
/datum/system/supply/proc/set_shuttle(datum/shuttle/autodock/ferry/supply/candidate) as null
	if(candidate)
		rel_set(src, nameof(shuttle), candidate)
	else
		rel_clear(src, nameof(shuttle))
		tracked_changed(src, nameof(shuttle))

/datum/system/supply/proc/register_cargo_shuttle(datum/shuttle/autodock/ferry/supply/candidate) as null
	if(shuttle)
		CRASH("A supply shuttle is already defined.")
	set_shuttle(candidate)

/datum/system/supply/proc/unregister_cargo_shuttle(datum/shuttle/candidate) as null
	if(shuttle == candidate)
		set_shuttle(null)
	
/// UI snapshots keep the actual order/receipt datums while isolating list mutation.
/datum/system/supply/proc/order_history_snapshot() as /list /*returns: list(/datum/supply_order)*/
	return order_history?.Copy()

/datum/system/supply/proc/export_history_snapshot() as /list /*returns: list(/datum/exported_crate)*/
	return exported_crates?.Copy()

/// Resolve a window handle (a handle_of()) against the live order history: only an order in it is named.
/datum/system/supply/proc/order_from_ref(reference as num|text) as /datum
	return ui_member(reference, order_history, /datum/supply_order)

/datum/system/supply/proc/export_from_ref(reference as num|text) as /datum
	return ui_member(reference, exported_crates, /datum/exported_crate)

/// The catalog pack a window handle names; nothing outside the catalog is.
/datum/system/supply/proc/pack_from_ref(reference as num|text) as /datum
	return ui_member(reference, catalog_packs(), /datum/supply_pack)

/// The catalog pack named `pack_name`, or null.
/datum/system/supply/proc/catalog_pack_named(pack_name as text) as /datum/supply_pack
	return supply_pack[pack_name]

/// Every pack in the catalog.
/datum/system/supply/proc/catalog_packs() as /list /*returns: list(/datum/supply_pack)*/
	var/list/packs /*: list(/datum/supply_pack) */ = list()
	for(var/pack_name in supply_pack)
		packs += supply_pack[pack_name]
	return packs

/// Admit a typed UI selection against the live owner collection. A null collection
/// retains ui_ref's historical global lookup; an allocated empty collection rejects it.
/datum/system/supply/proc/order_for_ui(datum/supply_order/order) as /datum/supply_order
	return order && (!order_history || (order in order_history)) ? order : null

/datum/system/supply/proc/export_for_ui(datum/exported_crate/receipt) as /datum/exported_crate
	return receipt && (!exported_crates || (receipt in exported_crates)) ? receipt : null

/// Resolve the market routing attached to the selected cargo record.
/datum/system/supply/proc/order_counterparty(datum/supply_order/order) as /datum/cargo_market_counterparty
	return market_counterparties?[order.market_counterparty_id]

/datum/system/supply/proc/export_counterparty(datum/exported_crate/receipt) as /datum/cargo_market_counterparty
	return market_counterparties?[receipt.market_counterparty_id]

/datum/system/supply/proc/market_counterparty(id as text) as /datum/cargo_market_counterparty
	return market_counterparties?[id]

/datum/system/supply/proc/catalog_names() as /list /*returns: list(/datum/supply_pack|null)*/
	var/list/names /*: list(/datum/supply_pack|null) */ = list()
	for(var/name in supply_pack)
		names += name
	return names

/datum/system/supply/proc/catalog_pack(name as text) as /datum/supply_pack
	return supply_pack[name]

/datum/system/supply/proc/pick_catalog_pack() as /datum/supply_pack
	return supply_pack[pick(supply_pack)]

/datum/system/supply/proc/current_order_index() as num
	return ordernum

/// A shipping-error event queues its already-built order without changing order history.
/datum/system/supply/proc/queue_shipping_order(datum/supply_order/order) as null
	rel_add(src, nameof(shoppinglist), order)

/datum/system/supply/proc/shuttle_travel_duration() as num
	return movetime

/datum/system/supply/proc/salary_support_ratio() as num
	return nt_salary_support

/datum/system/supply/proc/allocation_policy_name() as text
	return allocation_policy

/datum/system/supply/proc/time_until_payroll() as num
	return max(0, next_payroll - world.time)

/// Convert Thalers to the legacy export-point unit; callers still decide rounding.
/datum/system/supply/proc/money_to_export_points(thalers as num) as num
	return thalers * points_per_money

/// What a catalog pack costs to order, in Thalers (its catalog price, before any trader's markup or standing).
/datum/system/supply/proc/catalog_price(datum/supply_pack/pack) as num
	return pack_price(pack)

/// What `legacy_points` of export value pays, in Thalers (a sold sheet's supply_conversion_value, a crate's appraised points).
/datum/system/supply/proc/export_price(legacy_points as num) as num
	return export_revenue(legacy_points)
