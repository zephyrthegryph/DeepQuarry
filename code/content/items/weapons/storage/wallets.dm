/obj/item/storage/wallet
	name = "wallet"
	desc = "It can hold a few small and personal things."
	grid_w = 8
	grid_h = 1
	icon = 'icons/obj/wallet.dmi'
	icon_state = "wallet-orange"
	w_class = ITEMSIZE_SMALL

	var/obj/item/card/id/front_id


	var/original_name as text|null // Due to loadout customizations and such


CAPABILITIES(/obj/item/storage/wallet)
	ref_one(nameof(front_id), /obj/item/card/id)
	configure(item_worn(slots = SLOT_ID))
	configure(item_sounds(drop = SFX_ITEMS_DROP_LEATHER, pickup = SFX_ITEMS_PICKUP_LEATHER))
	configure(storage(accepts = list(
		/obj/item/spacecash,
		/obj/item/card,
		/obj/item/clothing/mask/smokable/cigarette/,
		/obj/item/flashlight/pen,
		/obj/item/rectape,
		/obj/item/cartridge,
		/obj/item/encryptionkey,
		/obj/item/seeds,
		/obj/item/stack/medical,
		/obj/item/coin,
		/obj/item/dice,
		/obj/item/disk,
		/obj/item/implanter,
		/obj/item/flame/lighter,
		/obj/item/flame/match,
		/obj/item/forensics,
		/obj/item/glass_extra,
		/obj/item/haircomb,
		/obj/item/hand,
		/obj/item/key,
		/obj/item/lipstick,
		/obj/item/paper,
		/obj/item/pen,
		/obj/item/photo,
		/obj/item/reagent_containers/dropper,
		/obj/item/sample,
		/obj/item/tool/screwdriver,
		/obj/item/stamp,
		/obj/item/clothing/accessory/permit,
		/obj/item/clothing/accessory/badge,
		/obj/item/makeover,
		/obj/item/pizzavoucher,
		/obj/item/card_fluff)))

/obj/item/storage/wallet/remove_from_storage(obj/item/W, atom/new_location, mob/user)
	. = ..()
	if(.)
		if(W == front_id())
			rel_clear(src, nameof(front_id))
			name = original_name || initial(name)

/obj/item/storage/wallet/insert_item(obj/item/W, mob/user, prevent_warning = FALSE as num)
	. = ..()
	if(.)
		if(!front_id() && istype(W, /obj/item/card/id))
			rel_set(src, nameof(front_id), W)
			if(!original_name)
				original_name = name
			name = "[original_name] ([front_id()])"

/obj/item/storage/wallet/draw(datum/look/look)
	. = ..()
	look.overlay(id_overlay())

/// The small picture of the ID at the front of the wallet, or null.
/obj/item/storage/wallet/proc/id_overlay() as /image
	var/obj/item/card/id/front = front_id()
	if(!front)
		return null
	var/tiny_state = "id-generic"
	if(icon_exists(icon, "id-[front.icon_state]"))
		tiny_state = "id-[front.icon_state]"
	var/image/tiny_image = new/image(icon, icon_state = tiny_state)
	tiny_image.appearance_flags = RESET_COLOR
	return tiny_image

READS_AS(/obj/item/storage/wallet/proc/id_overlay, STORAGE_CONTENTS_KEY)

/obj/item/storage/wallet/GetID()
	return front_id()

/obj/item/storage/wallet/GetAccess()
	var/obj/item/I = GetID()
	if(I)
		return I.GetAccess()
	else
		return ..()

CAPABILITIES(/obj/item/storage/wallet/random)
	initial_contents(PROC_REF(roll_cash))

/// Rolled contents (initial_contents()): one bundle of cash worth 100 to 200 (a triangular distribution).
/obj/item/storage/wallet/random/proc/roll_cash(datum/roller/R) as /obj/item/spacecash
	var/amount = R.number(50, 100) + R.number(50, 100)
	var/obj/item/spacecash/SC = new
	for(var/i in list(100, 50, 20, 10, 5, 1))
		while(amount >= i)
			amount -= i
			SC.adjust_worth(i)
	return SC

/obj/item/storage/wallet/poly
	name = "polychromic wallet"
	desc = "You can recolor it! Fancy! The future is NOW!"
	icon_state = "wallet-white"

// The colour is chosen from a window: an op of the wallet, reached from the verb a carrier has.
CAPABILITIES(/obj/item/storage/wallet/poly)
	op("recolor", menu(button = "Change wallet color"), needs(carried(), req_capable()), label("Change wallet color"),
		asks(/datum/prompt/color, fields = list("question" = "Pick a new color", "title" = "Wallet Color", "default" = nameof(color))),
		then(PROC_REF(recolored)))
	on_notice(/datum/notice/hit/emp, then(PROC_REF(poly_wallet_emp)))
	rolls(nameof(color), PROC_REF(roll_colour))

/// Rolled before init (rolls()): any colour (get_random_colour()'s distribution).
/obj/item/storage/wallet/poly/proc/roll_colour(datum/roller/R) as text
	return R.hex_colour()


/// The picked colour becomes the wallet's.
/obj/item/storage/wallet/poly/proc/recolored(datum/act/op/A) as num
	var/datum/request/picked = A.answer
	if(picked.value != color)
		set_color(picked.value)
	return OP_OK

/// An EMP glitches the wallet's colour display for a while.
/obj/item/storage/wallet/poly/proc/poly_wallet_emp(datum/act/A) as null
	var/original_state = icon_state
	set_icon_state("wallet-emp")

	after(src, 20 SECONDS, PROC_REF(emp_recovered), with = list(original_state))

/obj/item/storage/wallet/womens
	name = "women's wallet"
	desc = "A stylish wallet typically used by women."
	icon_state = "girl_wallet"
	item_state_slots = list(slot_r_hand_str = "wowallet", slot_l_hand_str = "wowallet")

/obj/item/storage/wallet/poly/proc/emp_recovered(original_state as text) as null
	if(src)
		set_icon_state(original_state)

/// Relation view: front id (reads null once it is gone).
/obj/item/storage/wallet/proc/front_id() as /obj/item/card/id
	return front_id
