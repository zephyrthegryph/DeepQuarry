// I placed this here because of how relevant it is.
// You place this in your uplinkable item to check if an uplink is active or not.
// If it is, it will display the uplink menu and return 1, else it'll return false.
// If it returns true, I recommend closing the item's normal menu
/obj/item/proc/active_uplink_check(mob/user as mob) as num
	// Activates the uplink if it's active
	if(item_hidden_uplink(src))
		if(item_hidden_uplink(src).active)
			item_hidden_uplink(src).trigger(user)
			return TRUE
	return FALSE

/obj/item/uplink
	var/welcome = "Welcome, Operative" as text	// Welcoming menu message
	var/faction = "" as text					//Antag faction holder.

	var/offer_time = 10 MINUTES as num			//The time increment per discount offered
	COOLDOWN_DECLARE(next_offer_time)
	var/datum/uplink_item/discount_item_static	//The item to be discounted
	var/discount_amount as num|null					//The amount as a percent the item will be discounted by
	var/compact_mode = FALSE as num

	icon = 'icons/obj/device.dmi'

CAPABILITIES(/obj/item/uplink)
	configure(item_sounds(pickup = SFX_ITEMS_PICKUP_DEVICE, drop = SFX_ITEMS_DROP_DEVICE))

/obj/item/uplink/get_item_cost(item_type /*: /datum/uplink_item */, item_cost as num)
	return (discount_item() && (item_type == discount_item())) ? max(1, round(item_cost*discount_amount)) : item_cost

// HIDDEN UPLINK - Can be stored in anything but the host item has to have a trigger for it.
/** How to create an uplink in 3 easy steps!
 *
 * 1. An item's hidden uplink is the /obj/item/uplink/hidden in its contents (item_hidden_uplink()). Give the item one with "new(src)" or a slot(SLOT_HIDDEN_UPLINK, starts =). Feel free to add "uses".
 *
 * 2. Code in the triggers. Use check_trigger for this, I recommend closing the item's menu if it returns true.
 * The var/value is the value that will be compared with the var/target. If they are equal it will activate the menu.
 *
 * 3. If you want the menu to stay until the users locks his uplink, add an active_uplink_check(mob/user as mob) in your interact/attack_hand proc.
 * Then check if it's true, if true return. This will stop the normal menu appearing and will instead show the uplink menu.
 */

/obj/item/uplink/hidden
	name = "hidden uplink"
	desc = "There is something wrong if you're examining this."
	var/active = 0 as num
	var/exploit_id as text|null								// Id of the current exploit record we are viewing
	var/selected_cat //: text|null

/// The hidden uplink MUST be inside an obj/item's contents (keeps_if()): a condition. Nullspace passes: a slot's starting uplink is made
/// there and then moved into its item (slot(SLOT_HIDDEN_UPLINK, starts =)).
/obj/item/uplink/hidden/proc/inside_an_item() as num
	return !loc || isitem(loc)

/// The deciseconds to the next discount.
/obj/item/uplink/hidden/proc/offer_delay(datum/act/A) as num
	return offer_time

/// A new discount every offer_time (the every() of CAPABILITIES(/obj/item/uplink/hidden)).
/obj/item/uplink/hidden/proc/next_offer(datum/act/timer/A) as null
	set_discount_item_static(GLOB.default_uplink_selection.get_random_item(INFINITY))
	set_discount_amount(pick(90;0.9, 80;0.8, 70;0.7, 60;0.6, 50;0.5, 40;0.4, 30;0.3, 20;0.2, 10;0.1))
	COOLDOWN_START(src, next_offer_time, offer_time)
	SStgui.update_uis(src)

// Toggles the uplink on and off. Normally this will bypass the item's normal functions and go to the uplink menu, if activated.
/obj/item/uplink/hidden/proc/toggle() as null
	set_active(!active)

// Directly trigger the uplink. Turn on if it isn't already.
/obj/item/uplink/hidden/proc/trigger(mob/user as mob) as null
	if(!active)
		toggle()
	tgui_interact(user)

// Checks to see if the value meets the target. Like a frequency being a traitor_frequency, in order to unlock a headset.
// If true, it accesses trigger() and returns 1. If it fails, it returns false. Use this to see if you need to close the
// current item's menu.
/obj/item/uplink/hidden/proc/check_trigger(mob/user as mob, value, target) as num
	if(value == target)
		trigger(user)
		return TRUE
	return FALSE

// Legacy
/obj/item/uplink/hidden/interact(mob/user)
	tgui_interact(user)

/*****************
 * Uplink TGUI
 *****************/
/obj/item/uplink/tgui_host()
	return loc

/obj/item/uplink/hidden/ui_prepare(mob/user, datum/tgui/ui)
	if(!active)
		toggle()
	return TRUE

/obj/item/uplink/hidden/ui_data(datum/act/eval/A)
	var/list/data = list()
	data["compactMode"] = compact_mode
	var/list/merged_1 = ui_data_obj_item_uplink_hidden(A.actor, null, null)
	if(islist(merged_1))
		for(var/merged_key_1 in merged_1)
			data[merged_key_1] = merged_1[merged_key_1]
	return data

/// /obj/item/uplink/hidden's window data.
/obj/item/uplink/hidden/proc/ui_data_obj_item_uplink_hidden(mob/user, datum/tgui/ui, datum/tgui_state/state) as /list /*returns: list(text = json)*/
	if(!user.mind)
		return

	var/list/data = list()

	data["telecrystals"] = user.mind.tcrystals
	data["lockable"] = TRUE

	data["discount_name"] = discount_item() ? discount_item().name : ""
	data["discount_amount"] = (1-discount_amount)*100
	data["offer_expiry"] = worldtime2stationtime(next_offer_time)

	data["exploit"] = null
	data["locked_records"] = null

	if(exploit_id)
		for(var/datum/data/record/L in GLOB.data_core.locked)
			if(L.fields["id"] == exploit_id)
				data["exploit"] = list()  // Setting this to equal L.fields passes it's variables that are lists as reference instead of value.
								// We trade off being able to automatically add shit for more control over what gets passed to json
								// and if it's sanitized for html.
				data["exploit"]["nanoui_exploit_record"] = html_encode(L.fields["exploit_record"])                         		// Change stuff into html
				data["exploit"]["nanoui_exploit_record"] = replacetext(data["exploit"]["nanoui_exploit_record"], "\n", "<br>")    // change line breaks into <br>
				data["exploit"]["name"] =  html_encode(L.fields["name"])
				data["exploit"]["sex"] =  html_encode(L.fields["sex"])
				data["exploit"]["age"] =  html_encode(L.fields["age"])
				data["exploit"]["species"] =  html_encode(L.fields["species"])
				data["exploit"]["rank"] =  html_encode(L.fields["rank"])
				data["exploit"]["home_system"] =  html_encode(L.fields["home_system"])
				data["exploit"]["birthplace"] =  html_encode(L.fields["birthplace"])
				data["exploit"]["citizenship"] =  html_encode(L.fields["citizenship"])
				data["exploit"]["faction"] =  html_encode(L.fields["faction"])
				data["exploit"]["religion"] =  html_encode(L.fields["religion"])
				data["exploit"]["fingerprint"] =  html_encode(L.fields["fingerprint"])
				if(L.fields["antagvis"] == ANTAG_KNOWN || (faction == L.fields["antagfac"] && (L.fields["antagvis"] == ANTAG_SHARED)))
					data["exploit"]["antagfaction"] = html_encode(L.fields["antagfac"])
				else
					data["exploit"]["antagfaction"] = html_encode("None")
				break
	else
		var/list/permanentData = list()
		for(var/datum/data/record/L in sortRecord(GLOB.data_core.locked))
			permanentData.Add(list(list(
				"name" = L.fields["name"],
				"id" = L.fields["id"]
			)))
		data["locked_records"] = permanentData

	return data

/obj/item/uplink/hidden/ui_static_data(datum/act/eval/A)
	var/mob/user = A.actor
	var/list/data = ..()

	data["categories"] = list()
	for(var/datum/uplink_category/category in GLOB.uplink.categories)
		var/list/cat = list(
				"name" = category.name,
				"items" = (category == selected_cat ? list() : null)
			)
		for(var/datum/uplink_item/item in category.items)
			var/cost = item.cost(src, user.mind.tcrystals) || "???"
			cat["items"] += list(list(
				"name" = item.name,
				"cost" = cost,
				"desc" = item.description(),
				"ref" = handle_of(item),
			))
		data["categories"] += list(cat)

	return data

/obj/item/uplink/hidden/tgui_status(mob/user, datum/tgui_state/state)
	if(!active)
		return STATUS_CLOSE
	return ..()

/obj/item/uplink/hidden/proc/ui_act_buy(datum/act/op/A, ref as text) as num
	var/mob/user = A.actor
	if(!isnull(ref) && !(ref in ui_source_glob_uplink_items()))
		return FALSE
	if(isnull(ref))
		return FALSE
	var/datum/uplink_item/UI = (ref)
	UI.buy(src, user)
	return TRUE

/obj/item/uplink/hidden/proc/ui_act_lock(datum/act/op/A) as null
	toggle()
	SStgui.close_uis(src)

CAPABILITIES(/obj/item/uplink/hidden)
	keeps_if(PROC_REF(inside_an_item))
	every(PROC_REF(offer_delay), then(PROC_REF(next_offer)))
	op("compact_toggle", ui_act(), then(PROC_REF(ui_act_compact_toggle)))
	interface("Uplink", title = "Remote Uplink", state = nameof(GLOB.tgui_deep_inventory_state))
	ui_shape(compactMode = bool(), telecrystals = num(), lockable = bool(), discount_name = schema_text(), discount_amount = num(), offer_expiry = schema_text(), exploit = nullable(row(nanoui_exploit_record = schema_text(), name = schema_text(), sex = schema_text(), age = schema_text(), species = schema_text(), rank = schema_text(), home_system = schema_text(), birthplace = schema_text(), citizenship = schema_text(), faction = schema_text(), religion = schema_text(), fingerprint = schema_text(), antagfaction = schema_text())), locked_records = nullable(list_of(row(name = schema_text(), id = num()))), categories = list_of(row(name = schema_text(), items = nullable(list_of(row(name = schema_text(), cost = num(), desc = schema_text(), ref = num()))))))
	without("ui_open")
	op("buy", ui_act("buy", arg("ref", schema_ref())), then(PROC_REF(ui_act_buy)))
	op("lock", ui_act("lock"), then(PROC_REF(ui_act_lock)))
	op("select", ui_act("select", arg("category")), then(PROC_REF(ui_act_select)))
	op("view_exploits", ui_act("view_exploits", arg("id", schema_text(32))), then(PROC_REF(ui_act_view_exploits)))

/obj/item/uplink/hidden/proc/ui_act_select(datum/act/op/A, category) as num
	set_selected_cat(category)
	return TRUE

/obj/item/uplink/hidden/proc/ui_act_compact_toggle(datum/act/op/A) as num
	set_compact_mode(!compact_mode)
	return OP_OK

/obj/item/uplink/hidden/proc/ui_act_view_exploits(datum/act/op/A, id as text) as num
	set_exploit_id(id)
	return TRUE

/// The list the UI_ARG_REF rows resolve refs in.
/obj/item/uplink/hidden/proc/ui_source_glob_uplink_items() as /list /*returns: list(/datum/uplink_item)*/
	return GLOB.uplink.items

// PRESET UPLINKS
// A collection of preset uplinks.
//
// Includes normal radio uplink, multitool uplink,
// implant uplink (not the implant tool) and a preset headset uplink.

/obj/item/radio/uplink
	icon_state = "radio"
	uplink = TRUE

/// It carries a hidden uplink from the start.
CAPABILITIES(/obj/item/radio/uplink)
	slot(SLOT_HIDDEN_UPLINK, accepts = /obj/item/uplink/hidden, capacity = 1, on_destroy = ON_DESTROY_DELETE, starts = /obj/item/uplink/hidden)

/obj/item/radio/uplink/interaction_self(mob/user, obj/item/held)
	. = ..()
	if(.)
		return TRUE
	if(item_hidden_uplink(src))
		item_hidden_uplink(src).trigger(user)

/obj/item/multitool/uplink
	uplink = TRUE

/// It carries a hidden uplink from the start.
CAPABILITIES(/obj/item/multitool/uplink)
	slot(SLOT_HIDDEN_UPLINK, accepts = /obj/item/uplink/hidden, capacity = 1, on_destroy = ON_DESTROY_DELETE, starts = /obj/item/uplink/hidden)

/obj/item/radio/headset/uplink
	traitor_frequency = BEACON_FREQ

/// It carries a hidden uplink from the start.
CAPABILITIES(/obj/item/radio/headset/uplink)
	slot(SLOT_HIDDEN_UPLINK, accepts = /obj/item/uplink/hidden, capacity = 1, on_destroy = ON_DESTROY_DELETE, starts = /obj/item/uplink/hidden)

/// A shared definition (registered: never owned or cleared).
/obj/item/uplink/proc/discount_item() as /datum/uplink_item
	return discount_item_static
