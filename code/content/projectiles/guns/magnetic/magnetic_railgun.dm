/obj/item/gun/magnetic/railgun
	name = "railgun"
	desc = "The Mars Military Industries MI-76 Thunderclap. A man-portable mass driver for squad support anti-armour and destruction of fortifications and emplacements."
	gun_unreliable = 0
	icon_state = "railgun"
	power_cost = 300
	w_class = ITEMSIZE_HUGE
	fire_delay = 1

	load_type = /obj/item/rcd_ammo
	projectile_type = /obj/item/projectile/bullet/magnetic/slug

	cell_type = /obj/item/cell/device/weapon //.
	capacitor_type = /obj/item/stock_parts/capacitor
	loaded_type = /obj/item/rcd_ammo/large
	removable_components = TRUE //.

	var/slowdown_held = 2 as num
	var/slowdown_worn = 1 as num
	var/empty_sound = SFX_MACHINES_TWOBEEP as text

CAPABILITIES(/obj/item/gun/magnetic/railgun)
	configure(item_worn(worn_factors = alist(STAT_ITEM_ENCUMBRANCE = 1)))
	configure(atom_rules(description_fluff = "Mars Military Industries is a Hephaestus Industries subsidiary focused on the development of new energy-ballistic hybrid weapons for use against heavy targets. \
	The distribution of MMI weapons is understandably tightly tracked and controlled."))
	setup(PROC_REF(magnetic_railgun_setup))
	configure(item_worn(slots = SLOT_BELT))

// Not going to check type repeatedly, if you code or varedit
// load_type and get runtime errors, don't come crying to me.
/obj/item/gun/magnetic/railgun/show_ammo()
	var/obj/item/rcd_ammo/ammo = loaded
	if (ammo)
		return list(span_notice("There are [ammo.remaining] shot\s remaining in \the [loaded]."))
	else
		return list(span_notice("There is nothing loaded."))

/obj/item/gun/magnetic/railgun/check_ammo()
	var/obj/item/rcd_ammo/ammo = loaded
	return ammo && ammo.remaining

/obj/item/gun/magnetic/railgun/use_ammo()
	var/obj/item/rcd_ammo/ammo = loaded
	ammo.remaining--
	if(ammo.remaining <= 0)
		out_of_ammo()

/obj/item/gun/magnetic/railgun/proc/out_of_ammo() as null
	loaded.forceMove(get_turf(src))
	rel_take(src, nameof(loaded))
	visible_message(span_warning("\The [src] beeps and ejects its empty cartridge."),span_warning("There's a beeping sound!"))
	playsound(src, empty_sound, 40, 1)

/obj/item/gun/magnetic/railgun/automatic // Adminspawn only, this shit is absurd.
	name = "\improper RHR accelerator"
	desc = "The Mars Military Industries MI-227 Meteor. Originally a vehicle-mounted turret weapon for heavy anti-vehicular and anti-structural fire, the fact that it was made man-portable is mindboggling in itself."
	icon_state = "heavy_railgun"

	cell_type = /obj/item/cell/infinite
	capacitor_type = /obj/item/stock_parts/capacitor
	fire_delay = 0.1

	slowdown_held = 3
	slowdown_worn = 2

	w_class = ITEMSIZE_NO_CONTAINER

	firemodes = list(
		list(mode_name="semiauto", burst=1, fire_delay=0.1, move_delay=null, one_handed_penalty=15, burst_accuracy=null, dispersion=null),
		list(mode_name="short bursts", burst=3, fire_delay=null, move_delay=5, one_handed_penalty=30, burst_accuracy=list(0,-15,-15), dispersion=list(0.0, 0.6, 1.0)),
		list(mode_name="long bursts", burst=6, fire_delay=null, move_delay=10, one_handed_penalty=30, burst_accuracy=list(0,-15,-15,-15,-30), dispersion=list(0.6, 0.6, 1.0, 1.0, 1.2)),
		)

CAPABILITIES(/obj/item/gun/magnetic/railgun/automatic)
	configure(item_worn(worn_factors = alist(STAT_ITEM_ENCUMBRANCE = 2)))
	configure(item_worn(slots = SLOT_BACK))

/obj/item/gun/magnetic/railgun/automatic/examine(mob/user)
	. = ..()
	if(Adjacent(user))
		. += span_notice("Someone has scratched <i>Ultima Ratio Regum</i> onto the side of the barrel.")

/obj/item/gun/magnetic/railgun/flechette
	name = "flechette gun"
	desc = "The MI-12 Skadi is a burst fire capable railgun that fires flechette rounds at high velocity. Deadly against armour, but much less effective against soft targets."
	icon_state = "flechette_gun"
	item_state = "z8carbine"

	cell_type = /obj/item/cell/device/weapon //.
	capacitor_type = /obj/item/stock_parts/capacitor
	removable_components = TRUE //.

	fire_delay = 0.1

	w_class = ITEMSIZE_HUGE //.

	slowdown_held = 0
	slowdown_worn = 0

	power_cost = 100
	load_type = /obj/item/magnetic_ammo
	projectile_type = /obj/item/projectile/bullet/magnetic/flechette
	loaded_type = /obj/item/magnetic_ammo
	removable_components = TRUE //.
	empty_sound = SFX_WEAPONS_SMG_EMPTY_ALARM

	firemodes = list(
		list(mode_name="semiauto", burst=1, fire_delay=0.1, move_delay=null, one_handed_penalty=15, burst_accuracy=null, dispersion=null),
		list(mode_name="short bursts", burst=3, fire_delay=null, move_delay=5, one_handed_penalty=30, burst_accuracy=list(0,-15,-15), dispersion=list(0.0, 0.6, 1.0)),
		)

CAPABILITIES(/obj/item/gun/magnetic/railgun/flechette)
	configure(item_worn(worn_factors = TRAIT_NONE))
	configure(item_worn(slots = SLOT_BACK))

/obj/item/gun/magnetic/railgun/flechette/pistol
	name = "flechette pistol"
	desc = "The MI-6a Ullr is a small-form-factor railgun that fires flechette rounds at high velocity. Deadly against armour, but much less effective against soft targets."
	icon_state = "railpistol"
	item_state = "combatrevolver"
	w_class = ITEMSIZE_SMALL

	cell_type = /obj/item/cell/device/weapon //.
	capacitor_type = /obj/item/stock_parts/capacitor
	removable_components = TRUE

	fire_delay = 0.1
	move_delay = 0 // Pistols have move_delay of 0


	slowdown_held = 0
	slowdown_worn = 0

	power_cost = 100
	load_type = /obj/item/magnetic_ammo/pistol
	projectile_type = /obj/item/projectile/bullet/magnetic/flechette/small
	loaded_type = /obj/item/magnetic_ammo/pistol
	empty_sound = SFX_WEAPONS_SMG_EMPTY_ALARM

	firemodes = list(
		list(mode_name="semiauto", burst=1, fire_delay=0.1, move_delay=null, one_handed_penalty=15, burst_accuracy=null, dispersion=null),
		list(mode_name="short bursts", burst=3, fire_delay=null, move_delay=5, one_handed_penalty=30, burst_accuracy=list(0,-15,-15), dispersion=list(0.0, 0.6, 1.0)),
	)

CAPABILITIES(/obj/item/gun/magnetic/railgun/flechette/pistol)
	configure(item_worn(worn_factors = TRAIT_NONE))
	configure(atom_rules(description_fluff = "Mars Military Industries is a Hephaestus Industries subsidiary focused on the development of new energy-ballistic hybrid weapons for use against heavy targets. \
	The distribution of MMI weapons is understandably tightly tracked and controlled."))
	configure(item_worn(slots = SLOT_BELT))

/obj/item/gun/magnetic/railgun/heater
	name = "coil rifle"
	desc = "A large rifle designed and produced after the Grey Hour."
	icon_state = "railgun_sec"
	item_state = "cshotgun"

	cell_type = /obj/item/cell/device/weapon
	capacitor_type = /obj/item/stock_parts/capacitor
	removable_components = TRUE

	fire_delay = 8

	w_class = ITEMSIZE_HUGE //.

	slowdown_held = 0.3
	slowdown_worn = 0

	power_cost = 400
	projectile_type = /obj/item/projectile/bullet/magnetic/heated
	loaded_type = null
	empty_sound = SFX_WEAPONS_SMG_EMPTY_ALARM

	firemodes = list(
		list(mode_name="high power", power_cost = 400, projectile_type = /obj/item/projectile/bullet/magnetic/heated, burst=1, fire_delay=8, move_delay=null, one_handed_penalty=15),
		list(mode_name="low power", power_cost = 150, projectile_type = /obj/item/projectile/bullet/magnetic/heated/weak, burst=1, fire_delay=5, move_delay=null, one_handed_penalty=15),
		)

CAPABILITIES(/obj/item/gun/magnetic/railgun/heater)
	configure(item_worn(worn_factors = TRAIT_NONE))
	configure(atom_rules(description_fluff = "The Hephaestus MI-51B is a weapon designed by Mars Military Industries - a Hephaestus subsidiary - in the days after the Grey Hour, in preparation for the need for updated equipment by Solar forces.<br>\
		The design is based upon a larger rail-type weapon design."))
	configure(item_worn(slots = SLOT_BACK))

/obj/item/gun/magnetic/railgun/heater/pistol
	name = "coil pistol"
	desc = "A large pistol designed and produced after the Grey Hour."
	icon_state = "peacemaker"
	item_state = "revolver"

	w_class = ITEMSIZE_NORMAL
	move_delay = 0 // Pistols have move_delay of 0

	slowdown_held = 0.1

	cell_type = /obj/item/cell/device/weapon
	capacitor_type = /obj/item/stock_parts/capacitor
	removable_components = TRUE


	firemodes = list(
		list(mode_name="lethal", power_cost = 500, projectile_type = /obj/item/projectile/bullet/magnetic/heated, burst=1, fire_delay=10, move_delay=null, one_handed_penalty=0),
		list(mode_name="stun", power_cost = 350, projectile_type = /obj/item/projectile/energy/electrode/strong, burst=1, fire_delay=7, move_delay=null, one_handed_penalty=0),
		)

CAPABILITIES(/obj/item/gun/magnetic/railgun/heater/pistol)
	configure(atom_rules(description_fluff = "The MI-60D `Peacemaker` is a weapon designed by Mars Military Industries - a Hephaestus subsidiary - in the days after the Grey Hour, in preparation for the need for updated equipment by Solar forces.<br>\
		The design is based upon a larger rail-type hybrid weapon design, though much smaller in scale."))
	configure(item_worn(slots = SLOT_BELT|SLOT_HOLSTER))

/obj/item/gun/magnetic/railgun/heater/pistol/hos
	name = "prototype peacemaker"

	dna_lock = TRUE


	firemodes = list(
		list(mode_name="lethal", power_cost = 400, projectile_type = /obj/item/projectile/bullet/magnetic/heated, burst=1, fire_delay=8, move_delay=null, one_handed_penalty=0),
		list(mode_name="stun", power_cost = 300, projectile_type = /obj/item/projectile/energy/electrode/strong, burst=1, fire_delay=5, move_delay=null, one_handed_penalty=0),
		)

CAPABILITIES(/obj/item/gun/magnetic/railgun/heater/pistol/hos)
	configure(atom_rules(description_antag = "This weapon starts with a DNA locking chip attached. Using an EMAG on the weapon will disarm it, and allow you to use the chip as your own."))

/obj/item/gun/magnetic/railgun/flechette/sif
	name = "shredder rifle"
	desc = "The MI-12B Kaldr is a burst fire capable coilgun that fires modified slugs intended for damaging soft targets."
	icon_state = "railgun_sifguard"
	item_state = "z8carbine"

	cell_type = /obj/item/cell/device/weapon //.
	capacitor_type = /obj/item/stock_parts/capacitor
	removable_components = TRUE


	slowdown_held = 0.3

	power_cost = 300
	projectile_type = /obj/item/projectile/bullet/magnetic/flechette/hunting
	empty_sound = SFX_WEAPONS_SMG_EMPTY_ALARM

	firemodes = list(
		list(mode_name="semiauto", burst=1, fire_delay=0.1, move_delay=null, one_handed_penalty=15, burst_accuracy=null, dispersion=null),
		list(mode_name="short bursts", burst=3, fire_delay=null, move_delay=5, one_handed_penalty=30, burst_accuracy=list(0,-15,-15), dispersion=list(0.0, 0.6, 1.0)),
		)

CAPABILITIES(/obj/item/gun/magnetic/railgun/flechette/sif)
	configure(atom_rules(description_fluff = "The Lawson Kaldr is a weapon recently deployed to various outposts on Sif, as well as local hunting guilds for the rapid dispatching of invasive wildlife."))
	configure(item_worn(slots = SLOT_BELT|SLOT_BACK))


/obj/item/gun/magnetic/railgun
	name = "WKHM 'Strzyga' railgun"
	desc = "A devastatingly powerful, and very expensive railgun built for long range engagements, and anti vehicle applications. Possibly one of the most powerful handheld weapons to date. Capable of punching a hole clean through a durasteel wall. The last thing the enemy will never see. 'DO NOT TOUCH THE RAILS' is stickered on the receiver. Chambers 16.5x122mm slugs. "
	icon = 'icons/obj/64x32guns_ch.dmi'
	icon_state = "railgun-e"
	icon_expected_width = 64
	var/is64x32 = TRUE as num
	var/is64x32_override = FALSE as num
	var/is_picked_up = FALSE as num

/obj/item/gun/magnetic/railgun/equipped(mob/living/user, slot as text)
	. = ..()
	is_picked_up = TRUE
	update_transform()

/obj/item/gun/magnetic/railgun/pickup()
	. = ..()
	is_picked_up = TRUE
	update_transform()

/obj/item/gun/magnetic/railgun/dropped(mob/user, equipping as num, slot as text)
	. = ..()
	is_picked_up = FALSE
	update_transform()

/obj/item/gun/magnetic/railgun/proc/magnetic_railgun_setup() as null
	if((!(type == /obj/item/gun/magnetic/railgun)) && !is64x32_override)
		is64x32 = FALSE
		if(icon_expected_width == 64)
			set_icon_expected_width(32)
		if(icon == 'icons/obj/64x32guns_ch.dmi')
			set_icon('icons/obj/railgun.dmi')
	if(is64x32)
		update_transform()

/obj/item/gun/magnetic/railgun/update_transform()
	. = ..()
	if(is64x32)
		if(is_picked_up)
			transform = transform.Turn(-45)
		transform = transform.Translate(-16,0)
