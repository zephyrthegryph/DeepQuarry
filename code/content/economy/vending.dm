///
///		A vending machine
///
// A vending machine is declared (doc/rewrite/final_api.html section 16, doc/rewrite/conversion_guide.md): ONE CAPABILITIES list says what it is: a machine
// with a service panel and the wires behind it, an emag that shorts out its product lock, a bolted base that turns while unbolted, a coin slot, a
// stock of product records, a window and the buttons in it, the ops that take things in (a coin, stock, a refill cartridge) and show what it keeps
// (the log), and the frame of timed work it runs while it has any. A purchase is one op: its requirements say who may buy what (the lock, the
// stock, the coin, the means to pay), a PIN is asked when the customer's account wants one, and the price is a RES_CREDITS cost reserved after the
// last answer and spent only once the product is on its way (code/modules/economy/credits_resource.dm), so a refused or interrupted purchase costs
// nothing and the machine is never left waiting on a payment. The imperative parts below are its own: the product records, the vend itself, the
// conditions and effects the list names, and the look.
//
// What the machine core still keeps until the machine track (phase 4): the stat bits (BROKEN, NOPOWER, ...) read through machine_basics()'s one
// bridge contribution, set_use_power(), and the circuit board.
//
//	ALL THE VENDING MACHINES ARE IN vending_machines.dm now! Their stock (products, contraband, premium, prices) is data in
//	strings/vending/catalog.json, keyed by the vendor's type; a vendor whose type sets none of a list itself takes the nearest parent type's.
//

MSG_DEF_SELF(vending/busy, "It is busy!")
MSG_DEF_SELF(vending/denied, "Access denied.")
MSG_DEF_SELF(vending/panel_open, "It cannot dispense products while its service panel is open!")
MSG_DEF_SELF(vending/unavailable, "That is not available.")
MSG_DEF_SELF(vending/no_account, "Vendor account offline. Unable to process transaction.")
MSG_DEF_SELF(vending/no_payment, "Payment failure: you have no ID or other method of payment.")
MSG_DEF_SELF(vending/payment_failed, "Payment failure: unable to process payment.")
MSG_DEF_SELF(vending/lawed, "Lawed unit recognized.  Lawed units cannot complete this transaction.  Purchase canceled.")
MSG_DEF_SELF(vending/no_coin_slot, "It has no coin slot.")
MSG_DEF_SELF(vending/no_coin, "There is no coin in this machine.")
MSG_DEF_SELF(vending/no_refill_port, "It does not have a refill port.")
MSG_DEF_SELF(vending/unsecured, "You cannot refill it while it is not secured.")
MSG_DEF_SELF(vending/wrong_cartridge, "That cartridge does not fit it.")
MSG_DEF_SELF(vending/refilled, "You refill %T% using %I%.")
MSG_DEF_SELF(vending/fake_coin, "%I% doesn't fit into the coin slot on %T%.")
MSG_DEF_SELF(vending/stocked, "You insert %I% in the product receptor.")
MSG_DEF_SELF(vending/need_coin, "You need to insert a coin to get this item.")
MSG_DEF_SELF(vending/log_denied, "You do not have the required access to view the vending logs for this machine.")
MSG_DEF(vending/shorted, "You short out %T%'s product lock.", "%U% shorts out %T%'s product lock.")

/obj/machinery/vending
	name = "Vendomat"
	desc = "A generic vending machine."
	icon = 'icons/obj/vending.dmi'
	icon_state = "generic"
	anchored = TRUE
	density = TRUE

	// Power
	use_power = USE_POWER_IDLE
	var/vend_power_usage = 150 as num //actuators and stuff

	// Vending-related
	active = 1 //No sales pitches if off!
	/// Are we ready to vend?? Is it time??
	var/vend_ready = TRUE as num
	var/vend_delay = 10 as num //How long does it take to vend?
	/// Bitmask of cats we're currently showing
	var/categories = CAT_NORMAL as num
	var/tmp/datum/stored_item/vending_product/currently_vending	// What we're requesting payment for right now
	var/vending_sound = "machines/vending/vending_drop.ogg" as text

	/*
		Variables used to initialize the product list
		These are used for initialization only, and so are optional if
		product_records is specified. build_inventory() drops them after use.
	*/
	var/list/products /* For each, use the following pattern: */ //: list(path|text = num|null)
	var/list/contraband /* list(/type/path = amount,/type/path2 = amount2) */ //: list(path|text = num|null)
	var/list/premium /* No specified amount = only one in stock */ //: list(path|text = num|null)
	/// Set automatically, allows coin use
	var/has_premium = FALSE as num
	var/list/prices /* Prices for each item, list(/type/path = price), items not in the list don't have a price. */ //: list(path|text = num|null)
	/// Set automatically, enables pricing
	var/has_prices = FALSE as num
	// This one is used for refill cartridge use.
	/// Read-only once built: identical tables are shared between vendors (see share_refill_table()).
	var/list/refill /* For each, use the following pattern: */ //: list(path = num)
	// Enables refilling with appropriate cartridges
	var/refillable = TRUE as num

	// List of vending_product items available.
	var/list/product_records = list() /* ALLOW(instance_list): the vendor's live stock records: edited in place per machine and always filled */ //: list(/datum/stored_item/vending_product)

	// Variables used to initialize advertising
	var/product_slogans = "" as text //String of slogans spoken out loud, separated by semicolons
	var/product_ads = "" as text //String of small ad messages in the vending screen

	var/list/ads_list /* Lazy */ //: list(text)

	// Stuff relating vocalizations
	var/list/slogan_list /* Lazy */ //: list(text)
	var/vend_reply as text|null //Thank you for shopping!
	COOLDOWN_DECLARE(reply_cooldown)
	COOLDOWN_DECLARE(slogan_cooldown) //When did we last pitch?
	var/slogan_delay = 10 MINUTES as num //How long until we can pitch again?

	// Things that can go wrong
	var/shoot_inventory_chance = 1 as num

	var/obj/item/coin/coin

	/// Stop spouting those godawful pitches!
	var/shut_up = TRUE as num

	var/list/log /* Lazy: purchase log entries. */ //: list(list(null|text))
	var/req_log_access = ACCESS_CARGO as num|null //default access for checking logs is cargo
	var/has_logs = 0 as num //defaults to 0, set to anything else for vendor to have logs
	var/can_rotate = 1 as num //Defaults to yes, can be set to 0 for vendors without or with unwanted directionals.

// What the window shows and what the machine's timed work reads.
/// Shocks its customers like an airlock: the shock wire cut (until mended) or pulsed (30 s), an event; live only while operable (shock_live()).
STAT(/obj/machinery/vending, electrified, TOP, base = 0)
/// Does it check the customer's ID for the product lock (the ID scan wire pulsed turns it off; cut, it scans for good: id_scan()).
STAT(/obj/machinery/vending, scan_id, TOP, base = TRUE)
/// Fire items at customers! The throw wire cut, a pulse, a brand intelligence (item_throw()).
STAT(/obj/machinery/vending, shoot_inventory, ANY)

// Its slogans are ambient: they run only while a player is near (STAT_RELEVANCE, code/world/systems/proximity.dm).
/obj/machinery/vending/proximity_tracked = TRUE

CAPABILITIES(/obj/machinery/vending)
	registry(REGISTRY_VENDING, by = REG_Z | REG_AREA)
	cell_grid(w = 1, h = 1, holds = nameof(coin))
	configure(movable_motion(unacidable = TRUE))
	configure(machine_usage(interface_sound = SFX_BUTTON))
	click_order(BIND_HAND, "ui_open", "check_logs")
	setup(PROC_REF(prepare_vendor_inventory))
	configure(uses_power(idle = 10))
	machine_basics(repair = NONE)
	panel()
	extend("panel.open", wait(0))
	wires(name = "Vending machine", count = 4, emp = FALSE, status_lines = PROC_REF(wire_lights))
	extend(/datum/act/touch_wires, instead(then(PROC_REF(wire_touch_shocks))))
	item_throw(stat = STAT_SHOOT_INVENTORY)
	shock_wire(stat = STAT_ELECTRIFIED)
	id_scan(stat = STAT_SCAN_ID, pulse_value = FALSE)
	on_wire(WIRE_CONTRABAND, cut = PROC_REF(contraband_wire_cut), pulse = PROC_REF(contraband_wire_pulsed))
	emag(say = MSG(vending/shorted), repeatable = TRUE)
	anchor()
	extend("anchor.toggle", wait(2 SECONDS), needs(req_closed(SPACE_PANEL)))
	rotatable()
	extend(CAP_ROTATABLE, when(nameof(can_rotate)))
	owns_one(nameof(coin), /obj/item/coin)
	owns_many(nameof(product_records), /datum/stored_item/vending_product)
	ref_one(nameof(currently_vending), /datum/stored_item/vending_product)
	on_notice(/datum/notice/hit/explosion, then(PROC_REF(vending_blast_malfunction)))
	on_change(nameof(coin), ANY, then(PROC_REF(coin_changed)))
	// Two timed works, each parked while its condition is false (no timer runs): the pitch only while a player is near (a slogan to an empty
	// room is lost), the stock shooting only while the vendor is told to shoot (a cut wire, the brand intelligence event).
	every(MACHINE_SERVICE_INTERVAL, then(PROC_REF(pitch_frame)), when = all_of(STAT_OPERABLE, STAT_RELEVANCE, nameof(active)))
	every(MACHINE_SERVICE_INTERVAL, then(PROC_REF(shoot_frame)), when = all_of(STAT_OPERABLE, STAT_SHOOT_INVENTORY, nameof(active)))
	after_init(0, then(PROC_REF(slogans_start)))

	section(window, "The vendor's window and the buttons in it")
	interface("Vending")
	ui_shape(chargesMoney = bool(), products = list_of(row()), coin = any, actively_vending = schema_text(), panel = bool(), speaker = bool(), guestNotice = schema_text(), userMoney = num(), user = any)
	extend("ui_open", when_proc(PROC_REF(bare_touch)), needs(req_on_authority(AUTH_PHYSICAL), req_operable()), then(PROC_REF(shock_guard), early = TRUE), then(PROC_REF(open_wires_beside_the_window)))
	extend(TAG_UI, needs(req_operable(), req(PROC_REF(customer_capable))))
	op("vend", ui_act(arg("vend")),
		needs(
			req(PROC_REF(vend_listed)),
			req(PROC_REF(vend_idle)),
			req(PROC_REF(vend_shut)),
			req(PROC_REF(vend_access_for_actor)),
			req(PROC_REF(vend_in_stock)),
			req(PROC_REF(vend_coin_ready)),
			with_reason(any_of(req(PROC_REF(vend_is_free)), req_actor_kind(/mob/living/silicon, not = TRUE)), MSG(vending/lawed)),
			req(PROC_REF(vend_payment_refusal))),
		asks(/datum/prompt/number, fields = list("question" = "Enter pin code"), when_proc = PROC_REF(pin_wanted)),
		costs(RES_CREDITS, PROC_REF(vend_price)),
		then(PROC_REF(vend_started)), logs(LOG_GAME))
	on_op("vend", then(PROC_REF(vend_turned_away)), outcome = ACT_REFUSED)
	op("remove_coin", ui_act(), needs(req_full(nameof(coin), because = MSG(vending/no_coin)), req_on_authority(AUTH_PHYSICAL)), take_out(nameof(coin)))
	op("toggle_voice", ui_act(), at(SPACE_PANEL), toggles(nameof(shut_up)))

	section(intake, "What it takes in, and the log")
	click_order(BIND_ITEM, "open_with_item", "stock")
	op("insert_coin", item(/obj/item/coin), when(nameof(has_premium)), needs(req_operable(), req_empty(nameof(coin), because = MSG(bay/full))), put_in(nameof(coin)))
	op("reject_fake_coin", item(/obj/item/fake_coin), when(nameof(has_premium)), needs(req(PROC_REF(never))))
	op("refill", item(/obj/item/refill_cartridge),
		needs(req_closed(SPACE_PANEL), req_operable(), req(PROC_REF(refill_port)), req(PROC_REF(refill_secured)), req(PROC_REF(cartridge_fits))),
		then(PROC_REF(refilled)), says(MSG(vending/refilled)), consumes())
	op("stock", item(/obj/item), when_proc(PROC_REF(stockable)), then(PROC_REF(stocked)))
	op("open_with_item", item(/obj/item), when_proc(PROC_REF(item_opens_window)), needs(req_operable()), opens_ui())
	extend("open_with_item", then(PROC_REF(shock_guard), early = TRUE), then(PROC_REF(open_wires_beside_the_window)))
	op("check_logs", hand(), when(nameof(has_logs)), when_proc(PROC_REF(bare_touch)), label("Check vending logs"),
		needs(req(PROC_REF(log_access_ok))), then(PROC_REF(check_logs_op)))

/obj/machinery/vending/proc/prepare_vendor_inventory() as null
	if(product_slogans)
		LAZYADD(slogan_list, splittext(product_slogans, ";"))
	if(product_ads)
		LAZYADD(ads_list, splittext(product_ads, ";"))
	build_inventory()

/// So not all machines speak at the exact same time: the first pitch comes at the slogan delay plus up to as much again after the vendor is made.
/obj/machinery/vending/proc/slogans_start(datum/act/timer/A) as null
	if(length(slogan_list))
		COOLDOWN_START(src, slogan_cooldown, slogan_delay + rand(0, slogan_delay))

/// Every product type any vendor type stocks, read from the catalog (VENDING_CATALOG_FILE holds every vendor type's stock), so no vendor is made
/// to list them: type -> TRUE.
/proc/vending_catalog_product_types() as /list /*returns: list(path = num)*/
	. = list()
	for(var/vendor_type /*: path /obj/machinery/vending */ in subtypesof(/obj/machinery/vending))
		for(var/section in list("products", "contraband", "premium"))
			for(var/entry in vending_catalog_section(vendor_type, section))
				.[entry] = TRUE

// ---- Product pictures: each product's own small asset (the vendor window lists them; the sheet of every vendor's stock is gone) ----

/// The picture of a vendor product (a path, or a VARIANT() reference: the picture is the parent's): list(icon file, state, colour to multiply
/// or null, whether the state exists), or null for a reference that is no atom. A state that does not exist is logged; the picture is a blank.
/proc/vending_product_icon_spec(product_ref /*: path */) as /list /*returns: tuple(/file|/icon, text, text|list(num)|null, num)*/
	var/atom/item /*: path /atom */ = saved_type_path(product_ref)
	if(!ispath(item, /atom))
		return null
	var/icon_file = initial(item.icon)
	var/icon_state = initial(item.icon_state)
	// I really don't like the fact that I have to do this, but what the hell else *can* I do to make all of these
	// random special items work?
	if(ispath(item, /obj/item/reagent_containers/food/drinks/glass2) && !ispath(item, /obj/item/reagent_containers/food/drinks/glass2/fitnessflask))
		var/obj/item/reagent_containers/food/drinks/glass2/G /*: path /obj/item/reagent_containers/food/drinks/glass2 */ = item
		icon_state = initial(G.base_icon)
	if(ispath(item, /obj/item/reagent_containers/hypospray/autoinjector))
		icon_state += "0"
	if(ispath(item, /obj/item/melee/shock_maul))
		icon_state += "0"
	var/c = initial(item.color)
	var/list/states = icon_states_fast(icon_file)
	var/valid = (icon_state in states)
	if(!valid)
		// Logged, not thrown: the picture is built inside a window's data output, where a runtime would cost the whole window its data.
		log_world("vending product picture: [item] does not have a valid icon state, icon=[icon_file], icon_state=[json_encode(icon_state)]; using a blank")
	return list(icon_file, icon_state, (!isnull(c) && c != "#FFFFFF") ? c : null, valid)

/// The product's picture as an asset of its own (cut, coloured, hashed and registered once for the life of the world): its asset name. What the
/// vendor window shows, so opening a vendor sends a few small pictures and not the whole sheet of every vendor's stock.
/// Where iconforge writes the recoloured product pictures (one file per file, state and colour, kept for the world).
#define VENDPROD_DIR "data/vendprod/"

DECLARE_SHARED_CACHE(vending_product_asset, GLOBAL_PROC_REF(build_vending_product_asset), SC_NEVER) //: list(text = text)

/proc/build_vending_product_asset(product_ref /*: path */) as text
	var/list/spec = vending_product_icon_spec(product_ref)
	// A coloured picture is cut and recoloured by rust-g iconforge into a PNG (no /icon Blend, no copy-to-file hash); the rest is the plain state.
	var/forged = spec?[3] && spec[4] ? vending_product_forge(spec) : null
	if(forged)
		return forged
	return vending_product_asset_byond(spec)

/// The coloured product picture through iconforge: its asset name, or null when iconforge cannot read the file (the BYOND path draws it then).
/proc/vending_product_forge(list/spec) as text
	var/dmi_path = get_icon_dmi_path(spec[1])
	dmi_path = dmi_path && resolve_icon_dmi_path(dmi_path) // a repacked DMI lives under icons/gen/
	if(!dmi_path || !rustg_file_exists(dmi_path)) // not on disk: only BYOND has it
		return null
	var/static/dir_made = FALSE
	if(!dir_made)
		rustg_file_write("", "[VENDPROD_DIR].keep")
		dir_made = TRUE
	var/out_path = "[VENDPROD_DIR][md5("[dmi_path]|[spec[2]]|[spec[3]]")].png"
	if(!rustg_file_exists(out_path))
		var/list/sprite = list("icon_file" = dmi_path, "icon_state" = spec[2], "dir" = SOUTH, "frame" = 1,
			"transform" = list(list("type" = RUSTG_ICONFORGE_BLEND_COLOR, "color" = spec[3], "blend_mode" = ICON_MULTIPLY)))
		var/list/result = rustg_iconforge_generate_headless(out_path, json_encode(list("picture" = sprite)), TRUE)
		if(length(result?["error"]) || !rustg_file_exists(out_path))
			log_world("vending product picture: iconforge could not draw [dmi_path] [spec[2]] ([json_encode(result)]); drawn by BYOND")
			return null
	var/hash = rustg_hash_file(RUSTG_HASH_MD5, out_path)
	var/key = "vendprod.[hash].png"
	if(!SSassets.cached_asset(key))
		SSassets.register_asset(key, fcopy_rsc(file(out_path)), hash)
	return key

/// The product picture drawn with BYOND /icon procs (the path before iconforge; kept for what iconforge cannot read, and for the bench).
/proc/vending_product_asset_byond(list/spec) as text
	var/icon/picture = (spec && spec[4]) ? icon(spec[1], spec[2], SOUTH, 1) : icon('icons/turf/floors.dmi', "", SOUTH, 1)
	if(spec?[3])
		picture.Blend(spec[3], ICON_MULTIPLY)
	// An uncoloured state of a compiled-in file hashes its rsc copy directly; a coloured one needs the slower copy-to-file hash.
	var/icon_path = (spec && spec[4] && !spec[3]) ? get_icon_dmi_path(spec[1]) : null
	var/list/name_and_ref = generate_and_hash_rsc_file(picture, icon_path)
	var/key = "vendprod.[name_and_ref[3]].png"
	if(!SSassets.cached_asset(key))
		SSassets.register_asset(key, name_and_ref[1], name_and_ref[2], icon_path)
	return key

/// The address of the product's picture for `viewer`, the picture sent to that client (once: the transport remembers what it sent).
/proc/vending_product_image_url(product_ref /*: path */, client/viewer) as text
	if(!viewer)
		return null
	var/key = CACHED_KEY(vending_product_asset, "[product_ref]", product_ref)
	SSassets.send_assets(viewer, key)
	return SSassets.get_asset_url(key)

#define VENDING_CATALOG_FILE "strings/vending/catalog.json"

/// The stock of the vendors in vending_machines.dm, read once from VENDING_CATALOG_FILE: vendor type text -> section (products, contraband,
/// premium, prices) -> list(item path = amount or price). The lists are shared by every vendor of a type and never edited.
GLOBAL_LIST_EMPTY(vending_catalog) //: list(text = list(text = list(path|text = num|null)))

PROC_SUMMARY(/proc/vending_catalog_load) // constant data read once from disk: nothing a look could follow
/proc/vending_catalog_load() as /list /*returns: list(text = list(text = list(path|text = num|null)))*/
	if(length(GLOB.vending_catalog))
		return GLOB.vending_catalog
	var/list/raw /*: json */ = json_decode(file2text(VENDING_CATALOG_FILE))
	var/list/catalog = list()
	for(var/type_text in raw)
		var/list/sections = raw[type_text]
		var/list/row = list()
		for(var/section in sections)
			var/list/source = sections[section]
			var/list/entries = list()
			for(var/path_text in source)
				var/path = saved_type(path_text) // a path, or a VARIANT() reference for the old path of a collapsed type
				if(!path)
					WARNING("vending catalog: [type_text] [section] names [path_text], which is not a type")
					continue
				entries[path] = source[path_text]
			row[section] = entries
		catalog[type_text] = row
	GLOB.vending_catalog = catalog
	log_world("VENDING CATALOG: [length(catalog)] vendor types read from [VENDING_CATALOG_FILE]")
	return catalog

/// One list (products, contraband, premium or prices) of the catalog for a vendor type: its own row's, else the nearest parent type's that has it. Null when none does.
/proc/vending_catalog_section(vendor_type /*: path */, section as text) as /list /*returns: list(path|text = num|null)|null*/
	var/list/catalog /*: list(text = list(text = list(path|text = num|null))) */ = vending_catalog_load()
	var/path = vendor_type
	while(path && path != /obj/machinery/vending)
		var/list/row = catalog["[path]"]
		if(row && (section in row))
			return row[section]
		var/datum/parent_of /*: path /datum */ = path
		path = initial(parent_of.parent_type)
	return null

/// A vendor takes the lists its own type did not set from the catalog (a list set on the type or by the map wins).
/obj/machinery/vending/proc/load_catalog_stock() as null
	if(isnull(products))
		products = vending_catalog_section(type, "products")
	if(isnull(contraband))
		contraband = vending_catalog_section(type, "contraband")
	if(isnull(premium))
		premium = vending_catalog_section(type, "premium")
	if(isnull(prices))
		prices = vending_catalog_section(type, "prices")
/**
 *  Build produdct_records from the products lists
 *
 *  products, contraband, premium, and prices allow specifying
 *  products that the vending machine is to carry without manually populating
 *  product_records.
 */
/obj/machinery/vending/proc/build_inventory() as null
	load_catalog_stock()
	var/list/all_products /*: list(tuple(list(path|text = num|null)|null, num)) */ = list(
		list(products, CAT_NORMAL),
		list(contraband, CAT_HIDDEN),
		list(premium, CAT_COIN))

	for(var/current_list in all_products)
		var/category = num_or_null(current_list[2])

		for(var/entry in current_list[1])
			// list values may be list(count, variant). Resolve them.
			var/list/spec = resolve_spawn_value(current_list[1][entry])
			var/datum/stored_item/vending_product/product = new/datum/stored_item/vending_product(src, entry)

			product.set_price((entry in prices) ? num_or_null(prices[entry]) : 0)
			product.set_amount(num_or_null(spec["count"]) || 1)
			product.variant = spec["variant"]
			product.set_category(category)

			rel_add(src, nameof(product_records), product)

	if(LAZYLEN(prices))
		set_has_prices(TRUE)
	if(LAZYLEN(premium))
		set_has_premium(TRUE)

	if(!LAZYLEN(refill) && refillable)			// Manually setting refill list prevents the automatic population. By default filled with all entries from normal product.
		refill = products
	share_refill_table()

	// Consumed: drop the references (products may now be the refill table, so don't Cut() it).
	products = null
	contraband = null
	premium = null
	prices = null
	all_products.Cut()

/// Vendors of one type (and the same mapped overrides) carry identical refill
/// tables, so they share one list. Nothing edits refill after init; copy it first if that changes.
/obj/machinery/vending/proc/share_refill_table() as null
	var/static/list/refill_tables /*: list(text = list(path = num)) */ = list()
	if(!LAZYLEN(refill))
		refill = null
		return
	var/key = "[type]|[json_encode(refill)]"
	var/list/shared /*: list(path = num) */ = refill_tables[key]
	if(shared)
		refill = shared
	else
		refill_tables[key] = refill

/obj/machinery/vending/proc/refill_inventory() as null
	if(!(LAZYLEN(refill)))		//This shouldn't happen, but just in case...
		return

	for(var/entry in refill)
		var/datum/stored_item/vending_product/current_product
		for(var/datum/stored_item/vending_product/product in product_records)
			if(product.item_path == entry)
				current_product = product
				break
		if(!current_product)
			continue
		else
			// Restocking adds to the count; nothing is created.
			var/list/spec = resolve_spawn_value(refill[entry])
			current_product.refill_products(spec["count"])

// Stock is a stock slot (roadmap C9, code/datums/containment/stock.dm): each
// product is a record with a count, and a real item is made only when
// one is vended. Items stocked by hand stay real when their state is their own.
/obj/machinery/vending/stock_records()
	return product_records

/obj/machinery/vending/on_slot_changed(slot_id as text, atom/movable/thing, inserted as num)
	if(!inserted && slot_id == CONTAINER_SLOT_STOCK)
		for(var/datum/stored_item/R as anything in product_records)
			R.forget(thing)

/// A light blast can jolt the vendor into malfunctioning.
/obj/machinery/vending/proc/vending_blast_malfunction(datum/notice/hit/explosion/A) as null
	var/datum/notice/hit/explosion/N = A
	if(N.packet?.severity == 3 && prob(25))
		malfunction()

// ---- the coin slot ----

/// A coin went in or came out (or was swallowed): the premium products are shown while there is one.
/obj/machinery/vending/proc/coin_changed(datum/act/A) as null
	if(coin)
		set_categories(categories | CAT_COIN)
	else
		set_categories(categories & ~CAT_COIN)

/// A requirement that never holds: the op exists only to refuse with its reason (a fake coin does not fit the slot, and is kept).
/obj/machinery/vending/proc/never(datum/act/A) /*returns: path*/
	return MSG(vending/fake_coin)

// ---- stocking and refilling ----

/// The held item is a thing this vendor stocks: it matches a record by type and name.
/obj/machinery/vending/proc/stockable(datum/act/op/A) as num
	return !isnull(stock_record_for(A.held))

/obj/machinery/vending/proc/stock_record_for(obj/item/held) as /datum/stored_item/vending_product
	if(!istype(held))
		return null
	for(var/datum/stored_item/vending_product/R in product_records)
		if(istype(held, R.item_path) && (held.name == R.item_name)) // ALLOW(reads): a record's type and name are fixed when the vendor is built; asked when an item is offered, never cached
			return R
	return null

/// The item goes into the product receptor.
/obj/machinery/vending/proc/stocked(datum/act/op/A) as num
	var/obj/item/W = A.held
	var/mob/user = A.actor
	var/datum/stored_item/vending_product/R = stock_record_for(W)
	if(!R || !user?.unEquip(W))
		return OP_REFUSED
	R.add_product(W)
	if(has_logs)
		do_logging(R, user)
	return OP_OK

/// The refill port is there.
/obj/machinery/vending/proc/refill_port(datum/act/A) /*returns: path*/
	return (refillable) ? null : MSG(vending/no_refill_port)

/// The machine is bolted down.
/obj/machinery/vending/proc/refill_secured(datum/act/A) /*returns: path*/
	return (anchored) ? null : MSG(vending/unsecured)

/// The cartridge in hand is made for this kind of vendor.
/obj/machinery/vending/proc/cartridge_fits(datum/act/op/A) /*returns: path*/
	var/obj/item/refill_cartridge/cart = A.held
	return (istype(cart) && cart.can_refill(src)) ? null : MSG(vending/wrong_cartridge)

/// The cartridge refills every product.
/obj/machinery/vending/proc/refilled(datum/act/op/A) as num
	refill_inventory()
	return OP_OK

// ---- paying ----

/// Where a vendor's sales are paid: the vendors' department account.
/obj/machinery/vending/credits_payee(datum/act/op/A)
	return GLOB.vendor_account

/// What a sale is called on the customer's statement.
/obj/machinery/vending/credits_purpose(datum/act/op/A)
	var/datum/stored_item/vending_product/R = vend_record_of(A.args?["vend"])
	return "Purchase of [R?.item_name]"

// ---- the window and the touch ----

/// A touch that is shocked: an electrified vendor shocks whoever touches it, and a shock that lands opens nothing.
/obj/machinery/vending/proc/shock_guard(datum/act/op/A) as num
	if(shock_live(src) && shock(A.actor, 100))
		return OP_REFUSED
	return OP_OK

/// With the panel open the wires window opens beside the vendor's own.
/obj/machinery/vending/proc/open_wires_beside_the_window(datum/act/op/A) as num
	wires_open(src, A.actor)
	return OP_OK

/// The touch is a bare hand (a hand with something in it is for the item's own use).
/obj/machinery/vending/proc/bare_touch(datum/act/op/A) as num
	return isnull(A.held) // ALLOW(handlers): a matching condition of an op is asked in the op's own context (held item, arguments), which the engine passes

/// An ID or cash held to the machine opens it (anything else it is given is for stocking).
/obj/machinery/vending/proc/item_opens_window(datum/act/op/A) as num
	var/obj/item/held = A.held
	return !!(held.GetID() || istype(held, /obj/item/spacecash))

/// The customer can use a window (awake, not restrained).
/obj/machinery/vending/proc/customer_capable(datum/act/op/A) /*returns: path*/
	var/mob/user = A.actor
	return (user.stat == CONSCIOUS && !user.restrained()) ? null : MSG(op/failed)

/// The card the actor carries has the log access.
/obj/machinery/vending/proc/log_access_ok(datum/act/op/A) /*returns: path*/
	var/obj/item/card/id/card = A.actor?.GetIdCard()
	return (!!card && (req_log_access in card.GetAccess())) ? null : MSG(vending/log_denied)

/// The log button (a vendor that keeps a log, someone with its access): the log panel opens.
/obj/machinery/vending/proc/check_logs_op(datum/act/op/A) as num
	var/datum/vending_log_panel/panel = new(name, A.actor.name, log)
	panel.tgui_interact(A.actor)
	return OP_OK

// No ui_assets: the window shows each product's own picture (vending_product_image_url()), sent as it is listed, not the sheet of every vendor's
// stock (a megabyte on a client's first vendor).

/// The window's data: products of the shown categories, the coin, the panel and the customer.
/obj/machinery/vending/ui_data(datum/act/eval/A)
	var/mob/user = A.actor
	var/list/data = list()
	var/list/listed_products /*: list(list(text = null|num|text)) */ = list()

	data["chargesMoney"] = has_prices ? TRUE : FALSE
	for(var/key = 1 to length(product_records))
		var/datum/stored_item/vending_product/I = product_records[key]

		if(!(I.category & categories))
			continue

		listed_products.Add(list(list(
			"key" = key,
			"name" = I.item_name,
			"desc" = I.item_desc,
			"price" = I.price,
			"color" = I.display_color,
			"isatom" = ispath(I.item_path, /atom),
			"path" = replacetext(replacetext("[I.item_path]", "/obj/item/", ""), "/", "-"),
			"image" = ispath(I.item_path, /atom) ? vending_product_image_url(I.item_path, A.actor?.client) : null,
			"amount" = I.get_amount()
		)))

	data["products"] = listed_products

	data["coin"] = coin ? coin.name : FALSE
	data["actively_vending"] = currently_vending()?.item_name

	if(panel_open(src))
		data["panel"] = 1
		data["speaker"] = shut_up ? 0 : 1
	else
		data["panel"] = 0

	data["guestNotice"] = "No valid ID card detected. Wear your ID, or present cash."
	data["userMoney"] = 0
	data["user"] = null
	if(ishuman(user))
		var/mob/living/carbon/human/H = user
		var/obj/item/card/id/C = H.GetIdCard()
		var/obj/item/held_item = H.get_active_hand()
		if(istype(held_item, /obj/item/spacecash))
			var/obj/item/spacecash/S = held_item
			data["userMoney"] = S.worth
			data["guestNotice"] = "Accepting [S.initial_name]. You have: [S.worth]₮."
		else if(istype(C))
			var/datum/money_account/account = get_account(C.associated_account_number)
			if(istype(account))
				data["user"] = list(
					"name" = account.owner_name,
					"job" = C.rank ? C.rank : "No Job",
				)
				data["userMoney"] = account.money
			else
				data["guestNotice"] = "Unlinked ID detected. Present cash to pay."
	return data

// ---- vending ----

/// The customer's ID gets them the product (or nothing is checked: an emagged vendor, a cut scanner wire, no access requirement).
/obj/machinery/vending/proc/vend_access_ok(mob/user) as num
	return allowed(user) || emag_emagged(src) || !scan_id

/// The product list entry the window key names, or null for a key that is not a listed product.
/obj/machinery/vending/proc/vend_record_of(key) as /datum/stored_item/vending_product
	var/number = ui_number(key, round_to = 1)
	if(isnull(number) || number < 1 || number > length(product_records))
		return null
	var/datum/stored_item/vending_product/R = product_records[number]
	if(!(R.category & categories))
		return null
	return R

/// needs: the key names a product that is listed now.
/obj/machinery/vending/proc/vend_listed(datum/act/op/A) /*returns: path*/
	return (!isnull(vend_record_of(A.args["vend"]))) ? null : MSG(vending/unavailable)

/// needs: nothing is being vended.
/obj/machinery/vending/proc/vend_idle(datum/act/op/A) /*returns: path*/
	return (vend_ready) ? null : MSG(vending/busy)

/// needs: the service panel is shut.
/obj/machinery/vending/proc/vend_shut(datum/act/op/A) /*returns: path*/
	return (!panel_open(src)) ? null : MSG(vending/panel_open)

/// needs: the customer is let buy (ID access, an emagged vendor, a cut scanner wire, or no access requirement).
/obj/machinery/vending/proc/vend_access_for_actor(datum/act/op/A) /*returns: path*/
	return (!!A.actor && vend_access_ok(A.actor)) ? null : MSG(vending/denied)

/// needs: the product is on the shelf.
/obj/machinery/vending/proc/vend_in_stock(datum/act/op/A) /*returns: path*/
	var/datum/stored_item/vending_product/R = vend_record_of(A.args["vend"])
	return (R?.get_amount() > 0) ? null : MSG(vending/unavailable)

/// needs: a premium product has a coin in the slot.
/obj/machinery/vending/proc/vend_coin_ready(datum/act/op/A) /*returns: path*/
	var/datum/stored_item/vending_product/R = vend_record_of(A.args["vend"])
	return (!R || !(R.category & CAT_COIN) || !isnull(coin)) ? null : MSG(vending/need_coin)

/// The price of the chosen product (RES_CREDITS: what the customer pays at the commit).
/obj/machinery/vending/proc/vend_price(datum/act/op/A) as num
	var/datum/stored_item/vending_product/R = vend_record_of(A.args["vend"])
	return R ? max(R.price, 0) : 0

/// needs (with req_actor_kind: no law-bound unit buys a product that costs money): the chosen product is free.
/obj/machinery/vending/proc/vend_is_free(datum/act/op/A) /*returns: path*/
	return vend_price(A) <= 0 ? null : /datum/msg/req_failed

/// needs: a product that costs money can be paid for here: the vendor account is up, and the customer has cash or a card.
/// Why the customer cannot pay for the product, or null (a free product needs nothing).
/obj/machinery/vending/proc/vend_payment_refusal(datum/act/op/A) /*returns: path*/
	if(vend_price(A) <= 0)
		return null
	if(!read_once(GLOB.vendor_account) || read_once(GLOB.vendor_account.suspended))
		return /datum/msg/vending/no_account
	if(!credits_source(A.actor))
		return /datum/msg/vending/no_payment
	return null

/// The card's account is protected by a PIN, the product costs money and no cash is held: the customer is asked for it.
/obj/machinery/vending/proc/pin_wanted(datum/act/op/A) as num
	var/datum/stored_item/vending_product/R = vend_record_of(A.args["vend"])
	if(!R || R.price <= 0 || !isnull(vend_access_for_actor(A)))
		return FALSE
	return customer_pays_by_pin_card(A.actor)

/// A human whose active hand holds no cash and whose card is of an account that wants its PIN. What the customer holds and wears is legacy mob state
/// and the account registry is a registry: both are read when a purchase is chosen, never cached by a menu.
/proc/customer_pays_by_pin_card(mob/user) as num
	READS_FROM()
	if(!ishuman(user))
		return FALSE
	var/mob/living/carbon/human/H = user
	if(istype(H.get_active_hand(), /obj/item/spacecash))
		return FALSE
	var/obj/item/card/id/pin_card = H.GetIdCard()
	return istype(pin_card) && id_card_needs_pin(pin_card)

/// The purchase is allowed and its price reserved (it is spent when this returns): the product is on its way.
/obj/machinery/vending/proc/vend_started(datum/act/op/A, vend) as num
	start_vend(vend_record_of(vend), A.actor)
	return OP_OK

/// A purchase that was turned away for the lock or the payment: the screen flashes its refusal, and the lock beeps.
/obj/machinery/vending/proc/vend_turned_away(datum/act/notice/A) as null
	if(A.refusal in list(/datum/msg/vending/denied, /datum/msg/vending/no_account, /datum/msg/vending/no_payment))
		flick("[icon_state]-deny", src)
		if(A.refusal == /datum/msg/vending/denied)
			play_sfx(src, SFX_MACHINES_DENIEDBEEP)

/// One product goes out: the machine is busy until it lands, a premium product swallows the coin, the vendor thanks the customer.
/obj/machinery/vending/proc/start_vend(datum/stored_item/vending_product/R, mob/user) as null
	set_vend_ready(FALSE) // One thing at a time!!
	rel_set(src, nameof(currently_vending), R)
	if(R.category & CAT_COIN)
		swallow_coin(user)
	if(!COOLDOWN_TIMELEFT(src, reply_cooldown) && vend_reply)
		speak(vend_reply)
		COOLDOWN_START(src, reply_cooldown, vend_delay + 20 SECONDS)
	use_power(vend_power_usage)	//actuators and stuff
	flick("[icon_state]-vend",src)
	after(src, vend_delay, PROC_REF(finish_vend), key = "vend", with = list(R, user), keeps_dead = TRUE)

/// A premium vend takes the coin (half the time a coin on a string is pulled back out first).
/obj/machinery/vending/proc/swallow_coin(mob/user) as null
	if(coin.string_attached && prob(50))
		to_chat(user, span_notice("You successfully pull the coin out before \the [src] could swallow it."))
		return
	if(coin.string_attached)
		to_chat(user, span_notice("You weren't able to pull the coin out fast enough, the machine ate it, string and all."))
	consume(coin, user)
	rel_take(src, nameof(coin))

/obj/machinery/vending/proc/bonus_vend(datum/stored_item/vending_product/R) as null
	if(R && R.get_product(get_turf(src)))
		visible_message(span_infoplain(span_bold("\The [src]") + " clunks as it vends an additional item."))

/// after() callback: R or user may have been deleted during the vend delay and arrive as null; the
/// machine still resets (vend_ready) either way.
/obj/machinery/vending/proc/finish_vend(datum/stored_item/vending_product/R, mob/user) as null
	if(!R)
		set_vend_ready(TRUE)
		rel_clear(src, nameof(currently_vending))
		return
	if(user && has_trait(user, TRAIT_UNLUCKY) && prob(10))
		visible_message(span_infoplain(span_bold("\The [src]") + " clunks and fails to dispense any item."))
		playsound(src, "sound/[vending_sound]", 100, TRUE, 1)
		set_vend_ready(TRUE)
		rel_clear(src, nameof(currently_vending))
		return
	R.get_product(get_turf(src))
	if(has_logs)
		do_logging(R, user, 1)
	if(prob(1))
		after(src, 0.3 SECONDS, PROC_REF(bonus_vend), with = list(R))
	playsound(src, "sound/[vending_sound]", 100, 1, 1)

	GLOB.items_sold_shift_roundstat++

	set_vend_ready(TRUE)
	rel_clear(src, nameof(currently_vending))

/obj/machinery/vending/proc/do_logging(datum/stored_item/vending_product/R, mob/user, vending = 0 as num) as null
	if(!R || !user)
		return
	if(user.GetIdCard())
		var/obj/item/card/id/tempid = user.GetIdCard()
		var/list/list_item /*: list(null|text) */ = list()
		if(vending)
			list_item += "vend"
		else
			list_item += "stock"
		list_item += tempid.registered_name
		list_item += stationtime2text()
		list_item += R.item_name
		LAZYADD(log, list(list_item))

// ---- timed work: electrified, shooting stock, pitching ----

/// One pitch frame (every() runs it only while the vendor works and a player is near): a slogan, a frame in twenty, no more often than its delay.
/obj/machinery/vending/proc/pitch_frame(datum/act/timer/A) as null
	//Pitch to the people!  Really sell it!
	if((COOLDOWN_FINISHED(src, slogan_cooldown)) && length(slogan_list) && (!shut_up) && prob(5))
		var/slogan = pick(slogan_list)
		speak(slogan)
		COOLDOWN_START(src, slogan_cooldown, slogan_delay)

/// One shooting frame (every() runs it only while the vendor works and is told to shoot its stock).
/obj/machinery/vending/proc/shoot_frame(datum/act/timer/A) as null
	if(prob(shoot_inventory_chance))
		throw_item()

/obj/machinery/vending/proc/speak(message as text) as null
	if(power_lost())
		return

	if(!message)
		return

	for(var/mob/O in exterior_hearers(src, null))
		O.show_message(span_npc_say(span_name("\The [src]") + " beeps, \"[message]\""),2)
	return

/// Broken and dark states replace the vendor's face; an open panel lays its own state over it.
/obj/machinery/vending/draw(datum/look/look)
	..()
	// A vendor draws these in its own states below, not as the capabilities' standard parts.
	look.hide(LOOK_PANEL_OPEN)
	look.hide(LOOK_WIRES)
	look.hide(LOOK_BROKEN)
	look.hide(LOOK_DARK)
	var/base = initial(icon_state)
	if(broken_now())
		look.state("[base]-broken")
	else if(power_lost())
		look.state("[base]-off")
	look.overlay("[base]-panel", when = panel_open(src))

/// A malfunction dumps the stock of the first shelf onto the floor and breaks the vendor (one shelf, as it always has).
/obj/machinery/vending/proc/malfunction() as null
	for(var/datum/stored_item/vending_product/R in product_records)
		// Return real stock immediately. Reserve larger counted shelves before
		// breaking, so neither a second hit nor teardown can spend them again.
		var/atom/drop = loc
		if(!drop)
			break
		while(LAZYLEN(R.instances))
			R.get_product(drop)
		if(R.amount > 3 && isturf(drop))
			R.spill_counted(drop)
		else
			while(R.amount > 0)
				R.get_product(drop)
		break

	atom_break()
	return

//Somebody cut an important wire and now we're following a new definition of "pitch."
/obj/machinery/vending/proc/throw_item(forced_target /*: /mob/living */) as num
	var/obj/item/throw_item = null
	var/mob/living/target = locate_in_list(exterior_seen(7,src), /mob/living)
	if(forced_target && isliving(forced_target))
		target = forced_target

	if(!target)
		return 0

	if(target.is_incorporeal()) // Don't shoot at things that aren't there.
		return 0

	for(var/datum/stored_item/vending_product/R in shuffle(product_records))
		throw_item = R.get_product(loc)
		if(!throw_item)
			continue
		break
	if(!throw_item)
		return FALSE
	throw_item.vendor_action(src)
	throw_item.throw_at(target, rand(3, 10), rand(1, 3), src)
	visible_message(span_warning("\The [src] launches \a [throw_item] at \the [target]!"))
	return 1

//Actual machines are in vending_machines.dm

/// What we're requesting payment for right now (a relation view: null once it is deleted).
/obj/machinery/vending/proc/currently_vending() as /datum/stored_item/vending_product
	return currently_vending

// ---- the wires ----

/// The vendor is told to shoot its stock, or to stop (the brand intelligence event): a hold of its own beside the throw wire's.
/obj/machinery/vending/proc/set_shoot_inventory(on as num) as null
	if(on)
		hold(src, STAT_SHOOT_INVENTORY, null, SRC_ROUND_EVENT)
	else
		release(src, STAT_SHOOT_INVENTORY, SRC_ROUND_EVENT)

/obj/machinery/vending/proc/wire_lights() as /list /*returns: list(text)*/
	return list(
		"The orange light is [shock_live(src) ? "on" : "off"].",
		"The red light is [shoot_inventory ? "off" : "blinking"].",
		"The green light is [(categories & CAT_HIDDEN) ? "on" : "off"].",
		"A [scan_id ? "purple" : "yellow"] light is on.")

/// Reaching into a live vendor's wires shocks a carbon toucher instead.
/obj/machinery/vending/proc/wire_touch_shocks(datum/act/A) as num|text
	var/datum/act/touch_wires/T = A
	if(iscarbon(T.user) && shock_live(src) && shock(T.user, 100))
		return OP_REFUSED
	return HOOK_DECLINE

/// The contraband wire cut hides the contraband again (mending does not show it).
/obj/machinery/vending/proc/contraband_wire_cut(datum/act/A) as null
	set_categories(categories & ~CAT_HIDDEN)

/// The contraband wire pulsed shows or hides the contraband.
/obj/machinery/vending/proc/contraband_wire_pulsed(datum/act/A) as null
	set_categories(categories ^ CAT_HIDDEN)
